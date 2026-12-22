//! The live document together with a record of what was edited.
//!
//! Undo capture, layout and the layer panel each need to know what changed
//! since they last looked, and on a very large page finding out by comparison
//! costs more than the edit. Every mutable access goes through this type, so
//! the borrow checker guarantees the record is complete: an ordinary `&mut`
//! borrow marks the whole document as edited, while
//! [`TrackedDoc::root_mut`] narrows the mark to one top-level node.

use jian_ops_schema::node::PenNode;
use jian_ops_schema::PenDocument;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};

/// Names one exact content. Never reused, so equal values mean equal
/// documents even across clones and across different documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DocEpoch(u64);

impl DocEpoch {
    pub(crate) fn next() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// A top-level node: its page, `None` for the page-less root list, and index.
pub type RootSlot = (Option<usize>, usize);

/// Readers catch up at least once per frame; older edits need no detail.
const MAX_EDITS: usize = 64;

#[derive(Debug, Clone)]
pub struct TrackedDoc {
    doc: PenDocument,
    epoch: DocEpoch,
    /// The latest edits confined to one root, each with the epoch before it.
    edits: Vec<(DocEpoch, RootSlot)>,
}

impl TrackedDoc {
    pub fn epoch(&self) -> DocEpoch {
        self.epoch
    }

    /// Mutable access to one top-level node.
    pub fn root_mut(&mut self, slot: RootSlot) -> Option<&mut PenNode> {
        let (page, index) = slot;
        let roots = match page {
            None => &mut self.doc.children,
            Some(page) => &mut self.doc.pages.as_mut()?.get_mut(page)?.children,
        };
        let root = roots.get_mut(index)?;
        if self.edits.len() == MAX_EDITS {
            self.edits.remove(0);
        }
        self.edits.push((self.epoch, slot));
        self.epoch = DocEpoch::next();
        Some(root)
    }

    /// The top-level nodes that may differ from the content at `epoch`, or
    /// `None` when that is unknown. Everything else is identical: the other
    /// nodes, their order, and all document fields.
    pub fn roots_edited_since(&self, epoch: DocEpoch) -> Option<Vec<RootSlot>> {
        if epoch == self.epoch {
            return Some(Vec::new());
        }
        let first = self.edits.iter().position(|(before, _)| *before == epoch)?;
        let mut slots: Vec<_> = self.edits[first..].iter().map(|(_, slot)| *slot).collect();
        slots.sort_unstable();
        slots.dedup();
        Some(slots)
    }

    /// Install `doc`, known to equal the content that was named `epoch`.
    pub(crate) fn restore(&mut self, doc: PenDocument, epoch: DocEpoch) {
        *self = Self {
            doc,
            epoch,
            edits: Vec::new(),
        };
    }

    pub fn into_inner(self) -> PenDocument {
        self.doc
    }
}

impl From<PenDocument> for TrackedDoc {
    fn from(doc: PenDocument) -> Self {
        Self {
            doc,
            epoch: DocEpoch::next(),
            edits: Vec::new(),
        }
    }
}

impl Deref for TrackedDoc {
    type Target = PenDocument;
    fn deref(&self) -> &PenDocument {
        &self.doc
    }
}

impl DerefMut for TrackedDoc {
    fn deref_mut(&mut self) -> &mut PenDocument {
        self.epoch = DocEpoch::next();
        self.edits.clear();
        &mut self.doc
    }
}

impl PartialEq for TrackedDoc {
    fn eq(&self, other: &Self) -> bool {
        self.epoch == other.epoch || self.doc == other.doc
    }
}

impl PartialEq<PenDocument> for TrackedDoc {
    fn eq(&self, other: &PenDocument) -> bool {
        self.doc == *other
    }
}

impl PartialEq<TrackedDoc> for PenDocument {
    fn eq(&self, other: &TrackedDoc) -> bool {
        *self == other.doc
    }
}

impl serde::Serialize for TrackedDoc {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.doc.serialize(serializer)
    }
}

impl jian_ops_schema::image_table::SaveImageOrder for TrackedDoc {
    fn visit_save_image_sources(&self, visit: &mut dyn FnMut(&jian_ops_schema::node::ImageSrc)) {
        self.doc.visit_save_image_sources(visit);
    }
}

#[cfg(test)]
#[path = "tracked_doc_tests.rs"]
mod tests;
