//! Two peers animating the same layers.

use jian_ops_schema::motion::{NodeAnimation, Transition};
use op_editor_core::audio_tracks::audio_tracks;
use op_editor_core::motion_edit::MotionCommand;
use op_editor_core::motion_panel_edit::MotionPanelEdit;
use op_editor_core::motion_presets::MotionPreset;
use op_editor_core::walkers::find_node;
use op_editor_core::{EditorState, NodeId};

use super::{turn, Pair};

fn motion(state: &EditorState, id: &NodeId) -> (Option<Transition>, Vec<NodeAnimation>) {
    let node = find_node(state.active_children(), id).unwrap();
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
fn animations_two_people_add_at_once_are_both_kept() {
    let mut pair = Pair::new();
    let id = pair.create();
    pair.guest_edit(|host| {
        let add = MotionPanelEdit::AddPreset(MotionPreset::FadeIn);
        edit(host.editor_state_mut(), &id, add);
    });
    let mine = motion(pair.guest.editor_state(), &id).1.remove(0);
    let stale = pair.next_submit();
    pair.owner_edit(|host| {
        let add = MotionPanelEdit::AddPreset(MotionPreset::SlideUp);
        edit(host.editor_state_mut(), &id, add);
    });
    let theirs = motion(pair.owner_host.editor_state(), &id).1.remove(0);
    pair.submit(stale);
    pair.exchange();
    pair.assert_same();
    assert_eq!(pair.notice(), None);
    let both = motion(pair.owner_host.editor_state(), &id).1;
    assert_eq!(both, [theirs.clone(), mine]);

    assert!(pair.runtime.request_undo(&mut pair.guest));
    pair.exchange_undo();
    pair.assert_same();
    assert_eq!(motion(pair.guest.editor_state(), &id).1, [theirs]);
}

fn add_recording(state: &mut EditorState, id: &NodeId, name: &str) {
    let node = find_node(state.active_children(), id).unwrap();
    let mut tracks = audio_tracks(node).to_vec();
    let track = serde_json::json!({
        "id": name, "name": name, "source": "data:audio/wav;base64,AAAA", "durationMs": 900
    });
    tracks.push(serde_json::from_value(track).unwrap());
    let node_id = id.clone();
    let command = MotionCommand::SetAudioTracks { node_id, tracks };
    assert_eq!(state.apply_motion_edits(vec![command]), Ok(true));
}

#[test]
fn recordings_two_people_add_at_once_are_both_kept() {
    let mut pair = Pair::new();
    let id = pair.create();
    pair.guest_edit(|host| add_recording(host.editor_state_mut(), &id, "guest"));
    let stale = pair.next_submit();
    pair.owner_edit(|host| add_recording(host.editor_state_mut(), &id, "owner"));
    pair.submit(stale);
    pair.exchange();
    pair.assert_same();
    assert_eq!(pair.notice(), None);
    let node = find_node(pair.guest.editor_state().active_children(), &id).unwrap();
    let names: Vec<_> = audio_tracks(node).iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["owner", "guest"]);
}
