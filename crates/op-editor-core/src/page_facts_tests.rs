use crate::generator::GENERATOR_EXPLAIN_PREFIX;
use crate::pen_node_ext::PenNodeExt;
use crate::{EditorState, NodeId};
use std::sync::Arc;

fn state() -> EditorState {
    EditorState::from_document(
        jian_ops_schema::load_str(
            r#"{"version":"1.1","children":[
            {"type":"frame","id":"a","width":10,"height":10,"children":[
              {"type":"rectangle","id":"inner","width":2,"height":2}]},
            {"type":"frame","id":"b","width":10,"height":10}]}"#,
        )
        .unwrap()
        .value,
    )
}

fn mark(state: &mut EditorState, root: usize) {
    state.active_children_mut()[root].base_mut().explain =
        Some(format!("{GENERATOR_EXPLAIN_PREFIX}x"));
    state.mark_document_changed();
}

#[test]
fn facts_follow_document_edits_and_survive_moves() {
    let mut state = state();
    assert!(state.page_generators().is_empty());
    mark(&mut state, 1);
    let marked = state.page_generators();
    assert_eq!(*marked, ["b"]);
    assert!(Arc::ptr_eq(&marked, &state.page_generators()));

    state.set_single_selection(NodeId::new("inner"));
    assert!(state.translate_selected(3.0, 0.0));
    assert!(Arc::ptr_eq(&marked, &state.page_generators()));

    mark(&mut state, 0);
    assert_eq!(*state.page_generators(), ["a", "b"]);
    assert!(state.undo_or_clone_is_independent());
}

#[test]
fn root_index_tracks_nesting_and_removal() {
    let mut state = state();
    let id = NodeId::new("inner");
    assert_eq!(state.page_root_index(&id), Some(0));
    state.active_children_mut().swap(0, 1);
    state.mark_document_changed();
    assert_eq!(state.page_root_index(&id), Some(1));
    // Not published yet, but the list itself is shorter.
    state.active_children_mut().pop();
    assert_eq!(state.page_root_index(&id), None);
}

impl EditorState {
    fn undo_or_clone_is_independent(&self) -> bool {
        let mut other = self.clone();
        mark(&mut other, 1);
        other.active_children_mut().clear();
        other.page_generators().is_empty() && self.page_generators().len() == 2
    }
}

#[test]
fn the_stage_model_follows_every_way_its_text_can_change() {
    use crate::model3d::Model3d;
    let mut state = EditorState::from_document(
        jian_ops_schema::load_str(r#"{"version":"1.1","children":[]}"#)
            .unwrap()
            .value,
    );
    let id = state
        .create_model_3d(Model3d::default(), (0.0, 0.0))
        .unwrap();
    state.set_single_selection(id.clone());
    let zoom = |state: &EditorState| state.stage_spec().unwrap().zoom;
    let mut model = state.stage_spec().unwrap();
    assert_eq!(zoom(&state), model.zoom);
    // Same length, no new revision: a gesture's live write.
    for value in [1.5, 1.7, 1.5] {
        model.zoom = value;
        assert!(state.set_model_3d(&id, &model));
        assert_eq!(zoom(&state), value);
        assert_eq!(zoom(&state), value);
    }
    let copy = state.clone();
    model.zoom = 1.9;
    state.commit_history();
    assert!(state.set_model_3d(&id, &model));
    assert_eq!((zoom(&copy), zoom(&state), zoom(&copy)), (1.5, 1.9, 1.5));
    assert!(state.undo());
    assert_eq!(zoom(&state), 1.5);
}
