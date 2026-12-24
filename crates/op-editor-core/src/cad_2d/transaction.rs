//! Keep existing ids when replacing geometry so dimension references survive.
//! Validate and allocate on a detached subtree. Publish once for undo and sync.
use super::{Board, DraftError, Shape};
use crate::{
    command_node, fills, pen_node_ext::PenNodeExt, CollabDocumentMutation, EditorState,
    IdAllocator, NodeId,
};
use jian_ops_schema::node::PenNode;

#[derive(Clone, Debug)]
pub(super) struct Change {
    pub source: NodeId,
    pub copy: bool,
    pub shape: Shape,
}

impl Board {
    pub(super) fn commit(
        &self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        now: u64,
        mutate: impl FnOnce(
            &mut PenNode,
            &mut dyn IdAllocator,
            &mut std::collections::HashSet<NodeId>,
        ) -> Result<(), DraftError>,
    ) -> Result<(), DraftError> {
        if self.locked || !state.allows_document_edit(CollabDocumentMutation::NodeBatch, now) {
            return Err(DraftError::ReadOnly);
        }
        let i = state
            .active_children()
            .iter()
            .position(|n| n.id_str() == self.id.as_str())
            .ok_or(DraftError::BoardUnavailable)?;
        let mut root = state.active_children()[i].clone();
        let mut local;
        let allocator = match ids {
            Some(ids) => ids,
            None => {
                local = state.document_ids(1).map_err(|_| DraftError::Rejected)?;
                &mut local
            }
        };
        let mut taken = state.collect_node_ids();
        mutate(&mut root, allocator, &mut taken)?;
        self.resolve_plate(&root)?;
        if root == state.active_children()[i] {
            return Err(DraftError::Invalid);
        }
        state.commit_history();
        state.active_children_mut()[i] = root;
        state.clear_selection();
        Ok(())
    }

    pub(super) fn styled(&self, source: &PenNode, shape: &Shape) -> Result<PenNode, DraftError> {
        let mut node = shape
            .node(source.id_str(), &self.plane)
            .map_err(|_| DraftError::Invalid)?;
        let mut base = source.base().clone();
        if matches!(
            base.name.as_deref(),
            Some("Polyline" | "Rectangle" | "Circle" | "Line" | "Arc")
        ) {
            base.name.clone_from(&node.base().name);
        }
        base.x = node.base().x;
        base.y = node.base().y;
        base.flip_x = None;
        base.flip_y = None;
        base.rotation = None;
        if base.explain.as_deref() == Some("op:cad-arc 1") || node.base().explain.is_some() {
            base.explain.clone_from(&node.base().explain);
        }
        *node.base_mut() = base;
        if let Some(stroke) = fills::node_stroke_mut(&mut node) {
            *stroke = fills::node_stroke(source).cloned();
        }
        if let (Some(fill), Some(old)) =
            (fills::node_fills_mut(&mut node), fills::node_fills(source))
        {
            fill.clone_from(old);
        }
        Ok(node)
    }

    pub(super) fn apply_changes(
        &self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        changes: Vec<Change>,
        now: u64,
    ) -> Result<(), DraftError> {
        self.commit(state, ids, now, |root, allocator, taken| {
            let children = root.children_mut().ok_or(DraftError::BoardUnavailable)?;
            let mut updates = vec![];
            for change in changes {
                let (layer, index) =
                    super::layers::owner(children, &change.source).ok_or(DraftError::Rejected)?;
                let old = &super::layers::editable(children, layer)?[index];
                if old.base().locked == Some(true) {
                    return Err(DraftError::ReadOnly);
                }
                let mut updated = self.styled(old, &change.shape)?;
                if change.copy {
                    command_node::remap_subtree_ids_with_allocator(
                        std::slice::from_mut(&mut updated),
                        allocator,
                        taken,
                    )
                    .map_err(|_| DraftError::Rejected)?;
                }
                updates.push((layer, (!change.copy).then_some(index), updated));
            }
            for (layer, index, node) in updates {
                let children = super::layers::editable(children, layer)?;
                if let Some(i) = index {
                    children[i] = node
                } else {
                    children.push(node)
                }
            }
            Ok(())
        })
    }
}
