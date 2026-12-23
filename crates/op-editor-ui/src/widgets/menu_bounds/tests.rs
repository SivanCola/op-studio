use super::*;
use crate::widgets::layer_context_menu::{LayerContextAction, PickerHit};
use crate::widgets::path_anchor_context_menu::PathAnchorMenuAction;
use crate::widgets::press_flow::{
    open_layer_context_menu, press_open_layer_context_menu, OpenLayerMenuPress,
};
use crate::widgets::LayerPanelHit;
use op_editor_core::{NodeId, PathAnchorMenuState};

fn layer(state: &EditorState) -> LayerContextMenu {
    LayerContextMenu::for_state(state, state.editor_ui.layer_context_menu.clone().unwrap())
}

fn check_bounds(rect: Rect, width: f32, height: f32) {
    assert!(rect.origin.x >= EDGE && rect.origin.y >= EDGE);
    assert!(rect.origin.x + rect.size.x <= width - EDGE);
    assert!(rect.origin.y + rect.size.y <= height - EDGE);
}

#[test]
fn layer_and_page_menus_flip_at_the_edges_and_keep_the_original_anchor() {
    let mut state = EditorState::sample();
    for hit in [
        LayerPanelHit::Page(0),
        LayerPanelHit::Layer(NodeId::new("n11")),
    ] {
        for (left, top) in [(0., 0.), (450., 0.), (0., 416.), (450., 416.), (104., 208.)] {
            open_layer_context_menu(&mut state, Some(hit.clone()), left, top);
            resize(&mut state, 450., 416.);
            let rect = layer(&state).rect();
            check_bounds(rect, 450., 416.);
            if left == 450. {
                assert!(rect.origin.x < left);
            }
            if top == 416. {
                assert!(rect.origin.y < top);
            }
            resize(&mut state, 160., 125.);
            check_bounds(layer(&state).rect(), 160., 125.);
            resize(&mut state, 450., 416.);
            assert_eq!(layer(&state).rect(), rect);
        }
    }
}

#[test]
fn long_menu_routes_scrolled_rows_and_never_dispatches_from_padding() {
    let mut state = EditorState::sample();
    state.toggle_selection(NodeId::new("n13"));
    open_layer_context_menu(
        &mut state,
        Some(LayerPanelHit::Layer(NodeId::new("n11"))),
        104.,
        208.,
    );
    resize(&mut state, 450., 238.);
    let rect = layer(&state).rect();
    let bottom = Point2D::new(130., rect.origin.y + rect.size.y - 18.);
    assert_ne!(
        layer(&state).hit_test(bottom),
        Some(LayerContextAction::Delete)
    );
    assert!(!wheel(&mut state, Point2D::new(4., 4.), -1.));
    assert_eq!(
        layer(&state).hit(Point2D::new(130., rect.origin.y + rect.size.y - 6.)),
        MenuHit::Inside
    );
    for _ in 0..20 {
        assert!(wheel(&mut state, bottom, -1.));
    }
    let menu = layer(&state);
    assert!(menu.state.menu.offset > 0);
    assert_eq!(menu.state.menu.hover, menu.hovered_row_at(bottom));
    assert!(matches!(
        press_open_layer_context_menu(&state, bottom),
        Some(OpenLayerMenuPress::Action {
            action: LayerContextAction::Delete,
            ..
        })
    ));
    resize(&mut state, 600., 700.);
    assert_eq!(layer(&state).state.menu.offset, 0);
    assert_eq!(layer(&state).state.menu.hover, None);
}

#[test]
fn path_anchor_menu_uses_the_same_bounds_for_hover_and_reset() {
    let mut state = EditorState::sample();
    state.ui.path_anchor_menu = Some(PathAnchorMenuState {
        node_id: NodeId::new("path"),
        anchor_index: 2,
        x: 315.,
        y: 90.,
        menu: Default::default(),
    });
    resize(&mut state, 320., 96.);
    let open = PathAnchorContextMenu::for_state(&state, state.ui.path_anchor_menu.clone().unwrap());
    let bounds = open.rect();
    let point = Point2D::new(bounds.origin.x + 24., bounds.origin.y + bounds.size.y - 16.);
    assert_ne!(open.hit_test(point), Some(PathAnchorMenuAction::Reset));
    for _ in 0..5 {
        assert!(wheel(&mut state, point, -1.));
    }
    let menu = PathAnchorContextMenu::for_state(&state, state.ui.path_anchor_menu.clone().unwrap());
    check_bounds(menu.rect(), 320., 96.);
    assert_eq!(menu.hit_test(point), Some(PathAnchorMenuAction::Reset));
    assert_eq!(menu.state.menu.hover, Some(3));
}

#[test]
fn canvas_picker_stays_adjacent_after_resize_and_keeps_its_header() {
    let mut state = EditorState::sample();
    open_layer_context_menu(
        &mut state,
        Some(LayerPanelHit::Layer(NodeId::new("n11"))),
        430.,
        390.,
    );
    let path = (0..15)
        .map(|index| NodeId::new(format!("layer{index}")))
        .collect();
    let mut current = layer(&state).with_picker(path, 450., 416.);
    current.picker.as_mut().unwrap().expanded = true;
    state.editor_ui.layer_context_menu = Some(current);
    resize(&mut state, 315., 212.);
    let menu = layer(&state);
    let rect = menu.rect();
    check_bounds(rect, 315., 212.);
    let picker = menu.state.picker.as_ref().unwrap();
    assert_eq!(picker.left + picker.width, rect.origin.x);
    assert!(picker.left >= EDGE && picker.top >= EDGE);
    assert_eq!(
        menu.picker_hit(Point2D::new(picker.left + 18., picker.top + 16.)),
        PickerHit::Layer(NodeId::new("layer14"))
    );
    let point = Point2D::new(rect.origin.x + 18., rect.origin.y + 16.);
    assert!(wheel(&mut state, point, -1.));
    assert_eq!(layer(&state).picker_hit(point), PickerHit::Header);
}
