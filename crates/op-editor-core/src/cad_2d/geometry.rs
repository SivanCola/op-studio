//! Analytic picking in the drawing plane. Never infer coordinates from a
//! rendered polyline or from the 3D viewport.
use super::{Entity, Feature, Point};
use crate::NodeId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SnapKind {
    Endpoint,
    Intersection,
    Center,
    Midpoint,
    Perpendicular,
    Tangent,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snap {
    pub kind: SnapKind,
    pub at: Point,
}

impl Entity {
    /// Squared distance to the finite curve, in mm². Rectangles are
    /// expanded into their four edges by the board reader.
    pub fn distance_squared(self, p: Point) -> f64 {
        match self {
            Self::Arc(arc) if arc.contains_angle(p) => {
                (p.distance(arc.center) - arc.radius).powi(2)
            }
            Self::Arc(arc) => p
                .distance_squared(arc.at(0.))
                .min(p.distance_squared(arc.at(1.))),
            Self::Circle { center, radius } => (p.distance(center) - radius).powi(2),
            Self::Line { start, end } => {
                let v = end - start;
                let t = (p - start).dot(v) / v.length_squared();
                p.distance_squared(start + t.clamp(0., 1.) * v)
            }
            Self::Rectangle { a, b } => {
                let q = (p - (a + b) * 0.5).abs() - (a - b).abs() * 0.5;
                q.max(Point::ZERO).length_squared() + q.max_element().min(0.).powi(2)
            }
        }
    }

    fn landmarks(self, mut hit: impl FnMut(SnapKind, Point)) {
        match self {
            Self::Arc(arc) => {
                hit(SnapKind::Center, arc.center);
                hit(SnapKind::Endpoint, arc.at(0.));
                hit(SnapKind::Endpoint, arc.at(1.));
                hit(SnapKind::Midpoint, arc.at(0.5));
            }
            Self::Circle { center, .. } => hit(SnapKind::Center, center),
            Self::Line { start, end } => {
                hit(SnapKind::Endpoint, start);
                hit(SnapKind::Endpoint, end);
                hit(SnapKind::Midpoint, start.lerp(end, 0.5));
            }
            Self::Rectangle { .. } => {}
        }
    }

    pub(super) fn carrier(self) -> Self {
        if let Self::Arc(a) = self {
            Self::Circle {
                center: a.center,
                radius: a.radius,
            }
        } else {
            self
        }
    }

    pub(super) fn inside_arc(self, point: Point) -> bool {
        !matches!(self,Self::Arc(a) if !a.contains_angle(point))
    }

    fn projected(self, anchor: Point, mut hit: impl FnMut(SnapKind, Point)) {
        match self.carrier() {
            Self::Line { start, end } => {
                let v = end - start;
                let t = (anchor - start).dot(v) / v.length_squared();
                if on_segment(t) {
                    hit(SnapKind::Perpendicular, start.lerp(end, t.clamp(0., 1.)))
                }
            }
            Self::Circle { center, radius } => {
                let v = anchor - center;
                let Some(u) = v.try_normalize() else { return };
                let ratio = radius / v.length();
                for side in [-1., 1.] {
                    let p = center + side * radius * u;
                    if self.inside_arc(p) {
                        hit(SnapKind::Perpendicular, p)
                    }
                    if ratio < 1. {
                        let p = center
                            + radius * (ratio * u + side * (1. - ratio * ratio).sqrt() * u.perp());
                        if self.inside_arc(p) {
                            hit(SnapKind::Tangent, p)
                        }
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn intersections(self, other: Self, mut hit: impl FnMut(Point)) {
        self.intersect_carriers(other, false, |p| {
            if self.inside_arc(p) && other.inside_arc(p) {
                hit(p)
            }
        })
    }

    pub(super) fn intersect_carriers(
        self,
        other: Self,
        extend_first: bool,
        mut hit: impl FnMut(Point),
    ) {
        use Entity::*;
        let first = self.carrier();
        match (first, other.carrier()) {
            (Line { start: a, end: b }, Line { start: c, end: d }) => {
                let v = b - a;
                let w = d - c;
                let det = v.perp_dot(w);
                if det.abs() <= f64::EPSILON * 16. * v.length() * w.length() {
                    return;
                }
                let t = (c - a).perp_dot(w) / det;
                let u = (c - a).perp_dot(v) / det;
                if (extend_first || on_segment(t)) && on_segment(u) {
                    hit(a + t * v);
                }
            }
            (Line { start, end }, Circle { center, radius })
            | (Circle { center, radius }, Line { start, end }) => {
                let len = (end - start).length();
                if len == 0. {
                    return;
                }
                let axis = (end - start) / len;
                let delta = center - start;
                let along = delta.dot(axis);
                let height = delta.perp_dot(axis).abs();
                roots(radius, height, |x| {
                    let t = (along + x) / len;
                    if on_segment(t) || (extend_first && matches!(first, Line { .. })) {
                        hit(start.lerp(end, t));
                    }
                });
            }
            (
                Circle {
                    center: a,
                    radius: r,
                },
                Circle {
                    center: b,
                    radius: s,
                },
            ) => {
                let d = a.distance(b);
                if d == 0. || d > r + s || d < (r - s).abs() {
                    return;
                }
                let axis = (b - a) / d;
                let x = (d + (r - s) * (r + s) / d) * 0.5;
                let base = a + x * axis;
                roots(r, x.abs(), |y| hit(base + y * axis.perp()));
            }
            _ => {}
        }
    }
}

fn on_segment(t: f64) -> bool {
    (-1e-12..=1.0 + 1e-12).contains(&t)
}

fn roots(radius: f64, distance: f64, mut hit: impl FnMut(f64)) {
    let gap = radius - distance;
    if gap.abs() <= 32. * f64::EPSILON * radius {
        hit(0.);
    } else if gap > 0. {
        let delta = (gap * (radius + distance)).sqrt();
        hit(-delta);
        hit(delta);
    }
}

/// Tolerance is supplied by the viewport in millimeters. Only curves
/// touching the pick disk can have an intersection inside it.
pub fn snap_at(
    features: &[Feature],
    pointer: Point,
    tolerance: f64,
    anchor: Option<Point>,
) -> Option<Snap> {
    let mut best: Option<(f64, Snap)> = None;
    let limit = tolerance * tolerance;
    let mut hit = |kind: SnapKind, at: Point| {
        let d = at.distance_squared(pointer);
        if d <= limit && best.is_none_or(|(old, s)| d < old || (d == old && kind < s.kind)) {
            best = Some((d, Snap { kind, at }));
        }
    };
    let mut near = Vec::new();
    for feature in features {
        let geometry = feature.geometry;
        geometry.landmarks(&mut hit);
        let d = geometry.distance_squared(pointer);
        if d <= limit {
            near.push((d, geometry));
            if let Some(a) = anchor {
                geometry.projected(a, &mut hit)
            }
        }
    }
    // Bound the quadratic step at dense crossings. Retain the nearest
    // candidates independently of layer order.
    const MAX_CROSSING_CURVES: usize = 64;
    if near.len() > MAX_CROSSING_CURVES {
        near.select_nth_unstable_by(MAX_CROSSING_CURVES, |a, b| a.0.total_cmp(&b.0));
        near.truncate(MAX_CROSSING_CURVES);
    }
    for (i, (_, geometry)) in near.iter().enumerate() {
        for (_, other) in &near[..i] {
            geometry.intersections(*other, |at| hit(SnapKind::Intersection, at));
        }
    }
    best.map(|(_, s)| s)
}

pub fn pick(features: &[Feature], pointer: Point, tolerance: f64) -> Option<NodeId> {
    features
        .iter()
        .rev()
        .filter(|f| !f.locked)
        .map(|f| (f.geometry.distance_squared(pointer), &f.id))
        .filter(|(d, _)| *d <= tolerance * tolerance)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id)| id.clone())
}
