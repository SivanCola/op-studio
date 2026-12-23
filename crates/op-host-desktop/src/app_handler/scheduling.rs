//! Event-loop scheduling + render-context bring-up for `DesktopApp`.
//! Carved out of the `app_handler.rs` spine to keep it under the
//! 800-line cap; pure code motion, no behavior change.

use crate::{figma_import_session, git_jobs, DesktopApp, INITIAL_VIEWPORT_H, INITIAL_VIEWPORT_W};
use op_host_native::{DesktopRenderer, DesktopSurface as _, DesktopSurfaceError};
use std::time::{Duration, Instant};
use winit::event::StartCause;
use winit::event_loop::{ActiveEventLoop, ControlFlow};

fn render_surface_not_ready(err: &DesktopSurfaceError) -> bool {
    err.is_surface_not_ready()
}

/// Minimum delay before retrying an animation deadline that has already
/// elapsed without a paint consuming it (e.g. a slide-thumbnail debounce or
/// post-render wake while redraw is suppressed or skipped). Re-arming
/// `ControlFlow::WaitUntil` with an already-past `Instant` makes winit fire
/// the timer immediately on every loop turn.
const EXPIRED_ANIMATION_RETRY_MS: u64 = 16;

fn animation_wake_instant(clock_start: Instant, now: Instant, deadline_ms: u64) -> Instant {
    let deadline = clock_start + Duration::from_millis(deadline_ms);
    if deadline > now {
        deadline
    } else {
        now + Duration::from_millis(EXPIRED_ANIMATION_RETRY_MS)
    }
}

/// Pop a native error dialog when the graphics render context can't be
/// built, so a fatal graphics-init failure is visible instead of a
/// silent flash-exit. This matters most on Windows: the binary is a GUI
/// subsystem app (`windows_subsystem = "windows"`) with no attached
/// console, so `eprintln!` / tracing-to-stderr produce no output on a
/// double-click launch. Bilingual EN/中文 body — the failure happens
/// before the editor locale is meaningfully in play, and it must read
/// for the affected users (typically machines with a missing/old GPU
/// driver or a software-only OpenGL renderer).
fn show_gpu_init_error_dialog(err: &DesktopSurfaceError) {
    let body = format!(
        "OP Studio could not initialize the graphics (OpenGL) backend and has to close.\n\
         无法初始化图形 (OpenGL) 渲染引擎，程序即将退出。\n\n\
         This usually means the GPU driver is missing or too old, or the machine only \
         has a software renderer (common on virtual machines / remote desktop).\n\
         通常是显卡驱动缺失或过旧，或运行在只有软件渲染的环境（虚拟机 / 远程桌面）。\n\n\
         Please update your graphics driver and try again.\n\
         请更新显卡驱动后重试。\n\n\
         Details: {err}"
    );
    crate::message_dialog::alert(
        "OP Studio — Graphics initialization failed / 图形初始化失败",
        &body,
        rfd::MessageLevel::Error,
    );
}

impl DesktopApp {
    pub(super) fn refresh_host_clock(&mut self) {
        let now_ms = self.clock_start.elapsed().as_millis() as u64;
        self.host.set_now_ms(now_ms);
        if self.host.pump_preview() {
            self.request_redraw(true);
        }
    }

    /// Next wake instant on a fixed `period_ms` grid anchored at
    /// `clock_start`. Consecutive loop turns inside one period produce
    /// the SAME instant, so casement's `EventLoopWaker::start_at`
    /// dedup skips the CFRunLoop timer re-arm — a sliding
    /// `Instant::now() + period` deadline re-armed the OS timer on
    /// every loop turn (measured ~40% of the main thread during a
    /// gesture on a 38k-node document).
    pub(super) fn periodic_wake_instant(&self, period_ms: u64) -> Instant {
        let elapsed = self.clock_start.elapsed().as_millis() as u64;
        self.clock_start + Duration::from_millis(((elapsed / period_ms) + 1) * period_ms)
    }

    /// Choose the event loop's next wake based on active work. Called
    /// at the end of every painted frame AND after a timed wake that
    /// produced no redraw — leaving an elapsed `WaitUntil` in place
    /// made casement re-fire it immediately, spinning the loop at
    /// full speed until the next real event.
    pub(super) fn schedule_next_wake(&mut self, event_loop: &ActiveEventLoop) {
        event_loop.set_control_flow(self.next_wake_control_flow());
    }

    pub(super) fn next_wake_control_flow(&self) -> ControlFlow {
        if let Some(deadline) = self.collab_runtime.next_presence_deadline() {
            return ControlFlow::WaitUntil(deadline);
        }
        // Until the first frame actually presents (e.g. macOS CAMetalLayer
        // starts occluded during launch), or while a streaming/drag worker is
        // active, wake at ~30 fps to retry presentation or animate progress.
        if self.last_painted_page.is_none()
            || self.pending_render_context_init
            || self.current_chat.is_some()
            || self.current_design.is_some()
            || self.current_codegen.is_some()
            || self.current_design_md.is_some()
            || !self.sub_agents.is_empty()
            // Poll the drag position while an image file hovers the window.
            || self.hovered_image_drop
        {
            ControlFlow::WaitUntil(self.periodic_wake_instant(33))
        } else if self
            .current_figma_import
            .as_ref()
            .is_some_and(figma_import_session::FigmaImportSession::is_worker_pending)
            || self.current_html_import.is_some()
            || self.pending_figma_paste.is_some()
            || self.pending_html_paste.is_some()
        {
            ControlFlow::WaitUntil(self.periodic_wake_instant(100))
        } else if let Some(deadline_ms) = self.host.next_animation_deadline_ms() {
            ControlFlow::WaitUntil(animation_wake_instant(
                self.clock_start,
                Instant::now(),
                deadline_ms,
            ))
        } else if self.update_probe.is_pending()
            || self.host.auth_flow_active()
            || op_host_services::hosted_models::needs_poll()
            || self.model_probe.is_pending()
            || self.image_search.is_pending()
            || self.image_panel.is_pending()
            || self.brand_jobs.is_pending()
            || self.site_imports.is_pending()
            // Remote-image fetches in flight, or fresh misses the last
            // paint recorded (the next pump picks them up).
            || self.remote_images.is_pending()
            || op_editor_ui::widgets::canvas_viewport_image::has_pending_remote_image_requests()
            || self.collab_avatars.is_pending()
            || op_editor_ui::collab_avatar_runtime::has_pending_collab_avatar_requests()
            || self.image_decodes.is_pending()
            || op_editor_ui::widgets::canvas_viewport_image::has_pending_decodes()
            || self
                .iconify_job
                .as_ref()
                .is_some_and(crate::iconify_host::IconifyJob::is_pending)
            || self.provider_connect_pending()
            || self.acp_agent_connect_pending()
            || self.builtin_model_refresh_pending()
            || self
                .git_pull_job
                .as_ref()
                .is_some_and(git_jobs::GitPullJob::is_pending)
            || self
                .git_push_job
                .as_ref()
                .is_some_and(git_jobs::GitPushJob::is_pending)
            || self
                .git_status_job
                .as_ref()
                .is_some_and(git_jobs::GitStatusJob::is_pending)
            || self
                .git_diff_job
                .as_ref()
                .is_some_and(git_jobs::GitDiffJob::is_pending)
        {
            // Keep waking ~2 Hz until background probes/jobs land so
            // results are drained even while the app is idle.
            ControlFlow::WaitUntil(self.periodic_wake_instant(500))
        } else if self.host.editor_state().editor_ui.git_panel.open {
            // While the Git panel is open, wake every 2 s for the
            // periodic repository re-snapshot.
            ControlFlow::WaitUntil(self.periodic_wake_instant(2000))
        } else {
            ControlFlow::Wait
        }
    }

    pub(super) fn timed_wake_needs_redraw(&self, cause: &StartCause) -> bool {
        match cause {
            StartCause::ResumeTimeReached { .. } => true,
            StartCause::WaitCancelled {
                requested_resume: Some(deadline),
                ..
            } => Instant::now() >= *deadline,
            _ => false,
        }
    }

    pub(crate) fn resume_time_needs_redraw(&self) -> bool {
        self.last_painted_page.is_none()
            || self.pending_render_context_init
            || self.current_chat.is_some()
            || self.current_design.is_some()
            || self.current_codegen.is_some()
            || self.current_design_md.is_some()
            || !self.sub_agents.is_empty()
            || self
                .current_figma_import
                .as_ref()
                .is_some_and(figma_import_session::FigmaImportSession::is_worker_pending)
            || self.current_html_import.is_some()
            || self.pending_figma_paste.is_some()
            || self.pending_html_paste.is_some()
            || self.host.next_animation_deadline_ms().is_some()
            // The top-bar tooltip's dwell deadline retires the moment it
            // elapses, so by the time this wake runs the clock has
            // already moved past it and the deadline above reports
            // nothing. Ask about the tooltip itself or the wake we
            // scheduled for it would be thrown away unpainted.
            || self.host.top_bar_tooltip_showing()
            || self.update_probe.is_pending()
            || self.host.auth_flow_active()
            || op_host_services::hosted_models::needs_poll()
            || self.model_probe.is_pending()
            || self.image_search.is_pending()
            || self.image_panel.is_pending()
            || self.brand_jobs.is_pending()
            || self.site_imports.is_pending()
            || self.remote_images.is_pending()
            || op_editor_ui::widgets::canvas_viewport_image::has_pending_remote_image_requests()
            || self.collab_avatars.is_pending()
            || op_editor_ui::collab_avatar_runtime::has_pending_collab_avatar_requests()
            || self.image_decodes.is_pending()
            || op_editor_ui::widgets::canvas_viewport_image::has_pending_decodes()
            || self
                .iconify_job
                .as_ref()
                .is_some_and(crate::iconify_host::IconifyJob::is_pending)
            || self.provider_connect_pending()
            || self.acp_agent_connect_pending()
            || self.builtin_model_refresh_pending()
            || self
                .git_pull_job
                .as_ref()
                .is_some_and(git_jobs::GitPullJob::is_pending)
            || self
                .git_push_job
                .as_ref()
                .is_some_and(git_jobs::GitPushJob::is_pending)
            || self
                .git_status_job
                .as_ref()
                .is_some_and(git_jobs::GitStatusJob::is_pending)
            || self
                .git_diff_job
                .as_ref()
                .is_some_and(git_jobs::GitDiffJob::is_pending)
            || self.host.editor_state().editor_ui.git_panel.open
    }

    pub(super) fn try_init_render_context(&mut self, event_loop: &ActiveEventLoop) -> bool {
        if self.renderer.is_some() {
            self.pending_render_context_init = false;
            return true;
        }
        let Some(window) = self.window.as_ref() else {
            return false;
        };
        let size = window.inner_size();
        if size.width <= 1 || size.height <= 1 {
            self.defer_render_context_init(event_loop);
            return false;
        }

        match DesktopRenderer::new_for_window(window, &self.renderer_selection) {
            Ok(renderer) => {
                self.dpi = renderer.dpi();
                self.renderer = Some(renderer);
                self.pending_render_context_init = false;
                true
            }
            Err(err) if render_surface_not_ready(&err) => {
                self.defer_render_context_init(event_loop);
                false
            }
            Err(err) => {
                eprintln!(
                    "openpencil-desktop: DesktopRenderer({}) init failed: {err}",
                    self.renderer_selection.active
                );
                // The GUI subsystem has no console (`windows_subsystem =
                // "windows"`), so the `eprintln!` above goes nowhere on a
                // double-click launch — the app would just flash and
                // vanish. Surface the failure in a native dialog so the
                // user sees a real reason (GPU driver / OpenGL) instead of
                // a mystery crash.
                show_gpu_init_error_dialog(&err);
                self.error = Some(err);
                event_loop.exit();
                false
            }
        }
    }

    pub(super) fn defer_render_context_init(&mut self, event_loop: &ActiveEventLoop) {
        self.pending_render_context_init = true;
        if let Some(window) = self.window.as_ref() {
            let _ = window.request_inner_size(winit::dpi::LogicalSize::new(
                INITIAL_VIEWPORT_W as f64,
                INITIAL_VIEWPORT_H as f64,
            ));
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(50),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_init_retries_only_surface_not_ready() {
        let not_ready = DesktopSurfaceError::SurfaceNotReady {
            width: 1,
            height: 1,
        };
        assert!(render_surface_not_ready(&not_ready));

        assert!(!render_surface_not_ready(&DesktopSurfaceError::WgpuGpu(
            op_host_native::GpuError::SurfaceLost
        )));
    }

    #[test]
    fn pending_render_context_init_keeps_timed_redraws_and_wake_armed() {
        let _guard = crate::agent_indicator_test_lock::LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        op_editor_core::agent_indicators::clear();
        let mut app = crate::DesktopApp::new(None);
        app.last_painted_page = Some(app.active_page_paint_identity());
        app.host.set_now_ms(0);
        assert!(
            !app.resume_time_needs_redraw(),
            "baseline idle document should not need a timed redraw"
        );

        app.pending_render_context_init = true;
        assert!(app.resume_time_needs_redraw());
        app.pending_render_context_init = false;
        assert!(!app.resume_time_needs_redraw());
    }

    #[test]
    fn expired_animation_deadline_wakes_in_the_future_not_immediately() {
        let clock_start = Instant::now();
        // Simulate a clock 10 s in, with a slide-thumbnail debounce wake
        // (`now + 180ms` recorded earlier) that has since expired because
        // redraw was suppressed and `blit_slide_thumbnails` never settled it.
        let now = clock_start + Duration::from_millis(10_000);
        for past_deadline_ms in [9_820, 10_000] {
            let wake = animation_wake_instant(clock_start, now, past_deadline_ms);
            assert!(
                wake > now,
                "expired deadline {past_deadline_ms} must schedule a future instant"
            );
            assert_eq!(
                wake,
                now + Duration::from_millis(EXPIRED_ANIMATION_RETRY_MS)
            );
        }

        // A genuinely future deadline is preserved exactly.
        let future = animation_wake_instant(clock_start, now, 10_050);
        assert_eq!(future, clock_start + Duration::from_millis(10_050));

        // Idle app with no animation deadline schedules plain Wait. Guard
        // with the global indicator test lock so concurrent reveal/indicator
        // tests cannot leave a deadline pending during this assertion.
        let _guard = crate::agent_indicator_test_lock::LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        op_editor_core::agent_indicators::clear();
        let mut app = crate::DesktopApp::new(None);
        app.last_painted_page = Some(app.active_page_paint_identity());
        assert!(matches!(app.next_wake_control_flow(), ControlFlow::Wait));
    }
}
