//! A stretch of a video picked on the timeline, and the edits that act on
//! just that stretch: cut it out, keep only it, or silence it. The picked
//! stretch is UI state; every edit is one undo step.

use crate::video_edit::split;
use crate::video_tracks::{timeline_video, VideoSegment, VideoTimeline, MIN_SEGMENT_MS};
use crate::walkers::find_node;
use crate::{EditorState, NodeId};

/// Part of the timeline of the video on layer `node_id`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoRange {
    pub node_id: String,
    pub from_ms: u64,
    pub to_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoRangeEdit {
    /// Take the stretch out; what follows moves up against what came before.
    Cut,
    /// Take out everything else. The result starts where the video did.
    Keep,
    ToggleMuted,
}

/// The stretch between `from` and `at` that an edit can act on. An end that
/// would leave a sliver of a part moves to that part's own end, and a stretch
/// shorter than the shortest part grows towards `at`.
fn usable(segments: &[VideoSegment], from: f64, at: f64) -> Option<(u64, u64)> {
    let (first, last) = (segments.first()?.start_ms, segments.last()?.end_ms());
    let whole = |ms: f64| (ms.max(0.0).round() as u64).clamp(first, last);
    let (mut start, mut end) = (whole(from.min(at)), whole(from.max(at)));
    if end - start < MIN_SEGMENT_MS {
        if at >= from {
            end = (start + MIN_SEGMENT_MS).min(last);
        } else {
            start = end.saturating_sub(MIN_SEGMENT_MS).max(first);
        }
    }
    let settle = |ms: u64| {
        let inside = segments
            .iter()
            .find(|part| part.start_ms < ms && ms < part.end_ms());
        match inside {
            Some(part) if ms - part.start_ms < MIN_SEGMENT_MS => part.start_ms,
            Some(part) if part.end_ms() - ms < MIN_SEGMENT_MS => part.end_ms(),
            _ => ms,
        }
    };
    let (start, end) = (settle(start), settle(end));
    let covers = segments
        .iter()
        .any(|part| part.start_ms < end && start < part.end_ms());
    (covers && end >= start + MIN_SEGMENT_MS).then_some((start, end))
}

/// `segments` split at both ends of `from..to`.
fn carved(segments: &[VideoSegment], from: u64, to: u64) -> Vec<VideoSegment> {
    let mut segments = segments.to_vec();
    for at in [from, to] {
        let inside = (segments.iter()).position(|part| part.start_ms < at && at < part.end_ms());
        if let Some(halves) = inside.and_then(|index| split(&segments, index, at as f64)) {
            segments = halves;
        }
    }
    segments
}

fn within(part: &VideoSegment, from: u64, to: u64) -> bool {
    from <= part.start_ms && part.end_ms() <= to
}

/// `segments` without `from..to`, and what followed it moved up.
pub(crate) fn cut(segments: &[VideoSegment], from: u64, to: u64) -> Vec<VideoSegment> {
    let mut left = carved(segments, from, to);
    left.retain(|part| !within(part, from, to));
    for part in left.iter_mut().filter(|part| part.start_ms >= to) {
        part.start_ms -= to - from;
    }
    left
}

/// Only what `segments` play in `from..to`, starting where they started.
fn kept(segments: &[VideoSegment], from: u64, to: u64) -> Vec<VideoSegment> {
    let mut left = carved(segments, from, to);
    left.retain(|part| within(part, from, to));
    let begins = segments.first().map_or(0, |part| part.start_ms);
    let early = left.first().map_or(0, |part| part.start_ms - begins);
    for part in &mut left {
        part.start_ms -= early;
    }
    left
}

impl EditorState {
    /// The picked stretch, while the video still plays there.
    pub fn video_range(&self) -> Option<&VideoRange> {
        let range = self.editor_ui.motion_timeline.video_range.as_ref()?;
        let node = find_node(self.active_children(), &NodeId::new(&range.node_id))?;
        let segments = &timeline_video(node)?.segments;
        let (from, to) = (range.from_ms as f64, range.to_ms as f64);
        (usable(segments, from, to) == Some((range.from_ms, range.to_ms))).then_some(range)
    }

    /// Pick the stretch of `node_id`'s video between `from` and `at`, which
    /// the pointer holds, and show the picture there.
    pub(crate) fn pick_video_range(&mut self, node_id: &str, from: f64, at: f64, now_ms: u64) {
        let picked = find_node(self.active_children(), &NodeId::new(node_id))
            .and_then(timeline_video)
            .and_then(|video| usable(&video.segments, from, at));
        self.editor_ui.motion_timeline.video_range = picked.map(|(from_ms, to_ms)| VideoRange {
            node_id: node_id.to_owned(),
            from_ms,
            to_ms,
        });
        if let Some((from_ms, to_ms)) = picked {
            // The last picture of the stretch, not the first one after it.
            let shown = if at >= from { to_ms - 1 } else { from_ms };
            self.pause_motion_playback();
            self.scrub_motion_playhead(shown as f64, now_ms);
        }
    }

    /// Whether every part the picked stretch touches is silent.
    pub fn video_range_muted(&self) -> bool {
        let Some(range) = self.video_range() else {
            return false;
        };
        find_node(self.active_children(), &NodeId::new(&range.node_id))
            .and_then(timeline_video)
            .is_some_and(|video| {
                (video.segments.iter())
                    .filter(|part| part.start_ms < range.to_ms && range.from_ms < part.end_ms())
                    .all(|part| part.muted)
            })
    }

    /// Apply an edit to the picked stretch. Cutting everything removes the
    /// layer. Returns whether the document changed.
    pub fn edit_video_range(&mut self, edit: VideoRangeEdit) -> bool {
        let Some(VideoRange {
            node_id,
            from_ms: from,
            to_ms: to,
        }) = self.video_range().cloned()
        else {
            return false;
        };
        let id = NodeId::new(&node_id);
        let Some(video) = find_node(self.active_children(), &id).and_then(timeline_video) else {
            return false;
        };
        let mut timeline = VideoTimeline::of(video);
        let begins = timeline.segments[0].start_ms;
        let playhead = match edit {
            VideoRangeEdit::Cut => {
                timeline.segments = cut(&timeline.segments, from, to);
                from
            }
            VideoRangeEdit::Keep => {
                timeline.segments = kept(&timeline.segments, from, to);
                begins
            }
            VideoRangeEdit::ToggleMuted => {
                let muted = !self.video_range_muted();
                timeline.segments = carved(&timeline.segments, from, to);
                for part in &mut timeline.segments {
                    if within(part, from, to) {
                        part.muted = muted;
                    }
                }
                return self.write_video_timeline(id, timeline);
            }
        };
        let changed = self.write_video_timeline(id, timeline);
        if changed {
            let ui = &mut self.editor_ui.motion_timeline;
            ui.video_range = None;
            ui.video_selection = None;
            ui.playhead_ms = playhead as f64;
        }
        changed
    }
}

#[cfg(test)]
#[path = "video_range_tests.rs"]
mod tests;
