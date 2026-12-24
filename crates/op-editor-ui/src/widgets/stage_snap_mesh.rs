//! Construction points on authored triangle surfaces. Weld coincident
//! positions before checking adjacency so UV seams are not geometric edges.
use super::{Kind, Object3d, Vec3};
use jian_widgets::scene3d::Mesh3d;
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
};

struct Cached {
    mesh: Mesh3d,
    scale: Vec3,
    points: Vec<(Kind, Vec3)>,
}
thread_local! {
    static CACHE: RefCell<VecDeque<Cached>> = const { RefCell::new(VecDeque::new()) };
}

pub(super) fn features(obj: &Object3d, mut emit: impl FnMut(Kind, Vec3)) {
    let mesh = &obj.mesh;
    let scale = Vec3::from_array(
        [Vec3::X, Vec3::Y, Vec3::Z].map(|axis| obj.transform.transform_vector3(axis).length()),
    );
    if scale.min_element() <= 0. {
        return;
    }
    CACHE.with(|cache| {
        let mut entries = cache.borrow_mut();
        let index = entries.iter().position(|entry| {
            entry.mesh.positions().as_ptr() == mesh.positions().as_ptr()
                && entry.mesh.indices().as_ptr() == mesh.indices().as_ptr()
                && entry.scale == scale
        });
        let entry = match index {
            Some(i) => entries.remove(i).unwrap(),
            None => Cached {
                mesh: mesh.clone(),
                scale,
                points: extract(mesh, scale),
            },
        };
        for &(kind, local) in &entry.points {
            emit(kind, local);
        }
        entries.push_front(entry);
        let mut total = entries
            .iter()
            .map(|c| c.mesh.indices().len())
            .sum::<usize>();
        while entries.len() > 256 || (entries.len() > 1 && total > 3_600_000) {
            total -= entries.pop_back().unwrap().mesh.indices().len();
        }
    });
}

struct Edge {
    normal: Vec3,
    faces: u32,
    crease: bool,
}

fn extract(mesh: &Mesh3d, scale: Vec3) -> Vec<(Kind, Vec3)> {
    let mut welded = HashMap::new();
    let mut points = Vec::new();
    let mut edges = HashMap::new();
    for tri in mesh.indices().chunks_exact(3) {
        let [a, b, c] = [tri[0], tri[1], tri[2]].map(|index| {
            let p = Vec3::from(mesh.positions()[index as usize]);
            let key = p.to_array().map(|v| (v * 1_000_000.).round() as i32);
            *welded.entry(key).or_insert_with(|| {
                points.push(p * scale);
                points.len() - 1
            })
        });
        let Some(normal) = (points[b] - points[a])
            .cross(points[c] - points[a])
            .try_normalize()
        else {
            continue;
        };
        for (u, v) in [(a, b), (b, c), (c, a)] {
            // Keep open boundaries and creases of at least 20 degrees.
            // Opposite winding on coplanar triangles is still a flat patch.
            edges
                .entry((u.min(v), u.max(v)))
                .and_modify(|edge: &mut Edge| {
                    edge.faces += 1;
                    edge.crease |= edge.normal.dot(normal).abs() < 20_f32.to_radians().cos();
                })
                .or_insert(Edge {
                    normal,
                    faces: 1,
                    crease: false,
                });
        }
    }
    let mut result = Vec::new();
    let mut neighbors = vec![Vec::new(); points.len()];
    for ((a, b), edge) in edges {
        if edge.faces != 2 || edge.crease {
            neighbors[a].push(b);
            neighbors[b].push(a);
        }
    }
    // Tessellating one straight edge into multiple triangles must not
    // create new corners or change the location of its midpoint.
    for i in 0..points.len() {
        let &[a, b] = neighbors[i].as_slice() else {
            continue;
        };
        let u = (points[i] - points[a]).normalize_or_zero();
        let v = (points[b] - points[i]).normalize_or_zero();
        if u.dot(v) > 0.999999 {
            for (end, next) in [(a, b), (b, a)] {
                if let Some(slot) = neighbors[end].iter_mut().find(|j| **j == i) {
                    *slot = next;
                }
            }
            neighbors[i].clear();
        }
    }
    // An isolated, closed chain of feature edges can describe a hole.
    // Do not fit a circle to partial arcs, branches or a few polygon corners.
    let mut visited = vec![false; points.len()];
    let mut chain = Vec::new();
    for start in 0..points.len() {
        if visited[start] || neighbors[start].len() != 2 {
            continue;
        }
        chain.clear();
        let (mut prev, mut current) = (start, start);
        while !visited[current] && neighbors[current].len() == 2 {
            chain.push(current);
            visited[current] = true;
            let adjacent = &neighbors[current];
            (prev, current) = (current, adjacent[usize::from(adjacent[0] == prev)]);
        }
        if current == start && chain.len() >= 12 {
            let ring: Vec<_> = chain.iter().map(|&i| points[i]).collect();
            let center = circle(&ring);
            if let Some(center) = center {
                result.push((Kind::Center, center / scale));
            }
            if center.is_some() || sampled_ellipse(&ring) {
                // Tessellation points on a round rim are not corners.
                for &i in &chain {
                    neighbors[i].clear();
                }
            }
        }
    }
    for (i, adjacent) in neighbors.iter().enumerate() {
        if !adjacent.is_empty() {
            result.push((Kind::Vertex, points[i] / scale));
        }
        for &j in adjacent.iter().filter(|&&j| j > i) {
            result.push((Kind::Midpoint, (points[i] + points[j]) * 0.5 / scale));
        }
    }
    result
}

// A stretched, uniformly sampled circle is still smooth. It has no
// circular center target and no individually selectable chord midpoints.
fn sampled_ellipse(ring: &[Vec3]) -> bool {
    let center = ring.iter().copied().sum::<Vec3>() / ring.len() as f32;
    let step = std::f32::consts::TAU / ring.len() as f32;
    let u = ring[0] - center;
    let q = ring.len() / 4;
    let (sin, cos) = (q as f32 * step).sin_cos();
    let v = (ring[q] - center - u * cos) / sin;
    let eps = u.length().max(v.length()) * 0.0005;
    ring.iter().enumerate().all(|(i, point)| {
        let (s, c) = (i as f32 * step).sin_cos();
        point.distance(center + u * c + v * s) < eps
    })
}

fn circle(ring: &[Vec3]) -> Option<Vec3> {
    let count = ring.len();
    // Circumcenter from three separated samples. Check every vertex in
    // physical proportions, including planarity and one complete winding.
    let a = ring[0];
    let u = ring[count / 3] - a;
    let v = ring[2 * count / 3] - a;
    let n = u.cross(v);
    let normal = n.try_normalize()?;
    let center = a
        + (u.length_squared() * v.cross(n) + v.length_squared() * n.cross(u))
            / (2. * n.length_squared());
    let radius = a.distance(center);
    if !radius.is_finite() || radius <= 0. {
        return None;
    }
    let mut previous = ring[count - 1] - center;
    let mut sweep = 0.;
    for &point in ring {
        let d = point - center;
        let angle = normal.dot(previous.cross(d)).atan2(previous.dot(d));
        if (d.length() - radius).abs() > radius * 0.0005
            || d.dot(normal).abs() > radius * 0.0005
            || !(0.0..=std::f32::consts::FRAC_PI_2).contains(&angle)
        {
            return None;
        }
        sweep += angle;
        previous = d;
    }
    ((sweep - std::f32::consts::TAU).abs() < 0.001).then_some(center)
}
