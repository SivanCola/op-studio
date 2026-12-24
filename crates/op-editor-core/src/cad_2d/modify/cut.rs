//! Split at actual intersections. Picking a point between two cuts keeps
//! both outside pieces. Closed curves wrap around their parameter seam.
use super::{Arc, Entity, Pick, Point, Result, Shape, EPS, INVALID};
use std::f64::consts::TAU;

fn parameter(entity: Entity, p: Point) -> f64 {
    match entity {
        Entity::Line { start, end } => {
            (p - start).dot(end - start) / (end - start).length_squared()
        }
        Entity::Arc(a) => a.fraction(p),
        Entity::Circle { center, .. } => (p - center).to_angle().rem_euclid(TAU) / TAU,
        Entity::Rectangle { .. } => unreachable!(),
    }
}

fn part(edges: &[Entity], from: f64, to: f64) -> Result<Shape> {
    let curve = match edges[0] {
        Entity::Arc(mut arc) => {
            arc.start += arc.sweep * from;
            arc.sweep *= to - from;
            Entity::Arc(arc)
        }
        Entity::Circle { center, radius } => Entity::Arc(Arc {
            center,
            radius,
            start: TAU * from,
            sweep: TAU * (to - from),
        }),
        Entity::Line { .. } => {
            let mut points = vec![];
            for i in from.floor() as usize..to.ceil() as usize {
                let Entity::Line { start, end } = edges[i % edges.len()] else {
                    return Err(INVALID);
                };
                if points.is_empty() {
                    points.push(start.lerp(end, from - i as f64))
                }
                points.push(start.lerp(end, (to - i as f64).min(1.)));
            }
            if points.len() > 2 {
                return Ok(Shape::Polyline {
                    points,
                    closed: false,
                });
            }
            if points.len() < 2 {
                return Err(INVALID);
            }
            Entity::Line {
                start: points[0],
                end: points[1],
            }
        }
        _ => return Err(INVALID),
    };
    Ok(Shape::Curve(curve))
}

pub(in super::super) fn trim(boundary: &Pick, target: &Pick) -> Result<Vec<Shape>> {
    if boundary.object.id == target.object.id || matches!(target.object.shape, Shape::Chain { .. })
    {
        return Err(INVALID);
    }
    let edges = target.object.shape.edges();
    let n = edges.len() as f64;
    let param = target.edge as f64 + parameter(edges[target.edge], target.at).clamp(0., 1.);
    let closed = matches!(
        target.object.shape,
        Shape::Curve(Entity::Circle { .. } | Entity::Rectangle { .. })
            | Shape::Polyline { closed: true, .. }
    );
    let mut cuts = vec![];
    let cutters = boundary.object.shape.edges();
    if edges.len().saturating_mul(cutters.len()) > 1_000_000 {
        return Err(INVALID);
    }
    for (i, &e) in edges.iter().enumerate() {
        for &c in &cutters {
            e.intersections(c, |p| {
                let mut t = i as f64 + parameter(e, p).clamp(0., 1.);
                if (t - t.round()).abs() < EPS {
                    t = t.round()
                }
                if closed {
                    cuts.push(t.rem_euclid(n))
                } else if t > EPS && t < n - EPS {
                    cuts.push(t)
                }
            })
        }
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup_by(|a, b| (*a - *b).abs() < EPS);
    if cuts.is_empty() || (closed && cuts.len() < 2) || cuts.iter().any(|t| (param - t).abs() < EPS)
    {
        return Err(INVALID);
    }
    let before = cuts.iter().copied().rfind(|v| *v < param);
    let after = cuts.iter().copied().find(|v| *v > param);
    if closed {
        let a = after.unwrap_or(cuts[0]);
        let b = before.unwrap_or(*cuts.last().ok_or(INVALID)?);
        return Ok(vec![part(&edges, a, if b < a { b + n } else { b })?]);
    }
    let mut pieces = vec![];
    if let Some(t) = before {
        pieces.push(part(&edges, 0., t)?)
    }
    if let Some(t) = after {
        pieces.push(part(&edges, t, n)?)
    }
    Ok(pieces)
}

pub(in super::super) fn extend(boundary: &Pick, target: &Pick) -> Result<Shape> {
    if boundary.object.id == target.object.id {
        return Err(INVALID);
    }
    let edges = target.object.shape.edges();
    let edge = edges[target.edge];
    let start = if edges.len() == 1 {
        parameter(edge, target.at) < 0.5
    } else {
        target.edge == 0
    };
    if (!start && target.edge + 1 != edges.len())
        || !matches!(
            target.object.shape,
            Shape::Curve(Entity::Line { .. } | Entity::Arc(_))
                | Shape::Polyline { closed: false, .. }
        )
    {
        return Err(INVALID);
    }
    let mut nearest = f64::INFINITY;
    for c in boundary.object.shape.edges() {
        edge.intersect_carriers(c, true, |point| {
            if !c.inside_arc(point) {
                return;
            }
            let t = parameter(edge, point);
            let delta = match edge {
                Entity::Arc(_) if t <= 1. + EPS => return,
                Entity::Arc(arc) if start => TAU / arc.sweep.abs() - t,
                _ if start => -t,
                _ => t - 1.,
            };
            if delta > EPS {
                nearest = nearest.min(delta)
            }
        });
    }
    if !nearest.is_finite() {
        return Err(INVALID);
    }
    let e = match edge {
        Entity::Line { start: a, end: b } => {
            let p = if start {
                a.lerp(b, -nearest)
            } else {
                a.lerp(b, 1. + nearest)
            };
            if let Shape::Polyline { mut points, closed } = target.object.shape.clone() {
                let idx = if start { 0 } else { points.len() - 1 };
                points[idx] = p;
                return Ok(Shape::Polyline { points, closed });
            }
            if start {
                Entity::Line { start: p, end: b }
            } else {
                Entity::Line { start: a, end: p }
            }
        }
        Entity::Arc(mut arc) => {
            if start {
                arc.start -= nearest * arc.sweep
            }
            arc.sweep *= 1. + nearest;
            Entity::Arc(arc)
        }
        _ => return Err(INVALID),
    };
    Ok(Shape::Curve(e))
}
