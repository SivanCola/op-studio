use super::*;
use crate::widgets::property_panel::PropertyPanel;
use crate::widgets::property_panel_dispatch as dispatch;
use op_editor_core::node_extras::TextDecoration;
use op_editor_core::{EditorState, NodeId};

const PANEL: Rect = Rect {
    origin: Point2D { x: 0.0, y: 0.0 },
    size: Point2D {
        x: 280.0,
        y: 4000.0,
    },
};

fn state(selected: &str) -> EditorState {
    let mut state = EditorState::from_document(
        serde_json::from_value(serde_json::json!({"version":"1.0.0","children":[
            {"id":"board","type":"frame","width":200,"height":200,"children":[
                {"id":"title","type":"text","x":4,"y":4,"width":80,"height":20,"content":"Hi"}]}
        ]}))
        .unwrap(),
    );
    state.set_single_selection(NodeId::new(selected));
    state
}

fn actions(state: &EditorState) -> Vec<(PropertyPanelAction, Rect)> {
    let panel = PropertyPanel::for_selection(state).unwrap();
    crate::widgets::property_panel_layout::action_button_rects(
        PANEL,
        panel.visible_sections(),
        &panel.snapshot.effects,
        &panel.snapshot.fills,
        &panel.snapshot.interactions,
    )
}

fn press(state: &mut EditorState, action: PropertyPanelAction) {
    assert!(actions(state).iter().any(|(found, _)| *found == action));
    let _ = dispatch::apply_property_action(
        state,
        &action,
        dispatch::PropertyActionContext {
            now_ms: 0,
            resolved_sizing_fallback: None,
            image_adjustment_drag: &mut None,
            effect_radius_drag: &mut None,
        },
    );
}

#[test]
fn constraints_show_only_inside_a_frame() {
    let has = |id| {
        actions(&state(id))
            .iter()
            .any(|(action, _)| matches!(action, PropertyPanelAction::SetHorizontalConstraint(_)))
    };
    assert!(has("title"));
    assert!(!has("board"));
}

#[test]
fn pressing_the_buttons_edits_the_layer() {
    let mut state = state("title");
    press(
        &mut state,
        PropertyPanelAction::SetHorizontalConstraint(HConstraint::LeftRight),
    );
    press(
        &mut state,
        PropertyPanelAction::SetVerticalConstraint(VConstraint::Bottom),
    );
    press(
        &mut state,
        PropertyPanelAction::ToggleTextDecoration(TextDecoration::Underline),
    );
    assert_eq!(
        state.selected_constraints(),
        Some(Constraints {
            h: HConstraint::LeftRight,
            v: VConstraint::Bottom
        })
    );
    let panel = PropertyPanel::for_selection(&state).unwrap();
    let text = panel.snapshot.text.unwrap();
    assert!(text.underline && !text.strikethrough);
}

#[test]
fn the_rows_do_not_cover_other_controls() {
    let rects = actions(&state("title"));
    for (index, (action, rect)) in rects.iter().enumerate() {
        for (other, other_rect) in &rects[index + 1..] {
            let apart = rect.origin.x + rect.size.x <= other_rect.origin.x + 0.5
                || other_rect.origin.x + other_rect.size.x <= rect.origin.x + 0.5
                || rect.origin.y + rect.size.y <= other_rect.origin.y + 0.5
                || other_rect.origin.y + other_rect.size.y <= rect.origin.y + 0.5;
            assert!(apart, "{action:?} covers {other:?}");
        }
    }
}
