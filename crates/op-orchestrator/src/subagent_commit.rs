//! Live-document commit boundary for a fully staged subtask.
//!
//! All LLM streaming and post-processing happen before this helper runs. Abort
//! is checked immediately before `MergeAppState` and again before
//! `InsertSubtree` so a cancelled run never commits staged work.

use jian_ops_schema::node::PenNode;
use op_editor_core::{EditorCommand, NodeId, PenNodeExt};

use crate::plan::Subtask;
use crate::types::{AbortFlag, DocSink};

use super::{apply_command_with_reveal, apply_insert_subtree_with_reveal};

/// Commit a staged subtask's hoisted state and subtree to the live sink.
/// Returns `Err("aborted")` without applying anything when `abort` was set
/// after staging finished.
pub(super) fn commit_staged_subtask(
    subtask: &Subtask,
    sink: &mut dyn DocSink,
    merge_state: EditorCommand,
    nodes: Vec<PenNode>,
    abort: &AbortFlag,
    indicator_epoch: Option<u64>,
    reveal_started_ms: u64,
) -> Result<Vec<String>, String> {
    if abort.is_set() {
        return Err("aborted".into());
    }
    let has_state =
        matches!(&merge_state, EditorCommand::MergeAppState { state, .. } if !state.is_empty());
    if has_state {
        apply_command_with_reveal(sink, merge_state, indicator_epoch, reveal_started_ms);
    }
    if abort.is_set() {
        return Err("aborted".into());
    }

    let parent_id = match &subtask.parent_frame_id {
        Some(id) => NodeId::new(id.clone()),
        None => NodeId::NONE,
    };
    let Some(inserted_root_ids) = apply_insert_subtree_with_reveal(
        sink,
        nodes,
        parent_id.clone(),
        indicator_epoch,
        reveal_started_ms,
    ) else {
        let state = sink.state();
        let parent_status = if !parent_id.is_real() {
            "page-root"
        } else {
            match op_editor_core::walkers::find_node(state.active_children(), &parent_id) {
                None => "missing",
                Some(node) if node.is_container() => "container",
                Some(_) => "non-container",
            }
        };
        let active_page = state
            .doc
            .pages
            .as_ref()
            .and_then(|pages| pages.get(state.ui.active_page_index))
            .map(|page| format!("{} ({})", page.name, page.id))
            .unwrap_or_else(|| "legacy page 0".into());
        let error = format!(
            "InsertSubtree rejected: parent_id={} status={parent_status} active_page={active_page}",
            parent_id.as_str()
        );
        tracing::warn!(subtask = %subtask.id, error = %error, "subagent insert rejected");
        return Err(error);
    };

    Ok(inserted_root_ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Region;
    use crate::test_support::VecDocSink;
    use jian_ops_schema::state::{PrimitiveType, StateEntry, StateType};
    use std::collections::BTreeMap;

    fn staged_subtask() -> Subtask {
        Subtask {
            id: "hero".into(),
            label: "Hero".into(),
            region: Region {
                width: 320.0,
                height: 120.0,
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

    fn staged_merge_state() -> EditorCommand {
        let mut state = BTreeMap::new();
        state.insert(
            "count".into(),
            StateEntry {
                kind: StateType::Primitive(PrimitiveType::Int),
                default: Some(serde_json::json!(1)),
                description: None,
                persist: None,
            },
        );
        EditorCommand::MergeAppState { plan_idx: 0, state }
    }

    fn staged_nodes() -> Vec<PenNode> {
        vec![serde_json::from_value(serde_json::json!({
            "type": "frame",
            "id": "staged-card",
            "name": "Staged Card",
            "width": 320,
            "height": 120
        }))
        .expect("valid frame")]
    }

    #[test]
    fn abort_after_staging_commits_neither_state_nor_subtree() {
        let mut sink = VecDocSink::new();
        let abort = AbortFlag::new();
        // Staging is complete; cancellation lands before commit runs.
        abort.set();

        let result = commit_staged_subtask(
            &staged_subtask(),
            &mut sink,
            staged_merge_state(),
            staged_nodes(),
            &abort,
            None,
            0,
        );

        assert_eq!(result.unwrap_err(), "aborted");
        assert!(sink.applied.is_empty(), "zero commands reach the live sink");
        assert!(sink.state.active_children().is_empty());
        assert!(sink.state.doc.state.as_ref().is_none_or(|s| s.is_empty()));
    }

    #[test]
    fn unaborted_staged_commit_applies_state_and_subtree() {
        let mut sink = VecDocSink::new();
        let ids = commit_staged_subtask(
            &staged_subtask(),
            &mut sink,
            staged_merge_state(),
            staged_nodes(),
            &AbortFlag::new(),
            None,
            0,
        )
        .expect("unaborted commit succeeds");
        assert_eq!(ids.len(), 1);
        assert_eq!(sink.state.active_children().len(), 1);
        assert!(sink
            .state
            .doc
            .state
            .as_ref()
            .is_some_and(|state| state.contains_key("count")));
    }
}
