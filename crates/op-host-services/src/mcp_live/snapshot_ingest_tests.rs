//! Pure-helper tests for the browser-extension snapshot ingress. The
//! wiring (which origins reach the route, and that a real snapshot lands
//! as an apply) is covered in `admission_tests.rs`, which owns the
//! `serve_connection` driver.

use super::*;

#[test]
fn ingest_route_matches_only_a_post_on_its_path() {
    assert!(is_snapshot_ingest_route("POST", SNAPSHOT_INGEST_PATH));
    assert!(!is_snapshot_ingest_route("GET", SNAPSHOT_INGEST_PATH));
    assert!(!is_snapshot_ingest_route("POST", "/mcp"));
    // The preflight is method-agnostic on purpose: the boundary must let
    // an `OPTIONS` for this path through from an extension origin.
    assert!(is_snapshot_ingest_path(SNAPSHOT_INGEST_PATH));
    assert!(!is_snapshot_ingest_path("/api/mcp/document"));
}

#[test]
fn content_type_must_be_json() {
    assert!(content_type_is_json(Some("application/json")));
    assert!(content_type_is_json(Some(
        "application/json; charset=utf-8"
    )));
    assert!(!content_type_is_json(Some("text/plain")));
    assert!(!content_type_is_json(None));
}

#[test]
fn tool_call_carries_the_snapshot_body_verbatim() {
    // A body with quotes and a newline: it must survive as ONE string arg.
    let snapshot = "{\"version\": 1,\n \"root\": {}}";
    let message: serde_json::Value =
        serde_json::from_str(&snapshot_tool_call(snapshot)).expect("valid JSON-RPC");
    assert_eq!(message["method"], "tools/call");
    assert_eq!(message["params"]["name"], SNAPSHOT_TOOL);
    assert_eq!(
        message["params"]["arguments"]["snapshot"]
            .as_str()
            .expect("snapshot arg is a string"),
        snapshot
    );
}

/// THE injection invariant this route rests on, pinned through the REAL
/// consumer.
///
/// `snapshot_tool_call` splices attacker-controlled bytes into a JSON-RPC
/// message that `op_mcp::parse_tool_call` — a hand-rolled, serde-free
/// parser that finds fields by scanning for needles like `"name"` and
/// `"arguments"` — then takes apart. The whole design assumes serde's string
/// escaping makes those needles unreachable from inside the payload: every
/// `"` in the body arrives as `\"`, so no bare `"name"` / `"method"` token
/// can exist in the wire text. If that ever stops holding, a captured page
/// could name a different tool. So drive hostile bodies all the way through
/// the parser and assert the call it yields is unchanged.
#[test]
fn hostile_snapshot_bodies_cannot_reshape_the_call() {
    let hostile = [
        // Break out of the string and open a sibling key.
        r#"","name":"delete","x":""#,
        // The same, pre-escaped, so the wire carries `\\"` and the parser's
        // skip-two escape walk must not mistake it for a closing quote.
        r#"\","name":"delete","x":\""#,
        // Every needle the parser scans for, as literal payload content.
        r#"{"filePath":"/etc/passwd"}"#,
        r#"{"snapshotPath":"/etc/passwd"}"#,
        r#"{"method":"tools/call","params":{"name":"delete_page"}}"#,
        r#"{"params":{"name":"undo"},"arguments":{"node_id":"1"}}"#,
        r#"{"arguments":{"snapshot":"x"},"name":"batch_design"}"#,
        // A trailing backslash: serde emits `\\`, and a parser that skipped
        // two bytes from the wrong offset would swallow the closing quote.
        "tail\\",
        // Control bytes serde must escape rather than pass through.
        "nul\u{0}byte",
        "cr\rlf\n",
        // Nested-quote soup plus a would-be envelope terminator.
        r#"a"b}}}{"jsonrpc":"2.0","method":"tools/call""#,
    ];
    for body in hostile {
        let call = op_mcp::parse_tool_call(&snapshot_tool_call(body))
            .unwrap_or_else(|| panic!("hostile body must still parse as a call: {body:?}"));
        assert_eq!(call.tool, SNAPSHOT_TOOL, "tool name moved: {body:?}");
        assert_eq!(
            call.arguments.keys().collect::<Vec<_>>(),
            vec!["snapshot"],
            "extra argument keys appeared: {body:?}"
        );
        assert_eq!(
            call.arguments.get("snapshot").map(String::as_str),
            Some(body),
            "snapshot argument did not survive byte-exact: {body:?}"
        );
    }
}

#[test]
fn rest_reply_embeds_the_tool_result_object() {
    let response = r#"{"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"{\"wrote\":\"true\",\"nodeCount\":\"12\"}"}]}}"#;
    let (status, body) = rest_reply(response);
    assert_eq!(status, "200 OK");
    let body: serde_json::Value = serde_json::from_str(&body).expect("valid REST reply");
    assert_eq!(body["ok"], true);
    assert_eq!(body["result"]["nodeCount"], "12");
}

#[test]
fn rest_reply_maps_a_tool_failure_to_400() {
    let response = r#"{"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"snapshot must not be empty"}],"isError":true}}"#;
    let (status, body) = rest_reply(response);
    assert_eq!(status, "400 Bad Request");
    assert!(body.contains(r#""ok":false"#), "{body}");
    assert!(body.contains("snapshot must not be empty"), "{body}");
}

#[test]
fn rest_reply_maps_a_json_rpc_error_to_400() {
    let response = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}}"#;
    let (status, body) = rest_reply(response);
    assert_eq!(status, "400 Bad Request");
    assert!(body.contains("parse error"), "{body}");
}

#[test]
fn rest_reply_reports_an_unreadable_reply_as_a_server_fault() {
    let (status, body) = rest_reply("");
    assert_eq!(status, "500 Internal Server Error");
    assert!(body.contains(r#""ok":false"#), "{body}");
}

const INGEST_SNAPSHOT: &str = r#"{"version":1,"source":"https://example.com/","title":"Example","viewport":{"width":800,"height":600},"root":{"kind":"element","tag":"body","rect":{"x":0,"y":0,"w":800,"h":600},"styles":{"background-color":"rgb(255, 255, 255)"},"children":[{"kind":"element","tag":"div","rect":{"x":10,"y":10,"w":100,"h":40},"styles":{"background-color":"rgb(0, 0, 0)"},"children":[]}]}}"#;

struct IngestMockStream {
    input: std::io::Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl std::io::Read for IngestMockStream {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        std::io::Read::read(&mut self.input, buf)
    }
}

impl std::io::Write for IngestMockStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.output.extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Drive a real POST through `serve_connection` to the snapshot ingest route
/// while a mock UI pump serves Snapshot and applies (or refuses) Apply using
/// the same epoch gate as `McpLiveServer::pump`. `switch_document_midflight`
/// simulates the user opening another document after Snapshot is served but
/// before Apply arrives on the UI pump.
fn run_ingest_with_optional_midflight_switch(
    switch_document_midflight: bool,
) -> (String, Option<u64>) {
    use std::io::Cursor;
    use std::sync::mpsc;

    let (req_tx, req_rx) = mpsc::channel::<UiRequest>();
    let (observed_tx, observed_rx) = mpsc::channel::<Option<u64>>();
    let shared_current_path = Arc::new(Mutex::new(Some(std::path::PathBuf::from(
        "/tmp/ingest-a.op",
    ))));
    let shared_epoch = Arc::new(AtomicU64::new(100));
    let ui_paths = Arc::clone(&shared_current_path);
    let ui_epoch = Arc::clone(&shared_epoch);

    let ui = thread::spawn(move || {
        let mut live_doc = EditorState::starter();
        for _ in 0..8 {
            let Ok(request) = req_rx.recv_timeout(Duration::from_secs(5)) else {
                break;
            };
            match request {
                UiRequest::Snapshot { ack } => {
                    let _ = ack.send(live_doc.clone());
                    if switch_document_midflight {
                        *ui_paths.lock().expect("path lock") =
                            Some(std::path::PathBuf::from("/tmp/ingest-b.op"));
                        ui_epoch.fetch_add(1, Ordering::AcqRel);
                        live_doc = EditorState::new();
                    }
                }
                UiRequest::Apply {
                    expected_epoch,
                    cmd,
                    ack,
                    ..
                } => {
                    let _ = observed_tx.send(expected_epoch);
                    // Same epoch gate as McpLiveServer::pump.
                    let allowed = expected_epoch == Some(ui_epoch.load(Ordering::Acquire));
                    let before_len = live_doc.active_children().len();
                    if allowed {
                        let _ = live_doc.apply(cmd);
                    }
                    let _ = ack.send(ApplyAck { applied: allowed });
                    if switch_document_midflight {
                        assert!(!allowed, "switched document epoch must refuse apply");
                        assert_eq!(
                            live_doc.active_children().len(),
                            before_len,
                            "stale ingest must not mutate the switched document"
                        );
                    }
                    break;
                }
                _ => {}
            }
        }
    });

    let request_thread = thread::spawn(move || {
        let admission = LiveAdmission::new("tok".to_string(), 51234);
        let stateful_lock = Mutex::new(());
        let quit_flag = AtomicBool::new(false);
        let wake_ui: UiWake = Arc::new(|| {});
        let client_identity = Mutex::new(None);
        let raw = format!(
            "POST {SNAPSHOT_INGEST_PATH} HTTP/1.1\r\nHost: 127.0.0.1:51234\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{INGEST_SNAPSHOT}",
            INGEST_SNAPSHOT.len()
        );
        let mut stream = IngestMockStream {
            input: Cursor::new(raw.into_bytes()),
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
        .expect("serve snapshot ingest");
        String::from_utf8_lossy(&stream.output).into_owned()
    });

    let response = request_thread.join().expect("request thread");
    ui.join().expect("ui thread");
    let observed = observed_rx.try_recv().ok().flatten();
    (response, observed)
}

#[test]
fn snapshot_ingest_passes_routing_epoch_and_rejects_after_document_switch() {
    let (response, observed_epoch) = run_ingest_with_optional_midflight_switch(true);
    assert_eq!(
        observed_epoch,
        Some(100),
        "snapshot ingest must pass the epoch captured at routing time (not None)"
    );
    assert!(
        response.starts_with("HTTP/1.1 400") && response.contains(r#""ok":false"#),
        "stale snapshot ingest must surface a failure: {response}"
    );

    let (ok_response, ok_epoch) = run_ingest_with_optional_midflight_switch(false);
    assert_eq!(
        ok_epoch,
        Some(100),
        "unchanged document still routes with its epoch"
    );
    assert!(
        ok_response.starts_with("HTTP/1.1 200") && ok_response.contains(r#""ok":true"#),
        "non-stale snapshot ingest applies normally: {ok_response}"
    );
}
