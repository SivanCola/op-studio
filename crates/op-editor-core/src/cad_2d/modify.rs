//! Pure geometry for interactive and scripted edits. Resolve the entire
//! result in millimetres before touching the document.
use super::{Arc, DraftError, Entity, Object, Point, Shape};

mod cut;
pub(super) use cut::{extend, trim};

const EPS: f64 = 1e-9;
type Result<T> = std::result::Result<T, DraftError>;
const INVALID: DraftError = DraftError::Invalid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Move,
    Copy,
    Rotate,
    Mirror,
    Offset,
    Trim,
    Extend,
    Fillet,
    Chamfer,
}

#[derive(Clone, Debug)]
pub struct Pick {
    pub object: Object,
    pub edge: usize,
    pub at: Point,
}

impl Pick {
    pub fn nearest(objects: Vec<Object>, p: Point, tolerance: f64) -> Option<Self> {
        objects
            .into_iter()
            .rev()
            .filter_map(|object| {
                let (edge, d) = object
                    .shape
                    .edges()
                    .iter()
                    .enumerate()
                    .map(|(i, e)| (i, e.distance_squared(p)))
                    .filter(|(_, d)| *d <= tolerance * tolerance)
                    .min_by(|a, b| a.1.total_cmp(&b.1))?;
                Some((
                    d,
                    Self {
                        object,
                        edge,
                        at: p,
                    },
                ))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, pick)| pick)
    }
    fn line(&self) -> Result<(Point, Point)> {
        let Entity::Line { start, end } = self.object.shape.edges()[self.edge] else {
            return Err(INVALID);
        };
        Ok((start, end))
    }
}

pub(super) fn transformed(
    shape: &Shape,
    kind: Edit,
    base: Point,
    end: Point,
    angle: f64,
) -> Result<Shape> {
    let v = end - base;
    let result = match kind {
        Edit::Move | Edit::Copy if v.length() > EPS => shape.map(|p| p + v, false),
        Edit::Rotate if angle.is_finite() && angle.rem_euclid(360.) != 0. => {
            let rot = Point::from_angle(angle.rem_euclid(360.).to_radians());
            shape.map(|p| base + rot.rotate(p - base), false)
        }
        Edit::Mirror => {
            let axis = v.try_normalize().ok_or(INVALID)?;
            shape.map(|p| base + 2. * axis.dot(p - base) * axis - (p - base), true)
        }
        _ => return Err(INVALID),
    };
    result.bounds().map_err(|_| INVALID)?;
    Ok(result)
}

fn crossing(a: Point, dir: Point, b: Point, other: Point) -> Result<Point> {
    let det = dir.perp_dot(other);
    if det.abs() <= EPS * dir.length() * other.length() {
        return Err(INVALID);
    }
    Ok(a + dir * ((b - a).perp_dot(other) / det))
}

fn offset_vertices(points: &[Point], closed: bool, amount: f64) -> Result<Vec<Point>> {
    let n = points.len();
    let mut out = Vec::with_capacity(n);
    for (i, &p) in points.iter().enumerate() {
        let before = (p - points[(i + n - 1) % n]).normalize_or_zero();
        let after = (points[(i + 1) % n] - p).normalize_or_zero();
        let delta = if !closed && i == 0 {
            after.perp()
        } else if !closed && i == n - 1 {
            before.perp()
        } else {
            let denom = 1. + before.dot(after);
            if denom <= EPS {
                return Err(INVALID);
            }
            (before + after).perp() / denom
        };
        out.push(p + delta * amount);
    }
    for i in 0..n - usize::from(!closed) {
        let j = (i + 1) % n;
        if (points[j] - points[i]).dot(out[j] - out[i]) <= EPS {
            return Err(INVALID);
        }
    }
    let edges = Shape::Polyline {
        points: out.clone(),
        closed,
    }
    .edges();
    if edges.len() > 4096 {
        return Err(INVALID);
    }
    for (i, e) in edges.iter().enumerate() {
        for (j, f) in edges[..i.saturating_sub(1)].iter().enumerate() {
            if closed && j == 0 && i == edges.len() - 1 {
                continue;
            }
            let mut crosses = false;
            e.intersections(*f, |_| crosses = true);
            if crosses {
                return Err(INVALID);
            }
        }
    }
    Ok(out)
}

/// Positive offset is left of an oriented line or outward from a circle.
/// When a side point is supplied, its side determines the sign.
pub(super) fn offset(pick: &Pick, amount: f64, side: Option<Point>) -> Result<Shape> {
    if !amount.is_finite() || amount.abs() <= EPS {
        return Err(INVALID);
    }
    let signed = |dist: f64| {
        if side.is_some() {
            amount.abs() * dist.signum()
        } else {
            amount
        }
    };
    let shape = &pick.object.shape;
    let result = match shape {
        Shape::Chain { .. } => return Err(INVALID),
        Shape::Curve(Entity::Circle { center, radius }) => {
            let delta = signed(side.unwrap_or(pick.at).distance(*center) - radius);
            Shape::Curve(Entity::Circle {
                center: *center,
                radius: radius + delta,
            })
        }
        Shape::Curve(Entity::Arc(arc)) => {
            let mut a = *arc;
            a.radius += signed(side.unwrap_or(pick.at).distance(a.center) - a.radius);
            Shape::Curve(Entity::Arc(a))
        }
        Shape::Curve(Entity::Rectangle { a, b }) => {
            let (lo, hi) = (a.min(*b), a.max(*b));
            let inside = side.is_some_and(|p| p.cmpgt(lo).all() && p.cmplt(hi).all());
            let d = Point::splat(signed(if inside { -1. } else { 1. }));
            if (hi - lo + 2. * d).min_element() <= EPS {
                return Err(INVALID);
            }
            Shape::Curve(Entity::Rectangle {
                a: lo - d,
                b: hi + d,
            })
        }
        _ => {
            let (a, b) = pick.line()?;
            let normal = (b - a).normalize().perp();
            let d = signed((side.unwrap_or(pick.at) - a).dot(normal));
            match shape {
                Shape::Polyline { points, closed } => Shape::Polyline {
                    points: offset_vertices(points, *closed, d)?,
                    closed: *closed,
                },
                _ => shape.map(|p| p + d * normal, false),
            }
        }
    };
    result.bounds().map_err(|_| INVALID)?;
    Ok(result)
}

fn arm(pick: &Pick, corner: Point) -> Result<(Point, f64, bool)> {
    let (a, b) = pick.line()?;
    let axis = (b - a).normalize();
    let along = (pick.at - corner).dot(axis);
    if along.abs() < EPS {
        return Err(INVALID);
    }
    let dir = axis * along.signum();
    let length = (a - corner).dot(dir).max((b - corner).dot(dir));
    Ok((dir, length, along > 0.))
}

pub(super) struct Corner {
    pub a: Entity,
    pub b: Entity,
    pub join: Option<Entity>,
}

pub(super) fn corner(a: &Pick, b: &Pick, size: f64, round: bool) -> Result<Corner> {
    if !size.is_finite() || size < 0. {
        return Err(INVALID);
    }
    let (p, q) = a.line()?;
    let (r, s) = b.line()?;
    let c = crossing(p, q - p, r, s - r)?;
    let (u, len_u, first) = arm(a, c)?;
    let (v, len_v, second) = arm(b, c)?;
    let half = u.angle_to(v).abs() * 0.5;
    let run = if round { size / half.tan() } else { size };
    if run + EPS >= len_u.min(len_v) {
        return Err(INVALID);
    }
    let x = c + run * u;
    let y = c + run * v;
    let join = if size == 0. {
        None
    } else if round {
        let center = c + (u + v).normalize() * (size / half.sin());
        Some(Entity::Arc(Arc {
            center,
            radius: size,
            start: (x - center).to_angle(),
            sweep: (x - center).angle_to(y - center),
        }))
    } else {
        Some(Entity::Line { start: x, end: y })
    };
    let a = if first {
        Entity::Line { start: x, end: q }
    } else {
        Entity::Line { start: p, end: x }
    };
    let b = if second {
        Entity::Line { start: y, end: s }
    } else {
        Entity::Line { start: r, end: y }
    };
    Ok(Corner { a, b, join })
}
