//! Per-editor transient stage interaction. No state is serialized.
use super::{EditorState, NodeId, StageTool};
use crate::tracked_doc::DocEpoch;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StageSnap {
    Vertex,
    Midpoint,
    Center,
}

/// World-space ruler endpoints, including nominal construction points.
#[derive(Debug, Clone)]
pub struct StageRuler {
    root: NodeId,
    pub(super) epoch: DocEpoch,
    pub start: [f32; 3],
    pub end: Option<[f32; 3]>,
    pub snaps: [Option<StageSnap>; 2],
}

impl EditorState {
    pub fn stage_ruler(&self) -> Option<&StageRuler> {
        self.editor_ui.stage.ruler.as_ref().filter(|r| {
            self.editor_ui.stage.tool == StageTool::Measure
                && r.root == self.selection.anchor
                && r.epoch == self.doc.epoch()
        })
    }

    pub fn measure_stage_point(&mut self, point: [f32; 3], snap: Option<StageSnap>) {
        let first = self
            .stage_ruler()
            .filter(|r| r.end.is_none())
            .map(|r| (r.start, r.snaps[0]));
        self.editor_ui.stage.ruler = Some(StageRuler {
            root: self.selection.anchor.clone(),
            epoch: self.doc.epoch(),
            start: first.map_or(point, |(p, _)| p),
            end: first.map(|_| point),
            snaps: first.map_or([snap, None], |(_, kind)| [kind, snap]),
        });
    }

    pub fn clear_stage_ruler(&mut self) -> bool {
        let visible = self.stage_ruler().is_some() && self.stage_active();
        self.editor_ui.stage.ruler = None;
        self.editor_ui.stage.ruler_pointer = None;
        visible
    }
}

/// An editor-only contact in world space. The stage animates a copy of the
/// rendered mesh so the document, export and undo history stay at rest.
#[derive(Debug, Clone)]
pub struct StagePat {
    pub root: NodeId,
    pub part: String,
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub radius: f32,
    pub start: f32,
    pub side: f32,
}
#[derive(Debug, Clone, Default)]
pub struct StageState {
    pub tool: StageTool,
    pub ruler: Option<StageRuler>,
    pub ruler_pointer: Option<[f32; 2]>,
    pub snap_disabled: [bool; 3],
    /// Wheel offset relative to the ruler's fit view. Never saved to the camera.
    pub ruler_fit: Option<f32>,
    pub preview: Option<RigPreview>,
    pub pats: Vec<StagePat>,
    pub layout_for: NodeId,
    pub wheel_zoom: f32,
    pub expanded_shapes: bool,
    pub material_open: bool,
    pub composer_open: bool,
}

impl StageState {
    /// Snap switches are user preferences. Points and fit belong to a single view.
    pub fn reset_ruler_view(&mut self) {
        self.ruler = None;
        self.ruler_pointer = None;
        self.ruler_fit = None;
    }
}

/// Editor-only transport state. Seeking or pausing never touches the file.
#[derive(Debug, Clone)]
pub struct RigPreview {
    pub root: NodeId,
    pub clip: usize,
    pub bone: usize,
    pub overlay: bool,
    pub playing: bool,
    pub base: f32,
    pub start: f32,
    pub axis: usize,
    pub binding: Option<BindingDraft>,
}

/// Unsaved binding edits are applied only to the editor's rendered copy.
#[derive(Clone, Debug)]
pub struct BindingDraft {
    pub part: String,
    pub original: Option<super::Skin>,
    pub candidate: Option<super::Skin>,
    pub layer: usize,
    pub linked: bool,
}
