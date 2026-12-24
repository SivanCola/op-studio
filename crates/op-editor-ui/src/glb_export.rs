//! GLB 2.0 export of the visible parts of a native stage. Geometry
//! comes from the same meshes used for display and picking. Scene cameras,
//! selection and editor guides never become model geometry.
#[path = "glb_rig.rs"]
mod glb_rig;
use crate::widgets::model3d::bind_scene;
use jian_widgets::scene3d::{EulerRot, Mesh3d, Quat, Vec3};
use op_editor_core::{
    model3d::{Model3d, STAGE_UNITS_PER_METER},
    EditorState,
};
use serde_json::{json, Value};
use std::collections::HashMap;

pub const MIME: &str = "model/gltf-binary";
pub fn file_name(state: &EditorState) -> String {
    format!(
        "{}.glb",
        op_editor_core::export_name::selected_export_node_stem(state)
            .unwrap_or_else(|| op_editor_core::export_name::document_export_stem(state))
    )
}
pub fn selected(state: &EditorState) -> Result<Vec<u8>, String> {
    let model = state
        .selected_node()
        .filter(|_| state.selection_count() == 1)
        .and_then(Model3d::read)
        .ok_or("select a single native 3D layer")?;
    encode(&model)
}

#[derive(Default)]
struct Binary {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
    images: Vec<Value>,
    maps: HashMap<usize, usize>,
}
impl Binary {
    fn append(&mut self, data: impl Iterator<Item = u8>, count: usize, vector: bool) -> usize {
        let offset = self.bytes.len();
        self.bytes.extend(data);
        let index = self.views.len();
        self.views.push(json!({"buffer":0,"byteOffset":offset,"byteLength":self.bytes.len()-offset,"target":if vector {34962}else{34963}}));
        self.accessors.push(json!({"bufferView":index,"componentType":if vector{5126}else{5125},"count":count,"type":if vector{"VEC3"}else{"SCALAR"}}));
        self.accessors.len() - 1
    }
    fn image(&mut self, map: &jian_widgets::scene3d::Texture3d) -> Result<usize, String> {
        let key = map.pixels().as_ptr() as usize;
        if let Some(&i) = self.maps.get(&key) {
            return Ok(i);
        }
        let offset = self.bytes.len();
        let [w, h] = map.size();
        let mut encoder = png::Encoder::new(&mut self.bytes, w, h);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        {
            let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
            writer
                .write_image_data(map.pixels())
                .map_err(|e| e.to_string())?;
            writer.finish().map_err(|e| e.to_string())?;
        }
        let index = self.images.len();
        self.images
            .push(json!({"bufferView":self.views.len(),"mimeType":"image/png"}));
        self.views
            .push(json!({"buffer":0,"byteOffset":offset,"byteLength":self.bytes.len()-offset}));
        self.bytes.resize(self.bytes.len().next_multiple_of(4), 0);
        self.maps.insert(key, index);
        Ok(index)
    }
    fn vectors(&mut self, points: &[[f32; 3]]) -> usize {
        self.append(
            points.iter().flatten().flat_map(|v| v.to_le_bytes()),
            points.len(),
            true,
        )
    }
    fn geometry(&mut self, mesh: &Mesh3d) -> Result<Value, String> {
        let vertices = mesh.positions();
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        for &p in vertices {
            low = low.min(Vec3::from(p));
            high = high.max(Vec3::from(p));
        }
        let pos = self.vectors(vertices);
        self.accessors[pos]["min"] = json!(low.to_array());
        self.accessors[pos]["max"] = json!(high.to_array());
        let normals = mesh.normals().ok_or("missing normals")?;
        let normal = self.vectors(normals);
        let mut triangles = Vec::with_capacity(mesh.indices().len());
        for tri in mesh.indices().chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]];
            let [p, q, r] = [a, b, c].map(|i| Vec3::from(vertices[i as usize]));
            let face = (q - p).cross(r - p);
            if face.length_squared() <= 1e-20 {
                continue;
            }
            if face.dot(Vec3::from(normals[a as usize])) < 0. {
                triangles.extend([a, c, b]);
            } else {
                triangles.extend([a, b, c]);
            }
        }
        if triangles.is_empty() {
            return Err("empty surface".into());
        }
        let index = self.append(
            triangles.iter().flat_map(|i| i.to_le_bytes()),
            triangles.len(),
            false,
        );
        let mut primitive = json!({"attributes":{"POSITION":pos,"NORMAL":normal},"indices":index});
        if mesh.occlusion().is_some() || mesh.colors().is_some() {
            // glTF vertex colors are linear, the painted ones display RGB.
            let shade: Vec<_> = (0..vertices.len())
                .map(|i| {
                    let light = mesh.occlusion().map_or(1., |v| v[i]);
                    let tint = mesh.colors().map_or([255; 4], |c| c[i]);
                    [tint[0], tint[1], tint[2]].map(|v| linear(v) * light)
                })
                .collect();
            primitive["attributes"]["COLOR_0"] = json!(self.vectors(&shade));
        }
        if let Some(uv) = mesh.uvs() {
            let coords = self.append(
                uv.iter().flatten().flat_map(|v| v.to_le_bytes()),
                uv.len(),
                true,
            );
            self.accessors[coords]["type"] = json!("VEC2");
            primitive["attributes"]["TEXCOORD_0"] = json!(coords);
            let tangents = tangents(mesh, uv, normals);
            let tangent = self.append(
                tangents.iter().flatten().flat_map(|v| v.to_le_bytes()),
                tangents.len(),
                true,
            );
            self.accessors[tangent]["type"] = json!("VEC4");
            primitive["attributes"]["TANGENT"] = json!(tangent);
        }
        Ok(primitive)
    }
    fn finish(self, mut doc: Value) -> Vec<u8> {
        if !self.images.is_empty() {
            doc["textures"] = Value::Array(
                (0..self.images.len())
                    .map(|source| json!({"source":source}))
                    .collect(),
            );
            doc["images"] = Value::Array(self.images);
        }
        doc["bufferViews"] = Value::Array(self.views);
        doc["accessors"] = Value::Array(self.accessors);
        doc["buffers"] = json!([{"byteLength":self.bytes.len()}]);
        let mut header = doc.to_string().into_bytes();
        header.resize(header.len().next_multiple_of(4), b' ');
        let length = 28 + header.len() + self.bytes.len();
        let mut out = Vec::with_capacity(length);
        out.extend(b"glTF");
        out.extend(2u32.to_le_bytes());
        out.extend((length as u32).to_le_bytes());
        for (tag, chunk) in [(b"JSON", header), (b"BIN\0", self.bytes)] {
            out.extend((chunk.len() as u32).to_le_bytes());
            out.extend(tag);
            out.extend(chunk);
        }
        out
    }
}

// The handedness is computed from the actual UV projection, including
// mirrored planar faces. Degenerate faces get a stable orthogonal basis.
fn tangents(mesh: &Mesh3d, uv: &[[f32; 2]], normals: &[[f32; 3]]) -> Vec<[f32; 4]> {
    let mut directions = vec![(Vec3::ZERO, Vec3::ZERO); uv.len()];
    for tri in mesh.indices().chunks_exact(3) {
        let ids = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
        let [a, b, c] = ids.map(|i| Vec3::from(mesh.positions()[i]));
        let [u, v, w] = ids.map(|i| glam::Vec2::from(uv[i]));
        let (d, e) = (v - u, w - u);
        let sign = d.perp_dot(e).signum();
        let t = ((b - a) * e.y - (c - a) * d.y) * sign;
        let b = ((c - a) * d.x - (b - a) * e.x) * sign;
        for i in ids {
            directions[i].0 += t;
            directions[i].1 += b;
        }
    }
    directions
        .into_iter()
        .zip(normals)
        .map(|((t, b), &n)| {
            let n = Vec3::from(n);
            let t = (t - n * t.dot(n))
                .try_normalize()
                .filter(|t| t.dot(n).abs() < 0.0001)
                .unwrap_or_else(|| n.any_orthonormal_vector());
            t.extend(if n.cross(t).dot(b) < 0. { -1. } else { 1. })
                .to_array()
        })
        .collect()
}
fn linear(c: u8) -> f32 {
    let c = c as f32 / 255.;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
pub fn encode(model: &Model3d) -> Result<Vec<u8>, String> {
    model.validate()?;
    let stage = bind_scene(model, 1., 0.);
    if stage.objects.is_empty() {
        return Err("no visible 3D parts".into());
    }
    let mut bin = Binary::default();
    let mut roots = Vec::new();
    let mut nodes: Vec<Value> = Vec::new();
    let mut meshes = Vec::new();
    let mut materials = Vec::new();
    let mut extensions = std::collections::BTreeSet::new();
    let mut groups = HashMap::<&str, usize>::new();
    let mut geometry = HashMap::<_, Value>::new();
    for obj in &stage.objects {
        let p = &model.parts[obj.id as usize];
        let key = (
            obj.mesh.positions().as_ptr(),
            obj.mesh.uvs().map(|uv| uv.as_ptr()),
            obj.mesh.normals().map(|n| n.as_ptr()),
        );
        let binding = model.rig.as_ref().zip(p.skin.as_ref());
        let mut prim = if let Some((rig, skin)) = binding {
            glb_rig::geometry(&mut bin, obj, rig, skin)?
        } else {
            match geometry.get(&key) {
                Some(g) => g.clone(),
                None => {
                    let g = bin.geometry(&obj.mesh)?;
                    geometry.insert(key, g.clone());
                    g
                }
            }
        };
        let [r, g, b] = p.rgb().ok_or("invalid color")?.map(linear);
        prim["material"] = json!(materials.len());
        materials.push(json!({"name":p.id,"doubleSided":true,"emissiveFactor":[r*p.emission,g*p.emission,b*p.emission],"pbrMetallicRoughness":{"baseColorFactor":[r,g,b,p.opacity],"roughnessFactor":p.roughness,"metallicFactor":p.metallic}}));
        let mat = materials.last_mut().unwrap();
        let mut add = |key: &'static str, value: Value| {
            extensions.insert(key);
            mat["extensions"][key] = value;
        };
        if p.specular != 1. {
            add(
                "KHR_materials_specular",
                json!({"specularFactor":p.specular}),
            );
        }
        if p.clearcoat > 0. {
            add(
                "KHR_materials_clearcoat",
                json!({"clearcoatFactor":p.clearcoat,"clearcoatRoughnessFactor":p.coat_roughness}),
            );
        }
        if p.sheen > 0. {
            let tint = [r, g, b].map(|c| p.sheen * (0.32 + 0.68 * c.sqrt()));
            add(
                "KHR_materials_sheen",
                json!({"sheenColorFactor":tint,"sheenRoughnessFactor":p.sheen_roughness}),
            );
        }
        if p.anisotropy > 0. {
            add(
                "KHR_materials_anisotropy",
                json!({"anisotropyStrength":p.anisotropy}),
            );
        }
        if p.opacity < 1. {
            mat["alphaMode"] = json!("BLEND");
        } else if p.openwork > 0. {
            mat["alphaMode"] = json!("MASK");
            mat["alphaCutoff"] = json!(0.5);
        }
        if let Some(tex) = obj.mesh.texture() {
            mat["pbrMetallicRoughness"]["baseColorTexture"] = json!({"index":bin.image(tex)?});
        }
        if let Some(tex) = obj.mesh.finish().and_then(|m| m.normal_map.as_ref()) {
            mat["normalTexture"] = json!({"index":bin.image(tex)?,"scale":p.bump});
        }
        if binding.is_some() {
            roots.push(nodes.len());
            nodes
                .push(json!({"name":p.id,"mesh":meshes.len(),"skin":0,"extras":{"group":p.group}}));
            meshes.push(json!({"name":p.id,"primitives":[prim]}));
            continue;
        }
        let [x, y, z] = p.rotate.map(f32::to_radians);
        let q = Quat::from_euler(EulerRot::XYZ, x, y, z).normalize();
        let node = nodes.len();
        nodes.push(json!({
            "name": p.id, "mesh": meshes.len(),
            "translation": p.at.map(|v| v / STAGE_UNITS_PER_METER),
            "scale": p.size.map(|v| v / STAGE_UNITS_PER_METER),
            "rotation": q.to_array()
        }));
        meshes.push(json!({"name":p.id,"primitives":[prim]}));
        if p.group.is_empty() {
            roots.push(node);
        } else {
            let group = *groups.entry(&p.group).or_insert_with(|| {
                let id = nodes.len();
                nodes.push(json!({"name":p.group,"children":[]}));
                roots.push(id);
                id
            });
            nodes[group]["children"]
                .as_array_mut()
                .unwrap()
                .push(json!(node));
        }
    }
    let mut doc = json!({"asset":{"version":"2.0","generator":"OP Studio"},"scene":0,
      "scenes":[{"nodes":roots}],"nodes":nodes,"meshes":meshes,"materials":materials});
    if !extensions.is_empty() {
        doc["extensionsUsed"] = json!(extensions);
    }
    if let Some(rig) = &model.rig {
        glb_rig::attach(&mut doc, &mut bin, rig);
    }
    Ok(bin.finish(doc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::model3d::Control3d;
    #[test]
    fn model3d_glb_has_independent_mesh_nodes_and_no_editor_guides() {
        let mut m = Model3d::default();
        m.parts[0].id = "塔身".into();
        m.parts[0].group = "一层".into();
        m.change(Control3d::Add);
        m.change(Control3d::Duplicate);
        m.parts[2].hidden = true;
        let bytes = encode(&m).unwrap();
        let u = |i: usize| u32::from_le_bytes(bytes[i..i + 4].try_into().unwrap()) as usize;
        assert_eq!(&bytes[..4], b"glTF");
        assert_eq!(u(4), 2);
        assert_eq!(u(8), bytes.len());
        let end = 20 + u(12);
        let doc: Value = serde_json::from_slice(&bytes[20..end]).unwrap();
        assert_eq!(doc["nodes"][0]["name"], "塔身");
        assert_eq!(doc["nodes"][1]["children"], json!([0]));
        assert_eq!(doc["meshes"].as_array().unwrap().len(), 2);
        assert_eq!(&bytes[end + 4..end + 8], b"BIN\0");
        assert_eq!(end + 8 + u(end), bytes.len());
        for part in &mut m.parts {
            part.hidden = true;
        }
        assert!(encode(&m).is_err());
    }
}

#[cfg(test)]
mod material_tests {
    use super::*;
    use op_editor_core::model3d::{Control3d, Finish};
    #[test]
    fn model3d_openwork_and_opacity_survive_glb_export() {
        let mut m = Model3d::default();
        m.parts[0].openwork = 0.5;
        m.change(Control3d::Duplicate);
        m.parts[1].opacity = 0.75;
        let bytes = encode(&m).unwrap();
        let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let doc: Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
        assert_eq!(doc["materials"][0]["alphaMode"], "MASK");
        assert_eq!(doc["materials"][0]["alphaCutoff"], 0.5);
        assert_eq!(doc["materials"][1]["alphaMode"], "BLEND");
        assert_eq!(
            doc["materials"][1]["pbrMetallicRoughness"]["baseColorFactor"][3],
            0.75
        );
        assert_eq!(doc["images"].as_array().unwrap().len(), 1);
        for mesh in doc["meshes"].as_array().unwrap() {
            assert!(mesh["primitives"][0]["attributes"]["TEXCOORD_0"].is_number());
        }
    }

    #[test]
    fn model3d_shared_finish_exports_embedded_maps_normals_and_camera_independent_geometry() {
        let mut model = Model3d::default();
        model.change(Control3d::FinishType(Finish::Stone));
        model.change(Control3d::Duplicate);
        let bytes = encode(&model).unwrap();
        let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let json: Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
        assert_eq!(json["images"].as_array().unwrap().len(), 2);
        for img in json["images"].as_array().unwrap() {
            let view = &json["bufferViews"][img["bufferView"].as_u64().unwrap() as usize];
            let i = n + 28 + view["byteOffset"].as_u64().unwrap() as usize;
            assert_eq!(&bytes[i..i + 8], b"\x89PNG\r\n\x1a\n");
        }
        for m in json["materials"].as_array().unwrap() {
            assert_eq!(m["normalTexture"]["index"], 1);
            assert_eq!(m["pbrMetallicRoughness"]["baseColorTexture"]["index"], 0);
        }
        let attr = &json["meshes"][0]["primitives"][0]["attributes"];
        for key in ["POSITION", "NORMAL", "TEXCOORD_0", "TANGENT"] {
            assert!(attr[key].is_number());
        }
        model.fov = 28.;
        model.yaw += 40.;
        assert_eq!(bytes, encode(&model).unwrap());
        model.change(Control3d::FinishType(Finish::Gold));
        assert_ne!(bytes, encode(&model).unwrap());
    }
}
