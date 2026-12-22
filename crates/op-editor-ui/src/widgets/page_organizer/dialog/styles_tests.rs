use super::*;
use crate::widgets::test_capture_backend::CaptureBackend;
use op_editor_core::{AuthenticatedCollabSession, CollabConnectionPhase, CollabUiRole, NodeId};

fn state() -> EditorState {
    let mut state = EditorState::from_document(
        serde_json::from_value(serde_json::json!({"version":"1.0.0","children":[
            {"id":"board","type":"frame","width":90,"height":90,
                "fill":[{"type":"solid","color":"#FFFFFF"}],
                "audioTracks":[{"id":"voice","name":"Voice","durationMs":3000,
                    "source":"data:audio/wav;base64,UklGRg=="}],
                "children":[
                {"id":"a","type":"rectangle","fill":[{"type":"solid","color":"#2563EB"}]},
                {"id":"b","type":"rectangle","fill":[{"type":"solid","color":"#2563EB"}]}]}
        ]}))
        .unwrap(),
    );
    state.set_single_selection(NodeId::new("board"));
    state
}

fn join_as(state: &mut EditorState, role: CollabUiRole) {
    assert!(state.editor_ui.collab.set_authenticated_session(
        CollabConnectionPhase::Active,
        AuthenticatedCollabSession {
            session_name: "Design".into(),
            role,
            share_endpoint: None,
        },
        Vec::new(),
    ));
}

#[test]
fn a_picked_style_is_replaced_once_a_new_value_is_typed() {
    let mut state = state();
    open(&mut state, Panel::ReplaceStyles, [0., 0.]);
    let mut dialog = *state.page_nav.dialog.take().unwrap();
    let view = View::new(&state, &dialog, 900., 700.);
    assert_eq!(view.total, 2);
    assert!(view.items[0].label.contains("#2563EB"));
    assert!(!view.valid);
    pick(&mut dialog, 0);
    // The current value is no replacement, and neither is a non-colour.
    assert!(!valid(&dialog));
    dialog.input.set_text("wat");
    assert!(!valid(&dialog) && hint(&state, &dialog).1);
    dialog.input.set_text("#111111");
    assert!(View::new(&state, &dialog, 900., 700.).valid);
    assert!(apply(&mut state, &dialog, 0));
    let uses = state.style_uses();
    assert_eq!(style_value_text(&uses[0].value), "#111111");
    assert_eq!(uses[0].count, 2);
    assert!(state.undo());
    assert_eq!(style_value_text(&state.style_uses()[0].value), "#2563EB");
}

#[test]
fn the_filter_narrows_the_styles() {
    let mut state = state();
    open(&mut state, Panel::ReplaceStyles, [0., 0.]);
    let mut dialog = *state.page_nav.dialog.take().unwrap();
    assert!(dialog.filtering);
    dialog.field().set_text("fff");
    let view = View::new(&state, &dialog, 900., 700.);
    assert_eq!(view.total, 1);
    assert!(matches!(view.items[0].action, Action::Style(1)));
}

#[test]
fn a_recording_is_renamed() {
    let mut state = state();
    let panel = Panel::RenameAudio("board".into(), "voice".into());
    open(&mut state, panel, [0., 0.]);
    let mut dialog = *state.page_nav.dialog.take().unwrap();
    assert_eq!(dialog.input.text(), "Voice");
    dialog.input.set_text("Intro");
    assert!(View::new(&state, &dialog, 900., 700.).valid);
    assert!(apply(&mut state, &dialog, 0));
    assert_eq!(state.audio_track("board", "voice").unwrap().name, "Intro");
}

#[test]
fn both_work_in_a_shared_session_but_not_for_viewers() {
    for (role, allowed) in [(CollabUiRole::Editor, true), (CollabUiRole::Viewer, false)] {
        let mut state = state();
        join_as(&mut state, role);
        assert!(!state.can_organize_pages());
        open(&mut state, Panel::ReplaceStyles, [0., 0.]);
        let mut dialog = *state.page_nav.dialog.take().unwrap();
        pick(&mut dialog, 0);
        dialog.input.set_text("#111111");
        assert_eq!(apply(&mut state, &dialog, 0), allowed);
        assert_eq!(state.editor_ui.collab.notice.is_some(), !allowed);
    }
}

#[test]
fn colour_styles_show_a_swatch() {
    let mut state = state();
    open(&mut state, Panel::ReplaceStyles, [0., 0.]);
    let mut backend = CaptureBackend::default();
    paint(&state, &Theme::dark(), &mut backend, 1200., 800., 0);
    let dialog = state.page_nav.dialog.as_ref().unwrap();
    assert!(swatch(dialog, 0).is_some());
}
