//! Periodic procedural maps shared by the real-time renderer and GLB writer.
//! Detail stays in object space. Material edits do not rebuild the base surface.
use jian_widgets::scene3d::{Finish3d, Mesh3d, Texture3d, Vec3};
use op_editor_core::model3d::{Finish, Part, Solid};
use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    sync::OnceLock,
};

const N: usize = 256;
fn hash(x: i32, y: i32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x8da6b343) ^ (y as u32).wrapping_mul(0xd8163841);
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    ((n ^ (n >> 16)) as f32) / (u32::MAX as f32) - 0.5
}
fn noise(x: f32, y: f32, n: i32, m: i32) -> f32 {
    let (x, y) = (x * n as f32, y * m as f32);
    let ease = |t: f32| t * t * (3. - 2. * t);
    let (dx, dy) = (ease(x - x.floor()), ease(y - y.floor()));
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let row = |j: i32| {
        hash(i.rem_euclid(n), j.rem_euclid(m)) * (1. - dx)
            + hash((i + 1).rem_euclid(n), j.rem_euclid(m)) * dx
    };
    row(j) * (1. - dy) + row(j + 1) * dy
}
fn pattern(f: Finish, x: f32, y: f32) -> (f32, f32) {
    let n = |a, b| noise(x, y, a, b);
    let stones = n(5, 5) * 0.32 + n(11, 11) * 0.29 + n(28, 28) * 0.26 + n(74, 74) * 0.21;
    let grit = n(167, 167);
    let pores = (grit - 0.29).max(0.);
    match f {
        Finish::Stone => {
            let vein = (n(6, 6) + 0.43 * n(12, 12) + 0.12 * n(55, 55)).abs();
            let crack = (1. - vein * 36.).max(0.) * 0.37;
            let h = stones * 0.72 + grit * 0.36 - pores * 1.75 - crack;
            (0.82 + 0.58 * h, h)
        }
        Finish::Gold => {
            let h = 0.27 * stones + n(9, 165) * 0.15 + grit * 0.08;
            let tarnish = (n(7, 7) + n(37, 37) * 0.48 - 0.23).max(0.);
            (0.96 + h * 0.64 - tarnish * 0.52, h - tarnish * 0.5)
        }
        Finish::Iron => {
            let pits = (stones + grit * 0.3 - 0.17).max(0.);
            (
                0.82 + 0.45 * stones + 0.1 * grit - pits,
                0.42 * stones + grit * 0.19 - pits,
            )
        }
        Finish::Timber => {
            let u = x + 0.09 * n(3, 2) + 0.021 * n(7, 3);
            let grain = (u * std::f32::consts::TAU * 17.).sin();
            let h = 0.35 * noise(u, y, 110, 4) + 0.16 * grain + 0.17 * grit + 0.32 * n(19, 4);
            (0.85 + h * 0.55, h)
        }
        Finish::Glaze => (
            0.91 + stones * 0.4 + grit * 0.05,
            stones * 0.35 + grit * 0.035,
        ),
        Finish::Snow => (
            0.977 + grit * 0.068 + stones * 0.092,
            stones * 0.4 + grit * 0.27,
        ),
        Finish::Silk => {
            let weave =
                (x * std::f32::consts::TAU * 91.).sin() * (y * std::f32::consts::TAU * 91.).sin();
            (
                0.93 + weave * 0.062 + stones * 0.2,
                weave * 0.14 + stones * 0.22,
            )
        }
        Finish::Fur => {
            let h = n(103, 6) * 0.46 + n(186, 12) * 0.35 + grit * 0.12;
            (0.92 + h * 0.32, h)
        }
        Finish::Satin => {
            let bias = (std::f32::consts::TAU * (x * 3. + y + 0.18 * n(4, 3))).sin();
            (
                0.95 + 0.047 * bias + 0.06 * grit,
                bias * 0.21 + n(5, 155) * 0.19,
            )
        }
        Finish::Lace => {
            let (u, v) = (x - 0.5, y - 0.5);
            let rosette =
                ((u.hypot(v) - 0.266 - 0.092 * (u.atan2(v) * 6.).cos()).abs() * 31.).min(1.);
            let thread =
                (x * std::f32::consts::TAU * 16.).cos() * (y * std::f32::consts::TAU * 16.).cos();
            let h = 1. - rosette + thread * 0.12;
            (0.74 + h * 0.26, h)
        }
        Finish::Plain | Finish::Pearl => (1., 0.),
    }
}
fn maps(f: Finish) -> (Texture3d, Texture3d) {
    static MAPS: [OnceLock<(Texture3d, Texture3d)>; Finish::ALL.len()] =
        [const { OnceLock::new() }; Finish::ALL.len()];
    MAPS[f as usize]
        .get_or_init(|| {
            let mut rgb = Vec::with_capacity(N * N * 4);
            let mut height = Vec::with_capacity(N * N);
            let byte = |v: f32| (v * 255.).round().clamp(0., 255.) as u8;
            for j in 0..N {
                for i in 0..N {
                    let (value, h) = pattern(f, i as f32 / N as f32, j as f32 / N as f32);
                    let v = byte(value);
                    rgb.extend([v, v, v, 255]);
                    height.push(h);
                }
            }
            let mut detail = Vec::with_capacity(N * N * 4);
            let h = |i: usize, j: usize| height[(j % N) * N + i % N];
            for j in 0..N {
                for i in 0..N {
                    let dir = Vec3::new(
                        h(i + N - 1, j) - h(i + 1, j),
                        h(i, j + N - 1) - h(i, j + 1),
                        0.85,
                    )
                    .normalize();
                    detail.extend((dir * 0.5 + Vec3::splat(0.5)).to_array().map(byte));
                    detail.push(255);
                }
            }
            (
                Texture3d::from_rgba8(N as u32, N as u32, rgb).unwrap(),
                Texture3d::from_rgba8(N as u32, N as u32, detail).unwrap(),
            )
        })
        .clone()
}

// A diagonal, periodically repeating two-thread weave. The opening area
// (rather than the thread thickness) is the quantity the inspector edits.
// Cache a small bounded number of masks across animation frames.
fn openwork_map(finish: Finish, fraction: f32) -> Texture3d {
    type Masks = VecDeque<((Finish, u32), Texture3d)>;
    thread_local! { static MASKS: RefCell<Masks> = const {RefCell::new(VecDeque::new())}; }
    let key = (finish, fraction.to_bits());
    MASKS.with(|store| {
        let mut masks = store.borrow_mut();
        if let Some((_, map)) = masks.iter().find(|e| e.0 == key) {
            return map.clone();
        }
        let mut bytes = if finish == Finish::Plain {
            vec![255; N * N * 4]
        } else {
            maps(finish).0.pixels().to_vec()
        };
        let gap = 0.5 * fraction.sqrt();
        // Supersample one cell, then repeat it. Sub-texel coverage lets a
        // one-percent adjustment affect the rendered density of the fabric.
        const CELL: usize = N / 8;
        let mut cell = [0u8; CELL * CELL];
        let dist = |v: f32| (v - v.floor() - 0.5).abs();
        for (i, a) in cell.iter_mut().enumerate() {
            let mut covered = 0u32;
            for y in 0..8 {
                for x in 0..8 {
                    let u = ((i % CELL) as f32 + (x as f32 + 0.5) / 8.) / CELL as f32;
                    let v = ((i / CELL) as f32 + (y as f32 + 0.5) / 8.) / CELL as f32;
                    covered += u32::from(fraction < 1. && dist(u + v).max(dist(u - v)) >= gap);
                }
            }
            *a = ((covered * 255 + 32) / 64) as u8;
        }
        for (i, texel) in bytes.chunks_exact_mut(4).enumerate() {
            texel[3] = cell[(i / N % CELL) * CELL + i % CELL];
        }
        let mut map = Texture3d::from_rgba8(N as u32, N as u32, bytes).unwrap();
        map.cutoff = 0.5;
        if masks.len() >= 16 {
            masks.pop_front();
        }
        masks.push_back((key, map.clone()));
        map
    })
}

// A hard crease remains sharp. Position buckets join duplicate corners from
// adjacent faces without welding the independent parts of the stage.
fn smooth_normals(mesh: &Mesh3d, size: Vec3, degrees: f32) -> Vec<[f32; 3]> {
    let keys = mesh
        .positions()
        .iter()
        .map(|&p| p.map(|v| (v * 100000.).round() as i32))
        .collect::<Vec<_>>();
    let mut buckets = HashMap::<[i32; 3], Vec<Vec3>>::new();
    let normals = mesh.normals().unwrap();
    for (&k, &n) in keys.iter().zip(normals) {
        let n = (Vec3::from(n) / size).normalize_or_zero();
        let bucket = buckets.entry(k).or_default();
        if bucket.len() < 48 && !bucket.iter().any(|a| a.dot(n) > 0.99998) {
            bucket.push(n);
        }
    }
    let threshold = degrees.to_radians().cos();
    keys.iter()
        .zip(normals)
        .map(|(k, &n)| {
            let world = (Vec3::from(n) / size).normalize_or_zero();
            let sum: Vec3 = buckets[k]
                .iter()
                .copied()
                .filter(|v| world.dot(*v) >= threshold)
                .sum();
            (sum * size).try_normalize().unwrap_or(n.into()).to_array()
        })
        .collect()
}

// A dominant-axis projection changes tangent abruptly on rounded surfaces.
// Grid primitives have a duplicate seam on the back. Lay out their U by
// longitude and V by the physical arc of the meridian, including the bevels.
fn rotational_uv(mesh: &Mesh3d, p: &Part) -> Vec<[f32; 2]> {
    use super::model3d::MERIDIANS;
    let size = Vec3::from(p.size);
    let rings = mesh
        .positions()
        .chunks_exact(MERIDIANS + 1)
        .collect::<Vec<_>>();
    let circum = std::f32::consts::PI * (size.x + size.z) * 0.5;
    let repeats = (circum / p.tile_size).round().max(1.);
    let mut arc = vec![0.];
    for pair in rings.windows(2) {
        let step = (Vec3::from(pair[1][0]) - Vec3::from(pair[0][0])) * size;
        arc.push(arc.last().unwrap() + step.length());
    }
    let length = arc.last().copied().unwrap().max(1e-6);
    let vertical = if p.kind == Solid::Torus {
        (length / p.tile_size).round().max(1.) / length
    } else {
        1. / p.tile_size
    };
    let mut coords = Vec::with_capacity(mesh.positions().len());
    for distance in arc {
        for i in 0..=MERIDIANS {
            coords.push([
                i as f32 / MERIDIANS as f32 * repeats,
                (length - distance) * vertical,
            ]);
        }
    }
    coords
}

fn project_uv(mesh: &Mesh3d, size: Vec3, repeat: f32) -> Vec<[f32; 2]> {
    let mut uv = vec![[0.; 2]; mesh.positions().len()];
    for tri in mesh.indices().chunks_exact(3) {
        let ids = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        let pts = ids.map(|i| Vec3::from(mesh.positions()[i]) * size / repeat);
        let normal = (pts[1] - pts[0]).cross(pts[2] - pts[0]).abs();
        for (i, v) in ids.into_iter().zip(pts) {
            uv[i] = if normal.y > normal.x.max(normal.z) {
                [v.x, v.z]
            } else if normal.x > normal.z {
                [v.z, -v.y]
            } else {
                [v.x, -v.y]
            };
        }
    }
    uv
}

// Deduplicate corners *after* box projection and crease splitting. Normals,
// per-face UV seams and visibility discontinuities remain independent.
fn weld(source: &Mesh3d) -> Mesh3d {
    let mut vertices = Vec::new();
    let mut normals = Vec::new();
    let mut tex = Vec::new();
    let mut light = Vec::new();
    let mut indices = Vec::with_capacity(source.indices().len());
    let mut ids = HashMap::new();
    let mut normal_bins = Vec::new();
    let mut light_sum = Vec::new();
    for &old in source.indices() {
        let i = old as usize;
        let pos = source.positions()[i];
        let n = Vec3::from(source.normals().unwrap()[i]);
        let uv = source.uvs().map(|u| u[i]).unwrap_or_default();
        let ao = source.occlusion().map_or(1., |a| a[i]);
        let key = (
            pos.map(f32::to_bits),
            n.to_array().map(|x| (x * 10000.).round() as i32),
            uv.map(f32::to_bits),
            (ao * 12.).round() as u8,
        );
        let idx = *ids.entry(key).or_insert_with(|| {
            let next = vertices.len();
            vertices.push(pos);
            tex.push(uv);
            normal_bins.push(Vec3::ZERO);
            light_sum.push((0., 0.));
            next
        });
        normal_bins[idx] += n;
        light_sum[idx].0 += ao;
        light_sum[idx].1 += 1.;
        indices.push(idx as u32);
    }
    for (v, (total, count)) in normal_bins.into_iter().zip(light_sum) {
        normals.push(v.normalize_or_zero().to_array());
        light.push((total / count).clamp(0., 1.));
    }
    let mut m = Mesh3d::new(vertices, indices)
        .unwrap()
        .with_normals(normals)
        .unwrap();
    if source.uvs().is_some() {
        m = m.with_uvs(tex).unwrap();
    }
    if source.occlusion().is_some() {
        m = m.with_occlusion(light).unwrap();
    }
    m
}

#[derive(PartialEq)]
struct Key {
    source: usize,
    size: [f32; 3],
    tile: f32,
    smooth: f32,
    textured: bool,
    fur_length: f32,
}
struct Cached {
    key: Key,
    source: Mesh3d,
    result: Mesh3d,
}
thread_local! {static CACHE:RefCell<VecDeque<Cached>>=const{RefCell::new(VecDeque::new())};}
fn prepared(p: &Part, base: Mesh3d) -> Mesh3d {
    let textured =
        p.anisotropy > 0. || !matches!(p.finish, Finish::Plain | Finish::Pearl) || p.openwork > 0.;
    // A painted surface has shared vertices with normals of its own.
    let authored = base.colors().is_some();
    if !textured && (p.smooth == 0. || authored) {
        return base;
    }
    let key = Key {
        source: base.positions().as_ptr() as usize,
        size: p.size,
        tile: p.tile_size,
        smooth: p.smooth,
        textured,
        fur_length: if p.finish == Finish::Fur { p.bump } else { 0. },
    };
    CACHE.with(|cache| {
        let mut queue = cache.borrow_mut();
        if let Some(hit) = queue.iter().find(|r| r.key == key) {
            return hit.result.clone();
        }
        let mut mesh = base.clone();
        if textured {
            let uv = if let Some(uv) = mesh.uvs().filter(|_| p.surface.is_some()) {
                uv.iter()
                    .map(|pair| pair.map(|v| v / p.tile_size))
                    .collect()
            } else if p.surface.is_none() && p.kind != Solid::Box {
                rotational_uv(&mesh, p)
            } else {
                project_uv(&mesh, p.size.into(), p.tile_size)
            };
            mesh = mesh.with_uvs(uv).unwrap();
        }
        if p.smooth > 0. && p.surface.is_some() && !authored {
            let normals = smooth_normals(&mesh, p.size.into(), p.smooth);
            mesh = mesh.with_normals(normals).unwrap();
        }
        if !authored {
            mesh = weld(&mesh);
        }
        if key.fur_length > 0. {
            let span = Vec3::from(p.size).min_element();
            let count = ((span / p.tile_size).powi(2) * 160.).clamp(1200., 16000.) as usize;
            let coat = jian_widgets::scene3d::FiberCoat {
                count,
                length: span * 0.075 * key.fur_length,
                width: span * 0.0025,
                scale: p.size,
                ..Default::default()
            };
            if let Ok(grown) = mesh.with_fibers(coat) {
                mesh = grown;
            }
        }
        let mut total = base.positions().len()
            + queue
                .iter()
                .map(|r| r.source.positions().len())
                .sum::<usize>();
        while total > 4_000_000 || queue.len() >= 300 {
            if let Some(old) = queue.pop_front() {
                total -= old.source.positions().len();
            } else {
                break;
            }
        }
        queue.push_back(Cached {
            key,
            source: base,
            result: mesh.clone(),
        });
        mesh
    })
}
pub(super) fn material_mesh(p: &Part) -> Mesh3d {
    let base = p
        .surface
        .as_ref()
        .map_or_else(|| super::model3d::mesh(p.kind), |s| s.mesh.clone());
    let mut mesh = prepared(p, base);
    let normal_map = if matches!(p.finish, Finish::Plain | Finish::Pearl) {
        None
    } else {
        let (albedo, normal) = maps(p.finish);
        mesh = mesh.with_texture(albedo).unwrap();
        Some(normal)
    };
    if p.openwork > 0. {
        mesh = mesh
            .with_texture(openwork_map(p.finish, p.openwork))
            .unwrap();
    }
    mesh.with_reflectance(jian_widgets::scene3d::Reflectance3d {
        specular: p.specular,
        clearcoat: p.clearcoat,
        coat_roughness: p.coat_roughness,
        sheen: p.sheen,
        sheen_roughness: p.sheen_roughness,
        anisotropy: p.anisotropy,
    })
    .expect("validated material")
    .with_finish(Finish3d {
        opacity: p.opacity,
        metallic: p.metallic,
        roughness: p.roughness,
        emission: p.emission,
        normal_scale: p.bump,
        normal_map,
    })
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model3d_curved_materials_have_continuous_uv_and_an_integer_seam() {
        for kind in [
            Solid::Sphere,
            Solid::Cylinder,
            Solid::Torus,
            Solid::Capsule,
            Solid::Cone,
        ] {
            let mut p = Part::new("study".into(), kind);
            p.apply_finish(Finish::Satin);
            let m = material_mesh(&p);
            let uv = m.uvs().unwrap();
            let n = super::super::model3d::MERIDIANS;
            let repeats = (std::f32::consts::PI * p.size[0] / p.tile_size).round();
            for tri in m.indices().chunks_exact(3) {
                let a = uv[tri[0] as usize];
                for &idx in tri {
                    assert!((uv[idx as usize][0] - a[0]).abs() <= repeats / n as f32 + 1e-4);
                }
            }
        }
    }

    #[test]
    fn model3d_fiber_cache_tracks_length_and_keeps_other_finishes_clean() {
        let mut scene = op_editor_core::model3d::Model3d::default();
        let p = &mut scene.parts[0];
        p.finish = Finish::Satin;
        let base = material_mesh(p);
        p.finish = Finish::Fur;
        let fine = material_mesh(p);
        assert!(fine.indices().len() > base.indices().len());
        assert_eq!(
            fine.positions().as_ptr(),
            material_mesh(p).positions().as_ptr()
        );
        p.bump = 2.;
        assert_ne!(fine.positions(), material_mesh(p).positions());
        p.finish = Finish::Lace;
        assert_eq!(base.positions(), material_mesh(p).positions());
        p.finish = Finish::Pearl;
        assert_eq!(material_mesh(p).indices().len(), base.indices().len());
    }
    #[test]
    fn model3d_mask_has_controllable_open_area() {
        for ratio in [0.15_f32, 0.50, 0.86, 1.0] {
            let mask = openwork_map(Finish::Plain, ratio);
            let cut = mask
                .pixels()
                .chunks_exact(4)
                .map(|px| 1. - f32::from(px[3]) / 255.)
                .sum::<f32>();
            assert!((cut / (N * N) as f32 - ratio).abs() < 0.009);
            assert_eq!(mask.cutoff, 0.5);
        }
    }
}
