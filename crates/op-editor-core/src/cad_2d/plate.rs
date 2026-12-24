//! A flat part is an explicit set of native object references on one board.
//! No copied paths or persisted triangles. Ordinary notes and construction
//! lines never become manufacturing geometry by proximity.
use super::{layers, Board, DraftError, Entity, Object, Point, Shape};
use crate::{EditorState, IdAllocator, NodeId, PenNodeExt};
use jian_ops_schema::node::PenNode;
use serde::{Deserialize, Serialize};
use serde_json::Value;

mod contour;
mod solid;
pub use solid::PlateMesh;
mod controls;
mod edit;
pub use controls::{PartInput, PartMode, PartPanel};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlateIssue {
    CurvedPath,
    Open,
    SelfCross,
    Outside,
    Overlap,
    Size,
    Limit,
    Missing,
    Linked,
}

impl PlateIssue {
    pub fn key(self) -> &'static str {
        match self {
            Self::Open => "cad.partOpen",
            Self::CurvedPath => "cad.partCurved",
            Self::SelfCross => "cad.partCross",
            Self::Outside => "cad.partOutside",
            Self::Overlap => "cad.partOverlap",
            Self::Size => "cad.partSize",
            Self::Limit => "cad.partLimit",
            Self::Missing => "cad.partMissing",
            Self::Linked => "cad.partLinked",
        }
    }
    pub fn message(self) -> &'static str {
        match self {
            Self::CurvedPath => "plate contours cannot contain bulged polyline segments",
            Self::Open => "use a circle, rectangle or closed straight polyline",
            Self::SelfCross => "self-intersecting or overlapping contour",
            Self::Outside => "opening touches or crosses the exterior",
            Self::Overlap => "openings overlap, nest or touch",
            Self::Size => "invalid part dimensions",
            Self::Limit => "exceeded contour or vertex limit",
            Self::Missing => "part reference missing or unsupported",
            Self::Linked => "unlink the part before removing its outline",
        }
    }
}
impl From<PlateIssue> for DraftError {
    fn from(i: PlateIssue) -> Self {
        Self::Plate(i)
    }
}
type Result<T> = std::result::Result<T, DraftError>;
use PlateIssue as Issue;

#[derive(Clone, Debug)]
pub enum PlateEdit {
    Define {
        outer: NodeId,
        cuts: Vec<NodeId>,
        thickness: f64,
    },
    Resize {
        size: Point,
        thickness: f64,
    },
    Hole {
        center: Point,
        diameter: f64,
    },
    Window {
        center: Point,
        size: Point,
    },
    Grid {
        columns: usize,
        rows: usize,
        inset: Point,
        diameter: f64,
    },
    ChangeGrid {
        inset: Point,
        diameter: f64,
    },
    Remove(NodeId),
    Unlink,
}

/// Interpolate between two margins for an equally spaced array, or
/// preserve the current distance from a chosen edge.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
enum Pin {
    Low,
    High,
    Proportional,
    Span { fraction: f64, margin: f64 },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Member {
    id: String,
    axes: [Pin; 2],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Definition {
    version: u8,
    thickness: f64,
    outer: String,
    cuts: Vec<Member>,
}

#[derive(Clone, Debug)]
pub struct Plate {
    pub outer: Object,
    pub cuts: Vec<Object>,
    pub thickness: f64,
    pub low: Point,
    pub high: Point,
    pub area: f64,
    pub clearance: Option<f64>,
}

impl Plate {
    pub fn size(&self) -> Point {
        self.high - self.low
    }
    pub fn contains(&self, id: &NodeId) -> bool {
        self.outer.id == *id || self.cuts.iter().any(|o| &o.id == id)
    }
    pub fn summary(&self) -> Value {
        serde_json::json!({"outer":self.outer.id.as_str(),"cuts":self.cuts.iter().map(|o|o.id.as_str()).collect::<Vec<_>>(),"width":self.size().x,"height":self.size().y,"thickness":self.thickness,"areaMm2":self.area,"volumeMm3":self.area*self.thickness,"clearanceMm":self.clearance})
    }
}

fn metadata(node: &PenNode) -> Result<Value> {
    let raw = node
        .base()
        .explain
        .as_deref()
        .and_then(|s| s.strip_prefix("op:cad "))
        .ok_or(Issue::Missing)?;
    serde_json::from_str(raw).map_err(|_| Issue::Missing.into())
}

pub(super) fn remap(node: &mut PenNode, replace: &impl Fn(&mut String)) {
    if let Ok(Some(mut def)) = Definition::read(node) {
        replace(&mut def.outer);
        for cut in &mut def.cuts {
            replace(&mut cut.id);
        }
        let _ = Definition::write(node, Some(&def));
    }
}

impl Definition {
    fn read(node: &PenNode) -> Result<Option<Self>> {
        let mut plane = metadata(node)?;
        let Some(part) = plane.get_mut("plate") else {
            return Ok(None);
        };
        let definition: Self = serde_json::from_value(part.take()).map_err(|_| Issue::Missing)?;
        if definition.version != 1 {
            return Err(Issue::Missing.into());
        }
        Ok(Some(definition))
    }
    fn write(root: &mut PenNode, def: Option<&Self>) -> Result<()> {
        let mut plane = metadata(root)?;
        let obj = plane.as_object_mut().ok_or(Issue::Missing)?;
        if let Some(def) = def {
            obj.insert(
                "plate".into(),
                serde_json::to_value(def).map_err(|_| Issue::Size)?,
            );
        } else {
            obj.remove("plate");
        }
        root.base_mut().explain = Some(format!("op:cad {plane}"));
        Ok(())
    }
    fn resolve(&self, board: &Board, root: &PenNode) -> Result<Plate> {
        if !self.thickness.is_finite() || !(0.001..=1e6).contains(&self.thickness) {
            return Err(Issue::Size.into());
        }
        if self.cuts.len() > 256 {
            return Err(Issue::Limit.into());
        }
        let mut seen = std::collections::HashSet::new();
        let mut read = |id: &str| -> Result<Object> {
            if !seen.insert(id.to_owned()) {
                return Err(Issue::Overlap.into());
            }
            let (layer, node) = member(root, &NodeId::new_opt(id).ok_or(Issue::Missing)?)?;
            // A hidden layer still cuts material. Do not silently drop it.
            let mut object = if super::board::visible(node) {
                board.object(node)
            } else {
                let mut visible = node.clone();
                visible.base_mut().visible = None;
                visible.base_mut().opacity = None;
                board.object(&visible)
            }
            .ok_or(Issue::Missing)?;
            object.locked |=
                !super::board::visible(node) || layer.is_some_and(|l| !l.visible || l.locked);
            Ok(object)
        };
        let outer = read(&self.outer)?;
        let cuts = self
            .cuts
            .iter()
            .map(|c| read(&c.id))
            .collect::<Result<Vec<_>>>()?;
        let (area, clearance) = contour::validate(&outer, &cuts)?;
        let (low, high) = outer.shape.bounds().map_err(|_| Issue::Size)?;
        Ok(Plate {
            outer,
            cuts,
            thickness: self.thickness,
            low,
            high,
            area,
            clearance,
        })
    }
}

fn member<'a>(root: &'a PenNode, id: &NodeId) -> Result<(Option<super::Layer>, &'a PenNode)> {
    let children = root.children().ok_or(Issue::Missing)?;
    let (slot, index) = layers::owner(children, id).ok_or(Issue::Missing)?;
    if let Some(i) = slot {
        let parent = &children[i];
        if !layers::aligned(parent) || super::board::position(parent) != Point::ZERO {
            return Err(Issue::Missing.into());
        }
        let layer = super::Layer::read(parent).ok_or(Issue::Missing)?;
        return Ok((
            Some(layer),
            &parent.children().ok_or(Issue::Missing)?[index],
        ));
    }
    Ok((None, &children[index]))
}

impl Board {
    pub fn plate(&self, state: &EditorState) -> Result<Option<Plate>> {
        let Some(root) = self.root(state) else {
            return Ok(None);
        };
        self.resolve_plate(root)
    }

    pub(super) fn resolve_plate(&self, root: &PenNode) -> Result<Option<Plate>> {
        Definition::read(root)?
            .map(|def| def.resolve(self, root))
            .transpose()
    }

    pub fn edit_plate(
        &self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        edit: PlateEdit,
        now: u64,
    ) -> Result<()> {
        self.commit(state, ids, now, |root, allocator, taken| {
            self.change_plate(root, allocator, taken, edit)
        })
    }
}
