//! Finding document nodes in the laid-out page without walking all of it.

use crate::layout_scene::{SceneNode, ScenePage};
use op_editor_core::{EditorState, NodeId};
use std::collections::HashSet;

/// Below this many ids, one targeted lookup each beats a shared walk.
const TARGETED_LOOKUPS: usize = 4;

/// The scene node for `id`. The editor knows which page root holds it; the
/// whole page is searched only when the scene disagrees.
pub(crate) fn find_node<'a>(
    state: &EditorState,
    page: &'a ScenePage,
    id: &NodeId,
) -> Option<&'a SceneNode> {
    state
        .page_root_index(id)
        .and_then(|index| page.children.get(index))
        .and_then(|root| root.find(id.as_str()))
        .or_else(|| page.find(id.as_str()))
}

/// Visit the scene node of every id in `ids` that the page contains, in no
/// particular order.
pub(crate) fn for_each_node<'a>(
    state: &EditorState,
    page: &'a ScenePage,
    ids: &[NodeId],
    visit: &mut dyn FnMut(&'a SceneNode),
) {
    if ids.len() <= TARGETED_LOOKUPS {
        for id in ids.iter().filter(|id| id.is_real()) {
            if let Some(node) = find_node(state, page, id) {
                visit(node);
            }
        }
        return;
    }
    let mut wanted: HashSet<&str> = ids
        .iter()
        .filter(|id| id.is_real())
        .map(NodeId::as_str)
        .collect();
    // Selecting everything selects roots: settle those before descending.
    for root in &page.children {
        if wanted.remove(root.id.as_str()) {
            visit(root);
        }
    }
    for root in &page.children {
        if wanted.is_empty() {
            return;
        }
        descend(&root.children, &mut wanted, visit);
    }
}

fn descend<'a>(
    nodes: &'a [SceneNode],
    wanted: &mut HashSet<&str>,
    visit: &mut dyn FnMut(&'a SceneNode),
) {
    for node in nodes {
        if wanted.is_empty() {
            return;
        }
        if wanted.remove(node.id.as_str()) {
            visit(node);
        }
        descend(&node.children, wanted, visit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout_scene::NodeKind;

    #[test]
    fn batch_lookup_finds_roots_and_nested_nodes_once() {
        let mut root = SceneNode::leaf("a", NodeKind::Frame);
        root.children = (0..6)
            .map(|i| SceneNode::leaf(format!("a{i}"), NodeKind::Rect))
            .collect();
        let page = ScenePage {
            id: "p".into(),
            name: String::new(),
            children: vec![root, SceneNode::leaf("b", NodeKind::Rect)],
        };
        let state = EditorState::new();
        for count in [2, 6] {
            let ids: Vec<NodeId> = ["b", "a3", "a", "a5", "missing", "a0"][..count]
                .iter()
                .map(|id| NodeId::new(*id))
                .collect();
            let mut found = Vec::new();
            for_each_node(&state, &page, &ids, &mut |node| found.push(node.id.clone()));
            found.sort();
            let mut expected: Vec<_> = ids.iter().map(|id| id.as_str().to_string()).collect();
            expected.retain(|id| id != "missing");
            expected.sort();
            assert_eq!(found, expected);
        }
    }
}
