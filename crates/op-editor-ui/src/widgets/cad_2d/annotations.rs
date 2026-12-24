use super::{Dim, PaintCx, Rect, P};
use crate::{
    widgets::{editor_state_ext::translate, text_metrics},
    Color, TextLayout,
};
use op_editor_core::{
    cad_2d::{Annotation, Board, Point},
    EditorState,
};

pub(super) fn hint(kind: Dim, count: usize) -> &'static str {
    use Dim::*;
    match (kind, count) {
        (Inspect, _) | (Radius | Diameter | Angular, 0) => "cad.pick",
        (Angular, 1) => "cad.secondEdge",
        (Radius | Diameter, _) | (_, 2) => "cad.placeDim",
        (_, 0) => "cad.start",
        _ => "cad.nextPoint",
    }
}

pub(in crate::widgets) fn paint_annotations(state: &EditorState, cx: &mut PaintCx<'_>, full: Rect) {
    for board in state.active_children().iter().filter_map(Board::read) {
        let items = board.annotations(state);
        if items.is_empty() {
            continue;
        }
        cx.backend.save();
        cx.backend.clip_rect(full);
        for item in items {
            let color = if item.failed {
                Color::rgb_u8(198, 49, 30)
            } else if state.selection.anchor == item.id {
                Color::rgb_u8(49, 103, 255)
            } else {
                Color::rgb_u8(11, 107, 114)
            };
            draw(cx, state, &board, full, &item, color);
        }
        cx.backend.restore()
    }
}

pub(super) fn draw(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    board: &Board,
    full: Rect,
    a: &Annotation,
    color: Color,
) {
    let view = state.viewport;
    let px = view.zoom * board.units_per_mm() as f32;
    let screen = |p: Point| {
        full.origin + P::new(view.pan_x, view.pan_y) + board.to_document(p).as_vec2() * view.zoom
    };
    let safe = |p: P| p.is_finite() && p.abs().max_element() < 1e7;
    for &[p, q] in &a.lines {
        let (start, end) = (screen(p), screen(q));
        if safe(start) && safe(end) {
            cx.backend
                .stroke_line(start, end, color, (px * 0.21).clamp(0.9, 4.));
        }
    }
    let at = screen(a.label);
    if !safe(at) || !full.contains(at) {
        return;
    }
    let text = if a.failed {
        translate(&state.editor_ui, "cad.broken")
    } else {
        a.text.as_str()
    };
    let size = (px * 3.5).clamp(11., 54.);
    let w = text_metrics::measure_chrome(cx.backend, text, size);
    let rect = Rect::xywh(at.x - w * 0.5 - 3., at.y - size * 0.6, w + 6., size * 1.2);
    cx.backend
        .fill_round_rect(rect, 3., Color::rgba_u8(255, 255, 255, 0.94));
    let t = TextLayout::single_run(text, "system-ui", size, color.to_jian(), P::ZERO);
    cx.backend.draw_text(&t, at + P::new(-w * 0.5, size * 0.34));
}
