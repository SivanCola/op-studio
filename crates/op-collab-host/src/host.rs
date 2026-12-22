//! The host surface the collaboration runtime drives, plus a headless
//! implementation for daemons and tests.
//!
//! The runtime reaches the editor through
//! [`CollaborationEditorHost`](op_editor_host_core::collab::CollaborationEditorHost)
//! plus two host-owned concerns: the paint-snapshot dirty flag and the
//! collaboration id-allocation policy. Keeping them behind a trait lets the
//! runtime stay free of any concrete host type — the GUI host implements it
//! over its paint caches, [`HeadlessCollabHost`] over a bare `EditorState`.

use std::sync::Arc;

use op_editor_core::{
    next_sequential_counter, DocumentIdAllocator, DocumentInstallError, DocumentInstallReport,
    EditOrigin, EditorState, IdAllocError, PeerNamespace, PenDocument,
};
use op_editor_host_core::collab::CollaborationEditorHost;

/// First id a standalone (non-collaborating) host hands out, matching the GUI
/// host's `next_node_id` seed.
const FIRST_STANDALONE_NODE_ID: u64 = 100;

/// Wakes whichever event loop drives the runtime, from any thread.
///
/// The runtime never learns what that loop is; the embedding host installs a
/// notifier through [`CollabRuntime::set_wake_notifier`](crate::CollabRuntime::set_wake_notifier).
pub type CollabWakeNotifier = Arc<dyn Fn() + Send + Sync>;

pub trait CollabHost: CollaborationEditorHost {
    /// Mark the paint snapshot stale after a mutation through
    /// `editor_state_mut()`.
    fn mark_editor_state_dirty(&mut self);

    /// Switch creation paths to the owner-assigned namespace.
    fn enable_collaboration_ids(&mut self, namespace: PeerNamespace) -> Result<(), IdAllocError>;

    /// Return to the standalone sequential allocation policy.
    fn disable_collaboration_ids(&mut self);
}

/// Editor host with no rendering, input, or platform surface.
///
/// Everything the runtime needs and nothing else: the canonical editor state,
/// the collaboration id-allocation slot, and a dirty bit standing in for the
/// GUI host's paint-cache invalidation.
pub struct HeadlessCollabHost {
    editor_state: EditorState,
    collab_id_allocator: Option<DocumentIdAllocator>,
    next_node_id: u64,
    dirty: bool,
}

impl HeadlessCollabHost {
    /// Open on the same single-empty-Frame starter document a fresh GUI host
    /// shows, so document-shaped assertions match across hosts.
    pub fn new() -> Self {
        Self {
            editor_state: EditorState::starter(),
            collab_id_allocator: None,
            next_node_id: FIRST_STANDALONE_NODE_ID,
            dirty: false,
        }
    }

    /// Adopt an already-built editor state (daemon documents, test fixtures).
    pub fn with_editor_state(editor_state: EditorState) -> Self {
        Self {
            editor_state,
            collab_id_allocator: None,
            next_node_id: FIRST_STANDALONE_NODE_ID,
            dirty: false,
        }
    }

    pub fn editor_state(&self) -> &EditorState {
        &self.editor_state
    }

    pub fn editor_state_mut(&mut self) -> &mut EditorState {
        &mut self.editor_state
    }

    /// Whether a runtime mutation has landed since the flag was last taken.
    pub const fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Read and clear the dirty flag — the headless analogue of a repaint.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    /// Next id the namespaced allocator would hand out, when collaborating.
    pub fn collaboration_id_next_counter(&self) -> Option<u64> {
        self.collab_id_allocator
            .as_ref()
            .map(DocumentIdAllocator::next_counter)
    }

    /// Next id the standalone sequential policy would hand out.
    pub const fn next_node_id(&self) -> u64 {
        self.next_node_id
    }
}

impl Default for HeadlessCollabHost {
    fn default() -> Self {
        Self::new()
    }
}

impl CollaborationEditorHost for HeadlessCollabHost {
    fn editor_state(&self) -> &EditorState {
        &self.editor_state
    }

    fn editor_state_mut(&mut self) -> &mut EditorState {
        &mut self.editor_state
    }

    fn install_collaboration_document(
        &mut self,
        document: PenDocument,
        origin: EditOrigin,
    ) -> Result<DocumentInstallReport, DocumentInstallError> {
        CollaborationEditorHost::install_collaboration_document(
            &mut self.editor_state,
            document,
            origin,
        )
    }
}

impl CollabHost for HeadlessCollabHost {
    fn mark_editor_state_dirty(&mut self) {
        self.dirty = true;
    }

    fn enable_collaboration_ids(&mut self, namespace: PeerNamespace) -> Result<(), IdAllocError> {
        self.collab_id_allocator = Some(self.editor_state.enable_session_ids(namespace)?);
        Ok(())
    }

    fn disable_collaboration_ids(&mut self) {
        self.collab_id_allocator = None;
        self.editor_state.disable_session_ids();
        if let Ok(next) = next_sequential_counter(&self.editor_state.doc) {
            self.next_node_id = self.next_node_id.max(next);
        }
    }
}
