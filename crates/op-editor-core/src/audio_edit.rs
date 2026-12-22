//! Edits to one recording: what the timeline's lane menu and drags write.
//! Assistants reach the same fields through `update_audio_track`.

use crate::audio_tracks::{audio_tracks, AudioTrack};
use crate::motion_edit::MotionCommand;
use crate::walkers::find_node;
use crate::{EditorState, NodeId};
use jian_ops_schema::motion::MotionTrigger;

/// The least of a recording a trim leaves audible.
const MIN_AUDIBLE_MS: u64 = 100;

/// A change from a recording's menu.
#[derive(Debug, Clone, PartialEq)]
pub enum AudioEdit {
    ToggleMuted,
    /// Volume in percent.
    Volume(u8),
    /// Start with the screen, when it scrolls into view, or with the
    /// manual animations of this id.
    Trigger(MotionTrigger, Option<String>),
    Rename(String),
    Remove,
}

/// `track` with its audible part starting at `start_ms`; the sound itself
/// stays where it is on the timeline.
pub fn trimmed(track: &AudioTrack, start_ms: f64) -> AudioTrack {
    // Where the untrimmed recording would begin, which may be before zero.
    let origin = track.start_ms as i64 - track.trim_start_ms as i64;
    let last = track.duration_ms.saturating_sub(MIN_AUDIBLE_MS) as i64;
    let start = (start_ms.round() as i64).clamp(origin.max(0), (origin + last).max(0));
    AudioTrack {
        start_ms: start as u64,
        trim_start_ms: (start - origin).max(0) as u64,
        ..track.clone()
    }
}

impl EditorState {
    pub fn audio_track(&self, node_id: &str, track_id: &str) -> Option<&AudioTrack> {
        audio_tracks(find_node(self.active_children(), &NodeId::new(node_id))?)
            .iter()
            .find(|track| track.id == track_id)
    }

    /// Apply a menu change to one recording as one undo step.
    pub fn edit_audio_track(&mut self, node_id: &str, track_id: &str, edit: AudioEdit) -> bool {
        self.write_audio_track(node_id, track_id, |mut track| {
            match edit {
                AudioEdit::ToggleMuted => track.muted = !track.muted,
                AudioEdit::Volume(percent) => track.volume = f32::from(percent) / 100.0,
                AudioEdit::Trigger(trigger, clip_id) => {
                    track.trigger = trigger;
                    track.clip_id = clip_id;
                }
                AudioEdit::Rename(name) => track.name = name.trim().to_owned(),
                AudioEdit::Remove => return None,
            }
            Some(track)
        })
    }

    /// Replace one recording with what `edit` makes of it (`None` removes
    /// it) as one undo step. Returns whether the document changed.
    pub(crate) fn write_audio_track(
        &mut self,
        node_id: &str,
        track_id: &str,
        edit: impl FnOnce(AudioTrack) -> Option<AudioTrack>,
    ) -> bool {
        let id = NodeId::new(node_id);
        let Some(node) = find_node(self.active_children(), &id) else {
            return false;
        };
        let mut tracks = audio_tracks(node).to_vec();
        let Some(index) = tracks.iter().position(|track| track.id == track_id) else {
            return false;
        };
        match edit(tracks[index].clone()) {
            Some(track) => tracks[index] = track,
            None => {
                tracks.remove(index);
            }
        }
        self.apply_motion_edits(vec![MotionCommand::SetAudioTracks {
            node_id: id,
            tracks,
        }])
        .unwrap_or(false)
    }
}

#[cfg(test)]
#[path = "audio_edit_tests.rs"]
mod tests;
