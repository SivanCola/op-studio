//! Cutting an embedded video: moving, trimming, splitting and removing its
//! parts, and how loud each one is. Every edit is one undo step.

use crate::audio_tracks::MAX_AUDIO_TIMELINE_MS;
use crate::motion_edit::MotionCommand;
use crate::video_tracks::{timeline_video, VideoSegment, VideoTimeline, MIN_SEGMENT_MS};
use crate::walkers::find_node;
use crate::{EditorState, NodeId};
use jian_ops_schema::motion::MotionTrigger;

/// A change from a video part's menu.
#[derive(Debug, Clone, PartialEq)]
pub enum VideoEdit {
    ToggleMuted,
    /// Volume in percent.
    Volume(u8),
    /// Cut the part in two at this timeline position.
    SplitAt(f64),
    /// Start the whole video with the screen, when it scrolls into view, or
    /// with the manual animations of this id.
    Trigger(MotionTrigger, Option<String>),
    Remove,
}

/// Which side of a part a drag holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoGrip {
    /// The whole part: it moves.
    Body,
    /// Its beginning or end: it is trimmed and everything else stays put.
    Start,
    End,
}

/// `segments` after dragging what `grip` holds of part `index` to `at_ms`.
/// The result always validates: a trim stops at the recording's ends and at
/// neighbouring parts, and a moved part lands in the nearest gap it fits.
pub fn dragged(
    segments: &[VideoSegment],
    index: usize,
    grip: VideoGrip,
    at_ms: f64,
    source_duration_ms: u64,
) -> Vec<VideoSegment> {
    let mut segments = segments.to_vec();
    let Some(held) = segments.get(index).cloned() else {
        return segments;
    };
    let at = at_ms.max(0.0).round() as u64;
    match grip {
        VideoGrip::Body => {
            segments.remove(index);
            let start = nearest_gap(&segments, held.duration_ms, at).unwrap_or(held.start_ms);
            let place = segments.partition_point(|other| other.start_ms < start);
            segments.insert(
                place,
                VideoSegment {
                    start_ms: start,
                    ..held
                },
            );
        }
        VideoGrip::Start => {
            let end = held.end_ms();
            let before = index.checked_sub(1).map_or(0, |i| segments[i].end_ms());
            let recording_start = held.start_ms.saturating_sub(held.trim_start_ms);
            let latest = held.start_ms.max(end.saturating_sub(MIN_SEGMENT_MS));
            let start = at.clamp(before.max(recording_start).min(latest), latest);
            segments[index] = VideoSegment {
                start_ms: start,
                trim_start_ms: held.trim_start_ms + start - held.start_ms,
                duration_ms: end - start,
                ..held
            };
        }
        VideoGrip::End => {
            let after = segments
                .get(index + 1)
                .map_or(MAX_AUDIO_TIMELINE_MS, |next| next.start_ms);
            let recording_end =
                held.start_ms + source_duration_ms.saturating_sub(held.trim_start_ms);
            let earliest = held.end_ms().min(held.start_ms + MIN_SEGMENT_MS);
            let end = at.clamp(earliest, after.min(recording_end).max(earliest));
            segments[index].duration_ms = end - held.start_ms;
        }
    }
    segments
}

/// The start closest to `wanted` at which `length` fits between `others`.
fn nearest_gap(others: &[VideoSegment], length: u64, wanted: u64) -> Option<u64> {
    let opens = std::iter::once(0).chain(others.iter().map(VideoSegment::end_ms));
    let closes = others
        .iter()
        .map(|segment| segment.start_ms)
        .chain([MAX_AUDIO_TIMELINE_MS]);
    opens
        .zip(closes)
        .filter_map(|(open, close)| {
            let last = close.checked_sub(length)?;
            (last >= open).then(|| wanted.clamp(open, last))
        })
        .min_by_key(|start| start.abs_diff(wanted))
}

/// Both halves of part `index` cut at `at_ms`, or `None` when either would be
/// too short to keep.
pub(crate) fn split(
    segments: &[VideoSegment],
    index: usize,
    at_ms: f64,
) -> Option<Vec<VideoSegment>> {
    let held = segments.get(index)?;
    let first = (at_ms.max(0.0).round() as u64).checked_sub(held.start_ms)?;
    let second = held.duration_ms.checked_sub(first)?;
    if first < MIN_SEGMENT_MS || second < MIN_SEGMENT_MS {
        return None;
    }
    let mut segments = segments.to_vec();
    let rest = VideoSegment {
        id: unused_id(&segments),
        start_ms: held.start_ms + first,
        trim_start_ms: held.trim_start_ms + first,
        duration_ms: second,
        ..held.clone()
    };
    segments[index].duration_ms = first;
    segments.insert(index + 1, rest);
    Some(segments)
}

fn unused_id(segments: &[VideoSegment]) -> String {
    (segments.len() + 1..)
        .map(|number| format!("part-{number}"))
        .find(|id| segments.iter().all(|segment| segment.id != *id))
        .expect("an unbounded range holds an unused number")
}

impl EditorState {
    /// The part `segment_id` of the video on layer `node_id`.
    pub fn video_segment(&self, node_id: &str, segment_id: &str) -> Option<&VideoSegment> {
        timeline_video(find_node(self.active_children(), &NodeId::new(node_id))?)?
            .segments
            .iter()
            .find(|segment| segment.id == segment_id)
    }

    /// Whether [`VideoEdit::SplitAt`] would cut this part.
    pub fn can_split_video(&self, node_id: &str, segment_id: &str, at_ms: f64) -> bool {
        self.video_segment(node_id, segment_id)
            .is_some_and(|segment| split(std::slice::from_ref(segment), 0, at_ms).is_some())
    }

    /// Apply a menu change to one part. Removing a part closes the gap it
    /// leaves; removing the only one removes the layer. Returns whether the
    /// document changed.
    pub fn edit_video_segment(&mut self, node_id: &str, segment_id: &str, edit: VideoEdit) -> bool {
        let id = NodeId::new(node_id);
        let Some(video) = find_node(self.active_children(), &id).and_then(timeline_video) else {
            return false;
        };
        let mut timeline = VideoTimeline::of(video);
        let segments = &mut timeline.segments;
        let Some(index) = segments.iter().position(|part| part.id == segment_id) else {
            return false;
        };
        match edit {
            VideoEdit::ToggleMuted => segments[index].muted = !segments[index].muted,
            VideoEdit::Volume(percent) => segments[index].volume = f32::from(percent) / 100.0,
            VideoEdit::SplitAt(at_ms) => match split(segments, index, at_ms) {
                Some(halves) => *segments = halves,
                None => return false,
            },
            VideoEdit::Trigger(trigger, clip_id) => {
                timeline.trigger = trigger;
                timeline.clip_id = clip_id;
            }
            VideoEdit::Remove => {
                let (from, to) = (segments[index].start_ms, segments[index].end_ms());
                *segments = crate::video_range::cut(segments, from, to);
            }
        }
        self.write_video_timeline(id, timeline)
    }

    /// Write the result of a drag. Returns whether the document changed.
    pub(crate) fn drag_video_segment(
        &mut self,
        node_id: &str,
        segment_id: &str,
        grip: VideoGrip,
        at_ms: f64,
    ) -> bool {
        let id = NodeId::new(node_id);
        let Some(video) = find_node(self.active_children(), &id).and_then(timeline_video) else {
            return false;
        };
        let mut timeline = VideoTimeline::of(video);
        let Some(index) = (timeline.segments.iter()).position(|part| part.id == segment_id) else {
            return false;
        };
        timeline.segments = dragged(
            &timeline.segments,
            index,
            grip,
            at_ms,
            video.source_duration_ms,
        );
        self.write_video_timeline(id, timeline)
    }

    /// Write the parts an edit left; the layer goes with the last of them.
    pub(crate) fn write_video_timeline(
        &mut self,
        node_id: NodeId,
        timeline: VideoTimeline,
    ) -> bool {
        if timeline.segments.is_empty() {
            self.commit_history();
            return self.apply(crate::EditorCommand::DeleteNode {
                node_id,
                page_id: None,
            });
        }
        self.apply_motion_edits(vec![MotionCommand::SetVideoTimeline { node_id, timeline }])
            .unwrap_or(false)
    }
}

#[cfg(test)]
#[path = "video_edit_tests.rs"]
mod tests;
