//! Line-oriented coordinate input. Parse into a new drawing atomically.
use super::{Arc, Drawing, Entity, Shape};
use glam::DVec2;

fn number(s: &str) -> Result<f64, &'static str> {
    s.parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .ok_or("expected a finite number")
}

pub(super) fn point(s: &str, previous: Option<DVec2>) -> Result<DVec2, &'static str> {
    let (base, coords) = match s.strip_prefix('@') {
        Some(rest) => (previous.ok_or("first point must be absolute")?, rest),
        None => (DVec2::ZERO, s),
    };
    let (x, y) = coords.split_once(',').ok_or("expected x,y or @dx,dy")?;
    Ok(base + DVec2::new(number(x)?, number(y)?))
}

impl Drawing {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut drawing = Self::default();
        for (i, line) in text.lines().enumerate() {
            let line = line.split_once('#').map_or(line, |(commands, _)| commands);
            for (j, command) in line.split(';').enumerate() {
                let mut parts = command.split_whitespace();
                let Some(name) = parts.next() else { continue };
                drawing
                    .read_command(name, parts)
                    .map_err(|e| format!("line {}, command {} ({name}): {e}", i + 1, j + 1))?;
            }
        }
        if drawing.entities.is_empty() {
            return Err("drawing is empty".into());
        }
        Ok(drawing)
    }

    fn read_command(
        &mut self,
        name: &str,
        mut args: std::str::SplitWhitespace<'_>,
    ) -> Result<(), &'static str> {
        let first = point(args.next().ok_or("expected a first point")?, None)?;
        let second = args.next().ok_or("missing second point or radius")?;
        match name.to_ascii_uppercase().as_str() {
            "ARC" => {
                let via = point(second, Some(first))?;
                let end = point(args.next().ok_or("expected arc endpoint")?, Some(via))?;
                if args.next().is_some() {
                    return Err("unexpected trailing input");
                }
                self.add(Entity::Arc(Arc::through(first, via, end)?))
            }
            "PLINE" => {
                let mut points = vec![first];
                let mut closed = false;
                for s in std::iter::once(second).chain(args) {
                    if closed {
                        return Err("unexpected input after CLOSE");
                    }
                    if s.eq_ignore_ascii_case("close") {
                        closed = true;
                    } else {
                        points.push(point(s, points.last().copied())?);
                    }
                }
                if points.len() >= 3 && points.first() == points.last() {
                    points.pop();
                    closed = true
                }
                self.add_shape(Shape::Polyline { points, closed })
            }
            "LINE" => {
                let mut start = first;
                for s in std::iter::once(second).chain(args) {
                    let end = point(s, Some(start))?;
                    self.add(Entity::Line { start, end })?;
                    start = end;
                }
                Ok(())
            }
            "RECT" | "CIRCLE" if args.next().is_some() => Err("unexpected trailing input"),
            "RECT" => self.add(Entity::Rectangle {
                a: first,
                b: point(second, Some(first))?,
            }),
            "CIRCLE" => self.add(Entity::Circle {
                center: first,
                radius: number(second)?,
            }),
            _ => Err("expected LINE, PLINE, ARC, RECT or CIRCLE"),
        }
    }
}
