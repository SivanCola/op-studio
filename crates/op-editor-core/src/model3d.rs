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

#[path = "model_rig.rs"]
mod rig;
pub use rig::{Bone, Clip, Influence, Key, Palette, Rig, Skin, Track, VertexWeights};

pub use op_util::MODEL_3D_PREFIX as PREFIX;
pub const MAX_PARTS: usize = 256;
/// World-space scale used by both the stage ruler and GLB export.
pub const STAGE_UNITS_PER_METER: f32 = 100.;
/// Count every surface instance, including hidden parts, before constructing a stage.
pub const MAX_CUSTOM_TRIANGLES: usize = 1_600_000;
/// Multiple directional surfaces share one stage limit. Keep their per-mesh
/// decompression and total triangle limits independent of the JSON size.
pub const MAX_SCENE_BYTES: usize = 32 * 1024 * 1024;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StageTool {
    #[default]
    Move,
    Rotate,
    Scale,
    View,
    Pat,
    Measure,
}

#[path = "stage_interaction.rs"]
mod interaction;
pub use interaction::{BindingDraft, RigPreview, StagePat, StageRuler, StageSnap, StageState};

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
    pub skin: Option<Skin>,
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
            skin: None,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rig: Option<Rig>,
    pub shadows: bool,
    #[serde(skip_serializing_if = "off")]
    pub softbox: bool,
    pub fov: f32,
    /// Vertical span in stage units at zoom 1. Unset for perspective.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orthographic_height: Option<f32>,
    /// World-space centre of the orbit. Does not move or reparent parts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub camera_target: Option<[f32; 3]>,
    pub fill_light: f32,
}
// The serialized value, never a node id, identifies the decoded mesh.
// A committed pose can seed this same single-entry cache without reparsing.
thread_local! {
    static LAST_MODEL: std::cell::RefCell<Option<(String, Model3d)>> = const { std::cell::RefCell::new(None) };
    /// Names the content of [`LAST_MODEL`]; never repeats, on any thread.
    static LAST_STAMP: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
static NEXT_STAMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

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
            rig: None,
            shadows: false,
            softbox: false,
            fov: 36.,
            orthographic_height: None,
            camera_target: None,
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
        if self
            .orthographic_height
            .is_some_and(|h| !(0.01..=100_000.).contains(&h))
        {
            return Err("expected orthographic_height in 0.01..100000 or null".into());
        }
        if self
            .camera_target
            .is_some_and(|p| p.iter().any(|v| !(-100_000.0..=100_000.).contains(v)))
        {
            return Err("expected camera_target coordinates in -100000..100000 or null".into());
        }
        if !(6.0..=100.).contains(&self.fov) || !(0.0..=1.).contains(&self.fill_light) {
            return Err("expected FOV 6..100 degrees and fill light 0..1".into());
        }
        if let Some(rig) = &self.rig {
            rig.validate()?;
        }
        let mut names = HashSet::new();
        let mut triangles = 0;
        for p in &self.parts {
            if let Some(skin) = &p.skin {
                skin.validate(self.rig.as_ref().ok_or("binding requires a skeleton")?)?;
            }
            if let Some(surface) = &p.surface {
                triangles += surface.mesh.indices().len() / 3;
            }
            if triangles > MAX_CUSTOM_TRIANGLES {
                return Err(format!(
                    "3D stage exceeds {MAX_CUSTOM_TRIANGLES} custom triangles"
                ));
            }
            if p.group.len() > 96 || p.group.chars().any(char::is_control) {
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
        if raw.len() > MAX_SCENE_BYTES {
            return Err("3D scene exceeds 32 MiB".into());
        }
        // The inspector, stage, layers and pointer handlers all sample the same
        // scene. Reuse its decoded model but never key this by an ambiguous id.
        if let Some(model) = LAST_MODEL.with(|c| {
            c.borrow()
                .as_ref()
                .filter(|(key, _)| key == raw)
                .map(|(_, s)| s.clone())
        }) {
            return Ok(model);
        }
        let spec: Self = serde_json::from_str(raw).map_err(|e| e.to_string())?;
        spec.validate()?;
        spec.remember(raw);
        Ok(spec)
    }
    fn remember(&self, raw: &str) {
        LAST_MODEL.with(|c| *c.borrow_mut() = Some((raw.into(), self.clone())));
        LAST_STAMP.set(NEXT_STAMP.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    }

    pub fn read(node: &PenNode) -> Option<Self> {
        let PenNode::Rectangle(n) = node else {
            return None;
        };
        Self::parse(n.base.explain.as_deref()?.strip_prefix(PREFIX)?).ok()
    }
    pub fn encode(&self) -> Result<String, String> {
        self.validate()?;
        let surfaces: usize = self
            .parts
            .iter()
            .filter_map(|p| p.surface.as_ref())
            .map(|s| s.encoded_len())
            .sum();
        if surfaces > MAX_SCENE_BYTES {
            return Err("3D scene exceeds 32 MiB".into());
        }
        let mut bytes = Vec::with_capacity(surfaces + self.parts.len() * 512 + PREFIX.len());
        bytes.extend_from_slice(PREFIX.as_bytes());
        serde_json::to_writer(&mut bytes, self).map_err(|e| e.to_string())?;
        if bytes.len() - PREFIX.len() > MAX_SCENE_BYTES {
            return Err("3D scene exceeds 32 MiB".into());
        }
        String::from_utf8(bytes).map_err(|e| e.to_string())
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
        let mut allocator = self.document_ids(1).map_err(|_| "id allocation failed")?;
        self.model_3d_node_with_allocator(spec, name, bounds, &mut allocator)
    }

    fn model_3d_node_with_allocator(
        &self,
        spec: &Model3d,
        name: &str,
        [x, y, w, h]: [i32; 4],
        allocator: &mut DocumentIdAllocator,
    ) -> Result<(NodeId, PenNode), String> {
        if w <= 0 || h <= 0 || w > 16384 || h > 16384 {
            return Err("invalid 3D layer dimensions".into());
        }
        let explain = spec.encode()?;
        let id = allocator
            .allocate(&mut self.collect_node_ids())
            .map_err(|_| "id allocation failed")?;
        let mut node = build_leaf_node("rect", id.as_str(), name, x, y, w, h)
            .ok_or("cannot create viewport")?;
        node.base_mut().explain = Some(explain);
        Ok((id, node))
    }

    pub fn create_model_3d(&mut self, spec: Model3d, centre: (f64, f64)) -> Option<NodeId> {
        let mut allocator = self.document_ids(1).ok()?;
        self.create_model_3d_with_allocator(spec, centre, &mut allocator)
    }

    /// Insert a 3D layer whose id comes from the shared session's namespace.
    pub fn create_model_3d_with_allocator(
        &mut self,
        spec: Model3d,
        centre: (f64, f64),
        allocator: &mut DocumentIdAllocator,
    ) -> Option<NodeId> {
        self.model_3d_gate().ok()?;
        let bounds = [
            (centre.0 - 150.).round() as i32,
            (centre.1 - 150.).round() as i32,
            300,
            300,
        ];
        let (id, node) = self
            .model_3d_node_with_allocator(&spec, "3D", bounds, allocator)
            .ok()?;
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
        let Some(stored) = walkers::find_node(self.active_children(), id) else {
            return false;
        };
        // Camera changes can come from the compass, a drag or the inspector.
        // Keep a current ruler only when the measured surfaces stay put.
        let Some(keep_ruler) = self.with_model(stored, |old| {
            self.stage_ruler().is_some()
                && id == &self.selection.anchor
                && !spec.spin
                && old.parts == spec.parts
                && old.rig == spec.rig
        }) else {
            return false;
        };
        let Ok(encoded) = spec.encode() else {
            return false;
        };
        if stored.base().explain.as_deref() == Some(&encoded) {
            return false;
        }
        let Some(node) = self.node_mut(id) else {
            return false;
        };
        node.base_mut().explain = Some(encoded);
        if keep_ruler {
            if let Some(ruler) = &mut self.editor_ui.stage.ruler {
                ruler.epoch = self.doc.epoch();
            }
        } else {
            self.editor_ui.stage.ruler = None;
        }
        // A separate edit must not be overwritten by an older pointer draft.
        if self
            .editor_ui
            .model_orbit
            .as_ref()
            .is_some_and(|drag| drag.targets(id))
        {
            self.editor_ui.model_orbit = None;
        }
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

#[path = "model3d_orbit.rs"]
mod orbit;
pub use orbit::{AxisDrag, OrbitDrag};

impl EditorState {
    pub fn composer_collapsed(&self) -> bool {
        if self.stage_active() {
            !self.editor_ui.stage.composer_open && !self.chat.focused
        } else {
            self.editor_ui.composer_collapsed
        }
    }
    pub fn stage_active(&self) -> bool {
        self.stage_pose().is_some() || self.stage_model(|_| ()).is_some()
    }
    pub fn stage_spec(&self) -> Option<Model3d> {
        self.stage_pose()
            .cloned()
            .or_else(|| self.stage_model(Model3d::clone))
    }

    /// Read the stage's stored model. A sculpted scene is tens of megabytes of
    /// text and several widgets ask on every frame, so once that text has been
    /// matched against the decoded model it is not compared again until the
    /// document or the decoded model changes.
    fn stage_model<T>(&self, read: impl FnOnce(&Model3d) -> T) -> Option<T> {
        self.with_model(self.stage_node()?, read)
    }

    /// [`Model3d::read`] for a node of this document, sharing the check above.
    pub fn read_model_3d(&self, node: &PenNode) -> Option<Model3d> {
        self.with_model(node, Model3d::clone)
    }

    fn with_model<T>(&self, node: &PenNode, read: impl FnOnce(&Model3d) -> T) -> Option<T> {
        let PenNode::Rectangle(n) = node else {
            return None;
        };
        let raw = n.base.explain.as_deref()?.strip_prefix(PREFIX)?;
        let text = (raw.as_ptr() as usize, raw.len());
        if self.stage_model_checked() != Some((text, LAST_STAMP.get())) {
            Model3d::parse(raw).ok()?;
            self.set_stage_model_checked((text, LAST_STAMP.get()));
        }
        LAST_MODEL.with(|c| c.borrow().as_ref().map(|(_, model)| read(model)))
    }

    fn stage_node(&self) -> Option<&PenNode> {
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
        Some(node)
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
        let ui = &mut self.editor_ui.stage;
        let zoom = ui.ruler_fit.as_mut().unwrap_or(&mut ui.wheel_zoom);
        *zoom = (*zoom + delta * 0.0015).clamp(-1.5, 1.4);
        true
    }
    pub fn close_stage(&mut self) -> bool {
        if self.stage_spec().is_none() {
            return false;
        }
        self.finish_model_orbit();
        self.editor_ui.stage.reset_ruler_view();
        self.editor_ui.stage.layout_for = self.selection.anchor.clone();
        true
    }
}

#[path = "model3d_merge.rs"]
mod merge;
pub use merge::merge_scene_text;
#[path = "model3d_fields.rs"]
mod fields;
pub use fields::Field3d;
#[cfg(test)]
#[path = "model3d_tests.rs"]
mod tests;
