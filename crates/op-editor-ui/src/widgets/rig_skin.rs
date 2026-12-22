//! Skin the prepared (welded and materialized) mesh. The bind weights are
//! reusable across clips, seeks, undo, and camera changes. Export calls the
//! same weight function on the same bind vertices.
use jian_widgets::scene3d::{Mat4, Mesh3d, Object3d};
use op_editor_core::model3d::{Bone, Model3d, Palette, Rig, Skin, VertexWeights};
use std::{cell::RefCell, collections::VecDeque, sync::Arc};

struct Cached {
    mesh: Mesh3d,
    world: Mat4,
    bones: Vec<Bone>,
    binding: Skin,
    weights: Arc<[VertexWeights]>,
}
thread_local! {
    static CACHE:RefCell<VecDeque<Cached>>=const{RefCell::new(VecDeque::new())};
}
fn weights(obj: &Object3d, skin: &Skin, rig: &Rig) -> Arc<[VertexWeights]> {
    CACHE.with(|cell| {
        let mut q = cell.borrow_mut();
        if let Some(h) = q.iter().find(|h| {
            h.mesh.positions().as_ptr() == obj.mesh.positions().as_ptr()
                && h.world == obj.transform
                && h.binding == *skin
                && h.bones == rig.bones
        }) {
            return h.weights.clone();
        }
        let values: Arc<[_]> = obj
            .mesh
            .positions()
            .iter()
            .map(|v| skin.weights(rig, obj.transform.transform_point3((*v).into())))
            .collect();
        let mut total = values.len() + q.iter().map(|h| h.weights.len()).sum::<usize>();
        while q.len() >= 256 || total > 3_800_000 {
            let Some(old) = q.pop_front() else { break };
            total -= old.weights.len();
        }
        q.push_back(Cached {
            mesh: obj.mesh.clone(),
            world: obj.transform,
            weights: values.clone(),
            bones: rig.bones.clone(),
            binding: skin.clone(),
        });
        values
    })
}
pub(super) fn apply(spec: &Model3d, objects: &mut [Object3d], time: f32) {
    let Some(rig) = &spec.rig else { return };
    apply_at(spec, objects, rig.active, rig.clock(time));
}
pub(in crate::widgets) fn apply_at(
    spec: &Model3d,
    objects: &mut [Object3d],
    clip: usize,
    time: f32,
) {
    let Some(rig) = &spec.rig else { return };
    let pose = rig.sample(clip, time);
    for obj in objects {
        if let Some(skin) = &spec.parts[obj.id as usize].skin {
            if skin.rigid() {
                obj.transform = pose.matrices[skin.bone] * obj.transform;
            } else {
                deform(obj, skin, rig, &pose);
            }
        }
    }
}
fn deform(obj: &mut Object3d, skin: &Skin, rig: &Rig, pose: &Palette) {
    let bindings = weights(obj, skin, rig);
    let source = &obj.mesh;
    let inv = obj.transform.inverse();
    let palette: Vec<_> = pose
        .matrices
        .iter()
        .map(|&m| inv * m * obj.transform)
        .collect();
    if let Ok(mesh) = source.skinned(&bindings, &palette) {
        obj.mesh = mesh;
    }
}
