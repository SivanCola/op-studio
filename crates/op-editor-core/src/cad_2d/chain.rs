//! A polyline with signed circular segments is one editable native path.
//! Store only the number of cubic spans per edge. Recover the current
//! geometry from the visible path, including after a native transform.
use super::{Arc, Entity, Plane, Point, Shape};
use jian_ops_schema::node::{PenNode, PenPathAnchor};

pub(super) const PREFIX: &str = "op:cad-chain 1 ";

pub(super) fn ends(edge: Entity) -> Option<(Point, Point)> {
    match edge {
        Entity::Line { start, end } => Some((start, end)),
        Entity::Arc(a) => Some((a.at(0.), a.at(1.))),
        _ => None,
    }
}

pub(super) fn bounds(edges: &[Entity], closed: bool) -> Result<(Point, Point), &'static str> {
    let error = "disconnected polyline";
    let mut low = Point::splat(f64::INFINITY);
    let mut high = -low;
    let (first, _) = ends(*edges.first().ok_or(error)?).ok_or(error)?;
    let mut last = first;
    for &edge in edges {
        let (a, b) = ends(edge).ok_or(error)?;
        if last.distance(a) > 1e-7 {
            return Err(error);
        }
        let (lo, hi) = edge.bounds()?;
        low = low.min(lo);
        high = high.max(hi);
        last = b;
    }
    if closed && last.distance(first) > 1e-7 {
        return Err(error);
    }
    Ok((low, high))
}

fn anchor(p: Point) -> PenPathAnchor {
    PenPathAnchor {
        x: p.x,
        y: p.y,
        handle_in: None,
        handle_out: None,
        point_type: None,
    }
}
pub(super) fn node(
    shape: &Shape,
    edges: &[Entity],
    closed: bool,
    id: &str,
    plane: &Plane,
) -> Result<PenNode, String> {
    let (low, high) = shape.bounds()?;
    let mut n = Entity::Line {
        start: low,
        end: high,
    }
    .node(id, plane)?;
    let at = plane.to_canvas(Point::new(low.x, high.y));
    let mut points: Vec<PenPathAnchor> = vec![];
    let mut spans = vec![];
    for e in edges {
        let mut part = match *e {
            Entity::Arc(a) => a.anchors(*plane, at),
            Entity::Line { start, end } => vec![
                anchor(plane.to_canvas(start) - at),
                anchor(plane.to_canvas(end) - at),
            ],
            _ => return Err("invalid polyline".into()),
        };
        spans.push(part.len() - 1);
        if let Some(last) = points.last_mut() {
            last.handle_out = part.remove(0).handle_out;
        }
        points.extend(part);
    }
    if closed {
        let last = points.pop().ok_or("empty path")?;
        points[0].handle_in = last.handle_in;
    }
    let PenNode::Path(path) = &mut n else {
        unreachable!()
    };
    path.closed = Some(closed);
    path.base.name = Some("Polyline".into());
    path.base.explain = Some(format!(
        "{PREFIX}{}",
        serde_json::to_string(&spans).map_err(|_| "invalid path")?
    ));
    path.anchors = Some(points);
    Ok(n)
}

pub(super) fn read(
    raw: &str,
    anchors: &[PenPathAnchor],
    closed: bool,
    to_mm: impl Fn(Point) -> Point,
) -> Option<Vec<Entity>> {
    let spans: Vec<usize> = serde_json::from_str(raw).ok()?;
    let mut offset = 0usize;
    let mut edges = Vec::new();
    let p = |a: &PenPathAnchor| to_mm(Point::new(a.x, a.y));
    for count in spans {
        if !(1..=33).contains(&count) {
            return None;
        }
        let end = offset.checked_add(count)?;
        let wrap = closed && end == anchors.len();
        let first = anchors.get(offset)?;
        let last = anchors.get(if wrap { 0 } else { end })?;
        let e = if count == 1 {
            if first.handle_out.is_some() || last.handle_in.is_some() {
                return None;
            }
            Entity::Line {
                start: p(first),
                end: p(last),
            }
        } else {
            let arc = if wrap {
                let mut tail = anchors[offset..].to_vec();
                tail.push(last.clone());
                Arc::from_path(&tail, &to_mm)?
            } else {
                Arc::from_path(&anchors[offset..=end], &to_mm)?
            };
            Entity::Arc(arc)
        };
        offset = end;
        edges.push(e);
    }
    if offset + usize::from(!closed) != anchors.len() {
        return None;
    }
    bounds(&edges, closed).ok()?;
    Some(edges)
}
