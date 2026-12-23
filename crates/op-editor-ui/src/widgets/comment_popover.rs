//! Comment popover — the card that reads, answers and resolves a thread.
//!
//! It opens next to a pin (or a draft's anchor): a title bar with the
//! thread's status, the messages with their authors' faces, a single-line
//! composer with its send button, and the lifecycle buttons for the current
//! status. Its height follows the wrapped message text, which only a paint
//! pass can measure, so [`paint_comment_popover`] records the card and
//! control rects on `CommentUiState` and the press path resolves against
//! those (`CommentUiState::popover_hit`).
//!
//! Hosts paint it at the bottom of the top-most overlay band — above
//! every panel, below notices and modals — and route presses to it at the
//! matching place in the press ladder.

use op_editor_core::comment_ui::{CommentPopover, CommentPopoverHit};
use op_editor_core::comments::{CanvasComment, CommentStatus};
use op_editor_core::EditorState;
use op_i18n::{translate, Locale};

use super::canvas_viewport_overlay::{wrap_text_in_family, WrapFont};
use crate::layout_scene::LayoutScene;
use crate::theme::Theme;
use crate::widgets::comment_author::{self, CommentFace};
use crate::widgets::comment_pins::{open_popover_tip, PIN_SIZE};
use crate::widgets::editor_state_ext::theme_for;
use crate::widgets::host_canvas_geometry::canvas_rect;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::relative_time::relative_time_label;
use crate::widgets::{text_metrics, PaintCx};
use crate::{Color, Point2D, Rect, TextLayout};

const WIDTH: f32 = 328.0;
const PAD: f32 = 14.0;
const RADIUS: f32 = 14.0;
const HEADER_H: f32 = 44.0;
const TITLE: f32 = 13.0;
const FONT: f32 = 12.0;
const SMALL: f32 = 11.0;
const LINE_H: f32 = 18.0;
const FACE: f32 = 24.0;
/// Left edge of message text, past the face.
const TEXT_X: f32 = FACE + 10.0;
const AUTHOR_H: f32 = 19.0;
const MESSAGE_GAP: f32 = 14.0;
const MAX_MESSAGES_H: f32 = 280.0;
const INPUT_H: f32 = 38.0;
const SEND: f32 = 26.0;
const ACTIONS_H: f32 = 30.0;
const BUTTON_PAD_X: f32 = 10.0;
const BUTTON_ICON: f32 = 13.0;
const ICON_HIT: f32 = 26.0;
const GAP: f32 = 10.0;
/// Times before this (2001) are not Unix times: older versions stamped
/// comments with the time since the app started.
const FIRST_REAL_MS: u64 = 1_000_000_000_000;

/// One message ready to paint.
struct PaintedMessage {
    face: CommentFace,
    author: String,
    time: String,
    lines: Vec<String>,
}

impl PaintedMessage {
    fn height(&self) -> f32 {
        (AUTHOR_H + self.lines.len() as f32 * LINE_H).max(FACE)
    }
}

/// Paint the open popover (if any) and cache its hit regions on
/// `state.editor_ui.comments`. A thread that no longer exists (deleted,
/// or undone away) closes the popover instead. `wall_ms` dates the messages.
pub fn paint_comment_popover(
    cx: &mut PaintCx<'_>,
    state: &mut EditorState,
    scene: &LayoutScene,
    viewport: Point2D,
    wall_ms: u64,
) {
    let comments = &mut state.editor_ui.comments;
    comments.popover_rect = None;
    comments.popover_hits.clear();
    comments.log = None;
    let Some(open) = comments.open.clone() else {
        return;
    };
    let thread = match &open {
        CommentPopover::Thread { id } => match state.comment(id) {
            Some(thread) => Some(thread.clone()),
            None => {
                op_editor_core::comment_ui::close_comment_popover(state);
                return;
            }
        },
        CommentPopover::Draft { .. } => None,
    };
    let Some(tip) = open_popover_tip(state, scene, viewport.x, viewport.y) else {
        return;
    };
    let theme = theme_for(&state.editor_ui);
    let locale = state.editor_ui.effective_locale();
    let canvas = canvas_rect(state, viewport.x, viewport.y);

    let messages = match &thread {
        Some(thread) => measure_messages(cx, state, locale, thread, wall_ms),
        None => Vec::new(),
    };
    let gaps = messages.len().saturating_sub(1) as f32 * MESSAGE_GAP;
    let log_h = messages.iter().map(PaintedMessage::height).sum::<f32>() + gaps;
    let view_h = log_h.min(MAX_MESSAGES_H);
    let body_h = if thread.is_some() {
        PAD + view_h + PAD + INPUT_H + GAP + ACTIONS_H
    } else {
        INPUT_H
    };
    let rect = place(canvas, tip, HEADER_H + body_h + PAD);
    paint_card(cx, &theme, rect);
    let mut hits: Vec<(CommentPopoverHit, Rect)> = Vec::new();

    let header = Rect::xywh(rect.origin.x, rect.origin.y, WIDTH, HEADER_H);
    paint_header(
        cx,
        &theme,
        state,
        locale,
        header,
        thread.as_ref(),
        &mut hits,
    );

    let left = rect.origin.x + PAD;
    let inner_w = WIDTH - PAD * 2.0;
    let mut y = header.origin.y + HEADER_H;
    if thread.is_some() {
        let rule = Rect::xywh(rect.origin.x, y, WIDTH, 1.0);
        cx.backend.fill_rect(rule, theme.border);
        y += PAD;
        let view = Rect::xywh(left, y, inner_w, view_h);
        let max_scroll = (log_h - view_h).max(0.0);
        let scroll = state.editor_ui.comments.scroll.clamp(0.0, max_scroll);
        state.editor_ui.comments.scroll = scroll;
        state.editor_ui.comments.log = Some((to_array(view), max_scroll));
        paint_messages(cx, &theme, view, &messages, max_scroll - scroll);
        paint_scrollbar(cx, &theme, view, log_h, max_scroll - scroll);
        y += view_h + PAD;
    }

    let input = Rect::xywh(left, y, inner_w, INPUT_H);
    let send = paint_input(cx, &theme, state, locale, input, thread.is_some());
    hits.push((CommentPopoverHit::Input, input));
    hits.push((CommentPopoverHit::Submit, send));
    if let Some(thread) = &thread {
        let row = Rect::xywh(left, y + INPUT_H + GAP, inner_w, ACTIONS_H);
        paint_actions(cx, &theme, state, locale, row, thread.status, &mut hits);
    }

    let comments = &mut state.editor_ui.comments;
    comments.popover_rect = Some(to_array(rect));
    comments.popover_hits = hits.into_iter().map(|(h, r)| (h, to_array(r))).collect();
}

fn measure_messages(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    locale: Locale,
    thread: &CanvasComment,
    wall_ms: u64,
) -> Vec<PaintedMessage> {
    let font = WrapFont {
        font_size: FONT,
        weight: 400,
        letter_spacing: 0.0,
        family: "system-ui",
        italic: false,
    };
    let width = WIDTH - PAD * 2.0 - TEXT_X;
    let mut messages = Vec::with_capacity(thread.messages.len());
    for message in &thread.messages {
        let time = if message.created_at < FIRST_REAL_MS {
            String::new()
        } else {
            relative_time_label(locale, wall_ms.saturating_sub(message.created_at) / 1_000)
        };
        messages.push(PaintedMessage {
            face: comment_author::face(state, &message.author),
            author: comment_author::label(state, locale, &message.author),
            time,
            lines: wrap_text_in_family(cx.backend, &message.text, &font, width),
        });
    }
    messages
}

fn paint_card(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect) {
    let below = Rect::xywh(rect.origin.x, rect.origin.y + 6.0, rect.size.x, rect.size.y);
    let shadow = Color::BLACK.with_alpha(0.24);
    cx.backend.fill_drop_shadow(below, RADIUS, 20.0, shadow);
    crate::kit_panels::overlays_chrome_panels::paint_kit_surface(
        cx.backend,
        theme,
        rect,
        RADIUS,
        theme.popover,
        theme.border,
    );
}

/// Title and status on the left; hide, delete and close on the right.
fn paint_header(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    state: &EditorState,
    locale: Locale,
    header: Rect,
    thread: Option<&CanvasComment>,
    hits: &mut Vec<(CommentPopoverHit, Rect)>,
) {
    let title = translate(locale, "comments.title");
    let title_at = Point2D::new(
        header.origin.x + PAD,
        jian_widgets::centered_text_baseline_y(header, TITLE),
    );
    draw(cx, title, title_at, TITLE, 600, theme.popover_foreground);
    let mut buttons = vec![(CommentPopoverHit::Close, Icon::Close)];
    if let Some(thread) = thread {
        buttons.push((CommentPopoverHit::Delete, Icon::Trash));
        buttons.push((CommentPopoverHit::Hide, Icon::EyeOff));
        let title_w = text_metrics::measure_chrome_weighted(cx.backend, title, TITLE, 600);
        paint_status(
            cx,
            theme,
            locale,
            title_at.x + title_w + 8.0,
            header,
            thread.status,
        );
    }
    for (index, (hit, icon)) in buttons.into_iter().enumerate() {
        let rect = icon_rect(header, index);
        paint_icon_button(cx, theme, rect, icon, hovered(state, &hit));
        hits.push((hit, rect));
    }
}

/// A tinted pill: a dot and the status name in the status colour.
fn paint_status(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    locale: Locale,
    x: f32,
    header: Rect,
    status: CommentStatus,
) {
    let (key, color) = match status {
        CommentStatus::Pending => ("comments.statusPending", theme.primary),
        CommentStatus::Addressed => ("comments.statusAddressed", theme.status_success),
        CommentStatus::Archived => ("comments.statusArchived", theme.muted_foreground),
    };
    let label = translate(locale, key);
    let text_w = text_metrics::measure_chrome_weighted(cx.backend, label, SMALL, 500);
    let height = 20.0;
    let y = header.origin.y + (header.size.y - height) / 2.0;
    let pill = Rect::xywh(x, y, text_w + 25.0, height);
    cx.backend
        .fill_round_rect(pill, height / 2.0, color.with_alpha(0.14));
    let dot = Rect::xywh(x + 8.0, y + (height - 6.0) / 2.0, 6.0, 6.0);
    cx.backend.fill_oval(dot, color);
    let baseline = jian_widgets::centered_text_baseline_y(pill, SMALL);
    draw(
        cx,
        label,
        Point2D::new(x + 18.0, baseline),
        SMALL,
        500,
        color,
    );
}

/// Messages, newest at the bottom, scrolled `offset` down from the first.
fn paint_messages(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    view: Rect,
    messages: &[PaintedMessage],
    offset: f32,
) {
    cx.backend.save();
    cx.backend.clip_rect(view);
    let mut y = view.origin.y - offset;
    for message in messages {
        let height = message.height();
        if y + height >= view.origin.y && y <= view.origin.y + view.size.y {
            paint_message(cx, theme, Point2D::new(view.origin.x, y), message);
        }
        y += height + MESSAGE_GAP;
    }
    cx.backend.restore();
}

fn paint_message(cx: &mut PaintCx<'_>, theme: &Theme, at: Point2D, message: &PaintedMessage) {
    let face = Rect::xywh(at.x, at.y, FACE, FACE);
    comment_author::paint_face(cx, theme, &message.face, face);
    let x = at.x + TEXT_X;
    let baseline = at.y + 12.0;
    let width = WIDTH - PAD * 2.0 - TEXT_X;
    let time_w = text_metrics::measure_chrome(cx.backend, &message.time, SMALL);
    let author = fitted(cx, &message.author, 600, width - time_w - 8.0);
    let name_at = Point2D::new(x, baseline);
    draw(cx, &author, name_at, FONT, 600, theme.popover_foreground);
    let name_w = text_metrics::measure_chrome_weighted(cx.backend, &author, FONT, 600);
    let time_at = Point2D::new(x + name_w + 8.0, baseline);
    draw(
        cx,
        &message.time,
        time_at,
        SMALL,
        400,
        theme.muted_foreground,
    );
    for (index, line) in message.lines.iter().enumerate() {
        let y = at.y + AUTHOR_H + index as f32 * LINE_H + 13.0;
        draw(
            cx,
            line,
            Point2D::new(x, y),
            FONT,
            400,
            theme.popover_foreground,
        );
    }
}

/// `text` cut to `width` with an ellipsis.
fn fitted(cx: &mut PaintCx<'_>, text: &str, weight: u16, width: f32) -> String {
    let mut wide =
        |text: &str| text_metrics::measure_chrome_weighted(cx.backend, text, FONT, weight) > width;
    if !wide(text) {
        return text.to_owned();
    }
    let mut kept: Vec<char> = text.chars().collect();
    while kept.pop().is_some() {
        let shorter = format!("{}…", kept.iter().collect::<String>().trim_end());
        if !wide(&shorter) {
            return shorter;
        }
    }
    String::new()
}

fn paint_scrollbar(cx: &mut PaintCx<'_>, theme: &Theme, view: Rect, log_h: f32, offset: f32) {
    if log_h <= view.size.y {
        return;
    }
    let height = (view.size.y * view.size.y / log_h).max(24.0);
    let travel = (view.size.y - height) * offset / (log_h - view.size.y);
    let x = view.origin.x + view.size.x + PAD - 7.0;
    let thumb = Rect::xywh(x, view.origin.y + travel, 3.0, height);
    cx.backend
        .fill_round_rect(thumb, 1.5, theme.muted_foreground.with_alpha(0.4));
}

fn paint_actions(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    state: &EditorState,
    locale: Locale,
    row: Rect,
    status: CommentStatus,
    hits: &mut Vec<(CommentPopoverHit, Rect)>,
) {
    let actions = status_actions(status);
    let mut widths = Vec::with_capacity(actions.len());
    for (_, key) in actions {
        let label = translate(locale, key);
        let text_w = text_metrics::measure_chrome_weighted(cx.backend, label, FONT, 500);
        widths.push(text_w.ceil() + BUTTON_PAD_X * 2.0);
    }
    let icon_w = BUTTON_ICON + 6.0;
    let gaps = 6.0 * actions.len().saturating_sub(1) as f32;
    let total = widths.iter().sum::<f32>() + gaps;
    // Long translations lose their icons first; then the longest is cut.
    let icons = total + icon_w * actions.len() as f32 <= row.size.x;
    let excess = (total - row.size.x).max(0.0);
    if let Some(longest) = widths.iter_mut().max_by(|a, b| a.total_cmp(b)) {
        *longest -= excess;
    }
    let mut x = row.origin.x;
    for ((next, key), text_w) in actions.iter().zip(widths) {
        let width = if icons { text_w + icon_w } else { text_w };
        let rect = Rect::xywh(x, row.origin.y, width, row.size.y);
        let hit = CommentPopoverHit::SetStatus(*next);
        let (icon, color) = match next {
            CommentStatus::Addressed => (Icon::Check, theme.status_success),
            CommentStatus::Archived => (Icon::Archive, theme.muted_foreground),
            CommentStatus::Pending => (Icon::RotateCw, theme.muted_foreground),
        };
        let fill = if hovered(state, &hit) {
            theme.button_hover
        } else {
            theme.secondary
        };
        cx.backend.fill_round_rect(rect, 8.0, fill);
        let mut text_x = x + BUTTON_PAD_X;
        if icons {
            let top = rect.origin.y + (rect.size.y - BUTTON_ICON) / 2.0;
            let at = Point2D::new(text_x, top);
            draw_icon(cx.backend, icon, at, BUTTON_ICON, color, 1.8);
            text_x += icon_w;
        }
        let at = Point2D::new(text_x, jian_widgets::centered_text_baseline_y(rect, FONT));
        let label = fitted(cx, translate(locale, key), 500, text_w - BUTTON_PAD_X * 2.0);
        draw(cx, &label, at, FONT, 500, theme.secondary_foreground);
        hits.push((hit, rect));
        x += width + 6.0;
    }
}

/// Buttons offered for a status, in display order.
pub fn status_actions(status: CommentStatus) -> &'static [(CommentStatus, &'static str)] {
    match status {
        CommentStatus::Pending => &[
            (CommentStatus::Addressed, "comments.markAddressed"),
            (CommentStatus::Archived, "comments.archive"),
        ],
        CommentStatus::Addressed => &[
            (CommentStatus::Pending, "comments.reopen"),
            (CommentStatus::Archived, "comments.archive"),
        ],
        CommentStatus::Archived => &[(CommentStatus::Pending, "comments.reopen")],
    }
}

/// Right of the tip when it fits, else left; clamped into the canvas.
fn place(canvas: Rect, tip: Point2D, height: f32) -> Rect {
    let right = tip.x + PIN_SIZE + GAP;
    let canvas_right = canvas.origin.x + canvas.size.x;
    let x = if right + WIDTH <= canvas_right {
        right
    } else {
        tip.x - GAP - WIDTH
    };
    let x = x.clamp(canvas.origin.x, (canvas_right - WIDTH).max(canvas.origin.x));
    let max_y = (canvas.origin.y + canvas.size.y - height).max(canvas.origin.y);
    let y = (tip.y - PIN_SIZE).clamp(canvas.origin.y, max_y);
    Rect::xywh(x, y, WIDTH, height)
}

fn icon_rect(header: Rect, index_from_right: usize) -> Rect {
    let x =
        header.origin.x + header.size.x - PAD + 6.0 - ICON_HIT * (index_from_right as f32 + 1.0);
    Rect::xywh(
        x,
        header.origin.y + (HEADER_H - ICON_HIT) / 2.0,
        ICON_HIT,
        ICON_HIT,
    )
}

fn hovered(state: &EditorState, hit: &CommentPopoverHit) -> bool {
    state.editor_ui.comments.hover.as_ref() == Some(hit)
}

fn paint_icon_button(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect, icon: Icon, hovered: bool) {
    let color = if hovered {
        cx.backend.fill_round_rect(rect, 7.0, theme.button_hover);
        theme.popover_foreground
    } else {
        theme.muted_foreground
    };
    let glyph = 15.0;
    let at = Point2D::new(
        rect.origin.x + (ICON_HIT - glyph) / 2.0,
        rect.origin.y + (ICON_HIT - glyph) / 2.0,
    );
    draw_icon(cx.backend, icon, at, glyph, color, 1.6);
}

/// The composer. Returns the rect of the send button inside it.
fn paint_input(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    state: &EditorState,
    locale: Locale,
    rect: Rect,
    replying: bool,
) -> Rect {
    let radius = 10.0;
    cx.backend.fill_round_rect(rect, radius, theme.background);
    cx.backend
        .stroke_round_rect(rect, radius, theme.ring.with_alpha(0.8), 1.0);
    let inset = (rect.size.y - SEND) / 2.0;
    let send = Rect::xywh(
        rect.origin.x + rect.size.x - inset - SEND,
        rect.origin.y + inset,
        SEND,
        SEND,
    );
    let input = &state.editor_ui.comments.input;
    let text = input.text();
    paint_send(cx, theme, state, send, !text.trim().is_empty());

    let left = rect.origin.x + 12.0;
    let baseline = jian_widgets::centered_text_baseline_y(rect, FONT);
    let inner_w = send.origin.x - 8.0 - left;
    if text.is_empty() {
        let key = if replying {
            "comments.placeholderReply"
        } else {
            "comments.placeholderNew"
        };
        let at = Point2D::new(left, baseline);
        let hint = translate(locale, key);
        draw(cx, hint, at, FONT, 400, theme.muted_foreground);
    }
    // Single line: keep the caret end visible by dropping leading chars.
    let before_caret = &text[..input.caret().min(text.len())];
    let mut start = 0;
    while start < before_caret.len()
        && text_metrics::measure_chrome(cx.backend, &before_caret[start..], FONT) > inner_w
    {
        start += before_caret[start..]
            .chars()
            .next()
            .map(char::len_utf8)
            .unwrap_or(1);
    }
    cx.backend.save();
    let clip = Rect::xywh(left - 2.0, rect.origin.y, inner_w + 4.0, rect.size.y);
    cx.backend.clip_rect(clip);
    if !text.is_empty() {
        let at = Point2D::new(left, baseline);
        draw(cx, &text[start..], at, FONT, 400, theme.foreground);
    }
    // Steady caret: the popover schedules no blink wake-ups.
    let caret_x = left + text_metrics::measure_chrome(cx.backend, &before_caret[start..], FONT);
    let caret = Rect::xywh(caret_x, rect.origin.y + 11.0, 1.0, rect.size.y - 22.0);
    cx.backend.fill_rect(caret, theme.foreground);
    cx.backend.restore();
    send
}

fn paint_send(cx: &mut PaintCx<'_>, theme: &Theme, state: &EditorState, rect: Rect, ready: bool) {
    let (fill, color) = match (ready, hovered(state, &CommentPopoverHit::Submit)) {
        (false, _) => (theme.muted, theme.muted_foreground),
        (true, false) => (theme.primary, theme.primary_foreground),
        (true, true) => (theme.primary.with_alpha(0.85), theme.primary_foreground),
    };
    cx.backend.fill_oval(rect, fill);
    let glyph = 14.0;
    let inset = (SEND - glyph) / 2.0;
    let at = Point2D::new(rect.origin.x + inset, rect.origin.y + inset);
    draw_icon(cx.backend, Icon::ArrowUp, at, glyph, color, 2.2);
}

fn draw(cx: &mut PaintCx<'_>, text: &str, at: Point2D, size: f32, weight: u16, color: Color) {
    if text.is_empty() {
        return;
    }
    let layout = TextLayout::single_run(text, "system-ui", size, color.to_jian(), Point2D::ZERO)
        .with_font_weight(weight);
    cx.backend.draw_text(&layout, at);
}

fn to_array(r: Rect) -> [f32; 4] {
    [r.origin.x, r.origin.y, r.size.x, r.size.y]
}

#[cfg(test)]
#[path = "comment_popover_tests.rs"]
mod tests;
