use super::{Definition, DimensionKind::*, Entity, Geometry, NodeId, Point};
use crate::cad_2d::Shape;

#[derive(Clone, Debug, Default)]
pub struct Annotation {
    pub id: NodeId,
    pub locked: bool,
    pub failed: bool,
    pub lines: Vec<[Point; 2]>,
    pub label: Point,
    pub text: String,
    pub value: f64,
    pub(crate) spec: Option<super::linear::Linear>,
    pub(crate) layer: String,
}

fn number(n: f64) -> String {
    let v = format!("{n:.3}");
    let v = v.trim_end_matches('0').trim_end_matches('.');
    if v == "-0" {
        "0".into()
    } else {
        v.into()
    }
}

pub(super) fn inspect(shape: &Shape, picked: Entity) -> String {
    match picked {
        Entity::Circle { radius, .. } => format!(
            "Ø {} mm  ·  {} mm²",
            number(radius * 2.),
            number(std::f64::consts::PI * radius * radius)
        ),
        Entity::Arc(a) if !matches!(shape, Shape::Chain { .. }) => format!(
            "R {} mm  ·  {}°  ·  {} mm",
            number(a.radius),
            number(a.sweep.to_degrees().abs()),
            number(a.radius * a.sweep.abs())
        ),
        _ => {
            let mut perimeter = 0.;
            let mut twice_area = 0.;
            for e in shape.edges() {
                if let Entity::Line { start, end } = e {
                    perimeter += start.distance(end);
                    twice_area += start.perp_dot(end)
                } else if let Entity::Arc(a) = e {
                    perimeter += a.sweep.abs() * a.radius;
                    twice_area +=
                        a.at(0.).perp_dot(a.at(1.)) + a.radius.powi(2) * (a.sweep - a.sweep.sin());
                }
            }
            if matches!(
                shape,
                Shape::Polyline { closed: true, .. }
                    | Shape::Chain { closed: true, .. }
                    | Shape::Curve(Entity::Rectangle { .. })
            ) {
                format!(
                    "{} mm  ·  {} mm²",
                    number(perimeter),
                    number(0.5 * twice_area.abs())
                )
            } else {
                format!("{} mm", number(perimeter))
            }
        }
    }
}

impl Annotation {
    pub(super) fn broken(label: Point) -> Self {
        Self {
            label,
            failed: true,
            text: "! ?".into(),
            ..Self::default()
        }
    }

    fn arrow(&mut self, tip: Point, dir: Point) {
        for k in [-0.65, 0.65] {
            self.lines.push([tip, tip + dir * 2.5 + dir.perp() * k])
        }
    }

    fn extension(&mut self, point: Point, foot: Point) {
        if let Some(v) = (foot - point).try_normalize() {
            self.lines.push([point + v * 0.8, foot + v * 1.6]);
        }
    }

    pub fn pick_distance(&self, point: Point) -> f64 {
        self.lines
            .iter()
            .map(|&[start, end]| Entity::Line { start, end }.distance_squared(point).sqrt())
            .fold(point.distance(self.label), f64::min)
    }

    pub(super) fn customize(&mut self, template: Option<&str>) {
        if let Some(pattern) = template {
            self.text = pattern.replacen("<>", &self.text, 1);
        }
    }
    pub(super) fn linear(
        &mut self,
        a: Point,
        b: Point,
        axis: Point,
        placement: Point,
    ) -> Option<()> {
        let normal = axis.perp();
        let p = a + normal * (placement - a).dot(normal);
        let q = b + normal * (placement - b).dot(normal);
        let v = (q - p).try_normalize()?;
        self.value = p.distance(q);
        self.text = number(self.value);
        self.label = (p + q) * 0.5 + normal * if normal.y < 0. { -3.4 } else { 3.4 };
        self.extension(a, p);
        self.extension(b, q);
        self.lines.push([p, q]);
        let sign = if self.value < 8. { -1. } else { 1. };
        self.arrow(p, v * sign);
        self.arrow(q, -v * sign);
        if sign < 0. {
            self.lines.extend([[p, p - v * 4.], [q, q + v * 4.]])
        }
        Some(())
    }
}

fn vertex(a: Entity, b: Entity) -> Option<Point> {
    let (Entity::Line { start: p, end: q }, Entity::Line { start: r, end: s }) = (a, b) else {
        return None;
    };
    let u = q - p;
    let v = s - r;
    let det = u.perp_dot(v);
    if det.abs() <= 1e-9 * u.length() * v.length() {
        return None;
    }
    Some(p + u * (r - p).perp_dot(v) / det)
}

pub(super) fn angular_valid(a: Option<Entity>, b: Option<Entity>) -> bool {
    a.zip(b).and_then(|(a, b)| vertex(a, b)).is_some()
}

impl Definition {
    pub(super) fn layout(&self, geo: &Geometry<'_>) -> Option<Annotation> {
        let (a, first) = geo.resolve(self.sources.first()?)?;
        let shift = self
            .origin
            .map_or(Point::ZERO, |p| a - Point::from_array(p));
        let place = Point::from_array(self.placement) + shift;
        let mut out = Annotation::default();
        match self.kind {
            Inspect => return None,
            Radius | Diameter => {
                let e = first?;
                let Entity::Circle { center, radius } = e.carrier() else {
                    return None;
                };
                let mut dir = (place - center).try_normalize()?;
                if !e.inside_arc(place) {
                    dir = (a - center).try_normalize()?
                }
                let tip = center + radius * dir;
                let diameter = self.kind == Diameter;
                out.value = if diameter { radius * 2. } else { radius };
                out.text = format!("{}{}", if diameter { "Ø" } else { "R" }, number(out.value));
                if diameter {
                    let other = center - radius * dir;
                    out.lines.push([other, tip]);
                    if radius < 4. {
                        out.arrow(other, -dir);
                        out.lines.push([other, other - 4. * dir]);
                    } else {
                        out.arrow(other, dir)
                    }
                } else {
                    out.lines.push([center, tip]);
                }
                let lead = (place - tip).try_normalize().unwrap_or(dir);
                out.lines.push([tip, place]);
                out.arrow(
                    tip,
                    if place.distance(center) > radius {
                        lead
                    } else {
                        -dir
                    },
                );
                let side = if place.x >= center.x { 1. } else { -1. };
                let width = out.text.chars().count() as f64 * 2.6 + 3.;
                out.lines.push([place, place + Point::X * side * width]);
                out.label = place + Point::new(side * width * 0.5, 3.2);
            }
            _ => {
                let (b, second) = geo.resolve(self.sources.get(1)?)?;
                let v = b - a;
                match self.kind {
                    Horizontal | Vertical | Aligned => {
                        let spec = super::linear::Linear {
                            a,
                            b,
                            placement: place,
                            angle: match self.kind {
                                Aligned => None,
                                Vertical => Some(std::f64::consts::FRAC_PI_2),
                                _ => Some(self.format.angle.unwrap_or(0.)),
                            },
                            template: self.format.template.clone(),
                        };
                        out = spec.draw()?;
                        out.spec = Some(spec);
                    }
                    Angular => {
                        let origin = vertex(first?, second?)?;
                        let u = (a - origin).try_normalize()?;
                        let w = (b - origin).try_normalize()?;
                        let angle = u.angle_to(w);
                        let r = place.distance(origin);
                        if r < 1e-8 {
                            return None;
                        }
                        let p = origin + r * u;
                        let q = origin + r * w;
                        out.extension(a, p);
                        out.extension(b, q);
                        out.value = angle.abs().to_degrees();
                        out.text = format!("{}°", number(out.value));
                        out.arrow(p, u.perp() * angle.signum());
                        out.arrow(q, -w.perp() * angle.signum());
                        out.label = origin + (r + 4.) * u.rotate(Point::from_angle(angle * 0.5));
                        let steps = (angle.abs() * 32.).ceil().max(2.) as usize;
                        let mut prev = p;
                        for i in 1..=steps {
                            let next = origin
                                + r * u.rotate(Point::from_angle(angle * i as f64 / steps as f64));
                            out.lines.push([prev, next]);
                            prev = next;
                        }
                    }
                    Distance => {
                        out.value = v.length();
                        out.text = format!(
                            "{} mm  ·  {}°   ΔX {}   ΔY {}",
                            number(out.value),
                            number(v.to_angle().to_degrees()),
                            number(v.x),
                            number(v.y)
                        );
                        out.lines.push([a, b]);
                        out.label = (a + b) * 0.5 + Point::Y * 4.;
                    }
                    _ => return None,
                }
            }
        }
        (out.value > 1e-9
            && out.value.is_finite()
            && out.label.is_finite()
            && out.lines.iter().flatten().all(|p| p.is_finite()))
        .then_some(out)
    }
}
