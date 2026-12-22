//! Document facts the chrome asks for on every frame but that only change
//! with the document itself, so an idle frame over a very large page does not
//! walk every node again.

use crate::pen_node_ext::PenNodeExt;
use crate::{EditorState, NodeId};
use jian_ops_schema::node::PenNode;
use std::sync::{Arc, Mutex};

/// Selections and hovers alternate between a handful of ids.
const ROOT_MEMO: usize = 8;

/// Names one state of the active page. The slice address and length also
/// catch a child list swapped or resized before its revision is published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Key {
    generation: u64,
    revision: u64,
    page: usize,
    roots: (usize, usize),
}

#[derive(Debug, Default)]
struct Facts {
    key: Option<Key>,
    generators: Option<Arc<Vec<String>>>,
    /// Page root holding each recently asked id.
    roots: Vec<(NodeId, Option<usize>)>,
    stage_model: Option<StageModelCheck>,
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
    fn page_facts_key(&self) -> Key {
        let children = self.active_children();
        Key {
            generation: self.document_generation,
            revision: self.revision,
            page: self.ui.active_page_index,
            roots: (children.as_ptr() as usize, children.len()),
        }
    }

    fn with_page_facts<T>(&self, read: impl FnOnce(&mut Facts) -> T) -> T {
        let key = self.page_facts_key();
        let mut facts = self
            .page_facts
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if facts.key != Some(key) {
            *facts = Facts {
                key: Some(key),
                ..Facts::default()
            };
        }
        read(&mut facts)
    }

    /// Ids of every generator node on the active page, in tree order.
    pub fn page_generators(&self) -> Arc<Vec<String>> {
        fn walk(nodes: &[PenNode], out: &mut Vec<String>) {
            for node in nodes {
                if crate::generator::is_generator(node) {
                    out.push(node.id_str().to_string());
                }
                if let Some(children) = node.children() {
                    walk(children, out);
                }
            }
        }
        self.with_page_facts(|facts| {
            Arc::clone(facts.generators.get_or_insert_with(|| {
                let mut out = Vec::new();
                walk(self.active_children(), &mut out);
                Arc::new(out)
            }))
        })
    }

    /// Index of the top-level node of the active page that is or holds `id`.
    pub fn page_root_index(&self, id: &NodeId) -> Option<usize> {
        self.with_page_facts(|facts| {
            if let Some((_, index)) = facts.roots.iter().find(|(known, _)| known == id) {
                return *index;
            }
            let index = self.active_children().iter().position(|root| {
                root.id_str() == id.as_str()
                    || crate::walkers::find_node(std::slice::from_ref(root), id).is_some()
            });
            if facts.roots.len() >= ROOT_MEMO {
                facts.roots.remove(0);
            }
            facts.roots.push((id.clone(), index));
            index
        })
    }

    pub(crate) fn stage_model_checked(&self) -> Option<StageModelCheck> {
        self.with_page_facts(|facts| facts.stage_model)
    }

    pub(crate) fn set_stage_model_checked(&self, check: StageModelCheck) {
        self.with_page_facts(|facts| facts.stage_model = Some(check));
    }

    /// Carry the facts across an edit that only moved nodes: neither ids,
    /// nesting nor generator markers can have changed since `previous`.
    pub(crate) fn keep_page_facts_after_move(&mut self, previous: u64) {
        let key = self.page_facts_key();
        let facts = self
            .page_facts
            .0
            .get_mut()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if facts.key
            == Some(Key {
                revision: previous,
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
