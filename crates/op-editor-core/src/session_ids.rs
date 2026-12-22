//! Ids for layers created while the document is shared.
//!
//! Everyone in a session may only create layers under their own prefix, with
//! a number that never goes down. The person at the canvas and their AI
//! assistant work side by side, so both must draw from one counter. It lives
//! on [`EditorState`], which every path that creates layers already has.

use crate::history::EditorSnapshot;
use crate::id_allocator::{
    DocumentIdAllocator, IdAllocError, IdAllocator, NamespacedIdAllocator, SequentialIdAllocator,
};
use crate::pen_node_ext::PenNodeExt;
use crate::{collect_document_ids, EditorState, NodeId, PeerNamespace};
use jian_ops_schema::node::PenNode;
use op_util::collab_id::NamespacedId;
use std::collections::{HashMap, HashSet};

/// This member's id source, `None` outside a session.
#[derive(Debug, Default)]
pub struct SessionIds(Option<NamespacedIdAllocator>);

impl Clone for SessionIds {
    /// A copied editor state is a worker's private view. It predicts the same
    /// ids the live one will hand out, without using them up.
    fn clone(&self) -> Self {
        Self(
            self.0
                .as_ref()
                .map(|ids| NamespacedIdAllocator::new(ids.namespace().clone(), ids.next_counter())),
        )
    }
}

impl SessionIds {
    pub(crate) fn next_counter(&self) -> Option<u64> {
        self.0.as_ref().map(NamespacedIdAllocator::next_counter)
    }
}

impl EditorState {
    /// Create layers under `namespace` from now on, above every id it already
    /// has in the document. The returned allocator draws from the same counter.
    pub fn enable_session_ids(
        &mut self,
        namespace: PeerNamespace,
    ) -> Result<DocumentIdAllocator, IdAllocError> {
        let next = crate::next_namespaced_counter(&self.doc, &namespace)?;
        Ok(self.set_session_ids(namespace, next))
    }

    /// [`Self::enable_session_ids`] at an explicit counter.
    pub fn set_session_ids(&mut self, namespace: PeerNamespace, next: u64) -> DocumentIdAllocator {
        let ids = NamespacedIdAllocator::new(namespace, next);
        let shared = DocumentIdAllocator::Namespaced(ids.same_counter());
        self.session_ids = SessionIds(Some(ids));
        shared
    }

    /// Carry on with `live`'s id source: this state was edited as a copy of
    /// `live` and is about to take its place.
    pub fn continue_session_ids(&mut self, live: &mut EditorState) {
        self.session_ids = std::mem::take(&mut live.session_ids);
    }

    pub fn disable_session_ids(&mut self) {
        self.session_ids = SessionIds::default();
    }

    /// The id source for new layers: this member's own prefix in a session,
    /// otherwise the plain sequence starting no lower than `requested_next`.
    pub fn document_ids(&self, requested_next: u64) -> Result<DocumentIdAllocator, IdAllocError> {
        match self.session_ids.0.as_ref() {
            Some(ids) => Ok(DocumentIdAllocator::Namespaced(ids.same_counter())),
            None => SequentialIdAllocator::for_document(&self.doc, requested_next)
                .map(DocumentIdAllocator::Sequential),
        }
    }

    /// Whether finding a picture for this empty image slot is up to this
    /// member. Everyone sees every slot; whoever made the layer fills it, and
    /// the owner fills those from before the session.
    pub fn fills_image_slot(&self, id: &NodeId) -> bool {
        let Some(own) = self.session_ids.0.as_ref() else {
            return true;
        };
        match NamespacedId::parse(id.as_str()) {
            Ok(id) => id.namespace() == own.namespace(),
            Err(_) => (self.editor_ui.collab.authenticated_session())
                .is_some_and(|session| session.role == crate::CollabUiRole::Owner),
        }
    }

    /// Give every layer added since `before` an id this session accepts.
    ///
    /// Layers normally have one already. An assistant can also choose ids
    /// itself, or have predicted one that was used up in the meantime.
    pub(crate) fn adopt_session_ids(
        &mut self,
        before: &EditorSnapshot,
        first_counter: Option<u64>,
    ) {
        let (Some(ids), Some(first)) = (self.session_ids.0.as_ref(), first_counter) else {
            return;
        };
        let known = collect_document_ids(&before.doc.materialize());
        let mut allocator = ids.same_counter();
        let mut taken = HashSet::new();
        let mut foreign = Vec::new();
        let mut highest = None;
        for id in collect_document_ids(&self.doc) {
            if !known.contains(&id) {
                match NamespacedId::parse(id.as_str()) {
                    Ok(own) if own.namespace() == ids.namespace() && own.counter() >= first => {
                        highest = highest.max(Some(own.counter()));
                    }
                    _ => foreign.push(id.clone()),
                }
            }
            taken.insert(id);
        }
        if let Some(highest) = highest {
            allocator.advance_to(highest.saturating_add(1));
        }
        if foreign.is_empty() {
            return;
        }
        let mut renamed = HashMap::new();
        for old in foreign {
            // Out of numbers: the session then refuses the edit as a whole.
            let Ok(new) = allocator.allocate(&mut taken) else {
                return;
            };
            renamed.insert(old.as_str().to_string(), new.as_str().to_string());
        }
        self.rename_layers(&renamed);
    }

    fn rename_layers(&mut self, renamed: &HashMap<String, String>) {
        let doc = &mut *self.doc;
        for nodes in std::iter::once(&mut doc.children).chain(
            doc.pages
                .iter_mut()
                .flatten()
                .map(|page| &mut page.children),
        ) {
            rename_in(nodes, renamed);
        }
        let follow = |id: &mut NodeId| {
            if let Some(new) = renamed.get(id.as_str()) {
                *id = NodeId::new(new);
            }
        };
        follow(&mut self.selection.anchor);
        self.selection.set.iter_mut().for_each(follow);
    }
}

fn rename_in(nodes: &mut [PenNode], renamed: &HashMap<String, String>) {
    for node in nodes {
        let base = node.base_mut();
        if let Some(new) = renamed.get(&base.id) {
            base.id = new.clone();
        }
        // Connections name the layers they join inside this field.
        if let Some(explain) = base.explain.as_mut() {
            for (old, new) in renamed {
                let quoted = format!("\"{old}\"");
                if explain.contains(&quoted) {
                    *explain = explain.replace(&quoted, &format!("\"{new}\""));
                }
            }
        }
        if let Some(children) = node.existing_children_mut() {
            rename_in(children, renamed);
        }
    }
}

#[cfg(test)]
#[path = "session_ids_tests.rs"]
mod tests;
