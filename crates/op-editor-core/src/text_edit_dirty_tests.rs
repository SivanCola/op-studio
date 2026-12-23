//! Regression tests: coalesced text edits within the 500 ms undo-burst
//! window must still advance the document revision so dirty-tracking
//! (unsaved-changes prompts) never misses them after a save.

use crate::{EditorState, NodeId};
use jian_ops_schema::node::{PenNode, TextContent};

fn text_content_of(state: &EditorState, id: &str) -> String {
    let node = crate::walkers::find_node(state.active_children(), &NodeId::new(id)).expect("text");
    match node {
        PenNode::Text(t) => match &t.content {
            TextContent::Plain(s) => s.clone(),
            TextContent::Styled(_) => panic!("expected plain text"),
        },
        _ => panic!("expected text node"),
    }
}

fn editing_state() -> EditorState {
    let mut state = crate::test_support::state_with(vec![crate::test_support::text(
        "t1", "Label", 0.0, 0.0, 120.0, 24.0, "Hi",
    )]);
    assert!(state.start_text_edit(NodeId::new("t1")));
    state
}

#[test]
fn type_save_type_within_coalesce_window_marks_dirty() {
    let mut s = editing_state();
    assert!(s.text_edit_insert("!", 100));
    s.mark_saved_revision();
    assert!(!s.is_dirty(), "clean immediately after save");
    let saved = s.saved_revision();

    // Type again well inside the 500 ms history-coalesce window: history
    // stays collapsed into one undo step, but the document must be dirty.
    assert!(s.text_edit_insert("?", 200));
    assert_eq!(text_content_of(&s, "t1"), "Hi!?");
    assert!(s.document_revision() > saved);
    assert!(s.is_dirty(), "coalesced edit after save must mark dirty");
    assert!(s.editor_ui.document_dirty);
    assert_eq!(
        s.history.past.len(),
        1,
        "burst still coalesces into one undo"
    );
}

#[test]
fn coalesced_backspace_and_composition_commit_after_save_mark_dirty() {
    let mut s = editing_state();
    assert!(s.text_edit_insert("ab", 100));
    s.mark_saved_revision();
    assert!(!s.is_dirty());

    assert!(s.text_edit_backspace(150));
    assert!(s.is_dirty(), "coalesced backspace after save marks dirty");
    assert_eq!(text_content_of(&s, "t1"), "Hia");

    s.mark_saved_revision();
    assert!(!s.is_dirty());
    assert!(s.text_edit_set_composition("c", 1, 200));
    assert!(s.text_edit_commit_composition(220));
    assert!(s.is_dirty(), "coalesced IME commit after save marks dirty");
    assert_eq!(text_content_of(&s, "t1"), "Hiac");
}
