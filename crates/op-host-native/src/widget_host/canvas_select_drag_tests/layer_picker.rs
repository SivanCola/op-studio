use super::*;

fn open_menu(host: &mut WidgetHostNative) -> (f32, f32) {
    seed(host, FOUR_LEVEL);
    host.last_viewport_w = VIEWPORT_W;
    host.last_viewport_h = VIEWPORT_H;
    let (left, top) = screen_at(host, 470.0, 130.0);
    assert!(host.apply_right_press(left, top, VIEWPORT_W, VIEWPORT_H));
    let menu = host
        .editor_state
        .editor_ui
        .layer_context_menu
        .as_ref()
        .unwrap();
    let header = (menu.anchor_x + 40.0, menu.anchor_y + 20.0);
    let picker = menu.picker.as_ref().unwrap();
    assert_eq!(picker.layers.first(), Some(&NodeId::new("l3")));
    assert_eq!(picker.layers.last(), Some(&NodeId::new("root")));
    let row = (picker.left + 40.0, picker.top + 20.0);
    assert!(host.apply_cursor_move(header.0, header.1));
    row
}

#[test]
fn preview_is_transient_and_click_selects_intermediate_layer() {
    let mut host = WidgetHostNative::new();
    let (left, top) = open_menu(&mut host);
    let before = host.editor_state.selection.clone();
    assert!(host.apply_cursor_move(left, top + 28.0));
    let menu = host
        .editor_state
        .editor_ui
        .layer_context_menu
        .as_ref()
        .unwrap();
    assert_eq!(
        menu.picker.as_ref().unwrap().preview,
        Some(NodeId::new("l2"))
    );
    assert_eq!(host.editor_state.selection, before);
    assert!(host.apply_press(left, top + 28.0, VIEWPORT_W, VIEWPORT_H));
    assert!(host.editor_state.editor_ui.layer_context_menu.is_none());
    assert_eq!(host.editor_state.selection.anchor, NodeId::new("l2"));
    assert_eq!(
        host.editor_state.editor_ui.entered_container,
        Some(NodeId::new("l1"))
    );
    assert!(!host.is_dragging_node());
}

#[test]
fn escape_and_outside_press_dismiss_without_selecting_preview() {
    for escape in [true, false] {
        let mut host = WidgetHostNative::new();
        let (left, top) = open_menu(&mut host);
        let before = host.editor_state.selection.clone();
        assert!(host.apply_cursor_move(left, top));
        if escape {
            assert!(host.apply_escape());
        } else {
            assert!(host.apply_press(3.0, 4.0, VIEWPORT_W, VIEWPORT_H));
        }
        assert!(host.editor_state.editor_ui.layer_context_menu.is_none());
        assert_eq!(host.editor_state.selection, before);
    }
}
