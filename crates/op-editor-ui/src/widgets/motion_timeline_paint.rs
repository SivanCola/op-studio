//! Paint of the motion timeline panel, from the shared layout walk.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::motion_timeline::{MotionTimelineView, TimelineLane, TimelineRow};
use crate::widgets::motion_timeline_add;
use crate::widgets::motion_timeline_layout::{RowLayout, TimelineLayout, KEYFRAME_R};
use crate::widgets::motion_timeline_range;
use crate::widgets::motion_timeline_video;
use crate::widgets::{text_metrics, PaintCx};
use crate::{Color, Point2D, Rect, TextLayout};

/// Tick spacings the ruler picks from: the first at least this many
/// pixels apart.
const TICK_STEPS_MS: [f64; 12] = [
    50.0, 100.0, 200.0, 250.0, 500.0, 1000.0, 2000.0, 5000.0, 10_000.0, 30_000.0, 60_000.0,
    120_000.0,
];
const MIN_TICK_PX: f32 = 56.0;

pub fn paint_motion_timeline(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    rect: Rect,
    view: &MotionTimelineView,
) {
    let layout = TimelineLayout::new(rect, view);
    cx.backend.save();
    cx.backend.clip_rect(rect);
    cx.backend.fill_rect(rect, theme.card);
    cx.backend.fill_rect(layout.lanes, theme.background);
    paint_time_axis(cx, theme, &layout, view);
    paint_lanes(cx, theme, &layout, view);
    layout.header.paint(cx, theme, view);
    if let Some(add) = layout.add {
        motion_timeline_add::paint(cx, theme, view, add);
    }
    let (x, y, w) = (rect.origin.x, rect.origin.y, rect.size.x);
    let ruler = layout.ruler;
    for line in [
        Rect::xywh(x, y, w, 1.0),
        Rect::xywh(x, ruler.origin.y, w, 1.0),
        Rect::xywh(x, layout.lanes.origin.y - 1.0, w, 1.0),
        Rect::xywh(ruler.origin.x - 1.0, ruler.origin.y, 1.0, rect.size.y),
    ] {
        cx.backend.fill_rect(line, theme.border);
    }
    motion_timeline_range::paint(cx, theme, view, &layout);
    paint_playhead(cx, theme, &layout, view);
    motion_timeline_range::paint_bar(cx, theme, view, &layout);
    paint_scroll_indicators(cx, theme, &layout);
    cx.backend.restore();
    // The screen dropdown rises over the canvas, outside the panel's clip.
    paint_scope_menu(cx, theme, &layout, view);
    if let (Some(menu), Some(rects)) = (&view.add_menu, &layout.add_menu) {
        menu.paint(cx, theme, rects);
    }
    if let (Some(menu), Some(rects)) = (&view.audio_menu, &layout.audio_menu) {
        menu.paint(cx, theme, rects);
    }
    if let (Some(menu), Some(rects)) = (&view.video_menu, &layout.video_menu) {
        menu.paint(cx, theme, rects);
    }
}

fn paint_scope_menu(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    let (Some((frame, rows)), Some(screens)) = (&layout.scope_menu, &view.scope_menu) else {
        return;
    };
    cx.backend.fill_round_rect(*frame, 8.0, theme.popover);
    cx.backend.stroke_round_rect(*frame, 8.0, theme.border, 1.0);
    for ((id, rect), screen) in rows.iter().zip(screens) {
        let current = view.scope_id.as_deref() == Some(id.as_str());
        if current {
            cx.backend.fill_round_rect(*rect, 6.0, theme.muted);
        }
        let color = if screen.animates {
            theme.foreground
        } else {
            theme.muted_foreground
        };
        if current {
            icon_at(cx, Icon::Check, rect.origin.x + 6.0, *rect, color);
        }
        text(cx, &screen.label, rect.origin.x + 26.0, *rect, 12.0, color);
    }
}

/// The ruler's ticks, and a faint line down the lanes from each labelled one.
fn paint_time_axis(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    let step = TICK_STEPS_MS
        .into_iter()
        .find(|step| *step as f32 * view.zoom >= MIN_TICK_PX)
        .unwrap_or(120_000.0);
    let ruler = layout.ruler;
    let bottom = ruler.origin.y + ruler.size.y - 1.0;
    let last_ms = layout.ms_for_x(ruler.origin.x + ruler.size.x);
    let mut tick = (layout.ms_for_x(ruler.origin.x) / step).floor() * step;
    let faint = |a| Color {
        a,
        ..theme.foreground
    };
    cx.backend.save();
    cx.backend.clip_rect(Rect::xywh(
        ruler.origin.x,
        ruler.origin.y,
        ruler.size.x,
        ruler.size.y + layout.lanes.size.y,
    ));
    while tick <= last_ms {
        let x = layout.x_for_ms(tick);
        let label_row = Rect::xywh(ruler.origin.x, ruler.origin.y, ruler.size.x, 20.0);
        let label = seconds_label(tick);
        text(cx, &label, x + 8.0, label_row, 10.0, theme.muted_foreground);
        cx.backend
            .fill_rect(Rect::xywh(x, bottom - 9.0, 1.0, 9.0), faint(0.35));
        for minor in 1..5 {
            let x = layout.x_for_ms(tick + step * f64::from(minor) / 5.0);
            cx.backend
                .fill_rect(Rect::xywh(x, bottom - 4.0, 1.0, 4.0), faint(0.18));
        }
        let lanes = layout.lanes;
        cx.backend.fill_rect(
            Rect::xywh(x, lanes.origin.y, 1.0, lanes.size.y),
            faint(0.05),
        );
        tick += step;
    }
    cx.backend.restore();
}

fn paint_lanes(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    let visible = layout.visible_rows();
    cx.backend.save();
    cx.backend.clip_rect(Rect::xywh(
        layout.rect.origin.x,
        layout.lanes.origin.y,
        layout.labels.size.x,
        layout.lanes.size.y,
    ));
    for (row, row_layout) in view.rows[visible.clone()]
        .iter()
        .zip(&layout.rows[visible.clone()])
    {
        paint_label(cx, theme, row, row_layout);
    }
    cx.backend.restore();
    cx.backend.save();
    cx.backend.clip_rect(layout.lanes);
    let message = view
        .empty_message()
        .or_else(|| motion_timeline_range::hint(view));
    if let Some(message) = message {
        // Below any row, not over it.
        let top = (layout.rows.last()).map_or(layout.lanes.origin.y, |row| {
            row.lane.origin.y + row.lane.size.y
        });
        text(
            cx,
            message,
            layout.lanes.origin.x + 16.0,
            Rect::xywh(layout.lanes.origin.x, top, layout.lanes.size.x, 32.0),
            12.0,
            theme.muted_foreground,
        );
    }
    let run = Color {
        a: 0.18,
        ..theme.primary
    };
    let iteration = Color {
        a: 0.45,
        ..theme.primary
    };
    for (row, row_layout) in view.rows[visible.clone()].iter().zip(&layout.rows[visible]) {
        let lane_rect = row_layout.lane;
        cx.backend.fill_rect(
            Rect::xywh(
                lane_rect.origin.x,
                lane_rect.origin.y + lane_rect.size.y - 1.0,
                lane_rect.size.x,
                1.0,
            ),
            Color {
                a: 0.05,
                ..theme.foreground
            },
        );
        if let TimelineLane::Audio { track, .. } = &row.lane {
            let sound = if track.muted {
                theme.muted_foreground
            } else {
                theme.status_success
            };
            cx.backend
                .fill_round_rect(row_layout.strip, 5.0, Color { a: 0.28, ..sound });
            cx.backend
                .stroke_round_rect(row_layout.strip, 5.0, Color { a: 0.7, ..sound }, 1.0);
            if let Some(grip) = row_layout.trim_handle {
                cx.backend.fill_round_rect(
                    Rect::xywh(
                        grip.origin.x + 2.0,
                        grip.origin.y + 2.0,
                        2.0,
                        grip.size.y - 4.0,
                    ),
                    1.0,
                    theme.foreground,
                );
            }
            continue;
        }
        if let TimelineLane::Video(lane) = &row.lane {
            motion_timeline_video::paint(cx, theme, lane, &row_layout.blocks, lane_rect, view.zoom);
            continue;
        }
        let Some(strip) = row.strip() else {
            continue;
        };
        match &row.lane {
            TimelineLane::Strip { .. } => {
                let radius = row_layout.strip.size.y / 2.0;
                cx.backend.fill_round_rect(row_layout.strip, radius, run);
                cx.backend
                    .fill_round_rect(row_layout.iteration, radius, iteration);
            }
            // A sub-track joins its first and last keyframe with a hairline.
            _ => {
                if let (Some((_, first)), Some((_, last))) =
                    (row_layout.keyframes.first(), row_layout.keyframes.last())
                {
                    line(cx, iteration, *first, *last);
                }
            }
        }
        for (keyframe, center) in &row_layout.keyframes {
            let key = op_editor_core::editor_ui_state::TimelineKeyframeRef {
                node_id: strip.node_id.clone(),
                animation: strip.animation,
                keyframe: *keyframe,
            };
            let color = if view.is_selected(&key) {
                theme.primary
            } else {
                theme.foreground
            };
            diamond(cx, *center, KEYFRAME_R, color);
        }
    }
    cx.backend.restore();
}

/// A row's label after its indent; a lane with sub-tracks leads with its
/// chevron, a sub-track reads quieter than its lane.
fn paint_label(cx: &mut PaintCx<'_>, theme: &Theme, row: &TimelineRow, layout: &RowLayout) {
    if let (Some(chevron), TimelineLane::Strip { expanded, .. }) = (layout.chevron, &row.lane) {
        let glyph = if *expanded {
            Icon::ChevronDown
        } else {
            Icon::ChevronRight
        };
        icon_at(cx, glyph, chevron.origin.x, chevron, theme.muted_foreground);
    }
    let glyph = match &row.lane {
        TimelineLane::Video(_) => Some(Icon::Film),
        TimelineLane::Audio { track, .. } if track.muted => Some(Icon::VolumeX),
        TimelineLane::Audio { .. } => Some(Icon::Music),
        _ => None,
    };
    if let Some(glyph) = glyph {
        let x = layout.label_x - 16.0;
        icon_at(cx, glyph, x, layout.label, theme.muted_foreground);
    }
    let color = match row.lane {
        TimelineLane::Property { .. } | TimelineLane::Empty { .. } => theme.muted_foreground,
        _ => theme.foreground,
    };
    if let Some(button) = layout.menu_button {
        icon(cx, Icon::MoreHorizontal, button, theme.muted_foreground);
    }
    let right = layout.menu_button.map_or(
        layout.label.origin.x + layout.label.size.x - 8.0,
        |button| button.origin.x,
    );
    let label = text_metrics::fit_chrome(cx.backend, &row.label, right - layout.label_x, 12.0);
    text(cx, &label, layout.label_x, layout.label, 12.0, color);
}

fn paint_playhead(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    layout: &TimelineLayout,
    view: &MotionTimelineView,
) {
    cx.backend.save();
    cx.backend.clip_rect(Rect::xywh(
        layout.lanes.origin.x,
        layout.ruler.origin.y,
        layout.lanes.size.x,
        layout.rect.origin.y + layout.rect.size.y - layout.ruler.origin.y,
    ));
    let x = layout.x_for_ms(view.playhead_ms);
    let color = theme.destructive;
    let top = layout.ruler.origin.y + 2.0;
    let bottom = layout.rect.origin.y + layout.rect.size.y;
    cx.backend
        .fill_rect(Rect::xywh(x - 0.75, top, 1.5, bottom - top), color);
    // A flag on the ruler: a rounded block that narrows to the line.
    cx.backend.fill_round_rect_per_corner(
        Rect::xywh(x - 5.5, top, 11.0, 9.0),
        [3.0, 3.0, 0.0, 0.0],
        color,
    );
    cx.backend.fill_polygon(
        &[
            Point2D::new(x - 5.5, top + 9.0),
            Point2D::new(x + 5.5, top + 9.0),
            Point2D::new(x, top + 15.0),
        ],
        color,
    );
    cx.backend.restore();
}

fn paint_scroll_indicators(cx: &mut PaintCx<'_>, theme: &Theme, layout: &TimelineLayout) {
    use jian_core::scroll::ScrollState;
    let width = layout.lanes.size.x;
    let height = layout.lanes.size.y;
    let color = Color {
        a: 0.55,
        ..theme.muted_foreground
    };
    if let Some(thumb) = (ScrollState {
        offset: layout.scroll_y,
    })
    .thumb(height, height + layout.max_scroll_y, height, 24.0)
    {
        cx.backend.fill_round_rect(
            Rect::xywh(
                layout.rect.origin.x + layout.rect.size.x - 4.0,
                layout.lanes.origin.y + thumb.offset,
                3.0,
                thumb.len,
            ),
            1.5,
            color,
        );
    }
    if let Some(thumb) = (ScrollState {
        offset: layout.scroll_x,
    })
    .thumb(width, width + layout.max_scroll_x, width, 24.0)
    {
        cx.backend.fill_round_rect(
            Rect::xywh(
                layout.lanes.origin.x + thumb.offset,
                layout.rect.origin.y + layout.rect.size.y - 4.0,
                thumb.len,
                3.0,
            ),
            1.5,
            color,
        );
    }
}

/// A ruler tick in seconds with only the decimals it needs: `0 s`,
/// `0.25 s`, `0.5 s`, `1 s`.
pub(crate) fn seconds_label(ms: f64) -> String {
    let fixed = format!("{:.2}", ms / 1000.0);
    let trimmed = fixed.trim_end_matches('0').trim_end_matches('.');
    format!("{trimmed} s")
}

fn line(cx: &mut PaintCx<'_>, color: Color, from: Point2D, to: Point2D) {
    cx.backend.stroke_line(from, to, color, 1.0);
}

fn diamond(cx: &mut PaintCx<'_>, center: Point2D, r: f32, color: Color) {
    cx.backend.fill_polygon(
        &[
            Point2D::new(center.x, center.y - r),
            Point2D::new(center.x + r, center.y),
            Point2D::new(center.x, center.y + r),
            Point2D::new(center.x - r, center.y),
        ],
        color,
    );
}

pub(crate) fn icon(cx: &mut PaintCx<'_>, icon: Icon, rect: Rect, color: Color) {
    draw_icon(
        cx.backend,
        icon,
        Point2D::new(
            rect.origin.x + (rect.size.x - 14.0) / 2.0,
            rect.origin.y + (rect.size.y - 14.0) / 2.0,
        ),
        14.0,
        color,
        1.4,
    );
}

/// A 12 px glyph at `x`, vertically centred in `row`.
pub(crate) fn icon_at(cx: &mut PaintCx<'_>, icon: Icon, x: f32, row: Rect, color: Color) {
    draw_icon(
        cx.backend,
        icon,
        Point2D::new(x, row.origin.y + (row.size.y - 12.0) / 2.0),
        12.0,
        color,
        1.4,
    );
}

/// Text vertically centred in `row`, starting at `x`.
pub(crate) fn text(cx: &mut PaintCx<'_>, value: &str, x: f32, row: Rect, size: f32, color: Color) {
    let layout = TextLayout::single_run(
        value,
        "system-ui",
        size,
        color.to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(
        &layout,
        Point2D::new(x, jian_widgets::centered_text_baseline_y(row, size)),
    );
}
