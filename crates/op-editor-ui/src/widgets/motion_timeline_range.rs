//! The stretch of a video picked on the timeline: dragging over the film
//! picks it, its ends can be pulled, and a small bar beside it cuts it out
//! or keeps only it. A plain press on the film moves the playhead there.
//!
//! ```text
//!   ┌ 5.00 s ─────────────────┐  title: moves the part
//!   │▒▒▒▒▒▒┃▦▦▦▦▦▦▦▦┃▒▒▒▒▒▒▒▒▒│  film: picks a stretch
//!   └──────┸────────┸─────────┘
//!     [1.80 s  ✂ Cut out  ✓ Keep only this]
//! ```

use crate::theme::Theme;
use crate::widgets::icons::Icon;
use crate::widgets::motion_timeline::{MotionTimelineView, TimelineLane};
use crate::widgets::motion_timeline_layout::{TimelineHit, TimelineLayout};
use crate::widgets::motion_timeline_paint::{icon_at, text};
use crate::widgets::motion_timeline_video::{tint, BLACK, WHITE};
use crate::widgets::prompt_center_panel::estimated_text_width;
use crate::widgets::{text_metrics, PaintCx};
use crate::{Point2D, Rect};
use op_editor_core::editor_ui_state::MotionTimelineDrag;
use op_editor_core::video_range::{VideoRange, VideoRangeEdit};
use op_editor_core::{EditorState, Locale};

const END_W: f32 = 6.0;
/// How far from an end a press still holds it.
const END_REACH: f32 = 6.0;
const BAR_H: f32 = 28.0;
const BAR_PAD: f32 = 4.0;
const ICON_W: f32 = 18.0;
const EDITS: [VideoRangeEdit; 2] = [VideoRangeEdit::Cut, VideoRangeEdit::Keep];
/// Pointer travel, in pixels, that turns a press on the film into picking.
pub(crate) const PICK_PX: f32 = 4.0;

/// What the panel shows of the picked stretch.
#[derive(Debug, Clone, PartialEq)]
pub struct RangeView {
    pub range: VideoRange,
    /// It is still being picked, so its bar stays away.
    pub picking: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RangeLayout {
    pub rect: Rect,
    /// The grab zones on its two ends.
    pub ends: [Rect; 2],
    /// The bar: its frame and one rect per edit.
    pub bar: Option<(Rect, [Rect; 2])>,
}

pub(crate) fn view(state: &EditorState) -> Option<RangeView> {
    let picking = matches!(
        state.editor_ui.motion_timeline.drag,
        Some(MotionTimelineDrag::VideoRange { .. })
    );
    state.video_range().map(|range| RangeView {
        range: range.clone(),
        picking,
    })
}

fn label(edit: VideoRangeEdit, locale: Locale) -> &'static str {
    let key = match edit {
        VideoRangeEdit::Cut => "video.cutRange",
        VideoRangeEdit::Keep => "video.keepRange",
        VideoRangeEdit::ToggleMuted => "audio.mute",
    };
    op_i18n::translate(locale, key)
}

fn length(range: &VideoRange) -> String {
    format!("{:.2} s", (range.to_ms - range.from_ms) as f64 / 1000.0)
}

pub(crate) fn layout(panel: &TimelineLayout, view: &MotionTimelineView) -> Option<RangeLayout> {
    let RangeView { range, picking } = view.video_range.as_ref()?;
    let row = view.rows.iter().position(
        |row| matches!(&row.lane, TimelineLane::Video(lane) if lane.node_id == range.node_id),
    )?;
    let block = panel.rows[row].blocks.first()?.rect;
    let (left, right) = (
        panel.x_for_ms(range.from_ms as f64),
        panel.x_for_ms(range.to_ms as f64),
    );
    let (top, height) = (block.origin.y, block.size.y);
    let end = |x: f32| Rect::xywh(x - END_REACH, top, END_REACH * 2.0, height);
    let lanes = panel.lanes;
    let (lanes_right, lanes_bottom) =
        (lanes.origin.x + lanes.size.x, lanes.origin.y + lanes.size.y);
    let bar = (!picking && right > lanes.origin.x && left < lanes_right).then(|| {
        let widths =
            EDITS.map(|edit| estimated_text_width(label(edit, view.locale), 12.0) + ICON_W + 16.0);
        let length_w = estimated_text_width(&length(range), 11.0) + 14.0;
        let width = length_w + widths.iter().sum::<f32>() + BAR_PAD * 2.0;
        let middle = (left.max(lanes.origin.x) + right.min(lanes_right)) / 2.0;
        let furthest = (lanes_right - width - 4.0).max(lanes.origin.x + 4.0);
        let x = (middle - width / 2.0).clamp(lanes.origin.x + 4.0, furthest);
        let below = top + height + 6.0;
        let y = if below + BAR_H + 2.0 <= lanes_bottom {
            below
        } else {
            top - BAR_H - 6.0
        };
        let mut button_x = x + BAR_PAD + length_w;
        let buttons = widths.map(|width| {
            let rect = Rect::xywh(button_x, y + BAR_PAD, width, BAR_H - BAR_PAD * 2.0);
            button_x += width;
            rect
        });
        (Rect::xywh(x, y, width, BAR_H), buttons)
    });
    Some(RangeLayout {
        rect: Rect::xywh(left, top, right - left, height),
        ends: [end(left), end(right)],
        bar,
    })
}

/// The bar floats over the lanes and the ruler, so it is asked first.
pub(crate) fn hit_bar(layout: &RangeLayout, point: Point2D) -> Option<TimelineHit> {
    let (frame, buttons) = layout.bar.as_ref()?;
    let pressed = (EDITS.iter().zip(buttons)).find(|(_, rect)| rect.contains(point));
    match pressed {
        Some((edit, _)) => Some(TimelineHit::VideoRangeEdit(*edit)),
        None => frame.contains(point).then_some(TimelineHit::VideoRangeBar),
    }
}

/// An end of the stretch: dragging it leaves the other one where it is.
pub(crate) fn hit_end(
    layout: &RangeLayout,
    range: &VideoRange,
    point: Point2D,
) -> Option<TimelineHit> {
    let [start, end] = &layout.ends;
    // The nearer one, where a short stretch makes them overlap.
    let nearer_end = point.x > layout.rect.origin.x + layout.rect.size.x / 2.0;
    let other_ms = match (start.contains(point), end.contains(point)) {
        (_, true) if nearer_end => range.from_ms,
        (true, _) => range.to_ms,
        _ => return None,
    };
    Some(TimelineHit::VideoRangeEnd {
        node_id: range.node_id.clone(),
        other_ms,
    })
}

/// A press on the film: the playhead goes there, and dragging on picks a
/// stretch from there.
pub(crate) fn press_film(
    state: &mut EditorState,
    node_id: String,
    segment_id: String,
    pointer_ms: f64,
    now_ms: u64,
) {
    state.select_motion_lane(&node_id);
    state.clear_motion_keyframe_selection();
    state.editor_ui.motion_timeline.video_selection = Some((node_id.clone(), segment_id));
    state.scrub_motion_playhead(pointer_ms, now_ms);
    state.begin_motion_timeline_drag(MotionTimelineDrag::VideoRange {
        node_id,
        from_ms: pointer_ms,
    });
}

/// Dim the rest of the film and frame the stretch.
pub(crate) fn paint(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    view: &MotionTimelineView,
    panel: &TimelineLayout,
) {
    let (Some(shown), Some(layout)) = (&view.video_range, &panel.video_range) else {
        return;
    };
    cx.backend.save();
    cx.backend.clip_rect(panel.lanes);
    let rect = layout.rect;
    let right = rect.origin.x + rect.size.x;
    for (row, row_layout) in view.rows.iter().zip(&panel.rows) {
        if row.node_id() != shown.range.node_id || row_layout.blocks.is_empty() {
            continue;
        }
        for block in &row_layout.blocks {
            let (from, to) = (block.rect.origin.x, block.rect.origin.x + block.rect.size.x);
            for (from, to) in [(from, to.min(rect.origin.x)), (from.max(right), to)] {
                if to > from {
                    let rest = Rect::xywh(from, rect.origin.y, to - from, rect.size.y);
                    cx.backend.fill_round_rect(rest, 6.0, tint(BLACK, 0.5));
                }
            }
        }
    }
    cx.backend.stroke_round_rect(rect, 3.0, theme.primary, 2.0);
    for x in [rect.origin.x, right] {
        let grip = Rect::xywh(x - END_W / 2.0, rect.origin.y, END_W, rect.size.y);
        cx.backend.fill_round_rect(grip, 3.0, theme.primary);
        let line = Rect::xywh(x - 0.75, rect.origin.y + rect.size.y / 2.0 - 6.0, 1.5, 12.0);
        cx.backend.fill_round_rect(line, 0.75, WHITE);
    }
    cx.backend.restore();
}

/// The bar, over everything else in the panel.
pub(crate) fn paint_bar(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    view: &MotionTimelineView,
    panel: &TimelineLayout,
) {
    let bar = (panel.video_range.as_ref()).and_then(|range| range.bar.as_ref());
    let (Some(shown), Some((frame, buttons))) = (&view.video_range, bar) else {
        return;
    };
    cx.backend.fill_round_rect(*frame, 8.0, theme.popover);
    cx.backend.stroke_round_rect(*frame, 8.0, theme.border, 1.0);
    let x = frame.origin.x + BAR_PAD + 5.0;
    let muted = theme.muted_foreground;
    text(cx, &length(&shown.range), x, *frame, 11.0, muted);
    for (edit, rect) in EDITS.into_iter().zip(buttons) {
        let (glyph, color) = match edit {
            VideoRangeEdit::Keep => (Icon::Check, theme.popover_foreground),
            _ => (Icon::Scissors, theme.destructive),
        };
        cx.backend.fill_round_rect(
            Rect::xywh(rect.origin.x, rect.origin.y, rect.size.x - 2.0, rect.size.y),
            5.0,
            tint(color, 0.1),
        );
        icon_at(cx, glyph, rect.origin.x + 6.0, *rect, color);
        let name = text_metrics::fit_chrome(
            cx.backend,
            label(edit, view.locale),
            rect.size.x - ICON_W - 8.0,
            12.0,
        );
        text(cx, &name, rect.origin.x + ICON_W + 4.0, *rect, 12.0, color);
    }
}

/// What the film can do, in the free space under the rows until a stretch is
/// picked.
pub(crate) fn hint(view: &MotionTimelineView) -> Option<&'static str> {
    let has_video = (view.rows.iter()).any(|row| matches!(row.lane, TimelineLane::Video(_)));
    (has_video && view.video_range.is_none())
        .then(|| op_i18n::translate(view.locale, "video.rangeHint"))
}

#[cfg(test)]
#[path = "motion_timeline_range_tests.rs"]
mod tests;
