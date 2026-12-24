//! The timeline panel's header: the screen, what starts its animations,
//! edits of the picked video part, playback, and the time axis' zoom.
//!
//! ```text
//! [Home ▾]  (On load | In view | Manual)  ✂ ♪ ✕   ▶ ⟳ 0.42 s / 1.20 s      ☐ Reduce motion | − +
//! ```

use crate::theme::Theme;
use crate::widgets::icons::Icon;
use crate::widgets::motion_timeline::MotionTimelineView;
use crate::widgets::motion_timeline_layout::{TimelineHit, LABEL_W};
use crate::widgets::motion_timeline_paint::{icon, icon_at, text};
use crate::widgets::motion_timeline_video::{tint, VideoTool};
use crate::widgets::prompt_center_panel::estimated_text_width;
use crate::widgets::{text_metrics, PaintCx};
use crate::{Point2D, Rect};
use op_editor_core::editor_ui_state::MotionTimelineTab;

pub const HEADER_H: f32 = 40.0;
const CONTROL_H: f32 = 26.0;
const EDGE: f32 = 8.0;
/// Space between two groups of controls.
const GAP: f32 = 12.0;
const TAB_MAX_W: f32 = 150.0;
/// Between the tabs and the track around them.
const TAB_INSET: f32 = 2.0;
const TIME_W: f32 = 116.0;
const BUTTONS_W: f32 = CONTROL_H * 2.0 + 4.0;
const TOOL_W: f32 = CONTROL_H + 2.0;
const CHECKBOX_W: f32 = 24.0;

const TABS: [MotionTimelineTab; 3] = [
    MotionTimelineTab::Mount,
    MotionTimelineTab::InView,
    MotionTimelineTab::Manual,
];

#[derive(Debug, Clone, PartialEq)]
pub struct HeaderLayout {
    pub rect: Rect,
    pub scope: Rect,
    /// The track the tabs sit in.
    pub tab_track: Rect,
    pub tabs: Vec<(MotionTimelineTab, Rect)>,
    /// Edits of the picked video part, where the tab has a video and there is
    /// room for them.
    pub video_tools: Vec<(VideoTool, Rect)>,
    /// The free span between the tabs and playback.
    pub hint: Rect,
    pub play: Rect,
    pub looping: Rect,
    /// No wider than nothing where the header has no room for it.
    pub time: Rect,
    /// A checkbox, with its label where the header has room for one.
    pub reduced_motion: Rect,
    pub reduced_motion_label: bool,
    pub zoom_out: Rect,
    pub zoom_in: Rect,
}

impl HeaderLayout {
    pub(crate) fn new(panel: Rect, view: &MotionTimelineView) -> Self {
        let rect = Rect::xywh(panel.origin.x, panel.origin.y, panel.size.x, HEADER_H);
        let top = rect.origin.y + (HEADER_H - CONTROL_H) / 2.0;
        let control = |x: f32, width: f32| Rect::xywh(x, top, width, CONTROL_H);
        let right = rect.origin.x + rect.size.x - EDGE;
        let zoom_in = control(right - CONTROL_H, CONTROL_H);
        let zoom_out = control(zoom_in.origin.x - CONTROL_H, CONTROL_H);

        // What must fit beside the tabs decides how wide they can be.
        let tabs_x = rect.origin.x + LABEL_W + EDGE;
        let switch_end = zoom_out.origin.x - GAP;
        let room = switch_end - CHECKBOX_W - GAP - BUTTONS_W - GAP - tabs_x;
        let wanted = TABS
            .map(|tab| (estimated_text_width(&view.tab_label(tab), 12.0) + 24.0).min(TAB_MAX_W));
        let wanted_w: f32 = wanted.iter().sum();
        let shrink = ((room - TAB_INSET * 2.0).max(0.0) / wanted_w).min(1.0);
        let mut x = tabs_x + TAB_INSET;
        let tabs = TABS
            .into_iter()
            .zip(wanted)
            .map(|(tab, width)| {
                let width = width * shrink;
                let tab_rect = Rect::xywh(x, top + TAB_INSET, width, CONTROL_H - TAB_INSET * 2.0);
                x += width;
                (tab, tab_rect)
            })
            .collect();
        let tab_track = control(tabs_x, wanted_w * shrink + TAB_INSET * 2.0);

        let free_start = tabs_x + tab_track.size.x + GAP;
        let playback_w = BUTTONS_W + 8.0 + TIME_W;
        // Playback keeps clear of the tools, as far as a narrow panel allows.
        let tools_w = TOOL_W * VideoTool::ALL.len() as f32 + GAP;
        let spare = switch_end - CHECKBOX_W - GAP - free_start - BUTTONS_W;
        let tools_fit = view.video_tools.is_some() && spare >= tools_w;
        let playback_start = free_start + if tools_fit { tools_w } else { 0.0 };
        let label = op_i18n::translate(view.locale, "motion.timeline.reduced");
        let labelled_w = CHECKBOX_W + 6.0 + estimated_text_width(label, 12.0).ceil();
        let labelled = switch_end - labelled_w - GAP - playback_start >= playback_w;
        let switch_w = if labelled { labelled_w } else { CHECKBOX_W };
        let reduced_motion = control(switch_end - switch_w, switch_w);

        let free_end = reduced_motion.origin.x - GAP;
        let shows_time = free_end - playback_start >= playback_w;
        let group_w = if shows_time { playback_w } else { BUTTONS_W };
        let play = control(
            (free_start + (free_end - free_start - group_w) / 2.0).max(playback_start),
            CONTROL_H,
        );
        let looping = control(play.origin.x + CONTROL_H + 4.0, CONTROL_H);
        let time = control(
            looping.origin.x + CONTROL_H + 8.0,
            if shows_time { TIME_W } else { 0.0 },
        );
        let hint = control(free_start, (play.origin.x - GAP - free_start).max(0.0));
        let video_tools = VideoTool::ALL
            .into_iter()
            .enumerate()
            .filter(|_| tools_fit)
            .map(|(index, tool)| {
                let x = free_start + index as f32 * TOOL_W;
                (tool, control(x, CONTROL_H))
            })
            .collect();
        Self {
            rect,
            scope: control(rect.origin.x + 6.0, LABEL_W - 12.0),
            tab_track,
            tabs,
            video_tools,
            hint,
            play,
            looping,
            time,
            reduced_motion,
            reduced_motion_label: labelled,
            zoom_out,
            zoom_in,
        }
    }

    pub(crate) fn hit(&self, point: Point2D) -> Option<TimelineHit> {
        let tab = self.tabs.iter().find(|(_, rect)| rect.contains(point));
        if let Some((tab, _)) = tab {
            return Some(TimelineHit::Tab(*tab));
        }
        let tool = self
            .video_tools
            .iter()
            .find(|(_, rect)| rect.contains(point));
        if let Some((tool, _)) = tool {
            return Some(TimelineHit::VideoTool(*tool));
        }
        [
            (self.scope, TimelineHit::Scope),
            (self.play, TimelineHit::PlayPause),
            (self.looping, TimelineHit::Loop),
            (self.zoom_out, TimelineHit::ZoomOut),
            (self.zoom_in, TimelineHit::ZoomIn),
            (self.reduced_motion, TimelineHit::ReducedMotion),
        ]
        .into_iter()
        .find_map(|(rect, hit)| rect.contains(point).then_some(hit))
    }

    pub(crate) fn paint(&self, cx: &mut PaintCx<'_>, theme: &Theme, view: &MotionTimelineView) {
        self.paint_scope(cx, theme, view);
        self.paint_tabs(cx, theme, view);
        if let Some(tools) = &view.video_tools {
            for (tool, rect) in &self.video_tools {
                let color = match tools.enabled(*tool) {
                    true => theme.foreground,
                    false => tint(theme.muted_foreground, 0.45),
                };
                icon(cx, tools.icon(*tool), *rect, color);
            }
        }
        // Only where the whole sentence fits; a narrow panel drops it.
        if let Some(hint) = view.static_hint().filter(|hint| {
            self.video_tools.is_empty()
                && text_metrics::measure_chrome(cx.backend, hint, 12.0) <= self.hint.size.x
        }) {
            let x = self.hint.origin.x;
            text(cx, hint, x, self.hint, 12.0, theme.muted_foreground);
        }
        self.paint_playback(cx, theme, view);
        self.paint_reduced_motion(cx, theme, view);
        let divider_x = self.zoom_out.origin.x - GAP / 2.0;
        cx.backend.fill_rect(
            Rect::xywh(
                divider_x,
                self.zoom_out.origin.y + 6.0,
                1.0,
                CONTROL_H - 12.0,
            ),
            theme.border,
        );
        icon(cx, Icon::Minus, self.zoom_out, theme.muted_foreground);
        icon(cx, Icon::Plus, self.zoom_in, theme.muted_foreground);
    }

    /// The screen's name, then the dropdown chevron right behind it.
    fn paint_scope(&self, cx: &mut PaintCx<'_>, theme: &Theme, view: &MotionTimelineView) {
        let Some(scope) = &view.scope_label else {
            return;
        };
        if view.scope_menu.is_some() {
            cx.backend
                .fill_round_rect(self.scope, 6.0, theme.button_hover);
        }
        let x = self.scope.origin.x + 8.0;
        let name = text_metrics::fit_chrome(cx.backend, scope, self.scope.size.x - 34.0, 12.0);
        text(cx, &name, x, self.scope, 12.0, theme.foreground);
        let width = text_metrics::measure_chrome(cx.backend, &name, 12.0);
        let chevron_x = x + width + 5.0;
        let color = theme.muted_foreground;
        icon_at(cx, Icon::ChevronDown, chevron_x, self.scope, color);
    }

    fn paint_tabs(&self, cx: &mut PaintCx<'_>, theme: &Theme, view: &MotionTimelineView) {
        cx.backend.fill_round_rect(self.tab_track, 7.0, theme.muted);
        for (tab, rect) in &self.tabs {
            let active = *tab == view.tab;
            if active {
                cx.backend.fill_round_rect(*rect, 5.0, theme.popover);
                cx.backend.stroke_round_rect(*rect, 5.0, theme.border, 1.0);
            }
            let color = if active {
                theme.foreground
            } else {
                theme.muted_foreground
            };
            let label = view.tab_label(*tab);
            let label = text_metrics::fit_chrome(cx.backend, &label, rect.size.x - 12.0, 12.0);
            let width = text_metrics::measure_chrome(cx.backend, &label, 12.0);
            let x = rect.origin.x + (rect.size.x - width) / 2.0;
            text(cx, &label, x, *rect, 12.0, color);
        }
    }

    fn paint_playback(&self, cx: &mut PaintCx<'_>, theme: &Theme, view: &MotionTimelineView) {
        let play = self.play;
        cx.backend
            .fill_round_rect(play, CONTROL_H / 2.0, theme.foreground);
        let center = Point2D::new(
            play.origin.x + play.size.x / 2.0,
            play.origin.y + play.size.y / 2.0,
        );
        if view.playing {
            for x in [center.x - 4.5, center.x + 1.5] {
                cx.backend.fill_round_rect(
                    Rect::xywh(x, center.y - 5.0, 3.0, 10.0),
                    1.0,
                    theme.background,
                );
            }
        } else {
            // Moved right by a hair: a triangle's weight sits off its middle.
            cx.backend.fill_polygon(
                &[
                    Point2D::new(center.x - 3.0, center.y - 5.5),
                    Point2D::new(center.x + 6.0, center.y),
                    Point2D::new(center.x - 3.0, center.y + 5.5),
                ],
                theme.background,
            );
        }
        let loop_color = if view.looping {
            cx.backend
                .fill_round_rect(self.looping, 6.0, tint(theme.primary, 0.16));
            theme.primary
        } else {
            theme.muted_foreground
        };
        icon(cx, Icon::RefreshCw, self.looping, loop_color);
        if self.time.size.x > 0.0 {
            let now = format!("{:.2} s", view.playhead_ms / 1000.0);
            let x = self.time.origin.x;
            text(cx, &now, x, self.time, 12.0, theme.foreground);
            let x = x + text_metrics::measure_chrome(cx.backend, &now, 12.0) + 4.0;
            let total = format!("/ {:.2} s", view.clip_ms / 1000.0);
            text(cx, &total, x, self.time, 12.0, theme.muted_foreground);
        }
    }

    fn paint_reduced_motion(&self, cx: &mut PaintCx<'_>, theme: &Theme, view: &MotionTimelineView) {
        let switch = self.reduced_motion;
        jian_widgets::components::checkbox::Checkbox {
            checked: view.reduced_motion,
            enabled: true,
        }
        .paint(
            cx.backend,
            Rect::xywh(switch.origin.x + 4.0, switch.origin.y + 6.0, 14.0, 14.0),
            &crate::widgets::button::tokens_from_theme(theme),
        );
        if self.reduced_motion_label {
            let label = op_i18n::translate(view.locale, "motion.timeline.reduced");
            let x = switch.origin.x + CHECKBOX_W;
            text(cx, label, x, switch, 12.0, theme.muted_foreground);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::motion_timeline_video::VideoTools;
    use op_editor_core::EditorState;

    #[test]
    fn controls_keep_their_order_at_every_width() {
        let mut view = MotionTimelineView::for_editor(&EditorState::new());
        view.video_tools = Some(VideoTools::default());
        for (width, labelled, shows_time, tools) in [
            (1400.0, true, true, 3),
            (900.0, true, true, 3),
            (700.0, false, false, 3),
            (440.0, false, false, 0),
        ] {
            let header = HeaderLayout::new(Rect::xywh(100.0, 50.0, width, 200.0), &view);
            assert_eq!(header.reduced_motion_label, labelled, "{width}");
            assert_eq!(header.time.size.x > 0.0, shows_time, "{width}");
            assert_eq!(header.video_tools.len(), tools, "{width}");
            let last_tool = header.video_tools.last().map(|(_, rect)| *rect);
            let mut end = 0.0;
            for rect in [
                header.scope,
                header.tab_track,
                last_tool.unwrap_or(header.hint),
                header.play,
                header.looping,
                header.time,
                header.reduced_motion,
                header.zoom_out,
                header.zoom_in,
            ] {
                assert!(rect.origin.x >= end, "{width}: {rect:?} overlaps");
                end = rect.origin.x + rect.size.x;
            }
            assert!(end <= 100.0 + width);
        }
    }
}
