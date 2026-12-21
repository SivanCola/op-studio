//! Framing for space-constrained, embedded editors. Pan is canvas-local, so
//! the sidebars must be subtracted only once, via the shared canvas geometry.
use op_editor_core::Viewport;
use op_editor_ui::widgets::{
    host_canvas_geometry::{canvas_rect, TOOLBAR_INSET_X},
    host_surface_bridge::EditorHostSurface,
    missing_fonts_notice, TOOLBAR_WIDTH,
};
use op_editor_ui::Rect;

impl super::WidgetHost {
    pub(crate) fn fit_embedded_panel(
        &mut self,
        w: f32,
        h: f32,
        width_only: bool,
        collapse_layers: bool,
    ) {
        if collapse_layers {
            self.editor_state_mut().editor_ui.sidebar_open = false;
        }
        self.host_refresh_layout_scene();
        let (state, scene) = self.host_state_and_scene_mut();
        if let Some(bounds) = scene.content_bounds() {
            let fit = missing_fonts_notice::fit_canvas_rect(state, w, h);
            if let Some(mut view) = frame_panel(bounds, fit.size.x, fit.size.y, width_only) {
                view.pan_y += fit.origin.y - canvas_rect(state, w, h).origin.y;
                state.viewport = view;
            }
        }
        self.host_mark_dirty();
    }
}

fn frame_panel(content: Rect, width: f32, height: f32, width_only: bool) -> Option<Viewport> {
    if content.size.x <= 0.0 || content.size.y <= 0.0 || width <= 0.0 || height <= 0.0 {
        return None;
    }
    // Keep the floating toolbar off the artwork and leave the title visible.
    let left = (TOOLBAR_WIDTH + TOOLBAR_INSET_X * 2.0).min(width * 0.25);
    let top = 20.0_f32.min(height * 0.12);
    let w = (width - left - 12.0).max(1.0);
    let h = (height - top - 10.0).max(1.0);
    let scale = w / content.size.x;
    let scale = if width_only {
        scale
    } else {
        scale.min(h / content.size.y)
    };
    let zoom = scale.clamp(Viewport::MIN_ZOOM, 1.0);
    Some(Viewport {
        zoom,
        pan_x: left + (w - content.size.x * zoom) * 0.5 - content.origin.x * zoom,
        pan_y: top + (h - content.size.y * zoom).max(0.0) * 0.5 - content.origin.y * zoom,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_ui::Point2D;

    fn board() -> Rect {
        Rect {
            origin: Point2D::new(-410.0, 110.0),
            size: Point2D::new(1200.0, 740.0),
        }
    }

    #[test]
    fn inline_width_uses_visible_space_and_survives_inspector() {
        for (w, min_zoom) in [(856., 0.64), (600., 0.43)] {
            let rect = board();
            let v = frame_panel(rect, w, 282., true).unwrap();
            assert!(v.zoom >= min_zoom);
            let pos = rect.origin * v.zoom + Point2D::new(v.pan_x, v.pan_y);
            assert!((pos.x - 68.).abs() < 0.01);
            assert!((pos.y - 20.).abs() < 0.01);
            assert!(pos.x + rect.size.x * v.zoom <= w - 11.);
        }
    }

    #[test]
    fn overview_keeps_bottom_visible_and_uses_short_card_height() {
        let rect = board();
        let v = frame_panel(rect, 856., 282., false).unwrap();
        assert!(v.zoom > 0.33);
        assert!(((rect.origin.y + rect.size.y) * v.zoom + v.pan_y - 272.).abs() < 0.01);
        assert!(frame_panel(rect, 0., 280., true).is_none());
    }
}
