use std::time::Duration;

use futures::stream::{self, BoxStream};
use futures::StreamExt;

use crate::design_system::{
    default_design_system, generate_design_system, generate_design_system_with_budget, DesignSystem,
};
use crate::plan::{OrchestratorPlan, Region, RootFrameSpec, Subtask};
use crate::subagent::run_subtask_with_reveal_at_and_outcomes;
use crate::subagent::IntentCheckMode;
use crate::test_support::VecDocSink;
use crate::types::{AbortFlag, CallRequest, DesignRequest, DocSink, LlmChunk, LlmClient, LlmError};

const NODE_SCRIPT: &str = r#"I(null, {"type":"frame","name":"Card","x":0,"y":0,"width":1200,"height":200,"children":[{"type":"text","content":"Hero","fontSize":18}]});"#;

fn request() -> DesignRequest {
    DesignRequest {
        prompt: "a page".into(),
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

fn plan() -> OrchestratorPlan {
    OrchestratorPlan {
        shared_context: None,
        root_frame: RootFrameSpec {
            id: "root".into(),
            name: "P".into(),
            width: 1200.0,
            height: 800.0,
            layout: None,
            gap: None,
            padding: None,
            fill: None,
        },
        subtasks: vec![],
        style_guide_name: None,
        palette: None,
    }
}

fn subtask() -> Subtask {
    Subtask {
        id: "hero".into(),
        label: "Hero".into(),
        region: Region {
            width: 1200.0,
            height: 400.0,
        },
        bleed_hero: false,
        id_prefix: "hero".into(),
        parent_frame_id: None,
        insert_after_sibling_id: None,
        elements: None,
        screen: None,
        generated_root_id: None,
        existing_section_labels: None,
        covers: None,
        retry_feedback: None,
    }
}

/// LLM whose stream emits one valid script chunk while setting `req.abort`,
/// then ENDS NORMALLY (`None`, not an `Err` with `aborted: true`).
struct AbortAfterChunkLlm;

impl LlmClient for AbortAfterChunkLlm {
    fn call(&self, req: CallRequest) -> BoxStream<'static, Result<LlmChunk, LlmError>> {
        let abort = req.abort;
        Box::pin(stream::unfold(true, move |first| {
            let abort = abort.clone();
            async move {
                if !first {
                    return None;
                }
                abort.set();
                Some((Ok(LlmChunk::Text(NODE_SCRIPT.to_string())), false))
            }
        }))
    }
}

#[tokio::test]
async fn aborted_run_with_normally_finished_stream_does_not_mutate_canvas() {
    let llm = AbortAfterChunkLlm;
    let mut sink = VecDocSink::new();
    let before_hash = serde_json::to_value(&sink.state().doc).unwrap();
    let abort = AbortFlag::new();

    let outcome = run_subtask_with_reveal_at_and_outcomes(
        &subtask(),
        &plan(),
        &request(),
        &llm,
        &mut sink,
        &abort,
        false,
        false,
        None,
        0,
        None,
        &[],
        IntentCheckMode::Advisory,
    )
    .await;

    assert_eq!(outcome.error.as_deref(), Some("aborted"));
    assert_eq!(outcome.node_count, 0);
    assert!(outcome.inserted_root_ids.is_empty());
    assert!(sink.applied.is_empty(), "no editor commands may be applied");
    assert_eq!(
        serde_json::to_value(&sink.state().doc).unwrap(),
        before_hash,
        "aborted subtask must leave the document untouched"
    );
}

/// LLM that yields `chunks` and then stalls forever on `pending()`.
struct StallingLlm {
    chunks: Vec<String>,
}

impl LlmClient for StallingLlm {
    fn call(&self, _req: CallRequest) -> BoxStream<'static, Result<LlmChunk, LlmError>> {
        let items: Vec<Result<LlmChunk, LlmError>> = self
            .chunks
            .iter()
            .cloned()
            .map(|text| Ok(LlmChunk::Text(text)))
            .collect();
        Box::pin(stream::iter(items).chain(stream::pending()))
    }
}

fn custom_ds_json() -> String {
    let mut ds: DesignSystem = default_design_system().clone();
    ds.aesthetic = "custom neon violet".into();
    serde_json::to_string(&ds).unwrap()
}

#[tokio::test]
async fn design_system_stalled_before_first_chunk_falls_back_within_budget() {
    let llm = StallingLlm { chunks: vec![] };
    let abort = AbortFlag::new();
    let ds = tokio::time::timeout(
        Duration::from_secs(2),
        generate_design_system_with_budget(
            "prompt",
            &llm,
            None,
            None,
            &abort,
            Duration::from_millis(40),
        ),
    )
    .await
    .expect("stalled stream must not hang past its budget");
    assert_eq!(ds, *default_design_system());
}

#[tokio::test]
async fn design_system_stalled_after_chunk_falls_back_instead_of_hanging() {
    let llm = StallingLlm {
        chunks: vec![custom_ds_json()],
    };
    let abort = AbortFlag::new();
    let ds = tokio::time::timeout(
        Duration::from_secs(2),
        generate_design_system_with_budget(
            "prompt",
            &llm,
            None,
            None,
            &abort,
            Duration::from_millis(40),
        ),
    )
    .await
    .expect("partial-then-stalled stream must not hang");
    assert_eq!(ds, *default_design_system());
}

#[tokio::test]
async fn design_system_aborted_run_falls_back_without_calling_llm() {
    struct PanicLlm;
    impl LlmClient for PanicLlm {
        fn call(&self, _req: CallRequest) -> BoxStream<'static, Result<LlmChunk, LlmError>> {
            panic!("aborted call must not invoke LLM");
        }
    }
    let abort = AbortFlag::new();
    abort.set();
    let ds = tokio::time::timeout(
        Duration::from_secs(2),
        generate_design_system("prompt", &PanicLlm, None, None, &abort),
    )
    .await
    .expect("aborted design-system call returns immediately");
    assert_eq!(ds, *default_design_system());
}

#[tokio::test]
async fn design_system_abort_mid_stream_stops_before_pending_next_chunk() {
    struct AbortingLlm;
    impl LlmClient for AbortingLlm {
        fn call(&self, req: CallRequest) -> BoxStream<'static, Result<LlmChunk, LlmError>> {
            let abort = req.abort;
            Box::pin(stream::unfold(0, move |step| {
                let abort = abort.clone();
                async move {
                    match step {
                        0 => {
                            abort.set();
                            Some((Ok(LlmChunk::Thinking("working".into())), 1))
                        }
                        _ => {
                            futures::future::pending::<()>().await;
                            None
                        }
                    }
                }
            }))
        }
    }
    let abort = AbortFlag::new();
    let ds = tokio::time::timeout(
        Duration::from_secs(2),
        generate_design_system_with_budget(
            "prompt",
            &AbortingLlm,
            None,
            None,
            &abort,
            Duration::from_secs(30),
        ),
    )
    .await
    .expect("abort must break the loop before awaiting the stalled chunk");
    assert_eq!(ds, *default_design_system());
}

#[test]
fn generate_design_system_under_futures_block_on_never_panics() {
    use crate::test_support::{ScriptResponse, ScriptedLlm};

    let mut expected: DesignSystem = default_design_system().clone();
    expected.aesthetic = "custom neon violet".into();
    let llm = ScriptedLlm::new(vec![ScriptResponse::Text(custom_ds_json())]);
    let ds = futures::executor::block_on(generate_design_system(
        "prompt",
        &llm,
        None,
        None,
        &AbortFlag::new(),
    ));
    assert_eq!(ds.aesthetic, expected.aesthetic);
    assert_eq!(ds.palette, expected.palette);
}

#[test]
fn generate_design_system_under_timerless_tokio_runtime_never_panics() {
    use crate::test_support::{ScriptResponse, ScriptedLlm};

    let llm = ScriptedLlm::new(vec![ScriptResponse::Text(custom_ds_json())]);
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("runtime without enable_time");
    let ds = rt.block_on(generate_design_system(
        "prompt",
        &llm,
        None,
        None,
        &AbortFlag::new(),
    ));
    assert_eq!(ds.aesthetic, "custom neon violet");
}

#[test]
fn generate_design_system_without_timer_still_enforces_wall_clock_budget() {
    struct SlowTailLlm;
    impl LlmClient for SlowTailLlm {
        fn call(&self, _req: CallRequest) -> BoxStream<'static, Result<LlmChunk, LlmError>> {
            Box::pin(stream::unfold(0, |step| async move {
                match step {
                    0 => Some((Ok(LlmChunk::Text(custom_ds_json())), 1)),
                    1 => {
                        std::thread::sleep(Duration::from_millis(40));
                        Some((Ok(LlmChunk::Thinking("late".into())), 2))
                    }
                    _ => None,
                }
            }))
        }
    }
    let ds = futures::executor::block_on(generate_design_system_with_budget(
        "prompt",
        &SlowTailLlm,
        None,
        None,
        &AbortFlag::new(),
        Duration::from_millis(10),
    ));
    assert_eq!(ds, *default_design_system());
}
