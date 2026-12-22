//! Edits an assistant makes in a shared document go through the session
//! exactly like a person's.

use std::cell::RefCell;
use std::rc::Rc;

use jian_ops_schema::motion::MotionPreference;
use op_editor_core::pen_node_ext::PenNodeExt;
use op_editor_core::{
    AuthenticatedCollabSession, CollabConnectionPhase, CollabUiRole, EditorCommand, NodeId,
};

use super::Pair;
use crate::host::HeadlessCollabHost;
use crate::{when_settled, BackgroundEdit};

fn insert(name: &str) -> EditorCommand {
    EditorCommand::InsertNode {
        kind: "rect".into(),
        name: name.into(),
        x: 0,
        y: 0,
        width: 10,
        height: 10,
        fill_hex: None,
        target_parent: NodeId::NONE,
        page_id: None,
    }
}

/// Run one background edit of the guest; returns whether it was kept and
/// what a waiting assistant was told.
fn background(pair: &mut Pair, edit: impl FnOnce(&mut HeadlessCollabHost)) -> (bool, Vec<bool>) {
    let open = pair.runtime.open_background_edit(&mut pair.guest);
    assert_eq!(open, BackgroundEdit::Open);
    edit(&mut pair.guest);
    let told = Rc::new(RefCell::new(Vec::new()));
    let reply = told.clone();
    when_settled(pair.guest.editor_state_mut(), move |kept, _| {
        reply.borrow_mut().push(kept);
    });
    assert!(told.borrow().is_empty(), "the answer waits for the session");
    let kept = pair.runtime.close_background_edit(open, &mut pair.guest);
    let told = told.borrow().clone();
    (kept, told)
}

#[test]
fn an_assistants_edit_reaches_everyone_with_a_session_id() {
    let mut pair = Pair::new();
    let (kept, told) = background(&mut pair, |host| {
        assert!(host.editor_state_mut().apply(insert("From AI")));
    });
    assert!(kept);
    assert_eq!(told, [true]);
    pair.exchange();
    pair.assert_same();
    let added = pair.owner_host.editor_state().active_children().last();
    let id = &added.unwrap().base().id;
    assert!(id.starts_with(&format!("c_{}_", pair.namespace)), "{id}");
    // Free again for the next tool call.
    let open = pair.runtime.open_background_edit(&mut pair.guest);
    assert_eq!(open, BackgroundEdit::Open);
    assert!(pair.runtime.close_background_edit(open, &mut pair.guest));
}

#[test]
fn it_merges_with_what_a_person_did_meanwhile() {
    let mut pair = Pair::in_session("session-xl-shared-background-test");
    let (kept, _) = background(&mut pair, |host| {
        assert!(host.editor_state_mut().set_reduced_motion(true));
        assert!(host.editor_state_mut().apply(insert("From AI")));
    });
    assert!(kept);
    let stale = pair.next_submit();
    pair.owner_edit(|host| {
        assert!(host.editor_state_mut().apply(insert("By hand")));
    });
    pair.submit(stale);
    pair.exchange();
    pair.assert_same();
    let state = pair.owner_host.editor_state();
    assert_eq!(state.doc.motion, Some(MotionPreference::Reduced));
    assert!(state.active_children().len() >= 2);
    assert_eq!(pair.notice(), None);
}

#[test]
fn it_waits_while_a_person_is_dragging() {
    let mut pair = Pair::new();
    assert!(pair.runtime.begin_local_edit(&mut pair.guest));
    assert_eq!(
        pair.runtime.open_background_edit(&mut pair.guest),
        BackgroundEdit::Busy
    );
    let _ = pair.runtime.finish_local_edit(&mut pair.guest);
    let open = pair.runtime.open_background_edit(&mut pair.guest);
    assert_eq!(open, BackgroundEdit::Open);
    pair.runtime.close_background_edit(open, &mut pair.guest);
}

#[test]
fn a_change_the_session_cannot_carry_is_taken_back_and_reported() {
    let mut pair = Pair::new();
    let before = pair.guest.editor_state().doc.clone();
    let (kept, told) = background(&mut pair, |host| {
        host.editor_state_mut().add_page();
    });
    assert!(!kept);
    assert_eq!(told, [false]);
    assert_eq!(pair.guest.editor_state().doc, before);
}

#[test]
fn a_viewers_assistant_only_reads() {
    let mut pair = Pair::new();
    assert!(pair
        .guest
        .editor_state_mut()
        .editor_ui
        .collab
        .set_authenticated_session(
            CollabConnectionPhase::Active,
            AuthenticatedCollabSession {
                session_name: "Shared".into(),
                role: CollabUiRole::Viewer,
                share_endpoint: None,
            },
            Vec::new(),
        ));
    assert_eq!(
        pair.runtime.open_background_edit(&mut pair.guest),
        BackgroundEdit::ReadOnly
    );
}
