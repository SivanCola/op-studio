use super::*;
use crate::widgets::motion_timeline_flow::{
    delete_mutation, delete_selection, drag, drag_mutation, hover_cursor, layout, press, release,
};
use op_editor_core::video_import::{VideoAsset, VideoPlace};
use op_editor_core::Locale;

const VIEWPORT: (f32, f32) = (1400.0, 900.0);

fn state() -> (EditorState, String) {
    let mut state = EditorState::from_document(
        serde_json::from_value(serde_json::json!({"version":"1.0.0","children":[
            {"id":"board","type":"frame","width":390,"height":844,"children":[]}]}))
        .unwrap(),
    );
    state.editor_ui.locale = Locale::EnUs;
    let request = state.video_request(VideoPlace::Board("board".into()));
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
    layout(state, VIEWPORT.0, VIEWPORT.1).unwrap().1
}

fn centre(rect: Rect) -> Point2D {
    Point2D::new(
        rect.origin.x + rect.size.x / 2.0,
        rect.origin.y + rect.size.y / 2.0,
    )
}

fn click(state: &mut EditorState, point: Point2D) {
    assert!(press(state, point, VIEWPORT.0, VIEWPORT.1, 0, false));
    release(state);
}

fn pull(state: &mut EditorState, from: Point2D, dx: f32) {
    assert!(press(state, from, VIEWPORT.0, VIEWPORT.1, 0, false));
    assert_eq!(drag_mutation(state), None, "pressing alone writes nothing");
    let to = from + Point2D::new(dx, 0.0);
    drag(state, to, VIEWPORT.0, VIEWPORT.1, 0, false);
    assert_eq!(drag_mutation(state), Some(VIDEO_EDIT));
    assert!(release(state));
}

/// Where the first part is held to move it.
fn title(state: &EditorState) -> Point2D {
    let block = shown(state).rows[0].blocks[0].rect;
    Point2D::new(centre(block).x, block.origin.y + TITLE_H / 2.0)
}

fn choose(state: &mut EditorState, label: &str) {
    let button = shown(state).rows[0].menu_button.unwrap();
    click(state, centre(button));
    let (view, layout) = layout(state, VIEWPORT.0, VIEWPORT.1).unwrap();
    let rows = view.video_menu.unwrap().rows;
    let index = rows.iter().position(|row| row.label == label).unwrap();
    click(state, centre(layout.video_menu.unwrap().1[index]));
}

#[test]
fn a_video_has_one_lane_and_no_empty_row() {
    let (state, id) = state();
    let (view, _) = layout(&state, VIEWPORT.0, VIEWPORT.1).unwrap();
    assert_eq!(view.rows.len(), 1);
    assert_eq!(view.rows[0].node_id(), id);
    assert_eq!(view.rows[0].label, "clip.mp4");
    assert_eq!(view.empty_message(), None);
    assert_eq!(view.clip_ms, 3_000.0);
}

#[test]
fn grips_trim_and_the_body_moves() {
    let (mut state, id) = state();
    let [start, end] = shown(&state).rows[0].blocks[0].grips.unwrap();
    let cursor = hover_cursor(&state, centre(end), VIEWPORT.0, VIEWPORT.1);
    assert_eq!(cursor, Some(jian_core::CursorHint::ResizeEw));
    pull(&mut state, centre(end), -60.0);
    let cut = state.video_segment(&id, "part-1").unwrap().clone();
    assert_eq!((cut.start_ms, cut.trim_start_ms), (0, 0));
    assert!(cut.duration_ms < 3_000);
    pull(&mut state, centre(start), 60.0);
    let cut = state.video_segment(&id, "part-1").unwrap().clone();
    assert!(cut.start_ms > 0);
    assert_eq!(cut.trim_start_ms, cut.start_ms);
    let title = title(&state);
    let cursor = hover_cursor(&state, title, VIEWPORT.0, VIEWPORT.1);
    assert_eq!(cursor, Some(jian_core::CursorHint::Move));
    pull(&mut state, title, 40.0);
    let moved = state.video_segment(&id, "part-1").unwrap();
    assert!(moved.start_ms > cut.start_ms);
    assert_eq!(moved.trim_start_ms, cut.trim_start_ms);
}

#[test]
fn the_menu_acts_on_the_selected_part() {
    let (mut state, id) = state();
    state.editor_ui.motion_timeline.playhead_ms = 1_000.0;
    choose(&mut state, "Split at playhead");
    assert_eq!(shown(&state).rows[0].blocks.len(), 2);
    let second = centre(shown(&state).rows[0].blocks[1].rect);
    click(&mut state, second);
    choose(&mut state, "Mute");
    assert!(state.video_segment(&id, "part-2").unwrap().muted);
    assert!(!state.video_segment(&id, "part-1").unwrap().muted);
    choose(&mut state, "Volume 50%");
    assert_eq!(state.video_segment(&id, "part-2").unwrap().volume, 0.5);
    choose(&mut state, "Delete");
    assert!(state.video_segment(&id, "part-2").is_none());
    assert!(state.video_segment(&id, "part-1").is_some());
}

#[test]
fn splitting_needs_the_playhead_inside_the_part() {
    let (mut state, _) = state();
    let button = centre(shown(&state).rows[0].menu_button.unwrap());
    click(&mut state, button);
    let (view, _) = layout(&state, VIEWPORT.0, VIEWPORT.1).unwrap();
    assert!(!view.video_menu.unwrap().rows[0].enabled);
    // Pressing the button again closes the menu.
    click(&mut state, button);
    assert!(!state.editor_ui.motion_timeline.video_menu_open);
}

#[test]
fn delete_removes_the_selected_part_before_the_layer() {
    let (mut state, id) = state();
    assert_eq!(delete_mutation(&state), None, "the layer is selected");
    state.edit_video_segment(&id, "part-1", VideoEdit::SplitAt(1_000.0));
    let first = centre(shown(&state).rows[0].blocks[0].rect);
    click(&mut state, first);
    assert_eq!(delete_mutation(&state), Some(VIDEO_EDIT));
    assert!(delete_selection(&mut state));
    assert!(state.video_segment(&id, "part-1").is_none());
    assert_eq!(delete_mutation(&state), None);
    assert!(state.undo());
    assert!(state.video_segment(&id, "part-1").is_some());
}

#[test]
fn the_first_thing_to_add_is_a_video() {
    let (mut state, _) = state();
    let button = centre(shown(&state).add.unwrap());
    click(&mut state, button);
    let (_, rows) = shown(&state).add_menu.unwrap();
    click(&mut state, centre(rows[0]));
    assert_eq!(shown(&state).add_menu, None);
    let request = state
        .editor_ui
        .motion_timeline
        .video_request
        .take()
        .unwrap();
    assert_eq!(request.place, VideoPlace::Board("board".into()));
}

#[test]
fn the_header_edits_the_part_under_the_playhead() {
    let (mut state, id) = state();
    let press_tool = |state: &mut EditorState, tool| {
        let tools = shown(state).header.video_tools;
        let (_, rect) = tools.into_iter().find(|(other, _)| *other == tool).unwrap();
        click(state, centre(rect));
    };
    state.editor_ui.motion_timeline.playhead_ms = 1_000.0;
    press_tool(&mut state, VideoTool::Split);
    assert_eq!(shown(&state).rows[0].blocks.len(), 2);
    press_tool(&mut state, VideoTool::Mute);
    assert!(state.video_segment(&id, "part-2").unwrap().muted);
    press_tool(&mut state, VideoTool::Delete);
    assert!(state.video_segment(&id, "part-2").is_none());
    // Nothing is under the playhead now, so there is nothing to edit.
    press_tool(&mut state, VideoTool::Delete);
    assert!(state.video_segment(&id, "part-1").is_some());
}

#[test]
fn the_inspector_leads_to_the_timeline() {
    let (mut state, id) = state();
    let title = title(&state);
    pull(&mut state, title, 60.0);
    let begins = state.video_segment(&id, "part-1").unwrap().start_ms as f64;
    assert!(begins > 0.0);
    state.toggle_motion_timeline();
    assert!(!state.editor_ui.motion_timeline.open);
    assert!(state.edit_video_on_timeline(&NodeId::new(&id)));
    let timeline = &state.editor_ui.motion_timeline;
    assert_eq!((timeline.open, timeline.playhead_ms), (true, begins));
    assert!(!shown(&state).header.video_tools.is_empty());
}
