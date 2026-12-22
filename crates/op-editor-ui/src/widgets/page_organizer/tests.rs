use super::*;
fn fixture() -> EditorState {
    let mut state = EditorState::new();
    state.add_page();
    state.add_page();
    state.set_active_page(0);
    assert!(state.organize_pages(Change::Create("Group".into(), vec![1, 2])));
    state
}
#[test]
fn page_group_drop_edges_and_middle_stay_collapsed() {
    let mut state = fixture();
    let id = state.page_groups[0].id.clone();
    let owner = LayerPanel::next_layer_panel_owner();
    let expanded = LayerPanel::from_editor_owned(&state, owner);
    click(&mut state, LayerPanelHit::Group(id.clone()));
    let panel = LayerPanel::from_editor_owned(&state, owner);
    assert_eq!(panel.pages.len(), 2);
    assert!(std::rc::Rc::ptr_eq(&panel.items, &expanded.items));
    let rect = Rect::xywh(0., 0., 240., 780.);
    let top = panel.regions(rect).pages_rows_top;
    let height = panel.metrics.page_row_height;
    let point = |row: f32| Point2D::new(60., top + height * row);
    assert!(begin_drag(&panel, rect, point(0.5), &mut state));
    for (row, expected) in [
        (1.1, Slot::Root(1)),
        (1.9, Slot::Root(2)),
        (1.5, Slot::Inside(id.clone(), 2)),
    ] {
        pointer(&mut state, &panel, rect, point(row));
        assert_eq!(
            state
                .page_nav
                .drag
                .as_ref()
                .unwrap()
                .dest
                .as_ref()
                .unwrap()
                .0,
            expected
        );
        assert!(state.page_nav.collapsed.contains(&id));
    }
    release(&mut state, 30);
    assert!(state.page_nav.collapsed.contains(&id));
    assert_eq!(state.page_groups[0].page_ids.len(), 3);
    assert_eq!(state.ui.active_page_index, 2);
    assert!(!state.organize_pages(Change::Delete(id)));
}
#[test]
fn page_group_add_follows_current_page_and_undo_is_atomic() {
    let mut state = fixture();
    state.set_active_page(1);
    let id = state.page_groups[0].id.clone();
    state.page_nav.collapsed.insert(id.clone());
    assert_eq!(
        apply_layer_panel_click(&mut state, LayerPanelHit::AddPage, 100, false),
        LayerPanelClick::Refit
    );
    assert_eq!(state.group_at_page(3).unwrap().id, id);
    assert_eq!(state.ui.active_page_index, 3);
    assert!(!state.page_nav.collapsed.contains(&id));
    assert!(state.undo());
    assert_eq!(state.page_count(), 3);
    assert_eq!(state.page_groups[0].page_ids.len(), 2);
}
#[test]
fn page_group_drag_cancels_outside_or_after_changes() {
    let mut state = fixture();
    let panel = LayerPanel::from_editor(&state);
    let rect = Rect::xywh(0., 0., 240., 780.);
    let top = panel.regions(rect).pages_rows_top;
    let revision = state.document_revision();
    assert!(begin_drag(
        &panel,
        rect,
        Point2D::new(60., top + 9.),
        &mut state
    ));
    pointer(&mut state, &panel, rect, Point2D::new(700., top + 40.));
    release(&mut state, 21);
    assert_eq!(state.document_revision(), revision);
    assert!(begin_drag(
        &panel,
        rect,
        Point2D::new(60., top + 9.),
        &mut state
    ));
    pointer(
        &mut state,
        &panel,
        rect,
        Point2D::new(60., top + panel.metrics.page_row_height * 1.5),
    );
    state.mark_document_changed();
    release(&mut state, 32);
    assert_eq!(state.page_groups[0].page_ids.len(), 2);
}
