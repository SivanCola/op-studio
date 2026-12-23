use op_editor_core::{AuthenticatedCollabSession, CollabConnectionPhase};

use super::*;

fn author(kind: CommentAuthorKind, name: &str) -> CommentAuthor {
    CommentAuthor {
        kind,
        name: name.into(),
    }
}

fn in_session(role: CollabUiRole) -> EditorState {
    let mut state = EditorState::new();
    let ada = CollabParticipantUi::new("key-ada", "Ada", 0x123456ff, CollabUiRole::Owner, false);
    assert!(state.editor_ui.collab.set_authenticated_session(
        CollabConnectionPhase::Active,
        AuthenticatedCollabSession {
            session_name: "Shared".into(),
            role,
            share_endpoint: None,
        },
        vec![ada],
    ));
    state
}

#[test]
fn a_member_keeps_their_session_colour() {
    let state = in_session(CollabUiRole::Editor);
    let CommentFace::Person(ada) = face(&state, &author(CommentAuthorKind::User, "Ada")) else {
        panic!("a named person has a face");
    };
    assert_eq!(ada.participant_key, "key-ada");
    assert_eq!(ada.color_rgba, 0x123456ff);
}

#[test]
fn someone_outside_the_session_gets_initials() {
    let state = EditorState::new();
    let grace = author(CommentAuthorKind::User, "Grace Hopper");
    let CommentFace::Person(person) = face(&state, &grace) else {
        panic!("a named person has a face");
    };
    assert_eq!(person.initials, "GH");
    assert!(!person.is_self);
}

#[test]
fn a_nameless_message_is_yours_only_on_your_own_machine() {
    let nameless = author(CommentAuthorKind::User, " ");
    let read = |state: &EditorState| label(state, Locale::EnUs, &nameless);
    assert_eq!(read(&EditorState::new()), "You");
    assert_eq!(read(&in_session(CollabUiRole::Owner)), "You");
    assert_eq!(read(&in_session(CollabUiRole::Editor)), "Unnamed");
}
