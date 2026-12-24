//! Extrude the even-odd material domain. Every opening has a real inner
//! wall carrying its source id. All coordinates are local mm, +Z up.
use super::{contour::Contour, NodeId, Plate, Point, Shape};
use jian_widgets::scene3d::Mesh3d;
use lyon_tessellation::{
    math::point, path::Path, BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex,
    VertexBuffers,
};
use std::{
    collections::HashMap,
    f64::consts::{PI, TAU},
};

#[derive(Clone, Debug)]
pub struct PlateMesh {
    pub faces: Mesh3d,
    /// Outside first, followed by the inner walls in linked feature order.
    pub walls: Vec<(NodeId, Mesh3d)>,
    pub center: Point,
    pub thickness: f64,
}

type Result<T> = std::result::Result<T, &'static str>;
type XY = [f32; 2];
fn ring(shape: &Shape, center: Point, outside: bool) -> Result<Vec<XY>> {
    let points = match Contour::from_shape(shape).map_err(|e| e.message())? {
        Contour::Disk(origin, r) => {
            // Target 0.005 mm chord error for typical holes. Use multiples
            // of four so all four axial extrema remain exact.
            let steps = (((PI / (1. - 0.005 / r).clamp(-1., 1.).acos()).ceil() as usize)
                .clamp(64, 256))
            .next_multiple_of(4);
            (0..steps)
                .map(|i| {
                    let axis = if i % (steps / 4) == 0 {
                        [Point::X, Point::Y, -Point::X, -Point::Y][i / (steps / 4)]
                    } else {
                        Point::from_angle(TAU * i as f64 / steps as f64)
                    };
                    origin + axis * r
                })
                .collect()
        }
        Contour::Polygon(points) => points,
    };
    let mut ring = points
        .into_iter()
        .map(|p| (p - center).as_vec2().to_array())
        .collect::<Vec<_>>();
    let area = edges(&ring)
        .map(|([x, y], [a, b])| x as f64 * b as f64 - y as f64 * a as f64)
        .sum::<f64>();
    if (area > 0.) != outside {
        ring.reverse()
    }
    Ok(ring)
}

fn edges(ring: &[XY]) -> impl Iterator<Item = (XY, XY)> + '_ {
    ring.iter()
        .copied()
        .zip(ring.iter().copied().cycle().skip(1))
}

fn wall(ring: &[XY], z: f32) -> Result<Mesh3d> {
    let (mut pos, mut normals, mut ix) = (vec![], vec![], vec![]);
    for ([x, y], [a, b]) in edges(ring) {
        let len = (a - x).hypot(b - y);
        if !len.is_finite() || len <= 0. {
            return Err("edge below mesh precision");
        }
        let n = [(b - y) / len, (x - a) / len, 0.];
        let i = pos.len() as u32;
        pos.extend([[x, y, -z], [a, b, -z], [a, b, z], [x, y, z]]);
        normals.extend([n; 4]);
        ix.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
    }
    Mesh3d::new(pos, ix)?.with_normals(normals)
}

// A 2D fill can legally end a short triangle edge in the middle of a
// longer one, especially at the extrema of a row of holes. A manifold
// extrusion needs the very same edge on both sides of such a seam.
fn conform(points: &[Point], tris: Vec<[u32; 3]>) -> Result<Vec<[u32; 3]>> {
    let mut boundary = std::collections::HashSet::new();
    for &[a, b, c] in &tris {
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if !boundary.remove(&(q, p)) {
                boundary.insert((p, q));
            }
        }
    }
    let mut incident = HashMap::<u32, Vec<u32>>::new();
    for &(p, q) in &boundary {
        incident.entry(p).or_default().push(q);
        incident.entry(q).or_default().push(p);
    }
    let mut stack = tris;
    let mut out = vec![];
    'triangle: while let Some([a, b, c]) = stack.pop() {
        if out.len() + stack.len() > points.len() * 5 {
            return Err("ambiguous triangulation");
        }
        for (i, j, k) in [(a, b, c), (b, c, a), (c, a, b)] {
            if !boundary.contains(&(i, j)) {
                continue;
            }
            let p = points[i as usize];
            let q = points[j as usize];
            for &m in incident[&i].iter().chain(&incident[&j]) {
                let r = points[m as usize];
                if (r - p).dot(r - q) < 0. && (q - p).perp_dot(r - p) == 0. {
                    stack.push([i, m, k]);
                    stack.push([m, j, k]);
                    boundary.insert((i, m));
                    boundary.insert((m, j));
                    continue 'triangle;
                }
            }
        }
        out.push([a, b, c]);
    }
    Ok(out)
}

fn faces(path: &Path, z: f32) -> Result<Mesh3d> {
    let mut buffers = VertexBuffers::<XY, u32>::new();
    let options = FillOptions::default().with_fill_rule(FillRule::EvenOdd);
    FillTessellator::new()
        .tessellate_path(
            path,
            &options,
            &mut BuffersBuilder::new(&mut buffers, |v: FillVertex| {
                let p = v.position();
                [p.x, p.y]
            }),
        )
        .map_err(|_| "could not triangulate the material region")?;
    let count = buffers.vertices.len() as u32;
    let mut pos = Vec::with_capacity(count as usize * 2);
    let mut normals = Vec::with_capacity(pos.capacity());
    for sign in [1., -1.] {
        for &[x, y] in &buffers.vertices {
            pos.push([x, y, z * sign]);
            normals.push([0., 0., sign]);
        }
    }
    let mut ix = Vec::with_capacity(2 * buffers.indices.len());
    let points: Vec<_> = buffers
        .vertices
        .iter()
        .map(|p| Point::from_array(p.map(f64::from)))
        .collect();
    let mut tris = vec![];
    for face in buffers.indices.chunks_exact(3) {
        let (a, mut b, mut c) = (face[0], face[1], face[2]);
        let [p, q, r] = [a, b, c].map(|i| points[i as usize]);
        let signed = (q - p).perp_dot(r - p);
        if signed == 0. {
            continue;
        }
        if signed < 0. {
            std::mem::swap(&mut b, &mut c)
        }
        tris.push([a, b, c]);
    }
    for [a, b, c] in conform(&points, tris)? {
        ix.extend([a, b, c, a + count, c + count, b + count]);
    }
    Mesh3d::new(pos, ix)?.with_normals(normals)
}

impl Plate {
    pub fn mesh(&self) -> Result<PlateMesh> {
        let center = self.low + self.size() * 0.5;
        let z = (self.thickness * 0.5) as f32;
        let mut path = Path::builder();
        let mut walls = Vec::new();
        for obj in std::iter::once(&self.outer).chain(&self.cuts) {
            let points = ring(&obj.shape, center, walls.is_empty())?;
            path.begin(point(points[0][0], points[0][1]));
            for &[x, y] in &points[1..] {
                path.line_to(point(x, y));
            }
            path.end(true);
            walls.push((obj.id.clone(), wall(&points, z)?));
        }
        let result = PlateMesh {
            center,
            faces: faces(&path.build(), z)?,
            walls,
            thickness: self.thickness,
        };
        let volume = result.checked_volume()?;
        if (volume - self.area * self.thickness).abs() > self.area * self.thickness * 0.01 {
            return Err("mesh volume differs from the profile");
        }
        Ok(result)
    }
}

impl PlateMesh {
    /// Weld coincident coordinates only for validation. The render mesh
    /// duplicates edge vertices to keep face and wall normals independent.
    pub fn checked_volume(&self) -> Result<f64> {
        let mut vertices = HashMap::new();
        let mut edges = HashMap::<(u32, u32), (u32, i32)>::new();
        let mut volume = 0.;
        for mesh in std::iter::once(&self.faces).chain(self.walls.iter().map(|w| &w.1)) {
            let mut ids = vec![];
            for p in mesh.positions() {
                let key = p.map(|v| if v == 0. { 0 } else { v.to_bits() });
                let next = vertices.len() as u32;
                ids.push(*vertices.entry(key).or_insert(next));
            }
            for tri in mesh.indices().chunks_exact(3) {
                let [a, b, c] = [tri[0], tri[1], tri[2]].map(|v| ids[v as usize]);
                for (u, v) in [(a, b), (b, c), (c, a)] {
                    let edge = edges.entry((u.min(v), u.max(v))).or_default();
                    edge.0 += 1;
                    edge.1 += if u < v { 1 } else { -1 };
                }
                let [p, q, r] = [tri[0], tri[1], tri[2]]
                    .map(|v| glam::DVec3::from_array(mesh.positions()[v as usize].map(f64::from)));
                volume += p.dot(q.cross(r)) / 6.;
            }
        }
        if edges.values().any(|&(count, net)| count != 2 || net != 0) {
            return Err("mesh is not a closed oriented solid");
        }
        if !volume.is_finite() || volume <= 0. {
            return Err("invalid mesh volume");
        }
        Ok(volume)
    }
}

impl PlateMesh {
    /// Binary STL. Keep XY centered to avoid precision loss on distant
    /// drawings. The bottom face is on the build plane at Z = 0.
    pub fn stl(&self) -> Vec<u8> {
        let mut bytes = vec![0; 80];
        let title = b"OP Studio | mm";
        bytes[..title.len()].copy_from_slice(title);
        let chunks = || std::iter::once(&self.faces).chain(self.walls.iter().map(|w| &w.1));
        let count = chunks()
            .map(|mesh| (mesh.indices().len() / 3) as u32)
            .sum::<u32>();
        bytes.extend(count.to_le_bytes());
        for mesh in chunks() {
            for face in mesh.indices().chunks_exact(3) {
                let [p, q, r] = [face[0], face[1], face[2]].map(|i| {
                    let [x, y, z] = mesh.positions()[i as usize];
                    glam::DVec3::new(x as f64, y as f64, if z < 0. { 0. } else { self.thickness })
                });
                let normal = (q - p).cross(r - p).normalize();
                for point in [normal, p, q, r] {
                    for coordinate in point.as_vec3().to_array() {
                        bytes.extend(coordinate.to_le_bytes())
                    }
                }
                bytes.extend(0u16.to_le_bytes());
            }
        }
        bytes
    }
}
