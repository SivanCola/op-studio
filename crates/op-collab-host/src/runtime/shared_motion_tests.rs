//! Two peers animating the same layers.

use jian_ops_schema::motion::{NodeAnimation, Transition};
use op_editor_core::motion_panel_edit::MotionPanelEdit;
use op_editor_core::motion_presets::MotionPreset;
use op_editor_core::{CollabNoticeKind, CollabUiAction, EditorState, NodeId};

use super::{turn, Pair};

fn motion(state: &EditorState, id: &NodeId) -> (Option<Transition>, Vec<NodeAnimation>) {
    let node = op_editor_core::walkers::find_node(state.active_children(), id).unwrap();
    let (transition, animations) = node.motion_declarations();
    (transition.cloned(), animations.cloned().unwrap_or_default())
}

fn edit(state: &mut EditorState, id: &NodeId, edit: MotionPanelEdit) {
    state.set_single_selection(id.clone());
    assert!(state.apply_selected_motion_edit(&edit));
}

#[test]
fn animations_and_transitions_are_shared_and_undone() {
    let mut pair = Pair::new();
    let id = pair.create();
    let before = motion(pair.guest.editor_state(), &id);
    assert_eq!(before, (None, Vec::new()));

    pair.guest_edit(|host| {
        let add = MotionPanelEdit::AddPreset(MotionPreset::FadeIn);
        edit(host.editor_state_mut(), &id, add);
    });
    pair.exchange();
    pair.assert_same();
    pair.owner_edit(|host| {
        edit(host.editor_state_mut(), &id, MotionPanelEdit::AddTransition);
    });
    pair.assert_same();
    let (transition, animations) = motion(pair.owner_host.editor_state(), &id);
    assert!(transition.is_some());
    assert_eq!(animations.len(), 1);

    assert!(pair.runtime.request_undo(&mut pair.guest));
    pair.exchange_undo();
    pair.assert_same();
    let (transition, animations) = motion(pair.guest.editor_state(), &id);
    assert!(transition.is_some() && animations.is_empty());
    assert_eq!(pair.notice(), None);
}

#[test]
fn animating_a_layer_does_not_conflict_with_other_changes_to_it() {
    let mut pair = Pair::new();
    let id = pair.create();
    pair.guest_edit(|host| {
        let add = MotionPanelEdit::AddPreset(MotionPreset::FadeIn);
        edit(host.editor_state_mut(), &id, add);
    });
    let stale = pair.next_submit();
    pair.owner_edit(|host| turn(host, &id, 80.));
    pair.submit(stale);
    pair.exchange();
    pair.assert_same();
    assert_eq!(pair.notice(), None);
    assert_eq!(motion(pair.owner_host.editor_state(), &id).1.len(), 1);
}

#[test]
fn simultaneous_animations_conflict_and_can_be_reapplied() {
    let mut pair = Pair::new();
    let id = pair.create();
    pair.guest_edit(|host| {
        let add = MotionPanelEdit::AddPreset(MotionPreset::FadeIn);
        edit(host.editor_state_mut(), &id, add);
    });
    let wanted = motion(pair.guest.editor_state(), &id);
    let lost = pair.next_submit();
    pair.owner_edit(|host| {
        let add = MotionPanelEdit::AddPreset(MotionPreset::SlideUp);
        edit(host.editor_state_mut(), &id, add);
    });
    pair.submit(lost);
    assert_eq!(pair.notice(), Some(CollabNoticeKind::EditConflictDiscarded));
    pair.assert_same();

    let collab = &mut pair.guest.editor_state_mut().editor_ui.collab;
    collab.pending_action = Some(CollabUiAction::ReapplyDiscarded);
    assert!(pair.runtime.drain_ui_action(&mut pair.guest));
    pair.exchange();
    pair.assert_same();
    assert_eq!(motion(pair.owner_host.editor_state(), &id), wanted);
}
