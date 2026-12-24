//! glTF skeletons share one rest frame. Bake each bound mesh to world meters;
//! a glTF skinned node's own TRS must not be applied a second time.
use super::{json, Binary, Value};
use jian_widgets::scene3d::{Mat3, Mat4, Object3d, Vec3};
use op_editor_core::model3d::{Rig, Skin, STAGE_UNITS_PER_METER};

pub(super) fn geometry(
    bin: &mut Binary,
    obj: &Object3d,
    rig: &Rig,
    binding: &Skin,
) -> Result<Value, String> {
    let src = &obj.mesh;
    let inverse = Mat3::from_mat4(obj.transform).inverse().transpose();
    let vertices: Vec<_> = src
        .positions()
        .iter()
        .map(|p| obj.transform.transform_point3((*p).into()))
        .collect();
    let weights: Vec<_> = vertices.iter().map(|p| binding.weights(rig, *p)).collect();
    let normals = src
        .normals()
        .ok_or("missing skin normals")?
        .iter()
        .map(|&n| (inverse * Vec3::from(n)).normalize_or_zero().to_array())
        .collect();
    let mesh = src
        .clone()
        .with_positions(
            vertices
                .iter()
                .map(|p| (*p / STAGE_UNITS_PER_METER).to_array())
                .collect(),
        )?
        .with_normals(normals)?;
    let mut primitive = bin.geometry(&mesh)?;
    let j = bin.append(weights.iter().flat_map(|w| w.ids), weights.len(), true);
    bin.accessors[j]["type"] = json!("VEC4");
    bin.accessors[j]["componentType"] = json!(5121);
    let w = bin.append(
        weights
            .iter()
            .flat_map(|w| w.weights.into_iter().flat_map(f32::to_le_bytes)),
        weights.len(),
        true,
    );
    bin.accessors[w]["type"] = json!("VEC4");
    primitive["attributes"]["JOINTS_0"] = json!(j);
    primitive["attributes"]["WEIGHTS_0"] = json!(w);
    Ok(primitive)
}
impl Binary {
    fn samples(&mut self, values: impl Iterator<Item = f32>, count: usize, kind: &str) -> usize {
        let i = self.append(values.flat_map(f32::to_le_bytes), count, true);
        self.accessors[i]["type"] = json!(kind);
        self.views
            .last_mut()
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove("target");
        i
    }
}
pub(super) fn attach(doc: &mut Value, bin: &mut Binary, rig: &Rig) {
    let nodes = doc["nodes"].as_array_mut().unwrap();
    let root = nodes.len();
    let start = root + 1;
    let skinned = nodes.iter().any(|v| v.get("skin").is_some());
    nodes.push(json!({"name":"Armature","children":[]}));
    for (i, b) in rig.bones.iter().enumerate() {
        let parent = b.parent.map_or(root, |k| k + start);
        if nodes[parent].get("children").is_none() {
            nodes[parent]["children"] = json!([]);
        }
        nodes[parent]["children"]
            .as_array_mut()
            .unwrap()
            .push(json!(start + i));
        nodes.push(
            json!({"name":b.name,"translation":(rig.offset(i)/STAGE_UNITS_PER_METER).to_array()}),
        );
    }
    doc["scenes"][0]["nodes"]
        .as_array_mut()
        .unwrap()
        .push(json!(root));
    if skinned {
        let n = rig.bones.len();
        let ibm = bin.samples(
            rig.bones.iter().flat_map(|b| {
                Mat4::from_translation(-Vec3::from(b.pivot) / STAGE_UNITS_PER_METER).to_cols_array()
            }),
            n,
            "MAT4",
        );
        doc["skins"] = json!([{"name":"Rig","skeleton":root,"inverseBindMatrices":ibm,"joints":(start..start+n).collect::<Vec<_>>()}]);
    }
    let mut animations = vec![];
    for clip in &rig.clips {
        let mut channels = vec![];
        let mut samplers = vec![];
        for track in &clip.tracks {
            let mut keys = track.keys.clone();
            if keys[0].time > 0. {
                let mut k = keys[0].clone();
                k.time = 0.;
                keys.insert(0, k);
            }
            if keys.last().unwrap().time < clip.duration {
                let mut k = keys.last().unwrap().clone();
                k.time = clip.duration;
                keys.push(k);
            }
            let len = keys.len();
            let input = bin.samples(keys.iter().map(|k| k.time), len, "SCALAR");
            bin.accessors[input]["min"] = json!([0.]);
            bin.accessors[input]["max"] = json!([clip.duration]);
            let offset = rig.offset(track.bone);
            let translation = bin.samples(
                keys.iter().flat_map(|k| {
                    ((offset + Vec3::from(k.translation)) / STAGE_UNITS_PER_METER).to_array()
                }),
                len,
                "VEC3",
            );
            let scale = bin.samples(keys.iter().flat_map(|k| k.scale), len, "VEC3");
            let mut last = keys[0].quaternion();
            let rotation = bin.samples(
                keys.iter().flat_map(|k| {
                    let mut q = k.quaternion();
                    if q.dot(last) < 0. {
                        q = -q;
                    }
                    last = q;
                    q.to_array()
                }),
                len,
                "VEC4",
            );
            for (path, output) in [
                ("translation", translation),
                ("rotation", rotation),
                ("scale", scale),
            ] {
                channels.push(json!({"sampler":samplers.len(),"target":{"node":start+track.bone,"path":path}}));
                samplers.push(json!({"input":input,"output":output,"interpolation":"LINEAR"}));
            }
        }
        animations.push(json!({"name":clip.name,"channels":channels,"samplers":samplers}));
    }
    doc["animations"] = Value::Array(animations);
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::model3d::Model3d;
    #[test]
    fn model3d_skin_export_has_normalized_weights_and_no_double_transform() {
        let m=Model3d::parse(&json!({
          "parts":[{"id":"limb","kind":"box","at":[20,30,0],"skin":{"bone":0,"chain":[0,1]}}],
          "rig":{"bones":[{"name":"base","pivot":[0,0,0]},{"name":"tip","parent":0,"pivot":[0,30,0]}],
          "clips":[{"name":"test","duration":2,"tracks":[{"bone":1,"keys":[{"time":0},{"time":1,"rotation":[0,0,20]}]}]}],"playing":true}
        }).to_string()).unwrap();
        let a = crate::widgets::model3d::scene(&m, 1., 0.);
        let b = crate::widgets::model3d::scene(&m, 1., 1.);
        assert_ne!(a.objects[0].mesh.positions(), b.objects[0].mesh.positions());
        let bytes = super::super::encode(&m).unwrap();
        let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let d: Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
        assert_eq!(d["skins"][0]["joints"].as_array().unwrap().len(), 2);
        assert!(d["nodes"][0].get("scale").is_none());
        assert_eq!(d["nodes"][0]["skin"], 0);
        let p = &d["meshes"][0]["primitives"][0]["attributes"];
        assert!(p["JOINTS_0"].is_number());
        let acc = &d["accessors"][p["WEIGHTS_0"].as_u64().unwrap() as usize];
        let start = 28
            + n
            + d["bufferViews"][acc["bufferView"].as_u64().unwrap() as usize]["byteOffset"]
                .as_u64()
                .unwrap() as usize;
        for w in bytes[start..]
            .chunks_exact(16)
            .take(acc["count"].as_u64().unwrap() as usize)
        {
            assert!(
                (w.chunks_exact(4)
                    .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                    .sum::<f32>()
                    - 1.)
                    .abs()
                    < 1e-5
            );
        }
        assert_eq!(d["animations"][0]["channels"].as_array().unwrap().len(), 3);
    }
}
