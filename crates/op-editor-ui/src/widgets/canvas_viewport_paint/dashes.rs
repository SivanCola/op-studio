//! Preserve the phase of a CAD linetype across connected segments.
use super::{NodeKind, PaintCx, PaintNodeOptions, Rect, SceneNode};
use crate::Point2D as P;
use jian_scene::path_geometry::flatten_path_points;

fn dash(points: &[P], pattern: &[f32], zoom: f32, mut segment: impl FnMut(P, P)) {
    let mut phase = 0usize;
    let mut remaining = pattern[0] * zoom;
    let mut budget = 16384;
    for pair in points.windows(2) {
        let delta = pair[1] - pair[0];
        let len = delta.length();
        if len == 0. || !len.is_finite() {
            continue;
        }
        let axis = delta / len;
        let mut t = 0.;
        while t < len && budget > 0 {
            let step = (len - t).min(remaining);
            let end = t + step;
            if end <= t {
                break;
            }
            if phase.is_multiple_of(2) {
                segment(pair[0] + t * axis, pair[0] + end * axis)
            }
            remaining -= step;
            t = end;
            if remaining <= 1e-6 {
                phase = (phase + 1) % pattern.len();
                remaining = pattern[phase] * zoom;
            }
            budget -= 1;
        }
        if budget == 0 {
            break;
        }
    }
}

pub(super) fn draw(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    r: Rect,
    options: &PaintNodeOptions<'_, '_>,
) -> bool {
    let Some(pattern) = options.dashes.and_then(|map| map.get(&node.id)) else {
        return false;
    };
    let Some(stroke) = node.stroke else {
        return false;
    };
    let zoom = options.zoom;
    if pattern.iter().sum::<f32>() * zoom < 2. || !node.children.is_empty() {
        return false;
    }
    let mut points = match node.kind {
        NodeKind::Rect if node.corner_radius == 0. => {
            if let Some(fill) = node.fill {
                cx.backend.fill_rect(r, fill)
            }
            vec![
                r.origin,
                r.origin + P::X * r.size.x,
                r.origin + r.size,
                r.origin + P::Y * r.size.y,
                r.origin,
            ]
        }
        NodeKind::Ellipse if node.arc_sweep_angle.unwrap_or(360.).abs() == 360. => {
            if let Some(fill) = node.fill {
                cx.backend.fill_oval(r, fill)
            }
            let count = ((r.size.max_element().sqrt() * 6.).ceil() as usize).clamp(32, 2048);
            (0..=count)
                .map(|i| {
                    r.origin
                        + (P::ONE + P::from_angle(i as f32 * std::f32::consts::TAU / count as f32))
                            * r.size
                            * 0.5
                })
                .collect()
        }
        NodeKind::Path if node.svg_path.is_none() => {
            let flat = flatten_path_points(node);
            let points: Vec<_> = flat
                .as_slice()
                .iter()
                .map(|p| options.viewport_origin + *p * zoom)
                .collect();
            if node.path_closed {
                if let Some(fill) = node.fill {
                    cx.backend.fill_polygon(&points, fill)
                }
            }
            points
        }
        _ => return false,
    };
    if node.path_closed && points.first() != points.last() {
        points.push(points[0])
    }
    dash(&points, pattern, zoom, |a, b| {
        cx.backend
            .stroke_line(a, b, stroke.color, stroke.width * zoom)
    });
    true
}

#[cfg(test)]
#[test]
fn a_dash_continues_around_the_corner_at_viewport_scale() {
    let mut drawn = vec![];
    dash(
        &[P::ZERO, P::X * 6., P::new(6., 9.)],
        &[4., 2.],
        2.,
        |a, b| drawn.push((a, b)),
    );
    assert_eq!(
        drawn,
        vec![
            (P::ZERO, P::X * 6.),
            (P::X * 6., P::new(6., 2.)),
            (P::new(6., 6.), P::new(6., 9.))
        ]
    );
}
