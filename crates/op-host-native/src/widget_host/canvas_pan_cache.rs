//! Canvas layer cache on `WidgetHostNative`.
//!
//! The canvas document pass (background, grid, nodes) paints through a
//! retained backend layer the size of the canvas, anchored to the document
//! on the device-pixel grid. A frame whose view and scene are unchanged
//! (hover, selection, caret, overlay redraws) blits the layer as one quad;
//! a pan builds the next layer from the previous one shifted by whole
//! device pixels and repaints only the strips it exposes, so a page with
//! thousands of nodes costs work proportional to what scrolled into view.
//! Dense pages also reuse the layer during zoom and single-node drags.
//! Text editing, animation, scene changes and pending images prevent reuse.

use super::WidgetHostNative;
use op_editor_ui::layout_scene::SceneNode;
use op_editor_ui::widgets::canvas_pan_layer::CanvasPanLayer;
use op_editor_ui::{Point2D, Rect};

// On small pages a direct, exact draw is cheaper than retaining a separate
// drag background or scheduling a final sharp frame. Stop counting early.
const DENSE_PAGE_ROOTS: usize = 100;
const DENSE_PAGE_NODES: usize = 1024;

fn dense_page(nodes: &[SceneNode], remaining: &mut usize) -> bool {
    for node in nodes.iter().filter(|node| !node.hidden) {
        *remaining -= 1;
        if *remaining == 0 || dense_page(node.visible_children(), remaining) {
            return true;
        }
    }
    false
}

pub(in crate::widget_host) struct CanvasPanCache {
    key: u64,
    /// Layer top-left relative to the document origin on screen, in whole
    /// device pixels; layers on one grid copy into each other exactly.
    offset_px: (i64, i64),
    size_px: (i64, i64),
    zoom: f32,
    dpi: f32,
    canvas_rect: Rect,
    // A drag background deliberately omits the moving board. Never use
    // it as the source of a normal pan, another drag, or a zoom preview.
    drag: Option<op_editor_core::NodeId>,
}

impl WidgetHostNative {
    /// Whether document content is stable enough to retain this frame.
    pub(in crate::widget_host) fn pan_cache_usable(&self) -> bool {
        self.preview.is_none()
            && self
                .layout_transition
                .as_ref()
                .is_none_or(|transition| !transition.is_active(self.now_ms))
            && op_editor_core::agent_indicators::snapshot_at_if_active(self.now_ms).is_none()
            && self.editor_state.editor_ui.starter_ghost.is_none()
            && self.editor_state.ui.text_editing.is_none()
            && !op_editor_ui::shader_clock::animated_shader_on_screen()
            && !op_editor_ui::widgets::canvas_paint_scene::motion_timeline_playing(
                &self.editor_state,
            )
            && !images_still_loading()
    }

    /// The layer the canvas should paint its document pass through this
    /// frame. `None` paints the canvas directly.
    pub(in crate::widget_host) fn plan_pan_layer(
        &mut self,
        canvas_rect: Rect,
        dpi: f32,
    ) -> Option<CanvasPanLayer> {
        self.zoom_preview_pending = false;
        let zooming = self.fast_interaction_active() && self.last_gesture_was_zoom;
        let dragging = self.node_drag.is_some_and(|drag| drag.moved);
        let unsupported_drag = dragging && (zooming || self.editor_state.selection_count() != 1);
        let small_gesture = (zooming || dragging)
            && !self.layout_scene.active_page().is_some_and(|page| {
                let mut remaining = DENSE_PAGE_NODES;
                page.children.len() >= DENSE_PAGE_ROOTS
                    || dense_page(&page.children, &mut remaining)
            });
        if unsupported_drag
            || small_gesture
            || !self.pan_cache_usable()
            || canvas_rect.size.x <= 0.0
            || canvas_rect.size.y <= 0.0
        {
            self.pan_cache = None;
            return None;
        }
        let drag = dragging.then(|| self.editor_state.selection.anchor.clone());
        let dpi = dpi.max(0.5);
        let viewport = &self.editor_state.viewport;
        let zoom = viewport.zoom;
        let doc_origin = Point2D::new(
            canvas_rect.origin.x + viewport.pan_x,
            canvas_rect.origin.y + viewport.pan_y,
        );
        // Snap the layer's top-left down to the device grid anchored at the
        // document origin, and size it to cover the canvas from there.
        let offset_px = (
            ((canvas_rect.origin.x - doc_origin.x) * dpi).floor() as i64,
            ((canvas_rect.origin.y - doc_origin.y) * dpi).floor() as i64,
        );
        let size_px = (
            (canvas_rect.size.x * dpi).ceil() as i64 + 1,
            (canvas_rect.size.y * dpi).ceil() as i64 + 1,
        );
        let at = |offset: (i64, i64)| Rect {
            origin: Point2D::new(
                doc_origin.x + offset.0 as f32 / dpi,
                doc_origin.y + offset.1 as f32 / dpi,
            ),
            size: Point2D::new(size_px.0 as f32 / dpi, size_px.1 as f32 / dpi),
        };
        let previous = self
            .pan_cache
            .take()
            .filter(|c| c.dpi == dpi && c.canvas_rect == canvas_rect && c.drag == drag);
        // Project the *original* sharp raster into the current viewport.
        // Never re-sample a preview into the cache (progressive blur). Large
        // changes get a fresh anchor to bound distortion and exposed area.
        if let Some(cache) = previous.as_ref().filter(|c| zooming && c.zoom != zoom) {
            let scale = zoom / cache.zoom;
            if (0.75..=1.5).contains(&scale) {
                let layer = CanvasPanLayer {
                    key: cache.key,
                    bounds: Rect::xywh(
                        doc_origin.x + cache.offset_px.0 as f32 * scale / dpi,
                        doc_origin.y + cache.offset_px.1 as f32 * scale / dpi,
                        cache.size_px.0 as f32 * scale / dpi,
                        cache.size_px.1 as f32 * scale / dpi,
                    ),
                    source: None,
                    preview_from_zoom: Some(cache.zoom),
                };
                self.pan_cache = previous;
                self.zoom_preview_pending = true;
                self.pan_cache_blits += 1;
                return Some(layer);
            }
        }
        let previous = previous.filter(|c| c.zoom == zoom);
        if let Some(cache) = previous.as_ref() {
            if cache.offset_px == offset_px && cache.size_px == size_px {
                self.pan_cache_blits += 1;
                let layer = CanvasPanLayer {
                    key: cache.key,
                    bounds: at(offset_px),
                    source: None,
                    preview_from_zoom: None,
                };
                self.pan_cache = previous;
                return Some(layer);
            }
        }
        let source = previous.map(|cache| {
            self.pan_cache_scrolls += 1;
            (cache.key, at(cache.offset_px))
        });
        self.pan_cache_builds += 1;
        let key = self.pan_cache_builds;
        self.pan_cache = Some(CanvasPanCache {
            key,
            offset_px,
            size_px,
            zoom,
            dpi,
            canvas_rect,
            drag,
        });
        Some(CanvasPanLayer {
            key,
            bounds: at(offset_px),
            source,
            preview_from_zoom: None,
        })
    }

    /// After a frame painted through the layer: a layer that just queued
    /// image decodes captured placeholders, so it must not be reused.
    pub(in crate::widget_host) fn settle_pan_layer(&mut self) {
        if self.pan_cache.is_some() && images_still_loading() {
            self.drop_pan_cache();
        }
    }

    /// Clear any pan-cache bookkeeping state (called on document/scene mutation).
    pub(in crate::widget_host) fn drop_pan_cache(&mut self) {
        self.pan_cache = None;
        self.zoom_preview_pending = false;
    }

    /// Observability: `(blit_frames, scroll_refreshes, layer_builds)` counters.
    pub fn pan_cache_stats(&self) -> (u64, u64, u64) {
        (
            self.pan_cache_blits,
            self.pan_cache_scrolls,
            self.pan_cache_builds,
        )
    }

    /// Observability: whether a pan/zoom gesture is hot. Used by the slow-frame log.
    pub fn interaction_degrade_active(&self) -> bool {
        self.fast_interaction_active()
    }
}

fn images_still_loading() -> bool {
    use op_editor_ui::widgets::canvas_viewport_image as images;
    images::has_pending_decodes()
        || images::has_in_flight_decodes()
        || images::has_pending_remote_image_requests()
}

#[cfg(test)]
#[path = "canvas_pan_cache_tests.rs"]
mod tests;
