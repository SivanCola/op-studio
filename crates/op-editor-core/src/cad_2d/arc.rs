//! Exact circular domains. The native path is split at extrema, using
//! cubic Béziers for display. Only a matching chain can be read as an arc.
use std::f64::consts::{FRAC_PI_2, FRAC_PI_8, TAU};

use super::{Plane, Point};
use jian_ops_schema::node::{PenPathAnchor, PenPathHandle};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arc {
    pub center: Point,
    pub radius: f64,
    /// Radians, counterclockwise from +X.
    pub start: f64,
    /// Signed radians. Negative values sweep clockwise.
    pub sweep: f64,
}

impl Arc {
    pub fn through(a: Point, via: Point, b: Point) -> Result<Self, &'static str> {
        let v = via - a;
        let w = b - a;
        let det = 2. * v.perp_dot(w);
        if det.abs() <= 1e-11 * v.length() * w.length() {
            return Err("expected three distinct noncollinear points");
        }
        let center = a + (w.length_squared() * v.perp() - v.length_squared() * w.perp()) / det;
        let start = (a - center).to_angle();
        let sign = det.signum();
        let sweep = sign * (sign * ((b - center).to_angle() - start)).rem_euclid(TAU);
        let arc = Self {
            center,
            radius: a.distance(center),
            start,
            sweep,
        };
        arc.validate()?;
        Ok(arc)
    }

    fn validate(self) -> Result<(), &'static str> {
        if !self.center.is_finite()
            || !self.radius.is_finite()
            || self.radius <= 0.
            || !self.start.is_finite()
            || !self.sweep.is_finite()
            || !(1e-10..TAU - 1e-10).contains(&self.sweep.abs())
        {
            return Err("invalid circular arc");
        }
        Ok(())
    }

    pub fn at(self, fraction: f64) -> Point {
        self.center + Point::from_angle(self.start + self.sweep * fraction) * self.radius
    }

    pub fn fraction(self, point: Point) -> f64 {
        let angle = (point - self.center).to_angle();
        let delta = ((angle - self.start) * self.sweep.signum()).rem_euclid(TAU);
        if delta > TAU - 1e-11 {
            0.
        } else {
            delta / self.sweep.abs()
        }
    }

    pub fn contains_angle(self, point: Point) -> bool {
        self.fraction(point) <= 1. + 1e-11
    }

    pub(super) fn bounds(self) -> Result<(Point, Point), &'static str> {
        self.validate()?;
        let a = self.at(0.);
        let b = self.at(1.);
        let (mut low, mut high) = (a.min(b), a.max(b));
        for axis in [Point::X, Point::Y, -Point::X, -Point::Y] {
            let p = self.center + axis * self.radius;
            if self.contains_angle(p) {
                low = low.min(p);
                high = high.max(p);
            }
        }
        Ok((low, high))
    }

    pub(super) fn anchors(self, plane: Plane, at: Point) -> Vec<PenPathAnchor> {
        let mut breaks = vec![0., 0.5, 1.];
        for i in 0..4 {
            let p = self.center + self.radius * Point::from_angle(i as f64 * FRAC_PI_2);
            let t = self.fraction(p);
            if t > 1e-8 && t < 1. - 1e-8 && (t - 0.5).abs() > 1e-8 {
                breaks.push(t);
            }
        }
        breaks.sort_by(f64::total_cmp);
        let mut times = vec![0.];
        for pair in breaks.windows(2) {
            let delta = pair[1] - pair[0];
            let count = ((delta * self.sweep.abs() / FRAC_PI_8).ceil() as usize).clamp(1, 5);
            times.extend((1..=count).map(|i| pair[0] + delta * i as f64 / count as f64));
        }
        times
            .iter()
            .enumerate()
            .map(|(i, &t)| {
                let p = plane.to_canvas(self.at(t)) - at;
                let tangent =
                    Point::from_angle(self.start + self.sweep * t).perp() * Point::new(1., -1.);
                let handle = |other: &f64| {
                    let d = tangent
                        * (plane.units_per_mm
                            * self.radius
                            * (4. / 3.)
                            * ((other - t) * self.sweep * 0.25).tan());
                    PenPathHandle { x: d.x, y: d.y }
                };
                PenPathAnchor {
                    x: p.x,
                    y: p.y,
                    handle_in: i.checked_sub(1).map(|j| handle(&times[j])),
                    handle_out: times.get(i + 1).map(handle),
                    point_type: None,
                }
            })
            .collect()
    }

    /// Reject modified handles and non-uniform scale, even when three
    /// of the remaining anchors happen to lie on a common circle.
    pub(super) fn from_path(
        points: &[PenPathAnchor],
        to_mm: impl Fn(Point) -> Point,
    ) -> Option<Self> {
        if !(3..=34).contains(&points.len()) {
            return None;
        }
        let p = |a: &PenPathAnchor| to_mm(Point::new(a.x, a.y));
        let arc = Self::through(
            p(&points[0]),
            p(&points[points.len() / 2]),
            p(points.last()?),
        )
        .ok()?;
        let tolerance = 1e-8 * arc.radius.max(1.);
        let mut total = 0.;
        for pair in points.windows(2) {
            let (a, b) = (p(&pair[0]), p(&pair[1]));
            let va = a - arc.center;
            let vb = b - arc.center;
            // Near an extremum the clipped cubic can be shorter than
            // the angular resolution of acos(dot). Preserve its sign.
            let angle = va.perp_dot(vb).atan2(va.dot(vb));
            let k = (4. / 3.) * (angle * 0.25).tan();
            let control =
                |a: &PenPathAnchor, h: &PenPathHandle| to_mm(Point::new(a.x + h.x, a.y + h.y));
            if angle.abs() > FRAC_PI_8 + 1e-8
                || angle * arc.sweep <= 0.
                || (vb.length() - arc.radius).abs() > tolerance
                || control(&pair[0], pair[0].handle_out.as_ref()?).distance(a + k * va.perp())
                    > tolerance
                || control(&pair[1], pair[1].handle_in.as_ref()?).distance(b - k * vb.perp())
                    > tolerance
            {
                return None;
            }
            total += angle;
        }
        ((total - arc.sweep).abs() < 1e-8).then_some(arc)
    }
}
