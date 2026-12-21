use super::*;

#[test]
fn modifier_changes_preview_without_moving_and_selects_the_same_leaf() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, FOUR_LEVEL);
    let _ = host.layout_scene();
    host.last_viewport_w = VIEWPORT_W;
    host.last_viewport_h = VIEWPORT_H;
    let (left, top) = screen_at(&host, 470.0, 130.0);
    host.apply_cursor_move(left, top);
    assert!(host.set_deep_select(true));
    assert_eq!(
        host.editor_state.editor_ui.canvas_hover_node,
        Some(NodeId::new("l3"))
    );
    assert!(host.set_deep_select(false));
    assert_eq!(
        host.editor_state.editor_ui.canvas_hover_node,
        Some(NodeId::new("l1"))
    );
    host.set_deep_select(true);
    press_doc(&mut host, 470.0, 130.0);
    release(&mut host);
    assert_eq!(host.editor_state.selection.anchor, NodeId::new("l3"));
    assert_eq!(
        host.editor_state.editor_ui.entered_container,
        Some(NodeId::new("l2"))
    );
    assert!(host.editor_state.editor_ui.last_canvas_click.is_none());
}

#[test]
fn shift_deep_select_toggles_across_containers() {
    let mut host = WidgetHostNative::new();
    seed(&mut host, FOUR_LEVEL);
    host.editor_state.set_single_selection(NodeId::new("other"));
    host.set_deep_select(true);
    host.set_modifier_shift(true);
    press_doc(&mut host, 470.0, 130.0);
    release(&mut host);
    assert_eq!(host.editor_state.selection_count(), 2);
    assert!(host.editor_state.is_selected(&NodeId::new("l3")));
    press_doc(&mut host, 470.0, 130.0);
    assert!(!host.is_dragging_node());
    assert_eq!(host.editor_state.selection.set, [NodeId::new("other")]);
}

#[test]
fn pick_path_stops_at_instances_and_omits_locked_rows() {
    let mut host = WidgetHostNative::new();
    seed(
        &mut host,
        r#"{"version":"1.0.0","children":[
        {"type":"frame","id":"master","reusable":true,"children":[
            {"type":"rectangle","id":"asset"}]},
        {"type":"frame","id":"locked","locked":true,"children":[
            {"type":"ref","id":"copy","ref":"master"}]}
    ]}"#,
    );
    let path = ["locked", "copy", "asset"].map(String::from);
    assert_eq!(
        host.editor_state.selectable_canvas_path(&path),
        [NodeId::new("copy")]
    );
}
