//! Document-epoch guards for live MCP applies, including queued writes.

use super::tests::fresh_mcp_server;
use super::*;

#[test]
fn set_current_path_bumps_document_epoch_only_when_active_document_changes() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    drop(req_tx);
    let mut server = fresh_mcp_server(req_rx, stop_tx);
    let epoch0 = server.current_document_epoch();

    server.set_current_path(None);
    assert_eq!(
        server.current_document_epoch(),
        epoch0,
        "re-publishing None does not bump the epoch"
    );

    let a = PathBuf::from("/tmp/op-epoch-a.op");
    let b = PathBuf::from("/tmp/op-epoch-b.op");
    server.set_current_path(Some(a.clone()));
    let epoch_a = server.current_document_epoch();
    assert!(epoch_a > epoch0);

    server.set_current_path(Some(a));
    assert_eq!(
        server.current_document_epoch(),
        epoch_a,
        "re-publishing the same path does not bump the epoch"
    );

    server.set_current_path(Some(b));
    assert!(server.current_document_epoch() > epoch_a);

    // Host-driven replacement without a path change (e.g. New on untitled).
    let epoch_before_host = server.current_document_epoch();
    server.sync_host_document_epoch(42);
    assert!(server.current_document_epoch() > epoch_before_host);
    let epoch_synced = server.current_document_epoch();
    server.sync_host_document_epoch(42);
    assert_eq!(
        server.current_document_epoch(),
        epoch_synced,
        "re-syncing the same host epoch does not bump again"
    );
}

#[test]
fn pump_rejects_stale_apply_after_document_switch_and_accepts_current_epoch() {
    let (apply_tx, apply_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    let mut server = fresh_mcp_server(apply_rx, stop_tx);
    server.set_current_path(Some(PathBuf::from("/tmp/op-doc-a.op")));
    let routing_epoch = server.current_document_epoch();

    // User switches to document B on the UI thread after routing completed.
    server.set_current_path(Some(PathBuf::from("/tmp/op-doc-b.op")));

    let mut state = EditorState::new();
    state.selection.anchor = op_editor_core::NodeId::new("n1");
    state.selection.set = vec![op_editor_core::NodeId::new("n1")];

    let (ack_tx, ack_rx) = mpsc::sync_channel(1);
    apply_tx
        .send(UiRequest::Apply {
            tool_name: "clear_selection".to_string(),
            cmd: EditorCommand::ClearSelection,
            expected_epoch: Some(routing_epoch),
            ack: ack_tx,
        })
        .expect("queue stale apply");
    let outcome = server.pump(&mut state);
    let ack = ack_rx.recv_timeout(Duration::from_secs(1)).expect("ack");
    assert!(!ack.applied, "stale epoch must not apply to document B");
    assert!(
        !outcome.repaint,
        "rejected apply does not trigger a repaint"
    );
    assert!(
        !state.selection.set.is_empty(),
        "document B selection was not mutated by a stale apply"
    );

    // A request routed at the CURRENT epoch still applies normally.
    let (fresh_tx, fresh_rx) = mpsc::sync_channel(1);
    let current_epoch = server.current_document_epoch();
    apply_tx
        .send(UiRequest::Apply {
            tool_name: "clear_selection".to_string(),
            cmd: EditorCommand::ClearSelection,
            expected_epoch: Some(current_epoch),
            ack: fresh_tx,
        })
        .expect("queue current apply");
    let outcome = server.pump(&mut state);
    assert!(
        fresh_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("fresh ack")
            .applied
    );
    assert!(outcome.repaint);
    assert!(state.selection.set.is_empty());
}

#[test]
fn pump_rejects_queued_pending_write_whose_epoch_advanced_before_retry() {
    let (req_tx, req_rx) = mpsc::channel();
    let (stop_tx, _stop_rx) = mpsc::channel();
    drop(req_tx);
    let mut server = fresh_mcp_server(req_rx, stop_tx);
    server.set_current_path(Some(PathBuf::from("/tmp/op-queued-a.op")));
    let routing_epoch = server.current_document_epoch();

    // Simulate a write parked in `self.waiting` (e.g. behind a busy shared
    // session). It must NOT go through the immediate `Apply` arm again.
    let (stale_tx, stale_rx) = mpsc::sync_channel(1);
    server.waiting.push(PendingWrite {
        tool_name: "clear_selection".to_string(),
        cmd: EditorCommand::ClearSelection,
        expected_epoch: Some(routing_epoch),
        ack: stale_tx,
        since: Instant::now(),
    });

    // Switch documents while the write is still queued, before retry.
    server.set_current_path(Some(PathBuf::from("/tmp/op-queued-b.op")));

    let mut state = EditorState::new();
    state.selection.anchor = op_editor_core::NodeId::new("n1");
    state.selection.set = vec![op_editor_core::NodeId::new("n1")];

    let outcome = server.pump(&mut state);
    assert!(server.waiting.is_empty(), "stale write is not re-queued");
    assert!(
        !stale_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("queued write ack")
            .applied,
        "queued write from an older document epoch must reply applied: false"
    );
    assert!(!outcome.repaint, "rejected queued write does not repaint");
    assert!(
        !state.selection.set.is_empty(),
        "queued stale write must not mutate the new document"
    );

    // Control: a queued write carrying the CURRENT epoch still applies on retry.
    let (fresh_tx, fresh_rx) = mpsc::sync_channel(1);
    server.waiting.push(PendingWrite {
        tool_name: "clear_selection".to_string(),
        cmd: EditorCommand::ClearSelection,
        expected_epoch: Some(server.current_document_epoch()),
        ack: fresh_tx,
        since: Instant::now(),
    });
    let outcome = server.pump(&mut state);
    assert!(server.waiting.is_empty());
    assert!(
        fresh_rx
            .recv_timeout(Duration::from_secs(1))
            .expect("fresh queued ack")
            .applied
    );
    assert!(outcome.repaint);
    assert!(state.selection.set.is_empty());
}
