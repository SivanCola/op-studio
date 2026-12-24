//! Undo / redo stacks for the editor.
//!
//! Models `openpencil-shell-core::document`'s `History` +
//! `DocumentSnapshot` pair, retargeted onto the canonical document
//! model: a snapshot is a deep copy of the editable subset —
//! `PenDocument` (which now carries the node tree, pages, variables
//! and themes) plus the selection and active-page index.
//!
//! In shell-core the snapshot had a separate `var_table` field because
//! variables lived outside the node model; here they are part of
//! `PenDocument`, so cloning the document captures them automatically
//! (spec §5.2 — single canonical document model, no second table).
//!
//! Mutators push onto `past` BEFORE a transactional edit; this task is
//! types-only (Task 4.5 ports the mutator `impl`s).

use crate::history_snapshot::{SharedComponents, SharedDoc};
use crate::node_id::NodeId;
use crate::selection::SelectionState;
use crate::state::EditorState;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

/// Document-dependent comparison state. Camera and other view-only state stay
/// outside history; picking a direction must be undoable as a usable comparison.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct WorkspaceDirectionsSnapshot {
    run_epoch: u64,
    count: u8,
    variants: Arc<Vec<crate::WorkspaceVariant>>,
}

/// Largest number of undo entries kept. Past this the oldest entry is
/// dropped (`VecDeque::pop_front`) — matches shell-core's cap.
pub const HISTORY_CAP: usize = 100;

/// Snapshot of the editor state covered by undo / redo.
///
/// Holds a **structurally-shared** view of the canonical document
/// ([`SharedDoc`] — top-level nodes shared by `Arc` across adjacent
/// snapshots) and the component prototypes ([`SharedComponents`]) plus
/// the transient registries whose behavior depends on document edits.
/// A variable-table edit can therefore be undone the same way a node
/// edit can, and component promotion stays in sync with the persisted
/// `reusable` flag. See [`crate::history_snapshot`] for the sharing +
/// copy-on-write rules; snapshots materialize back to an owned
/// `PenDocument` on every restore.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorSnapshot {
    /// The canonical document at snapshot time, shared at top-level-node
    /// granularity.
    pub doc: SharedDoc,
    /// Selection at snapshot time.
    pub selection: SelectionState,
    /// Active page index at snapshot time.
    pub active_page_index: usize,
    /// Return to a page's drawing camera after undoing a CAD sample.
    /// Same-page edits must never undo a user's intervening pan or zoom.
    pub cad_viewport: Option<crate::Viewport>,
    pub page_groups: Vec<crate::page_groups::PageGroup>,
    pub preserved_page_groups: Option<serde_json::Value>,
    /// Runtime component registry mirrored from reusable document nodes
    /// and explicit component commands, shared by `Arc` per prototype.
    pub components: SharedComponents,
    /// `MergeAppState` ownership map (`key → owning plan_idx`) at
    /// snapshot time. Must travel with the snapshot: doc.state is
    /// restored on undo / batch rollback, so ownership left behind
    /// would mark keys as generation-owned that the restored document
    /// no longer carries — later merges would be silently skipped or
    /// mis-resolved against a stale owner.
    pub app_state_owner: std::collections::BTreeMap<String, usize>,
    /// Primary fill-variable cache at snapshot time. The cache is
    /// document-derived but must round-trip with undo when an edit changes
    /// which authored fill occupies index 0.
    pub fill_refs: HashMap<NodeId, String>,
    /// Stroke-variable companion to [`Self::fill_refs`]. Keeping both caches
    /// together prevents a history restore from producing asymmetric token
    /// resolution state.
    pub stroke_refs: HashMap<NodeId, String>,
    /// Whether the current document must keep its authored coordinates instead
    /// of running flex layout. Layout mutations can clear this document-level
    /// latch, so undo / redo must restore it alongside the document snapshot.
    pub preserve_authored_geometry: bool,
    pub(crate) workspace_directions: Option<WorkspaceDirectionsSnapshot>,
    /// Document revision at snapshot time. Restoring it lets undo back
    /// to a saved snapshot clear the dirty marker naturally.
    pub revision: u64,
}

/// Editor undo / redo stacks. `VecDeque` so the over-cap eviction is an
/// O(1) `pop_front` rather than an O(n) `Vec::remove(0)`.
#[derive(Debug, Clone, Default)]
pub struct History {
    pub past: VecDeque<EditorSnapshot>,
    pub future: VecDeque<EditorSnapshot>,
}

/// Tamper-proof token naming a specific position on an [`EditorState`]'s
/// undo stack. Captured via [`EditorState::undo_history_token`] and checked
/// atomically by `EditorCommand::UndoDiscardingRedo` right before undoing.
///
/// Every component is monotonic (never rolled back by `undo` / `restore` /
/// batch rollback), so an intervening edit+undo or same-label edit cannot
/// forge a match (ABA-safe):
/// - `document_generation` bumps on every `replace_document*` (open / revert / sync).
/// - `push_count` counts every `history_push_past` call and never decreases.
/// - `revision_counter` is the monotonic allocator behind `revision` (unlike
///   `revision` itself, `restore` never rewrites it).
/// - `past_len` catches the batch entry itself already having been undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UndoHistoryToken {
    document_generation: u64,
    push_count: u64,
    revision_counter: u64,
    past_len: usize,
}

impl UndoHistoryToken {
    /// Monotonic count of snapshots pushed onto `history.past` at capture time.
    pub fn push_count(&self) -> u64 {
        self.push_count
    }

    /// True when `self` is the token immediately produced by popping
    /// `committed`'s undo entry via [`EditorState::undo_discarding_redo`]:
    /// exactly one fewer `history.past` entry, with the document generation
    /// and all monotonic counters unchanged (`restore` rewrites `revision`,
    /// never `revision_counter`). Catches sinks that report `true` for the
    /// undo command without actually popping history.
    pub fn is_undo_pop_of(self, committed: UndoHistoryToken) -> bool {
        self.past_len.checked_add(1) == Some(committed.past_len)
            && self.push_count == committed.push_count
            && self.revision_counter == committed.revision_counter
            && self.document_generation == committed.document_generation
    }
}

impl History {
    /// An empty history — no undo, no redo.
    pub fn new() -> Self {
        Self::default()
    }

    /// True when there is at least one undo entry.
    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    /// True when there is at least one redo entry.
    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

impl EditorState {
    /// Group a synchronous document operation into one undo step. Individual
    /// validated writes retain their normal behavior; only intermediate history
    /// entries are collapsed and revision-only writes gain a recovery snapshot.
    /// The closure must not call undo/redo or reset the
    /// document. A no-op preserves both history stacks, including existing redo.
    pub fn with_history_group<T>(&mut self, operation: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.snapshot_for_history();
        let history = self.history.clone();
        let result = operation(self);
        if self.revision != before.revision {
            // Restore the old stacks before pushing the group so reaching the
            // cap inside a large operation cannot evict unrelated past entries.
            self.history = history;
            self.history_push_past(before);
        }
        result
    }

    /// Snapshot the editor's undoable state without pushing it.
    ///
    /// The snapshot covers the document, selection, active page, component
    /// registry, and transient variable-reference caches. View-only UI state
    /// such as collapsed layers is intentionally excluded.
    pub fn snapshot_for_history(&self) -> EditorSnapshot {
        // After an undo, the redo back is the state we came from and therefore
        // the closest sharing anchor. Normal forward editing falls through to
        // the previous undo entry.
        let anchor = self
            .history
            .future
            .back()
            .or_else(|| self.history.past.back());
        self.snapshot_for_history_with_anchor(anchor)
    }

    /// [`snapshot_for_history`](Self::snapshot_for_history) with an explicit
    /// adjacent snapshot whose unchanged top-level subtrees may be shared.
    pub fn snapshot_for_history_with_anchor(
        &self,
        anchor: Option<&EditorSnapshot>,
    ) -> EditorSnapshot {
        EditorSnapshot {
            doc: SharedDoc::capture_live(&self.doc, anchor.map(|snapshot| &snapshot.doc)),
            selection: self.selection.clone(),
            active_page_index: self.ui.active_page_index,
            cad_viewport: self.cad.as_ref().map(|_| self.viewport),
            page_groups: self.page_groups.clone(),
            preserved_page_groups: self.preserved_page_groups.clone(),
            components: SharedComponents::capture(
                &self.components,
                anchor.map(|snapshot| &snapshot.components),
            ),
            app_state_owner: self.app_state_owner.clone(),
            fill_refs: self.ui.variables.fill_refs.clone(),
            stroke_refs: self.ui.variables.stroke_refs.clone(),
            preserve_authored_geometry: self.editor_ui.preserve_authored_geometry,
            workspace_directions: self.capture_workspace_directions(anchor),
            revision: self.revision,
        }
    }

    /// Push a snapshot onto the undo stack, clear redo, and enforce the cap.
    pub fn history_push_past(&mut self, snapshot: EditorSnapshot) {
        self.history_push_count = self.history_push_count.saturating_add(1);
        self.history.past.push_back(snapshot);
        if self.history.past.len() > HISTORY_CAP {
            self.history.past.pop_front();
        }
        self.history.future.clear();
        self.mark_document_changed();
    }

    /// The undo or redo entry captured at document revision `revision`.
    pub fn history_snapshot_at(&self, revision: u64) -> Option<&EditorSnapshot> {
        let History { past, future } = &self.history;
        past.iter()
            .rev()
            .chain(future.iter().rev())
            .find(|snapshot| snapshot.revision == revision)
    }

    /// Push the current state before a transactional edit.
    pub fn commit_history(&mut self) {
        let snapshot = self.snapshot_for_history();
        self.history_push_past(snapshot);
    }

    /// Materialize and restore all undoable editor state from a snapshot.
    pub(crate) fn restore(&mut self, snapshot: EditorSnapshot) {
        let changed_page = self.ui.active_page_index != snapshot.active_page_index;
        if let Some(cad) = &mut self.cad {
            cad.cancel();
        }
        let epoch = snapshot.doc.epoch();
        self.doc.restore(snapshot.doc.materialize(), epoch);
        self.page_groups = snapshot.page_groups;
        self.preserved_page_groups = snapshot.preserved_page_groups;
        self.page_nav.dialog = None;
        self.page_nav.drag = None;
        self.selection = snapshot.selection;
        self.ui.active_page_index = snapshot.active_page_index;
        if changed_page {
            self.cad = None;
            if let Some(camera) = snapshot.cad_viewport {
                self.viewport = camera;
                self.cad_open_part();
            }
        } else if let Some(mut cad) = self.cad.take() {
            cad.restore_layer(self);
            self.cad = Some(cad);
        }
        self.components = snapshot.components.materialize();
        self.app_state_owner = snapshot.app_state_owner;
        self.ui.variables.fill_refs = snapshot.fill_refs;
        self.ui.variables.stroke_refs = snapshot.stroke_refs;
        self.editor_ui.preserve_authored_geometry = snapshot.preserve_authored_geometry;
        self.restore_workspace_directions(snapshot.workspace_directions);
        self.revision = snapshot.revision;
        self.last_apply_pushed_history = false;
        self.sync_dirty_flag();
    }

    fn capture_workspace_directions(
        &self,
        anchor: Option<&EditorSnapshot>,
    ) -> Option<WorkspaceDirectionsSnapshot> {
        let workspace = &self.editor_ui.workspace;
        if !workspace.active {
            return None;
        }
        let variants = anchor
            .and_then(|snapshot| snapshot.workspace_directions.as_ref())
            .filter(|snapshot| snapshot.variants.as_ref() == &workspace.variants)
            .map(|snapshot| Arc::clone(&snapshot.variants))
            .unwrap_or_else(|| Arc::new(workspace.variants.clone()));
        Some(WorkspaceDirectionsSnapshot {
            run_epoch: workspace.run_epoch,
            count: workspace.variant_count,
            variants,
        })
    }

    fn restore_workspace_directions(&mut self, snapshot: Option<WorkspaceDirectionsSnapshot>) {
        let Some(snapshot) = snapshot else { return };
        let workspace = &mut self.editor_ui.workspace;
        // History from another run must never bring its old chooser into a new
        // generation. Professional/reading mode transitions remain view state.
        if !workspace.active || workspace.run_epoch != snapshot.run_epoch {
            return;
        }
        if workspace.variant_count == snapshot.count
            && &workspace.variants == snapshot.variants.as_ref()
        {
            return;
        }
        workspace.variant_count = snapshot.count;
        workspace.variants = snapshot.variants.as_ref().clone();
        workspace.view = if workspace.variants.is_empty() {
            crate::WorkspaceView::default_for(workspace.family)
        } else {
            crate::WorkspaceView::AllBoards
        };
        workspace.selected = 0;
        workspace.fitted_board_count = 0;
        workspace.fitted_bounds = None;
    }

    /// Undo the last change. Returns false when the undo stack is empty.
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.history.past.pop_back() else {
            return false;
        };
        let current = self.snapshot_for_history_with_anchor(Some(&previous));
        self.history.future.push_back(current);
        self.restore(previous);
        true
    }

    /// Capture the current undo-stack position for a guarded
    /// [`Self::undo_discarding_redo`].
    pub fn undo_history_token(&self) -> UndoHistoryToken {
        UndoHistoryToken {
            document_generation: self.document_generation,
            push_count: self.history_push_count,
            revision_counter: self.revision_counter,
            past_len: self.history.past.len(),
        }
    }

    /// Undo the last change WITHOUT pushing the current state onto the redo
    /// stack. Used to discard an in-flight batch that was cancelled right
    /// after apply so `Redo` cannot resurrect canceled work. When `expected`
    /// is `Some`, verifies it against the live state atomically immediately
    /// before popping; returns false (leaving history and document untouched)
    /// when it mismatches or the undo stack is empty.
    pub fn undo_discarding_redo(&mut self, expected: Option<UndoHistoryToken>) -> bool {
        if let Some(expected) = expected {
            if self.undo_history_token() != expected {
                return false;
            }
        }
        let Some(previous) = self.history.past.pop_back() else {
            return false;
        };
        self.restore(previous);
        true
    }

    /// Redo the last undone change. Returns false when redo is empty.
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.history.future.pop_back() else {
            return false;
        };
        let current = self.snapshot_for_history_with_anchor(Some(&next));
        self.history.past.push_back(current);
        self.restore(next);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_history_has_no_undo_or_redo() {
        let h = History::new();
        assert!(!h.can_undo());
        assert!(!h.can_redo());
    }

    #[test]
    fn undo_discarding_redo_reverts_last_edit_without_leaving_redo() {
        let mut state = EditorState::new();
        assert!(!state.apply(crate::EditorCommand::UndoDiscardingRedo { expected: None }));

        let node = serde_json::from_value(serde_json::json!({
            "type": "frame",
            "id": "discardable",
            "name": "Discardable",
            "width": 100,
            "height": 100
        }))
        .expect("valid frame");
        assert!(state.apply(crate::EditorCommand::InsertSubtree {
            nodes: vec![node],
            parent_id: NodeId::NONE,
            page_id: None,
        }));
        assert_eq!(state.active_children().len(), 1);
        assert!(state.history.can_undo());

        let token = state.undo_history_token();
        assert!(state.apply(crate::EditorCommand::UndoDiscardingRedo {
            expected: Some(token)
        }));
        assert!(state.active_children().is_empty());
        assert!(!state.history.can_undo());
        assert!(!state.history.can_redo());
        assert!(!state.apply(crate::EditorCommand::Redo));
        assert!(state.active_children().is_empty());

        // Must be rejected inside an atomic Batch like plain Undo/Redo.
        assert!(!state.apply(crate::EditorCommand::Batch {
            commands: vec![crate::EditorCommand::UndoDiscardingRedo { expected: None }],
        }));
    }

    fn insert_frame(state: &mut EditorState, id: &str) -> bool {
        let node = serde_json::from_value(serde_json::json!({
            "type": "frame",
            "id": id,
            "name": id,
            "width": 100,
            "height": 100
        }))
        .expect("valid frame");
        state.apply(crate::EditorCommand::InsertSubtree {
            nodes: vec![node],
            parent_id: NodeId::NONE,
            page_id: None,
        })
    }

    #[test]
    fn guarded_undo_discarding_redo_succeeds_when_top_matches() {
        let mut state = EditorState::new();
        assert!(insert_frame(&mut state, "user-earlier"));
        let token_before_batch = state.undo_history_token();
        assert!(insert_frame(&mut state, "batch"));
        let token_after_batch = state.undo_history_token();

        assert_ne!(token_before_batch, token_after_batch);
        assert!(state.apply(crate::EditorCommand::UndoDiscardingRedo {
            expected: Some(token_after_batch)
        }));
        let names: Vec<String> = state
            .active_children()
            .iter()
            .map(|n| crate::PenNodeExt::base(n).name.clone().unwrap_or_default())
            .collect();
        assert_eq!(names, vec!["user-earlier".to_string()]);
    }

    #[test]
    fn undo_history_token_is_undo_pop_of_tracks_exact_undo_pop() {
        let mut state = EditorState::new();
        assert!(insert_frame(&mut state, "earlier"));
        assert!(insert_frame(&mut state, "batch"));
        let pre_token = state.undo_history_token();
        assert!(state.apply(crate::EditorCommand::Batch {
            commands: vec![crate::EditorCommand::InsertSubtree {
                nodes: vec![serde_json::from_value(serde_json::json!({
                    "type": "rectangle",
                    "id": "in-batch",
                    "width": 10,
                    "height": 10
                }))
                .expect("valid rect")],
                parent_id: NodeId::NONE,
                page_id: None,
            }],
        }));
        let committed = state.undo_history_token();
        assert_ne!(committed.push_count(), pre_token.push_count());
        assert!(!state.undo_history_token().is_undo_pop_of(committed));

        assert!(state.undo_discarding_redo(Some(committed)));
        assert!(state.undo_history_token().is_undo_pop_of(committed));
    }

    #[test]
    fn history_restore_paths_clear_last_apply_pushed_history() {
        let mut state = EditorState::new();
        assert!(insert_frame(&mut state, "first"));
        assert!(state.last_apply_pushed_history());

        // Direct restore (used by undo / redo / batch rollback).
        let snapshot = state.snapshot_for_history();
        state.restore(snapshot);
        assert!(!state.last_apply_pushed_history());

        assert!(insert_frame(&mut state, "second"));
        assert!(state.last_apply_pushed_history());
        assert!(state.undo());
        assert!(!state.last_apply_pushed_history());

        assert!(state.redo());
        assert!(!state.last_apply_pushed_history());

        assert!(state.undo_discarding_redo(None));
        assert!(!state.last_apply_pushed_history());
    }
}
