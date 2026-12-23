//! Tests for `run_spawned_agents_concurrent` (Track-1 Step 5).
//!
//! Proves the loop's `spawn_agents` runs REAL sub-agent generation — N
//! distinct LLM calls, N subtrees inserted — and that concurrency is
//! genuinely overlapping AND bounded by the reused `clamp_concurrency` cap.
//!
//! Wired as a child `#[path] mod tests` of `spawn_concurrent`, so
//! `use super::*` resolves to that module.

use super::*;
use crate::test_support::{CountingLlm, ScriptResponse, ScriptedLlm, VecDocSink};
use futures::executor::block_on;
use op_editor_core::{EditorCommand, PenNodeExt};

fn for_each_insert<'a>(
    commands: &'a [EditorCommand],
    visit: &mut impl FnMut(&'a [jian_ops_schema::node::PenNode]),
) {
    for cmd in commands {
        match cmd {
            EditorCommand::InsertSubtree { nodes, .. } => visit(nodes),
            EditorCommand::Batch { commands } => for_each_insert(commands, visit),
            _ => {}
        }
    }
}

/// A default `DesignRequest`; `concurrency` is irrelevant here (the spawn
/// path takes concurrency as an explicit arg) but the struct is required.
fn make_req() -> crate::types::DesignRequest {
    crate::types::DesignRequest {
        prompt: "test".into(),
        model: None,
        provider: None,
        design_md: None,
        concurrency: 1,
        continuation_context: None,
        append_context: None,
        validation_enabled: true,
        visual_ref_enabled: false,
        pinned_style_guide: None,
        reference_skeleton: None,
    }
}

/// One node-script response per agent — a distinct root `name` so each
/// subtree is independently identifiable after insertion. Script-gen is the
/// default subagent generation protocol (a JS program calling the bound
/// `I(parent, obj)` recorder), and the batch_design executor reassigns fresh
/// ids to every inserted node regardless of what's authored here, so `name`
/// (not `id`) is the distinguishing field callers must key off of.
fn node_json(id: &str) -> String {
    format!(
        r#"I(null, {{"type":"frame","name":"Sec-{id}","x":0,"y":0,"width":400,"height":120,"children":[{{"type":"text","content":"Hi","fontSize":18}}]}});"#
    )
}

fn spec(id: &str) -> SpawnAgentSpec {
    SpawnAgentSpec {
        id: id.into(),
        label: id.into(),
        prompt: format!("design the {id} section"),
        parent_frame_id: None,
    }
}

/// The core Step-5 proof: spawn_agents drives the REAL subagent runner —
/// N LLM calls happen and N subtrees are inserted into the live document
/// (not a canned `{spawned, agentIds}` placeholder).
#[test]
fn run_spawned_agents_invokes_real_runner_and_inserts_n_subtrees() {
    // Three agents → three scripted, distinct responses.
    let llm = ScriptedLlm::new(vec![
        ScriptResponse::Text(node_json("a")),
        ScriptResponse::Text(node_json("b")),
        ScriptResponse::Text(node_json("c")),
    ]);
    let mut sink = VecDocSink::new();
    let specs = vec![spec("a"), spec("b"), spec("c")];

    let results = block_on(run_spawned_agents_concurrent(
        &specs,
        &make_req(),
        &llm,
        &mut sink,
        &AbortFlag::new(),
        3,
        None,
    ));

    // One structured result per agent, all real (non-zero node_count).
    assert_eq!(results.len(), 3);
    for r in &results {
        assert!(r.error.is_none(), "agent {} failed: {:?}", r.id, r.error);
        assert_eq!(r.node_count, 1, "each agent inserts one section root");
        assert_eq!(r.inserted_root_ids.len(), 1);
    }

    // N real InsertSubtree commands hit the document — not a no-op ack.
    let mut inserts = 0usize;
    for_each_insert(&sink.applied, &mut |_| inserts += 1);
    assert_eq!(inserts, 3, "three subtrees inserted into the live document");

    // The live document carries three top-level section frames.
    assert_eq!(
        sink.state().active_children().len(),
        3,
        "document has three inserted roots"
    );
}

#[test]
fn loop_spawned_agent_prompts_receive_live_document_screen_routes() {
    let mut sink = VecDocSink::new();
    let screens: Vec<jian_ops_schema::node::PenNode> = serde_json::from_str(
        r#"[
          {"type":"frame","id":"home","name":"Home","screen":"/",
           "x":0,"y":0,"width":390,"height":844,"children":[]},
          {"type":"frame","id":"detail","name":"Movie Detail","screen":"/movie-detail",
           "x":470,"y":0,"width":390,"height":844,"children":[]}
        ]"#,
    )
    .unwrap();
    sink.apply(EditorCommand::InsertSubtree {
        nodes: screens,
        parent_id: op_editor_core::NodeId::NONE,
        page_id: None,
    });
    sink.applied.clear();

    let llm = ScriptedLlm::new(vec![
        ScriptResponse::Text(node_json("a")),
        ScriptResponse::Text(node_json("b")),
    ]);
    let specs = vec![spec("a"), spec("b")];
    let results = block_on(run_spawned_agents_concurrent(
        &specs,
        &make_req(),
        &llm,
        &mut sink,
        &AbortFlag::new(),
        2,
        None,
    ));

    assert!(results.iter().all(|result| result.error.is_none()));
    let prompts = llm.user_prompts();
    assert_eq!(prompts.len(), 2);
    for prompt in prompts {
        assert!(prompt.contains(r#"- "Home" -> "/""#), "{prompt}");
        assert!(
            prompt.contains(r#"- "Movie Detail" -> "/movie-detail""#),
            "{prompt}"
        );
    }
}

/// Concurrency is GENUINE: with a cap ≥ N, `CountingLlm` observes more than
/// one in-flight call — the workers' LLM calls overlap (vs. strictly
/// sequential, which would cap at 1).
#[test]
fn run_spawned_agents_overlaps_calls_when_cap_allows() {
    let llm = CountingLlm::new(vec![node_json("a"), node_json("b"), node_json("c")]);
    let mut sink = VecDocSink::new();
    let specs = vec![spec("a"), spec("b"), spec("c")];

    let results = block_on(run_spawned_agents_concurrent(
        &specs,
        &make_req(),
        &llm,
        &mut sink,
        &AbortFlag::new(),
        3, // cap ≥ 3 → all three may overlap
        None,
    ));

    assert_eq!(results.len(), 3);
    assert!(
        llm.max_concurrent() > 1,
        "calls must genuinely overlap with a cap ≥ N (got max_concurrent={})",
        llm.max_concurrent()
    );
}

/// Concurrency is BOUNDED by the reused `clamp_concurrency` cap: with cap=1
/// the calls run strictly one-at-a-time (`max_concurrent == 1`), proving the
/// semaphore — not an unbounded fan-out — gates the workers.
#[test]
fn run_spawned_agents_respects_concurrency_cap_of_one() {
    let llm = CountingLlm::new(vec![node_json("a"), node_json("b"), node_json("c")]);
    let mut sink = VecDocSink::new();
    let specs = vec![spec("a"), spec("b"), spec("c")];

    let results = block_on(run_spawned_agents_concurrent(
        &specs,
        &make_req(),
        &llm,
        &mut sink,
        &AbortFlag::new(),
        1, // cap = 1 → strictly sequential
        None,
    ));

    assert_eq!(results.len(), 3);
    assert_eq!(
        llm.max_concurrent(),
        1,
        "cap=1 must serialize the workers (semaphore-bounded, not unbounded)"
    );
    // Even serialized, all three subtrees still land.
    assert_eq!(sink.state().active_children().len(), 3);
}

/// The `concurrency` arg is clamped through the SAME `clamp_concurrency`
/// `[1,6]` cap the orchestrator uses: an over-large request never produces an
/// unbounded fan-out. With 7 specs and a requested concurrency of 99, at most
/// 6 can be in-flight at once.
#[test]
fn run_spawned_agents_clamps_concurrency_to_six() {
    let responses: Vec<String> = (0..7).map(|i| node_json(&format!("s{i}"))).collect();
    let llm = CountingLlm::new(responses);
    let mut sink = VecDocSink::new();
    let specs: Vec<SpawnAgentSpec> = (0..7).map(|i| spec(&format!("s{i}"))).collect();

    let results = block_on(run_spawned_agents_concurrent(
        &specs,
        &make_req(),
        &llm,
        &mut sink,
        &AbortFlag::new(),
        99, // way over the [1,6] cap
        None,
    ));

    assert_eq!(results.len(), 7);
    assert!(
        llm.max_concurrent() <= 6,
        "concurrency must be clamped to ≤ 6 (got {})",
        llm.max_concurrent()
    );
    assert!(
        llm.max_concurrent() > 1,
        "but still genuinely concurrent (got {})",
        llm.max_concurrent()
    );
}

/// Buffered commands are replayed in SPEC order (deterministic), so the
/// inserted roots appear in the live document in the order the model named
/// the agents — never torn or reordered by which LLM call finished first.
#[test]
fn run_spawned_agents_replays_in_spec_order() {
    let llm = ScriptedLlm::new(vec![
        ScriptResponse::Text(node_json("first")),
        ScriptResponse::Text(node_json("second")),
    ]);
    let mut sink = VecDocSink::new();
    let specs = vec![spec("first"), spec("second")];

    let results = block_on(run_spawned_agents_concurrent(
        &specs,
        &make_req(),
        &llm,
        &mut sink,
        &AbortFlag::new(),
        2,
        None,
    ));

    assert_eq!(results[0].id, "first");
    assert_eq!(results[1].id, "second");
    // The InsertSubtree commands appear in spec order. `name` (not `id` — the
    // batch_design executor reassigns fresh ids regardless of what's authored)
    // is the distinguishing field `node_json` bakes in per spec.
    let mut insert_names: Vec<Option<String>> = Vec::new();
    for_each_insert(&sink.applied, &mut |nodes| {
        insert_names.push(nodes.first().and_then(|n| n.base().name.clone()));
    });
    assert_eq!(
        insert_names,
        vec![
            Some("Sec-first".to_string()),
            Some("Sec-second".to_string())
        ]
    );
}

/// A subtree is scoped to its spec's `parent_frame_id`: when a spec names a
/// container, the produced nodes insert UNDER that container, not at the page
/// root.
#[test]
fn run_spawned_agents_scopes_subtree_to_parent_container() {
    // Seed a container frame to insert under.
    let mut sink = VecDocSink::new();
    let container_json: Vec<jian_ops_schema::node::PenNode> = serde_json::from_str(
        r#"[{"type":"frame","id":"container","name":"Shell","width":1200,"height":800,"children":[]}]"#,
    )
    .unwrap();
    sink.apply(EditorCommand::InsertSubtree {
        nodes: container_json,
        parent_id: op_editor_core::NodeId::NONE,
        page_id: None,
    });

    // `InsertSubtree` REMAPS ids on apply, so the container's real id in the
    // live document is NOT "container" — read it back (this mirrors the loop,
    // where the model gets real ids from `get_editor_state`).
    let container_id = sink.state().active_children()[0].id_str().to_string();

    let llm = ScriptedLlm::new(vec![ScriptResponse::Text(node_json("child"))]);
    let mut s = SpawnAgentSpec {
        id: "child".into(),
        label: "child".into(),
        prompt: "fill the shell".into(),
        parent_frame_id: Some(container_id),
    };
    // borrow-check: pass as a slice
    let specs = std::slice::from_mut(&mut s);

    let results = block_on(run_spawned_agents_concurrent(
        specs,
        &make_req(),
        &llm,
        &mut sink,
        &AbortFlag::new(),
        1,
        None,
    ));

    assert_eq!(results.len(), 1);
    assert!(results[0].error.is_none(), "{:?}", results[0].error);
    assert_eq!(
        results[0].inserted_root_ids.len(),
        1,
        "the nested subtree's real root id is captured at replay"
    );
    // The container now has a child; the page root still has exactly one
    // top-level node (the container) — the subtree did NOT land at the root.
    assert_eq!(
        sink.state().active_children().len(),
        1,
        "no new top-level root — child nested under the container"
    );
    let container = &sink.state().active_children()[0];
    assert!(
        container.children().map(|c| !c.is_empty()).unwrap_or(false),
        "the container must have received the inserted subtree"
    );
}

/// Empty spec list → empty result (no LLM calls, no document mutation).
#[test]
fn run_spawned_agents_empty_specs_is_noop() {
    let llm = ScriptedLlm::new(vec![]);
    let mut sink = VecDocSink::new();
    let results = block_on(run_spawned_agents_concurrent(
        &[],
        &make_req(),
        &llm,
        &mut sink,
        &AbortFlag::new(),
        4,
        None,
    ));
    assert!(results.is_empty());
    assert!(
        sink.applied.is_empty(),
        "no commands applied for empty specs"
    );
}

#[test]
fn abort_after_staging_before_spawn_replay_commits_zero_commands() {
    let mut buffer = BufferDocSink::new(op_editor_core::EditorState::new());
    let node = serde_json::from_value(serde_json::json!({
        "type": "frame",
        "id": "staged-spawn-section",
        "name": "Staged Spawn Section",
        "width": 400,
        "height": 120
    }))
    .expect("valid frame");
    assert!(buffer.apply(EditorCommand::InsertSubtree {
        nodes: vec![node],
        parent_id: op_editor_core::NodeId::NONE,
        page_id: None,
    }));
    assert_eq!(buffer.commands.len(), 1, "worker staging succeeded");

    let abort = AbortFlag::new();
    abort.set();
    let mut sink = VecDocSink::new();
    let results = replay_spawned_buffers(
        vec![(
            0,
            buffer,
            SubtaskOutcome {
                id: "a".into(),
                node_count: 1,
                error: None,
                inserted_root_ids: Vec::new(),
                headline: None,
                subtask: None,
            },
        )],
        &mut sink,
        None,
        &abort,
    );

    assert!(sink.applied.is_empty(), "zero commands reach the live sink");
    assert!(sink.state.active_children().is_empty());
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].node_count, 0);
    assert_eq!(results[0].error.as_deref(), Some("aborted"));
    assert!(results[0].inserted_root_ids.is_empty());
}

fn staged_merge_command(key: &str, value: i64) -> EditorCommand {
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

fn staged_frame_command(name: &str) -> EditorCommand {
    let node = serde_json::from_value(serde_json::json!({
        "type": "frame",
        "id": name,
        "name": name,
        "width": 400,
        "height": 120
    }))
    .expect("valid frame");
    EditorCommand::InsertSubtree {
        nodes: vec![node],
        parent_id: op_editor_core::NodeId::NONE,
        page_id: None,
    }
}

fn staged_outcome(id: &str) -> SubtaskOutcome {
    SubtaskOutcome {
        id: id.into(),
        node_count: 1,
        error: None,
        inserted_root_ids: Vec::new(),
        headline: None,
        subtask: None,
    }
}

fn doc_has_state_key(state: &op_editor_core::EditorState, key: &str) -> bool {
    state
        .doc
        .state
        .as_ref()
        .is_some_and(|map| map.contains_key(key))
}

/// A sink that triggers `abort` inside the first `apply` call — simulating
/// cancellation racing the replay — either after or instead of applying it.
struct AbortDuringApplySink {
    inner: VecDocSink,
    abort: AbortFlag,
    apply_to_inner: bool,
    fired: bool,
}

impl DocSink for AbortDuringApplySink {
    fn state(&self) -> &op_editor_core::EditorState {
        self.inner.state()
    }

    fn apply(&mut self, cmd: EditorCommand) -> bool {
        if !self.fired {
            self.fired = true;
            if !self.apply_to_inner {
                self.abort.set();
                return false;
            }
        }
        let applied = self.inner.apply(cmd);
        if self.fired && !self.abort.is_set() && self.apply_to_inner {
            // Fire abort after the first command has run, before anything else
            // in a non-atomic replay loop could run.
            self.abort.set();
        }
        applied
    }

    fn begin_undo_batch(&mut self) {}
    fn end_undo_batch(&mut self) {}
}

#[test]
fn abort_firing_during_replay_apply_leaves_no_partial_state_or_count() {
    let mut buffer = BufferDocSink::new(op_editor_core::EditorState::new());
    assert!(buffer.apply(staged_merge_command("abortMidReplay", 1)));
    assert!(buffer.apply(staged_frame_command("PartialCard")));

    let abort = AbortFlag::new();
    let mut sink = AbortDuringApplySink {
        inner: VecDocSink::new(),
        abort: abort.clone(),
        apply_to_inner: true,
        fired: false,
    };
    let results = replay_spawned_buffers(
        vec![(0, buffer, staged_outcome("a"))],
        &mut sink,
        None,
        &abort,
    );

    assert_eq!(results.len(), 1);
    assert_eq!(
        results[0].node_count, 0,
        "aborted worker must report 0 nodes"
    );
    assert_eq!(results[0].error.as_deref(), Some("aborted"));
    assert!(results[0].inserted_root_ids.is_empty());
    assert!(
        sink.inner.state.active_children().is_empty(),
        "partial InsertSubtree must not survive an aborted replay"
    );
    assert!(
        !doc_has_state_key(&sink.inner.state, "abortMidReplay"),
        "hoisted MergeAppState must not be left behind without its subtree"
    );
}

#[test]
fn abort_cancelling_first_replay_apply_commits_nothing() {
    let mut buffer = BufferDocSink::new(op_editor_core::EditorState::new());
    assert!(buffer.apply(staged_merge_command("abortBeforeState", 1)));
    assert!(buffer.apply(staged_frame_command("NeverCard")));

    let abort = AbortFlag::new();
    let mut sink = AbortDuringApplySink {
        inner: VecDocSink::new(),
        abort: abort.clone(),
        apply_to_inner: false,
        fired: false,
    };
    let results = replay_spawned_buffers(
        vec![(0, buffer, staged_outcome("a"))],
        &mut sink,
        None,
        &abort,
    );

    assert_eq!(results[0].node_count, 0);
    assert_eq!(results[0].error.as_deref(), Some("aborted"));
    assert!(results[0].inserted_root_ids.is_empty());
    assert!(sink.inner.state.active_children().is_empty());
    assert!(!doc_has_state_key(&sink.inner.state, "abortBeforeState"));
}

#[test]
fn unaborted_staged_merge_and_subtree_replay_land_atomically_together() {
    let mut buffer = BufferDocSink::new(op_editor_core::EditorState::new());
    assert!(buffer.apply(staged_merge_command("keepState", 7)));
    assert!(buffer.apply(staged_frame_command("KeepCard")));

    let mut sink = VecDocSink::new();
    let results = replay_spawned_buffers(
        vec![(0, buffer, staged_outcome("a"))],
        &mut sink,
        None,
        &AbortFlag::new(),
    );

    assert!(results[0].error.is_none(), "{:?}", results[0].error);
    assert_eq!(results[0].node_count, 1);
    assert_eq!(results[0].inserted_root_ids.len(), 1);
    assert_eq!(sink.state.active_children().len(), 1);
    assert!(doc_has_state_key(&sink.state, "keepState"));
}

#[test]
fn redo_after_aborted_replay_does_not_resurrect_canceled_batch() {
    let mut sink = AbortDuringApplySink {
        inner: VecDocSink::new(),
        abort: AbortFlag::new(),
        apply_to_inner: true,
        fired: false,
    };
    // Seed an earlier, unrelated edit so the undo stack already has one entry
    // from before this worker's replay.
    assert!(sink.inner.apply(staged_frame_command("PriorCard")));
    sink.inner.applied.clear();

    let mut buffer = BufferDocSink::new(op_editor_core::EditorState::new());
    assert!(buffer.apply(staged_merge_command("canceledState", 1)));
    assert!(buffer.apply(staged_frame_command("CanceledCard")));

    let abort = sink.abort.clone();
    let results = replay_spawned_buffers(
        vec![(0, buffer, staged_outcome("a"))],
        &mut sink,
        None,
        &abort,
    );

    assert_eq!(results.len(), 1);
    assert_eq!(results[0].node_count, 0);
    assert_eq!(results[0].error.as_deref(), Some("aborted"));
    assert!(results[0].inserted_root_ids.is_empty());
    assert_eq!(sink.inner.state.active_children().len(), 1);
    assert!(!doc_has_state_key(&sink.inner.state, "canceledState"));
    assert_eq!(sink.inner.state.history.past.len(), 1);
    assert!(!sink.inner.state.history.can_redo());

    // Redo must be a no-op: the canceled batch must not sit on the redo stack.
    assert!(!sink.inner.apply(EditorCommand::Redo));
    let names: Vec<&str> = sink
        .inner
        .state
        .active_children()
        .iter()
        .map(|n| n.base().name.as_deref().unwrap_or(""))
        .collect();
    assert_eq!(names, vec!["PriorCard"]);
    assert!(!doc_has_state_key(&sink.inner.state, "canceledState"));
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BrokenRollbackMode {
    /// Sink refuses the rollback command (`apply` returns `false`).
    Reject,
    /// Sink acks the rollback command (`true`) without reverting state.
    AckWithoutReverting,
}

/// A sink that applies the first command (the worker's `Batch`), fires abort
/// immediately after, and then fails or fakes the rollback command.
struct BrokenRollbackSink {
    inner: VecDocSink,
    abort: AbortFlag,
    mode: BrokenRollbackMode,
    calls: usize,
    rollback_seen: bool,
}

impl DocSink for BrokenRollbackSink {
    fn state(&self) -> &op_editor_core::EditorState {
        self.inner.state()
    }

    fn apply(&mut self, cmd: EditorCommand) -> bool {
        self.calls += 1;
        if self.calls == 1 {
            let applied = self.inner.apply(cmd);
            self.abort.set();
            return applied;
        }
        self.rollback_seen = true;
        match self.mode {
            BrokenRollbackMode::Reject => false,
            BrokenRollbackMode::AckWithoutReverting => true,
        }
    }

    fn begin_undo_batch(&mut self) {}
    fn end_undo_batch(&mut self) {}
}

#[test]
fn rejected_rollback_after_abort_reports_applied_state_honestly() {
    for mode in [
        BrokenRollbackMode::Reject,
        BrokenRollbackMode::AckWithoutReverting,
    ] {
        let mut buffer = BufferDocSink::new(op_editor_core::EditorState::new());
        assert!(buffer.apply(staged_merge_command("survivingState", 3)));
        assert!(buffer.apply(staged_frame_command("SurvivingCard")));

        let mut sink = BrokenRollbackSink {
            inner: VecDocSink::new(),
            abort: AbortFlag::new(),
            mode,
            calls: 0,
            rollback_seen: false,
        };
        let abort = sink.abort.clone();
        let results = replay_spawned_buffers(
            vec![(0, buffer, staged_outcome("a"))],
            &mut sink,
            None,
            &abort,
        );

        assert!(sink.rollback_seen, "rollback must have been attempted");
        assert_eq!(results.len(), 1);
        assert_eq!(
            results[0].node_count, 1,
            "batch is still applied in the document; must not report 0 nodes"
        );
        assert_eq!(
            results[0].error.as_deref(),
            Some("aborted: batch rollback rejected; batch left applied")
        );
        assert_eq!(results[0].inserted_root_ids.len(), 1);
        assert_eq!(sink.inner.state.active_children().len(), 1);
        assert_eq!(
            results[0].inserted_root_ids[0],
            sink.inner.state.active_children()[0].id_str()
        );
        assert!(doc_has_state_key(&sink.inner.state, "survivingState"));
    }
}
