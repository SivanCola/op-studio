use super::*;
use crate::video_tracks::timeline_video;

pub(crate) fn asset() -> VideoAsset {
    VideoAsset {
        name: "clip.mp4".into(),
        source: "data:video/mp4;base64,AAAA".into(),
        poster: "data:image/png;base64,AAAA".into(),
        width: 1920,
        height: 1080,
        duration_ms: 4_000,
        has_audio: true,
    }
}

fn state_with_board() -> EditorState {
    let json = r##"{"version":"1.0","children":[
        {"type":"frame","id":"board","x":1000,"y":500,"width":960,"height":960,"children":[
            {"type":"rectangle","id":"below","width":10,"height":10}]}]}"##;
    EditorState::from_document(jian_ops_schema::load_str(json).unwrap().value)
}

fn placed(state: &EditorState, id: &NodeId) -> (f64, f64, f64, f64) {
    let Some(PenNode::Image(image)) = find_node(state.active_children(), id) else {
        panic!("an image layer");
    };
    let number = |size: &Option<SizingBehavior>| match size {
        Some(SizingBehavior::Number(value)) => *value,
        other => panic!("{other:?}"),
    };
    (
        image.base.x.unwrap(),
        image.base.y.unwrap(),
        number(&image.width),
        number(&image.height),
    )
}

#[test]
fn a_video_fills_the_board_and_opens_on_the_timeline() {
    let mut state = state_with_board();
    let request = state.video_request(VideoPlace::Board("board".into()));
    let id = state.insert_video(asset(), &request).unwrap();
    assert_eq!(placed(&state, &id), (0.0, 210.0, 960.0, 540.0));

    let PenNode::Frame(board) = &state.active_children()[0] else {
        panic!("the board");
    };
    let first = &board.children.as_ref().unwrap()[0];
    assert_eq!(first.id_str(), id.as_str(), "on top of the other layers");
    let video = timeline_video(first).unwrap();
    assert_eq!((video.source_duration_ms, video.has_audio), (4_000, true));
    assert_eq!(video.segments[0].duration_ms, 4_000);

    assert!(state.editor_ui.motion_timeline.open);
    assert_eq!(state.motion_timeline_projection().clip_ms, 4_000.0);
    assert_eq!(state.selection.anchor, id);
}

#[test]
fn a_drop_joins_the_board_under_it_or_stays_loose() {
    let mut state = state_with_board();
    let inside = state.video_request(VideoPlace::Point(1480.0, 980.0));
    let id = state.insert_video(asset(), &inside).unwrap();
    assert_eq!(placed(&state, &id), (0.0, 210.0, 960.0, 540.0));

    let outside = state.video_request(VideoPlace::Point(0.0, 0.0));
    let id = state.insert_video(asset(), &outside).unwrap();
    assert_eq!(placed(&state, &id), (-320.0, -180.0, 640.0, 360.0));
    assert!(state
        .active_children()
        .iter()
        .any(|n| n.id_str() == id.as_str()));
}

#[test]
fn importing_is_one_undo_step() {
    let mut state = state_with_board();
    let before = state.doc.clone();
    let request = state.video_request(VideoPlace::Board("board".into()));
    state.insert_video(asset(), &request).unwrap();
    assert!(state.undo());
    assert_eq!(state.doc.children, before.children);
    assert_eq!(state.doc.pages, before.pages);
}

#[test]
fn a_video_starts_at_the_playhead_within_the_longest_timeline() {
    let mut state = state_with_board();
    state.editor_ui.motion_timeline.open = true;
    state.editor_ui.motion_timeline.playhead_ms = 1_200.0;
    let request = state.video_request(VideoPlace::Board("board".into()));
    let id = state.insert_video(asset(), &request).unwrap();
    assert_eq!(
        state.video_segment(id.as_str(), "part-1").unwrap().start_ms,
        1_200
    );
    let late = NativeVideoRequest {
        start_ms: u64::MAX,
        ..request
    };
    let id = state.insert_video(asset(), &late).unwrap();
    assert_eq!(
        state.video_segment(id.as_str(), "part-1").unwrap().end_ms(),
        MAX_AUDIO_TIMELINE_MS
    );
}

#[test]
fn a_document_declares_the_format_its_videos_need() {
    let mut state = state_with_board();
    assert_eq!(state.doc.format_version, None);
    let request = state.video_request(VideoPlace::Board("board".into()));
    state.insert_video(asset(), &request).unwrap();
    assert_eq!(state.doc.format_version.as_deref(), Some("1.3"));
    assert!(state.copy_selected());

    // Pasting brings the need along; undoing the import takes it away.
    let mut other = state_with_board();
    other.clipboard = state.clipboard.clone();
    assert_eq!(other.paste_clipboard(&mut 100, 10.0).len(), 1);
    assert_eq!(other.doc.format_version.as_deref(), Some("1.3"));
    assert!(state.undo());
    assert_eq!(state.doc.format_version, None);
}
