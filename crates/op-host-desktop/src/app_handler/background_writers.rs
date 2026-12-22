//! Per-frame work that can change the document without a gesture: assistant
//! turns, sub-agents, finished imports, pasted content and found images.

use op_collab_host::BackgroundEdit;

use crate::{chat_session, codegen_session, design_session, DesktopApp};
use crate::{figma_import_session, html_import_session};

impl DesktopApp {
    /// Run this frame's background work as one shared edit. While a gesture
    /// or an unconfirmed edit holds a shared document, it waits.
    pub(super) fn pump_background_writers(&mut self) {
        let edit = self.collab_runtime.open_background_edit(&mut self.host);
        if edit == BackgroundEdit::Busy {
            return;
        }
        self.pump_writers();
        if !(self.collab_runtime).close_background_edit(edit, &mut self.host) {
            self.redraw_dirty = true;
        }
    }

    /// Run `write` as one shared edit of its own. In the middle of a gesture
    /// it becomes part of that gesture's edit.
    pub(crate) fn with_shared_edit<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        let edit = self.collab_runtime.open_background_edit(&mut self.host);
        let result = write(self);
        if !(self.collab_runtime).close_background_edit(edit, &mut self.host) {
            self.request_redraw(true);
        }
        result
    }

    fn pump_writers(&mut self) {
        if self.drain_new_chat() {
            self.redraw_dirty = true;
        }
        if self.drain_stop_chat() {
            self.redraw_dirty = true;
        }
        if self.drain_close_chat_tab() {
            self.redraw_dirty = true;
        }
        // Pump in-flight AI chat deltas into this frame. The deltas
        // land in the tab the turn was bound to (MT.3 session-per-tab),
        // not whichever tab is active now.
        if chat_session::pump(
            &mut self.host,
            &mut self.current_chat,
            self.chat_running_tab,
            None,
            (self.viewport_width, self.viewport_height),
        ) {
            self.redraw_dirty = true;
        }
        // Update design-loop canvas indicators (frame glows + N/M
        // header) while an OPENPENCIL_DESIGN_AGENT_LOOP turn runs.
        crate::design_loop_indicator::pump_indicator(
            &mut self.design_loop_indicator,
            &self.current_chat,
            self.host.editor_state_mut(),
        );
        // Sub-agent design loops (Task 3.1): launch any specs the
        // parent loop just stashed via `spawn_agents`, then pump the
        // active sub SEQUENTIALLY. Runs AFTER `pump_indicator` so the
        // parent indicator teardown can't clobber the sub N/M count.
        // Borrow-clean: launch + pump each borrow `host` and
        // `sub_agents` separately (and `pump_sub_agents` takes the
        // active session out before pumping).
        if let Some(specs) = crate::sub_agent_session::take_pending_spawn() {
            // Guard against a parent calling `spawn_agents` a SECOND
            // time while batch A is still running: overwriting
            // `self.sub_agents` would drop batch A's in-flight sessions
            // and leak its active indicator epoch (forever-glow). The
            // nested guard only covers a sub re-spawning, not the
            // parent — so drop the re-spawn while a batch is live (the
            // stash is still consumed above, so it can't fire later).
            if self.sub_agents.is_empty() {
                self.sub_agents =
                    crate::sub_agent_session::launch_sub_agents(&mut self.host, specs);
                self.active_sub_agent = 0;
                if !self.sub_agents.is_empty() {
                    self.redraw_dirty = true;
                }
            }
        }
        if crate::sub_agent_session::pump_sub_agents(
            &mut self.host,
            &mut self.sub_agents,
            &mut self.active_sub_agent,
            self.chat_running_tab,
        ) {
            self.redraw_dirty = true;
        }
        // Drain a pending Cancel from the Code panel FIRST so a
        // canceled run is flagged before launch (a same-frame
        // Regenerate replaces it) and before pump (its remaining
        // deltas are dropped, never resurrecting the panel).
        if codegen_session::drain_codegen_cancel_request(&mut self.host, &mut self.current_codegen)
        {
            self.redraw_dirty = true;
        }
        // Launch a pending Generate / Regenerate from the Code
        // panel, then pump the in-flight codegen pipeline's
        // progress into `editor_state.codegen` this frame.
        if codegen_session::launch_codegen_if_pending(&mut self.host, &mut self.current_codegen) {
            self.redraw_dirty = true;
        }
        if codegen_session::pump(
            &mut self.host,
            &mut self.current_codegen,
            &mut self.codegen_results,
        ) {
            self.redraw_dirty = true;
        }
        if self.poll_design_md_generation() {
            self.redraw_dirty = true;
        }
        // Drain a pending Download / Export-Bundle from the Code
        // panel — pops a native save dialog + writes the file(s).
        if crate::codegen_export::drain_codegen_file_actions(&mut self.host, &self.codegen_results)
        {
            self.redraw_dirty = true;
        }
        // Drain a finished background `.fig` parse — applies
        // the imported document + clears the loading overlay
        // flag. Rebinds Git + window title on success
        // (matches the prior synchronous path's outcome).
        // Drain a finished Figma CLIPBOARD paste decode.
        if self.pump_figma_clipboard_paste() {
            self.redraw_dirty = true;
        }
        // Drain a finished HTML clipboard paste decode.
        if self.pump_html_clipboard_paste() {
            self.redraw_dirty = true;
        }
        if self.drain_preview_entry_figma_import_cancel() {
            self.redraw_dirty = true;
        }
        match figma_import_session::pump(
            &mut self.host,
            &mut self.current_figma_import,
            &mut self.current_path,
            self.window.as_ref(),
        ) {
            figma_import_session::PumpOutcome::CompletedOk
            | figma_import_session::PumpOutcome::CompletedSaved => {
                self.rebind_git_session_for_current_path();
                // The import installed a fresh `EditorState` whose
                // revision restarts at 0 AND whose node ids can
                // collide with ids from the document just replaced.
                // A gate-only invalidation isn't enough: stale
                // `in_flight`/`completed` node ids could suppress a
                // same-id target in the new document, or a
                // still-pending job could apply its stale result to
                // a same-id node once it resolves. `reset()` drops
                // the whole session (sets + in-flight jobs + the
                // scan gate) so the new document starts clean.
                self.image_search.reset();
                self.redraw_dirty = true;
            }
            figma_import_session::PumpOutcome::CompletedErr => {
                self.redraw_dirty = true;
            }
            figma_import_session::PumpOutcome::SelectionReady
            | figma_import_session::PumpOutcome::Cancelled => {
                self.redraw_dirty = true;
            }
            figma_import_session::PumpOutcome::StillPending
            | figma_import_session::PumpOutcome::Idle => {}
        }
        match html_import_session::pump(
            &mut self.host,
            &mut self.current_html_import,
            &mut self.current_path,
            self.window.as_ref(),
        ) {
            figma_import_session::PumpOutcome::CompletedOk
            | figma_import_session::PumpOutcome::CompletedSaved => {
                self.rebind_git_session_for_current_path();
                // Same fresh-EditorState reasoning as the Figma
                // pump above: drop stale image-search state.
                self.image_search.reset();
                self.redraw_dirty = true;
            }
            figma_import_session::PumpOutcome::CompletedErr => {
                self.redraw_dirty = true;
            }
            figma_import_session::PumpOutcome::SelectionReady
            | figma_import_session::PumpOutcome::Cancelled => {}
            figma_import_session::PumpOutcome::Idle
            | figma_import_session::PumpOutcome::StillPending => {}
        }
        // A failed subtask row's "Retry" click raised
        // `chat.pending_subtask_retry` — launch the single-subtask
        // worker (failed-subtask remediation, manual layer) before
        // this same frame's pump drains its first commands/progress.
        if self.launch_subtask_retry_if_pending() {
            self.redraw_dirty = true;
        }
        // Drain orchestrator apply requests + progress events
        // for any in-flight design turn (orchestrator runs off
        // the UI thread; `RemoteDocSink` forwards mutations
        // here each frame).
        if design_session::pump_commands(
            &mut self.host,
            &mut self.current_design,
            self.viewport_width,
            self.viewport_height,
        ) {
            self.redraw_dirty = true;
        }
        if design_session::pump_progress(
            &mut self.host,
            &mut self.current_design,
            self.chat_running_tab,
        ) {
            self.redraw_dirty = true;
        }
        // Update design-orchestrator canvas indicators (frame glows
        // + scan) — the `current_design` counterpart to
        // `pump_indicator` above. Runs AFTER `pump_commands` /
        // `pump_progress` so a same-frame turn-finish (which clears
        // `current_design`) is observed here, mirroring how
        // `pump_indicator` runs after `chat_session::pump`.
        crate::design_loop_indicator::pump_design_session_indicator(
            &mut self.design_session_indicator,
            &self.current_design,
            self.host.editor_state_mut(),
            self.chat_running_tab,
        );
        // Each pump retires its session when the turn finishes — once
        // no chat / design / sub-agent run remains in flight, the tab
        // binding is stale, so clear it (a fresh turn re-captures the
        // active tab at launch).
        let all_idle = self.current_chat.is_none()
            && self.current_design.is_none()
            && self.sub_agents.is_empty();
        if all_idle {
            self.chat_running_tab = None;
        }
        // The generation workspace: refresh boards / selection / camera
        // every frame it is live, and on the idle edge resolve the
        // phase (Done with ≥1 board, Failed otherwise) through the
        // epoch fence — a stopped turn's late edges must not repaint.
        {
            let agents_running = {
                let chat = &self.host.editor_state().chat;
                chat.agents_running != (0, 0)
                    || crate::workspace_phase::assistant_streaming(self.host.editor_state())
            };
            // A brief that Home queued but the launcher has not drained
            // yet owns no session, so `all_idle` is true while the run
            // has not started. Settling there judged the run before it
            // ever ran (measured 2026-09-13: 失败 appeared within a
            // second of 开始设计, over a page the run had not touched).
            let awaiting_launch = crate::workspace_phase::awaiting_launch(self.host.editor_state());
            let generating = !all_idle || agents_running || awaiting_launch;
            if self.host.pump_workspace_generation(
                self.viewport_width,
                self.viewport_height,
                generating,
            ) {
                self.host.mark_editor_state_dirty();
                self.redraw_dirty = true;
            }
            if all_idle
                && !awaiting_launch
                && self.host.editor_state().editor_ui.workspace.active
                && self.host.editor_state().editor_ui.workspace.phase
                    == op_editor_core::WorkspacePhase::Generating
            {
                let boards = crate::workspace_phase::produced_board_count(self.host.editor_state());
                let epoch = self.host.editor_state().editor_ui.workspace.run_epoch;
                if self.host.settle_workspace_idle_edge(
                    epoch,
                    boards,
                    crate::workspace_phase::last_assistant_failed(self.host.editor_state()),
                    self.viewport_width,
                    self.viewport_height,
                ) {
                    self.host.mark_editor_state_dirty();
                    self.redraw_dirty = true;
                }
            }
        }
        // Starter ghost: painted from the moment a design prompt
        // clears the blank starter until the generated design's root
        // lands (or the turn dies with nothing produced).
        let session_running = self.current_chat.is_some() || self.current_design.is_some();
        self.persist_connection_changes();
        self.persist_ui_pref_changes();
        if crate::chat_session::reconcile_starter_ghost(
            self.host.editor_state_mut(),
            session_running,
        ) {
            self.host.mark_editor_state_dirty();
            self.redraw_dirty = true;
        }
        // Background image search: hand the session the selected chat
        // provider for its relevance judge until one sticks (env judge wins
        // when configured; see `ImageSearchSession::ensure_judge`). A
        // provider configured mid-session is still picked up until the
        // first search actually spawns.
        if !self.image_search.judge_resolved() {
            if let Some(provider) = chat_session::provider_for_selected_model(&self.host) {
                let model = chat_session::selected_cli_model_id(&self.host);
                self.image_search
                    .ensure_judge(Some(std::sync::Arc::from(provider)), model);
            }
        }
        if self.image_search.pump_canvas(&mut self.host) {
            self.host.mark_editor_state_dirty();
            self.redraw_dirty = true;
        }
        // Property-panel image section: asset check + Search /
        // Generate popover jobs.
        if self.image_panel.pump(&mut self.host, &self.current_path) {
            self.redraw_dirty = true;
        }
    }
}
