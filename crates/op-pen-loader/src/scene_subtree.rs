//! Laying out only the part of a page root an edit can have affected.
//!
//! A clipped container of fixed size takes nothing from its positioned
//! children, and they take nothing from each other. When an edit stays below
//! such a container, laying out the root without the unaffected siblings
//! gives the edited nodes exactly the geometry a full layout would.

use crate::layout_repair::{child_has_fill_container_axis, container_props};
use jian_ops_schema::node::container::LayoutMode;
use jian_ops_schema::node::{NodeList, PenNode};
use jian_ops_schema::sizing::SizingBehavior;
use jian_scene::layout_scene::SceneNode;
use op_editor_core::PenNodeExt;
use std::collections::HashSet;

/// Replaces some children of one container inside a root's scene.
pub(crate) struct SubtreePatch {
    /// The root without the siblings that cannot matter.
    pub reduced: PenNode,
    /// Child indices from the root to the container.
    path: Vec<usize>,
    /// The same walk inside `reduced`, whose container holds only `changed`.
    reduced_path: Vec<usize>,
    changed: Vec<usize>,
}

/// One container on the way from the root to the edit.
struct Level<'a> {
    old: &'a NodeList,
    new: &'a NodeList,
    node: &'a PenNode,
    changed: Vec<usize>,
    isolates: bool,
}

fn child_list(node: &PenNode) -> Option<&NodeList> {
    match node {
        PenNode::Frame(node) => node.children.as_ref(),
        PenNode::Group(node) => node.children.as_ref(),
        PenNode::Rectangle(node) => node.children.as_ref(),
        _ => None,
    }
}

fn with_children(node: &PenNode, list: NodeList) -> PenNode {
    let mut node = node.clone();
    match &mut node {
        PenNode::Frame(node) => node.children = Some(list),
        PenNode::Group(node) => node.children = Some(list),
        PenNode::Rectangle(node) => node.children = Some(list),
        _ => {}
    }
    node
}

impl<'a> Level<'a> {
    /// `None` when the container itself changed, or gained or lost children.
    fn between(
        old: &'a PenNode,
        new: &'a PenNode,
        is_root: bool,
        authored: bool,
    ) -> Option<Level<'a>> {
        let (old_list, new_list) = (child_list(old)?, child_list(new)?);
        if old_list.len() != new_list.len() || with_children(old, new_list.clone()) != *new {
            return None;
        }
        let changed: Vec<_> = (0..new_list.len())
            .filter(|&index| old_list[index] != new_list[index])
            .collect();
        let mut level = Level {
            old: old_list,
            new: new_list,
            node: new,
            changed,
            isolates: false,
        };
        level.isolates = level.isolates_children(is_root, authored);
        Some(level)
    }

    /// Whether the changed children affect neither the container nor their
    /// siblings, before and after the edit, and the other way round.
    fn isolates_children(&self, is_root: bool, authored: bool) -> bool {
        let pairs = || self.changed.iter().map(|&i| (&self.old[i], &self.new[i]));
        // Some legacy paint repairs look at the names of direct children.
        if pairs()
            .any(|(old, new)| old.id_str() != new.id_str() || old.base().name != new.base().name)
        {
            return false;
        }
        if authored {
            return true;
        }
        let Some(props) = container_props(self.node) else {
            return false;
        };
        let positioned =
            |node: &PenNode| matches!(node.base(), base if base.x.is_some() || base.y.is_some());
        let fixed = |size: &Option<SizingBehavior>| matches!(size, Some(SizingBehavior::Number(_)));
        let clips = match props.clip_content {
            Some(clips) => clips,
            None => is_root && matches!(self.node, PenNode::Frame(_)),
        };
        if !fixed(&props.width)
            || !fixed(&props.height)
            // Layout repair grows a container that does not clip.
            || !clips
            || !pairs().all(|(old, new)| positioned(old) && positioned(new))
        {
            return false;
        }
        match props.layout {
            Some(LayoutMode::None) => true,
            // Without a layout mode, repair may still infer a row from these
            // hints, or a split column from exactly two children.
            None => {
                props.padding.is_none()
                    && props.gap.is_none()
                    && props.justify_content.is_none()
                    && props.align_items.is_none()
                    && self.new.len() != 2
                    && self.changed.len() != 2
                    && !self.new.iter().any(child_has_fill_container_axis)
                    && !pairs().any(|(old, _)| child_has_fill_container_axis(old))
            }
            _ => false,
        }
    }
}

fn collect_ids<'a>(node: &'a PenNode, ids: &mut HashSet<&'a str>) {
    ids.insert(node.id_str());
    for child in node.children().into_iter().flatten() {
        collect_ids(child, ids);
    }
}

fn occurrences(node: &PenNode, ids: &HashSet<&str>) -> usize {
    let below: usize = node
        .children()
        .into_iter()
        .flatten()
        .map(|child| occurrences(child, ids))
        .sum();
    below + usize::from(ids.contains(node.id_str()))
}

impl SubtreePatch {
    /// `moved` lists nodes the host already shifted inside the scene.
    /// `authored` tells that geometry is taken as authored, without layout.
    pub(crate) fn plan(
        old: &PenNode,
        new: &PenNode,
        moved: &[String],
        authored: bool,
    ) -> Option<Self> {
        let mut levels = Vec::new();
        let (mut before, mut after) = (old, new);
        while let Some(level) = Level::between(before, after, levels.is_empty(), authored) {
            let next = match level.changed[..] {
                [index] => Some((&level.old[index], &level.new[index])),
                _ => None,
            };
            levels.push(level);
            let Some(next) = next else { break };
            (before, after) = next;
        }
        levels.truncate(levels.iter().rposition(|level| level.isolates)? + 1);
        let (container, above) = levels.split_last()?;
        let changed = container.changed.clone();
        if changed.is_empty() {
            return None;
        }

        // Computed rectangles are looked up by id, so a second node with one
        // of these ids would have been affected too.
        let mut ids = HashSet::new();
        for &index in &changed {
            collect_ids(&container.old[index], &mut ids);
            collect_ids(&container.new[index], &mut ids);
        }
        let inside: usize = changed
            .iter()
            .map(|&index| occurrences(&container.new[index], &ids))
            .sum();
        if occurrences(new, &ids) != inside {
            return None;
        }
        let strays: HashSet<_> = moved
            .iter()
            .map(String::as_str)
            .filter(|id| !ids.contains(id))
            .collect();
        if !strays.is_empty() && occurrences(old, &strays) != 0 {
            return None;
        }

        let mut reduced = with_children(
            container.node,
            changed.iter().map(|&i| container.new[i].clone()).collect(),
        );
        let mut reduced_path = Vec::with_capacity(above.len());
        for level in above.iter().rev() {
            let (index, list) = if level.isolates {
                (0, vec![reduced].into())
            } else {
                let mut list = level.new.clone();
                list[level.changed[0]] = reduced;
                (level.changed[0], list)
            };
            reduced = with_children(level.node, list);
            reduced_path.push(index);
        }
        reduced_path.reverse();
        Some(Self {
            reduced,
            path: above.iter().map(|level| level.changed[0]).collect(),
            reduced_path,
            changed,
        })
    }

    /// Whether `fresh`, the scene of `reduced`, lines up with `root`.
    pub(crate) fn fits(&self, mut root: &SceneNode, mut fresh: &SceneNode) -> bool {
        for (&index, &reduced) in self.path.iter().zip(&self.reduced_path) {
            match (root.children.get(index), fresh.children.get(reduced)) {
                (Some(old), Some(new)) if old.id == new.id => (root, fresh) = (old, new),
                _ => return false,
            }
        }
        root.id == fresh.id
            && fresh.children.len() == self.changed.len()
            && self
                .changed
                .iter()
                .zip(&fresh.children)
                .all(|(&index, new)| root.children.get(index).is_some_and(|old| old.id == new.id))
    }

    /// Move the laid out nodes of `fresh` into `root`.
    pub(crate) fn apply(&self, root: &mut SceneNode, fresh: SceneNode) {
        self.splice(root, fresh, 0);
        root.forget_hit_reach();
    }

    fn splice(&self, node: &mut SceneNode, mut fresh: SceneNode, depth: usize) {
        if let Some(&index) = self.path.get(depth) {
            let below = fresh.children.swap_remove(self.reduced_path[depth]);
            self.splice(&mut node.children[index], below, depth + 1);
        } else {
            for (&index, new) in self.changed.iter().zip(fresh.children) {
                node.children[index] = new;
            }
        }
        node.aggregate_bounds_cache =
            SceneNode::compute_aggregate_bounds(node.bounds, &node.children);
    }
}

#[cfg(test)]
#[path = "scene_subtree_tests.rs"]
mod tests;
