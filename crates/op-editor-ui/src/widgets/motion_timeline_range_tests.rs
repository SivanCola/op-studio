use super::*;
use crate::widgets::motion_timeline_flow::{
    delete_mutation, delete_selection, drag, drag_mutation, hover_cursor, layout as panel_layout,
    press, release,
};
use crate::widgets::motion_timeline_video::VideoTool;
use op_editor_core::video_import::{VideoAsset, VideoPlace};
use op_editor_core::video_tracks::timeline_video;
use op_editor_core::walkers::find_node;
use op_editor_core::NodeId;

const VIEWPORT: (f32, f32) = (1400.0, 900.0);

fn state() -> (EditorState, String) {
    let mut state = EditorState::new();
    state.editor_ui.locale = Locale::EnUs;
    let request = state.video_request(VideoPlace::View);
    let asset = VideoAsset {
        name: "clip.mp4".into(),
        source: "data:video/mp4;base64,AAAA".into(),
        poster: "data:image/png;base64,AAAA".into(),
        width: 1920,
        height: 1080,
        duration_ms: 3_000,
        has_audio: true,
    };
    let id = state.insert_video(asset, &request).unwrap();
    (state, id.as_str().to_owned())
}

fn shown(state: &EditorState) -> TimelineLayout {
    panel_layout(state, VIEWPORT.0, VIEWPORT.1).unwrap().1
}

fn centre(rect: Rect) -> Point2D {
    Point2D::new(
        rect.origin.x + rect.size.x / 2.0,
        rect.origin.y + rect.size.y / 2.0,
    )
}

fn film(state: &EditorState, ms: f64) -> Point2D {
    let layout = shown(state);
    let block = layout.rows[0].blocks[0].rect;
    Point2D::new(layout.x_for_ms(ms), block.origin.y + block.size.y - 10.0)
}

fn pull(state: &mut EditorState, from: Point2D, to: Point2D) {
    assert!(press(state, from, VIEWPORT.0, VIEWPORT.1, 0, false));
    drag(state, to, VIEWPORT.0, VIEWPORT.1, 0, false);
    assert_eq!(drag_mutation(state), None, "picking writes nothing");
    assert!(release(state));
}

fn lengths(state: &EditorState, id: &str) -> Vec<u64> {
    let node = find_node(state.active_children(), &NodeId::new(id)).unwrap();
    let segments = &timeline_video(node).unwrap().segments;
    segments.iter().map(|part| part.duration_ms).collect()
}

fn near(ms: u64, wanted: u64) -> bool {
    ms.abs_diff(wanted) <= 5
}

#[test]
fn a_press_on_the_film_moves_the_playhead_and_picks_nothing() {
    let (mut state, _) = state();
    let at = film(&state, 1_200.0);
    pull(&mut state, at, at + Point2D::new(2.0, 0.0));
    assert!((state.editor_ui.motion_timeline.playhead_ms - 1_200.0).abs() < 5.0);
    assert_eq!(state.video_range(), None);
    // The scissors split right there.
    let tools = panel_layout(&state, VIEWPORT.0, VIEWPORT.1).unwrap().0;
    assert!(tools.video_tools.unwrap().enabled(VideoTool::Split));
}

#[test]
fn dragging_over_the_film_picks_what_the_bar_cuts() {
    let (mut state, id) = state();
    let (from, to) = (film(&state, 1_000.0), film(&state, 2_000.0));
    pull(&mut state, from, to);
    let range = state.video_range().unwrap().clone();
    assert!(near(range.from_ms, 1_000) && near(range.to_ms, 2_000));
    assert_eq!(lengths(&state, &id), [3_000]);
    let (_, [cut, _]) = shown(&state).video_range.unwrap().bar.unwrap();
    assert!(press(
        &mut state,
        centre(cut),
        VIEWPORT.0,
        VIEWPORT.1,
        0,
        false
    ));
    let left = lengths(&state, &id);
    assert!(near(left[0], 1_000) && near(left[1], 1_000), "{left:?}");
    assert_eq!(shown(&state).video_range, None);
}

#[test]
fn the_bar_keeps_only_the_stretch() {
    let (mut state, id) = state();
    let (from, to) = (film(&state, 2_000.0), film(&state, 1_000.0));
    pull(&mut state, from, to);
    let (frame, [_, keep]) = shown(&state).video_range.unwrap().bar.unwrap();
    // The bar's own ground does nothing, and does not let go of the stretch.
    let ground = frame.origin + Point2D::new(3.0, 3.0);
    assert!(press(&mut state, ground, VIEWPORT.0, VIEWPORT.1, 0, false));
    assert!(state.video_range().is_some());
    assert!(press(
        &mut state,
        centre(keep),
        VIEWPORT.0,
        VIEWPORT.1,
        0,
        false
    ));
    let left = lengths(&state, &id);
    assert!(left.len() == 1 && near(left[0], 1_000), "{left:?}");
}

#[test]
fn an_end_can_be_pulled_and_the_bar_waits() {
    let (mut state, _) = state();
    let (from, to) = (film(&state, 1_000.0), film(&state, 2_000.0));
    pull(&mut state, from, to);
    let cursor = hover_cursor(&state, to, VIEWPORT.0, VIEWPORT.1);
    assert_eq!(cursor, Some(jian_core::CursorHint::ResizeEw));
    assert!(press(&mut state, to, VIEWPORT.0, VIEWPORT.1, 0, false));
    let further = film(&state, 2_500.0);
    drag(&mut state, further, VIEWPORT.0, VIEWPORT.1, 0, false);
    assert_eq!(shown(&state).video_range.unwrap().bar, None);
    release(&mut state);
    let range = state.video_range().unwrap();
    assert!(near(range.from_ms, 1_000) && near(range.to_ms, 2_500));
}

#[test]
fn delete_and_the_scissors_cut_the_stretch() {
    let (mut state, id) = state();
    for (with_key, start) in [(true, 700.0), (false, 1_400.0)] {
        let before: u64 = lengths(&state, &id).iter().sum();
        let (from, to) = (film(&state, start), film(&state, start + 500.0));
        pull(&mut state, from, to);
        if with_key {
            assert!(delete_mutation(&state).is_some());
            assert!(delete_selection(&mut state));
        } else {
            let tools = shown(&state).header.video_tools;
            let rect = tools.iter().find(|(tool, _)| *tool == VideoTool::Split);
            let at = centre(rect.unwrap().1);
            assert!(press(&mut state, at, VIEWPORT.0, VIEWPORT.1, 0, false));
        }
        let after: u64 = lengths(&state, &id).iter().sum();
        assert!(near(before - after, 500), "{before} {after}");
        assert_eq!(state.video_range(), None);
    }
}

#[test]
fn the_free_space_says_how_to_pick() {
    let (mut state, _) = state();
    let view = |state: &EditorState| panel_layout(state, VIEWPORT.0, VIEWPORT.1).unwrap().0;
    assert!(hint(&view(&state)).is_some_and(|hint| hint.starts_with("Drag over")));
    let (from, to) = (film(&state, 1_000.0), film(&state, 2_000.0));
    pull(&mut state, from, to);
    assert_eq!(hint(&view(&state)), None);
}
