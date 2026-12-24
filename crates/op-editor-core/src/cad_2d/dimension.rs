//! Dimensions store references in an ordinary group, never a second copy of
//! the measured geometry. Resolve them against the same curves as picking.
use super::{
    board::{position, visible},
    layers, Board, CadSession, CadTool, DraftError, Entity, Object, Point,
};
use crate::{pen_node_ext::PenNodeExt, EditorState, IdAllocator, NodeId};
use jian_ops_schema::node::PenNode;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod layout;
pub(super) mod linear;
pub use layout::Annotation;

const PREFIX: &str = "op:cad-dim 1 ";
const INVALID: DraftError = DraftError::Invalid;
type Result<T> = std::result::Result<T, DraftError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DimensionKind {
    Horizontal,
    Vertical,
    Aligned,
    Radius,
    Diameter,
    Angular,
    Distance,
    Inspect,
}
use DimensionKind::*;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Edge {
    id: String,
    index: usize,
    kind: u8,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
enum Target {
    Fixed([f64; 2]),
    On(Edge, f64),
    Center(Edge),
    Crossing(Edge, Edge, usize),
}
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Definition {
    #[serde(default, skip_serializing_if = "linear::Format::empty")]
    format: linear::Format,
    kind: DimensionKind,
    sources: Vec<Target>,
    placement: [f64; 2],
    // Preserve the offset between the feature and its dimension line.
    // Earlier files continue to use their absolute placement.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<[f64; 2]>,
}
#[derive(Debug, Clone, Default)]
pub(super) struct Survey {
    sources: Vec<Target>,
    pub readout: Option<String>,
}

struct Geometry<'a>(BTreeMap<&'a str, Vec<Entity>>);
impl<'a> Geometry<'a> {
    fn new(objects: &'a [Object]) -> Self {
        Self(
            objects
                .iter()
                .map(|o| (o.id.as_str(), o.shape.edges()))
                .collect(),
        )
    }
    fn edge(&self, edge: &Edge) -> Option<Entity> {
        self.0
            .get(edge.id.as_str())?
            .get(edge.index)
            .copied()
            .filter(|e| tag(*e) == edge.kind)
    }
    fn bind(&self, p: Point, kind: DimensionKind, tolerance: f64) -> Result<Target> {
        let mut closest = None;
        let mut distance = tolerance * tolerance;
        let mut contacts = vec![];
        let mut landmark: Option<(f64, Target)> = None;
        let mut candidate = |at: Point, target: Target| {
            let d = p.distance_squared(at);
            if d < 1e-12 && landmark.as_ref().is_none_or(|(v, _)| d < *v) {
                landmark = Some((d, target))
            }
        };
        for (&id, edges) in &self.0 {
            for (index, &entity) in edges.iter().enumerate() {
                let make = || Edge {
                    id: id.into(),
                    index,
                    kind: tag(entity),
                };
                let d = entity.distance_squared(p);
                if d < 1e-12 && contacts.len() < 64 {
                    contacts.push((make(), entity))
                }
                if d <= distance
                    && match kind {
                        Radius | Diameter => {
                            matches!(entity, Entity::Arc(_) | Entity::Circle { .. })
                        }
                        Angular => matches!(entity, Entity::Line { .. }),
                        _ => true,
                    }
                {
                    distance = d;
                    closest = Some(Target::On(make(), fraction(entity, p)));
                }
                if let Entity::Circle { center, .. } = entity.carrier() {
                    candidate(center, Target::Center(make()));
                }
                if !matches!(entity, Entity::Circle { .. }) {
                    for t in [0., 0.5, 1.] {
                        candidate(at(entity, t), Target::On(make(), t))
                    }
                }
            }
        }
        if matches!(kind, Angular | Radius | Diameter | Inspect) {
            return closest.ok_or(INVALID);
        }
        if let Some((_, t)) = landmark {
            return Ok(t);
        }
        for (i, (a, e)) in contacts.iter().enumerate() {
            for (b, f) in &contacts[..i] {
                let mut branch = 0;
                let mut found = None;
                e.intersect_carriers(*f, false, |q| {
                    if q.distance_squared(p) < 1e-12 {
                        found = Some(branch)
                    }
                    branch += 1;
                });
                if let Some(index) = found {
                    return Ok(Target::Crossing(a.clone(), b.clone(), index));
                }
            }
        }
        if distance < 1e-12 {
            if let Some(target) = closest {
                return Ok(target);
            }
        }
        Ok(Target::Fixed(p.to_array()))
    }
    fn resolve(&self, t: &Target) -> Option<(Point, Option<Entity>)> {
        let (p, entity) = match t {
            Target::Fixed(v) => (Point::from_array(*v), None),
            Target::Center(e) => {
                let shape = self.edge(e)?;
                let Entity::Circle { center, .. } = shape.carrier() else {
                    return None;
                };
                (center, Some(shape))
            }
            Target::On(e, t) => {
                let shape = self.edge(e)?;
                (at(shape, *t), Some(shape))
            }
            Target::Crossing(a, b, index) => {
                let mut points = vec![];
                let (first, second) = (self.edge(a)?, self.edge(b)?);
                first.intersect_carriers(second, false, |p| points.push(p));
                let p = *points.get(*index)?;
                if !first.inside_arc(p) || !second.inside_arc(p) {
                    return None;
                }
                (p, None)
            }
        };
        p.is_finite().then_some((p, entity))
    }
}

fn tag(e: Entity) -> u8 {
    match e {
        Entity::Line { .. } => 1,
        Entity::Circle { .. } => 2,
        Entity::Arc(_) => 3,
        Entity::Rectangle { .. } => 4,
    }
}
fn fraction(e: Entity, p: Point) -> f64 {
    match e {
        Entity::Line { start, end } => {
            ((p - start).dot(end - start) / (end - start).length_squared()).clamp(0., 1.)
        }
        Entity::Arc(a) => a.fraction(p).clamp(0., 1.),
        Entity::Circle { center, .. } => (p - center).to_angle(),
        _ => 0.,
    }
}
fn at(e: Entity, t: f64) -> Point {
    match e {
        Entity::Line { start, end } => start.lerp(end, t),
        Entity::Arc(a) => a.at(t),
        Entity::Circle { center, radius } => center + Point::from_angle(t) * radius,
        _ => Point::NAN,
    }
}

pub(super) fn remap(parent: &mut PenNode, replace: &impl Fn(&mut String)) {
    let Some(nodes) = parent.existing_children_mut() else {
        return;
    };
    for node in nodes {
        if !matches!(node, PenNode::Group(_)) {
            continue;
        }
        let Some(json) = node
            .base()
            .explain
            .as_deref()
            .and_then(|s| s.strip_prefix(PREFIX))
        else {
            remap(node, replace);
            continue;
        };
        let Ok(mut def) = serde_json::from_str::<Definition>(json) else {
            continue;
        };
        for target in &mut def.sources {
            match target {
                Target::Fixed(_) => (),
                Target::On(e, _) | Target::Center(e) => replace(&mut e.id),
                Target::Crossing(a, b, _) => {
                    replace(&mut a.id);
                    replace(&mut b.id);
                }
            }
        }
        if let Ok(updated) = serde_json::to_string(&def) {
            node.base_mut().explain = Some(format!("{PREFIX}{updated}"));
        }
    }
}

impl Definition {
    fn node(&self, board: &Board) -> Result<PenNode> {
        let mut node = layers::group("Dimension", Point::splat(1.));
        let location = Point::from_array(self.placement);
        super::organize::put_at(&mut node, board.plane.to_canvas(location));
        node.base_mut().explain = Some(format!(
            "{PREFIX}{}",
            serde_json::to_string(self).map_err(|_| INVALID)?
        ));
        Ok(node)
    }
}

impl Board {
    pub fn annotations(&self, state: &EditorState) -> Vec<Annotation> {
        let Some(root) = self.root(state) else {
            return vec![];
        };
        let mut definitions = vec![];
        self.walk(root, |board, node, block, layer| {
            if block.is_some() || !visible(node) {
                return;
            }
            if let Some(json) = node
                .base()
                .explain
                .as_deref()
                .and_then(|s| s.strip_prefix(PREFIX))
            {
                if let Ok(mut definition) = serde_json::from_str::<Definition>(json) {
                    definition.placement = board.plane.to_mm(position(node)).to_array();
                    definitions.push((
                        NodeId::new(node.id_str()),
                        layer.to_string(),
                        definition,
                        board.locked || node.base().locked == Some(true),
                    ));
                }
            }
        });
        if definitions.is_empty() {
            return vec![];
        }
        let objects = self.objects(state);
        let geo = Geometry::new(&objects);
        definitions
            .into_iter()
            .map(|(id, layer, d, locked)| {
                let mut annotation = d
                    .layout(&geo)
                    .unwrap_or_else(|| Annotation::broken(Point::from_array(d.placement)));
                annotation.layer = layer;
                annotation.id = id;
                annotation.locked = locked;
                annotation
            })
            .collect()
    }
}

impl CadSession {
    pub fn measurement_readout(&self) -> Option<&str> {
        self.survey.readout.as_deref()
    }
    pub fn measure_count(&self) -> usize {
        self.survey.sources.len()
    }
    pub fn annotation_preview(
        &self,
        state: &EditorState,
        board: &Board,
        p: Point,
    ) -> Option<Annotation> {
        let CadTool::Dimension(kind) = self.tool else {
            return None;
        };
        let objects = board.objects(state);
        let geo = Geometry::new(&objects);
        let mut d = Definition {
            format: Default::default(),
            kind,
            sources: self.survey.sources.clone(),
            placement: p.to_array(),
            origin: None,
        };
        if kind == Distance && d.sources.len() == 1 {
            d.sources.push(Target::Fixed(p.to_array()));
        }
        d.layout(&geo)
    }

    pub(super) fn dimension_confirm(
        &mut self,
        state: &mut EditorState,
        board: &Board,
        ids: Option<&mut dyn IdAllocator>,
        doc: Option<Point>,
        now: u64,
        kind: DimensionKind,
    ) -> Result<()> {
        let raw = if self.input.is_empty() {
            doc.map(|q| board.to_mm(q))
        } else {
            None
        };
        let point = self.preview(state, board, doc)?.point;
        let objects = board.objects(state);
        let geo = Geometry::new(&objects);
        let count = if matches!(kind, Radius | Diameter | Inspect) {
            1
        } else {
            2
        };
        let tolerance = 8. / (board.units_per_mm() * state.viewport.zoom as f64);
        let mut sources = self.survey.sources.clone();
        if sources.len() < count {
            let p = if matches!(kind, Angular | Radius | Diameter | Inspect) {
                raw.unwrap_or(point)
            } else {
                point
            };
            let source = geo.bind(p, kind, tolerance)?;
            let (location, entity) = geo.resolve(&source).ok_or(INVALID)?;
            if kind == Inspect {
                let Target::On(ref edge, _) = source else {
                    return Err(INVALID);
                };
                let object = objects
                    .iter()
                    .find(|o| o.id.as_str() == edge.id)
                    .ok_or(INVALID)?;
                self.survey.readout = Some(layout::inspect(&object.shape, entity.ok_or(INVALID)?));
                self.input.clear();
                return Ok(());
            }
            sources.push(source);
            if kind != Distance || sources.len() < count {
                if sources.len() == 2 {
                    let a = geo.resolve(&sources[0]).ok_or(INVALID)?;
                    if location.distance(a.0) < 1e-9 {
                        return Err(INVALID);
                    }
                    if kind == Angular && !layout::angular_valid(a.1, entity) {
                        return Err(INVALID);
                    }
                }
                self.survey = Survey {
                    sources,
                    readout: None,
                };
                self.input.clear();
                self.anchor = Some(location);
                return Ok(());
            }
        }
        let d = Definition {
            format: Default::default(),
            kind,
            origin: sources
                .first()
                .and_then(|t| geo.resolve(t))
                .map(|(p, _)| p.to_array()),
            sources,
            placement: point.to_array(),
        };
        let result = d.layout(&geo).ok_or(INVALID)?;
        if kind == Distance {
            self.cancel();
            self.survey.readout = Some(result.text);
        } else {
            self.root = board.place(state, ids, vec![d.node(board)?], &self.layer, now)?;
            self.cancel();
        }
        Ok(())
    }
}
