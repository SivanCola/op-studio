//! Editable objects and the finite curves that make up their outlines.
use super::{Entity, Plane, Point};
use crate::pen_node_ext::PenNodeExt;
use jian_ops_schema::node::{PenNode, PenPathAnchor};

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Curve(Entity),
    Chain { edges: Vec<Entity>, closed: bool },
    Polyline { points: Vec<Point>, closed: bool },
}

impl Shape {
    pub fn bounds(&self) -> Result<(Point, Point), &'static str> {
        match self {
            Self::Curve(e) => e.bounds(),
            Self::Chain { edges, closed } => super::chain::bounds(edges, *closed),
            Self::Polyline { points, closed } => {
                if points.len() < (if *closed { 3 } else { 2 })
                    || points.first() == points.last()
                    || points.windows(2).any(|p| p[0] == p[1])
                    || points.iter().any(|p| !p.is_finite())
                {
                    return Err("invalid polyline vertices");
                }
                Ok(points.iter().fold((points[0], points[0]), |(lo, hi), &p| {
                    (lo.min(p), hi.max(p))
                }))
            }
        }
    }

    pub(super) fn node(&self, id: &str, plane: &Plane) -> Result<PenNode, String> {
        if let Self::Chain { edges, closed } = self {
            return super::chain::node(self, edges, *closed, id, plane);
        }
        let Self::Polyline { points, closed } = self else {
            let Self::Curve(e) = self else { unreachable!() };
            return e.node(id, plane);
        };
        let (low, high) = self.bounds()?;
        let mut node = Entity::Line {
            start: low,
            end: high,
        }
        .node(id, plane)?;
        let at = plane.to_canvas(Point::new(low.x, high.y));
        node.base_mut().name = Some("Polyline".into());
        let PenNode::Path(path) = &mut node else {
            unreachable!()
        };
        path.closed = Some(*closed);
        path.anchors = Some(
            points
                .iter()
                .map(|&p| {
                    let q = plane.to_canvas(p) - at;
                    PenPathAnchor {
                        x: q.x,
                        y: q.y,
                        handle_in: None,
                        handle_out: None,
                        point_type: None,
                    }
                })
                .collect(),
        );
        Ok(node)
    }
}

impl Shape {
    pub fn edges(&self) -> Vec<Entity> {
        match self {
            Self::Curve(Entity::Rectangle { a, b }) => Self::Polyline {
                points: vec![*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)],
                closed: true,
            }
            .edges(),
            Self::Curve(e) => vec![*e],
            Self::Chain { edges, .. } => edges.clone(),
            Self::Polyline { points, closed } => points
                .iter()
                .copied()
                .zip(points.iter().copied().cycle().skip(1))
                .take(points.len().saturating_sub(usize::from(!closed)))
                .map(|(start, end)| Entity::Line { start, end })
                .collect(),
        }
    }

    pub(super) fn map(&self, transform: impl Fn(Point) -> Point, reflect: bool) -> Self {
        self.mapped(&transform, reflect, 1.)
    }
    pub(super) fn mapped(
        &self,
        transform: &dyn Fn(Point) -> Point,
        reflect: bool,
        scale: f64,
    ) -> Self {
        let curve = match self {
            Self::Curve(e) => *e,
            Self::Chain { edges, closed } => {
                return Self::Chain {
                    edges: edges
                        .iter()
                        .map(|e| {
                            let Self::Curve(edge) =
                                Self::Curve(*e).mapped(transform, reflect, scale)
                            else {
                                unreachable!()
                            };
                            edge
                        })
                        .collect(),
                    closed: *closed,
                };
            }
            Self::Polyline { points, closed } => {
                return Self::Polyline {
                    points: points.iter().copied().map(transform).collect(),
                    closed: *closed,
                }
            }
        };
        Self::Curve(match curve {
            Entity::Line { start, end } => Entity::Line {
                start: transform(start),
                end: transform(end),
            },
            Entity::Rectangle { a, b } => {
                let points = [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)].map(transform);
                let delta = (points[1] - points[0]).abs();
                if delta.min_element() > 1e-11 * delta.max_element() {
                    return Self::Polyline {
                        points: points.into(),
                        closed: true,
                    };
                }
                Entity::Rectangle {
                    a: points[0],
                    b: points[2],
                }
            }
            Entity::Circle { center, radius } => Entity::Circle {
                center: transform(center),
                radius: radius * scale,
            },
            Entity::Arc(mut arc) => {
                let a = transform(arc.at(0.));
                arc.center = transform(arc.center);
                arc.radius *= scale;
                arc.start = (a - arc.center).to_angle();
                if reflect {
                    arc.sweep = -arc.sweep
                }
                Entity::Arc(arc)
            }
        })
    }
}
