//! One layout walk of the motion timeline panel, shared by paint and
//! hit-testing so they cannot drift apart.
//!
//! ```text
//! ╞═════════════╪═══════════════════ resize band ═══════════════════════════╡
//! ┌ Home ▾      ┊ (On load|In view|Manual)   ▶ ⟳ 0.42 s / 1.20 s      ─ − + ┐ header
//! ├ + Add media ┼ 0     0.5 s    1 s     1.5 s ─────────────────────────────┤ ruler
//! │   Clip   …  │ ▐▦▦▦▦▦▦▦▦▦▌▐▦▦▦▦▦▦▌                                       │ video
//! │ ▾ Card · 1  │    ◆━━━━━━━━━◆━━━━◆                                       │
//! │     opacity │    ◆              ◆                                       │ sub-track
//! └─────────────┴──────────────────▼────────────────────────────────────────┘
//!                                playhead
//! ```
//!
//! The screen dropdown opens upward from the scope button, over the
//! canvas, so it is walked here too and wins every hit while open.

use crate::widgets::motion_timeline::{MotionTimelineView, TimelineLane, TimelineRow};
use crate::widgets::motion_timeline_add::{self, TimelineMedia};
use crate::widgets::motion_timeline_audio::{trim_handle, MENU_BUTTON_W};
use crate::widgets::motion_timeline_header::{HeaderLayout, HEADER_H};
use crate::widgets::motion_timeline_range::{self, RangeLayout};
use crate::widgets::motion_timeline_video::{self, VideoBlock, VideoTool, VIDEO_ROW_H};
use crate::{Point2D, Rect};
use op_editor_core::editor_ui_state::{MotionTimelineTab, TimelineKeyframeRef};
use op_editor_core::video_range::VideoRangeEdit;

pub const RULER_H: f32 = 30.0;
/// A row's height, except for a video's.
pub const ROW_H: f32 = 28.0;
pub const LABEL_W: f32 = 172.0;
/// Space between the lane's left edge and time zero.
pub const TRACK_PAD: f32 = 12.0;
pub const STRIP_H: f32 = 14.0;
/// A recording's strip is taller: it carries no keyframes.
pub const AUDIO_H: f32 = 20.0;
pub const KEYFRAME_R: f32 = 5.0;
/// Width of the grab zone just past a strip's end. It starts beyond the
/// last keyframe's diamond: dragging that keyframe retimes the end with
/// the other keyframes held, while the grip stretches them all.
const END_HANDLE_W: f32 = 8.0;
/// How far from a keyframe's centre a press still picks it.
const KEYFRAME_HIT: f32 = KEYFRAME_R + 1.0;
/// Half the height of the resize band on the panel's top edge.
pub const RESIZE_BAND: f32 = 3.0;
/// Label indent per tree level.
pub const DEPTH_INDENT: f32 = 12.0;
/// The expand chevron in front of a lane's label.
const CHEVRON_W: f32 = 14.0;
pub const MENU_ROW_H: f32 = 26.0;
const MENU_W: f32 = 220.0;

/// What a point on the panel is.
#[derive(Debug, Clone, PartialEq)]
pub enum TimelineHit {
    /// The button that adds media, and a row of its menu.
    AddMedia,
    AddMediaItem(TimelineMedia),
    /// The band along the top edge: drags the panel's height.
    ResizeEdge,
    /// The screen name in the header: opens the screen dropdown.
    Scope,
    /// A screen in the open dropdown.
    ScopeItem(String),
    /// The chevron of a lane with property sub-tracks.
    Expand {
        node_id: String,
        animation: usize,
    },
    /// A row's label: selects its node.
    Label(String),
    Tab(MotionTimelineTab),
    /// An edit of the picked video part.
    VideoTool(VideoTool),
    PlayPause,
    Loop,
    ZoomOut,
    ZoomIn,
    /// The switch that asks the design to play less motion.
    ReducedMotion,
    /// The button at the end of a recording's label.
    AudioMenu {
        node_id: String,
        track_id: String,
    },
    /// A row of the open recording menu.
    AudioMenuItem(usize),
    /// A recording's strip; `trim` at the grip on its start.
    Audio {
        node_id: String,
        track_id: String,
        start_ms: u64,
        trim: bool,
    },
    /// The button at the end of a video's label.
    VideoMenu(String),
    /// A row of the open video menu.
    VideoMenuItem(usize),
    /// The film of a video part: a press seeks, a drag picks a stretch.
    VideoFilm {
        node_id: String,
        segment_id: String,
    },
    /// An end of the picked stretch; `other_ms` is where the other one is.
    VideoRangeEnd {
        node_id: String,
        other_ms: u64,
    },
    /// The bar beside the picked stretch, and an edit on it.
    VideoRangeBar,
    VideoRangeEdit(VideoRangeEdit),
    /// A video part's title or trim grip; dragging moves what `grip` holds
    /// from `held_ms`.
    Video {
        node_id: String,
        segment_id: String,
        grip: op_editor_core::video_edit::VideoGrip,
        held_ms: u64,
    },
    /// The ruler: scrubs the playhead.
    Ruler,
    Keyframe(TimelineKeyframeRef),
    /// The grab zone at the end of a strip's first iteration.
    StripEnd {
        node_id: String,
        animation: usize,
    },
    Strip {
        node_id: String,
        animation: usize,
    },
    /// Anywhere else on the panel.
    Background,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowLayout {
    pub label: Rect,
    /// Where the label text starts, after the indent and chevron.
    pub label_x: f32,
    /// The expand chevron, for lanes with sub-tracks.
    pub chevron: Option<Rect>,
    pub lane: Rect,
    /// The whole run (to the clip's end for endless loops).
    pub strip: Rect,
    /// The first iteration, the part a drag moves or stretches.
    pub iteration: Rect,
    pub end_handle: Rect,
    /// The parts of a video.
    pub blocks: Vec<VideoBlock>,
    /// The menu button of a recording or video, and a recording's trim grip.
    pub menu_button: Option<Rect>,
    pub trim_handle: Option<Rect>,
    /// Keyframe centres of the first iteration, with each one's index in
    /// the animation (a sub-track shows only the keyframes holding its
    /// property).
    pub keyframes: Vec<(usize, Point2D)>,
    pub loops: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TimelineLayout {
    pub rect: Rect,
    pub resize_edge: Rect,
    pub header: HeaderLayout,
    /// Adds media, where the platform can.
    pub add: Option<Rect>,
    /// The open menu of what can be added: its frame and one rect per row.
    pub add_menu: Option<(Rect, Vec<Rect>)>,
    /// The open screen dropdown, rising from the scope button: its frame
    /// and one rect per screen.
    pub scope_menu: Option<(Rect, Vec<(String, Rect)>)>,
    /// The open recording menu: its frame and one rect per row.
    pub audio_menu: Option<(Rect, Vec<Rect>)>,
    /// The open video menu, likewise.
    pub video_menu: Option<(Rect, Vec<Rect>)>,
    /// The picked stretch of a video.
    pub video_range: Option<RangeLayout>,
    pub ruler: Rect,
    /// The label column under the header.
    pub labels: Rect,
    /// The lanes area under the ruler.
    pub lanes: Rect,
    pub rows: Vec<RowLayout>,
    pub scroll_x: f32,
    pub scroll_y: f32,
    pub max_scroll_x: f32,
    pub max_scroll_y: f32,
    zoom: f32,
}

impl TimelineLayout {
    pub fn new(rect: Rect, view: &MotionTimelineView) -> Self {
        let x = rect.origin.x;
        let y = rect.origin.y;
        let w = rect.size.x;
        let body_h = (rect.size.y - HEADER_H).max(0.0);
        let track_x = x + LABEL_W;
        let track_w = (w - LABEL_W).max(0.0);
        let ruler = Rect::xywh(track_x, y + HEADER_H, track_w, RULER_H);
        let lanes = Rect::xywh(
            track_x,
            y + HEADER_H + RULER_H,
            track_w,
            (body_h - RULER_H).max(0.0),
        );
        let scope_menu = view.scope_menu.as_ref().map(|screens| {
            let menu_h = screens.len() as f32 * MENU_ROW_H + 8.0;
            let frame = Rect::xywh(x + 4.0, y - 4.0 - menu_h, MENU_W, menu_h);
            let rows = screens
                .iter()
                .enumerate()
                .map(|(index, screen)| {
                    let row_y = frame.origin.y + 4.0 + index as f32 * MENU_ROW_H;
                    (
                        screen.id.clone(),
                        Rect::xywh(frame.origin.x + 4.0, row_y, MENU_W - 8.0, MENU_ROW_H),
                    )
                })
                .collect();
            (frame, rows)
        });
        let max_scroll_x =
            (view.clip_ms as f32 * view.zoom + TRACK_PAD * 2.0 + KEYFRAME_HIT + END_HANDLE_W
                - lanes.size.x)
                .max(0.0);
        let max_scroll_y = (view.rows.iter().map(row_height).sum::<f32>() - lanes.size.y).max(0.0);
        let add = motion_timeline_add::button(x, y + HEADER_H);
        let mut layout = Self {
            rect,
            resize_edge: Rect::xywh(x, y - RESIZE_BAND, w, RESIZE_BAND * 2.0),
            header: HeaderLayout::new(rect, view),
            add,
            add_menu: view
                .add_menu
                .as_ref()
                .zip(add)
                .map(|(menu, button)| motion_timeline_add::menu_layout(menu, button)),
            scope_menu,
            audio_menu: None,
            video_menu: None,
            video_range: None,
            ruler,
            labels: Rect::xywh(x, y + HEADER_H, LABEL_W, body_h),
            lanes,
            rows: Vec::new(),
            scroll_x: view.scroll_x.max(0.0).min(max_scroll_x),
            scroll_y: view.scroll_y.max(0.0).min(max_scroll_y),
            max_scroll_x,
            max_scroll_y,
            zoom: view.zoom,
        };
        let mut row_y = lanes.origin.y - layout.scroll_y;
        for row in &view.rows {
            let row_layout = layout.row(row_y, row, view.clip_ms);
            row_y += row_layout.lane.size.y;
            layout.rows.push(row_layout);
        }
        let menu_bottom = |row: usize| {
            let label = layout.rows[row].label;
            (label.origin.y + label.size.y).min(y + rect.size.y - 4.0)
        };
        let audio_menu = view.audio_menu.as_ref().and_then(|menu| {
            let row = view.rows.iter().position(|row| {
                matches!(&row.lane, TimelineLane::Audio { node_id, track }
                    if *node_id == menu.node_id && track.id == menu.item_id)
            })?;
            Some(menu.layout(x + LABEL_W, menu_bottom(row)))
        });
        let video_menu = view.video_menu.as_ref().and_then(|menu| {
            let row = motion_timeline_video::menu_row(&view.rows, menu)?;
            Some(menu.layout(x + LABEL_W, menu_bottom(row)))
        });
        layout.audio_menu = audio_menu;
        layout.video_menu = video_menu;
        layout.video_range = motion_timeline_range::layout(&layout, view);
        layout
    }

    fn row(&self, row_y: f32, row: &TimelineRow, clip_ms: f64) -> RowLayout {
        let x = self.rect.origin.x;
        let row_h = row_height(row);
        let lane = Rect::xywh(self.lanes.origin.x, row_y, self.lanes.size.x, row_h);
        let center_y = row_y + row_h / 2.0;
        let indent_x = x + 8.0 + row.depth as f32 * DEPTH_INDENT;
        let chevron = matches!(
            row.lane,
            TimelineLane::Strip {
                expandable: true,
                ..
            }
        )
        .then(|| Rect::xywh(indent_x, row_y, CHEVRON_W, row_h));
        let mut out = RowLayout {
            label: Rect::xywh(x, row_y, LABEL_W, row_h),
            label_x: indent_x + CHEVRON_W + 2.0,
            chevron,
            lane,
            strip: Rect::xywh(0.0, 0.0, 0.0, 0.0),
            iteration: Rect::xywh(0.0, 0.0, 0.0, 0.0),
            end_handle: Rect::xywh(0.0, 0.0, 0.0, 0.0),
            keyframes: Vec::new(),
            loops: false,
            menu_button: None,
            trim_handle: None,
            blocks: Vec::new(),
        };
        let menu_button = Rect::xywh(
            x + LABEL_W - MENU_BUTTON_W - 4.0,
            row_y,
            MENU_BUTTON_W,
            row_h,
        );
        if let TimelineLane::Video(lane) = &row.lane {
            out.blocks = motion_timeline_video::blocks(self, lane, center_y);
            out.menu_button = Some(menu_button);
            return out;
        }
        if let TimelineLane::Audio { track, .. } = &row.lane {
            let start = self.x_for_ms(track.start_ms as f64);
            let end = self.x_for_ms(
                track
                    .start_ms
                    .saturating_add(track.duration_ms.saturating_sub(track.trim_start_ms))
                    as f64,
            );
            out.strip = Rect::xywh(
                start,
                center_y - AUDIO_H / 2.0,
                (end - start).max(1.0),
                AUDIO_H,
            );
            out.trim_handle = trim_handle(out.strip);
            out.menu_button = Some(menu_button);
            return out;
        }
        let Some(strip) = row.strip() else {
            return out;
        };
        let start_x = self.x_for_ms(strip.start_ms);
        let iteration_end_x = self.x_for_ms(strip.start_ms + strip.iteration_ms);
        let run_end_x = self.x_for_ms(
            strip
                .end_ms
                .unwrap_or(clip_ms.max(strip.start_ms + strip.iteration_ms)),
        );
        let strip_y = center_y - STRIP_H / 2.0;
        out.strip = Rect::xywh(start_x, strip_y, (run_end_x - start_x).max(1.0), STRIP_H);
        out.iteration = Rect::xywh(
            start_x,
            strip_y,
            (iteration_end_x - start_x).max(1.0),
            STRIP_H,
        );
        out.loops = strip.end_ms.is_none();
        let at = |keyframe: usize| {
            strip
                .keyframe_ms
                .get(keyframe)
                .map(|time| (keyframe, Point2D::new(self.x_for_ms(*time), center_y)))
        };
        match &row.lane {
            TimelineLane::Strip { .. } => {
                out.end_handle = Rect::xywh(
                    iteration_end_x + KEYFRAME_HIT,
                    strip_y,
                    END_HANDLE_W,
                    STRIP_H,
                );
                out.keyframes = (0..strip.keyframe_ms.len()).filter_map(at).collect();
            }
            TimelineLane::Property { keyframes, .. } => {
                out.keyframes = keyframes.iter().copied().filter_map(at).collect();
            }
            TimelineLane::Empty { .. } | TimelineLane::Audio { .. } | TimelineLane::Video(_) => {}
        }
        out
    }

    /// Row indices intersecting the viewport, including partially visible rows.
    pub fn visible_rows(&self) -> std::ops::Range<usize> {
        let top = self.lanes.origin.y;
        let bottom = top + self.lanes.size.y;
        let first = (self.rows).partition_point(|row| row.lane.origin.y + row.lane.size.y <= top);
        let end = self.rows.partition_point(|row| row.lane.origin.y < bottom);
        first..end.max(first)
    }

    /// Screen x of time `ms`.
    pub fn x_for_ms(&self, ms: f64) -> f32 {
        self.lanes.origin.x + TRACK_PAD + ms as f32 * self.zoom - self.scroll_x
    }

    /// Time under screen x, never before zero.
    pub fn ms_for_x(&self, x: f32) -> f64 {
        (f64::from(x - self.lanes.origin.x - TRACK_PAD + self.scroll_x)
            / f64::from(self.zoom.max(f32::EPSILON)))
        .max(0.0)
    }

    /// Pixels → milliseconds at the current zoom (for snap distances).
    pub fn ms_per_px(&self) -> f64 {
        1.0 / f64::from(self.zoom.max(f32::EPSILON))
    }

    pub fn hit(&self, point: Point2D, view: &MotionTimelineView) -> Option<TimelineHit> {
        if let Some((frame, rows)) = &self.scope_menu {
            if let Some((id, _)) = rows.iter().find(|(_, rect)| rect.contains(point)) {
                return Some(TimelineHit::ScopeItem(id.clone()));
            }
            if frame.contains(point) {
                return Some(TimelineHit::Background);
            }
        }
        if let (Some((frame, rows)), Some(menu)) = (&self.add_menu, &view.add_menu) {
            if let Some(row) = rows.iter().position(|rect| rect.contains(point)) {
                return Some(TimelineHit::AddMediaItem(menu.rows[row].action));
            }
            if frame.contains(point) {
                return Some(TimelineHit::Background);
            }
        }
        if let Some((frame, rows)) = &self.audio_menu {
            if let Some(row) = rows.iter().position(|rect| rect.contains(point)) {
                return Some(TimelineHit::AudioMenuItem(row));
            }
            if frame.contains(point) {
                return Some(TimelineHit::Background);
            }
        }
        if let Some((frame, rows)) = &self.video_menu {
            if let Some(row) = rows.iter().position(|rect| rect.contains(point)) {
                return Some(TimelineHit::VideoMenuItem(row));
            }
            if frame.contains(point) {
                return Some(TimelineHit::Background);
            }
        }
        let range_bar = (self.video_range.as_ref())
            .and_then(|range| motion_timeline_range::hit_bar(range, point));
        if range_bar.is_some() {
            return range_bar;
        }
        if self.resize_edge.contains(point) {
            return Some(TimelineHit::ResizeEdge);
        }
        if !self.rect.contains(point) {
            return None;
        }
        if self.add.is_some_and(|rect| rect.contains(point)) {
            return Some(TimelineHit::AddMedia);
        }
        if let Some(hit) = self.header.hit(point) {
            return Some(hit);
        }
        if self.ruler.contains(point) {
            return Some(TimelineHit::Ruler);
        }
        if point.y < self.lanes.origin.y {
            return Some(TimelineHit::Background);
        }
        if let (Some(range), Some(shown)) = (&self.video_range, &view.video_range) {
            let end = motion_timeline_range::hit_end(range, &shown.range, point);
            if let Some(hit) = end.filter(|_| self.lanes.contains(point)) {
                return Some(hit);
            }
        }
        for (row, layout) in view.rows.iter().zip(&self.rows) {
            if layout
                .chevron
                .is_some_and(|chevron| chevron.contains(point))
            {
                if let Some(strip) = row.strip() {
                    return Some(TimelineHit::Expand {
                        node_id: strip.node_id.clone(),
                        animation: strip.animation,
                    });
                }
            }
            if let TimelineLane::Audio { node_id, track } = &row.lane {
                let (node_id, track_id) = (node_id.clone(), track.id.clone());
                if layout.menu_button.is_some_and(|rect| rect.contains(point)) {
                    return Some(TimelineHit::AudioMenu { node_id, track_id });
                }
                if layout.lane.contains(point) && layout.strip.contains(point) {
                    return Some(TimelineHit::Audio {
                        node_id,
                        track_id,
                        start_ms: track.start_ms,
                        trim: layout.trim_handle.is_some_and(|rect| rect.contains(point)),
                    });
                }
            }
            if let TimelineLane::Video(lane) = &row.lane {
                if layout.menu_button.is_some_and(|rect| rect.contains(point)) {
                    return Some(TimelineHit::VideoMenu(lane.node_id.clone()));
                }
                let part = motion_timeline_video::hit(lane, &layout.blocks, point);
                if let Some(hit) = part.filter(|_| layout.lane.contains(point)) {
                    return Some(hit);
                }
            }
            if layout.label.contains(point) {
                return Some(TimelineHit::Label(row.node_id().to_owned()));
            }
            if !layout.lane.contains(point) {
                continue;
            }
            let Some(strip) = row.strip() else {
                break;
            };
            // Keyframes sit on the strip; they win, then the end handle.
            for (keyframe, center) in &layout.keyframes {
                if (center.x - point.x).abs() <= KEYFRAME_HIT
                    && (center.y - point.y).abs() <= KEYFRAME_HIT
                {
                    return Some(TimelineHit::Keyframe(TimelineKeyframeRef {
                        node_id: strip.node_id.clone(),
                        animation: strip.animation,
                        keyframe: *keyframe,
                    }));
                }
            }
            // A sub-track only picks keyframes.
            if !matches!(row.lane, TimelineLane::Strip { .. }) {
                break;
            }
            if layout.end_handle.contains(point) {
                return Some(TimelineHit::StripEnd {
                    node_id: strip.node_id.clone(),
                    animation: strip.animation,
                });
            }
            if layout.iteration.contains(point) {
                return Some(TimelineHit::Strip {
                    node_id: strip.node_id.clone(),
                    animation: strip.animation,
                });
            }
        }
        Some(TimelineHit::Background)
    }
}

fn row_height(row: &TimelineRow) -> f32 {
    match row.lane {
        TimelineLane::Video(_) => VIDEO_ROW_H,
        _ => ROW_H,
    }
}
