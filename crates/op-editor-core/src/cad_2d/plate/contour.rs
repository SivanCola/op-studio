//! Clearances are measured on exact circles and finite segments. Faceting
//! belongs to the 3D view and must not decide whether a hole fits.
use super::{Entity, Object, PlateIssue as Issue, Point, Shape};
use std::f64::consts::PI;
type Result<T> = std::result::Result<T, Issue>;
pub(super) const EPS: f64 = 1e-7;

#[derive(Clone, Debug)]
pub(super) enum Contour {
    Disk(Point, f64),
    Polygon(Vec<Point>),
}

fn segments(p: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

fn distance(p: Point, (a, b): (Point, Point)) -> f64 {
    Entity::Line { start: a, end: b }.distance_squared(p).sqrt()
}

fn gap(ab: (Point, Point), cd: (Point, Point)) -> f64 {
    let ((a, b), (c, d)) = (ab, cd);
    let u = b - a;
    let v = d - c;
    let det = u.perp_dot(v);
    if det != 0. {
        let t = (c - a).perp_dot(v) / det;
        let s = (c - a).perp_dot(u) / det;
        if (0.0..=1.).contains(&t) && (0.0..=1.).contains(&s) {
            return 0.;
        }
    }
    distance(a, cd)
        .min(distance(b, cd))
        .min(distance(c, ab))
        .min(distance(d, ab))
}

fn inside(poly: &[Point], p: Point) -> bool {
    segments(poly)
        .filter(|(a, b)| {
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * (b.x - a.x) / (b.y - a.y)
        })
        .count()
        % 2
        != 0
}

fn boundary_gap(a: &[Point], b: &[Point]) -> f64 {
    segments(a)
        .flat_map(|e| segments(b).map(move |f| gap(e, f)))
        .fold(f64::INFINITY, f64::min)
}

fn to_edges(poly: &[Point], p: Point) -> f64 {
    segments(poly)
        .map(|e| distance(p, e))
        .fold(f64::INFINITY, f64::min)
}

impl Contour {
    pub(super) fn from_shape(shape: &Shape) -> Result<Self> {
        let (low, high) = shape.bounds().map_err(|_| Issue::Open)?;
        if (high - low).min_element() <= EPS || (high - low).max_element() > 1e7 {
            return Err(Issue::Size);
        }
        let points = match shape {
            Shape::Chain { closed: true, .. } => return Err(Issue::CurvedPath),
            Shape::Curve(Entity::Rectangle { .. }) => vec![
                low,
                Point::new(high.x, low.y),
                high,
                Point::new(low.x, high.y),
            ],
            Shape::Curve(Entity::Circle { center, radius }) => {
                return Ok(Self::Disk(*center, *radius))
            }
            Shape::Polyline {
                points,
                closed: true,
            } if points.len() <= 2048 => points.clone(),
            Shape::Polyline { closed: true, .. } => return Err(Issue::Limit),
            _ => return Err(Issue::Open),
        };
        let n = points.len();
        for (i, (a, b)) in segments(&points).enumerate() {
            let c = points[(i + 2) % n];
            if a.distance(b) <= EPS || distance(a, (b, c)) <= EPS || distance(c, (a, b)) <= EPS {
                return Err(Issue::SelfCross);
            }
            for (j, edge) in segments(&points).enumerate().skip(i + 2) {
                if i == 0 && j == n - 1 {
                    continue;
                }
                if gap((a, b), edge) <= EPS {
                    return Err(Issue::SelfCross);
                }
            }
        }
        let poly = Self::Polygon(points);
        if poly.area() <= EPS * EPS {
            return Err(Issue::SelfCross);
        }
        Ok(poly)
    }

    pub(super) fn area(&self) -> f64 {
        match self {
            Self::Disk(_, r) => PI * r * r,
            Self::Polygon(p) => {
                segments(p)
                    .map(|(a, b)| (a - p[0]).perp_dot(b - p[0]))
                    .sum::<f64>()
                    .abs()
                    * 0.5
            }
        }
    }

    fn inside_clearance(&self, cut: &Self) -> f64 {
        use Contour::*;
        match (self, cut) {
            (Disk(c, r), Disk(p, s)) => r - c.distance(*p) - s,
            (Disk(c, r), Polygon(p)) => r - p.iter().map(|q| q.distance(*c)).fold(0., f64::max),
            (Polygon(p), Disk(c, r)) if inside(p, *c) => to_edges(p, *c) - r,
            (Polygon(p), Polygon(q)) if inside(p, q[0]) => boundary_gap(p, q),
            _ => 0.,
        }
    }

    fn separation(&self, other: &Self) -> f64 {
        use Contour::*;
        match (self, other) {
            (Disk(c, r), Disk(p, s)) => c.distance(*p) - r - s,
            (Polygon(p), Disk(c, r)) | (Disk(c, r), Polygon(p)) if !inside(p, *c) => {
                to_edges(p, *c) - r
            }
            (Polygon(p), Polygon(q)) if !inside(p, q[0]) && !inside(q, p[0]) => boundary_gap(p, q),
            _ => 0.,
        }
    }
}

pub(super) fn validate(outer: &Object, cuts: &[Object]) -> Result<(f64, Option<f64>)> {
    if cuts.len() > 256
        || std::iter::once(outer)
            .chain(cuts)
            .map(|o| match &o.shape {
                Shape::Polyline { points, .. } => points.len(),
                _ => 4,
            })
            .sum::<usize>()
            > 4096
    {
        return Err(Issue::Limit);
    }
    let shell = Contour::from_shape(&outer.shape)?;
    let mut area = shell.area();
    let mut clearance = f64::INFINITY;
    let mut holes = Vec::new();
    for o in cuts {
        let cut = Contour::from_shape(&o.shape)?;
        let margin = shell.inside_clearance(&cut);
        if margin <= EPS {
            return Err(Issue::Outside);
        }
        clearance = clearance.min(margin);
        for prev in &holes {
            let gap = cut.separation(prev);
            if gap <= EPS {
                return Err(Issue::Overlap);
            }
            clearance = clearance.min(gap);
        }
        area -= cut.area();
        holes.push(cut);
    }
    if !area.is_finite() || area <= 0. {
        return Err(Issue::Size);
    }
    Ok((area, clearance.is_finite().then_some(clearance)))
}
