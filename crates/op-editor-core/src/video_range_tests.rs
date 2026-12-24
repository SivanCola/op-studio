use super::*;
use crate::editor_ui_state::MotionTimelineDrag;
use crate::host_escape_transitions::escape_motion_timeline;
use crate::video_import::{VideoAsset, VideoPlace};
use crate::video_tracks::tests::part;

fn spans(segments: &[VideoSegment]) -> Vec<(u64, u64, u64)> {
    segments
        .iter()
        .map(|part| (part.start_ms, part.trim_start_ms, part.duration_ms))
        .collect()
}

fn state() -> (EditorState, String) {
    let mut state = EditorState::new();
    let asset = VideoAsset {
        name: "clip.mp4".into(),
        source: "data:video/mp4;base64,AAAA".into(),
        poster: "data:image/png;base64,AAAA".into(),
        width: 640,
        height: 360,
        duration_ms: 8_000,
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

fn pick(state: &mut EditorState, id: &str, from: f64, to: f64) {
    state.begin_motion_timeline_drag(MotionTimelineDrag::VideoRange {
        node_id: id.to_owned(),
        from_ms: from,
    });
    state.drag_motion_timeline_to(to, None, 0);
    assert!(
        !state.finish_motion_timeline_drag(),
        "picking writes nothing"
    );
}

#[test]
fn half_can_be_cut_out_again_and_again() {
    let (mut state, id) = state();
    pick(&mut state, &id, 2_000.0, 4_000.0);
    assert!(state.edit_video_range(VideoRangeEdit::Cut));
    assert_eq!(parts(&state, &id), [(0, 0, 2_000), (2_000, 4_000, 4_000)]);
    assert_eq!(state.editor_ui.motion_timeline.playhead_ms, 2_000.0);
    assert_eq!(state.video_range(), None);
    // Across the join, dragged backwards.
    pick(&mut state, &id, 3_000.0, 1_000.0);
    assert!(state.edit_video_range(VideoRangeEdit::Cut));
    assert_eq!(parts(&state, &id), [(0, 0, 1_000), (1_000, 5_000, 3_000)]);
    assert!(state.undo() && state.undo());
    assert_eq!(parts(&state, &id), [(0, 0, 8_000)]);
}

#[test]
fn keeping_a_stretch_starts_it_where_the_video_did() {
    let (mut state, id) = state();
    pick(&mut state, &id, 2_500.0, 6_000.0);
    assert!(state.edit_video_range(VideoRangeEdit::Keep));
    assert_eq!(parts(&state, &id), [(0, 2_500, 3_500)]);
    assert_eq!(state.editor_ui.motion_timeline.playhead_ms, 0.0);
    assert!(state.undo());
    assert_eq!(parts(&state, &id), [(0, 0, 8_000)]);
}

#[test]
fn a_gap_left_on_purpose_survives_a_cut_before_it() {
    let segments = [part("a", 1_000, 0, 2_000), part("b", 5_000, 2_000, 1_000)];
    assert_eq!(
        spans(&cut(&segments, 1_500, 2_500)),
        [(1_000, 0, 500), (1_500, 1_500, 500), (4_000, 2_000, 1_000)]
    );
    assert_eq!(
        spans(&kept(&segments, 2_000, 5_500)),
        [(1_000, 1_000, 1_000), (4_000, 2_000, 500)]
    );
}

#[test]
fn no_edit_leaves_a_sliver() {
    let segments = [part("a", 0, 0, 1_000), part("b", 1_000, 3_000, 1_000)];
    assert_eq!(usable(&segments, 60.0, 940.0), Some((0, 1_000)));
    assert_eq!(usable(&segments, 1_040.0, 1_500.0), Some((1_000, 1_500)));
    // A short pick grows towards the pointer, else away from the edge.
    assert_eq!(usable(&segments, 500.0, 510.0), Some((500, 600)));
    assert_eq!(usable(&segments, 500.0, 490.0), Some((400, 500)));
    assert_eq!(usable(&segments, 1_990.0, 9_000.0), None);
    let apart = [part("a", 0, 0, 1_000), part("b", 3_000, 3_000, 1_000)];
    assert_eq!(
        usable(&apart, 1_200.0, 2_500.0),
        None,
        "nothing plays there"
    );
}

#[test]
fn cutting_everything_removes_the_layer() {
    let (mut state, id) = state();
    pick(&mut state, &id, 0.0, 9_000.0);
    assert!(state.edit_video_range(VideoRangeEdit::Cut));
    assert!(find_node(state.active_children(), &NodeId::new(&id)).is_none());
    assert!(state.undo());
    assert_eq!(parts(&state, &id), [(0, 0, 8_000)]);
}

#[test]
fn a_stretch_can_be_silenced_and_stays_picked() {
    let (mut state, id) = state();
    pick(&mut state, &id, 1_000.0, 2_000.0);
    assert!(!state.video_range_muted());
    assert!(state.edit_video_range(VideoRangeEdit::ToggleMuted));
    assert!(state.video_range_muted());
    let muted = |state: &EditorState| {
        let node = find_node(state.active_children(), &NodeId::new(&id)).unwrap();
        let segments = &timeline_video(node).unwrap().segments;
        segments.iter().map(|part| part.muted).collect::<Vec<_>>()
    };
    assert_eq!(muted(&state), [false, true, false]);
    assert!(state.edit_video_range(VideoRangeEdit::ToggleMuted));
    assert_eq!(muted(&state), [false, false, false]);
}

#[test]
fn escape_and_undo_let_go_of_the_stretch() {
    let (mut state, id) = state();
    pick(&mut state, &id, 1_000.0, 2_000.0);
    assert!(escape_motion_timeline(&mut state));
    assert_eq!(state.video_range(), None);
    assert!(!escape_motion_timeline(&mut state));
    // The pointer still down: the drag goes, and the stretch with it.
    state.begin_motion_timeline_drag(MotionTimelineDrag::VideoRange {
        node_id: id.clone(),
        from_ms: 1_000.0,
    });
    state.drag_motion_timeline_to(3_000.0, None, 0);
    assert!(state.video_range().is_some());
    assert!(escape_motion_timeline(&mut state));
    assert_eq!(state.video_range(), None);
    // A stretch past what an undo leaves is not offered any more.
    state.editor_ui.motion_timeline.video_range = Some(VideoRange {
        node_id: id,
        from_ms: 7_000,
        to_ms: 12_000,
    });
    assert_eq!(state.video_range(), None);
}

#[test]
fn the_timeline_opens_with_the_whole_video_in_view() {
    let (mut state, _) = state();
    let whole = state.editor_ui.motion_timeline.zoom;
    state.toggle_motion_timeline();
    state.editor_ui.motion_timeline.set_zoom(1.0);
    state.toggle_motion_timeline();
    assert_eq!(state.editor_ui.motion_timeline.zoom, whole);
}
