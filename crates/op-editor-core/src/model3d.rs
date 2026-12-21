//! Native, editable solids in a design layer. Like generators, we persist a
//! versioned spec in the canonical node's explain field. The outer rectangle
//! owns layout, clipping, blend, effects and ordinary 2D children. No asset
//! registry, process or file reference is needed to reconstruct the geometry.
use crate::pen_node_ext::PenNodeExt;
use crate::{
    command_node::build_leaf_node, walkers, DocumentIdAllocator, EditorCommand, EditorState,
    IdAllocator, NodeId,
};
use jian_ops_schema::node::PenNode;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const PREFIX: &str = "op:3d ";
pub const MAX_PARTS: usize = 256;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StageTool {
    #[default]
    Move,
    Rotate,
    Scale,
    View,
    Pat,
}

#[path = "stage_interaction.rs"]
mod interaction;
pub use interaction::{StagePat, StageState};

fn coat_roughness() -> f32 {
    0.15
}
fn sheen_roughness() -> f32 {
    0.45
}
fn default_coat(v: &f32) -> bool {
    *v == coat_roughness()
}
fn default_sheen(v: &f32) -> bool {
    *v == sheen_roughness()
}
fn default_roughness() -> f32 {
    0.72
}
fn off(value: &bool) -> bool {
    !*value
}
pub const SWATCHES: [&str; 10] = [
    "#7662F6", "#458BFF", "#20C7D0", "#2AC68A", "#FBBB3B", "#FF7853", "#FF6397", "#FFB7C6",
    "#FFF2D9", "#363244",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Solid {
    #[default]
    Box,
    Sphere,
    Cylinder,
    Cone,
    Torus,
    Capsule,
}
impl Solid {
    pub const ALL: [Self; 6] = [
        Self::Box,
        Self::Sphere,
        Self::Cylinder,
        Self::Cone,
        Self::Torus,
        Self::Capsule,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Box => "Box",
            Self::Sphere => "Sphere",
            Self::Cylinder => "Cylinder",
            Self::Cone => "Cone",
            Self::Torus => "Torus",
            Self::Capsule => "Capsule",
        }
    }
}

#[path = "model_finish.rs"]
mod finish;
pub use finish::Finish;
fn default_repeat() -> f32 {
    12.
}
fn opaque(value: &f32) -> bool {
    *value == 1.
}
fn solid(value: &f32) -> bool {
    *value == 0.
}
fn unit_default() -> f32 {
    1.
}
fn default_size() -> [f32; 3] {
    [140.; 3]
}
fn default_color() -> String {
    SWATCHES[0].into()
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub id: String,
    pub kind: Solid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<crate::model_surface::Surface>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default, skip_serializing_if = "off")]
    pub hidden: bool,
    #[serde(default, skip_serializing_if = "off")]
    pub locked: bool,
    #[serde(default)]
    pub at: [f32; 3],
    #[serde(default = "default_size")]
    pub size: [f32; 3],
    #[serde(default)]
    pub rotate: [f32; 3],
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default = "unit_default", skip_serializing_if = "opaque")]
    pub opacity: f32,
    #[serde(default, skip_serializing_if = "solid")]
    pub openwork: f32,
    #[serde(default)]
    pub metallic: f32,
    #[serde(default = "default_roughness")]
    pub roughness: f32,
    #[serde(default = "unit_default", skip_serializing_if = "opaque")]
    pub specular: f32,
    #[serde(default, skip_serializing_if = "solid")]
    pub clearcoat: f32,
    #[serde(default = "coat_roughness", skip_serializing_if = "default_coat")]
    pub coat_roughness: f32,
    #[serde(default, skip_serializing_if = "solid")]
    pub sheen: f32,
    #[serde(default = "sheen_roughness", skip_serializing_if = "default_sheen")]
    pub sheen_roughness: f32,
    #[serde(default, skip_serializing_if = "solid")]
    pub anisotropy: f32,
    #[serde(default)]
    pub emission: f32,
    #[serde(default)]
    pub finish: Finish,
    #[serde(default = "default_repeat")]
    pub tile_size: f32,
    #[serde(default = "unit_default")]
    pub bump: f32,
    #[serde(default)]
    pub smooth: f32,
}
impl Part {
    pub fn new(id: String, kind: Solid) -> Self {
        Self {
            id,
            kind,
            surface: None,
            group: String::new(),
            hidden: false,
            locked: false,
            at: [0.; 3],
            size: default_size(),
            rotate: [0.; 3],
            color: default_color(),
            opacity: 1.,
            openwork: 0.,
            metallic: 0.,
            roughness: default_roughness(),
            specular: 1.0,
            clearcoat: 0.0,
            coat_roughness: 0.15,
            sheen: 0.0,
            sheen_roughness: 0.45,
            anisotropy: 0.0,
            emission: 0.,
            finish: Finish::Plain,
            tile_size: default_repeat(),
            bump: unit_default(),
            smooth: 0.,
        }
    }
    pub fn rgb(&self) -> Option<[u8; 3]> {
        let [r, g, b, _] = op_util::hex_color::parse_hex_rgba8(
            &self.color,
            op_util::hex_color::HexOptions {
                require_hash: true,
                allow_alpha: false,
                allow_rgba_shorthand: false,
                allow_rgb_shorthand: false,
            },
        )?;
        Some([r, g, b])
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Model3d {
    pub version: u8,
    pub parts: Vec<Part>,
    pub active: usize,
    /// Orbit, elevation and light azimuth in degrees.
    pub yaw: f32,
    pub pitch: f32,
    pub light: f32,
    pub zoom: f32,
    pub spin: bool,
    pub shadows: bool,
    #[serde(skip_serializing_if = "off")]
    pub softbox: bool,
    pub fov: f32,
    pub fill_light: f32,
}
impl Default for Model3d {
    fn default() -> Self {
        Self {
            version: 1,
            parts: vec![Part::new("Box 1".into(), Solid::Box)],
            active: 0,
            yaw: 32.,
            pitch: 22.,
            light: -46.,
            zoom: 1.,
            spin: false,
            shadows: false,
            softbox: false,
            fov: 36.,
            fill_light: 0.65,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control3d {
    Kind(Solid),
    FinishType(Finish),
    Sculpt(bool),
    Color(usize),
    Previous,
    Next,
    Add,
    Duplicate,
    Remove,
    Move(usize, i8),
    Size(usize, i8),
    Rotate(usize, i8),
    Orbit(i8),
    Tilt(i8),
    Light(i8),
    Zoom(i8),
    Spin,
    Shadows,
    Softbox,
    Visibility,
    Lock,
    Reset,
}

impl Model3d {
    pub fn validate(&self) -> Result<(), String> {
        if self.version != 1
            || self.parts.is_empty()
            || self.parts.len() > MAX_PARTS
            || self.active >= self.parts.len()
        {
            return Err("3D v1 requires 1..256 parts and a valid active index".into());
        }
        if !(-85.0..=85.0).contains(&self.pitch)
            || !(0.1..=4.).contains(&self.zoom)
            || !self.yaw.is_finite()
            || !self.light.is_finite()
        {
            return Err("invalid 3D view: pitch -85..85, zoom 0.1..4".into());
        }
        if !(6.0..=100.).contains(&self.fov) || !(0.0..=1.).contains(&self.fill_light) {
            return Err("expected FOV 6..100 degrees and fill light 0..1".into());
        }
        let mut names = HashSet::new();
        let mut triangles = 0;
        for p in &self.parts {
            if let Some(surface) = &p.surface {
                triangles += surface.mesh.indices().len() / 3;
            }
            if triangles > 1_200_000 || p.group.len() > 96 || p.group.chars().any(char::is_control)
            {
                return Err("surface or group limit exceeded".into());
            }
            if p.id.trim().is_empty()
                || p.id.len() > 96
                || p.id.chars().any(char::is_control)
                || !names.insert(&p.id)
            {
                return Err("part IDs must be unique, non-empty and at most 96 bytes".into());
            }
            if !(0.0..=4.).contains(&p.bump)
                || !(0.1..=1000.).contains(&p.tile_size)
                || !(0.0..=180.).contains(&p.smooth)
            {
                return Err("expected bump 0..4, tile_size 0.1..1000, smooth 0..180".into());
            }
            if [
                p.specular,
                p.clearcoat,
                p.coat_roughness,
                p.sheen,
                p.sheen_roughness,
                p.anisotropy,
            ]
            .into_iter()
            .any(|v| !(0.0..=1.).contains(&v))
            {
                return Err(format!("{}: specular, clearcoat, coat_roughness, sheen, sheen_roughness and anisotropy must be in 0..1",p.id));
            }
            if [p.metallic, p.roughness, p.emission, p.opacity, p.openwork]
                .into_iter()
                .any(|x| !(0.0..=1.0).contains(&x))
                || p.rgb().is_none()
                || p.color.len() != 7
                || p.at.iter().any(|v| !(-1000.0..=1000.0).contains(v))
                || p.size.iter().any(|v| !(1.0..=1000.0).contains(v))
                || p.rotate.iter().any(|v| !v.is_finite())
            {
                return Err(format!("{}: expected #RRGGBB, coordinates -1000..1000, dimensions 1..1000 and finite angles",p.id));
            }
        }
        Ok(())
    }
    pub fn parse(raw: &str) -> Result<Self, String> {
        if raw.len() > 24 * 1024 * 1024 {
            return Err("3D scene exceeds 24 MiB".into());
        }
        // The inspector, stage, layers and pointer handlers all sample the same
        // scene. Reuse its decoded model but never key this by an ambiguous id.
        thread_local! {static LAST:std::cell::RefCell<Option<(String,Model3d)>>=const{std::cell::RefCell::new(None)};}
        if let Some(model) = LAST.with(|c| {
            c.borrow()
                .as_ref()
                .filter(|(key, _)| key == raw)
                .map(|(_, s)| s.clone())
        }) {
            return Ok(model);
        }
        let spec: Self = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        spec.validate()?;
        LAST.with(|c| *c.borrow_mut() = Some((raw.into(), spec.clone())));
        Ok(spec)
    }
    pub fn read(node: &PenNode) -> Option<Self> {
        let PenNode::Rectangle(n) = node else {
            return None;
        };
        Self::parse(n.base.explain.as_deref()?.strip_prefix(PREFIX)?).ok()
    }
    pub fn encode(&self) -> Result<String, String> {
        self.validate()?;
        let raw = serde_json::to_string(self).map_err(|e| e.to_string())?;
        if raw.len() > 24 * 1024 * 1024 {
            return Err("3D scene exceeds 24 MiB".into());
        }
        Ok(format!("{PREFIX}{raw}"))
    }
    fn free_name(&self, kind: Solid) -> String {
        (1..)
            .map(|i| format!("{} {i}", kind.name()))
            .find(|id| !self.parts.iter().any(|p| &p.id == id))
            .unwrap()
    }
    pub fn change(&mut self, control: Control3d) {
        use Control3d::*;
        let i = self.active;
        let n = self.parts.len();
        let part = &mut self.parts[i];
        match control {
            _ if part.locked
                && matches!(
                    control,
                    Kind(_)
                        | Sculpt(_)
                        | FinishType(_)
                        | Color(_)
                        | Remove
                        | Move(..)
                        | Size(..)
                        | Rotate(..)
                ) => {}
            Sculpt(relief) => {
                part.surface = Some(crate::model_surface::Surface::prototype(relief));
                part.smooth = if relief { 72. } else { 52. };
                let preset = if relief { Finish::Stone } else { Finish::Gold };
                part.apply_finish(preset);
            }
            FinishType(f) => {
                part.apply_finish(f);
            }
            Kind(k) => {
                part.kind = k;
                part.surface = None;
            }
            Color(c) if c < SWATCHES.len() => part.color = SWATCHES[c].into(),
            Previous => self.active = (i + n - 1) % n,
            Next => self.active = (i + 1) % n,
            Add | Duplicate if n < MAX_PARTS => {
                let mut p = if control == Add {
                    let mut fresh = Part::new(String::new(), Solid::Sphere);
                    fresh.size = [78.; 3];
                    fresh.color = SWATCHES[(n + 4) % SWATCHES.len()].into();
                    fresh.at = [64., 42., 62.];
                    if n > 1 {
                        fresh.at[0] -= 32. * (n % 5) as f32;
                    }
                    fresh
                } else {
                    let mut copy = part.clone();
                    copy.locked = false;
                    copy.hidden = false;
                    copy.at[0] = (copy.at[0] + 28.).min(1000.);
                    copy.at[2] = (copy.at[2] + 18.).min(1000.);
                    copy
                };
                p.id = self.free_name(p.kind);
                self.parts.push(p);
                self.active = n;
            }
            Remove if n > 1 => {
                self.parts.remove(i);
                self.active = i.min(n - 2);
            }
            Move(axis, d) if axis < 3 => {
                part.at[axis] = (part.at[axis] + f32::from(d) * 10.).clamp(-1000., 1000.)
            }
            Size(axis, d) if axis < 3 => {
                part.size[axis] = (part.size[axis] + f32::from(d) * 10.).clamp(1., 1000.)
            }
            Rotate(axis, d) if axis < 3 => {
                part.rotate[axis] = (part.rotate[axis] + f32::from(d) * 15.).rem_euclid(360.)
            }
            Orbit(d) => self.yaw = (self.yaw + f32::from(d) * 15.).rem_euclid(360.),
            Tilt(d) => self.pitch = (self.pitch + f32::from(d) * 10.).clamp(-85., 85.),
            Light(d) => self.light = (self.light + f32::from(d) * 30.).rem_euclid(360.),
            Zoom(d) => self.zoom = (self.zoom + f32::from(d) * 0.1).clamp(0.1, 4.),
            Spin => self.spin = !self.spin,
            Shadows => self.shadows = !self.shadows,
            Softbox => self.softbox = !self.softbox,
            Visibility => part.hidden = !part.hidden,
            Lock => part.locked = !part.locked,
            Reset => {
                let d = Self::default();
                self.yaw = d.yaw;
                self.pitch = d.pitch;
                self.light = d.light;
                self.fov = d.fov;
                self.fill_light = d.fill_light;
                self.zoom = d.zoom;
                self.spin = false;
            }
            _ => {}
        }
    }
}

impl EditorState {
    /// Build a native design layer using the document's own id allocator.
    pub fn model_3d_node(
        &self,
        spec: &Model3d,
        name: &str,
        bounds: [i32; 4],
    ) -> Result<(NodeId, PenNode), String> {
        let [x, y, w, h] = bounds;
        if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
            return Err("invalid 3D layer dimensions".into());
        }
        let mut ids = self.collect_node_ids();
        let id = DocumentIdAllocator::sequential_for_document(&self.doc)
            .and_then(|mut alloc| alloc.allocate(&mut ids))
            .map_err(|_| "id allocation failed")?;
        let mut node = build_leaf_node("rect", id.as_str(), name, x, y, w, h)
            .ok_or("cannot create viewport")?;
        node.base_mut().explain = Some(spec.encode()?);
        Ok((id, node))
    }

    pub fn create_model_3d(&mut self, spec: Model3d, centre: (f64, f64)) -> Option<NodeId> {
        use crate::collab_gate::{
            CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabGatePolicy,
            CollabUnsupportedFeature,
        };
        CollabGatePolicy::from(&self.editor_ui.collab)
            .check(
                CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                    CollabUnsupportedFeature::UnsupportedNodeProperty,
                )),
                CollabEditSource::User,
            )
            .ok()?;
        let bounds = [
            (centre.0 - 150.).round() as i32,
            (centre.1 - 150.).round() as i32,
            300,
            300,
        ];
        let (id, node) = self.model_3d_node(&spec, "3D", bounds).ok()?;
        self.commit_history();
        self.active_children_mut().insert(0, node);
        self.editor_ui.stage = Default::default();
        self.set_single_selection(id.clone());
        Some(id)
    }

    /// The inspector and drag handler own their undo boundaries.
    pub fn set_model_3d(&mut self, id: &NodeId, spec: &Model3d) -> bool {
        if !self.is_editable(id) {
            return false;
        }
        let Ok(encoded) = spec.encode() else {
            return false;
        };
        let Some(node) = walkers::find_node_mut(self.active_children_mut(), id) else {
            return false;
        };
        if Model3d::read(node).is_none() || node.base().explain.as_deref() == Some(&encoded) {
            return false;
        }
        node.base_mut().explain = Some(encoded);
        true
    }
    pub fn change_selected_model_3d(&mut self, control: Control3d) -> bool {
        let Some(mut spec) = self.selected_node().and_then(Model3d::read) else {
            return false;
        };
        if control == Control3d::Reset {
            self.editor_ui.stage.wheel_zoom = 0.;
        }
        if matches!(
            control,
            Control3d::Kind(_)
                | Control3d::Sculpt(_)
                | Control3d::Next
                | Control3d::Previous
                | Control3d::Add
                | Control3d::Remove
                | Control3d::Duplicate
        ) {
            self.editor_ui.stage.expanded_shapes = false;
        }
        spec.change(control);
        self.set_model_3d(&self.selection.anchor.clone(), &spec)
    }
    pub fn patch_model_3d_command(
        &self,
        id: NodeId,
        spec: &Model3d,
    ) -> Result<EditorCommand, String> {
        if !self.is_editable(&id)
            || walkers::find_node(self.active_children(), &id)
                .and_then(Model3d::read)
                .is_none()
        {
            return Err("expected an editable 3D layer on the active page".into());
        }
        Ok(EditorCommand::Batch {
            commands: vec![EditorCommand::PatchNodeData {
                node_id: id,
                patch_json: serde_json::json!({"explain":spec.encode()?}).to_string(),
                page_id: None,
            }],
        })
    }
}

/// Ephemeral pointer capture. A camera gesture receives a single history
/// entry on its first real change, even if it crosses the panel boundary.
#[derive(Clone, Debug)]
pub struct OrbitDrag {
    id: NodeId,
    start: [f32; 2],
    angles: [f32; 2],
    changed: bool,
    axis: Option<AxisDrag>,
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
    pub fn composer_collapsed(&self) -> bool {
        if self.stage_active() {
            !self.editor_ui.stage.composer_open && !self.chat.focused
        } else {
            self.editor_ui.composer_collapsed
        }
    }
    pub fn stage_active(&self) -> bool {
        self.stage_spec().is_some()
    }
    pub fn stage_spec(&self) -> Option<Model3d> {
        if self.selection_count() != 1
            || self.selection.anchor == self.editor_ui.stage.layout_for
            || self.tool != crate::Tool::Select
            || self.editor_ui.works_reader_visible()
            || self.editor_ui.preview.mode
        {
            return None;
        }
        let node = self.selected_node()?;
        if node.base().visible == Some(false) {
            return None;
        }
        Model3d::read(node)
    }
    pub fn stage_shortcut(&mut self, control: Control3d) -> Option<bool> {
        self.stage_spec()?;
        Some(
            self.model_editable(&self.selection.anchor)
                && crate::host_press_transitions::with_doc_history(self, |s| {
                    s.change_selected_model_3d(control)
                }),
        )
    }
    pub fn zoom_stage(&mut self, delta: f32) -> bool {
        if self.stage_spec().is_none() || !delta.is_finite() {
            return false;
        }
        self.editor_ui.stage.wheel_zoom =
            (self.editor_ui.stage.wheel_zoom + delta * 0.0015).clamp(-1.5, 1.4);
        true
    }
    pub fn close_stage(&mut self) -> bool {
        if self.stage_spec().is_none() {
            return false;
        }
        self.editor_ui.stage.layout_for = self.selection.anchor.clone();
        self.editor_ui.model_orbit = None;
        true
    }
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
        if !self.model_editable(&id) {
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
        });
        true
    }

    pub fn model_editable(&self, id: &NodeId) -> bool {
        use crate::collab_gate::{
            CollabDocumentMutation, CollabEditSource, CollabGateAction, CollabGatePolicy,
            CollabUnsupportedFeature,
        };
        self.is_editable(id)
            && CollabGatePolicy::from(&self.editor_ui.collab)
                .check(
                    CollabGateAction::Document(CollabDocumentMutation::Unsupported(
                        CollabUnsupportedFeature::UnsupportedNodeProperty,
                    )),
                    CollabEditSource::User,
                )
                .is_ok()
    }
    pub fn move_model_orbit(&mut self, x: f32, y: f32) -> bool {
        let Some(mut drag) = self.editor_ui.model_orbit.take() else {
            return false;
        };
        if self.selection.anchor != drag.id
            || !self.model_editable(&drag.id)
            || !x.is_finite()
            || !y.is_finite()
        {
            return false;
        }
        let Some(mut spec) = self.selected_node().and_then(Model3d::read) else {
            return false;
        };
        let dx = x - drag.start[0];
        let dy = y - drag.start[1];
        if let Some(axis) = &drag.axis {
            let p = &mut spec.parts[spec.active];
            if p.locked || p.hidden || p.id != axis.part {
                return false;
            }
            let amount = (dx * axis.direction[0] + dy * axis.direction[1]) * axis.units_per_pixel;
            let value = axis.initial + amount;
            let i = axis.axis;
            let (dest, next) = match axis.tool {
                StageTool::Move => (&mut p.at[i], value.clamp(-1000., 1000.)),
                StageTool::Scale => (&mut p.size[i], value.clamp(1., 1000.)),
                StageTool::Rotate => (&mut p.rotate[i], value.rem_euclid(360.)),
                StageTool::View | StageTool::Pat => return false,
            };
            if (drag.changed || dx.hypot(dy) > 2.) && (*dest - next).abs() > 0.0001 {
                *dest = next;
                if spec.spin {
                    spec.yaw = drag.angles[0].rem_euclid(360.);
                    spec.spin = false;
                }
                if !drag.changed {
                    self.commit_history();
                    drag.changed = true;
                } else {
                    self.mark_document_changed();
                }
                self.set_model_3d(&drag.id, &spec);
            }
        } else if drag.changed || dx.hypot(dy) > 2. {
            let yaw = (drag.angles[0] - dx * 0.6).rem_euclid(360.);
            let pitch = (drag.angles[1] + dy * 0.5).clamp(-85., 85.);
            if yaw != spec.yaw || pitch != spec.pitch || spec.spin {
                spec.yaw = yaw;
                spec.pitch = pitch;
                spec.spin = false;
                if !drag.changed {
                    self.commit_history();
                    drag.changed = true;
                } else {
                    self.mark_document_changed();
                }
                self.set_model_3d(&drag.id, &spec);
            }
        }
        self.editor_ui.model_orbit = Some(drag);
        true
    }
}

#[path = "model3d_fields.rs"]
mod fields;
pub use fields::Field3d;
#[cfg(test)]
#[path = "model3d_tests.rs"]
mod tests;
