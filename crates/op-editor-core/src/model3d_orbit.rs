//! Stage pointer gestures. Keep the decoded meshes stable through input
//! ticks and persist only the final pose of a stage drag.

use crate::collab_gate::{
    CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabGateReason, CollabNodeField,
};

use super::{walkers, EditorState, Model3d, NodeId, PenNodeExt, StageTool, PREFIX};

/// Ephemeral pointer capture. Selecting a part and moving it share a
/// single undo entry, even when the pointer crosses a panel boundary.
#[derive(Clone, Debug)]
pub struct OrbitDrag {
    id: NodeId,
    start: [f32; 2],
    angles: [f32; 2],
    changed: bool,
    axis: Option<AxisDrag>,
    model: Box<Model3d>,
    generation: u64,
    page: usize,
    revision: u64,
    pending: bool,
}

#[derive(Clone, Debug)]
pub struct AxisDrag {
    pub axis: usize,
    pub tool: StageTool,
    pub direction: [f32; 2],
    pub initial: f32,
    pub part: String,
    pub units_per_pixel: f32,
}
impl EditorState {
    pub fn begin_axis(&mut self, point: [f32; 2], axis: AxisDrag, time: f32) -> bool {
        if axis.axis > 2
            || !self.begin_model_orbit(self.selection.anchor.clone(), point, None, time)
        {
            return false;
        }
        self.editor_ui.model_orbit.as_mut().unwrap().axis = Some(axis);
        true
    }
    pub fn begin_model_orbit(
        &mut self,
        id: NodeId,
        point: [f32; 2],
        part: Option<usize>,
        time: f32,
    ) -> bool {
        if !point.iter().all(|v| v.is_finite()) || !time.is_finite() || !self.model_editable(&id) {
            return false;
        }
        let Some(mut spec) =
            walkers::find_node(self.active_children(), &id).and_then(Model3d::read)
        else {
            return false;
        };
        self.set_single_selection(id.clone());
        let mut changed = false;
        if let Some(index) = part.filter(|i| *i < spec.parts.len() && *i != spec.active) {
            self.commit_history();
            spec.active = index;
            changed = self.set_model_3d(&id, &spec);
        }
        self.editor_ui.model_orbit = Some(OrbitDrag {
            id,
            start: point,
            angles: [
                spec.yaw + if spec.spin { time * 30. } else { 0. },
                spec.pitch,
            ],
            changed,
            axis: None,
            model: Box::new(spec),
            generation: self.document_generation(),
            revision: self.document_revision(),
            page: self.ui.active_page_index,
            pending: false,
        });
        true
    }

    pub fn model_editable(&self, id: &NodeId) -> bool {
        self.is_editable(id) && self.model_3d_gate().is_ok()
    }

    /// Whether the panel should present the scene as view-only. Waiting for
    /// the previous shared edit is brief, so it does not count.
    pub fn model_view_only(&self, id: &NodeId) -> bool {
        !self.is_editable(id)
            || self
                .model_3d_gate()
                .is_err_and(|reason| reason != CollabGateReason::PendingEdit)
    }

    /// Why the shared session refuses 3D edits right now, if it does.
    pub fn model_3d_gate(&self) -> Result<(), CollabGateReason> {
        self.editor_ui.collab.gate(
            CollabGateAction::Document(CollabDocumentMutation::NodeProperty(
                CollabNodeField::Model3d,
            )),
            CollabEditSource::User,
        )
    }

    /// Decoded pose used by the stage, inspector and layer selection.
    pub fn stage_preview(&self) -> Option<&Model3d> {
        let drag = self.editor_ui.model_orbit.as_ref()?;
        self.stage_node()?;
        drag.current(self).then_some(&drag.model)
    }

    fn committed_stage_pose(&self) -> Option<&crate::state::CommittedPose> {
        self.committed_pose.as_deref().filter(|pose| {
            pose.generation == self.document_generation()
                && pose.revision == self.document_revision()
                && pose.page == self.ui.active_page_index
                && pose.id == self.selection.anchor
        })
    }

    /// Prefer the live pointer pose. The final frame may reuse the exact
    /// same geometry after mouse-up without comparing the encoded payload
    /// separately for each panel, layout query and stage paint.
    pub fn stage_pose(&self) -> Option<&Model3d> {
        self.stage_preview().or_else(|| {
            let pose = self.committed_stage_pose()?;
            self.stage_node()?;
            Some(&*pose.model)
        })
    }

    /// A loader may patch the widget value in place only if its previous
    /// build immediately preceded this pose-only document edit.
    pub fn model_pose_since(&self, revision: u64) -> Option<(&str, &str)> {
        let pose = self.committed_stage_pose()?;
        if pose.previous != revision {
            return None;
        }
        let raw = self
            .stage_node()?
            .base()
            .explain
            .as_deref()?
            .strip_prefix(PREFIX)?;
        Some((pose.id.as_str(), raw))
    }

    /// Direct editor API calls keep their immediate document semantics.
    pub fn move_model_orbit(&mut self, x: f32, y: f32) -> bool {
        self.advance_orbit(x, y, false)
    }

    /// Hosts can preview a pose without re-encoding packed surfaces or
    /// invalidating the layout of the entire 2D page at pointer frequency.
    pub fn preview_model_orbit(&mut self, x: f32, y: f32) -> bool {
        self.advance_orbit(x, y, true)
    }

    fn advance_orbit(&mut self, x: f32, y: f32, preview: bool) -> bool {
        let Some(mut drag) = self.editor_ui.model_orbit.take() else {
            return false;
        };
        if !drag.current(self)
            || !self.model_editable(&drag.id)
            || !x.is_finite()
            || !y.is_finite()
            || !drag.update(x, y)
        {
            return false;
        }
        // An embedded model outside stage mode still paints from the
        // document. Write through there so the inline view stays live.
        if !preview || self.stage_node().is_none() {
            drag.flush(self);
        }
        self.editor_ui.model_orbit = Some(drag);
        true
    }

    pub fn finish_model_orbit(&mut self) -> bool {
        let Some(mut drag) = self.editor_ui.model_orbit.take() else {
            return false;
        };
        if drag.pending && drag.current(self) && self.model_editable(&drag.id) {
            let previous = drag.revision;
            drag.flush(self);
            if previous != drag.revision {
                self.committed_pose = Some(std::sync::Arc::new(crate::state::CommittedPose {
                    id: drag.id,
                    page: drag.page,
                    generation: drag.generation,
                    previous,
                    revision: drag.revision,
                    model: drag.model,
                }));
            }
        }
        true
    }
}

impl OrbitDrag {
    pub(super) fn targets(&self, id: &NodeId) -> bool {
        self.id == *id
    }

    pub fn has_pending_pose(&self) -> bool {
        self.pending
    }

    fn current(&self, state: &EditorState) -> bool {
        state.selection.anchor == self.id
            && state.document_generation() == self.generation
            && state.document_revision() == self.revision
            && state.ui.active_page_index == self.page
    }

    fn flush(&mut self, state: &mut EditorState) {
        if !self.pending {
            return;
        }
        let before = (!self.changed).then(|| state.snapshot_for_history());
        if state.set_model_3d(&self.id, &self.model) {
            // The gesture changed numeric fields only. The validated model
            // can reuse every surface and its GPU identity after release.
            if let Some(raw) = state
                .selected_node()
                .and_then(|node| node.base().explain.as_deref())
                .and_then(|value| value.strip_prefix(PREFIX))
            {
                self.model.remember(raw);
            }
            if let Some(before) = before {
                state.history_push_past(before);
            } else {
                state.mark_document_changed();
            }
            self.revision = state.document_revision();
            self.changed = true;
        }
        self.pending = false;
    }

    fn update(&mut self, x: f32, y: f32) -> bool {
        let dx = x - self.start[0];
        let dy = y - self.start[1];
        if !self.changed && !self.pending && dx.hypot(dy) <= 2. {
            return true;
        }
        let spec = &mut self.model;
        if let Some(axis) = &self.axis {
            let p = &mut spec.parts[spec.active];
            if p.locked || p.hidden || p.id != axis.part {
                return false;
            }
            let amount = (dx * axis.direction[0] + dy * axis.direction[1]) * axis.units_per_pixel;
            let value = axis.initial + amount;
            if !value.is_finite() {
                return false;
            }
            let i = axis.axis;
            let (dest, next) = match axis.tool {
                StageTool::Move => (&mut p.at[i], value.clamp(-1000., 1000.)),
                StageTool::Scale => (&mut p.size[i], value.clamp(1., 1000.)),
                StageTool::Rotate => (&mut p.rotate[i], value.rem_euclid(360.)),
                StageTool::View | StageTool::Pat | StageTool::Measure => return false,
            };
            if (*dest - next).abs() > 0.0001 {
                *dest = next;
                if spec.spin {
                    spec.yaw = self.angles[0].rem_euclid(360.);
                    spec.spin = false;
                }
                self.pending = true;
            }
        } else {
            let yaw = (self.angles[0] - dx * 0.6).rem_euclid(360.);
            let pitch = (self.angles[1] + dy * 0.5).clamp(-85., 85.);
            if !yaw.is_finite() || !pitch.is_finite() {
                return false;
            }
            if yaw != spec.yaw || pitch != spec.pitch || spec.spin {
                spec.yaw = yaw;
                spec.pitch = pitch;
                spec.spin = false;
                self.pending = true;
            }
        }
        true
    }
}
