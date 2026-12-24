use super::*;
use crate::widgets::motion_timeline_flow::{drag, layout, press, release};
use crate::widgets::motion_timeline_layout::{TimelineHit, TimelineLayout};
use crate::Point2D;
use jian_ops_schema::motion::MotionTrigger;

use op_editor_core::editor_ui_state::MotionTimelineTab;

const VIEWPORT: (f32, f32) = (1400.0, 900.0);

fn state() -> EditorState {
    let mut state = EditorState::from_document(
        serde_json::from_value(serde_json::json!({"version":"1.0.0","children":[
            {"id":"board","type":"frame","width":390,"height":844,
                "audioTracks":[{"id":"voice","name":"Voice","durationMs":3000,"startMs":500,
                    "source":"data:audio/wav;base64,UklGRg=="}],
                "children":[{"id":"card","type":"rectangle","width":10,"height":10,
                    "animations":[{"trigger":"mount","durationMs":4000,"keyframes":[
                        {"offset":0,"values":{"opacity":0}},{"offset":1,"values":{"opacity":1}}]}]}]}
        ]}))
        .unwrap(),
    );
    state.editor_ui.locale = Locale::EnUs;
    state.toggle_motion_timeline();
    state
}

fn view(state: &EditorState) -> TimelineLayout {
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

fn audio_row(layout: &TimelineLayout) -> usize {
    layout
        .rows
        .iter()
        .position(|row| row.menu_button.is_some())
        .unwrap()
}

fn open_menu(state: &mut EditorState) -> TimelineLayout {
    let shown = view(state);
    let button = shown.rows[audio_row(&shown)].menu_button.unwrap();
    click(state, centre(button));
    view(state)
}

#[test]
fn the_menu_edits_a_recording() {
    let mut state = state();
    for (label, check) in [
        ("Mute", (|track| track.muted) as fn(&AudioTrack) -> bool),
        ("Volume 50%", |track| track.volume == 0.5),
        ("Plays: In view", |track| {
            track.trigger == MotionTrigger::InView
        }),
    ] {
        let shown = open_menu(&mut state);
        let (view, _) = layout(&state, VIEWPORT.0, VIEWPORT.1).unwrap();
        let rows = view.audio_menu.unwrap().rows;
        let index = rows.iter().position(|row| row.label == label).unwrap();
        click(&mut state, centre(shown.audio_menu.unwrap().1[index]));
        assert!(
            check(state.audio_track("board", "voice").unwrap()),
            "{label}"
        );
        assert!(state.editor_ui.motion_timeline.audio_menu.is_none());
    }
    // It now plays in view, so its row moved to that tab.
    state.editor_ui.motion_timeline.tab = MotionTimelineTab::InView;
    let last = open_menu(&mut state).audio_menu.unwrap().1.pop().unwrap();
    click(&mut state, centre(last));
    assert!(state.audio_track("board", "voice").is_none());
}

#[test]
fn renaming_opens_a_dialog() {
    let mut state = state();
    let shown = open_menu(&mut state);
    click(&mut state, centre(shown.audio_menu.unwrap().1[0]));
    let dialog = state.page_nav.dialog.as_ref().unwrap();
    assert!(matches!(dialog.panel, Panel::RenameAudio(..)));
    assert_eq!(dialog.input.text(), "Voice");
}

#[test]
fn dragging_a_recording_moves_it_and_its_grip_trims_it() {
    let mut state = state();
    let shown = view(&state);
    let row = &shown.rows[audio_row(&shown)];
    let grip = centre(row.trim_handle.unwrap());
    let middle = centre(row.strip);
    let pull = |state: &mut EditorState, from: Point2D| {
        assert!(press(state, from, VIEWPORT.0, VIEWPORT.1, 0, false));
        drag(
            state,
            from + Point2D::new(60.0, 0.0),
            VIEWPORT.0,
            VIEWPORT.1,
            0,
            false,
        );
        assert!(release(state));
    };
    pull(&mut state, middle);
    let moved = state.audio_track("board", "voice").unwrap().clone();
    assert!(moved.start_ms > 500);
    assert_eq!(moved.trim_start_ms, 0);
    assert!(state.undo());
    pull(&mut state, grip);
    let cut = state.audio_track("board", "voice").unwrap();
    assert!(cut.start_ms > 500);
    assert_eq!(cut.trim_start_ms, cut.start_ms - 500);
}

#[test]
fn the_reduced_motion_switch_is_on_every_width_and_undoes() {
    let mut state = state();
    for width in [1400.0, 900.0] {
        let (view, shown) = layout(&state, width, 900.0).unwrap();
        assert!(!view.reduced_motion);
        assert_eq!(
            shown.hit(centre(shown.header.reduced_motion), &view),
            Some(TimelineHit::ReducedMotion),
            "width {width}"
        );
    }
    let switch = centre(view(&state).header.reduced_motion);
    click(&mut state, switch);
    assert_eq!(
        state.doc.motion,
        Some(jian_ops_schema::motion::MotionPreference::Reduced)
    );
    click(&mut state, switch);
    assert_ne!(
        state.doc.motion,
        Some(jian_ops_schema::motion::MotionPreference::Reduced)
    );
    assert!(state.undo());
    assert_eq!(
        state.doc.motion,
        Some(jian_ops_schema::motion::MotionPreference::Reduced)
    );
}
