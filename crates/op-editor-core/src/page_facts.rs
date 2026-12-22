//! Document facts the chrome asks for on every frame but that only change
//! with the document itself, so an idle frame over a very large page does not
//! walk every node again.

use crate::pen_node_ext::PenNodeExt;
use crate::tracked_doc::DocEpoch;
use crate::{EditorState, NodeId};
use jian_ops_schema::node::PenNode;
use std::sync::{Arc, Mutex};

/// Selections and hovers alternate between a handful of ids.
const ROOT_MEMO: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    epoch: DocEpoch,
    page: Option<usize>,
}

#[derive(Debug, Default)]
struct Facts {
    key: Option<Key>,
    generators: Option<Generators>,
    /// Page root holding each recently asked id.
    roots: Vec<(NodeId, Option<usize>)>,
    stage_model: Option<StageModelCheck>,
}

#[derive(Debug)]
struct Generators {
    by_root: Vec<Vec<String>>,
    all: Arc<Vec<String>>,
}

impl Generators {
    fn of(root: &PenNode) -> Vec<String> {
        fn walk(node: &PenNode, out: &mut Vec<String>) {
            if crate::generator::is_generator(node) {
                out.push(node.id_str().to_string());
            }
            for child in node.children().into_iter().flatten() {
                walk(child, out);
            }
        }
        let mut out = Vec::new();
        walk(root, &mut out);
        out
    }

    fn new(by_root: Vec<Vec<String>>) -> Self {
        let all = Arc::new(by_root.iter().flatten().cloned().collect());
        Self { by_root, all }
    }
}

impl Facts {
    fn remember_root(&mut self, id: &NodeId, index: Option<usize>) {
        if self.roots.len() >= ROOT_MEMO {
            self.roots.remove(0);
        }
        self.roots.push((id.clone(), index));
    }

    /// Bring the facts up to date after edits inside `edited` page roots.
    fn revise(&mut self, children: &[PenNode], edited: &[usize]) {
        self.stage_model = None;
        self.roots.retain(|(id, root)| match root {
            Some(root) if edited.contains(root) => {
                children.get(*root).is_some_and(|node| holds(node, id))
            }
            Some(_) => true,
            None => false,
        });
        let Some(generators) = &mut self.generators else {
            return;
        };
        let mut changed = false;
        for &index in edited {
            if let (Some(root), Some(known)) =
                (children.get(index), generators.by_root.get_mut(index))
            {
                let now = Generators::of(root);
                changed |= now != *known;
                *known = now;
            }
        }
        if changed {
            *generators = Generators::new(std::mem::take(&mut generators.by_root));
        }
    }
}

fn holds(root: &PenNode, id: &NodeId) -> bool {
    crate::walkers::find_node(std::slice::from_ref(root), id).is_some()
}

/// Address and length of a stage's stored text, and the stamp of the decoded
/// model it was found equal to.
pub(crate) type StageModelCheck = ((usize, usize), u64);

/// Interior-mutable cache owned by one [`EditorState`]. A clone starts empty:
/// it is a different document from here on.
#[derive(Debug, Default)]
pub(crate) struct PageFactsCache(Mutex<Facts>);

impl Clone for PageFactsCache {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl EditorState {
    /// The active page as [`TrackedDoc`](crate::tracked_doc::TrackedDoc)
    /// addresses it: `None` for a document without pages.
    pub fn active_page_slot(&self) -> Option<usize> {
        let last = self.doc.pages.as_ref()?.len().checked_sub(1)?;
        Some(self.ui.active_page_index.min(last))
    }

    /// Indices of the active page's roots that may differ from the document
    /// at `epoch`; `None` when anything might.
    pub fn page_roots_edited_since(&self, epoch: DocEpoch) -> Option<Vec<usize>> {
        let page = self.active_page_slot();
        let edited = self.doc.roots_edited_since(epoch)?;
        Some(
            edited
                .into_iter()
                .filter(|slot| slot.0 == page)
                .map(|slot| slot.1)
                .collect(),
        )
    }

    fn with_page_facts<T>(&self, read: impl FnOnce(&mut Facts) -> T) -> T {
        let key = Key {
            epoch: self.doc.epoch(),
            page: self.active_page_slot(),
        };
        let mut facts = self
            .page_facts
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if facts.key != Some(key) {
            let edited = facts
                .key
                .filter(|known| known.page == key.page)
                .and_then(|known| self.page_roots_edited_since(known.epoch));
            match edited {
                Some(edited) => facts.revise(self.active_children(), &edited),
                None => *facts = Facts::default(),
            }
            facts.key = Some(key);
        }
        read(&mut facts)
    }

    /// Ids of every generator node on the active page, in tree order.
    pub fn page_generators(&self) -> Arc<Vec<String>> {
        self.with_page_facts(|facts| {
            let generators = facts.generators.get_or_insert_with(|| {
                Generators::new(self.active_children().iter().map(Generators::of).collect())
            });
            Arc::clone(&generators.all)
        })
    }

    /// Index of the top-level node of the active page that is or holds `id`.
    pub fn page_root_index(&self, id: &NodeId) -> Option<usize> {
        self.with_page_facts(|facts| {
            if let Some((_, index)) = facts.roots.iter().find(|(known, _)| known == id) {
                return *index;
            }
            let roots = self.active_children();
            let index = roots
                .iter()
                .position(|root| root.id_str() == id.as_str())
                .or_else(|| roots.iter().position(|root| holds(root, id)));
            facts.remember_root(id, index);
            index
        })
    }

    /// Tell [`Self::page_root_index`] where to find `id`, for callers that
    /// reached it from `root` anyway. A wrong hint is ignored.
    pub fn hint_page_root(&self, id: &NodeId, root: &NodeId) {
        self.with_page_facts(|facts| {
            if facts.roots.iter().any(|(known, _)| known == id) {
                return;
            }
            let roots = self.active_children();
            let index = roots.iter().position(|node| node.id_str() == root.as_str());
            if index.is_some_and(|index| holds(&roots[index], id)) {
                facts.remember_root(id, index);
            }
        });
    }

    /// The node `id` names on the active page.
    pub fn node(&self, id: &NodeId) -> Option<&PenNode> {
        let root = self.active_children().get(self.page_root_index(id)?)?;
        crate::walkers::find_node(std::slice::from_ref(root), id)
    }

    /// Mutable access to one node of the active page. Unlike going through
    /// [`Self::active_children_mut`], this records which root was edited, so
    /// everything derived from the other roots stays valid.
    pub fn node_mut(&mut self, id: &NodeId) -> Option<&mut PenNode> {
        let root = self.root_holding_mut(id)?;
        crate::walkers::find_node_mut(std::slice::from_mut(root), id)
    }

    /// The top-level node of the active page that is or holds `id`.
    pub(crate) fn root_holding_mut(&mut self, id: &NodeId) -> Option<&mut PenNode> {
        let index = self.page_root_index(id)?;
        // Callers may mutate a node before publishing a new revision.
        self.committed_pose = None;
        let page = self.active_page_slot();
        self.doc.root_mut((page, index))
    }

    pub(crate) fn stage_model_checked(&self) -> Option<StageModelCheck> {
        self.with_page_facts(|facts| facts.stage_model)
    }

    pub(crate) fn set_stage_model_checked(&self, check: StageModelCheck) {
        self.with_page_facts(|facts| facts.stage_model = Some(check));
    }

    /// Carry the facts across an edit since `previous` that only moved nodes:
    /// neither ids, nesting nor generator markers can have changed.
    pub(crate) fn keep_page_facts_after_move(&mut self, previous: DocEpoch) {
        let key = Key {
            epoch: self.doc.epoch(),
            page: self.active_page_slot(),
        };
        let facts = self
            .page_facts
            .0
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if facts.key
            == Some(Key {
                epoch: previous,
                ..key
            })
        {
            facts.key = Some(key);
        }
    }
}

#[cfg(test)]
#[path = "page_facts_tests.rs"]
mod tests;
