//! Rebuilding only the page roots an edit touched.
//!
//! Roots are laid out independently, so an unchanged one keeps its scene
//! node. The exceptions are handled explicitly: a root holding a component
//! instance depends on nodes elsewhere, and generated
//! tables share evaluation state across the page and force a full build.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use jian_ops_schema::node::PenNode;
use jian_ops_schema::variable::VariableDefinition;
use jian_scene::layout_scene::{LayoutScene, SceneNode};
use op_editor_core::history_snapshot::SharedDoc;
use op_editor_core::ref_resolve::CanvasResolver;
use op_editor_core::scene_vars::VariableTable;
use op_editor_core::tracked_doc::DocEpoch;
use op_editor_core::{EditorState, PenNodeExt};

use crate::scene_subtree::SubtreePatch;

/// What [`SceneBuildCache::reconcile_edit`](crate::SceneBuildCache::reconcile_edit)
/// replaced in the scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SceneEdit {
    /// Indices of the rebuilt roots, in the new page order.
    pub rebuilt: Vec<usize>,
    /// Whether the page still lists the same roots in the same order.
    pub same_roots: bool,
}

/// The document roots a scene was built from, shared with undo history.
pub(crate) struct RetainedRoots {
    roots: Vec<Root>,
    /// The nodes the instances resolved to when last laid out.
    targets: BTreeMap<String, Option<PenNode>>,
    /// The document content `roots` was taken from.
    epoch: DocEpoch,
    page_id: Option<String>,
    variables: Option<BTreeMap<String, VariableDefinition>>,
    themes: Option<BTreeMap<String, Vec<String>>>,
}

#[derive(Clone)]
struct Root {
    node: Arc<PenNode>,
    /// Holds component instances, which render nodes stored elsewhere.
    dependencies: Option<Arc<BTreeSet<String>>>,
    /// Holds a generated table.
    table: bool,
}

impl Root {
    fn new(node: Arc<PenNode>) -> Self {
        let one = std::slice::from_ref(&*node);
        let coupled = op_editor_core::ref_resolve::roots_have_refs(one);
        let table = crate::table_default_snapshot::any_owned(one);
        Self {
            node,
            dependencies: coupled.then(Arc::default),
            table,
        }
    }
}

impl RetainedRoots {
    /// Keep the live roots, sharing unchanged ones with the newest undo entry.
    pub(crate) fn capture(state: &EditorState) -> Self {
        let anchor = state.history.past.back().map(|snapshot| &snapshot.doc);
        let doc = SharedDoc::capture_live(&state.doc, anchor);
        Self::from_shared(&doc, state.ui.active_page_index, active_page_id(state))
    }

    /// Adopt the undo entry captured at the revision the scene was built from.
    pub(crate) fn from_history(state: &EditorState, revision: u64) -> Option<Self> {
        let snapshot = state.history_snapshot_at(revision)?;
        Some(Self::from_shared(
            &snapshot.doc,
            state.ui.active_page_index,
            snapshot.doc.page_id(state.ui.active_page_index),
        ))
    }

    fn from_shared(doc: &SharedDoc, page: usize, page_id: Option<&str>) -> Self {
        Self {
            targets: BTreeMap::new(),
            roots: doc
                .active_children(page)
                .iter()
                .map(|node| Root::new(Arc::clone(node)))
                .collect(),
            epoch: doc.epoch(),
            page_id: page_id.map(str::to_owned),
            variables: doc.variables().cloned(),
            themes: doc.themes().cloned(),
        }
    }

    pub(crate) fn replace(&mut self, index: usize, node: &PenNode) {
        if let Some(root) = self.roots.get_mut(index) {
            *root = Root::new(Arc::new(node.clone()));
        }
    }
}

fn active_page_id(state: &EditorState) -> Option<&str> {
    let pages = state.doc.pages.as_ref()?;
    let page = pages.get(state.ui.active_page_index.min(pages.len().checked_sub(1)?))?;
    Some(&page.id)
}

fn roots_holding(roots: &[SceneNode], ids: &[String]) -> Vec<bool> {
    fn holds(node: &SceneNode, ids: &HashSet<&str>) -> bool {
        ids.contains(node.id.as_str()) || node.children.iter().any(|child| holds(child, ids))
    }
    let ids: HashSet<&str> = ids.iter().map(String::as_str).collect();
    roots
        .iter()
        .map(|root| !ids.is_empty() && holds(root, &ids))
        .collect()
}

/// Update `scene` from `base` to the live document. `moved` lists nodes
/// the host already shifted inside the scene; their roots no longer match.
pub(crate) fn reconcile(
    state: &EditorState,
    scene: &mut LayoutScene,
    mut base: RetainedRoots,
    moved: &[String],
    var_table: &VariableTable,
) -> Option<(SceneEdit, RetainedRoots)> {
    let (shells, page_index, roots) = crate::editor_scene::page_shells(state)?;
    if page_index != scene.active_page_index
        || shells.len() != scene.pages.len()
        || base.page_id.as_deref() != active_page_id(state)
        || base.variables != state.doc.variables
        || base.themes != state.doc.themes
    {
        return None;
    }
    let built = &scene.pages[page_index].children;
    if built.len() != base.roots.len()
        || built
            .iter()
            .zip(&base.roots)
            .any(|(scene, root)| scene.id != root.node.id_str())
    {
        // An instance without a component has no scene node at all.
        return None;
    }
    let shifted = roots_holding(built, moved);
    let resolver = std::cell::OnceCell::new();
    let lookup = || resolver.get_or_init(|| CanvasResolver::new(state));
    let outdated: HashSet<_> = base
        .targets
        .iter()
        .filter_map(|(id, target)| (lookup().target(id) != target.as_ref()).then_some(id))
        .collect();

    let edited = state.page_roots_edited_since(base.epoch);
    let nodes: Vec<_> = base
        .roots
        .iter()
        .map(|root| Arc::clone(&root.node))
        .collect();
    let mut kept = op_editor_core::root_diff::unchanged_roots(roots, &nodes, edited.as_deref());
    let mut retained = Vec::with_capacity(roots.len());
    let mut rebuilt = Vec::new();
    let mut changed = Vec::new();
    let mut taken = vec![false; nodes.len()];
    for (index, (node, old)) in roots.iter().zip(&mut kept).enumerate() {
        // Duplicate ids could claim one scene node twice.
        if old.is_some_and(|old| std::mem::replace(&mut taken[old], true)) {
            *old = None;
        }
        let mut root = match *old {
            Some(old) => base.roots[old].clone(),
            None => Root::new(Arc::new(node.clone())),
        };
        let refresh = root
            .dependencies
            .as_ref()
            .is_some_and(|ids| ids.is_empty() || ids.iter().any(|id| outdated.contains(id)));
        if refresh || old.is_some_and(|old| shifted[old]) {
            *old = None;
        }
        if old.is_none() {
            if root.dependencies.is_some() {
                let (expanded, targets) = lookup().resolve_root(node)?;
                if crate::table_default_snapshot::any_owned(std::slice::from_ref(&expanded)) {
                    return None;
                }
                root.dependencies = Some(Arc::new(targets));
                changed.push(expanded);
            } else {
                changed.push(node.clone());
            }
            rebuilt.push(index);
        }
        retained.push(root);
    }

    // Tables are evaluated together, so one anywhere on the page counts.
    if base.roots.iter().chain(&retained).any(|root| root.table) {
        return None;
    }
    drop(outdated);
    let needed: HashSet<_> = retained
        .iter()
        .filter_map(|root| root.dependencies.as_deref())
        .flatten()
        .collect();
    base.targets.retain(|id, _| needed.contains(id));
    for id in needed {
        let target = lookup().target(id);
        if base.targets.get(id).map(Option::as_ref) != Some(target) {
            base.targets.insert(id.clone(), target.cloned());
        }
    }

    let same_roots = roots.len() == nodes.len()
        && kept
            .iter()
            .enumerate()
            .all(|(index, old)| old.is_none_or(|old| old == index))
        && rebuilt
            .iter()
            .all(|&index| nodes[index].id_str() == roots[index].id_str());
    // Where possible, lay out only the part of a root the edit reaches.
    let authored = state.editor_ui.preserve_authored_geometry;
    let patches: Vec<_> = rebuilt
        .iter()
        .map(|&index| {
            let plain = same_roots
                && retained[index].dependencies.is_none()
                && base.roots[index].dependencies.is_none();
            plain
                .then(|| SubtreePatch::plan(&nodes[index], &roots[index], moved, authored))
                .flatten()
        })
        .collect();
    for (root, patch) in changed.iter_mut().zip(&patches) {
        if let Some(patch) = patch {
            root.clone_from(&patch.reduced);
        }
    }
    let prepared = crate::editor_scene::prepare_roots(state, &changed, None, false, false);
    if prepared.len() != changed.len() {
        return None;
    }
    let fresh = crate::editor_scene::build_roots(
        state,
        &shells[page_index],
        page_index,
        &prepared,
        var_table,
    );
    if fresh.len() != rebuilt.len()
        || (rebuilt.iter().zip(&patches).zip(&fresh)).any(|((&index, patch), fresh)| {
            patch
                .as_ref()
                .is_some_and(|patch| !patch.fits(&built[index], fresh))
        })
    {
        return None;
    }

    for (page, shell) in scene.pages.iter_mut().zip(shells) {
        page.id = shell.id;
        page.name = shell.name;
    }
    let children = &mut scene.pages[page_index].children;
    if same_roots {
        for ((&index, patch), node) in rebuilt.iter().zip(&patches).zip(fresh) {
            match patch {
                Some(patch) => patch.apply(&mut children[index], node),
                None => children[index] = node,
            }
        }
    } else {
        let mut old_nodes: Vec<_> = std::mem::take(children).into_iter().map(Some).collect();
        let mut fresh = fresh.into_iter();
        children.extend(kept.iter().filter_map(|old| match old {
            Some(old) => old_nodes[*old].take(),
            None => fresh.next(),
        }));
    }
    Some((
        SceneEdit {
            rebuilt,
            same_roots,
        },
        RetainedRoots {
            roots: retained,
            epoch: state.doc.epoch(),
            ..base
        },
    ))
}

#[cfg(test)]
#[path = "scene_reconcile_tests.rs"]
mod tests;
