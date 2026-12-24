//! Tests for the atomic `UndoDiscardingRedo` history guard and the
//! surviving-ID-only rollback fallback in `spawn_concurrent`.
//!
//! Wired as a sibling `#[path]` test module of `spawn_concurrent` so the
//! parent module's private helpers resolve via `use super::*`.

use super::*;
use crate::test_support::VecDocSink;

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

/// A `DocSink` whose `state()` mirror stays frozen at the post-batch moment
/// until a `DeleteNode` runs — so the sink mirror claims the batch is still
/// on top even though the live `EditorState` already carries an intervening
/// user edit. `apply` always forwards to the live state.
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
        let is_delete = matches!(cmd, EditorCommand::DeleteNode { .. });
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
        } else if is_delete && applied {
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
fn intervening_edit_with_stale_mirror_makes_undo_refuse_and_fallback_deletes_only_spawned() {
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
    assert_eq!(root_names(sink.live.state()), vec!["Shell".to_string()]);
    assert!(
        has_named_node(sink.live.state().active_children(), "UserCard"),
        "intervening user edit must survive rollback"
    );
    assert!(
        !has_named_node(sink.live.state().active_children(), "SpawnCard"),
        "spawned card must be removed by the fallback delete"
    );
    assert_eq!(
        results[0].node_count, 0,
        "no surviving spawned roots must reset staged count to 0"
    );
    assert!(results[0].inserted_root_ids.is_empty());
    assert_eq!(results[0].error.as_deref(), Some("aborted"));
}

/// When `UndoDiscardingRedo` is refused and NO spawned IDs survive in the
/// fallback, a staged `node_count` must not be retained even if the spawned
/// nodes are already absent (so no `DeleteNode` was needed).
#[test]
fn zero_surviving_spawned_ids_never_retain_staged_count() {
    let mut sink = VecDocSink::new();
    assert!(sink.apply(frame_command("prior", "PriorCard")));

    let mut outcome = staged_outcome_with_count("a", 7);
    outcome.inserted_root_ids = vec!["already-gone".into()];
    report_unrolled_aborted_batch(&mut outcome, &mut sink, &["already-gone".to_string()]);

    assert_eq!(outcome.node_count, 0);
    assert!(outcome.inserted_root_ids.is_empty());
    assert_eq!(outcome.error.as_deref(), Some("aborted"));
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
