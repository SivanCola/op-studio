//! Native stroke sweeps and sculpted relief patches. Coordinates live in
//! part-local space. The saved recipe retains paths rather than a raster decal.
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Serialize, Deserialize, Debug, Default)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Sculpt {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub loft: Vec<[f32; 5]>,
    pub sweeps: Vec<Vec<[f32; 4]>>,
    pub sides: Option<usize>,
    pub relief: Vec<Panel>,
    pub depth: Option<f32>,
    pub thickness: Option<f32>,
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Panel {
    origin: [f32; 3],
    u: [f32; 3],
    v: [f32; 3],
    offset: [f32; 3],
    grid: [usize; 2],
    lines: Vec<Vec<[f32; 3]>>,
}
#[derive(Default)]
struct Triangles(Vec<u8>);
impl Triangles {
    fn face(&mut self, points: [Vec3; 3], visibility: [u8; 3]) -> Result<(), &'static str> {
        if self.0.len() >= 65536 * 39 {
            return Err("sculpt exceeds the per-part triangle limit");
        }
        self.0.extend(
            points
                .into_iter()
                .flat_map(|v| v.to_array())
                .flat_map(f32::to_le_bytes),
        );
        self.0.extend(visibility);
        Ok(())
    }
    // Front and side landmarks become closed horizontal rings. Interpolate
    // the four silhouette edges independently with monotone cubic Hermite
    // slopes, avoiding overshoot at a shoulder or a narrow neck.
    fn loft(&mut self, rows: &[[f32; 5]], sides: usize, scale: f32) -> Result<(), &'static str> {
        if !(2..=128).contains(&rows.len()) || rows.windows(2).any(|p| p[1][0] - p[0][0] < 1e-5) {
            return Err("loft needs 2..128 rows in strictly increasing Y order");
        }
        let mut edges = Vec::with_capacity(rows.len());
        for &[y, x, z, rx, rz] in rows {
            let (w, d) = (rx * scale, rz * scale);
            if !(y.abs() <= 0.5 && w > 0. && d > 0. && x.abs() + w <= 0.5 && z.abs() + d <= 0.5) {
                return Err("loft rows need positive radii inside the centered unit cube");
            }
            edges.push([x - w, x + w, z - d, z + d]);
        }
        let slope = |k: usize, col: usize| {
            let secant =
                |i: usize| (edges[i + 1][col] - edges[i][col]) / (rows[i + 1][0] - rows[i][0]);
            if k == 0 {
                return secant(0);
            }
            if k + 1 == rows.len() {
                return secant(k - 1);
            }
            let (a, b) = (secant(k - 1), secant(k));
            if a * b <= 0. {
                0.
            } else {
                2. * a * b / (a + b)
            }
        };
        let ring = |y: f32, [lx, hx, lz, hz]: [f32; 4]| {
            (0..sides)
                .map(|i| {
                    let (sn, cs) = (TAU * i as f32 / sides as f32).sin_cos();
                    Vec3::new(
                        (lx + hx + cs * (hx - lx)) * 0.5,
                        y,
                        (lz + hz + sn * (hz - lz)) * 0.5,
                    )
                })
                .collect::<Vec<_>>()
        };
        let mut low = ring(rows[0][0], edges[0]);
        let center = |r: [f32; 5]| Vec3::new(r[1], r[0], r[2]);
        for j in 0..sides {
            self.face([center(rows[0]), low[j], low[(j + 1) % sides]], [255; 3])?;
        }
        for k in 0..rows.len() - 1 {
            let height = rows[k + 1][0] - rows[k][0];
            for step in 1..=4 {
                let t = step as f32 / 4.;
                let s = t * t * (3. - 2. * t);
                let cross: [f32; 4] = std::array::from_fn(|c| {
                    edges[k][c] * (1. - s)
                        + edges[k + 1][c] * s
                        + height * t * (1. - t) * ((1. - t) * slope(k, c) - t * slope(k + 1, c))
                });
                if cross[0] >= cross[1] || cross[2] >= cross[3] {
                    return Err("loft section crossed itself, add an intermediate row");
                }
                let high = ring(rows[k][0] + height * t, cross);
                for j in 0..sides {
                    let next = (j + 1) % sides;
                    self.face([low[j], high[j], low[next]], [255; 3])?;
                    self.face([low[next], high[j], high[next]], [255; 3])?;
                }
                low = high;
            }
        }
        for j in 0..sides {
            self.face(
                [center(rows[rows.len() - 1]), low[(j + 1) % sides], low[j]],
                [255; 3],
            )?;
        }
        Ok(())
    }
    fn sweep(&mut self, path: &[[f32; 4]], n: usize) -> Result<(), &'static str> {
        if path.len() < 2
            || path.len() > 2048
            || path.iter().any(|p| !(0.000001..=0.5).contains(&p[3]))
        {
            return Err("a sweep needs 2..2048 points with positive radii");
        }
        let center = |i: usize| Vec3::from_slice(&path[i]);
        let mut prev = Vec::new();
        let mut frame: Option<Vec3> = None;
        for i in 0..path.len() {
            let p = center(i);
            let tangent = (center((i + 1).min(path.len() - 1)) - center(i.saturating_sub(1)))
                .try_normalize()
                .ok_or("degenerate sweep tangent")?;
            // Transport the cross section to avoid flips near axis poles.
            let a = frame
                .and_then(|v| (v - tangent * v.dot(tangent)).try_normalize())
                .unwrap_or_else(|| tangent.any_orthonormal_vector());
            let b = tangent.cross(a);
            frame = Some(a);
            let row: Vec<_> = (0..n)
                .map(|j| {
                    let (s, c) = (TAU * j as f32 / n as f32).sin_cos();
                    p + (a * c + b * s) * path[i][3]
                })
                .collect();
            for j in 0..n {
                let k = (j + 1) % n;
                if i == 0 {
                    self.face([p, row[k], row[j]], [214; 3])?;
                } else {
                    self.face([prev[j], prev[k], row[k]], [244; 3])?;
                    self.face([prev[j], row[k], row[j]], [244; 3])?;
                }
                if i + 1 == path.len() {
                    self.face([p, row[j], row[k]], [240; 3])?;
                }
            }
            prev = row;
        }
        Ok(())
    }
    fn relief(&mut self, p: &Panel, budget: &mut usize) -> Result<(), &'static str> {
        let [w, h] = p.grid;
        if !(3..=180).contains(&w) || !(3..=180).contains(&h) {
            return Err("expected relief grid edges in 3..180");
        }
        let origin = Vec3::from(p.origin);
        let (u, v, offset) = (Vec3::from(p.u), Vec3::from(p.v), Vec3::from(p.offset));
        if u.cross(v).length_squared() < 1e-20 {
            return Err("relief needs independent basis vectors");
        }
        let mut heights = vec![0f32; (w + 1) * (h + 1)];
        let uv = |i: usize, j: usize| Vec2::new(i as f32 / w as f32, j as f32 / h as f32);
        let idx = |i: usize, j: usize| j * (w + 1) + i;
        for line in &p.lines {
            if line.len() < 2
                || line.iter().any(|q| {
                    !(0.0001..=1.).contains(&q[2])
                        || q[..2].iter().any(|x| !(-1.0..=2.).contains(x))
                })
            {
                return Err("invalid relief stroke");
            }
            for pair in line.windows(2) {
                let (a, b) = (Vec2::from_slice(&pair[0]), Vec2::from_slice(&pair[1]));
                let d = b - a;
                let width = pair[0][2].max(pair[1][2]);
                let low = (a.min(b) - Vec2::splat(width)).clamp(Vec2::ZERO, Vec2::ONE);
                let high = (a.max(b) + Vec2::splat(width)).clamp(Vec2::ZERO, Vec2::ONE);
                for j in (low.y * h as f32) as usize..=(high.y * h as f32).ceil() as usize {
                    for i in (low.x * w as f32) as usize..=(high.x * w as f32).ceil() as usize {
                        *budget = budget.checked_sub(1).ok_or("carving complexity limit")?;
                        let xy = uv(i, j);
                        let t = ((xy - a).dot(d) / d.length_squared().max(1e-10)).clamp(0., 1.);
                        let r = pair[0][2] * (1. - t) + pair[1][2] * t;
                        let dist = (xy - a - t * d).length_squared() / (r * r);
                        let level = (1. - dist).max(0.).powf(1.3);
                        heights[idx(i, j)] = heights[idx(i, j)].max(level);
                    }
                }
            }
        }
        let sample = |i: usize, j: usize| {
            let t = heights[idx(i, j)];
            let st = uv(i, j);
            let edge = st.min(Vec2::ONE - st).min_element();
            let bevel = (1. - (edge - 0.033).abs() * 38.).max(0.);
            let height = t + 0.39 * bevel;
            let vis = (145. + 108. * height).clamp(0., 255.) as u8;
            (origin + u * st.x + v * st.y + offset * height, vis)
        };
        for j in 0..h {
            for i in 0..w {
                let a = sample(i, j);
                let b = sample(i + 1, j);
                let c = sample(i + 1, j + 1);
                let d = sample(i, j + 1);
                self.face([a.0, b.0, c.0], [a.1, b.1, c.1])?;
                self.face([a.0, c.0, d.0], [a.1, c.1, d.1])?;
            }
        }
        Ok(())
    }
}
impl Sculpt {
    pub fn prototype(relief: bool) -> Self {
        if relief {
            let mut lines = Vec::new();
            for j in 0..8 {
                let a = j as f32 * TAU / 8.;
                let p = Vec2::new(a.cos(), a.sin());
                lines.push(
                    (0..=28)
                        .map(|i| {
                            let angle = (i as f32) * TAU / 28.;
                            let v = Vec2::splat(0.5)
                                + p * (0.236 + 0.149 * angle.cos())
                                + p.perp() * (0.067 * angle.sin());
                            [v.x, v.y, 0.024]
                        })
                        .collect(),
                );
            }
            Self {
                relief: vec![Panel {
                    origin: [-0.49, -0.49, -0.04],
                    u: [0.98, 0., 0.],
                    v: [0., 0.98, 0.],
                    offset: [0., 0., 0.084],
                    grid: [108, 108],
                    lines,
                }],
                ..Self::default()
            }
        } else {
            let path = (0..=40)
                .map(|i| {
                    let t = i as f32 / 40.;
                    [
                        0.76 * t - 0.38,
                        0.2 * (t * TAU).sin(),
                        0.08 * (t * TAU).cos(),
                        0.073 - 0.068 * t,
                    ]
                })
                .collect();
            Self {
                sweeps: vec![path],
                sides: Some(16),
                ..Self::default()
            }
        }
    }
    pub fn tessellate(mut self) -> Result<Vec<u8>, &'static str> {
        let depth = self.depth.unwrap_or(1.);
        let scale = self.thickness.unwrap_or(1.);
        if !(-3.0..=3.0).contains(&depth) || !(0.05..=3.0).contains(&scale) {
            return Err("invalid relief or stroke settings");
        }
        for patch in &mut self.relief {
            patch.offset = patch.offset.map(|x| x * depth);
            for v in patch.lines.iter_mut().flatten() {
                v[2] *= scale;
            }
        }
        for v in self.sweeps.iter_mut().flatten() {
            v[3] *= scale;
        }
        let sides = self.sides.unwrap_or(10);
        if !(3..=40).contains(&sides) {
            return Err("sweep sides must be in 3..40");
        }
        let mut faces = Triangles::default();
        if !self.loft.is_empty() {
            faces.loft(&self.loft, sides, scale)?;
        }
        let mut budget = 4_000_000;
        for patch in &self.relief {
            faces.relief(patch, &mut budget)?;
        }
        for path in &self.sweeps {
            faces.sweep(path, sides)?;
        }
        Ok(faces.0)
    }
}
