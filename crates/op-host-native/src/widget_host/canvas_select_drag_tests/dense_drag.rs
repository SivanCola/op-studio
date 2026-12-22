use super::super::canvas_select_drag::{drop_index_build_count, reset_drop_index_build_count};
use super::*;

#[test]
fn click_with_jitter_preserves_the_saved_state_and_redo() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, NESTED);
    let state = host.editor_state_mut();
    state.commit_history();
    assert!(state.undo());
    let revision = state.document_revision();
    press_doc(&mut host, 460.0, 120.0);
    let (x, y) = screen_at(&host, 462.0, 121.0);
    host.apply_cursor_move(x, y);
    release(&mut host);
    let state = host.editor_state();
    assert_eq!(state.document_revision(), revision);
    assert!(!state.is_dirty());
    assert!(!state.history.can_undo());
    assert!(state.history.can_redo());
}

#[test]
fn click_keeps_undo_empty_and_only_a_move_reuses_cached_links() {
    for duplicate in [false, true] {
        let mut host = WidgetHostNative::new();
        seed(&mut host, NESTED);
        let state = host.editor_state_mut();
        for index in 0..6 {
            state.doc.children.push(
                serde_json::from_value(serde_json::json!({
                    "type":"rectangle", "id":format!("extra{index}"), "x":900,
                    "width":10, "height":10
                }))
                .unwrap(),
            );
        }
        state.mark_document_changed();
        let links = state.prototype_links();
        press_doc(&mut host, 460., 120.);
        release(&mut host);
        assert!(!host.editor_state().history.can_undo());
        assert!(std::sync::Arc::ptr_eq(
            &links,
            &host.editor_state().prototype_links()
        ));
        host.alt_held = duplicate;
        press_doc(&mut host, 460., 120.);
        let (left, top) = screen_at(&host, 470., 130.);
        host.apply_cursor_move(left, top);
        let state = host.editor_state();
        assert_eq!(state.history.past.len(), 1);
        assert_eq!(
            std::sync::Arc::ptr_eq(&links, &state.prototype_links()),
            !duplicate
        );
    }
}

#[test]
fn live_position_edits_reuse_drop_targets_and_reconcile_one_undo_step() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, NESTED);
    let before = host.editor_state().doc.clone();
    press_doc(&mut host, 460.0, 120.0);
    reset_drop_index_build_count();
    for i in 1..=15 {
        let (x, y) = screen_at(&host, 460.0 + i as f32, 120.0 + i as f32);
        host.apply_cursor_move(x, y);
    }
    assert_eq!(drop_index_build_count(), 1);
    release(&mut host);
    let expected = op_pen_loader::editor_state_to_active_page_layout_scene(host.editor_state());
    assert_eq!(
        host.layout_scene().active_page().unwrap().children,
        expected.active_page().unwrap().children
    );
    assert_eq!(host.editor_state().history.past.len(), 1);
    assert_ne!(host.editor_state().doc, before);
    let after = host.editor_state().doc.clone();
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().doc, before);
    assert!(host.apply_redo());
    assert_eq!(host.editor_state().doc, after);
}

#[test]
fn unrelated_revision_during_a_move_invalidates_the_index() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, NESTED);
    press_doc(&mut host, 460.0, 120.0);
    reset_drop_index_build_count();
    let (x, y) = screen_at(&host, 468.0, 125.0);
    host.apply_cursor_move(x, y);
    assert_eq!(drop_index_build_count(), 1);
    host.editor_state_mut().mark_document_changed();
    host.apply_cursor_move(x + 2., y);
    assert_eq!(drop_index_build_count(), 2);
}

#[test]
fn canvas_hover_and_click_leave_the_chrome_font_measurer_cold() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, NESTED);
    let (x, y) = screen_at(&host, 460.0, 120.0);
    host.apply_cursor_move(x, y);
    press_doc(&mut host, 460.0, 120.0);
    assert!(host.text_measure.borrow().is_none());
    release(&mut host);
    host.apply_cursor_move(440.0, 15.0);
    assert!(host.text_measure.borrow().is_some());
}
