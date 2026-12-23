//! Two peers discussing one canvas.

use op_editor_core::comments::{
    CommentAnchor, CommentAuthor, CommentAuthorKind, CommentCommand, CommentStatus,
};
use op_editor_core::{CollabNoticeKind, CollabRejectUiCode, EditorCommand, EditorState};

use super::Pair;
use crate::runtime::local_edit::LocalEditOutcome;

const SESSION: &str = "session-xl-comments-test";

fn author(name: &str) -> CommentAuthor {
    CommentAuthor {
        kind: CommentAuthorKind::User,
        name: name.into(),
    }
}

fn run(state: &mut EditorState, command: CommentCommand) {
    assert!(state.apply(EditorCommand::Comment(command)));
}

fn open(state: &mut EditorState, id: &str, name: &str) {
    let anchor = CommentAnchor {
        x: Some(4.),
        y: Some(8.),
        ..Default::default()
    };
    let command = CommentCommand::Add {
        id: id.into(),
        anchor,
        author: author(name),
        text: format!("from {name}"),
        at_ms: 1,
    };
    run(state, command);
}

fn reply(state: &mut EditorState, id: &str, name: &str) {
    let command = CommentCommand::Reply {
        comment_id: id.into(),
        author: author(name),
        text: format!("reply from {name}"),
        at_ms: 2,
    };
    run(state, command);
}

fn texts(state: &EditorState, id: &str) -> Vec<String> {
    let thread = state.comment(id).expect("thread exists");
    thread.messages.iter().map(|m| m.text.clone()).collect()
}

#[test]
fn a_thread_reaches_everyone_and_can_be_answered() {
    let mut pair = Pair::in_session(SESSION);
    let outcome = pair.guest_edit(|host| open(host.editor_state_mut(), "a", "Guest"));
    assert_eq!(outcome, LocalEditOutcome::Committed);
    pair.exchange();
    pair.assert_same();
    pair.owner_edit(|host| {
        reply(host.editor_state_mut(), "a", "Owner");
        let command = CommentCommand::SetStatus {
            comment_id: "a".into(),
            status: CommentStatus::Addressed,
            at_ms: 3,
        };
        run(host.editor_state_mut(), command);
    });
    pair.assert_same();
    let state = pair.guest.editor_state();
    assert_eq!(texts(state, "a"), ["from Guest", "reply from Owner"]);
    assert_eq!(state.comment("a").unwrap().status, CommentStatus::Addressed);
    assert_eq!(pair.notice(), None);
}

#[test]
fn threads_and_replies_written_at_once_are_all_kept() {
    let mut pair = Pair::in_session(SESSION);
    pair.owner_edit(|host| open(host.editor_state_mut(), "a", "Owner"));
    pair.guest_edit(|host| {
        reply(host.editor_state_mut(), "a", "Guest");
        open(host.editor_state_mut(), "guest", "Guest");
    });
    let stale = pair.next_submit();
    pair.owner_edit(|host| {
        reply(host.editor_state_mut(), "a", "Owner");
        open(host.editor_state_mut(), "owner", "Owner");
    });
    pair.submit(stale);
    pair.exchange();
    pair.assert_same();
    assert_eq!(pair.notice(), None);
    let state = pair.owner_host.editor_state();
    assert_eq!(
        texts(state, "a"),
        ["from Owner", "reply from Owner", "reply from Guest"]
    );
    assert!(state.comment("guest").is_some() && state.comment("owner").is_some());
}

#[test]
fn undo_takes_back_only_the_authors_reply() {
    let mut pair = Pair::in_session(SESSION);
    pair.owner_edit(|host| open(host.editor_state_mut(), "a", "Owner"));
    pair.guest_edit(|host| reply(host.editor_state_mut(), "a", "Guest"));
    pair.exchange();
    pair.owner_edit(|host| reply(host.editor_state_mut(), "a", "Owner"));
    assert!(pair.runtime.request_undo(&mut pair.guest));
    pair.exchange_undo();
    pair.assert_same();
    assert_eq!(
        texts(pair.guest.editor_state(), "a"),
        ["from Owner", "reply from Owner"]
    );
    assert_eq!(pair.notice(), None);
}

#[test]
fn an_owner_without_shared_comments_only_undoes_that_edit() {
    let mut pair = Pair::in_session("session-xl-older-owner");
    pair.guest_edit(|host| open(host.editor_state_mut(), "a", "Guest"));
    assert!(pair.guest.editor_state().comments().is_empty());
    assert_eq!(
        pair.notice(),
        Some(CollabNoticeKind::Reject(CollabRejectUiCode::Unsupported))
    );
    pair.assert_same();
}
