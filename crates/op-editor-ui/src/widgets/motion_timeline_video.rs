//! Videos on the motion timeline: one lane per video, a block per part with a
//! trim grip at each end, and the menu that edits the selected part.

use crate::theme::Theme;
use crate::widgets::icons::Icon;
use crate::widgets::motion_timeline::{TimelineLane, TimelineRow};
use crate::widgets::motion_timeline_layout::{TimelineHit, TimelineLayout};
use crate::widgets::motion_timeline_menu::{
    delete_row, sound_rows, trigger_rows, LaneMenu, LaneMenuRow,
};
use crate::widgets::motion_timeline_paint::{icon_at, text};
use crate::widgets::video_frames::{self, FilmStrip};
use crate::widgets::{text_metrics, PaintCx};
use crate::{Color, Point2D, Rect};
use jian_core::motion::ClipTrigger;
use jian_ops_schema::node::PenNode;
use jian_widgets::{ImageAdjustments, ImageBlendMode, ImageDrawMode, VideoFramePlacement};
use op_editor_core::editor_ui_state::{MotionTimelineDrag, TimelineDragAnchor};
use op_editor_core::motion_timeline_scope::motion_node_label;
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_core::video_edit::{dragged, VideoEdit, VideoGrip};
use op_editor_core::video_range::VideoRangeEdit;
use op_editor_core::video_tracks::{collect_videos, timeline_video, VideoMeta, VideoSegment};
use op_editor_core::walkers::find_node;
use op_editor_core::{CollabDocumentMutation, CollabUnsupportedFeature, EditorState, NodeId};
use std::sync::Arc;

/// A video's row has room for pictures.
pub(crate) const VIDEO_ROW_H: f32 = 52.0;
const BLOCK_H: f32 = 42.0;
const GRIP_W: f32 = 8.0;
const RADIUS: f32 = 6.0;
/// The band along a block's top that says how long the part is and moves it;
/// the film below it picks what to cut.
const TITLE_H: f32 = 14.0;

pub type VideoMenu = LaneMenu<VideoEdit>;

/// Shared sessions refuse every change to a video: its field carries the
/// whole recording, which does not fit in one transaction.
pub const VIDEO_EDIT: CollabDocumentMutation =
    CollabDocumentMutation::Unsupported(CollabUnsupportedFeature::ExternalAssets);

/// The parts of one video as the timeline shows them.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoLane {
    pub node_id: String,
    /// Drag-previewed, in order.
    pub segments: Vec<VideoSegment>,
    pub selected: Option<String>,
    /// A stretch is picked, so the frame around the selected part steps back.
    pub picked_range: bool,
    pub has_audio: bool,
    pub source: Arc<str>,
    pub source_duration_ms: u64,
}

/// Where one part is drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoBlock {
    pub rect: Rect,
    /// The trim grips, when the block has room beside the part that moves it.
    pub grips: Option<[Rect; 2]>,
}

pub(crate) fn rows(state: &EditorState, root: &PenNode, trigger: &ClipTrigger) -> Vec<TimelineRow> {
    let timeline = &state.editor_ui.motion_timeline;
    let picked = picked(state);
    collect_videos(root, trigger)
        .into_iter()
        .map(|(node_id, video)| TimelineRow {
            label: find_node(std::slice::from_ref(root), &NodeId::new(node_id))
                .map(motion_node_label)
                .unwrap_or_default(),
            depth: 0,
            lane: TimelineLane::Video(VideoLane {
                node_id: node_id.to_owned(),
                segments: previewed(video, node_id, timeline.drag.as_ref()),
                selected: (picked.as_ref())
                    .filter(|(id, _)| id == node_id)
                    .map(|(_, segment_id)| segment_id.clone()),
                picked_range: (state.video_range()).is_some_and(|range| range.node_id == node_id),
                has_audio: video.has_audio,
                source: video.src.as_arc(),
                source_duration_ms: video.source_duration_ms,
            }),
        })
        .collect()
}

/// Where a drag in flight would leave the parts of `owner`'s video.
fn previewed(
    video: &VideoMeta,
    owner: &str,
    drag: Option<&MotionTimelineDrag>,
) -> Vec<VideoSegment> {
    if let Some(MotionTimelineDrag::Video {
        node_id,
        segment_id,
        grip,
        at_ms,
    }) = drag.filter(|_| video.source_duration_ms > 0)
    {
        let held = video
            .segments
            .iter()
            .position(|part| part.id == *segment_id);
        if let Some(index) = held.filter(|_| node_id == owner) {
            return dragged(
                &video.segments,
                index,
                *grip,
                *at_ms,
                video.source_duration_ms,
            );
        }
    }
    video.segments.clone()
}

/// One block per part, centred on `center_y`.
pub(crate) fn blocks(layout: &TimelineLayout, lane: &VideoLane, center_y: f32) -> Vec<VideoBlock> {
    lane.segments
        .iter()
        .map(|segment| {
            let start = layout.x_for_ms(segment.start_ms as f64);
            let end = layout.x_for_ms(segment.end_ms() as f64);
            let width = (end - start).max(1.0);
            let top = center_y - BLOCK_H / 2.0;
            let grip = |x| Rect::xywh(x, top, GRIP_W, BLOCK_H);
            VideoBlock {
                rect: Rect::xywh(start, top, width, BLOCK_H),
                grips: (width >= GRIP_W * 3.0).then(|| [grip(start), grip(start + width - GRIP_W)]),
            }
        })
        .collect()
}

pub(crate) fn hit(lane: &VideoLane, blocks: &[VideoBlock], point: Point2D) -> Option<TimelineHit> {
    let (segment, block) =
        (lane.segments.iter().zip(blocks)).find(|(_, block)| block.rect.contains(point))?;
    let (grip, held_ms) = match block.grips {
        Some([start, _]) if start.contains(point) => (VideoGrip::Start, segment.start_ms),
        Some([_, end]) if end.contains(point) => (VideoGrip::End, segment.end_ms()),
        _ if point.y >= block.rect.origin.y + TITLE_H => {
            return Some(TimelineHit::VideoFilm {
                node_id: lane.node_id.clone(),
                segment_id: segment.id.clone(),
            });
        }
        _ => (VideoGrip::Body, segment.start_ms),
    };
    Some(TimelineHit::Video {
        node_id: lane.node_id.clone(),
        segment_id: segment.id.clone(),
        grip,
        held_ms,
    })
}

pub(crate) fn paint(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    lane: &VideoLane,
    blocks: &[VideoBlock],
    lane_rect: Rect,
    px_per_ms: f32,
) {
    let film = video_frames::film_strip(&lane.source);
    let shown = (lane_rect.origin.x, lane_rect.origin.x + lane_rect.size.x);
    for (segment, block) in lane.segments.iter().zip(blocks) {
        // Parts cut from one another touch; a hairline of lane keeps them apart.
        let rect = Rect::xywh(
            block.rect.origin.x + 0.5,
            block.rect.origin.y,
            (block.rect.size.x - 1.0).max(1.0),
            BLOCK_H,
        );
        let right = rect.origin.x + rect.size.x;
        if right < shown.0 || rect.origin.x > shown.1 {
            continue;
        }
        let selected = !lane.picked_range && lane.selected.as_ref() == Some(&segment.id);
        cx.backend.fill_round_rect(rect, RADIUS, theme.muted);
        cx.backend
            .fill_round_rect(rect, RADIUS, tint(theme.primary, 0.35));
        cx.backend.save();
        cx.backend.clip_round_rect(rect, RADIUS);
        if let Some(film) = &film {
            // Tiles hang from the recording's own start, so trimming uncovers
            // pictures instead of sliding them.
            let zero = block.rect.origin.x - segment.trim_start_ms as f32 * px_per_ms;
            let length = lane.source_duration_ms as f32 * px_per_ms;
            let span = (rect.origin.x.max(shown.0), right.min(shown.1));
            paint_film(cx, film, slot(lane), (zero, length), span, rect.origin.y);
        }
        let title = Rect::xywh(rect.origin.x, rect.origin.y, rect.size.x, TITLE_H);
        let band = if selected {
            theme.primary
        } else {
            tint(BLACK, 0.55)
        };
        cx.backend.fill_rect(title, band);
        cx.backend.restore();
        paint_caption(cx, segment, lane.has_audio, title);
        if selected {
            cx.backend
                .stroke_round_rect(rect, RADIUS, theme.primary, 2.0);
        } else {
            let edge = tint(theme.foreground, 0.22);
            cx.backend.stroke_round_rect(rect, RADIUS, edge, 1.0);
        }
        for (index, grip) in block.grips.into_iter().flatten().enumerate() {
            let radii = match index {
                0 => [RADIUS, 0.0, 0.0, RADIUS],
                _ => [0.0, RADIUS, RADIUS, 0.0],
            };
            let bar = if selected {
                cx.backend
                    .fill_round_rect_per_corner(grip, radii, theme.primary);
                theme.primary_foreground
            } else {
                cx.backend
                    .fill_round_rect_per_corner(grip, radii, tint(BLACK, 0.4));
                tint(WHITE, 0.85)
            };
            let x = grip.origin.x + (GRIP_W - 2.0) / 2.0;
            let y = grip.origin.y + (BLOCK_H - 14.0) / 2.0;
            cx.backend
                .fill_round_rect(Rect::xywh(x, y, 2.0, 14.0), 1.0, bar);
        }
    }
}

pub(crate) const BLACK: Color = Color {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};
pub(crate) const WHITE: Color = Color {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

pub(crate) fn tint(color: Color, a: f32) -> Color {
    Color { a, ..color }
}

/// Names the film strip's texture apart from the canvas' pictures.
fn slot(lane: &VideoLane) -> u64 {
    !video_frames::place_of(&lane.node_id)
}

/// Fill `span` with the film of a recording that starts at `zero` and is
/// `length` wide on screen.
fn paint_film(
    cx: &mut PaintCx<'_>,
    film: &FilmStrip,
    slot: u64,
    (zero, length): (f32, f32),
    (left, right): (f32, f32),
    top: f32,
) {
    if film.count == 0 || film.frame.height == 0 || length <= 0.0 {
        return;
    }
    let strip_w = film.frame.width as f32 * BLOCK_H / film.frame.height as f32;
    let tile_w = strip_w / film.count as f32;
    let mut tile = ((left - zero) / tile_w).floor().max(0.0);
    while zero + tile * tile_w < right {
        let x = zero + tile * tile_w;
        let middle = ((tile + 0.5) * tile_w / length).clamp(0.0, 1.0);
        let picture = ((middle * film.count as f32) as u32).min(film.count - 1);
        tile += 1.0;
        if picture >= film.ready {
            continue;
        }
        cx.backend.save();
        cx.backend.clip_rect(Rect::xywh(x, top, tile_w, BLOCK_H));
        let placement = VideoFramePlacement {
            rect: Rect::xywh(x - picture as f32 * tile_w, top, strip_w, BLOCK_H),
            mode: ImageDrawMode::Fill,
            adjustments: ImageAdjustments::default(),
            opacity: 1.0,
            corner_radius: 0.0,
            transform: None,
            blend_mode: ImageBlendMode::Normal,
            tile_scale: 1.0,
        };
        cx.backend.draw_video_frame(slot, &film.frame, placement);
        cx.backend.restore();
    }
}

/// The part's length and how loud it plays, where its title has room.
fn paint_caption(cx: &mut PaintCx<'_>, segment: &VideoSegment, has_audio: bool, title: Rect) {
    let mut caption = format!("{:.2} s", segment.duration_ms as f64 / 1000.0);
    let silent = has_audio && segment.muted;
    if has_audio && !segment.muted && segment.volume != 1.0 {
        caption += &format!(" · {:.0}%", segment.volume * 100.0);
    }
    let glyph_w = if silent { 15.0 } else { 0.0 };
    let width = text_metrics::measure_chrome(cx.backend, &caption, 10.0) + glyph_w;
    let x = title.origin.x + GRIP_W + 6.0;
    if width + GRIP_W * 2.0 + 12.0 > title.size.x {
        return;
    }
    if silent {
        icon_at(cx, Icon::VolumeX, x, title, WHITE);
    }
    text(cx, &caption, x + glyph_w, title, 10.0, WHITE);
}

/// Start dragging what was pressed, and select its part.
pub(crate) fn press(state: &mut EditorState, drag: MotionTimelineDrag, anchor: TimelineDragAnchor) {
    let MotionTimelineDrag::Video {
        node_id,
        segment_id,
        ..
    } = &drag
    else {
        return;
    };
    state.select_motion_lane(node_id);
    state.clear_motion_keyframe_selection();
    state.editor_ui.motion_timeline.video_selection = Some((node_id.clone(), segment_id.clone()));
    state.begin_motion_timeline_drag_at(drag, anchor);
}

/// Open the menu for the selected part of `lane`, else the one under the
/// playhead, else its first.
pub(crate) fn open_menu(state: &mut EditorState, lane: &VideoLane) {
    let playhead = state.editor_ui.motion_timeline.playhead_ms.max(0.0) as u64;
    let selected = (lane.segments.iter()).find(|part| lane.selected.as_ref() == Some(&part.id));
    let under =
        (lane.segments.iter()).find(|part| (part.start_ms..part.end_ms()).contains(&playhead));
    let Some(segment) = selected.or(under).or(lane.segments.first()) else {
        return;
    };
    state.select_motion_lane(&lane.node_id);
    state.clear_motion_keyframe_selection();
    let timeline = &mut state.editor_ui.motion_timeline;
    timeline.video_selection = Some((lane.node_id.clone(), segment.id.clone()));
    timeline.video_menu_open = true;
}

/// The open menu, if there is one.
pub(crate) fn menu(state: &EditorState, manual_ids: &[String]) -> Option<VideoMenu> {
    let timeline = &state.editor_ui.motion_timeline;
    let (node_id, segment_id) = timeline
        .video_selection
        .as_ref()
        .filter(|_| timeline.video_menu_open)?;
    let video =
        find_node(state.active_children(), &NodeId::new(node_id)).and_then(timeline_video)?;
    let segment = state.video_segment(node_id, segment_id)?;
    let locale = state.editor_ui.effective_locale();
    let playhead = timeline.playhead_ms;
    let mut split = LaneMenuRow::new(
        op_i18n::translate(locale, "video.split"),
        VideoEdit::SplitAt(playhead),
    );
    split.enabled = state.can_split_video(node_id, segment_id, playhead);
    let mut rows = vec![split];
    if video.has_audio {
        rows.extend(sound_rows(
            segment.muted,
            segment.volume,
            locale,
            VideoEdit::ToggleMuted,
            VideoEdit::Volume,
        ));
    }
    rows.extend(trigger_rows(
        (video.trigger, video.clip_id.as_deref()),
        manual_ids,
        locale,
        VideoEdit::Trigger,
    ));
    rows.push(delete_row(locale, VideoEdit::Remove));
    Some(LaneMenu {
        node_id: node_id.clone(),
        item_id: segment_id.clone(),
        rows,
    })
}

/// Run the pressed row of the open menu.
pub(crate) fn activate(state: &mut EditorState, menu: &VideoMenu, row: usize, now_ms: u64) {
    let Some(row) = menu.rows.get(row).filter(|row| row.enabled) else {
        return;
    };
    if state.allows_document_edit(VIDEO_EDIT, now_ms) {
        state.edit_video_segment(&menu.node_id, &menu.item_id, row.action.clone());
    }
}

/// The part the header's tools act on: the selected one, else the one under
/// the playhead of the selected layer.
fn picked(state: &EditorState) -> Option<(String, String)> {
    selected(state).or_else(|| {
        let id = &state.selection.anchor;
        let video = find_node(state.active_children(), id).and_then(timeline_video)?;
        let playhead = state.editor_ui.motion_timeline.playhead_ms.max(0.0) as u64;
        let part = (video.segments.iter())
            .find(|part| (part.start_ms..part.end_ms()).contains(&playhead))?;
        Some((id.as_str().to_owned(), part.id.clone()))
    })
}

/// An edit the header offers for a part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoTool {
    Split,
    Mute,
    Delete,
}

impl VideoTool {
    pub const ALL: [Self; 3] = [Self::Split, Self::Mute, Self::Delete];

    /// The scissors cut the picked stretch out, else split at the playhead.
    pub(crate) fn label(self, range: bool) -> &'static str {
        match self {
            Self::Split if range => "video.cutRange",
            Self::Split => "video.split",
            Self::Mute => "audio.mute",
            Self::Delete => "common.delete",
        }
    }
}

/// What the header's tools can do now.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct VideoTools {
    /// The layer and part they act on; without one they are all disabled.
    part: Option<(String, String)>,
    /// They act on the picked stretch instead.
    range: bool,
    can_split: bool,
    has_audio: bool,
    muted: bool,
}

impl VideoTools {
    pub(crate) fn enabled(&self, tool: VideoTool) -> bool {
        match tool {
            VideoTool::Mute => self.has_audio,
            _ if self.range => true,
            VideoTool::Split => self.can_split,
            VideoTool::Delete => self.part.is_some(),
        }
    }

    pub(crate) fn icon(&self, tool: VideoTool) -> Icon {
        match tool {
            VideoTool::Split => Icon::Scissors,
            VideoTool::Mute if self.muted => Icon::VolumeX,
            VideoTool::Mute => Icon::Volume2,
            VideoTool::Delete => Icon::Trash,
        }
    }
}

/// The tools, while the open tab has a video.
pub(crate) fn tools(state: &EditorState, rows: &[TimelineRow]) -> Option<VideoTools> {
    let lanes: Vec<_> = (rows.iter())
        .filter_map(|row| match &row.lane {
            TimelineLane::Video(lane) => Some(lane),
            _ => None,
        })
        .collect();
    if lanes.is_empty() {
        return None;
    }
    if let Some(range) = state.video_range() {
        let lane = lanes.iter().find(|lane| lane.node_id == range.node_id)?;
        return Some(VideoTools {
            range: true,
            has_audio: lane.has_audio,
            muted: state.video_range_muted(),
            ..VideoTools::default()
        });
    }
    let part = picked(state).and_then(|(node_id, segment_id)| {
        let lane = lanes.iter().find(|lane| lane.node_id == node_id)?;
        let muted = state.video_segment(&node_id, &segment_id)?.muted;
        Some((lane.has_audio, muted, (node_id, segment_id)))
    });
    let Some((has_audio, muted, (node_id, segment_id))) = part else {
        return Some(VideoTools::default());
    };
    let playhead = state.editor_ui.motion_timeline.playhead_ms;
    Some(VideoTools {
        can_split: state.can_split_video(&node_id, &segment_id, playhead),
        has_audio,
        muted,
        range: false,
        part: Some((node_id, segment_id)),
    })
}

pub(crate) fn use_tool(state: &mut EditorState, tools: &VideoTools, tool: VideoTool, now_ms: u64) {
    if !tools.enabled(tool) || !state.allows_document_edit(VIDEO_EDIT, now_ms) {
        return;
    }
    if tools.range {
        state.edit_video_range(match tool {
            VideoTool::Split | VideoTool::Delete => VideoRangeEdit::Cut,
            VideoTool::Mute => VideoRangeEdit::ToggleMuted,
        });
        return;
    }
    let Some((node_id, segment_id)) = &tools.part else {
        return;
    };
    let edit = match tool {
        VideoTool::Split => VideoEdit::SplitAt(state.editor_ui.motion_timeline.playhead_ms),
        VideoTool::Mute => VideoEdit::ToggleMuted,
        VideoTool::Delete => VideoEdit::Remove,
    };
    state.edit_video_segment(node_id, segment_id, edit);
}

/// The selected part, while it exists.
pub(crate) fn selected(state: &EditorState) -> Option<(String, String)> {
    let (node_id, segment_id) = state.editor_ui.motion_timeline.video_selection.as_ref()?;
    state.video_segment(node_id, segment_id)?;
    Some((node_id.clone(), segment_id.clone()))
}

/// The row whose menu is open.
pub(crate) fn menu_row(rows: &[TimelineRow], menu: &VideoMenu) -> Option<usize> {
    rows.iter().position(
        |row| matches!(&row.lane, TimelineLane::Video(lane) if lane.node_id == menu.node_id),
    )
}

/// Whether `node` already has a lane of its own for its video.
pub(crate) fn has_lane(node: &PenNode, trigger: Option<&ClipTrigger>) -> bool {
    timeline_video(node).is_some_and(|video| {
        trigger.is_some_and(|trigger| {
            op_editor_core::video_tracks::starts_with(
                video.trigger,
                video.clip_id.as_deref(),
                trigger,
            )
        })
    }) && !node.id_str().is_empty()
}

const _: () = assert!(BLOCK_H < VIDEO_ROW_H);

#[cfg(test)]
#[path = "motion_timeline_video_tests.rs"]
mod tests;
