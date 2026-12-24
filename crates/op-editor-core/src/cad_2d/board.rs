//! A board is a view of native nodes. Moving those nodes with an ordinary
//! design tool must immediately affect CAD hit testing and export.
use super::{Arc, DraftError, Entity, Plane, Point, Shape};
use crate::pen_node_ext::PenNodeExt;
use crate::{
    blank_starter, command_node, CollabDocumentMutation, EditorCommand, EditorState, IdAllocator,
    NodeId,
};
use jian_ops_schema::node::{container::LayoutMode, PenNode};

#[derive(Clone, Debug)]
pub struct Feature {
    pub id: NodeId,
    pub geometry: Entity,
    pub locked: bool,
}

#[derive(Clone, Debug)]
pub struct Board {
    pub id: NodeId,
    pub at: Point,
    pub size: Point,
    pub(super) plane: Plane,
    pub locked: bool,
}

pub(super) fn position(node: &PenNode) -> Point {
    Point::new(
        node.base().x.unwrap_or_default(),
        node.base().y.unwrap_or_default(),
    )
}

fn size(node: &PenNode) -> Point {
    Point::new(
        node.width_px().unwrap_or_default(),
        node.height_px().unwrap_or_default(),
    )
}

pub(super) fn visible(node: &PenNode) -> bool {
    let base = node.base();
    base.visible != Some(false)
        && base
            .opacity
            .as_ref()
            .and_then(|o| o.as_number())
            .is_none_or(|o| o > 0.)
}

impl Board {
    /// Find the selected CAD board, otherwise resume the first visible board
    /// on this page. A pristine starter can be replaced by the first commit.
    pub fn initial(state: &EditorState) -> Self {
        let roots = state.active_children();
        let selected = &state.selection.anchor;
        let mut existing = None;
        for node in roots {
            let Some(board) = Self::read(node) else {
                continue;
            };
            if &board.id == selected
                || node.children().is_some_and(|children| {
                    children.iter().any(|n| n.id_str() == selected.as_str())
                })
            {
                return board;
            }
            existing.get_or_insert(board);
        }
        if let Some(board) = existing {
            return board;
        }
        let at = if blank_starter::active_page_is_blank_starter(state) || roots.is_empty() {
            Point::ZERO
        } else {
            Point::new(
                roots
                    .iter()
                    .map(|r| position(r).x + size(r).x)
                    .fold(0., f64::max)
                    + 80.,
                0.,
            )
        };
        Self {
            id: NodeId::NONE,
            at,
            size: Point::new(1200., 800.),
            plane: Plane {
                version: 1,
                top_left_mm: [-100., 140.],
                units_per_mm: 4.,
            },
            locked: false,
        }
    }

    pub fn read(node: &PenNode) -> Option<Self> {
        let PenNode::Frame(frame) = node else {
            return None;
        };
        let base = node.base();
        let plane: Plane =
            serde_json::from_str(base.explain.as_deref()?.strip_prefix("op:cad ")?).ok()?;
        let at = position(node);
        let size = size(node);
        if plane.version != 1
            || !plane.units_per_mm.is_finite()
            || plane.units_per_mm <= 0.
            || !Point::from_array(plane.top_left_mm).is_finite()
            || !visible(node)
            || !at.is_finite()
            || !size.is_finite()
            || size.min_element() <= 0.
            || base.rotation.unwrap_or_default() != 0.
            || base.flip_x == Some(true)
            || base.flip_y == Some(true)
            || !matches!(frame.container.layout, None | Some(LayoutMode::None))
        {
            return None;
        }
        Some(Self {
            id: NodeId::new(node.id_str()),
            at,
            size,
            plane,
            locked: base.locked == Some(true),
        })
    }

    pub fn units_per_mm(&self) -> f64 {
        self.plane.units_per_mm
    }

    pub fn to_document(&self, mm: Point) -> Point {
        self.at + self.plane.to_canvas(mm)
    }
    pub fn to_mm(&self, doc: Point) -> Point {
        self.plane.to_mm(doc - self.at)
    }

    pub fn root<'a>(&self, state: &'a EditorState) -> Option<&'a PenNode> {
        state
            .active_children()
            .iter()
            .find(|r| r.id_str() == self.id.as_str())
    }

    pub fn features(&self, state: &EditorState) -> Vec<Feature> {
        let mut out = Vec::new();
        if let Some(root) = self.root(state) {
            self.walk(root, |board, n, block, _| {
                let start = out.len();
                board.read_features(n, &mut out);
                if let Some(group) = block {
                    for f in &mut out[start..] {
                        f.id = NodeId::new(group.id_str());
                    }
                }
            });
        }
        out
    }

    fn read_features(&self, node: &PenNode, out: &mut Vec<Feature>) {
        if !visible(node) {
            return;
        }
        let at = position(node);
        let extent = size(node);
        let base = node.base();
        let rotation = Point::from_angle(base.rotation.unwrap_or_default().to_radians());
        let flip = Point::new(
            if base.flip_x == Some(true) { -1. } else { 1. },
            if base.flip_y == Some(true) { -1. } else { 1. },
        );
        let to_mm = |p: Point| {
            let half = extent * 0.5;
            self.plane
                .to_mm(at + half + rotation.rotate((p - half) * flip))
        };
        let mut emit = |geometry: Entity| {
            if geometry.bounds().is_ok() {
                out.push(Feature {
                    id: NodeId::new(node.id_str()),
                    geometry,
                    locked: self.locked || base.locked == Some(true),
                });
            }
        };
        let line = |a, b| Entity::Line {
            start: to_mm(a),
            end: to_mm(b),
        };
        match node {
            PenNode::Path(path) => {
                let Some(anchors) = path.anchors.as_deref() else {
                    return;
                };
                if anchors.len() < 2
                    || path.d.is_some()
                    || anchors.iter().any(|a| !a.x.is_finite() || !a.y.is_finite())
                {
                    return;
                }
                let points: Vec<_> = anchors.iter().map(|a| Point::new(a.x, a.y)).collect();
                let (low, high) = points.iter().fold((points[0], points[0]), |(lo, hi), &p| {
                    (lo.min(p), hi.max(p))
                });
                let span = high - low;
                if span == Point::ZERO {
                    return;
                }
                let scale = extent
                    / Point::new(
                        if span.x > 0. { span.x } else { 1. },
                        if span.y > 0. { span.y } else { 1. },
                    );
                let local = |p: Point| (p - low) * scale;
                if let Some(raw) = base
                    .explain
                    .as_deref()
                    .and_then(|v| v.strip_prefix(super::chain::PREFIX))
                {
                    if let Some(edges) =
                        super::chain::read(raw, anchors, path.closed == Some(true), |p| {
                            to_mm(local(p))
                        })
                    {
                        for edge in edges {
                            emit(edge);
                        }
                    }
                    return;
                }
                if base.explain.as_deref() == Some("op:cad-arc 1") {
                    if path.closed != Some(true) {
                        if let Some(arc) = Arc::from_path(anchors, |p| to_mm(local(p))) {
                            emit(Entity::Arc(arc))
                        }
                    }
                    return;
                }
                if anchors
                    .iter()
                    .any(|a| a.handle_in.is_some() || a.handle_out.is_some())
                {
                    return;
                }
                for pair in points.windows(2) {
                    emit(line(local(pair[0]), local(pair[1])));
                }
                if path.closed == Some(true) && points.len() > 2 {
                    emit(line(local(points[points.len() - 1]), local(points[0])));
                }
            }
            PenNode::Rectangle(rect)
                if rect.container.corner_radius.is_none()
                    && node.children().is_none_or(Vec::is_empty) =>
            {
                let p = Point::new(extent.x, 0.);
                let q = Point::new(0., extent.y);
                for (a, b) in [(Point::ZERO, p), (p, extent), (extent, q), (q, Point::ZERO)] {
                    emit(line(a, b));
                }
            }
            PenNode::Ellipse(ellipse)
                if extent.x > 0.
                    && (extent.x - extent.y).abs() <= extent.x * 1e-10
                    && ellipse.inner_radius.unwrap_or_default() == 0.
                    && ellipse.sweep_angle.unwrap_or(360.).abs() == 360. =>
            {
                emit(Entity::Circle {
                    center: to_mm(extent * 0.5),
                    radius: extent.x / (2. * self.units_per_mm()),
                });
            }
            _ => {}
        }
    }

    /// The first confirmed entity and the frame share one undo record.
    /// Inserting into a nonempty design must never consume an unrelated frame.
    pub(super) fn insert(
        &self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        entity: Shape,
        layer: &NodeId,
        now_ms: u64,
    ) -> Result<NodeId, DraftError> {
        let mut node = entity
            .node("n2", &self.plane)
            .map_err(|_| DraftError::Invalid)?;
        let style = self.layer_style(state, layer)?;
        style.apply(&mut node, self.units_per_mm());
        self.place(state, ids, vec![node], layer, now_ms)
    }

    pub(super) fn place(
        &self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        nodes: Vec<PenNode>,
        layer: &NodeId,
        now_ms: u64,
    ) -> Result<NodeId, DraftError> {
        if self.locked || !state.allows_document_edit(CollabDocumentMutation::NodeBatch, now_ms) {
            return Err(DraftError::ReadOnly);
        }
        self.layer_style(state, layer)?;
        let mut local;
        let allocator = match ids {
            Some(ids) => ids,
            None => {
                local = state.document_ids(1).map_err(|_| DraftError::Rejected)?;
                &mut local
            }
        };
        let command = if self.id.is_real() {
            EditorCommand::InsertSubtree {
                nodes,
                parent_id: if layer.is_real() {
                    layer.clone()
                } else {
                    self.id.clone()
                },
                page_id: None,
            }
        } else {
            let mut frame = self.plane.frame(self.at, self.size);
            frame
                .children_mut()
                .ok_or(DraftError::Rejected)?
                .extend(nodes);
            let mut nodes = vec![frame];
            if blank_starter::active_page_is_blank_starter(state) {
                EditorCommand::InsertSubtree {
                    nodes,
                    parent_id: NodeId::NONE,
                    page_id: None,
                }
            } else {
                command_node::remap_subtree_ids_with_allocator(
                    &mut nodes,
                    allocator,
                    &mut state.collect_node_ids(),
                )
                .map_err(|_| DraftError::Rejected)?;
                EditorCommand::InsertAuthoredSubtreePreservingRoots {
                    nodes,
                    parent_id: NodeId::NONE,
                    page_id: None,
                }
            }
        };
        if !state
            .apply_with_allocator(command, allocator)
            .map_err(|_| DraftError::Rejected)?
        {
            return Err(DraftError::Rejected);
        }
        if self.id.is_real() {
            return Ok(self.id.clone());
        }
        state
            .active_children()
            .last()
            .map(|n| NodeId::new(n.id_str()))
            .ok_or(DraftError::Rejected)
    }
}

#[derive(Clone, Debug)]
pub struct Object {
    pub id: NodeId,
    pub shape: Shape,
    pub locked: bool,
}

impl Board {
    pub(super) fn object(&self, node: &PenNode) -> Option<Object> {
        let mut features = vec![];
        self.read_features(node, &mut features);
        let first = features.first()?;
        let shape = if features.len() > 1
            && features
                .iter()
                .any(|f| matches!(f.geometry, Entity::Arc(_)))
        {
            Shape::Chain {
                edges: features.iter().map(|f| f.geometry).collect(),
                closed: matches!(node,PenNode::Path(p) if p.closed==Some(true)),
            }
        } else if features.len() == 1 {
            Shape::Curve(first.geometry)
        } else {
            let mut points = vec![];
            for edge in &features {
                let Entity::Line { start, end } = edge.geometry else {
                    return None;
                };
                if points.is_empty() {
                    points.push(start)
                }
                if points.last() != Some(&start) {
                    return None;
                }
                points.push(end);
            }
            let closed = points.first() == points.last();
            if closed {
                points.pop();
            }
            if matches!(node, PenNode::Rectangle(_))
                && points.len() == 4
                && (points[0].x == points[1].x || points[0].y == points[1].y)
            {
                Shape::Curve(Entity::Rectangle {
                    a: points[0],
                    b: points[2],
                })
            } else {
                Shape::Polyline { points, closed }
            }
        };
        Some(Object {
            id: first.id.clone(),
            shape,
            locked: first.locked,
        })
    }
    pub fn objects(&self, state: &EditorState) -> Vec<Object> {
        let mut objects = vec![];
        if let Some(root) = self.root(state) {
            self.walk(root, |board, n, block, _| {
                if let Some(mut object) = board.object(n) {
                    object.locked |= block.is_some();
                    objects.push(object);
                }
            })
        }
        objects
    }
}
