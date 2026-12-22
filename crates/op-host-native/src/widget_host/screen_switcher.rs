//! App-mode screen-switcher pill row — thin native adapter over
//! `op_editor_ui::widgets::host_picker_bridge`.

use op_editor_ui::widgets::host_picker_bridge as picker;
use op_editor_ui::widgets::screen_switcher_pills::{ScreenStrip, ScreenSwitcherPills};
use op_editor_ui::widgets::PaintCx;
use op_editor_ui::{Point2D, Rect, RenderBackend};

impl super::WidgetHostNative {
    pub(crate) fn paint_screen_switcher(
        &mut self,
        frame_backend: &mut dyn RenderBackend,
        canvas_rect: Rect,
    ) {
        let Some(session) = self.preview.as_ref().filter(|s| s.is_app_mode()) else {
            return;
        };
        let entries = session.screen_switcher_entries();
        let active = session.current_screen_index();
        let strip = ScreenStrip::new(canvas_rect, entries.len(), active, self.screen_scroll);
        strip.scroll_to(&mut self.screen_scroll, strip.offset);
        let labels = entries
            .into_iter()
            .map(|(_, name)| name)
            .collect::<Vec<_>>();
        let pills = ScreenSwitcherPills {
            labels: &labels,
            active,
            hover: self.editor_state.editor_ui.preview.screen_switcher_hover,
        };
        pills.paint_scrollable(
            &mut PaintCx {
                backend: frame_backend,
            },
            &strip,
            &self.theme,
        );
    }

    fn screen_strip(&self, width: f32, height: f32) -> Option<(ScreenStrip, usize)> {
        let session = self
            .preview
            .as_ref()
            .filter(|session| session.is_app_mode())?;
        let canvas = self.preview_canvas_rect(width, height);
        let count = session.screen_switcher_entries().len();
        Some((
            ScreenStrip::new(
                canvas,
                count,
                session.current_screen_index(),
                self.screen_scroll,
            ),
            count,
        ))
    }

    pub(in crate::widget_host) fn scroll_screen_strip(
        &mut self,
        x: f32,
        y: f32,
        delta: f32,
        width: f32,
        height: f32,
    ) -> bool {
        if self.preview.is_none() || self.preview_slideshow_active() {
            return false;
        }
        let canvas = self.preview_canvas_rect(width, height);
        let row = ScreenSwitcherPills::row_rect(canvas, 1);
        if y < row.origin.y || y > row.origin.y + row.size.y + 12.0 {
            return false;
        }
        let Some((strip, _)) = self.screen_strip(width, height) else {
            return false;
        };
        if strip.limit <= 0.0 || !strip.contains(Point2D::new(x, y)) {
            return false;
        }
        strip.scroll_to(&mut self.screen_scroll, strip.offset - delta);
        self.screen_switcher_hover(x, y, width, height);
        self.mark_dirty();
        true
    }

    pub(crate) fn screen_switcher_press(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) -> bool {
        let Some((strip, count)) = self.screen_strip(viewport_w, viewport_h) else {
            return false;
        };
        let point = Point2D::new(x, y);
        if strip.limit > 0.0 && strip.track.contains(point) {
            let local = x - strip.thumb.origin.x;
            let on_thumb = (0.0..=strip.thumb.size.x).contains(&local);
            self.screen_scroll.grab = Some(if on_thumb {
                local
            } else {
                strip.thumb.size.x / 2.0
            });
            strip.drag(&mut self.screen_scroll, x);
            self.editor_state.editor_ui.preview.screen_switcher_pressed = None;
            self.editor_state.editor_ui.preview.screen_switcher_hover = None;
            self.mark_dirty();
            return true;
        }
        if !strip.row.contains(point) {
            return false;
        }
        picker::screen_switcher_hover_free(&mut self.editor_state, strip.content, count, point);
        picker::screen_switcher_press_free(&mut self.editor_state, strip.content, count, point)
    }

    pub(crate) fn screen_switcher_release(&mut self) -> bool {
        if self.screen_scroll.grab.take().is_some() {
            return true;
        }
        let entries = self
            .preview
            .as_ref()
            .map(|s| s.screen_switcher_entries())
            .unwrap_or_default();
        let Some(path) = picker::screen_switcher_release_free(&mut self.editor_state, &entries)
        else {
            return false;
        };
        if let (Some(path), Some(session)) = (path, self.preview.as_ref()) {
            session.navigate_to_screen(&path);
        }
        self.mark_dirty();
        true
    }

    pub(crate) fn screen_switcher_hover(
        &mut self,
        x: f32,
        y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        let Some(session) = self.preview.as_ref() else {
            return;
        };
        if !session.is_app_mode() {
            if self
                .editor_state
                .editor_ui
                .preview
                .screen_switcher_hover
                .take()
                .is_some()
            {
                self.mark_dirty();
            }
            return;
        }
        let Some((strip, count)) = self.screen_strip(viewport_w, viewport_h) else {
            return;
        };
        if self.screen_scroll.grab.is_some() {
            strip.drag(&mut self.screen_scroll, x);
            self.mark_dirty();
            return;
        }
        let point = Point2D::new(x, y);
        let hover = strip
            .row
            .contains(point)
            .then(|| ScreenSwitcherPills::hit_test(strip.content, count, point))
            .flatten();
        if self.editor_state.editor_ui.preview.screen_switcher_hover != hover {
            self.editor_state.editor_ui.preview.screen_switcher_hover = hover;
            self.mark_dirty();
        }
    }
}
