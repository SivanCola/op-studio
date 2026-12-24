use super::*;
use crate::model3d::{Bone, Clip, Key, Part, Rig, Skin, Solid, Track};

fn base() -> Model3d {
    let mut model = Model3d::default();
    model
        .parts
        .push(Part::new("Sphere 1".into(), Solid::Sphere));
    model
}

fn rigged() -> Model3d {
    let bone = |name: &str, parent| Bone {
        name: name.into(),
        parent,
        pivot: [0.; 3],
    };
    let mut model = base();
    model.rig = Some(Rig {
        preserve_volume: false,
        bones: vec![bone("root", None), bone("arm", Some(0))],
        clips: vec![clip("Idle", 0)],
        active: 0,
        playing: false,
        time: 0.,
    });
    model
}

fn clip(name: &str, bone: usize) -> Clip {
    let key = |time| Key {
        time,
        translation: [0.; 3],
        rotation: [0.; 3],
        scale: [1.; 3],
    };
    Clip {
        name: name.into(),
        duration: 1.,
        tracks: vec![Track {
            bone,
            keys: vec![key(0.), key(1.)],
        }],
    }
}

/// Merge the two edits in both directions; either way must agree on success.
fn merge(
    before: &Model3d,
    mine: impl FnOnce(&mut Model3d),
    theirs: impl FnOnce(&mut Model3d),
) -> Option<Model3d> {
    let (mut desired, mut current) = (before.clone(), before.clone());
    mine(&mut desired);
    theirs(&mut current);
    let [b, d, c] = [before, &desired, &current].map(|model| model.encode().unwrap());
    let merged = merge_scene_text(&b, &d, &c, true);
    assert_eq!(
        merged.is_some(),
        merge_scene_text(&b, &c, &d, true).is_some()
    );
    merged.map(|text| Model3d::parse(text.strip_prefix(PREFIX).unwrap()).unwrap())
}

fn ids(model: &Model3d) -> Vec<&str> {
    model.parts.iter().map(|part| part.id.as_str()).collect()
}

#[test]
fn edits_to_different_parts_are_both_kept() {
    let merged = merge(
        &base(),
        |m| m.parts[0].at = [10., 0., 0.],
        |m| m.parts[1].color = "#112233".into(),
    )
    .unwrap();
    assert_eq!(merged.parts[0].at, [10., 0., 0.]);
    assert_eq!(merged.parts[1].color, "#112233");
}

#[test]
fn different_properties_of_one_part_are_both_kept() {
    let merged = merge(
        &base(),
        |m| m.parts[0].roughness = 0.31,
        |m| {
            m.parts[0].size = [20.; 3];
            m.yaw = 70.;
        },
    )
    .unwrap();
    assert_eq!(merged.parts[0].roughness, 0.31);
    assert_eq!(merged.parts[0].size, [20.; 3]);
    assert_eq!(merged.yaw, 70.);
}

#[test]
fn the_preferred_side_wins_only_where_both_changed_a_property() {
    let before = base();
    let (mut desired, mut current) = (before.clone(), before.clone());
    desired.parts[0].at[0] = 1.;
    desired.yaw = 11.;
    current.parts[0].at[0] = 2.;
    current.parts[1].bump = 3.;
    let [b, d, c] = [&before, &desired, &current].map(|model| model.encode().unwrap());
    for (prefer_desired, x) in [(true, 1.), (false, 2.)] {
        let merged = merge_scene_text(&b, &d, &c, prefer_desired).unwrap();
        let merged = Model3d::parse(merged.strip_prefix(PREFIX).unwrap()).unwrap();
        assert_eq!(merged.parts[0].at[0], x);
        assert_eq!((merged.yaw, merged.parts[1].bump), (11., 3.));
    }
}

#[test]
fn the_base_shape_and_its_sculpted_mesh_are_one_choice() {
    let sculpt = |m: &mut Model3d| {
        m.parts[0].surface = Some(crate::model_surface::Surface::prototype(true));
    };
    let cone = |m: &mut Model3d| m.parts[0].kind = Solid::Cone;
    let merged = merge(&base(), sculpt, cone).unwrap();
    assert!(merged.parts[0].surface.is_some() && merged.parts[0].kind == base().parts[0].kind);
    let merged = merge(&base(), cone, sculpt).unwrap();
    assert!(merged.parts[0].surface.is_none() && merged.parts[0].kind == Solid::Cone);
}

#[test]
fn a_deleted_part_stays_deleted() {
    let remove = |m: &mut Model3d| {
        m.parts.remove(1);
    };
    let merged = merge(&base(), remove, |m| m.parts[0].bump = 2.).unwrap();
    assert_eq!(ids(&merged), ["Box 1"]);
    assert_eq!(merged.parts[0].bump, 2.);
    // The author's deletion comes last, so it stands.
    let merged = merge(&base(), remove, |m| m.parts[1].bump = 2.).unwrap();
    assert_eq!(ids(&merged), ["Box 1"]);
    // Each deletes the other's last part: nothing would be left.
    assert!(merge(&base(), remove, |m| drop(m.parts.remove(0))).is_none());
}

#[test]
fn parts_added_under_one_name_are_both_kept_and_the_author_keeps_their_selection() {
    let add = |m: &mut Model3d, x: f32| {
        let mut part = Part::new("Sphere 2".into(), Solid::Sphere);
        part.at[0] = x;
        m.parts.push(part);
        m.active = 2;
    };
    let merged = merge(&base(), |m| add(m, 5.), |m| add(m, 9.)).unwrap();
    assert_eq!(ids(&merged), ["Box 1", "Sphere 1", "Sphere 2", "Sphere 3"]);
    assert_eq!(merged.parts[2].at[0], 9.);
    assert_eq!(merged.parts[3].at[0], 5.);
    assert_eq!(merged.active, 3);
    // The same addition seen twice, as after a reconnect, stays one part.
    let merged = merge(&base(), |m| add(m, 5.), |m| add(m, 5.)).unwrap();
    assert_eq!(merged.parts.len(), 3);
}

#[test]
fn a_reordered_list_keeps_the_other_persons_edits() {
    let merged = merge(&base(), |m| m.parts.swap(0, 1), |m| m.parts[0].bump = 2.).unwrap();
    assert_eq!(ids(&merged), ["Sphere 1", "Box 1"]);
    assert_eq!(merged.parts[1].bump, 2.);
}

#[test]
fn clips_and_tracks_merge_but_a_changed_skeleton_does_not() {
    let rig = |m: &mut Model3d| m.rig.take().unwrap();
    let merged = merge(
        &rigged(),
        |m| m.rig.as_mut().unwrap().clips.push(clip("Wave", 1)),
        |m| {
            let clips = &mut m.rig.as_mut().unwrap().clips;
            clips[0].tracks.push(clip("", 1).tracks.remove(0));
        },
    )
    .unwrap();
    let merged = merged.rig.unwrap();
    assert_eq!(merged.clips.len(), 2);
    assert_eq!(merged.clips[0].tracks.len(), 2);

    // A part can be painted while someone else animates the skeleton.
    let animate = |m: &mut Model3d| m.rig.as_mut().unwrap().clips[0].tracks[0].bone = 1;
    assert!(merge(&rigged(), animate, |m| m.parts[0].bump = 2.).is_some());

    let bind = |m: &mut Model3d| {
        m.parts[0].skin = Some(Skin {
            bone: 1,
            chain: vec![],
            blend: vec![],
        });
    };
    let drop_bone = |m: &mut Model3d| drop(m.rig.as_mut().unwrap().bones.pop());
    assert!(merge(&rigged(), bind, drop_bone).is_none());
    assert!(merge(&rigged(), bind, |m| drop(rig(m))).is_none());
    assert!(merge(&rigged(), bind, animate).is_some());
}

#[test]
fn the_playhead_stays_inside_its_clip() {
    let seek = |m: &mut Model3d, time| m.rig.as_mut().unwrap().time = time;
    let merged = merge(&rigged(), |m| seek(m, 0.2), |m| seek(m, 0.7)).unwrap();
    assert_eq!(merged.rig.unwrap().time, 0.2);
    // A shorter clip pulls the playhead back inside it.
    let shorten = |m: &mut Model3d| {
        let clip = &mut m.rig.as_mut().unwrap().clips[0];
        clip.duration = 0.5;
        clip.tracks[0].keys[1].time = 0.5;
    };
    let merged = merge(&rigged(), |m| seek(m, 0.9), shorten).unwrap();
    assert_eq!(merged.rig.unwrap().time, 0.5);
}

#[test]
fn text_that_is_not_a_scene_is_not_merged() {
    let scene = base().encode().unwrap();
    assert_eq!(merge_scene_text("note", &scene, &scene, false), None);
    assert_eq!(
        merge_scene_text(&scene, &format!("{PREFIX}{{"), &scene, false),
        None
    );
}
