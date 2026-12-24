//! Painted surfaces: shared vertices with a color, a normal and ambient
//! visibility each. One part can carry a gradient, markings or a coat of
//! strands, where a triangle soup has one color and faceted normals.
//!
//! `vc1:` stream, little endian: vertex count and triangle count as u32, then
//! byte planes. Each value is stored as the difference from the previous one,
//! which is what lets neighbouring vertices compress.
use jian_widgets::scene3d::{Mesh3d, Vec3};
use serde::Deserialize;

pub(super) const PREFIX: &str = "vc1:";
const MAX: usize = 65_536;
const HEADER: usize = 8;
/// XYZ as i16, an octahedral normal, RGB, visibility and strand coat.
const VERTEX: usize = 13;
const TRIANGLE: usize = 6;
/// Decompressed size of the largest accepted stream.
pub(super) const LIMIT: usize = HEADER + MAX * (VERTEX + TRIANGLE);
/// Steps per half unit cube.
const HALF: f32 = 32_767.;

/// Author input. Coordinates and normals are in the part's unit cube.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Painted {
    vertices: Vec<[f32; 3]>,
    faces: Vec<[u32; 3]>,
    /// Display RGB, 0 to 255. Multiplies the part's color.
    colors: Vec<[u8; 3]>,
    /// Defaults to the average of the faces around each vertex.
    #[serde(default)]
    normals: Vec<[f32; 3]>,
    /// Ambient visibility from 0 to 1. Defaults to 1.
    #[serde(default)]
    visibility: Vec<f32>,
    /// Shade as a coat of strands instead of a two-sided sheet.
    #[serde(default)]
    strands: bool,
}

fn octahedral(n: Vec3) -> [i8; 2] {
    let n = n / (n.x.abs() + n.y.abs() + n.z.abs());
    let (mut x, mut y) = (n.x, n.y);
    if n.z < 0. {
        (x, y) = ((1. - y.abs()).copysign(x), (1. - x.abs()).copysign(y));
    }
    [x, y].map(|v| (v * 127.).round() as i8)
}
fn direction([x, y]: [i8; 2]) -> [f32; 3] {
    let (x, y) = (f32::from(x) / 127., f32::from(y) / 127.);
    let z = 1. - x.abs() - y.abs();
    let fold = (-z).max(0.);
    Vec3::new(x - fold.copysign(x), y - fold.copysign(y), z)
        .try_normalize()
        .unwrap_or(Vec3::Z)
        .to_array()
}

impl Painted {
    pub(super) fn encode(self) -> Result<Vec<u8>, &'static str> {
        let n = self.vertices.len();
        if n == 0 || n > MAX || self.faces.is_empty() || self.faces.len() > MAX {
            return Err("a painted surface needs 1 to 65536 vertices and faces");
        }
        if self.colors.len() != n
            || ![0, n].contains(&self.normals.len())
            || ![0, n].contains(&self.visibility.len())
        {
            return Err("expected one color, normal and visibility per vertex");
        }
        if self.faces.iter().flatten().any(|&i| i as usize >= n) {
            return Err("painted face refers to a missing vertex");
        }
        if self
            .vertices
            .iter()
            .flatten()
            .any(|v| v.is_nan() || v.abs() > 0.501)
        {
            return Err("surface coordinates must lie inside a centered unit cube");
        }
        if self.visibility.iter().any(|v| !(0.0..=1.).contains(v)) {
            return Err("vertex visibility must lie in 0..1");
        }
        let mut normals: Vec<Vec3> = self.normals.iter().map(|&n| n.into()).collect();
        if normals.is_empty() {
            normals = vec![Vec3::ZERO; n];
            for face in &self.faces {
                let [a, b, c] = face.map(|i| Vec3::from(self.vertices[i as usize]));
                for &i in face {
                    normals[i as usize] += (b - a).cross(c - a);
                }
            }
        }
        let normals: Vec<_> = normals
            .into_iter()
            .map(|n| octahedral(n.try_normalize().unwrap_or(Vec3::Z)))
            .collect();
        let mut out = Vec::with_capacity(HEADER + n * VERTEX + self.faces.len() * TRIANGLE);
        out.extend((n as u32).to_le_bytes());
        out.extend((self.faces.len() as u32).to_le_bytes());
        for axis in 0..3 {
            let steps = self.vertices.iter().map(|v| v[axis].clamp(-0.5, 0.5) * 2.);
            put_words(&mut out, steps.map(|v| (v * HALF).round() as i16 as u16));
        }
        for axis in 0..2 {
            put_bytes(&mut out, normals.iter().map(|n| n[axis] as u8));
        }
        for channel in 0..3 {
            put_bytes(&mut out, self.colors.iter().map(|c| c[channel]));
        }
        let shade = |i| {
            self.visibility
                .get(i)
                .map_or(255, |v: &f32| (v * 255.).round() as u8)
        };
        put_bytes(&mut out, (0..n).map(shade));
        put_bytes(&mut out, (0..n).map(|_| u8::from(self.strands) * 255));
        put_words(&mut out, self.faces.iter().map(|f| f[0] as u16));
        for corner in 1..3 {
            let offset = |f: &[u32; 3]| f[corner].wrapping_sub(f[0]) as u16;
            put_words(&mut out, self.faces.iter().map(offset));
        }
        Ok(out)
    }
}

fn put_bytes(out: &mut Vec<u8>, values: impl Iterator<Item = u8>) {
    let mut last = 0u8;
    out.extend(values.map(|v| v.wrapping_sub(std::mem::replace(&mut last, v))));
}
fn put_words(out: &mut Vec<u8>, values: impl Iterator<Item = u16>) {
    let mut last = 0u16;
    let steps: Vec<_> = values
        .map(|v| {
            v.wrapping_sub(std::mem::replace(&mut last, v))
                .to_le_bytes()
        })
        .collect();
    out.extend(steps.iter().map(|b| b[0]));
    out.extend(steps.iter().map(|b| b[1]));
}

/// Reads planes in order. The caller has checked the total length.
struct Planes<'a>(&'a [u8]);
impl Planes<'_> {
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        let (plane, rest) = self.0.split_at(n);
        self.0 = rest;
        let mut sum = 0u8;
        let add = |d: &u8| {
            sum = sum.wrapping_add(*d);
            sum
        };
        plane.iter().map(add).collect()
    }
    fn words(&mut self, n: usize) -> Vec<u16> {
        let (low, rest) = self.0.split_at(n);
        let (high, rest) = rest.split_at(n);
        self.0 = rest;
        let mut sum = 0u16;
        let add = |(&a, &b)| {
            sum = sum.wrapping_add(u16::from_le_bytes([a, b]));
            sum
        };
        low.iter().zip(high).map(add).collect()
    }
}

pub(super) fn decode(bytes: &[u8]) -> Result<Mesh3d, &'static str> {
    const BAD: &str = "incomplete painted surface";
    let count = |at: usize| {
        let raw = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_le_bytes(raw) as usize)
    };
    let (n, faces) = count(0).zip(count(4)).ok_or(BAD)?;
    if n == 0 || n > MAX || faces == 0 || faces > MAX {
        return Err("a painted surface needs 1 to 65536 vertices and faces");
    }
    if bytes.len() != HEADER + n * VERTEX + faces * TRIANGLE {
        return Err(BAD);
    }
    let mut planes = Planes(&bytes[HEADER..]);
    let [x, y, z] = std::array::from_fn(|_| planes.words(n));
    let [u, v, r, g, b, shade, strand] = std::array::from_fn(|_| planes.bytes(n));
    let [first, second, third] = std::array::from_fn(|_| planes.words(faces));
    let axis = |v: u16| (f32::from(v as i16) / (2. * HALF)).max(-0.5);
    let indices: Vec<u32> = (0..faces)
        .flat_map(|i| {
            let a = first[i];
            [a, a.wrapping_add(second[i]), a.wrapping_add(third[i])].map(u32::from)
        })
        .collect();
    let ribbons = strand.iter().all(|v| *v != 0) && paired_ribbons(n, &indices);
    let mesh = Mesh3d::new(
        (0..n)
            .map(|i| [axis(x[i]), axis(y[i]), axis(z[i])])
            .collect(),
        indices,
    )?
    .with_normals(
        (0..n)
            .map(|i| direction([u[i] as i8, v[i] as i8]))
            .collect(),
    )?
    .with_occlusion(shade.into_iter().map(|v| f32::from(v) / 255.).collect())?
    .with_colors((0..n).map(|i| [r[i], g[i], b[i], strand[i]]).collect())?;
    if ribbons {
        // The U derivative runs along the ribbon. The two vertices at
        // each station have distinct V, even when scattered in 3D.
        mesh.with_uvs((0..n).map(|i| [(i / 2) as f32, (i % 2) as f32]).collect())
    } else {
        Ok(mesh)
    }
}

// Only infer a tangent on an unambiguous paired strip. Do not invent
// UVs for sculpted fur shells or arbitrary painted triangle soups.
fn paired_ribbons(n: usize, indices: &[u32]) -> bool {
    n.is_multiple_of(2)
        && !indices.is_empty()
        && indices.len().is_multiple_of(6)
        && indices.chunks_exact(6).all(|pair| {
            let start = *pair.iter().min().unwrap();
            if !start.is_multiple_of(2) || start as usize + 3 >= n {
                return false;
            }
            let mut a = [pair[0], pair[1], pair[2]];
            let mut b = [pair[3], pair[4], pair[5]];
            a.sort_unstable();
            b.sort_unstable();
            let l = [start, start + 1, start + 2];
            let r = [start + 1, start + 2, start + 3];
            (a == l && b == r) || (a == r && b == l)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model3d::Model3d;
    use serde_json::json;

    #[test]
    fn painted_strand_tangents_require_valid_pairing() {
        let ribbon = [1, 2, 0, 3, 2, 1];
        assert!(paired_ribbons(4, &ribbon));
        assert!(!paired_ribbons(3, &ribbon));
        assert!(!paired_ribbons(4, &[0, 1, 2, 0, 1, 2]));
        assert!(!paired_ribbons(4, &[0, 1, 2]));
        for strands in [false, true] {
            let layer: crate::model_surface::Surface = serde_json::from_value(json!({
                "vertices":[[-0.5,-0.5,0.],[-0.5,0.5,0.],[0.5,-0.5,0.],[0.5,0.5,0.]],
                "faces":[[1,2,0],[3,2,1]],
                "colors":vec![[25,23,20];4],
                "strands":strands
            }))
            .unwrap();
            assert_eq!(layer.mesh.has_strands(), strands);
            assert_eq!(layer.mesh.uvs().is_some(), strands);
            if strands {
                assert_eq!(
                    layer.mesh.uvs().unwrap(),
                    &[[0., 0.], [0., 1.], [1., 0.], [1., 1.]]
                )
            }
        }
    }
    fn leaf() -> serde_json::Value {
        json!({"parts":[{"id":"leaf","kind":"box","smooth":60,"surface":{
            "vertices":[[-0.5,-0.5,0.],[0.5,-0.5,0.1],[0.,0.5,-0.25]],
            "faces":[[0,1,2],[2,1,0]],
            "colors":[[255,0,12],[8,200,9],[250,251,252]],
            "normals":[[0.,0.,-1.],[0.3,-0.4,-0.8],[1.,0.,0.]],
            "visibility":[1.,0.5,0.],
            "strands":true}}]})
    }

    #[test]
    fn painted_vertices_survive_saving_and_reopening() {
        let model = Model3d::parse(&leaf().to_string()).unwrap();
        let text = model.encode().unwrap();
        let again = Model3d::parse(text.strip_prefix(crate::model3d::PREFIX).unwrap()).unwrap();
        assert_eq!(again, model);
        let mesh = &again.parts[0].surface.as_ref().unwrap().mesh;
        assert_eq!(mesh.indices(), [0, 1, 2, 2, 1, 0]);
        assert_eq!(
            mesh.colors().unwrap(),
            [[255, 0, 12, 255], [8, 200, 9, 255], [250, 251, 252, 255]]
        );
        for (got, want) in mesh
            .positions()
            .iter()
            .flatten()
            .zip([-0.5, -0.5, 0., 0.5, -0.5, 0.1, 0., 0.5, -0.25])
        {
            assert!((got - want).abs() < 2e-5);
        }
        for (got, want) in mesh.normals().unwrap().iter().zip([
            Vec3::NEG_Z,
            Vec3::new(0.3, -0.4, -0.8).normalize(),
            Vec3::X,
        ]) {
            assert!(Vec3::from(*got).dot(want) > 0.9995, "{got:?} {want}");
        }
        assert_eq!(mesh.occlusion().unwrap()[2], 0.);
    }

    #[test]
    fn omitted_normals_follow_the_faces() {
        let mut raw = leaf();
        let surface = raw["parts"][0]["surface"].as_object_mut().unwrap();
        surface.remove("normals");
        surface.insert(
            "vertices".into(),
            json!([[0, 0, 0], [0.4, 0, 0], [0, 0.4, 0]]),
        );
        surface.insert("faces".into(), json!([[0, 1, 2]]));
        let model = Model3d::parse(&raw.to_string()).unwrap();
        let mesh = &model.parts[0].surface.as_ref().unwrap().mesh;
        assert!(mesh.normals().unwrap().iter().all(|n| n[2] > 0.999));
    }

    #[test]
    fn malformed_painted_surfaces_are_rejected() {
        for (field, value) in [
            ("faces", json!([[0, 1, 3]])),
            ("faces", json!([])),
            ("colors", json!([[1, 2, 3]])),
            ("visibility", json!([1, 2, 0])),
            ("normals", json!([[0, 0, 1]])),
            ("vertices", json!([[0, 0, 0], [0.7, 0, 0], [0, 0.4, 0]])),
        ] {
            let mut raw = leaf();
            raw["parts"][0]["surface"][field] = value;
            assert!(Model3d::parse(&raw.to_string()).is_err(), "{field}");
        }
        assert!(decode(&[]).is_err());
        let mut truncated = vec![0; HEADER + VERTEX + TRIANGLE - 1];
        truncated[0] = 1;
        truncated[4] = 1;
        assert!(decode(&truncated).is_err());
        truncated.push(0);
        assert!(decode(&truncated).is_ok());
        truncated[HEADER + VERTEX] = 1; // index 1 of a single vertex
        assert!(decode(&truncated).is_err());
    }
}
