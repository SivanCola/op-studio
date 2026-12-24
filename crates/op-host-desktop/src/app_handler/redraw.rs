//! The `RedrawRequested` frame pump for `DesktopApp` — worker drains,
//! indicator updates, paint and the next-wake schedule. Carved out of
//! the `app_handler.rs` spine to keep it under the 800-line cap; pure
//! code motion.

use crate::{chat_session, figma_import_session, frame, DesktopApp};
use std::time::{Duration, Instant};
use winit::event_loop::ActiveEventLoop;

impl DesktopApp {
    /// Drain the preview-entry-only Figma cancel before the worker pump.
    ///
    /// Preview owns this one transient file action. Other queued file
    /// actions must stay in place for the normal pointer / keyboard drains.
    pub(crate) fn drain_preview_entry_figma_import_cancel(&mut self) -> bool {
        if !matches!(
            self.host.editor_state().editor_ui.pending_file_action,
            Some(op_editor_core::FileAction::FinishFigmaImport(
                op_editor_core::FigmaImportSelection::Cancel
            ))
        ) {
            return false;
        }
        self.host.editor_state_mut().editor_ui.pending_file_action = None;
        figma_import_session::cancel(&mut self.host, &mut self.current_figma_import);
        true
    }

    /// Returns `false` when the frame bailed before doing any work (no
    /// render context yet) — the dispatcher then skips its post-event
    /// epilogue, exactly as the inlined `return` did.
    pub(super) fn on_redraw_requested(&mut self, event_loop: &ActiveEventLoop) -> bool {
        let now_ms = self.clock_start.elapsed().as_millis() as u64;
        if !self.host.editor_state().page_groups.is_empty() {
            crate::window_state::sync_page_groups(
                self.host.editor_state_mut(),
                self.current_path.as_deref(),
            );
        }
        if self
            .audio_preview
            .poll(&mut self.host, self.mcp_wake_proxy.clone(), now_ms)
        {
            self.redraw_dirty = true;
        }
        if crate::voiceover_host::drain(self) {
            self.redraw_dirty = true;
        }
        if self.drain_video() {
            self.redraw_dirty = true;
        }
        crate::prompt_center_store::flush_user_prompts_if_dirty(&mut self.host);
        // Preview `copy` effects delivered during the previous paint (a
        // chained copy after a toast, say) land here.
        if let Some(text) = self.host.editor_state_mut().chat.pending_copy_text.take() {
            crate::clipboard::set_text(&text);
        }
        if self.renderer.is_none() && !self.try_init_render_context(event_loop) {
            self.redraw_pending = false;
            self.redraw_dirty = true;
            return false;
        }
        // Auth and catalog invalidation must precede every queued AI launch
        // and result pump so an expired Hosted selection cannot adopt fallback.
        if self.poll_auth_flow() {
            self.redraw_dirty = true;
        }
        if self.collab_runtime.refresh_availability(&mut self.host) {
            self.redraw_dirty = true;
        }
        let collaboration_transition_pending = matches!(
            self.host
                .editor_state()
                .editor_ui
                .collab
                .pending_action
                .as_ref(),
            Some(
                op_editor_core::CollabUiAction::Start
                    | op_editor_core::CollabUiAction::StartLan
                    | op_editor_core::CollabUiAction::JoinDiscovered { .. }
                    | op_editor_core::CollabUiAction::JoinAddress { .. }
                    | op_editor_core::CollabUiAction::Retry
            )
        );
        let collaboration_transition_ready = if collaboration_transition_pending {
            self.settle_document_io_before_collaboration();
            self.settle_git_before_collaboration_transition()
        } else {
            true
        };
        // A press that queues an action also opens the gesture's local-edit
        // capture, and the session's document actor refuses to activate a
        // peer (or run any other document transition) while that capture is
        // open. Draining here would turn every in-panel approval into a
        // spurious failure, so wait for the matching release — which finishes
        // the capture and requests another frame.
        if collaboration_transition_ready
            && !self.collab_runtime.local_edit_in_flight()
            && self.collab_runtime.drain_ui_action(&mut self.host)
        {
            self.redraw_dirty = true;
        }
        if self.collab_runtime.take_save_as_fork_request() {
            self.request_background_save_as();
            self.redraw_dirty = true;
        }
        if self.collab_runtime.poll(&mut self.host) {
            self.redraw_dirty = true;
        }
        for status in self.collab_runtime.drain_status_events() {
            eprintln!("[collab] {status:?}");
        }
        let collab_cursor = self.host.canvas_doc_point(
            self.cursor_x,
            self.cursor_y,
            self.viewport_width,
            self.viewport_height,
        );
        if self
            .collab_runtime
            .publish_local_presence(&mut self.host, collab_cursor)
        {
            self.redraw_dirty = true;
        }
        // Route any accessibility action requests (#67) from the
        // screen reader back into host state before painting, so a
        // Focus / activation reflects in this frame.
        if let Some(a11y) = self.a11y.as_mut() {
            let actions = a11y.drain_actions();
            for action in actions {
                if self.host.apply_a11y_action(action.target, action.is_focus) {
                    self.redraw_dirty = true;
                }
            }
        }
        self.pump_background_writers();
        // Drain paint-recorded remote image misses → spawn
        // fetches; store landed bytes into the painter's
        // shared cache so this frame (or the next) draws them.
        if self.remote_images.pump() {
            self.redraw_dirty = true;
        }
        if self.collab_avatars.pump() {
            self.redraw_dirty = true;
        }
        if let Some(store) = self.renderer.as_mut().map(|renderer| {
            use op_host_native::DesktopSurface as _;
            renderer.decoded_images_mut()
        }) {
            if self.image_decodes.pump(store) {
                self.redraw_dirty = true;
            }
        }
        // Drain background model discovery once it lands.
        if self.model_probe.poll_into(self.host.editor_state_mut()) {
            self.host.mark_editor_state_dirty();
            self.redraw_dirty = true;
        }
        // #20 theme presets — persist the app-level preset
        // list when a save / delete / rename marked it dirty.
        crate::theme_preset_host::persist_if_dirty(self.host.editor_state_mut());
        if self.drain_iconify_picker() {
            self.redraw_dirty = true;
        }
        // Drain the connect-time provider probe (Settings →
        // Agents → Connect) — spawn requested probes, land
        // finished ones into agent_settings + the model
        // catalog.
        if self.drain_provider_connect() {
            self.redraw_dirty = true;
        }
        // Drain the Workbench image-gen status probe (Settings →
        // Images → Test) — spawn the requested probe, land the
        // finished one into the profile's test status.
        if self.drain_image_gen_test() {
            self.redraw_dirty = true;
        }
        // Drain the document a Studio Home brief replaced: the new design
        // starts untitled and unsaved work is kept as a rescue copy.
        if self.drain_replaced_home_document() {
            self.redraw_dirty = true;
        }
        if self.drain_acp_agent_connect() {
            self.redraw_dirty = true;
        }
        // Keep the ACP quick-add rows' install hints truthful for as long
        // as the settings modal is on screen.
        {
            let open = self.host.editor_state().editor_ui.agent_settings_open;
            if crate::acp_agent_probe_host::refresh_acp_preset_availability(
                &mut self.host.editor_state_mut().editor_ui.agent_settings,
                open,
            ) {
                self.redraw_dirty = true;
            }
        }
        // Drain picker-open built-in HTTP catalogs. Core rejects results whose
        // target generation or credential fingerprint changed in flight.
        if self.drain_builtin_model_refresh() {
            self.redraw_dirty = true;
        }
        // Drain the background auto-update probe.
        if self.poll_update_probe() {
            self.redraw_dirty = true;
        }
        // Drain a finished background `git pull`.
        if self.poll_git_pull_job() {
            self.redraw_dirty = true;
        }
        // Drain a finished background `git push`.
        if self.poll_git_push_job() {
            self.redraw_dirty = true;
        }
        // Drain a finished background Git status query.
        if self.poll_git_status_job() {
            self.redraw_dirty = true;
        }
        // Drain a finished background Git diff.
        if self.poll_git_diff_job() {
            self.redraw_dirty = true;
        }
        // Drain a finished background `git clone`.
        if self.poll_git_clone_job() {
            self.redraw_dirty = true;
        }
        // Drain live MCP requests. Write tools must apply on the
        // UI-owned EditorState so canvas state, history and
        // selection stay canonical.
        if self.poll_mcp_server() {
            self.redraw_dirty = true;
        }
        // A token-authed `op stop` asked the live MCP server to quit
        // — exit the event loop cleanly (runs `exiting()`, saving
        // window state + settings and removing the discovery file).
        if self.mcp_shutdown_requested() {
            // Finalize-lifecycle invariant (0718-1-k3-1 postmortem)
            // — see `chat_session::finalize_design_session_if_needed`'s
            // doc comment.
            chat_session::finalize_design_session_if_needed(
                &mut self.host,
                &self.current_chat,
                "teardown-backstop",
            );
            event_loop.exit();
        }
        // Keep an open Git panel fresh against external repo
        // changes — re-request a snapshot at most every 2 s.
        // The query runs on a worker thread, so this never
        // blocks the UI, however large the repository.
        if self.host.editor_state().editor_ui.git_panel.open
            && self.last_git_refresh.elapsed() >= Duration::from_secs(2)
        {
            self.last_git_refresh = Instant::now();
            self.refresh_git_panel();
        }
        // Refresh the fullscreen flag every frame — the
        // macOS fullscreen-exit transition can land its
        // final `Resized` before `window.fullscreen()`
        // flips, so the `Resized` handler alone could miss
        // the exit. Polling here self-corrects so the
        // TopBar's traffic-light reservation is restored.
        let fullscreen = self
            .window
            .as_ref()
            .is_some_and(|w| w.fullscreen().is_some());
        if self.host.editor_state().editor_ui.window_fullscreen != fullscreen {
            self.host.editor_state_mut().editor_ui.window_fullscreen = fullscreen;
            self.host.mark_editor_state_dirty();
            self.redraw_dirty = true;
        }
        #[cfg(target_os = "windows")]
        if self.host.editor_state().editor_ui.window_maximized != self.win_maximized {
            self.host.editor_state_mut().editor_ui.window_maximized = self.win_maximized;
            self.host.mark_editor_state_dirty();
            self.redraw_dirty = true;
        }
        let should_paint = self.prepare_redraw();
        if should_paint {
            self.refresh_host_clock();
            let mut painted = false;
            // `OP_SLOW_FRAME_LOG=1` prints every paint slower
            // than ~2 frames with pan-cache attribution, so a
            // felt stutter can be pinned to blit / scroll /
            // full-paint work on a live session.
            let slow_log = std::env::var_os("OP_SLOW_FRAME_LOG").is_some();
            let frame_start = slow_log.then(Instant::now);
            let stats_before = slow_log.then(|| self.host.pan_cache_stats());
            if let Some(renderer) = self.renderer.as_mut() {
                painted = frame::paint(
                    renderer,
                    &mut self.host,
                    self.viewport_width,
                    self.viewport_height,
                );
            }
            if let (Some(start), Some((blits0, scrolls0, builds0))) = (frame_start, stats_before) {
                let elapsed = start.elapsed();
                if elapsed.as_millis() >= 32 {
                    let (blits, scrolls, builds) = self.host.pan_cache_stats();
                    eprintln!(
                        "[slow-frame] {:>4}ms degrade={} blit={} scroll={} build={}",
                        elapsed.as_millis(),
                        self.host.interaction_degrade_active(),
                        blits - blits0,
                        scrolls - scrolls0,
                        builds - builds0,
                    );
                }
            }
            if painted {
                let page = self.active_page_paint_identity();
                if self.last_painted_page.as_ref() != Some(&page) {
                    self.last_painted_page = Some(page);
                    crate::heap_pressure::schedule_relief("page first paint");
                }
            } else {
                // Keep the redraw pending so the next wake or un-occlusion
                // retries presenting once the swapchain is ready.
                self.redraw_dirty = true;
            }
            // Paint publishes exact input geometry. Refresh the OS
            // candidate anchor now, before any future Preedit event.
            self.sync_native_ime();
            // Republish the accessibility tree alongside the
            // painted frame so the screen reader's view tracks
            // the visible editor state (#67). The tree build
            // (including the O(nodes) `LayerPanel` walk) is
            // deferred into this closure, which `DesktopA11y`
            // only invokes from inside `update_if_active` — i.e.
            // only when assistive tech is actually attached, so
            // ordinary painted frames skip the walk entirely.
            if let Some(a11y) = self.a11y.as_mut() {
                let viewport_width = self.viewport_width;
                let viewport_height = self.viewport_height;
                let host = &mut self.host;
                a11y.push(move || host.accessibility_tree_update(viewport_width, viewport_height));
            }
        }
        self.schedule_next_wake(event_loop);
        true
    }
}
