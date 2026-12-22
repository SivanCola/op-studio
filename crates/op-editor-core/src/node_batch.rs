//! Resolving many ids in one walk. Looking a large selection up id by id
//! visits the page once per selected node, which stops responding on pages
//! with thousands of boards.

use crate::pen_node_ext::PenNodeExt;
use crate::{EditorState, NodeId};
use jian_ops_schema::node::PenNode;
use std::collections::{HashMap, HashSet};

/// A node found by [`find_nodes`].
#[derive(Debug, Clone, Copy)]
pub struct FoundNode<'a> {
    pub node: &'a PenNode,
    /// Its parent positions it: see [`crate::walkers::is_flow_child_of_flex`].
    pub flow_child: bool,
}

/// Look up `ids` within the forest; the result is parallel to `ids`.
pub fn find_nodes<'a>(children: &'a [PenNode], ids: &[NodeId]) -> Vec<Option<FoundNode<'a>>> {
    let mut search = Search {
        ids,
        slots: HashMap::new(),
        found: vec![None; ids.len()],
        missing: ids.len(),
    };
    if ids.len() > LINEAR_IDS {
        // The first slot answers for a repeated id; the rest copy it below.
        for (slot, id) in ids.iter().enumerate().rev() {
            search.slots.insert(id.as_str(), slot);
        }
        search.missing = search.slots.len();
    }
    // Large selections are usually roots, so settle those before descending.
    for node in children {
        search.visit(node, false);
    }
    search.descend(children);
    let Search { slots, found, .. } = search;
    if slots.is_empty() || slots.len() == ids.len() {
        return found;
    }
    ids.iter().map(|id| found[slots[id.as_str()]]).collect()
}

/// Up to this many ids, comparing beats hashing every node.
const LINEAR_IDS: usize = 4;

struct Search<'a, 'b> {
    ids: &'b [NodeId],
    slots: HashMap<&'b str, usize>,
    found: Vec<Option<FoundNode<'a>>>,
    missing: usize,
}

impl<'a> Search<'a, '_> {
    fn visit(&mut self, node: &'a PenNode, flow_child: bool) {
        let hit = Some(FoundNode { node, flow_child });
        if self.slots.is_empty() {
            for (id, found) in self.ids.iter().zip(&mut self.found) {
                if found.is_none() && id.as_str() == node.id_str() {
                    *found = hit;
                    self.missing -= 1;
                }
            }
        } else if let Some(&slot) = self.slots.get(node.id_str()) {
            if self.found[slot].is_none() {
                self.found[slot] = hit;
                self.missing -= 1;
            }
        }
    }

    /// Visit everything below `nodes`, stopping once nothing is missing.
    fn descend(&mut self, nodes: &'a [PenNode]) {
        for node in nodes {
            if self.missing == 0 {
                return;
            }
            if let Some(children) = node.children() {
                let flow = node.is_auto_layout_container();
                for child in children {
                    self.visit(child, flow);
                }
                self.descend(children);
            }
        }
    }
}

/// Remove every node of `targets` from the forest. True if any was there.
pub fn remove_nodes(children: &mut Vec<PenNode>, targets: &HashSet<&str>) -> bool {
    let before = children.len();
    children.retain(|node| !targets.contains(node.id_str()));
    let mut removed = children.len() != before;
    for node in children {
        if let Some(grand) = crate::walkers::children_holding_any(node, targets) {
            removed |= remove_nodes(grand, targets);
        }
    }
    removed
}

impl EditorState {
    /// The ids [`EditorState::is_editable`] accepts, in order.
    pub fn editable_ids(&self, ids: &[NodeId]) -> Vec<NodeId> {
        self.filter_found(ids, |found| crate::mutators::node_editable(found.node))
    }

    /// The editable ids a free drag moves: children positioned by an
    /// auto-layout parent stay put.
    pub fn freely_movable_ids(&self, ids: &[NodeId]) -> Vec<NodeId> {
        self.filter_found(ids, |found| {
            !found.flow_child && crate::mutators::node_editable(found.node)
        })
    }

    fn filter_found(&self, ids: &[NodeId], keep: impl Fn(FoundNode<'_>) -> bool) -> Vec<NodeId> {
        ids.iter()
            .zip(find_nodes(self.active_children(), ids))
            .filter(|(id, found)| match found {
                Some(found) => {
                    self.instance_write_virtual_anchor.as_ref() == Some(id) || keep(*found)
                }
                // Children of component instances have no node of their own.
                None => self.is_editable(id),
            })
            .map(|(id, _)| id.clone())
            .collect()
    }
}

#[cfg(test)]
#[path = "node_batch_tests.rs"]
mod tests;
