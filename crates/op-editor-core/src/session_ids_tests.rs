use super::*;
use crate::edit_transaction::LocalEditOutcome;
use crate::EditorCommand;

fn shared() -> EditorState {
    let mut state = EditorState::new();
    state.active_children_mut().clear();
    let namespace = PeerNamespace::try_from("me").unwrap();
    state.enable_session_ids(namespace).unwrap();
    state
}

fn rect(id: &str, explain: Option<&str>) -> PenNode {
    serde_json::from_value(serde_json::json!({
        "type": "rectangle", "id": id, "name": id, "explain": explain,
    }))
    .unwrap()
}

fn insert(state: &mut EditorState, nodes: Vec<PenNode>) {
    assert!(
        state.apply(EditorCommand::InsertAuthoredSubtreePreservingRoots {
            nodes,
            parent_id: NodeId::NONE,
            page_id: None,
        })
    );
}

fn ids(state: &EditorState) -> Vec<&str> {
    state.active_children().iter().map(|n| n.id_str()).collect()
}

fn finish(state: &mut EditorState, edit: impl FnOnce(&mut EditorState)) {
    let capture = state.begin_local_edit();
    edit(state);
    let outcome = state.end_local_edit(capture).unwrap();
    assert!(matches!(outcome, LocalEditOutcome::Changed(_)));
}

#[test]
fn everyday_creation_uses_the_members_own_prefix() {
    let mut state = shared();
    let id = state
        .create_node_for_tool(crate::Tool::Rect, &mut 1, 0.0, 0.0, 10.0, 10.0)
        .unwrap();
    assert_eq!(id.as_str(), "c_me_0");
    state.set_single_selection(id);
    let copy = state.duplicate_selected(&mut 1, 10.0).unwrap();
    assert_eq!(copy.as_str(), "c_me_1");
}

#[test]
fn a_copied_state_predicts_ids_without_using_them_up() {
    let state = shared();
    let copy = state.clone();
    let mut taken = HashSet::new();
    let predicted = copy.document_ids(1).unwrap().allocate(&mut taken).unwrap();
    let live = state.document_ids(1).unwrap().allocate(&mut HashSet::new());
    assert_eq!(live.unwrap(), predicted);
}

#[test]
fn a_predicted_id_is_kept_and_never_handed_out_again() {
    let mut state = shared();
    finish(&mut state, |state| {
        insert(state, vec![rect("c_me_4", None)])
    });
    assert_eq!(ids(&state), ["c_me_4"]);
    let next = state.document_ids(1).unwrap().next_counter();
    assert_eq!(next, 5);
}

#[test]
fn ids_the_session_would_refuse_are_replaced_together_with_their_uses() {
    let mut state = shared();
    insert(&mut state, vec![rect("n7", None)]);
    state
        .document_ids(1)
        .unwrap()
        .allocate(&mut HashSet::new())
        .unwrap();
    finish(&mut state, |state| {
        insert(
            state,
            vec![
                rect("hero", None),
                rect("c_me_0", None),
                rect("c_other_9", Some(r#"{"from":"hero","to":"n7"}"#)),
            ],
        );
        state.set_single_selection(NodeId::new("hero"));
    });
    let after = ids(&state);
    assert_eq!(after[0], "n7", "layers from before keep their id");
    let hero = after[1];
    let mut fresh = after[1..].to_vec();
    fresh.sort_unstable();
    assert_eq!(fresh, ["c_me_1", "c_me_2", "c_me_3"]);
    assert_eq!(state.selection.anchor.as_str(), hero);
    let link = state.active_children()[3].base().explain.clone().unwrap();
    assert_eq!(link, format!(r#"{{"from":"{hero}","to":"n7"}}"#));
}

#[test]
fn a_document_that_is_not_shared_keeps_its_ids() {
    let mut state = shared();
    state.disable_session_ids();
    finish(&mut state, |state| insert(state, vec![rect("hero", None)]));
    assert_eq!(ids(&state), ["hero"]);
}
