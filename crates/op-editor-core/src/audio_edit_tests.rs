use super::*;
use crate::editor_ui_state::{MotionTimelineDrag, TimelineDragAnchor};

fn state() -> EditorState {
    EditorState::from_document(
        serde_json::from_value(serde_json::json!({
            "version":"1.0.0","children":[{"id":"board","type":"frame","width":100,"height":100,
                "audioTracks":[{"id":"voice","name":"Voice","source":"data:audio/wav;base64,UklGRg==",
                    "durationMs":3000,"startMs":1000,"trimStartMs":200}]}]
        }))
        .unwrap(),
    )
}

fn track(state: &EditorState) -> &AudioTrack {
    state.audio_track("board", "voice").unwrap()
}

#[test]
fn every_menu_change_is_one_undo_step() {
    let mut state = state();
    for edit in [
        AudioEdit::ToggleMuted,
        AudioEdit::Volume(50),
        AudioEdit::Trigger(MotionTrigger::Manual, Some("intro".into())),
        AudioEdit::Rename(" Intro ".into()),
    ] {
        assert!(state.edit_audio_track("board", "voice", edit));
    }
    let edited = track(&state);
    assert!(edited.muted);
    assert_eq!(edited.volume, 0.5);
    assert_eq!(edited.name, "Intro");
    assert_eq!(edited.clip_id.as_deref(), Some("intro"));
    assert!(state.edit_audio_track("board", "voice", AudioEdit::Remove));
    assert!(state.audio_track("board", "voice").is_none());
    for _ in 0..5 {
        assert!(state.undo());
    }
    assert_eq!(track(&state).name, "Voice");
    assert!(!track(&state).muted);
}

#[test]
fn an_empty_name_and_a_missing_recording_change_nothing() {
    let mut state = state();
    assert!(!state.edit_audio_track("board", "voice", AudioEdit::Rename("  ".into())));
    assert!(!state.edit_audio_track("board", "gone", AudioEdit::Remove));
    assert!(!state.undo());
}

#[test]
fn trimming_keeps_the_sound_in_place() {
    let state = state();
    let later = trimmed(track(&state), 1500.0);
    assert_eq!((later.start_ms, later.trim_start_ms), (1500, 700));
    // Never past the recording's own start, nor to its very end.
    let full = trimmed(track(&state), 0.0);
    assert_eq!((full.start_ms, full.trim_start_ms), (800, 0));
    let least = trimmed(track(&state), 99_000.0);
    assert_eq!(least.duration_ms - least.trim_start_ms, MIN_AUDIBLE_MS);
}

#[test]
fn dragging_moves_and_trims_on_release() {
    let mut state = state();
    state.begin_motion_timeline_drag_at(
        MotionTimelineDrag::Audio {
            node_id: "board".into(),
            track_id: "voice".into(),
            trim: false,
            start_ms: 1000.0,
        },
        TimelineDragAnchor {
            pointer_ms: 1200.0,
            held_ms: 1000.0,
        },
    );
    state.drag_motion_timeline_to(1700.0, None, 0);
    assert_eq!(track(&state).start_ms, 1000, "a draft writes nothing");
    assert!(state.finish_motion_timeline_drag());
    assert_eq!(track(&state).start_ms, 1500);
    assert_eq!(track(&state).trim_start_ms, 200);
    state.begin_motion_timeline_drag_at(
        MotionTimelineDrag::Audio {
            node_id: "board".into(),
            track_id: "voice".into(),
            trim: true,
            start_ms: 1500.0,
        },
        TimelineDragAnchor {
            pointer_ms: 1500.0,
            held_ms: 1500.0,
        },
    );
    state.drag_motion_timeline_to(1800.0, None, 0);
    assert!(state.finish_motion_timeline_drag());
    assert_eq!(
        (track(&state).start_ms, track(&state).trim_start_ms),
        (1800, 500)
    );
    assert!(state.undo() && state.undo());
    assert_eq!(track(&state).start_ms, 1000);
}
