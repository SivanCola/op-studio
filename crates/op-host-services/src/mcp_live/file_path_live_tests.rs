//! Regression tests for live-canvas `filePath` routing in `serve_connection`.

use super::*;
use op_editor_core::NodeId;
use std::io::Cursor;
use std::path::Path;
use std::sync::mpsc;

const PORT: u16 = 51236;

struct MockStream {
    input: Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl std::io::Read for MockStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        std::io::Read::read(&mut self.input, buf)
    }
}

impl std::io::Write for MockStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.output.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "op-mcp-live-filepath-{tag}-{}-{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_named_doc(path: &Path, node_id: &str, name: &str) {
    std::fs::write(
        path,
        serde_json::json!({
            "version": "1.0.0",
            "children": [{
                "type": "rectangle", "id": node_id, "name": name,
                "x": 0, "y": 0, "width": 40, "height": 40
            }]
        })
        .to_string(),
    )
    .expect("write fixture doc");
}

fn post_add_page(
    current_path: Option<PathBuf>,
    target_arg: &Path,
    page_name: &str,
    live_state: EditorState,
) -> (String, Vec<&'static str>, EditorState) {
    let (req_tx, req_rx) = mpsc::channel::<UiRequest>();
    let ui = thread::spawn(move || {
        let mut seen = Vec::new();
        let mut state = live_state;
        while let Ok(request) = req_rx.recv_timeout(Duration::from_secs(5)) {
            match request {
                UiRequest::Snapshot { ack } => {
                    seen.push("snapshot");
                    let _ = ack.send(state.clone());
                }
                UiRequest::Apply { cmd, ack, .. } => {
                    seen.push("apply");
                    let applied = state.apply(cmd);
                    let _ = ack.send(ApplyAck { applied });
                }
                UiRequest::ListPages { .. } => seen.push("list_pages"),
                _ => seen.push("other"),
            }
        }
        (seen, state)
    });

    let admission = LiveAdmission::new("tok".to_string(), PORT);
    let stateful_lock = Mutex::new(());
    let quit_flag = AtomicBool::new(false);
    let wake_ui: UiWake = Arc::new(|| {});
    let client_identity = Mutex::new(None);
    let current_path = Mutex::new(current_path);
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "add_page",
            "arguments": {
                "name": page_name,
                "filePath": target_arg.to_str().expect("utf-8 path"),
            }
        }
    })
    .to_string();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut stream = MockStream {
        input: Cursor::new(request.into_bytes()),
        output: Vec::new(),
    };
    serve_connection(
        &mut stream,
        &req_tx,
        &admission,
        &stateful_lock,
        &quit_flag,
        &wake_ui,
        &client_identity,
        &current_path,
        &AtomicU64::new(0),
    )
    .expect("serve request");
    drop(req_tx);
    let (seen, final_state) = ui.join().expect("ui thread");
    (
        String::from_utf8_lossy(&stream.output).into_owned(),
        seen,
        final_state,
    )
}

#[test]
fn file_path_matching_live_current_path_edits_live_state_without_writing_disk() {
    let dir = temp_dir("same");
    let primary = dir.join("primary.op");
    write_named_doc(&primary, "n1", "OnDisk");
    let disk_before = std::fs::read(&primary).unwrap();

    let live_doc = jian_ops_schema::load_str(
        r#"{"version":"1.0.0","children":[
            {"type":"rectangle","id":"n1","name":"UnsavedLiveName","x":0,"y":0,"width":40,"height":40}
        ]}"#,
    )
    .expect("live doc")
    .value;
    let live_state = EditorState::from_document(live_doc);

    // Include a non-canonical alias (`./`) to prove canonical same-path
    // comparison routes back to the live UI document too.
    let alias = primary.parent().unwrap().join(".").join("primary.op");
    let (response, seen, final_state) =
        post_add_page(Some(primary.clone()), &alias, "LiveOnlyPage", live_state);

    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(!response.contains(r#""isError":true"#), "{response}");
    assert!(seen.contains(&"apply"), "expected live apply: {seen:?}");
    assert!(
        final_state
            .doc
            .pages
            .as_ref()
            .is_some_and(|pages| pages.iter().any(|page| page.name == "LiveOnlyPage")),
        "live document should gain the page"
    );
    let node = final_state
        .doc
        .pages
        .as_ref()
        .into_iter()
        .flatten()
        .find_map(|page| op_editor_core::walkers::find_node(&page.children, &NodeId::new("n1")))
        .expect("live node preserved");
    assert_eq!(node.base().name.as_deref(), Some("UnsavedLiveName"));
    assert_eq!(
        std::fs::read(&primary).unwrap(),
        disk_before,
        "matching filePath must not overwrite the file on disk"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn file_path_for_a_different_document_still_writes_the_target_file() {
    let dir = temp_dir("other");
    let primary = dir.join("primary.op");
    let alternate = dir.join("alternate.op");
    write_named_doc(&primary, "n1", "Primary");
    write_named_doc(&alternate, "n2", "Alternate");

    let live_state = crate::mcp_serve::load_editor_state(&primary).unwrap();
    let (response, seen, _live_after) =
        post_add_page(Some(primary), &alternate, "DiskOnlyPage", live_state);

    assert!(response.starts_with("HTTP/1.1 200 OK"), "{response}");
    assert!(
        !seen.contains(&"apply"),
        "different filePath must not reach live UI: {seen:?}"
    );
    let saved = crate::mcp_serve::load_editor_state(&alternate).unwrap();
    assert!(saved
        .doc
        .pages
        .as_ref()
        .is_some_and(|pages| pages.iter().any(|page| page.name == "DiskOnlyPage")));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn set_current_path_updates_the_shared_live_path_slot() {
    let server = crate::mcp_live::McpLiveServer::start(0).expect("start live MCP server");
    assert!(server.current_path.lock().unwrap().is_none());
    let path = PathBuf::from("/tmp/example-live.op");
    server.set_current_path(Some(path.clone()));
    assert_eq!(*server.current_path.lock().unwrap(), Some(path));
    server.set_current_path(None);
    assert!(server.current_path.lock().unwrap().is_none());
}

#[test]
fn file_path_routing_epoch_rejects_apply_after_midflight_document_switch() {
    let dir = temp_dir("toctou");
    let primary = dir.join("a.op");
    let doc_b_path = dir.join("b.op");
    write_named_doc(&primary, "n1", "DocA");
    write_named_doc(&doc_b_path, "n1", "DocB");

    // Share the exact Arcs between `serve_connection` and the mock UI pump,
    // mirroring McpLiveServer's shared current_path / document_epoch slots.
    let shared_current_path = Arc::new(Mutex::new(Some(primary.clone())));
    let shared_epoch = Arc::new(AtomicU64::new(100));
    let ui_paths = Arc::clone(&shared_current_path);
    let ui_epoch = Arc::clone(&shared_epoch);

    let (req_tx, req_rx) = mpsc::channel::<UiRequest>();
    let (observed_tx, observed_rx) = mpsc::channel::<Option<u64>>();
    let ui = thread::spawn(move || {
        let doc = jian_ops_schema::load_str(
            r#"{"version":"1.0.0","children":[{"type":"rectangle","id":"n1","name":"LiveDocA","width":10,"height":10}]}"#,
        )
        .expect("doc a")
        .value;
        let mut state = EditorState::from_document(doc);
        let mut seen_apply = false;
        while let Ok(request) = req_rx.recv_timeout(Duration::from_secs(5)) {
            match request {
                UiRequest::Snapshot { ack } => {
                    let _ = ack.send(state.clone());
                    // User opens document B on the UI thread after Snapshot
                    // was served but before Apply arrives on the pump.
                    *ui_paths.lock().expect("path lock") = Some(doc_b_path.clone());
                    ui_epoch.fetch_add(1, Ordering::AcqRel);
                    state = EditorState::new();
                }
                UiRequest::Apply {
                    expected_epoch,
                    ack,
                    ..
                } => {
                    seen_apply = true;
                    let live_epoch = ui_epoch.load(Ordering::Acquire);
                    let _ = observed_tx.send(expected_epoch);
                    // Same gate as McpLiveServer::pump.
                    let allowed = expected_epoch == Some(live_epoch);
                    assert!(!allowed, "epoch changed so apply must not be allowed");
                    let _ = ack.send(ApplyAck { applied: false });
                }
                _ => {}
            }
            if seen_apply {
                break;
            }
        }
    });

    let admission = LiveAdmission::new("tok".to_string(), PORT);
    let stateful_lock = Mutex::new(());
    let quit_flag = AtomicBool::new(false);
    let wake_ui: UiWake = Arc::new(|| {});
    let client_identity = Mutex::new(None);
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "add_page",
            "arguments": {
                "name": "ShouldNotLand",
                "filePath": primary.to_str().expect("utf-8 path"),
            }
        }
    })
    .to_string();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let mut stream = MockStream {
        input: Cursor::new(request.into_bytes()),
        output: Vec::new(),
    };
    serve_connection(
        &mut stream,
        &req_tx,
        &admission,
        &stateful_lock,
        &quit_flag,
        &wake_ui,
        &client_identity,
        shared_current_path.as_ref(),
        shared_epoch.as_ref(),
    )
    .expect("serve request");
    ui.join().expect("ui thread");

    let expected = observed_rx.try_recv().expect("observed apply epoch");
    assert_eq!(
        expected,
        Some(100),
        "serve_connection must pass the epoch captured at routing time"
    );
    let response = String::from_utf8_lossy(&stream.output);
    assert!(
        response.contains(r#""isError":true"#) || response.contains("isError\":true"),
        "stale apply must surface a failure to the MCP client: {response}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}
