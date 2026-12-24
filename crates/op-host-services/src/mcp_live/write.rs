//! Applying one MCP write on the UI thread.
//!
//! In a shared document every write is its own captured edit, so the client
//! only hears "applied" once the session accepted it.

use super::*;

pub(super) struct PendingWrite {
    pub(super) tool_name: String,
    pub(super) cmd: EditorCommand,
    /// Live-document epoch captured when the connection thread routed this
    /// call. Checked here (not only at dequeue time) so a write retried from
    /// `self.waiting` is also rejected if the document changed while it waited.
    pub(super) expected_epoch: Option<u64>,
    pub(super) ack: SyncSender<ApplyAck>,
    pub(super) since: Instant,
}

impl McpLiveServer {
    /// Whether a write is waiting for the shared document to be free.
    pub fn has_waiting_writes(&self) -> bool {
        !self.waiting.is_empty()
    }

    pub(super) fn apply_write(
        &mut self,
        write: PendingWrite,
        editor: &mut impl BackgroundEditor,
        outcome: &mut McpPumpOutcome,
    ) {
        // Switching documents while this write waited makes its target stale.
        if write
            .expected_epoch
            .is_some_and(|expected| self.document_epoch.load(Ordering::Acquire) != expected)
        {
            eprintln!(
                "openpencil-desktop mcp: rejected stale live apply — document epoch changed since routing"
            );
            let _ = write.ack.send(ApplyAck { applied: false });
            return;
        }
        // The client gave up on this one; applying it now would surprise it.
        if write.since.elapsed() >= UI_ACK_TIMEOUT {
            return;
        }
        // A write behind one that is still waiting waits too.
        let edit = match self.waiting.is_empty() {
            true => editor.open(),
            false => BackgroundEdit::Busy,
        };
        if edit == BackgroundEdit::Busy {
            self.waiting.push(write);
            return;
        }
        let PendingWrite {
            tool_name,
            cmd,
            ack,
            ..
        } = write;
        let state = editor.state();
        if let Err(reason) = CollabGatePolicy::from(&state.editor_ui.collab)
            .check_command(&cmd, CollabEditSource::Mcp)
        {
            state.editor_ui.collab.set_notice(
                reason.notice_kind(),
                crate::design_agent_tools::reveal_now_millis(),
            );
            editor.close(edit);
            let _ = ack.send(ApplyAck { applied: false });
            outcome.repaint = true;
            return;
        }
        let layout_dirty = command_invalidates_layout(&cmd);
        // Snapshot BEFORE apply, only for the one tool the canvas radar-scan
        // cares about: `design_agent_tools::should_register_batch_reveals`
        // gates the in-app design loop the same way, since every other write
        // is a targeted property tweak, not a "generation".
        let ids_before = (tool_name == "batch_design")
            .then(|| crate::design_agent_tools::collect_active_node_ids(state));
        let repair_scope = crate::mcp_serve::mobile_repair_scope(&tool_name, state);
        let applied = crate::mcp_serve::apply_tool_edit(state, cmd);
        let repaired =
            applied && crate::mcp_serve::run_write_repairs_after_apply(state, &repair_scope);
        let kept = editor.close(edit);
        if let (true, true, Some(ids_before)) = (applied, kept, ids_before) {
            self.register_mcp_generation(&ids_before, editor.state());
        }
        let _ = ack.send(ApplyAck {
            applied: applied && kept,
        });
        if applied {
            outcome.repaint = true;
            outcome.layout_dirty |= layout_dirty || repaired;
        }
    }
}
