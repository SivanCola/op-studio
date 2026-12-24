//! Tests for the atomic `UndoDiscardingRedo` history guard and the
//! refusal of unsafe ID-only rollback fallback in `spawn_concurrent`.
//!
//! Wired as a sibling `#[path]` test module of `spawn_concurrent` so the
//! parent module's private helpers resolve via `use super::*`.

use super::*;
use crate::test_support::VecDocSink;

const ROLLBACK_REJECTED_MSG: &str = "aborted: batch rollback rejected; batch left applied";

fn frame_command(id: &str, name: &str) -> EditorCommand {
    frame_command_under(id, name, op_editor_core::NodeId::NONE)
}

fn frame_command_under(id: &str, name: &str, parent_id: op_editor_core::NodeId) -> EditorCommand {
    let node = serde_json::from_value(serde_json::json!({
        "type": "frame",
        "id": id,
        "name": name,
        "width": 400,
        "height": 120,
        "children": [{"type":"rectangle","id":"inner","width":10,"height":10}]
    }))
    .expect("valid frame");
    EditorCommand::InsertSubtree {
        nodes: vec![node],
        parent_id,
        page_id: None,
    }
}

fn merge_command(key: &str, value: i64) -> EditorCommand {
    let mut state = std::collections::BTreeMap::new();
    state.insert(
        key.to_string(),
        jian_ops_schema::state::StateEntry {
            kind: jian_ops_schema::state::StateType::Primitive(
                jian_ops_schema::state::PrimitiveType::Int,
            ),
            default: Some(serde_json::json!(value)),
            description: None,
            persist: None,
        },
    );
    EditorCommand::MergeAppState { plan_idx: 0, state }
}

fn staged_outcome_with_count(id: &str, node_count: usize) -> SubtaskOutcome {
    SubtaskOutcome {
        id: id.into(),
        node_count,
        error: None,
        inserted_root_ids: Vec::new(),
        headline: None,
        subtask: None,
    }
}

fn root_names(state: &op_editor_core::EditorState) -> Vec<String> {
    state
        .active_children()
        .iter()
        .map(|n| n.base().name.clone().unwrap_or_default())
        .collect()
}

fn has_named_node(nodes: &[jian_ops_schema::node::PenNode], name: &str) -> bool {
    nodes.iter().any(|node| {
        node.base().name.as_deref() == Some(name)
            || has_named_node(node.children().map(Vec::as_slice).unwrap_or(&[]), name)
    })
}

fn contains_command_tree(cmd: &EditorCommand, pred: &impl Fn(&EditorCommand) -> bool) -> bool {
    if pred(cmd) {
        return true;
    }
    match cmd {
        EditorCommand::Batch { commands } => commands
            .iter()
            .any(|inner| contains_command_tree(inner, pred)),
        _ => false,
    }
}

fn no_deletes_applied(sink: &VecDocSink) -> bool {
    !sink
        .applied
        .iter()
        .any(|cmd| contains_command_tree(cmd, &|c| matches!(c, EditorCommand::DeleteNode { .. })))
}

/// A `DocSink` whose `state()` mirror stays frozen at the post-batch moment
/// after the batch commits, while an intervening user edit lands on the live
/// `EditorState`. `apply` always forwards to the live state.
struct StaleMirrorSink {
    live: VecDocSink,
    mirror: op_editor_core::EditorState,
    shell_id: op_editor_core::NodeId,
    abort: AbortFlag,
    freeze_mirror: bool,
    apply_count: usize,
}

impl DocSink for StaleMirrorSink {
    fn state(&self) -> &op_editor_core::EditorState {
        &self.mirror
    }

    fn apply(&mut self, cmd: EditorCommand) -> bool {
        self.apply_count += 1;
        let applied = self.live.apply(cmd);
        if self.apply_count == 1 {
            // Batch just committed: freeze the mirror here, then land an
            // intervening UI edit on the LIVE state and fire abort.
            self.mirror = self.live.state.clone();
            assert!(self.live.state.apply(frame_command_under(
                "user-node",
                "UserCard",
                self.shell_id.clone()
            )));
            self.abort.set();
        } else if applied {
            self.freeze_mirror = false;
        }
        if !self.freeze_mirror {
            self.mirror = self.live.state.clone();
        }
        applied
    }

    fn begin_undo_batch(&mut self) {}
    fn end_undo_batch(&mut self) {}
}

#[test]
fn intervening_edit_with_stale_mirror_never_falls_back_to_partial_deletion() {
    let mut buffer = BufferDocSink::new(op_editor_core::EditorState::new());
    assert!(buffer.apply(frame_command("spawned", "SpawnCard")));

    let mut live = VecDocSink::new();
    assert!(live.apply(frame_command("shell", "Shell")));
    let shell_id = op_editor_core::NodeId::new(live.state().active_children()[0].id_str());

    let abort = AbortFlag::new();
    let initial_mirror = live.state().clone();
    let mut sink = StaleMirrorSink {
        live,
        mirror: initial_mirror,
        shell_id,
        abort: abort.clone(),
        freeze_mirror: true,
        apply_count: 0,
    };

    let results = replay_spawned_buffers(
        vec![(0, buffer, staged_outcome_with_count("a", 4))],
        &mut sink,
        None,
        &abort,
    );

    assert_eq!(results.len(), 1);
    assert!(
        no_deletes_applied(&sink.live),
        "no DeleteNode fallback may run"
    );
    assert!(has_named_node(sink.live.state().active_children(), "Shell"));
    assert!(
        has_named_node(sink.live.state().active_children(), "UserCard"),
        "intervening user edit must survive untouched"
    );
    assert!(
        has_named_node(sink.live.state().active_children(), "SpawnCard"),
        "refused undo must leave batch intact instead of partially deleting it"
    );
    assert_eq!(results[0].node_count, 1);
    assert_eq!(results[0].inserted_root_ids.len(), 1);
    assert_eq!(
        results[0].error.as_deref(),
        Some(ROLLBACK_REJECTED_MSG),
        "must not report a clean abort when batch is left applied"
    );
}

#[test]
fn empty_spawned_ids_with_rejected_rollback_never_report_clean_abort() {
    let mut sink = VecDocSink::new();
    assert!(sink.apply(frame_command("prior", "PriorCard")));

    let mut outcome = staged_outcome_with_count("a", 7);
    outcome.inserted_root_ids = vec!["already-gone".into()];
    report_unrolled_aborted_batch(&mut outcome, Vec::new());

    assert_eq!(outcome.node_count, 0);
    assert!(outcome.inserted_root_ids.is_empty());
    assert_eq!(outcome.error.as_deref(), Some(ROLLBACK_REJECTED_MSG));
    assert_eq!(root_names(sink.state()), vec!["PriorCard".to_string()]);
}

/// A `DocSink` simulating a mirrored sink (`RemoteDocSink` / `WebDesignDocSink`)
/// whose pre-apply mirror LAGS a user insertion that already committed on the
/// live `EditorState` under the same parent. Once `apply` runs, the mirror is
/// refreshed from the live ack on every command (like production sinks).
struct LaggingPreApplyMirrorSink {
    live: VecDocSink,
    mirror: op_editor_core::EditorState,
    abort: AbortFlag,
    calls: usize,
}

impl DocSink for LaggingPreApplyMirrorSink {
    fn state(&self) -> &op_editor_core::EditorState {
        &self.mirror
    }

    fn apply(&mut self, cmd: EditorCommand) -> bool {
        self.calls += 1;
        let applied = self.live.apply(cmd);
        if self.calls == 1 {
            assert!(applied, "batch must apply on live editor");
            // Refresh mirror from post-batch ack, then abort right away.
            self.mirror = self.live.state.clone();
            self.abort.set();
        } else {
            self.mirror = self.live.state.clone();
        }
        applied
    }

    fn begin_undo_batch(&mut self) {}
    fn end_undo_batch(&mut self) {}
}

#[test]
fn stale_pre_apply_mirror_user_insertion_survives_clean_abort() {
    let mut live = VecDocSink::new();
    assert!(live.apply(frame_command("shell", "Shell")));
    let shell_id = op_editor_core::NodeId::new(live.state().active_children()[0].id_str());

    // Mirror snapshot BEFORE the user's pre-batch insertion lands on live state.
    let stale_mirror = live.state().clone();

    // User inserts a node under the SAME parent directly on the live editor
    // before the mirrored sink's `apply(Batch)` reaches the UI thread.
    assert!(live.apply(frame_command_under(
        "user-pre",
        "UserPreNode",
        shell_id.clone()
    )));
    let pre_batch_past_len = live.state().history.past.len();

    // Batch inserts `SpawnCard` under `shell_id` and merges app state.
    let mut buffer = BufferDocSink::new(stale_mirror.clone());
    assert!(buffer.apply(merge_command("preStateKey", 1)));
    assert!(buffer.apply(frame_command_under(
        "spawned",
        "SpawnCard",
        shell_id.clone()
    )));

    let abort = AbortFlag::new();
    let mut sink = LaggingPreApplyMirrorSink {
        live,
        mirror: stale_mirror,
        abort: abort.clone(),
        calls: 0,
    };

    let results = replay_spawned_buffers(
        vec![(0, buffer, staged_outcome_with_count("a", 3))],
        &mut sink,
        None,
        &abort,
    );

    assert_eq!(results.len(), 1);
    let live_state = sink.live.state();
    assert!(no_deletes_applied(&sink.live));
    assert!(
        has_named_node(live_state.active_children(), "Shell")
            && has_named_node(live_state.active_children(), "UserPreNode"),
        "user pre-batch insertion must be preserved by clean abort: {:?}",
        root_names(live_state)
    );
    assert!(
        !has_named_node(live_state.active_children(), "SpawnCard"),
        "batch subtree must be rolled back cleanly"
    );
    assert!(
        !live_state
            .doc
            .state
            .as_ref()
            .is_some_and(|m| m.contains_key("preStateKey")),
        "MergeAppState from batch must be rolled back"
    );
    assert!(
        !live_state.app_state_owner.contains_key("preStateKey"),
        "app_state_owner must roll back with the pre-batch snapshot"
    );
    assert_eq!(
        live_state.history.past.len(),
        pre_batch_past_len,
        "abort must pop exactly the batch's own undo entry"
    );
    assert_eq!(results[0].node_count, 0);
    assert!(results[0].inserted_root_ids.is_empty());
    assert_eq!(results[0].error.as_deref(), Some("aborted"));
}

/// Sink where the user already undid the batch on the live editor and then
/// inserted an unrelated node whose id REUSES the batch's spawned root id
/// before the abort rollback command is processed.
struct UndoThenIdReuseSink {
    live: VecDocSink,
    batch_root_id: String,
    abort: AbortFlag,
    calls: usize,
    saw_delete: bool,
}

impl DocSink for UndoThenIdReuseSink {
    fn state(&self) -> &op_editor_core::EditorState {
        self.live.state()
    }

    fn apply(&mut self, cmd: EditorCommand) -> bool {
        self.calls += 1;
        if cmd_may_delete(&cmd) {
            self.saw_delete = true;
        }
        if self.calls == 1 {
            let applied = self.live.apply(cmd);
            self.batch_root_id = self.live.state().active_children()[0].id_str().to_string();
            self.abort.set();
            return applied;
        }
        // User pressed Cmd+Z (batch undone; `past` back to empty), then drew a
        // replacement card which reuses the freed root id (ABA).
        if self.calls > 2 {
            return false;
        }
        assert!(self.live.state.apply(EditorCommand::Undo));
        assert!(self.live.apply(frame_command("reused", "UserReplacement")));
        let last = self.live.state().active_children().len() - 1;
        self.live.state.active_children_mut()[last].base_mut().id = self.batch_root_id.clone();
        // Forward the guarded UndoDiscardingRedo to the live editor: its token
        // guard must refuse.
        self.live.apply(cmd)
    }

    fn begin_undo_batch(&mut self) {}
    fn end_undo_batch(&mut self) {}
}

fn cmd_may_delete(cmd: &EditorCommand) -> bool {
    matches!(cmd, EditorCommand::DeleteNode { .. })
}

#[test]
fn user_undo_then_id_reuse_aba_replacement_is_never_deleted() {
    let mut buffer = BufferDocSink::new(op_editor_core::EditorState::new());
    assert!(buffer.apply(frame_command("spawned", "SpawnCard")));

    let abort = AbortFlag::new();
    let mut sink = UndoThenIdReuseSink {
        live: VecDocSink::new(),
        batch_root_id: String::new(),
        abort: abort.clone(),
        calls: 0,
        saw_delete: false,
    };

    let results = replay_spawned_buffers(
        vec![(0, buffer, staged_outcome_with_count("a", 1))],
        &mut sink,
        None,
        &abort,
    );

    let batch_root_id = sink.batch_root_id.clone();
    assert!(!batch_root_id.is_empty());
    assert!(!sink.saw_delete, "no ID-based DeleteNode fallback may run");
    assert_eq!(
        root_names(sink.live.state()),
        vec!["UserReplacement".to_string()]
    );
    assert_eq!(
        sink.live.state().active_children()[0].id_str(),
        batch_root_id.as_str(),
        "user replacement node with reused id must keep its id"
    );
    assert_eq!(results.len(), 1);
    assert_ne!(results[0].error.as_deref(), Some("aborted"));
    assert_eq!(results[0].error.as_deref(), Some(ROLLBACK_REJECTED_MSG));
}

/// Sink that lands an intervening user edit ON TOP of the committed batch
/// (`MergeAppState` + `InsertSubtree`) before abort rollback runs, with a
/// normal (non-stale) mirror that reflects live state after every apply.
struct InterveningEditOnTopSink {
    live: VecDocSink,
    abort: AbortFlag,
    calls: usize,
    saw_delete: bool,
}

impl DocSink for InterveningEditOnTopSink {
    fn state(&self) -> &op_editor_core::EditorState {
        self.live.state()
    }

    fn apply(&mut self, cmd: EditorCommand) -> bool {
        self.calls += 1;
        if cmd_may_delete(&cmd) {
            self.saw_delete = true;
        }
        if self.calls == 1 {
            let applied = self.live.apply(cmd);
            self.abort.set();
            return applied;
        }
        // After `committed_token` was read off the post-batch sink state and
        // right before the rollback command executes on the live editor, an
        // intervening user edit lands on top of the batch's undo entry.
        assert!(self
            .live
            .state
            .apply(frame_command("user-top", "UserIntervening")));
        self.live.apply(cmd)
    }

    fn begin_undo_batch(&mut self) {}
    fn end_undo_batch(&mut self) {}
}

#[test]
fn intervening_edit_on_top_of_merge_batch_keeps_user_edit_and_reports_refusal() {
    let mut buffer = BufferDocSink::new(op_editor_core::EditorState::new());
    assert!(buffer.apply(merge_command("topStateKey", 9)));
    assert!(buffer.apply(frame_command("spawned", "SpawnCard")));

    let abort = AbortFlag::new();
    let mut sink = InterveningEditOnTopSink {
        live: VecDocSink::new(),
        abort: abort.clone(),
        calls: 0,
        saw_delete: false,
    };

    let results = replay_spawned_buffers(
        vec![(0, buffer, staged_outcome_with_count("a", 5))],
        &mut sink,
        None,
        &abort,
    );

    assert!(!sink.saw_delete, "no partial root deletion may run");
    assert!(has_named_node(
        sink.live.state().active_children(),
        "UserIntervening"
    ));
    assert!(has_named_node(
        sink.live.state().active_children(),
        "SpawnCard"
    ));
    assert!(
        sink.live
            .state()
            .doc
            .state
            .as_ref()
            .is_some_and(|m| m.contains_key("topStateKey")),
        "batch MergeAppState must not be torn away while its undo was refused"
    );
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].node_count, 1);
    assert_eq!(results[0].inserted_root_ids.len(), 1);
    let spawned_node = op_editor_core::walkers::find_node(
        sink.live.state().active_children(),
        &op_editor_core::NodeId::new(results[0].inserted_root_ids[0].clone()),
    );
    assert_eq!(
        spawned_node.and_then(|n| n.base().name.as_deref()),
        Some("SpawnCard")
    );
    assert_eq!(results[0].error.as_deref(), Some(ROLLBACK_REJECTED_MSG));
}

#[test]
fn guarded_undo_discarding_redo_preserves_prior_redo_and_refuses_intervening() {
    let mut state = op_editor_core::EditorState::new();
    assert!(state.apply(frame_command("a", "A")));
    assert!(state.apply(frame_command("b", "B")));
    assert!(state.apply(frame_command("c", "C")));
    assert!(state.apply(EditorCommand::Undo));
    assert!(state.history.can_redo());
    // past = [S0, S_A], future = [S_ABC] (redo restores [A, B, C]), doc = [A, B].
    let token = state.undo_history_token();

    assert!(state.apply(EditorCommand::UndoDiscardingRedo {
        expected: Some(token)
    }));
    assert_eq!(root_names(&state), vec!["A".to_string()]);
    assert!(
        state.history.can_redo(),
        "pre-existing redo must stay intact"
    );
    assert_eq!(state.history.future.len(), 1);
    assert!(state.apply(EditorCommand::Redo));
    let mut after_redo = root_names(&state);
    after_redo.sort();
    assert_eq!(
        after_redo,
        vec!["A".to_string(), "B".to_string(), "C".to_string()]
    );
}

#[test]
fn non_dirty_applied_batch_on_abort_never_pops_prior_user_undo_entry() {
    let mut sink = VecDocSink::new();
    assert!(sink.apply(frame_command("prior", "PriorCard")));
    assert_eq!(sink.state().history.past.len(), 1);

    let mut buffer = BufferDocSink::new(sink.state().clone());
    assert!(buffer.apply(EditorCommand::ClearSelection));
    let abort = AbortFlag::new();

    // Custom sink that applies the non-dirty batch and aborts afterwards.
    struct NonDirtyAbortSink {
        inner: VecDocSink,
        abort: AbortFlag,
        calls: usize,
    }
    impl DocSink for NonDirtyAbortSink {
        fn state(&self) -> &op_editor_core::EditorState {
            self.inner.state()
        }
        fn apply(&mut self, cmd: EditorCommand) -> bool {
            self.calls += 1;
            let applied = self.inner.apply(cmd);
            if self.calls == 1 {
                self.abort.set();
            }
            applied
        }
        fn begin_undo_batch(&mut self) {}
        fn end_undo_batch(&mut self) {}
    }

    let mut wrapped = NonDirtyAbortSink {
        inner: sink,
        abort: abort.clone(),
        calls: 0,
    };
    let results = replay_spawned_buffers(
        vec![(0, buffer, staged_outcome_with_count("a", 0))],
        &mut wrapped,
        None,
        &abort,
    );

    assert_eq!(results[0].error.as_deref(), Some("aborted"));
    assert_eq!(results[0].node_count, 0);
    assert_eq!(
        root_names(wrapped.inner.state()),
        vec!["PriorCard".to_string()]
    );
    assert_eq!(
        wrapped.inner.state().history.past.len(),
        1,
        "unrelated prior undo entry must remain on the undo stack"
    );
}
