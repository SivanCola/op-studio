//! Millimeter drafting on a blank plane. The construction geometry is transient.
//! The saved drawing has a calibrated frame and ordinary, editable OP nodes.
//! No mesh, extrusion, or hidden copy of the drawing is needed.
use crate::command_node::build_leaf_node;
use crate::fills::{node_stroke_mut, set_primary_fill_hex, set_primary_stroke_hex};
use crate::pen_node_ext::PenNodeExt;
use glam::DVec2;
use jian_ops_schema::{
    node::{container::LayoutMode, PenNode, PenPathAnchor},
    style::{StrokeAlign, StrokeThickness},
    PenDocument,
};
use serde::{Deserialize, Serialize};

mod arc;
mod chain;
mod plate;
pub use plate::{PartInput, PartMode, PartPanel, Plate, PlateEdit, PlateIssue, PlateMesh};
mod script;
pub use script::CadProgram;
mod edit_gesture;
mod modify;
mod shape;
mod transaction;
pub use modify::Edit;
mod board;
pub use arc::Arc;
pub use shape::Shape;
mod dimension;
mod draft;
pub use dimension::{Annotation, DimensionKind};
pub mod exchange;
mod geometry;
mod input;
mod layers;
mod organize;
pub use layers::{dash_patterns, Layer, LayerAction, LineType, Style, COLORS, WEIGHTS};

pub use board::{Board, Feature, Object};
pub use draft::{CadSession, CadTool, DraftError, DraftPreview};
pub use geometry::{Snap, SnapKind};
pub use glam::DVec2 as Point;
#[cfg(test)]
mod tests;

/// Rebind only references within the copied board. Dimension anchors may
/// refer to siblings that appear later in the allocation order.
pub(crate) fn remap_drawing(root: &mut PenNode, pairs: &[(String, String)]) {
    if !matches!(root, PenNode::Frame(_))
        || !root
            .base()
            .explain
            .as_deref()
            .is_some_and(|v| v.starts_with("op:cad "))
    {
        return;
    }
    let ids: std::collections::HashMap<_, _> = pairs
        .iter()
        .map(|(from, to)| (from.as_str(), to.as_str()))
        .collect();
    let remap = |id: &mut String| {
        if let Some(&new) = ids.get(id.as_str()) {
            new.clone_into(id);
        }
    };
    plate::remap(root, &remap);
    dimension::remap(root, &remap);
}

/// Construction coordinates in millimeters, with +Y pointing up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entity {
    Arc(Arc),
    Line { start: DVec2, end: DVec2 },
    Rectangle { a: DVec2, b: DVec2 },
    Circle { center: DVec2, radius: f64 },
}

impl Entity {
    fn bounds(self) -> Result<(DVec2, DVec2), &'static str> {
        let (a, b) = match self {
            Self::Arc(arc) => arc.bounds()?,
            Self::Line { start, end } if start != end => (start, end),
            Self::Line { .. } => return Err("a line needs two distinct points"),
            Self::Rectangle { a, b } if a.x != b.x && a.y != b.y => (a, b),
            Self::Rectangle { .. } => return Err("a rectangle needs nonzero width and height"),
            Self::Circle { center, radius } => {
                let delta = DVec2::splat(radius);
                if radius <= 0. || (center - delta).cmpge(center + delta).any() {
                    return Err("a circle needs a positive, representable radius");
                }
                (center - delta, center + delta)
            }
        };
        if !a.is_finite() || !b.is_finite() {
            return Err("expected finite geometry");
        }
        Ok((a.min(b), a.max(b)))
    }

    fn node(self, id: &str, plane: &Plane) -> Result<PenNode, String> {
        let (low, high) = self.bounds()?;
        let at = plane.to_canvas(DVec2::new(low.x, high.y));
        let size = (high - low) * plane.units_per_mm;
        let end = (at + size).as_vec2();
        // Axis-aligned lines from other editors can have a tiny residual
        // on the perpendicular axis. Keep both f64 endpoints when at least
        // one axis survives conversion to canvas precision.
        let collapsed = if matches!(self, Self::Line { .. }) {
            end.cmple(at.as_vec2()).all()
        } else {
            (high.x > low.x && end.x <= at.x as f32) || (high.y > low.y && end.y <= at.y as f32)
        };
        if !end.is_finite() || !at.as_vec2().is_finite() || !size.as_vec2().is_finite() || collapsed
        {
            return Err("a feature is too small for this drawing's canvas extent".into());
        }
        let (kind, name) = match self {
            Self::Arc(_) => ("path", "Arc"),
            Self::Rectangle { .. } => ("rect", "Rectangle"),
            Self::Circle { .. } => ("ellipse", "Circle"),
            // A two-anchor path preserves the slope in every quadrant. The
            // native line painter currently normalizes the signed endpoints.
            Self::Line { .. } => ("path", "Line"),
        };
        let mut node = build_leaf_node(kind, id, name, 0, 0, 1, 1).expect("supported shape");
        node.base_mut().x = Some(at.x);
        node.base_mut().y = Some(at.y);
        node.set_width_px(size.x);
        node.set_height_px(size.y);
        if let (Self::Line { start, end }, PenNode::Path(path)) = (self, &mut node) {
            path.closed = Some(false);
            path.anchors = Some(
                [start, end]
                    .map(|p| {
                        let local = plane.to_canvas(p) - at;
                        PenPathAnchor {
                            x: local.x,
                            y: local.y,
                            handle_in: None,
                            handle_out: None,
                            point_type: None,
                        }
                    })
                    .into(),
            );
        }
        if let (Self::Arc(arc), PenNode::Path(path)) = (self, &mut node) {
            path.closed = Some(false);
            path.anchors = Some(arc.anchors(*plane, at));
            path.base.explain = Some("op:cad-arc 1".into());
        }
        set_primary_stroke_hex(&mut node, "#172F49");
        if let Some(Some(stroke)) = node_stroke_mut(&mut node) {
            stroke.thickness =
                StrokeThickness::Uniform((plane.units_per_mm * 0.25).clamp(0.2, 2.) as f32);
            stroke.align = Some(StrokeAlign::Center);
        }
        Ok(node)
    }
}

/// The frame's upper-left corner in engineering coordinates, independent
/// of where that frame is placed on the design canvas.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plane {
    version: u8,
    top_left_mm: [f64; 2],
    units_per_mm: f64,
}

impl Plane {
    fn to_canvas(self, point: DVec2) -> DVec2 {
        (point - DVec2::from_array(self.top_left_mm))
            * DVec2::new(self.units_per_mm, -self.units_per_mm)
    }

    fn to_mm(self, local: DVec2) -> DVec2 {
        DVec2::from_array(self.top_left_mm) + local * DVec2::new(1., -1.) / self.units_per_mm
    }

    fn frame(&self, at: DVec2, size: DVec2) -> PenNode {
        let mut root = build_leaf_node("frame", "n1", "CAD · mm", 0, 0, 1, 1).expect("frame");
        root.base_mut().x = Some(at.x);
        root.base_mut().y = Some(at.y);
        root.set_width_px(size.x);
        root.set_height_px(size.y);
        set_primary_fill_hex(&mut root, "#FFFFFF");
        let PenNode::Frame(frame) = &mut root else {
            unreachable!()
        };
        frame.base.explain = Some(format!(
            "op:cad {}",
            serde_json::to_string(self).expect("finite plane")
        ));
        frame.container.layout = Some(LayoutMode::None);
        frame.container.clip_content = Some(false);
        root
    }
}

/// A sequence of validated entities. Bounds are accumulated before projection
/// so translated drawings keep their precision in the f32 viewport.
#[derive(Default, Debug)]
pub struct Drawing {
    entities: Vec<Shape>,
    bounds: Option<(DVec2, DVec2)>,
}

impl Drawing {
    pub fn add(&mut self, entity: Entity) -> Result<(), &'static str> {
        self.add_shape(Shape::Curve(entity))
    }

    pub fn add_shape(&mut self, entity: Shape) -> Result<(), &'static str> {
        let (low, high) = entity.bounds()?;
        self.bounds = Some(match self.bounds {
            Some((a, b)) => (a.min(low), b.max(high)),
            None => (low, high),
        });
        self.entities.push(entity);
        Ok(())
    }

    pub fn entities(&self) -> &[Shape] {
        &self.entities
    }

    /// Create a new document. IDs are local to this fresh document.
    pub fn document(&self, units_per_mm: f64) -> Result<PenDocument, String> {
        let (mut root, plane) = self.frame(units_per_mm)?;
        let mut children = Vec::with_capacity(self.entities.len());
        for (i, entity) in self.entities.iter().enumerate() {
            children.push(
                entity
                    .node(&format!("n{}", i + 2), &plane)
                    .map_err(|e| format!("entity {}: {e}", i + 1))?,
            );
        }
        *root.children_mut().ok_or("missing frame")? = children;
        let mut doc = crate::state::empty_document();
        doc.children.push(root);
        Ok(doc)
    }

    fn frame(&self, units_per_mm: f64) -> Result<(PenNode, Plane), String> {
        let (low, high) = self.bounds.ok_or("drawing is empty")?;
        if !units_per_mm.is_finite() || units_per_mm <= 0. {
            return Err("scale must be a finite, positive number".into());
        }
        let extent = high - low;
        let margin = (extent.max_element() * 0.08).max(4. / units_per_mm);
        let size = (extent + DVec2::splat(margin * 2.)) * units_per_mm;
        let plane = Plane {
            version: 1,
            top_left_mm: [low.x - margin, high.y + margin],
            units_per_mm,
        };
        if !size.as_vec2().is_finite() || !DVec2::from_array(plane.top_left_mm).is_finite() {
            return Err("drawing or scale exceeds the canvas range".into());
        }
        Ok((plane.frame(DVec2::ZERO, size), plane))
    }
}
