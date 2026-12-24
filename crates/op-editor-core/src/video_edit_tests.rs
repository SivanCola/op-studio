use super::*;
use crate::video_import::{VideoAsset, VideoPlace};
use crate::video_tracks::tests::part;

const SOURCE: u64 = 10_000;

fn spans(segments: &[VideoSegment]) -> Vec<(u64, u64, u64)> {
    segments
        .iter()
        .map(|part| (part.start_ms, part.trim_start_ms, part.duration_ms))
        .collect()
}

fn drag(segments: &[VideoSegment], index: usize, grip: VideoGrip, at: f64) -> Vec<VideoSegment> {
    let result = dragged(segments, index, grip, at, SOURCE);
    let timeline = VideoTimeline {
        segments: result.clone(),
        trigger: MotionTrigger::Mount,
        clip_id: None,
    };
    crate::video_tracks::validate_video_timeline(&timeline, SOURCE).unwrap();
    result
}

#[test]
fn trimming_the_start_keeps_the_picture_in_place() {
    let parts = [part("a", 1_000, 500, 2_000)];
    let trimmed = drag(&parts, 0, VideoGrip::Start, 1_400.0);
    assert_eq!(spans(&trimmed), [(1_400, 900, 1_600)]);
    // Back out to the beginning of the recording, and no further.
    let restored = drag(&trimmed, 0, VideoGrip::Start, 0.0);
    assert_eq!(spans(&restored), [(500, 0, 2_500)]);
    let shortest = drag(&parts, 0, VideoGrip::Start, 9_000.0);
    assert_eq!(spans(&shortest), [(2_900, 2_400, 100)]);
}

#[test]
fn trimming_the_end_stops_at_the_recording_and_the_next_part() {
    let parts = [part("a", 0, 9_000, 500), part("b", 5_000, 0, 1_000)];
    assert_eq!(drag(&parts, 0, VideoGrip::End, 9e9)[0].duration_ms, 1_000);
    assert_eq!(drag(&parts, 0, VideoGrip::End, 0.0)[0].duration_ms, 100);
    let close = [part("a", 0, 0, 500), part("b", 800, 0, 1_000)];
    assert_eq!(drag(&close, 0, VideoGrip::End, 5_000.0)[0].duration_ms, 800);
    let start = drag(&close, 1, VideoGrip::Start, 0.0);
    assert_eq!(spans(&start)[1], (800, 0, 1_000));
}

#[test]
fn a_moved_part_lands_in_the_nearest_gap_it_fits() {
    let parts = [
        part("a", 0, 0, 1_000),
        part("b", 1_200, 0, 1_000),
        part("c", 4_000, 0, 1_000),
    ];
    // The gap between a and b is too small, so c stops after b.
    let moved = drag(&parts, 2, VideoGrip::Body, 1_100.0);
    assert_eq!(moved[2].start_ms, 2_200);
    // Past the last part, a trades places with both.
    let last = drag(&parts, 0, VideoGrip::Body, 6_000.0);
    let order: Vec<_> = last.iter().map(|part| part.id.as_str()).collect();
    assert_eq!(order, ["b", "c", "a"]);
    assert_eq!(last[2].start_ms, 6_000);
}

fn state() -> (EditorState, String) {
    let mut state = EditorState::new();
    let asset = VideoAsset {
        name: "clip.mp4".into(),
        source: "data:video/mp4;base64,AAAA".into(),
        poster: "data:image/png;base64,AAAA".into(),
        width: 640,
        height: 360,
        duration_ms: 4_000,
        has_audio: true,
    };
    let request = state.video_request(VideoPlace::View);
    let id = state.insert_video(asset, &request).unwrap();
    (state, id.as_str().to_owned())
}

fn parts(state: &EditorState, id: &str) -> Vec<(u64, u64, u64)> {
    let node = find_node(state.active_children(), &NodeId::new(id)).unwrap();
    spans(&timeline_video(node).unwrap().segments)
}

#[test]
fn a_split_part_plays_on_without_a_jump_and_undoes() {
    let (mut state, id) = state();
    assert!(state.edit_video_segment(&id, "part-1", VideoEdit::SplitAt(1_500.0)));
    assert_eq!(parts(&state, &id), [(0, 0, 1_500), (1_500, 1_500, 2_500)]);
    assert!(state.video_segment(&id, "part-2").is_some());
    assert!(!state.can_split_video(&id, "part-1", 1_450.0));
    assert!(!state.edit_video_segment(&id, "part-1", VideoEdit::SplitAt(3_000.0)));
    assert!(state.undo());
    assert_eq!(parts(&state, &id), [(0, 0, 4_000)]);
    assert!(state.redo());
    assert_eq!(parts(&state, &id).len(), 2);
}

#[test]
fn sound_edits_touch_one_part() {
    let (mut state, id) = state();
    state.edit_video_segment(&id, "part-1", VideoEdit::SplitAt(1_000.0));
    assert!(state.edit_video_segment(&id, "part-2", VideoEdit::Volume(50)));
    assert!(state.edit_video_segment(&id, "part-2", VideoEdit::ToggleMuted));
    let changed = state.video_segment(&id, "part-2").unwrap();
    assert_eq!((changed.volume, changed.muted), (0.5, true));
    let other = state.video_segment(&id, "part-1").unwrap();
    assert_eq!((other.volume, other.muted), (1.0, false));
}

#[test]
fn removing_the_last_part_removes_the_layer() {
    let (mut state, id) = state();
    state.edit_video_segment(&id, "part-1", VideoEdit::SplitAt(1_000.0));
    assert!(state.edit_video_segment(&id, "part-1", VideoEdit::Remove));
    // The rest moves up into the gap.
    assert_eq!(parts(&state, &id), [(0, 1_000, 3_000)]);
    assert!(state.edit_video_segment(&id, "part-2", VideoEdit::Remove));
    assert!(find_node(state.active_children(), &NodeId::new(&id)).is_none());
    assert!(state.undo());
    assert_eq!(parts(&state, &id), [(0, 1_000, 3_000)]);
}

#[test]
fn a_finished_drag_is_one_undo_step() {
    use crate::editor_ui_state::{MotionTimelineDrag, TimelineDragAnchor};
    let (mut state, id) = state();
    state.begin_motion_timeline_drag_at(
        MotionTimelineDrag::Video {
            node_id: id.clone(),
            segment_id: "part-1".into(),
            grip: VideoGrip::End,
            at_ms: 4_000.0,
        },
        TimelineDragAnchor {
            pointer_ms: 4_000.0,
            held_ms: 4_000.0,
        },
    );
    state.drag_motion_timeline_to(3_000.0, None, 0);
    state.drag_motion_timeline_to(2_500.0, None, 0);
    assert_eq!(parts(&state, &id), [(0, 0, 4_000)], "nothing written yet");
    assert!(state.finish_motion_timeline_drag());
    assert_eq!(parts(&state, &id), [(0, 0, 2_500)]);
    assert!(state.undo());
    assert_eq!(parts(&state, &id), [(0, 0, 4_000)]);
}
