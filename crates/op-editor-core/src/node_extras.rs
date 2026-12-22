//! Selection edits for properties that have no command of their own:
//! mirroring, underline and strikethrough, and constraints. Each is one
//! undo step.

use crate::host_press_transitions::with_doc_history;
use crate::pen_node_ext::PenNodeExt;
use crate::walkers::{find_node, find_parent_and_index};
use crate::{EditorState, NodeId};
use jian_ops_schema::constraints::{Constraints, HConstraint, VConstraint};
use jian_ops_schema::node::{LayoutMode, PenNode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDecoration {
    Underline,
    Strikethrough,
}

impl EditorState {
    /// Mirror every selected layer in place, across its vertical axis
    /// (`horizontal`) or its horizontal one.
    pub fn flip_selected(&mut self, horizontal: bool) -> bool {
        let ids = self.selection.set.clone();
        with_doc_history(self, |state| {
            let mut changed = false;
            for id in &ids {
                if let Some(node) = state.node_mut(id) {
                    let base = node.base_mut();
                    let flip = if horizontal {
                        &mut base.flip_x
                    } else {
                        &mut base.flip_y
                    };
                    *flip = (!flip.unwrap_or(false)).then_some(true);
                    changed = true;
                }
            }
            changed
        })
    }

    pub fn toggle_selected_text_decoration(&mut self, decoration: TextDecoration) -> bool {
        let id = self.selection.anchor.clone();
        with_doc_history(self, |state| {
            let Some(PenNode::Text(text)) = state.node_mut(&id) else {
                return false;
            };
            let flag = match decoration {
                TextDecoration::Underline => &mut text.underline,
                TextDecoration::Strikethrough => &mut text.strikethrough,
            };
            *flag = (!flag.unwrap_or(false)).then_some(true);
            true
        })
    }

    /// How the selected layer follows its frame's edges, where that has an
    /// effect: inside a frame that does not lay its children out, or on a
    /// layer that already says so.
    pub fn selected_constraints(&self) -> Option<Constraints> {
        let id = &self.selection.anchor;
        let children = self.active_children();
        let (parent, _) = find_parent_and_index(children, id)?;
        let parent = parent?;
        let authored = find_node(children, id)?.base().constraints;
        authored.or_else(|| {
            places_children_freely(find_node(children, &parent)?).then(Constraints::default)
        })
    }

    pub fn set_selected_constraints(
        &mut self,
        h: Option<HConstraint>,
        v: Option<VConstraint>,
    ) -> bool {
        let Some(current) = self.selected_constraints() else {
            return false;
        };
        let next = Constraints {
            h: h.unwrap_or(current.h),
            v: v.unwrap_or(current.v),
        };
        let id: NodeId = self.selection.anchor.clone();
        with_doc_history(self, |state| {
            let Some(node) = state.node_mut(&id) else {
                return false;
            };
            let base = node.base_mut();
            if base.constraints.unwrap_or_default() == next {
                return false;
            }
            // Constraints only act on a layer with a position of its own.
            if base.x.is_none() && base.y.is_none() {
                base.x = Some(0.0);
                base.y = Some(0.0);
            }
            base.constraints = (next != Constraints::default()).then_some(next);
            true
        })
    }
}

fn places_children_freely(parent: &PenNode) -> bool {
    let layout = match parent {
        PenNode::Frame(node) => &node.container.layout,
        PenNode::Group(node) => &node.container.layout,
        PenNode::Rectangle(node) => &node.container.layout,
        _ => return false,
    };
    matches!(layout, None | Some(LayoutMode::None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> EditorState {
        EditorState::from_document(
            serde_json::from_value(serde_json::json!({"version":"1.0.0","children":[
                {"id":"free","type":"frame","width":100,"height":100,"children":[
                    {"id":"a","type":"rectangle","x":5,"y":5,"width":10,"height":10},
                    {"id":"t","type":"text","x":5,"y":20,"content":"Hi"}]},
                {"id":"row","type":"frame","layout":"horizontal","width":100,"height":100,"children":[
                    {"id":"b","type":"rectangle","width":10,"height":10}]}
            ]}))
            .unwrap(),
        )
    }
    fn base<'a>(state: &'a EditorState, id: &str) -> &'a jian_ops_schema::node::base::PenNodeBase {
        find_node(state.active_children(), &NodeId::new(id))
            .unwrap()
            .base()
    }

    #[test]
    fn flipping_twice_leaves_no_trace_and_undoes_once_each() {
        let mut state = state();
        state.set_single_selection(NodeId::new("a"));
        assert!(state.flip_selected(true));
        assert!(state.flip_selected(false));
        assert_eq!(base(&state, "a").flip_x, Some(true));
        assert_eq!(base(&state, "a").flip_y, Some(true));
        assert!(state.flip_selected(true));
        assert_eq!(base(&state, "a").flip_x, None);
        assert!(state.undo());
        assert_eq!(base(&state, "a").flip_x, Some(true));
    }

    #[test]
    fn decoration_toggles_only_on_text() {
        let mut state = state();
        state.set_single_selection(NodeId::new("a"));
        assert!(!state.toggle_selected_text_decoration(TextDecoration::Underline));
        state.set_single_selection(NodeId::new("t"));
        assert!(state.toggle_selected_text_decoration(TextDecoration::Underline));
        assert!(state.toggle_selected_text_decoration(TextDecoration::Strikethrough));
        let text = serde_json::to_value(state.selected_node().unwrap()).unwrap();
        assert_eq!(
            (&text["underline"], &text["strikethrough"]),
            (&true.into(), &true.into())
        );
    }

    #[test]
    fn constraints_apply_inside_a_free_frame() {
        let mut state = state();
        state.set_single_selection(NodeId::new("free"));
        assert_eq!(state.selected_constraints(), None);
        state.set_single_selection(NodeId::new("b"));
        assert_eq!(state.selected_constraints(), None);
        state.set_single_selection(NodeId::new("a"));
        assert_eq!(state.selected_constraints(), Some(Constraints::default()));
        assert!(state.set_selected_constraints(Some(HConstraint::Right), None));
        assert!(!state.set_selected_constraints(Some(HConstraint::Right), None));
        assert_eq!(
            state.selected_constraints(),
            Some(Constraints {
                h: HConstraint::Right,
                v: VConstraint::Top
            })
        );
        assert!(state.set_selected_constraints(Some(HConstraint::Left), None));
        assert_eq!(base(&state, "a").constraints, None);
    }
}
