//! Optional local triangle surfaces. A model author can supply normalized
//! triangles as JSON. Persist a bounded compressed stream per part, so changing
//! a transform never has to parse or rewrite tens of thousands of vertices.
use base64::{engine::general_purpose::STANDARD, Engine};
use jian_widgets::scene3d::{Mesh3d, Vec3};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{cell::RefCell, collections::VecDeque, sync::Arc};

#[path = "model_radiance.rs"]
mod radiance;

#[derive(Clone, Debug)]
pub struct Surface {
    radiance: Option<Arc<radiance::Capture>>,
    // The wire format is an immutable JSON string. Validate and quote it
    // once rather than escaping megabytes of base64 on every pose commit.
    packed: Arc<serde_json::value::RawValue>,
    pub mesh: Mesh3d,
    /// Depth and width are ratios relative to the unmodified paths.
    pub sculpt: Option<(bool, f32, f32)>,
}
impl PartialEq for Surface {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.packed, &other.packed) || self.packed.get() == other.packed.get()
    }
}
impl Serialize for Surface {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if s.is_human_readable() {
            self.packed.serialize(s)
        } else {
            s.serialize_str(self.payload())
        }
    }
}
#[path = "model_painted.rs"]
mod painted;
#[path = "model_sculpt.rs"]
mod sculpt;
use sculpt::Sculpt;
type Triangle = [[f32; 3]; 3];
#[derive(Deserialize)]
#[serde(untagged)]
enum Source {
    Packed(String),
    Faces(Vec<Triangle>),
    // Before the sculpt recipe, whose fields are all optional.
    Painted(painted::Painted),
    Sculpt(Sculpt),
}
thread_local! {static CACHE:RefCell<VecDeque<Surface>>=const{RefCell::new(VecDeque::new())};}
impl<'de> Deserialize<'de> for Surface {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let source = Source::deserialize(d)?;
        Self::load(source).map_err(serde::de::Error::custom)
    }
}
impl Surface {
    // Only accepted base64 plus the optional ASCII type prefix enters the
    // cache. This alphabet has no JSON escapes, so strip just the quotes.
    fn payload(&self) -> &str {
        let json = self.packed.get();
        &json[1..json.len() - 1]
    }

    pub(super) fn encoded_len(&self) -> usize {
        self.packed.get().len()
    }

    /// Display-space radiance for an orthographic studio turntable.
    pub fn sampled_radiance(
        &self,
        yaw: f32,
        pitch: f32,
        light: f32,
        fill: f32,
    ) -> Option<Vec<[u8; 4]>> {
        self.radiance.as_ref()?.sample(yaw, pitch, light, fill)
    }

    /// Keep the capture resident across camera and transform edits. A fiber
    /// coat may change vertex count, in which case the base map no longer fits.
    pub fn viewport_radiance(
        &self,
        mesh: &Mesh3d,
        yaw: f32,
        pitch: f32,
        light: f32,
        fill: f32,
    ) -> Option<Mesh3d> {
        let capture = self.radiance.as_ref()?;
        if mesh.positions().len() != self.mesh.positions().len() {
            return None;
        }
        let (first, fraction, weight) = capture.blend(yaw, pitch, light, fill)?;
        mesh.clone()
            .with_radiance_views(
                capture.bytes.clone(),
                first,
                fraction,
                f32::from(weight) / 255.,
            )
            .ok()
    }

    pub fn prototype(relief: bool) -> Self {
        Self::load(Source::Sculpt(Sculpt::prototype(relief)))
            .expect("checked built-in sculpt template")
    }
    pub fn adjust(&self, depth: bool, value: f32) -> Option<Self> {
        let mut s: Sculpt = serde_json::from_value(self.recipe()?).ok()?;
        if depth {
            s.depth = Some(value);
        } else {
            s.thickness = Some(value);
        }
        Self::load(Source::Sculpt(s)).ok()
    }
    pub fn recipe(&self) -> Option<serde_json::Value> {
        let packed = self.payload().strip_prefix("sc1:")?;
        let raw = STANDARD.decode(packed).ok()?;
        let bytes =
            miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&raw, 65536 * 39).ok()?;
        serde_json::from_slice(&bytes).ok()
    }
    fn load(src: Source) -> Result<Self, &'static str> {
        const LIMIT: usize = 65_536 * 39;
        let packed = match src {
            Source::Packed(s) => s,
            Source::Sculpt(s) => {
                let raw = serde_json::to_vec(&s).map_err(|_| "invalid sculpt recipe")?;
                if raw.len() > LIMIT {
                    return Err("sculpt recipe too large");
                }
                format!(
                    "sc1:{}",
                    STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 4))
                )
            }
            Source::Painted(p) => format!(
                "{}{}",
                painted::PREFIX,
                STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(&p.encode()?, 9))
            ),
            Source::Faces(tris) => {
                if tris.len() > 65_536 {
                    return Err("too many triangles");
                }
                let raw: Vec<_> = tris
                    .into_iter()
                    .flatten()
                    .flatten()
                    .flat_map(f32::to_le_bytes)
                    .collect();
                STANDARD.encode(miniz_oxide::deflate::compress_to_vec_zlib(&raw, 4))
            }
        };
        if let Some(item) =
            CACHE.with(|c| c.borrow().iter().find(|s| s.payload() == packed).cloned())
        {
            return Ok(item);
        }
        if let Some(data) = packed.strip_prefix("vr1:") {
            let (mesh, capture) = radiance::decode(data)?;
            return Self::remember(&packed, None, mesh, Some(Arc::new(capture)));
        }
        if let Some(data) = packed.strip_prefix(painted::PREFIX) {
            let data = STANDARD
                .decode(data)
                .map_err(|_| "invalid surface encoding")?;
            let bytes =
                miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, painted::LIMIT)
                    .map_err(|_| "invalid or oversized surface")?;
            return Self::remember(&packed, None, painted::decode(&bytes)?, None);
        }
        // v1 shades store three linear ambient-visibility bytes after each face.
        let sculpt = packed.starts_with("sc1:");
        // An unwrapped face stores its six little-endian UV components
        // after the existing positions and three visibility bytes.
        let unwrapped = packed.starts_with("uv1:");
        let shaded = packed.starts_with("ao1:") || sculpt || unwrapped;
        let stride = if unwrapped {
            63
        } else if shaded {
            39
        } else {
            36
        };
        let data = STANDARD
            .decode(if shaded { &packed[4..] } else { &packed })
            .map_err(|_| "invalid surface encoding")?;
        let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
            &data,
            if unwrapped { 65536 * 63 } else { LIMIT },
        )
        .map_err(|_| "invalid or oversized surface")?;
        let mut controls = None;
        let bytes = if sculpt {
            let recipe =
                serde_json::from_slice::<Sculpt>(&bytes).map_err(|_| "invalid sculpt recipe")?;
            controls = Some((
                !recipe.relief.is_empty(),
                recipe.depth.unwrap_or(1.),
                recipe.thickness.unwrap_or(1.),
            ));
            recipe.tessellate()?
        } else {
            bytes
        };
        if bytes.is_empty() || bytes.len() > stride * 65_536 || !bytes.len().is_multiple_of(stride)
        {
            return Err("expected complete triangles");
        }
        let mut positions = Vec::with_capacity(bytes.len() / 12);
        let mut normals = Vec::with_capacity(bytes.len() / 12);
        let mut visibility = Vec::new();
        let mut uv = Vec::new();
        for tri in bytes.chunks_exact(stride) {
            let mut values = tri
                .chunks_exact(4)
                .map(|v| f32::from_le_bytes(v.try_into().unwrap()));
            let pts: [Vec3; 3] = std::array::from_fn(|_| {
                Vec3::from_array(std::array::from_fn(|_| values.next().unwrap()))
            });
            if pts
                .iter()
                .any(|p| !p.is_finite() || p.abs().max_element() > 0.501)
            {
                return Err("surface coordinates must lie inside a centered unit cube");
            }
            let Some(n) = (pts[1] - pts[0]).cross(pts[2] - pts[0]).try_normalize() else {
                continue;
            };
            positions.extend(pts.map(|p| p.to_array()));
            normals.extend([n.to_array(); 3]);
            if unwrapped {
                for xy in tri[39..].chunks_exact(8) {
                    let pair = [
                        f32::from_le_bytes(xy[..4].try_into().unwrap()),
                        f32::from_le_bytes(xy[4..].try_into().unwrap()),
                    ];
                    if pair.iter().any(|v| !v.is_finite() || v.abs() > 10000.) {
                        return Err("invalid surface UV");
                    }
                    uv.push(pair);
                }
            }
            if shaded {
                visibility.extend(tri[36..39].iter().map(|a| f32::from(*a) / 255.));
            }
        }
        let indices = (0..positions.len() as u32).collect();
        let mut mesh = Mesh3d::new(positions, indices)?.with_normals(normals)?;
        if unwrapped {
            mesh = mesh.with_uvs(uv)?;
        }
        if shaded {
            mesh = mesh.with_occlusion(visibility)?;
        }
        Self::remember(&packed, controls, mesh, None)
    }

    fn remember(
        packed: &str,
        sculpt: Option<(bool, f32, f32)>,
        mesh: Mesh3d,
        radiance: Option<Arc<radiance::Capture>>,
    ) -> Result<Self, &'static str> {
        let item = Self {
            packed: serde_json::value::to_raw_value(packed)
                .map_err(|_| "invalid packed surface")?
                .into(),
            sculpt,
            mesh,
            radiance,
        };
        CACHE.with(|c| {
            let mut queue = c.borrow_mut();
            let cost = |s: &Self| {
                s.mesh.indices().len() + s.radiance.as_ref().map_or(0, |r| r.bytes.len() / 16)
            };
            let mut total = cost(&item);
            for entry in queue.iter().rev() {
                total += cost(entry);
            }
            while queue.len() >= 256 || total > 3_600_000 {
                if let Some(old) = queue.pop_front() {
                    total -= cost(&old);
                } else {
                    break;
                }
            }
            queue.push_back(item.clone());
        });
        Ok(item)
    }
}

#[cfg(test)]
mod tests {
    use crate::model3d::{Control3d, Finish, Model3d};
    use serde_json::json;
    #[test]
    fn packed_geometry_remains_a_json_string_through_pose_edits() {
        for raw in [
            json!({"parts":[{"id":"tile","kind":"box","surface":[[[0.,0.,0.],[0.4,0.,0.],[0.,0.4,0.]]]}]}),
            json!({"parts":[{"id":"rim","kind":"box","surface":{"sides":8,"loft":[[-0.4,0.,0.,0.2,0.2],[0.4,0.,0.,0.3,0.3]]}}]}),
        ] {
            let mut m = Model3d::parse(&raw.to_string()).unwrap();
            let before = serde_json::to_value(&m).unwrap();
            let packed = before["parts"][0]["surface"].as_str().unwrap();
            assert!(!packed.is_empty());
            m.parts[0].rotate[1] = 25.;
            let encoded = m.encode().unwrap();
            let data = encoded.strip_prefix(crate::model3d::PREFIX).unwrap();
            let value: serde_json::Value = serde_json::from_str(data).unwrap();
            assert_eq!(value["parts"][0]["surface"], packed);
            assert_eq!(Model3d::parse(data).unwrap(), m);
        }
    }

    #[test]
    fn model3d_loft_tracks_shifted_sections_and_round_trips() {
        let scene = |profile: serde_json::Value| {
            json!({"parts":[{"id":"vase","kind":"box","surface":{"sides":16,"loft":profile}}]})
                .to_string()
        };
        let src = scene(json!([
            [-0.5, 0., 0., 0.23, 0.18],
            [0., 0.1, 0., 0.38, 0.29],
            [0.5, 0., 0., 0.24, 0.14]
        ]));
        let model = Model3d::parse(&src).unwrap();
        let model = Model3d::parse(&model.encode().unwrap()[6..]).unwrap();
        let part = model.parts[0].surface.as_ref().unwrap();
        assert_eq!(part.recipe().unwrap()["loft"].as_array().unwrap().len(), 3);
        assert_eq!(part.mesh.indices().len() / 3, 16 * 2 * 9);
        assert!(part
            .mesh
            .positions()
            .iter()
            .any(|p| (p[0] - 0.48).abs() < 1e-5 && p[1].abs() < 1e-5));
        let normals = part.mesh.normals().unwrap();
        assert!(
            normals[0][1] < -0.99 && normals.last().unwrap()[1] > 0.99 && normals[16 * 3][0] > 0.
        );
        assert!(part.adjust(false, 1.5).is_none());
        for rows in [
            json!([[0, 0, 0, 0.1, 0.2]]),
            json!([[0, 0, 0, 0.1, 0.2], [0, 0, 0, 0.1, 0.2]]),
            json!([[0, 0, 0, 0.1, 0.2], [0.2, 0.4, 0, 0.2, 0.1]]),
        ] {
            assert!(Model3d::parse(&scene(rows)).is_err());
        }
    }
    #[test]
    fn model3d_sculpt_reopens_with_paths_relief_depth_and_ao() {
        let recipe = json!({
         "sides":8,
         "sweeps":[[[-0.34,0,0,0.07],[0,0.24,0,0.05],[0.34,0.31,0.06,0.009]]],
         "relief":[{"origin":[-0.4,-0.4,0],"u":[0.8,0,0],"v":[0,0.8,0],"offset":[0,0,0.18],
          "grid":[24,24],"lines":[[[0.1,0.1,0.06],[0.9,0.9,0.08]]]}]
        });
        let raw = json!({"parts":[{"id":"石刻","kind":"box","surface":recipe}]}).to_string();
        let mut model = Model3d::parse(&raw).unwrap();
        let surface = model.parts[0].surface.clone().unwrap();
        assert_eq!(surface.mesh.indices().len() / 3, 24 * 24 * 2 + 48);
        assert!(surface.mesh.positions().iter().any(|p| p[2] > 0.17));
        assert!(surface.mesh.occlusion().unwrap().iter().any(|&l| l < 0.8));
        assert_eq!(surface.recipe().unwrap()["sides"], 8);
        model.change(Control3d::FinishType(Finish::Stone));
        model.change(Control3d::Lock);
        model.change(Control3d::FinishType(Finish::Iron));
        assert_eq!(model.parts[0].finish, Finish::Stone);
        let saved = model.encode().unwrap();
        assert_eq!(
            Model3d::parse(saved.strip_prefix("op:3d ").unwrap()).unwrap(),
            model
        );
    }
    #[test]
    fn model3d_rejects_path_overflow_and_invalid_surface_settings() {
        for surface in [
            json!({"sides":70,"sweeps":[]}),
            json!({"sweeps":[[[0.6,0.1,0,0.1],[0,0,0,0.1]]]}),
            json!({"sweeps":[[[0,0,0,0.4],[0,0,0,0.1]]]}),
        ] {
            let input = json!({"parts":[{"id":"a","kind":"box","surface":surface}]}).to_string();
            assert!(Model3d::parse(&input).is_err());
        }
        for prop in [
            json!({"fov":0}),
            json!({"fill_light":2}),
            json!({"parts":[{"id":"a","kind":"box","openwork":1.02}]}),
            json!({"parts":[{"id":"a","kind":"box","opacity":-0.5}]}),
            json!({"parts":[{"id":"a","kind":"box","tile_size":0}]}),
        ] {
            assert!(Model3d::parse(&prop.to_string()).is_err());
        }
    }
}
