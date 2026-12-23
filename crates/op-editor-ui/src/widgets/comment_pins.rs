//! Comment pins — the canvas markers for comment threads.
//!
//! A pin is a speech bubble holding its author's face, whose bottom-left
//! tip sits on the thread's anchor: a node anchor follows the node through the layout
//! scene, a point anchor stays at its document coordinates. Pins paint
//! above the canvas content (outside the pan cache, so they track the
//! live viewport) and below every floating panel; their press tier is
//! the first thing the canvas tier checks, ahead of node selection.
//!
//! Archived threads have no pin (they are history), and a thread whose
//! node was deleted is left in the document but not drawn.

use op_editor_core::comment_ui::CommentPopover;
use op_editor_core::comments::{CanvasComment, CommentLookup, CommentStatus};
use op_editor_core::EditorState;

use crate::layout_scene::LayoutScene;
use crate::theme::Theme;
use crate::widgets::comment_author;
use crate::widgets::editor_state_ext::theme_for;
use crate::widgets::host_canvas_geometry::{canvas_origin, canvas_rect};
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::{text_metrics, PaintCx};
use crate::{Color, Point2D, Rect, TextLayout};

/// Pin bubble size in screen px.
pub const PIN_SIZE: f32 = 32.0;
/// Room between the bubble's edge and the face inside.
const FACE_INSET: f32 = 4.0;
/// Rounding of the corner that points at the anchor.
const TIP_RADIUS: f32 = 3.0;
const BADGE_SIZE: f32 = 15.0;

/// One pin resolved to screen space.
#[derive(Debug, Clone, PartialEq)]
pub struct CommentPin {
    pub id: String,
    pub status: CommentStatus,
    /// The anchor point the tip sits on.
    pub tip: Point2D,
    /// The disc's bounds (also the hit rect).
    pub rect: Rect,
}

/// Document-space anchor point of a thread on the active page, or `None`
/// when it is archived, on another page, or its node is gone.
pub fn comment_doc_point(
    state: &EditorState,
    scene: &LayoutScene,
    comment: &CanvasComment,
) -> Option<Point2D> {
    if comment.status == CommentStatus::Archived {
        return None;
    }
    if state.comment_page_index(comment)? != state.ui.active_page_index {
        return None;
    }
    let anchor = &comment.anchor;
    let x = anchor.x.map(|v| v as f32);
    let y = anchor.y.map(|v| v as f32);
    match anchor.node_id.as_deref() {
        Some(node_id) => {
            let node = scene.active_page()?.find(node_id)?;
            if node.hidden {
                return None;
            }
            let b = node.aggregate_bounds();
            Some(match (x, y) {
                (Some(dx), Some(dy)) => Point2D::new(b.origin.x + dx, b.origin.y + dy),
                _ => Point2D::new(b.origin.x + b.size.x, b.origin.y),
            })
        }
        None => Some(Point2D::new(x?, y?)),
    }
}

/// Every visible pin, in paint order (later pins paint on top).
pub fn comment_pins(
    state: &EditorState,
    scene: &LayoutScene,
    viewport_width: f32,
    viewport_height: f32,
) -> Vec<CommentPin> {
    if state.editor_ui.preview.mode || state.editor_ui.comments.hidden {
        return Vec::new();
    }
    let canvas = canvas_rect(state, viewport_width, viewport_height);
    state
        .comments()
        .iter()
        .filter_map(|comment| {
            let doc = comment_doc_point(state, scene, comment)?;
            let tip = doc_to_screen(state, doc);
            let rect = Rect::xywh(tip.x, tip.y - PIN_SIZE, PIN_SIZE, PIN_SIZE);
            canvas.contains(tip).then(|| CommentPin {
                id: comment.id.clone(),
                status: comment.status,
                tip,
                rect,
            })
        })
        .collect()
}

/// Screen tip of the open popover's anchor — the open thread's pin, or a
/// draft's anchor point.
pub fn open_popover_tip(
    state: &EditorState,
    scene: &LayoutScene,
    viewport_width: f32,
    viewport_height: f32,
) -> Option<Point2D> {
    let open = state.editor_ui.comments.open.as_ref()?;
    // Kept for signature symmetry with `comment_pins`: the popover tip is
    // not clipped to the canvas, the popover clamps itself instead.
    let _ = (viewport_width, viewport_height);
    let doc = match open {
        CommentPopover::Thread { id } => {
            let comment = state.comment(id)?;
            // An archived thread reopened from history has no pin; anchor
            // its popover where the pin would be.
            let mut live = comment.clone();
            live.status = CommentStatus::Pending;
            comment_doc_point(state, scene, &live)?
        }
        CommentPopover::Draft { anchor } => {
            let probe = CanvasComment {
                id: String::new(),
                status: CommentStatus::Pending,
                anchor: anchor.clone(),
                messages: Vec::new(),
                updated_at: None,
            };
            comment_doc_point(state, scene, &probe)?
        }
    };
    Some(doc_to_screen(state, doc))
}

/// Document → screen, the inverse of `canvas_doc_point_unclamped`.
pub fn doc_to_screen(state: &EditorState, doc: Point2D) -> Point2D {
    let (ox, oy) = canvas_origin(state);
    let vp = &state.viewport;
    Point2D::new(
        ox + vp.pan_x + doc.x * vp.zoom,
        oy + vp.pan_y + doc.y * vp.zoom,
    )
}

/// The top-most pin under `point`.
pub fn pin_at(pins: &[CommentPin], point: Point2D) -> Option<&CommentPin> {
    pins.iter().rev().find(|pin| pin.rect.contains(point))
}

/// Paint every pin plus the draft marker. Clipped to the canvas.
pub fn paint_comment_pins(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    scene: &LayoutScene,
    viewport_width: f32,
    viewport_height: f32,
) {
    let pins = comment_pins(state, scene, viewport_width, viewport_height);
    let draft_tip = match state.editor_ui.comments.open {
        Some(CommentPopover::Draft { .. }) => {
            open_popover_tip(state, scene, viewport_width, viewport_height)
        }
        _ => None,
    };
    if pins.is_empty() && draft_tip.is_none() {
        return;
    }
    let theme = theme_for(&state.editor_ui);
    let open_id = match &state.editor_ui.comments.open {
        Some(CommentPopover::Thread { id }) => Some(id.as_str()),
        _ => None,
    };
    cx.backend.save();
    cx.backend
        .clip_rect(canvas_rect(state, viewport_width, viewport_height));
    for pin in &pins {
        let Some(thread) = state.comment(&pin.id) else {
            continue;
        };
        let open = open_id == Some(pin.id.as_str());
        paint_bubble(cx, &theme, pin.rect, open);
        if let Some(opening) = thread.messages.first() {
            let face = comment_author::face(state, &opening.author);
            comment_author::paint_face(cx, &theme, &face, face_rect(pin.rect));
        }
        match pin.status {
            CommentStatus::Addressed => paint_check_badge(cx, &theme, pin.rect),
            _ if thread.messages.len() > 1 => {
                paint_count_badge(cx, &theme, pin.rect, thread.messages.len());
            }
            _ => {}
        }
    }
    if let Some(tip) = draft_tip {
        let rect = Rect::xywh(tip.x, tip.y - PIN_SIZE, PIN_SIZE, PIN_SIZE);
        paint_bubble(cx, &theme, rect, true);
        let face = face_rect(rect);
        draw_icon(
            cx.backend,
            Icon::Plus,
            Point2D::new(face.origin.x + 4.0, face.origin.y + 4.0),
            face.size.x - 8.0,
            theme.primary_foreground,
            2.0,
        );
    }
    cx.backend.restore();
}

fn face_rect(bubble: Rect) -> Rect {
    Rect::xywh(
        bubble.origin.x + FACE_INSET,
        bubble.origin.y + FACE_INSET,
        bubble.size.x - FACE_INSET * 2.0,
        bubble.size.y - FACE_INSET * 2.0,
    )
}

/// The bubble itself: round, but for the corner at the anchor.
fn paint_bubble(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect, open: bool) {
    let r = PIN_SIZE / 2.0;
    let radii = [r, r, r, TIP_RADIUS];
    let shadow = Color::BLACK.with_alpha(0.28);
    let below = Rect::xywh(rect.origin.x, rect.origin.y + 2.0, PIN_SIZE, PIN_SIZE);
    cx.backend.fill_drop_shadow(below, r, 8.0, shadow);
    let (fill, border) = if open {
        (theme.primary, theme.primary)
    } else {
        (theme.popover, theme.border)
    };
    cx.backend.fill_round_rect_per_corner(rect, radii, fill);
    cx.backend
        .stroke_round_rect_per_corner(rect, radii, border, 1.0);
}

/// A badge disc on the bubble's right edge, cut out of it by a thin ring.
fn badge(cx: &mut PaintCx<'_>, theme: &Theme, center_y: f32, bubble: Rect, fill: Color) -> Rect {
    let right = bubble.origin.x + bubble.size.x + 3.0;
    let rect = Rect::xywh(
        right - BADGE_SIZE,
        center_y - BADGE_SIZE / 2.0,
        BADGE_SIZE,
        BADGE_SIZE,
    );
    cx.backend.fill_oval(rect, fill);
    cx.backend.stroke_oval(rect, theme.popover, 1.5);
    rect
}

fn paint_check_badge(cx: &mut PaintCx<'_>, theme: &Theme, bubble: Rect) {
    let y = bubble.origin.y + bubble.size.y - 5.0;
    let rect = badge(cx, theme, y, bubble, theme.status_success);
    let glyph = 9.0;
    let inset = (BADGE_SIZE - glyph) / 2.0;
    let at = Point2D::new(rect.origin.x + inset, rect.origin.y + inset);
    draw_icon(cx.backend, Icon::Check, at, glyph, Color::WHITE, 1.8);
}

/// How many messages a thread with replies holds.
fn paint_count_badge(cx: &mut PaintCx<'_>, theme: &Theme, bubble: Rect, count: usize) {
    let rect = badge(cx, theme, bubble.origin.y + 4.0, bubble, theme.primary);
    let label = if count > 9 {
        "9+".to_owned()
    } else {
        count.to_string()
    };
    let size = if count > 9 { 7.5 } else { 9.0 };
    let x = text_metrics::centered_text_x(cx.backend, &label, size, rect);
    let baseline = jian_widgets::centered_text_baseline_y(rect, size);
    let layout = TextLayout::single_run(
        &label,
        "system-ui",
        size,
        theme.primary_foreground.to_jian(),
        Point2D::ZERO,
    )
    .with_font_weight(700);
    cx.backend.draw_text(&layout, Point2D::new(x, baseline));
}
