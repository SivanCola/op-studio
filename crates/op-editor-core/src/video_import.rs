//! Placing an imported video: an image layer showing its first picture, with
//! the whole recording as one part on the motion timeline.

use crate::audio_tracks::MAX_AUDIO_TIMELINE_MS;
use crate::editor_ui_state::MotionTimelineTab;
use crate::pen_node_ext::PenNodeExt;
use crate::video_node_props::default_video_meta;
use crate::video_tracks::{
    declare_format, declared_trigger, timeline_video, VideoMeta, VideoSegment,
};
use crate::walkers::find_node;
use crate::{EditorState, NodeId};
use jian_core::motion::ClipTrigger;
use jian_ops_schema::node::container::LayoutMode;
use jian_ops_schema::node::{PenNode, VideoSrc};
use jian_ops_schema::sizing::SizingBehavior;
use jian_ops_schema::MotionTrigger;

/// Longest edge of a video placed outside a board, in document pixels.
const LOOSE_EDGE: f64 = 640.0;

/// A checked recording, ready to become a layer.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoAsset {
    pub name: String,
    /// The recording as a `data:` URL.
    pub source: VideoSrc,
    /// Its first picture as a `data:` URL.
    pub poster: String,
    pub width: u32,
    pub height: u32,
    pub duration_ms: u64,
    pub has_audio: bool,
}

/// Where a video goes, captured before a picker or worker lets the selection
/// change.
#[derive(Debug, Clone, PartialEq)]
pub struct NativeVideoRequest {
    pub document_generation: u64,
    pub start_ms: u64,
    pub trigger: ClipTrigger,
    pub place: VideoPlace,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VideoPlace {
    /// Fitted into this board, or into the view when it is gone.
    Board(String),
    /// Centred on a document point, inside the board there if any.
    Point(f64, f64),
    /// Centred in the view.
    View,
}

/// The centre nearest `at` that keeps `size` inside `room`. Rounding may leave
/// `size` a hair larger, so this does not demand that it fits.
fn within(at: f64, size: f64, room: f64) -> f64 {
    at.min(room - size / 2.0).max(size / 2.0)
}

impl EditorState {
    /// Ask the host to pick a video for the screen the timeline shows.
    pub fn request_native_video(&mut self) {
        if self.editor_ui.motion_timeline.video_busy {
            return;
        }
        let place = match self.motion_timeline_scope() {
            Some(PenNode::Frame(board)) => VideoPlace::Board(board.base.id.clone()),
            _ => VideoPlace::View,
        };
        let request = self.video_request(place);
        let timeline = &mut self.editor_ui.motion_timeline;
        timeline.playing = false;
        timeline.play_clock = None;
        timeline.video_request = Some(request);
    }

    /// A request to put a video at `place`, starting where the playhead is.
    pub fn video_request(&self, place: VideoPlace) -> NativeVideoRequest {
        let timeline = &self.editor_ui.motion_timeline;
        NativeVideoRequest {
            document_generation: self.document_generation(),
            start_ms: if timeline.open {
                timeline.playhead_ms.max(0.0) as u64
            } else {
                0
            },
            trigger: timeline
                .clip_trigger()
                .filter(|_| timeline.open)
                .unwrap_or(ClipTrigger::Mount),
            place,
        }
    }

    /// Insert `asset` as one undo step, select it and show it on the
    /// timeline. `None` when the document takes no new layers.
    pub fn insert_video(
        &mut self,
        asset: VideoAsset,
        request: &NativeVideoRequest,
    ) -> Option<NodeId> {
        let (width, height) = (f64::from(asset.width), f64::from(asset.height));
        if width <= 0.0 || height <= 0.0 || asset.duration_ms == 0 {
            return None;
        }
        let board = self.board_for(&request.place);
        let (size, centre) = match (&board, &request.place) {
            (Some(board), place) => {
                let scale = (board.width / width).min(board.height / height);
                let size = (width * scale, height * scale);
                let centre = match place {
                    // As near the point as the board's edges let it be.
                    VideoPlace::Point(x, y) => (
                        within(x - board.x, size.0, board.width),
                        within(y - board.y, size.1, board.height),
                    ),
                    _ => (board.width / 2.0, board.height / 2.0),
                };
                (size, centre)
            }
            (None, place) => {
                let scale = (LOOSE_EDGE / width.max(height)).min(1.0);
                let centre = match place {
                    VideoPlace::Point(x, y) => (*x, *y),
                    _ => self.view_centre(),
                };
                ((width * scale, height * scale), centre)
            }
        };
        // Inserting selects the new layer; the board receives it below.
        let id = self.insert_image_node_at_doc_point_sized(
            &asset.name,
            &asset.poster,
            asset.width,
            asset.height,
            centre,
        )?;
        let mut node = self.take_root(&id)?;
        if let PenNode::Image(image) = &mut node {
            image.base.x = Some(centre.0 - size.0 / 2.0);
            image.base.y = Some(centre.1 - size.1 / 2.0);
            image.width = Some(SizingBehavior::Number(size.0));
            image.height = Some(SizingBehavior::Number(size.1));
            image.video = Some(video_meta(&asset, request));
        }
        self.place_in(board, node);
        declare_format(&mut self.doc);
        self.set_single_selection(id.clone());
        self.show_on_timeline(&request.trigger);
        let clip_ms = self.motion_timeline_projection().clip_ms;
        self.editor_ui.motion_timeline.fit(clip_ms);
        self.mark_document_changed();
        Some(id)
    }

    fn view_centre(&self) -> (f64, f64) {
        let zoom = f64::from(self.viewport.zoom.max(0.001));
        (
            -f64::from(self.viewport.pan_x) / zoom,
            -f64::from(self.viewport.pan_y) / zoom,
        )
    }

    fn board_for(&self, place: &VideoPlace) -> Option<Board> {
        let boards = self.active_children().iter().filter_map(Board::of);
        let editable = |board: &Board| self.is_editable(&NodeId::new(&board.id));
        match place {
            VideoPlace::Board(id) => boards.filter(editable).find(|board| board.id == *id),
            VideoPlace::Point(x, y) => boards.filter(editable).find(|board| {
                (board.x..board.x + board.width).contains(x)
                    && (board.y..board.y + board.height).contains(y)
            }),
            VideoPlace::View => None,
        }
    }

    fn take_root(&mut self, id: &NodeId) -> Option<PenNode> {
        let roots = self.active_children_mut();
        let index = roots.iter().position(|node| node.id_str() == id.as_str())?;
        Some(roots.remove(index))
    }

    fn place_in(&mut self, board: Option<Board>, node: PenNode) {
        let children = board.as_ref().and_then(|board| {
            self.node_mut(&NodeId::new(&board.id))
                .and_then(|frame| frame.children_mut())
        });
        match (children, board) {
            // A board that arranges its layers puts new ones last; elsewhere
            // the first layer is the topmost one.
            (Some(children), Some(board)) if board.arranges => children.push(node),
            (Some(children), _) => children.insert(0, node),
            (None, _) => self.insert_node_above_selection(node),
        }
    }

    fn show_on_timeline(&mut self, trigger: &ClipTrigger) {
        let timeline = &mut self.editor_ui.motion_timeline;
        timeline.open = true;
        if timeline.clip_trigger().as_ref() != Some(trigger) {
            let (tab, id) = match trigger {
                ClipTrigger::Mount => (MotionTimelineTab::Mount, None),
                ClipTrigger::InView => (MotionTimelineTab::InView, None),
                ClipTrigger::Manual(id) => (MotionTimelineTab::Manual, Some(id.clone())),
            };
            timeline.show(tab, id);
        }
    }

    /// Show the layer's video on the timeline, the playhead on one of its
    /// parts. Returns whether it has one.
    pub fn edit_video_on_timeline(&mut self, id: &NodeId) -> bool {
        let Some(video) = find_node(self.active_children(), id).and_then(timeline_video) else {
            return false;
        };
        let trigger = match (video.trigger, video.clip_id.clone()) {
            (MotionTrigger::InView, _) => ClipTrigger::InView,
            (MotionTrigger::Manual, Some(id)) => ClipTrigger::Manual(id),
            _ => ClipTrigger::Mount,
        };
        let spans: Vec<std::ops::Range<f64>> = (video.segments.iter())
            .map(|part| part.start_ms as f64..part.end_ms() as f64)
            .collect();
        let was_open = self.editor_ui.motion_timeline.open;
        self.show_on_timeline(&trigger);
        if !was_open {
            let clip_ms = self.motion_timeline_projection().clip_ms;
            self.editor_ui.motion_timeline.fit(clip_ms);
        }
        let playhead_ms = &mut self.editor_ui.motion_timeline.playhead_ms;
        if !spans.iter().any(|span| span.contains(playhead_ms)) {
            *playhead_ms = spans.first().map_or(0.0, |span| span.start);
        }
        true
    }

    /// Whether the layer holds a video that plays on the timeline.
    pub fn is_timeline_video(&self, id: &NodeId) -> bool {
        find_node(self.active_children(), id)
            .and_then(timeline_video)
            .is_some()
    }
}

/// A frame at the top level of the page.
struct Board {
    id: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    arranges: bool,
}

impl Board {
    fn of(node: &PenNode) -> Option<Self> {
        let PenNode::Frame(frame) = node else {
            return None;
        };
        let (Some(SizingBehavior::Number(width)), Some(SizingBehavior::Number(height))) =
            (&frame.container.width, &frame.container.height)
        else {
            return None;
        };
        (*width > 0.0 && *height > 0.0).then(|| Self {
            id: frame.base.id.clone(),
            x: frame.base.x.unwrap_or(0.0),
            y: frame.base.y.unwrap_or(0.0),
            width: *width,
            height: *height,
            arranges: !matches!(frame.container.layout, None | Some(LayoutMode::None)),
        })
    }
}

fn video_meta(asset: &VideoAsset, request: &NativeVideoRequest) -> VideoMeta {
    let (trigger, clip_id) = declared_trigger(&request.trigger);
    let latest = MAX_AUDIO_TIMELINE_MS.saturating_sub(asset.duration_ms);
    VideoMeta {
        src: asset.source.clone(),
        autoplay: true,
        muted: false,
        hold_last_frame: true,
        segments: vec![VideoSegment {
            id: "part-1".into(),
            start_ms: request.start_ms.min(latest),
            trim_start_ms: 0,
            duration_ms: asset.duration_ms,
            volume: 1.0,
            muted: false,
        }],
        source_duration_ms: asset.duration_ms,
        has_audio: asset.has_audio,
        trigger,
        clip_id,
        ..default_video_meta()
    }
}

#[cfg(test)]
#[path = "video_import_tests.rs"]
mod tests;
