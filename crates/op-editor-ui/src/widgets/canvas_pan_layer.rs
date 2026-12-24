//! Canvas pan layer: the document part of the canvas (background, grid and
//! nodes) recorded once into a retained backend layer and blitted while a
//! pan gesture is live, instead of re-walking every node on every frame.
//!
//! The host owns content validity (`op-host-native`'s `canvas_pan_cache`):
//! it hands the canvas a [`CanvasPanLayer`] while the scene is stable and
//! changes its key on content changes. A live drag excludes its moving
//! root and a zoom can project a prior sharp layer for one frame. The
//! canvas mixes its own visual inputs (zoom, background, grid) into
//! that key. Hover, selection and pen overlays keep painting live on top.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use super::canvas_viewport::CanvasViewport;
use super::canvas_viewport_paint::{paint_scene_nodes_with_options_hiding, PaintNodeHits};
use crate::layout_scene::SceneNode;
use crate::widgets::PaintCx;
use crate::{Point2D, Rect, RenderBackend};

/// A transition between a complete layer and the static page beneath a drag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragPatch {
    /// Clear the previous board footprint, in document coordinates.
    Lift { index: usize, old: Rect },
    /// Composite the freshly laid out board back onto its background.
    Drop { index: usize },
}

/// The outer band of a zoom preview, recorded at a coarser scale than
/// the center. Its bounds are relative to the document origin at that zoom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomBorder {
    pub key: u64,
    pub zoom: f32,
    pub bounds: Rect,
}

/// A retained layer covering `bounds` (canvas-space logical px at the
/// current pan). The host changes `key` whenever the layer's content would.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CanvasPanLayer {
    pub key: u64,
    pub bounds: Rect,
    /// The previous layer and where it sits at the current pan. When it is
    /// still resident the new layer starts from its pixels and repaints
    /// only the strips it does not cover. Both layers must sit on the same
    /// device-pixel grid so the copy is exact.
    pub source: Option<(u64, Rect)>,
    /// A draw-only projection of an existing layer. Bounds describe its
    /// destination, while this scale identifies the original raster.
    pub preview_from_zoom: Option<f32>,
    pub border: Option<ZoomBorder>,
    pub patch: Option<DragPatch>,
}

impl CanvasViewport<'_> {
    /// Paint background, grid and nodes through the pan layer, recording
    /// it first when the backend does not hold it yet. Returns `false`
    /// (having drawn nothing) when the caller must paint them directly.
    pub(super) fn paint_through_pan_layer(&self, cx: &mut PaintCx<'_>, rect: Rect) -> bool {
        let Some(layer) = self.pan_layer else {
            return false;
        };
        if self.starter_ghost.is_some()
            || self.text_editing.is_some()
            || !cx.backend.supports_cached_layers()
        {
            return false;
        }
        let moving = if self.node_drag_active {
            let Some(root) = self.independent_drag_root() else {
                return false;
            };
            Some(root)
        } else if self.node_drag_overlay.is_some() {
            return false;
        } else {
            None
        };
        let hidden = moving.map(|root| root.id.as_str());
        let dpi = cx.backend.dpi_scale();
        if let Some(zoom) = layer.preview_from_zoom {
            let key = self.pan_layer_key(layer.key, dpi, zoom, None);
            if moving.is_some() {
                return false;
            }
            let covered = layer
                .border
                .filter(|_| self.canvas_background.a == 1.0)
                .and_then(|border| self.paint_zoom_border(cx, rect, layer.bounds, border))
                .unwrap_or(layer.bounds);
            if !cx.backend.draw_cached_layer(key, layer.bounds) {
                // A border can only have drawn over an opaque background.
                // A direct document pass will cover it on a source miss.
                return false;
            }
            self.paint_exposed(cx, rect, rect, covered, None);
            return true;
        }
        let key = self.pan_layer_key(layer.key, dpi, self.viewport.zoom, hidden);
        if !cx.backend.draw_cached_layer(key, layer.bounds) {
            if !cx.backend.begin_cached_layer(key, layer.bounds) {
                return false;
            }
            if !self.copy_source(cx, rect, layer, hidden) {
                self.paint_document_layer(cx, rect, layer.bounds, hidden);
            }
            cx.backend.end_cached_layer();
            if !cx.backend.draw_cached_layer(key, layer.bounds) {
                return false;
            }
        }
        if let Some(root) = moving {
            // Paint the whole board so nested clips and transforms remain
            // intact. The viewport paints the floating flex child separately.
            let overlay = self
                .node_drag_overlay
                .as_ref()
                .map(|drag| drag.node_id.as_str());
            self.paint_roots(cx, rect, rect, std::slice::from_ref(root), overlay);
        }
        true
    }

    /// Draw the border beneath the sharp center. Only the border is ever
    /// sampled from this texture, so reversing a pinch cannot blur the center.
    fn paint_zoom_border(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        center: Rect,
        border: ZoomBorder,
    ) -> Option<Rect> {
        let ratio = self.viewport.zoom / border.zoom;
        let dest = Rect {
            origin: self.viewport_origin(rect) + border.bounds.origin * ratio,
            size: border.bounds.size * ratio,
        };
        let key = self.pan_layer_key(border.key, cx.backend.dpi_scale(), border.zoom, None);
        if cx.backend.draw_cached_layer(key, dest) {
            return Some(dest);
        }
        let target = Rect {
            origin: Point2D::ZERO,
            size: border.bounds.size,
        };
        if !cx.backend.begin_cached_layer(key, target) {
            return None;
        }
        let mut view = Self::from_scene(
            self.scene,
            op_editor_core::Viewport {
                zoom: border.zoom,
                pan_x: -border.bounds.origin.x,
                pan_y: -border.bounds.origin.y,
            },
            self.theme,
        );
        view.show_grid = self.show_grid;
        view.canvas_background = self.canvas_background;
        view.focused_board = self.focused_board.clone();
        view.pictures_key = self.pictures_key;
        view.now_ms = self.now_ms;
        // Leave an overlap for filtering at the edge of the center texture.
        let inset = Point2D::splat(2.0);
        let inner = Rect {
            origin: (center.origin - dest.origin) / ratio + inset,
            size: (center.size / ratio - 2.0 * inset).max(Point2D::ZERO),
        };
        view.paint_exposed(cx, target, target, inner, None);
        cx.backend.end_cached_layer();
        cx.backend.draw_cached_layer(key, dest).then_some(dest)
    }

    /// A failed lookup leaves the recording untouched for a full redraw.
    fn copy_source(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        layer: CanvasPanLayer,
        hidden: Option<&str>,
    ) -> bool {
        let Some((source, bounds)) = layer.source else {
            return false;
        };
        let Some(page) = self.scene.active_page() else {
            return false;
        };
        let roots = self.focused_roots(page);
        let source_hidden = match layer.patch {
            Some(DragPatch::Lift { index, .. }) => {
                if self.canvas_background.a != 1.0
                    || self.focused_board.is_some()
                    || roots.get(index).map(|n| n.id.as_str()) != hidden
                {
                    return false;
                }
                None
            }
            Some(DragPatch::Drop { index }) => {
                if self.focused_board.is_some()
                    || index >= roots.len()
                    || !super::canvas_viewport_paint::can_replay_root(
                        roots,
                        index,
                        self.viewport.zoom,
                    )
                    || bounds != layer.bounds
                {
                    return false;
                }
                Some(roots[index].id.as_str())
            }
            None => hidden,
        };
        let key = self.pan_layer_key(
            source,
            cx.backend.dpi_scale(),
            self.viewport.zoom,
            source_hidden,
        );
        if !cx.backend.draw_cached_layer(key, bounds) {
            return false;
        }
        self.paint_exposed(cx, rect, layer.bounds, bounds, hidden);
        match layer.patch {
            Some(DragPatch::Lift { old, .. }) => {
                let origin = self.viewport_origin(rect);
                let zoom = self.viewport.zoom;
                let damage = Rect::xywh(
                    origin.x + old.origin.x * zoom - 2.0,
                    origin.y + old.origin.y * zoom - 2.0,
                    old.size.x * zoom + 4.0,
                    old.size.y * zoom + 4.0,
                );
                cx.backend.save();
                cx.backend.clip_rect(damage);
                self.paint_document_layer(cx, rect, damage, hidden);
                cx.backend.restore();
            }
            Some(DragPatch::Drop { index }) => {
                self.paint_roots(cx, rect, layer.bounds, &roots[index..=index], None);
            }
            None => {}
        }
        true
    }

    fn independent_drag_root(&self) -> Option<&SceneNode> {
        let [id] = self.selected_set.as_slice() else {
            return None;
        };
        let roots = self.focused_roots(self.scene.active_page()?);
        if roots.len() < 2 {
            return None;
        }
        let index = roots.iter().position(|root| root.find(id).is_some())?;
        super::canvas_viewport_paint::can_replay_root(roots, index, self.viewport.zoom)
            .then(|| &roots[index])
    }

    fn paint_exposed(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        target: Rect,
        source: Rect,
        hidden: Option<&str>,
    ) {
        for strip in rect_difference(target, source) {
            cx.backend.save();
            cx.backend.clip_rect(strip);
            self.paint_document_layer(cx, rect, strip, hidden);
            cx.backend.restore();
        }
    }

    fn pan_layer_key(&self, host_key: u64, dpi: f32, zoom: f32, hidden: Option<&str>) -> u64 {
        let mut hasher = DefaultHasher::new();
        host_key.hash(&mut hasher);
        hidden.hash(&mut hasher);
        let grid = self.theme.muted_foreground;
        let bg = self.canvas_background;
        for value in [
            zoom, dpi, bg.r, bg.g, bg.b, bg.a, grid.r, grid.g, grid.b, grid.a,
        ] {
            value.to_bits().hash(&mut hasher);
        }
        self.show_grid.hash(&mut hasher);
        self.focused_board.hash(&mut hasher);
        self.pictures_key.hash(&mut hasher);
        hasher.finish()
    }

    fn paint_document_layer(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        bounds: Rect,
        hidden: Option<&str>,
    ) {
        cx.backend.fill_rect(bounds, self.canvas_background);
        if self.show_grid {
            super::canvas_viewport_grid::paint_grid_from(
                cx,
                bounds,
                rect.origin,
                &self.viewport,
                &self.theme,
            );
        }
        let Some(page) = self.scene.active_page() else {
            return;
        };
        self.paint_roots(cx, rect, bounds, self.focused_roots(page), hidden);
    }

    fn paint_roots(
        &self,
        cx: &mut PaintCx<'_>,
        rect: Rect,
        bounds: Rect,
        roots: &[SceneNode],
        hidden: Option<&str>,
    ) {
        let _ = super::canvas_viewport_paint::paint_scene_nodes_with_options_hiding_mode(
            cx,
            roots,
            self.viewport_origin(rect),
            self.viewport.zoom,
            None,
            bounds,
            None,
            None,
            None,
            None,
            hidden,
            self.now_ms,
            None,
            None,
            None,
            self.fast_interaction,
            true,
            Some(&self.dash_patterns),
        );
    }

    pub(super) fn viewport_origin(&self, rect: Rect) -> Point2D {
        Point2D::new(
            rect.origin.x + self.viewport.pan_x,
            rect.origin.y + self.viewport.pan_y,
        )
    }
}

/// `outer` minus `inner` as up to four non-overlapping rects: full-width
/// bands above and below `inner`, then the pieces left and right of it.
pub(super) fn rect_difference(outer: Rect, inner: Rect) -> Vec<Rect> {
    let (ox0, oy0) = (outer.origin.x, outer.origin.y);
    let (ox1, oy1) = (ox0 + outer.size.x, oy0 + outer.size.y);
    let ix0 = inner.origin.x.clamp(ox0, ox1);
    let iy0 = inner.origin.y.clamp(oy0, oy1);
    let ix1 = (inner.origin.x + inner.size.x).clamp(ox0, ox1);
    let iy1 = (inner.origin.y + inner.size.y).clamp(oy0, oy1);
    if ix0 >= ix1 || iy0 >= iy1 {
        return vec![outer];
    }
    let band = |x0: f32, y0: f32, x1: f32, y1: f32| {
        (x1 > x0 && y1 > y0).then(|| Rect {
            origin: Point2D::new(x0, y0),
            size: Point2D::new(x1 - x0, y1 - y0),
        })
    };
    [
        band(ox0, oy0, ox1, iy0),
        band(ox0, iy1, ox1, oy1),
        band(ox0, iy0, ix0, iy1),
        band(ix1, iy0, ox1, iy1),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Overlay hits (hover outline, selection handles, pen draft) for a frame
/// whose pixels came from the pan layer: walk only the roots holding one of
/// the ids, through a backend that discards every draw.
#[allow(clippy::too_many_arguments)]
pub(super) fn overlay_hits<'a>(
    cx: &mut PaintCx<'_>,
    roots: &'a [SceneNode],
    likely_roots: &[usize],
    viewport_origin: Point2D,
    zoom: f32,
    cull: Rect,
    hovered: Option<&'a str>,
    selected: Option<&'a str>,
    pen: Option<&'a str>,
    now_ms: u64,
    fast_interaction: bool,
) -> PaintNodeHits<'a> {
    let mut discard = DiscardBackend {
        dpi: cx.backend.dpi_scale(),
    };
    let mut discard_cx = PaintCx {
        backend: &mut discard,
    };
    let mut hits = PaintNodeHits::default();
    // The editor already knows which root holds each id; scan the page only
    // when the scene disagrees (instances, presentation snapshots).
    let mut holders: Vec<usize> = [hovered, selected, pen]
        .into_iter()
        .flatten()
        .filter(|id| !id.is_empty())
        .filter_map(|id| {
            let holds = |index: &usize| roots.get(*index).is_some_and(|r| r.find(id).is_some());
            likely_roots
                .iter()
                .copied()
                .find(holds)
                .or_else(|| (0..roots.len()).find(holds))
        })
        .collect();
    holders.sort_unstable();
    holders.dedup();
    for root in holders.into_iter().map(|index| &roots[index]) {
        hits.merge_missing(paint_scene_nodes_with_options_hiding(
            &mut discard_cx,
            std::slice::from_ref(root),
            viewport_origin,
            zoom,
            None,
            cull,
            None,
            hovered,
            selected,
            pen,
            None,
            now_ms,
            None,
            None,
            None,
            fast_interaction,
        ));
    }
    hits
}

/// Backend that discards every draw; hits are geometric and need no pixels.
struct DiscardBackend {
    dpi: f32,
}

impl RenderBackend for DiscardBackend {
    crate::discard_render_backend_draws!();
    fn dpi_scale(&self) -> f32 {
        self.dpi
    }
}

#[cfg(test)]
mod tests {
    use super::rect_difference;
    use crate::Rect;

    fn area(rects: &[Rect]) -> f32 {
        rects.iter().map(|r| r.size.x * r.size.y).sum()
    }

    #[test]
    fn difference_covers_exactly_what_the_shifted_layer_exposes() {
        let outer = Rect::xywh(0.0, 0.0, 100.0, 80.0);
        // Diagonal pan: an L-shaped exposure.
        let strips = rect_difference(outer, Rect::xywh(10.0, -5.0, 100.0, 80.0));
        assert_eq!(area(&strips), 100.0 * 80.0 - 90.0 * 75.0);
        // No overlap: repaint everything; full overlap: nothing.
        assert_eq!(
            rect_difference(outer, Rect::xywh(200.0, 0.0, 10.0, 10.0)),
            vec![outer]
        );
        assert!(rect_difference(outer, outer).is_empty());
    }
}
