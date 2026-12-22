//! Session-only generation state. Selection controls which receipt is visible,
//! never which document, page or image a provider response belongs to.
use crate::{image_panel_state::ImageGeneratePhase, EditorState, NodeId};
use jian_ops_schema::{
    node::{ImageSrc, PenNode},
    sizing::SizingBehavior,
};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

static NEXT_REQUEST: AtomicU64 = AtomicU64::new(1);
const MAX_RECEIPTS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
struct Target {
    document: u64,
    page: Option<String>,
    id: NodeId,
    original: ImageSrc,
}

impl Target {
    fn selected(state: &EditorState) -> Option<Self> {
        let PenNode::Image(image) = state.selected_node()? else {
            return None;
        };
        Some(Self {
            document: state.document_generation(),
            page: state
                .doc
                .pages
                .as_ref()
                .and_then(|pages| pages.get(state.ui.active_page_index))
                .map(|page| page.id.clone()),
            id: state.selection.anchor.clone(),
            original: image.src.clone(),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GenerationRequest {
    pub epoch: u64,
    pub prompt: String,
    pub width: Option<f64>,
    pub height: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
struct Receipt {
    request: GenerationRequest,
    target: Target,
    claimed: bool,
    result: Option<Result<Arc<String>, String>>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct GenerationReceipts(Vec<Receipt>);

fn show(state: &mut EditorState) {
    let target = Target::selected(state);
    let panel = &mut state.editor_ui.image_panel;
    if !panel.generate_open {
        return;
    }
    let Some(ticket) = panel
        .receipts
        .0
        .iter()
        .find(|t| Some(&t.target) == target.as_ref())
    else {
        return;
    };
    panel.generate_epoch = ticket.request.epoch;
    panel.generate_prompt.set_text(&ticket.request.prompt);
    panel.generate_preview = None;
    panel.generate_error.clear();
    panel.generate_phase = match &ticket.result {
        None => ImageGeneratePhase::Loading,
        Some(Ok(url)) => {
            panel.generate_preview = Some(url.clone());
            ImageGeneratePhase::Preview
        }
        Some(Err(message)) => {
            panel.generate_error = message.clone();
            ImageGeneratePhase::Error
        }
    };
}

pub(crate) fn restore(state: &mut EditorState) {
    let generation = state.document_generation();
    state
        .editor_ui
        .image_panel
        .receipts
        .0
        .retain(|r| r.target.document == generation);
    show(state);
}

pub(crate) fn submit(state: &mut EditorState) {
    let Some(target) = Target::selected(state) else {
        return;
    };
    if !state.is_editable(&target.id) {
        return;
    }
    let Some(PenNode::Image(image)) = state.selected_node() else {
        return;
    };
    let numeric = |s: &Option<SizingBehavior>| match s {
        Some(SizingBehavior::Number(value)) => Some(*value),
        _ => None,
    };
    let request = GenerationRequest {
        epoch: NEXT_REQUEST.fetch_add(1, Ordering::Relaxed),
        prompt: state
            .editor_ui
            .image_panel
            .generate_prompt
            .text()
            .to_owned(),
        width: numeric(&image.width),
        height: numeric(&image.height),
    };
    let panel = &mut state.editor_ui.image_panel;
    let entries = &mut panel.receipts.0;
    if entries
        .iter()
        .any(|t| t.target == target && t.result.is_none())
    {
        show(state);
        return;
    }
    entries.retain(|t| t.target.document == target.document && t.target != target);
    if entries.len() >= MAX_RECEIPTS {
        let Some(old) = entries.iter().position(|t| t.result.is_some()) else {
            panel.generate_phase = ImageGeneratePhase::Error;
            panel.generate_error =
                "Image generation is busy. Wait for a pending image to finish.".into();
            return;
        };
        entries.remove(old);
    }
    entries.push(Receipt {
        request,
        target,
        claimed: false,
        result: None,
    });
    show(state);
}

/// Take each request once even if the initiating popover has been closed.
pub fn claim(state: &mut EditorState) -> Option<GenerationRequest> {
    let generation = state.document_generation();
    let ticket = state
        .editor_ui
        .image_panel
        .receipts
        .0
        .iter_mut()
        .find(|r| r.target.document == generation && !r.claimed)?;
    ticket.claimed = true;
    Some(ticket.request.clone())
}

pub fn complete(state: &mut EditorState, epoch: u64, result: Result<String, String>) -> bool {
    let generation = state.document_generation();
    let Some(ticket) = state.editor_ui.image_panel.receipts.0.iter_mut().find(|r| {
        r.target.document == generation
            && r.request.epoch == epoch
            && r.claimed
            && r.result.is_none()
    }) else {
        return false;
    };
    ticket.result = Some(
        result
            .map(Arc::new)
            .map_err(|e| e.chars().take(200).collect()),
    );
    if state.editor_ui.image_panel.generate_epoch == epoch {
        show(state);
    }
    true
}

pub(crate) fn forget(state: &mut EditorState) {
    let panel = &mut state.editor_ui.image_panel;
    panel
        .receipts
        .0
        .retain(|r| r.request.epoch != panel.generate_epoch);
}

pub fn apply(state: &mut EditorState) -> bool {
    let Some(target) = Target::selected(state) else {
        return false;
    };
    let panel = &state.editor_ui.image_panel;
    if !panel.generate_open
        || panel.generate_phase != ImageGeneratePhase::Preview
        || !state.is_editable(&target.id)
    {
        return false;
    }
    let Some(ticket) = panel
        .receipts
        .0
        .iter()
        .find(|t| t.target == target && t.request.epoch == panel.generate_epoch)
    else {
        return false;
    };
    let Some(Ok(src)) = ticket.result.clone() else {
        return false;
    };
    if !crate::host_image_panel_transitions::write_selected_image_src(state, src.as_str()) {
        return false;
    }
    forget(state);
    state.editor_ui.image_panel.close_popovers();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_settings::{ImageGenProfile, ImageGenProvider, ImageTestStatus};
    use crate::host_image_panel_transitions::{apply_image_generate_toggle, run_image_generate};

    fn fixture() -> EditorState {
        let mut s=EditorState::from_document(serde_json::from_value(serde_json::json!({"version":"1.0","children":[
            {"type":"frame","id":"frame-a","children":[{"type":"image","id":"a","src":"old-a","width":120,"height":80}]},
            {"type":"frame","id":"frame-b","children":[{"type":"image","id":"b","src":"old-b","width":500,"height":400}]}]})).unwrap());
        let settings = &mut s.editor_ui.agent_settings;
        settings.image_gen_profiles = vec![ImageGenProfile {
            id: "test".into(),
            name: "test".into(),
            provider: ImageGenProvider::Custom,
            model: "test".into(),
            base_url: None,
            api_key: "test".into(),
            test_status: ImageTestStatus::Idle,
        }];
        settings.active_image_gen_profile_id = Some("test".into());
        s
    }
    fn open(s: &mut EditorState, id: &str) {
        s.set_single_selection(NodeId::new(id));
        apply_image_generate_toggle(s, true, "prompt".into(), 0);
    }
    #[test]
    fn completion_follows_the_request_not_the_selection_and_applies_once() {
        let mut s = fixture();
        open(&mut s, "a");
        run_image_generate(&mut s);
        open(&mut s, "b");
        let a = claim(&mut s).unwrap();
        assert_eq!(a.width, Some(120.));
        assert!(claim(&mut s).is_none());
        run_image_generate(&mut s);
        let b = claim(&mut s).unwrap();
        assert!(complete(&mut s, b.epoch, Ok("new-b".into())));
        assert!(complete(&mut s, a.epoch, Ok("new-a".into())));
        assert!(!complete(&mut s, a.epoch, Ok("duplicate".into())));
        assert_eq!(
            s.editor_ui.image_panel.generate_preview.as_deref().unwrap(),
            "new-b"
        );
        assert_eq!(Target::selected(&s).unwrap().original.as_str(), "old-b");
        open(&mut s, "a");
        assert_eq!(
            s.editor_ui.image_panel.generate_phase,
            ImageGeneratePhase::Preview
        );
        assert!(apply(&mut s));
        assert!(!apply(&mut s));
        assert_eq!(s.history.past.len(), 1);
        assert_eq!(Target::selected(&s).unwrap().original.as_str(), "new-a");
        open(&mut s, "b");
        assert!(apply(&mut s));
        assert_eq!(Target::selected(&s).unwrap().original.as_str(), "new-b");
    }
    #[test]
    fn stale_document_or_replaced_source_is_not_overwritten() {
        let mut s = fixture();
        open(&mut s, "a");
        run_image_generate(&mut s);
        let req = claim(&mut s).unwrap();
        crate::host_image_panel_transitions::write_selected_image_src(&mut s, "manual");
        complete(&mut s, req.epoch, Ok("late".into()));
        assert!(!apply(&mut s));
        open(&mut s, "a");
        run_image_generate(&mut s);
        let second = claim(&mut s).unwrap();
        let doc = s.doc.clone();
        s.replace_document(doc.into_inner());
        assert!(!complete(&mut s, second.epoch, Ok("wrong document".into())));
        open(&mut s, "a");
        assert_eq!(
            s.editor_ui.image_panel.generate_phase,
            ImageGeneratePhase::Idle
        );
    }
    #[test]
    fn interrupted_job_is_recoverable_after_dismissal() {
        let mut s = fixture();
        open(&mut s, "a");
        run_image_generate(&mut s);
        let req = claim(&mut s).unwrap();
        s.editor_ui.image_panel.close_popovers();
        assert!(complete(&mut s, req.epoch, Err("disconnected".into())));
        open(&mut s, "a");
        assert_eq!(
            s.editor_ui.image_panel.generate_phase,
            ImageGeneratePhase::Error
        );
        assert_eq!(s.editor_ui.image_panel.generate_error, "disconnected");
        assert_eq!(s.editor_ui.image_panel.generate_prompt.text(), req.prompt);
        assert!(claim(&mut s).is_none());
    }
}
