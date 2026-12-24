//! The parts of embedded videos that play on the motion timeline: access and
//! validation shared by the editor, previews and export.
//!
//! An image layer whose `video` has segments is an edited video. One without
//! segments only references a recording for Preview and web export, and never
//! shows on the timeline.

use crate::audio_tracks::MAX_AUDIO_TIMELINE_MS;
use crate::pen_node_ext::PenNodeExt;
use jian_core::motion::ClipTrigger;
use jian_ops_schema::motion::MotionTrigger;
use jian_ops_schema::node::PenNode;
pub use jian_ops_schema::node::{picture_position_ms, VideoMeta, VideoSegment};
use jian_ops_schema::PenDocument;

/// The least of a recording an edit leaves behind.
pub const MIN_SEGMENT_MS: u64 = 100;
pub const MAX_VIDEO_SEGMENTS: usize = 256;

/// Where a video's parts sit and which clip's clock they follow.
#[derive(Debug, Clone, PartialEq)]
pub struct VideoTimeline {
    pub segments: Vec<VideoSegment>,
    pub trigger: MotionTrigger,
    pub clip_id: Option<String>,
}

impl VideoTimeline {
    pub fn of(video: &VideoMeta) -> Self {
        Self {
            segments: video.segments.clone(),
            trigger: video.trigger,
            clip_id: video.clip_id.clone(),
        }
    }
}

/// The video `node` plays on the timeline, if it is an edited one.
pub fn timeline_video(node: &PenNode) -> Option<&VideoMeta> {
    crate::video_node_props::video_node(node).filter(|video| !video.segments.is_empty())
}

/// The first document format that describes a video's parts.
const FORMAT_WITH_PARTS: (u32, u32) = (1, 3);

/// Declare the format `doc` needs now that it holds edited videos, so that an
/// app too old for them says so instead of dropping the edits in silence.
pub(crate) fn declare_format(doc: &mut PenDocument) {
    let declared = jian_ops_schema::version::parse(doc.format_version.as_deref());
    if declared < FORMAT_WITH_PARTS {
        let (major, minor) = FORMAT_WITH_PARTS;
        doc.format_version = Some(format!("{major}.{minor}"));
    }
}

/// Whether `node` or a layer in it is an edited video.
pub(crate) fn holds_timeline_video(node: &PenNode) -> bool {
    timeline_video(node).is_some()
        || (node.children()).is_some_and(|children| children.iter().any(holds_timeline_video))
}

/// Whether `trigger` starts something declared with `declared` and `clip_id`.
pub fn starts_with(declared: MotionTrigger, clip_id: Option<&str>, trigger: &ClipTrigger) -> bool {
    match trigger {
        ClipTrigger::Mount => declared == MotionTrigger::Mount,
        ClipTrigger::InView => declared == MotionTrigger::InView,
        ClipTrigger::Manual(id) => {
            declared == MotionTrigger::Manual && clip_id.map(str::trim) == Some(id.trim())
        }
    }
}

/// The declaration a new video or recording needs to follow `trigger`.
pub fn declared_trigger(trigger: &ClipTrigger) -> (MotionTrigger, Option<String>) {
    match trigger {
        ClipTrigger::Mount => (MotionTrigger::Mount, None),
        ClipTrigger::InView => (MotionTrigger::InView, None),
        ClipTrigger::Manual(id) => (MotionTrigger::Manual, Some(id.clone())),
    }
}

/// Visible videos under `root` (itself included) that `trigger` starts, with
/// the id of the layer holding each.
pub fn collect_videos<'a>(
    root: &'a PenNode,
    trigger: &ClipTrigger,
) -> Vec<(&'a str, &'a VideoMeta)> {
    fn walk<'a>(node: &'a PenNode, trigger: &ClipTrigger, out: &mut Vec<(&'a str, &'a VideoMeta)>) {
        if node.base().visible == Some(false) {
            return;
        }
        if let Some(video) = timeline_video(node) {
            if starts_with(video.trigger, video.clip_id.as_deref(), trigger) {
                out.push((node.id_str(), video));
            }
        }
        for child in node.children().into_iter().flatten() {
            walk(child, trigger, out);
        }
    }
    let mut videos = Vec::new();
    walk(root, trigger, &mut videos);
    videos
}

/// When the last part of any matching video ends.
pub fn video_duration_ms(root: &PenNode, trigger: &ClipTrigger) -> u64 {
    collect_videos(root, trigger)
        .into_iter()
        .filter_map(|(_, video)| video.segments.last())
        .map(VideoSegment::end_ms)
        .max()
        .unwrap_or(0)
}

/// When the last recording or video that `trigger` starts ends.
pub fn media_duration_ms(root: &PenNode, trigger: &ClipTrigger) -> u64 {
    video_duration_ms(root, trigger).max(crate::audio_tracks::audio_duration_ms(root, trigger))
}

/// Whether anything that `trigger` starts can be heard.
pub fn has_sound(root: &PenNode, trigger: &ClipTrigger) -> bool {
    crate::audio_tracks::audio_duration_ms(root, trigger) > 0
        || collect_videos(root, trigger)
            .into_iter()
            .any(|(_, video)| audible_segments(video).next().is_some())
}

/// The parts of `video` that can be heard.
pub fn audible_segments(video: &VideoMeta) -> impl Iterator<Item = &VideoSegment> {
    video
        .segments
        .iter()
        .filter(|segment| video.has_audio && !segment.muted && segment.volume > 0.0)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoTimelineError {
    NotAVideo,
    NoSegments,
    TooManySegments,
    InvalidId,
    InvalidTiming,
    InvalidVolume,
    ManualClipMissing,
}

impl std::fmt::Display for VideoTimelineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotAVideo => "the layer has no embedded video",
            Self::NoSegments => "a video needs at least one part",
            Self::TooManySegments => "a video supports at most 256 parts",
            Self::InvalidId => "part ids must be unique and not empty",
            Self::InvalidTiming => {
                "parts must stay inside the recording and ten minutes, in order, without overlap"
            }
            Self::InvalidVolume => "volume must be a finite number between 0 and 2",
            Self::ManualClipMissing => "a manual video requires a clip id",
        })
    }
}

impl std::error::Error for VideoTimelineError {}

/// Check a timeline against the recording it plays.
pub fn validate_video_timeline(
    timeline: &VideoTimeline,
    source_duration_ms: u64,
) -> Result<(), VideoTimelineError> {
    if timeline.segments.is_empty() {
        return Err(VideoTimelineError::NoSegments);
    }
    if timeline.segments.len() > MAX_VIDEO_SEGMENTS {
        return Err(VideoTimelineError::TooManySegments);
    }
    let mut ids = std::collections::HashSet::new();
    let mut free_from = 0;
    for segment in &timeline.segments {
        if segment.id.trim().is_empty() || !ids.insert(segment.id.as_str()) {
            return Err(VideoTimelineError::InvalidId);
        }
        let inside_recording = segment
            .trim_start_ms
            .checked_add(segment.duration_ms)
            .is_some_and(|end| end <= source_duration_ms);
        if segment.duration_ms == 0
            || !inside_recording
            || segment.start_ms < free_from
            || segment.end_ms() > MAX_AUDIO_TIMELINE_MS
        {
            return Err(VideoTimelineError::InvalidTiming);
        }
        free_from = segment.end_ms();
        if !segment.volume.is_finite() || !(0.0..=2.0).contains(&segment.volume) {
            return Err(VideoTimelineError::InvalidVolume);
        }
    }
    let named = timeline
        .clip_id
        .as_deref()
        .is_some_and(|id| !id.trim().is_empty());
    if timeline.trigger == MotionTrigger::Manual && !named {
        return Err(VideoTimelineError::ManualClipMissing);
    }
    Ok(())
}

#[cfg(test)]
#[path = "video_tracks_tests.rs"]
pub(crate) mod tests;
