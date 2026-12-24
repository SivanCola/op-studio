use super::super::{render_scene, scene};
use super::{deform_shared, skin_all, Job};
use jian_widgets::scene3d::{Mat4, Vec3, VertexWeights};
use op_editor_core::model3d::Model3d;

fn limb(playing: bool) -> Model3d {
    let raw = format!(
        r##"{{"parts":[{{"id":"limb","kind":"box","at":[20,30,0],"skin":{{"bone":0,"chain":[0,1]}}}}],
        "rig":{{"bones":[{{"name":"base","pivot":[0,0,0]}},{{"name":"tip","parent":0,"pivot":[0,30,0]}}],
        "clips":[{{"name":"bend","duration":2,"tracks":[{{"bone":1,"keys":[{{"time":0}},{{"time":1,"rotation":[0,0,20]}}]}}]}}],
        "playing":{playing}}}}}"##
    );
    Model3d::parse(&raw).unwrap()
}

#[test]
fn an_unchanged_pose_is_reused_and_a_new_one_is_not() {
    let mut spec = limb(true);
    let first = scene(&spec, 1., 0.5).objects.remove(0).mesh;
    let again = scene(&spec, 1., 0.5).objects.remove(0).mesh;
    assert_eq!(first.positions().as_ptr(), again.positions().as_ptr());
    let moved = scene(&spec, 1., 0.9).objects.remove(0).mesh;
    assert_ne!(first.positions(), moved.positions());
    // The material is the object's own even when the pose is reused.
    spec.parts[0].metallic = 0.9;
    let shiny = scene(&spec, 1., 0.9).objects.remove(0).mesh;
    assert_eq!(moved.positions(), shiny.positions());
    assert_ne!(
        moved.finish().map(|f| f.metallic),
        shiny.finish().map(|f| f.metallic)
    );
}

#[test]
fn preview_reuses_weights_and_matches_export_at_each_pose() {
    let mut spec = limb(true);
    let first = render_scene(&spec, 1., 0.).objects.remove(0).mesh;
    let (initial_weights, initial_pose) = first.joints().unwrap();
    spec.parts[0].metallic = 0.9;
    for t in [0.3, 0.8, 1.] {
        let preview = render_scene(&spec, 1., t).objects.remove(0).mesh;
        let (weights, pose) = preview.joints().unwrap();
        assert_eq!(first.positions().as_ptr(), preview.positions().as_ptr());
        assert_eq!(initial_weights.as_ptr(), weights.as_ptr());
        assert_ne!(initial_pose, pose);
        let expected = scene(&spec, 1., t).objects.remove(0).mesh;
        assert!(expected.joints().is_none());
        let posed = preview.skinned(weights, pose).unwrap();
        assert_eq!(posed.positions(), expected.positions());
        assert_eq!(posed.normals(), expected.normals());
        assert_eq!(posed.finish(), expected.finish());
    }
}

#[test]
fn sharing_the_work_changes_no_vertex() {
    let source = scene(&limb(false), 1., 0.).objects.remove(0).mesh;
    let jobs = || {
        (0..7)
            .map(|object| Job {
                bind_frame: None,
                object,
                source: source.clone(),
                weights: vec![VertexWeights::single(0); source.positions().len()].into(),
                palette: vec![Mat4::from_translation(Vec3::X * object as f32)],
            })
            .collect::<Vec<_>>()
    };
    let mut shared = deform_shared(jobs(), 3);
    shared.sort_by_key(|(job, _)| job.object);
    let alone = skin_all(jobs());
    assert_eq!(shared.len(), alone.len());
    for ((a, left), (b, right)) in shared.iter().zip(&alone) {
        assert_eq!(a.object, b.object);
        assert_eq!(left.positions(), right.positions());
        assert_eq!(left.normals(), right.normals());
    }
}

#[test]
fn volume_blending_is_opt_in_and_part_of_the_pose_cache_key() {
    let mut spec = limb(false);
    spec.parts[0].size = [16., 22., 9.];
    spec.parts[0].at = [6., 15., 0.];
    let rig = spec.rig.as_mut().unwrap();
    assert!(!rig.preserve_volume);
    rig.time = 1.;
    rig.clips[0].tracks[0].keys[1].rotation[2] = 120.;
    let from = scene(&spec, 1., 0.).objects.remove(0).mesh;
    spec.rig.as_mut().unwrap().preserve_volume = true;
    let copy: Model3d = serde_json::from_str(&serde_json::to_string(&spec).unwrap()).unwrap();
    let raised = scene(&copy, 1., 0.).objects.remove(0).mesh;
    assert_ne!(from.positions(), raised.positions());
    let again = scene(&copy, 1., 0.).objects.remove(0).mesh;
    assert_eq!(raised.positions().as_ptr(), again.positions().as_ptr());
    spec.rig.as_mut().unwrap().preserve_volume = false;
    assert_eq!(
        scene(&spec, 1., 0.).objects[0].mesh.positions(),
        from.positions()
    );
}
