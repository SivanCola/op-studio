use super::super::{bar, press, rig, scene_bounds, EditorState, Model3d, StageTool, TOOLS};
use super::*;
use op_editor_core::model3d::{Part, STAGE_UNITS_PER_METER};

fn setup(spec: Model3d) -> (EditorState, Rect) {
    let mut state = EditorState::starter();
    state.create_model_3d(spec, (0., 0.)).unwrap();
    let full = Rect::xywh(240., 40., 944., 860.);
    let b = bar(full)[TOOLS.iter().position(|t| *t == StageTool::Measure).unwrap()];
    assert!(press(&mut state, full, b.origin + b.size * 0.5));
    (state, full)
}
fn toggle(state: &mut EditorState, full: Rect, i: usize) {
    let b = button(panel(full).unwrap(), i);
    let at = b.origin + b.size * 0.5;
    let hint = super::super::hint_at(full, at, StageTool::Measure).unwrap();
    assert_eq!(hint.0, LABELS[i]);
    assert!(press(state, full, at));
    assert!(state.editor_ui.model_orbit.is_none());
}
fn view(state: &EditorState, full: Rect) -> (Stage, Scene3d, Rect) {
    let stage = Stage::new(state).unwrap();
    let r = scene_bounds(full);
    let scene = rig::scene(&stage, r, 0.);
    (stage, scene, r)
}
fn panel_model() -> Model3d {
    let doc: serde_json::Value =
        serde_json::from_str(include_str!("../../../../docs/examples/four-hole-panel.op")).unwrap();
    let text = doc["children"][0]["explain"].as_str().unwrap();
    Model3d::parse(text.strip_prefix(op_editor_core::model3d::PREFIX).unwrap()).unwrap()
}

#[test]
fn model3d_ruler_fit_preserves_orthographic_target_and_restores_framing() {
    let mut spec = panel_model();
    let target = Vec3::new(23., 17., 4.);
    spec.camera_target = Some(target.to_array());
    spec.orthographic_height = Some(120.);
    spec.zoom = 2.;
    for p in &mut spec.parts {
        p.at = (Vec3::from(p.at) + target).to_array();
    }
    let (mut state, full) = setup(spec);
    let original = view(&state, full).1.camera;
    assert_eq!(original.orthographic_height, Some(60.));
    toggle(&mut state, full, 3);
    let (_, scene, r) = view(&state, full);
    assert_eq!(scene.camera.target, target);
    let span = scene.camera.orthographic_height.unwrap();
    assert!((8.0..16.0).contains(&span), "{span}");
    let p = scene.camera.project(r, target).unwrap();
    assert!(p.distance(r.origin + r.size * 0.5) < 0.01);
    toggle(&mut state, full, 3);
    assert_eq!(view(&state, full).1.camera, original);
}

#[test]
fn model3d_snap_panel_matches_nominal_hole_spacing_and_full_edges() {
    let (mut state, full) = setup(panel_model());
    let before = serde_json::to_vec(&state.doc).unwrap();
    let history = state.history.past.len();
    toggle(&mut state, full, 3);
    let (_, scene, r) = view(&state, full);
    for (kind, a, b, mm) in [
        (Kind::Center, [-3.4, 1.9, 0.15], [3.4, 1.9, 0.15], 68.),
        (Kind::Center, [-3.4, 1.9, 0.15], [-3.4, -1.9, 0.15], 38.),
        (Kind::Vertex, [-4., -2.5, 0.15], [4., -2.5, 0.15], 80.),
        (Kind::Midpoint, [0., 2.5, 0.15], [0., -2.5, 0.15], 50.),
    ] {
        for p in [a, b] {
            let at = scene.camera.project(r, p.into()).unwrap();
            assert!(press(&mut state, full, at + P::new(0.7, 0.5)));
        }
        let ruler = state.stage_ruler().unwrap();
        assert_eq!(ruler.snaps, [Some(kind); 2], "{ruler:?}");
        let d = Vec3::from(ruler.start).distance(ruler.end.unwrap().into());
        assert!(
            (d * 1000. / STAGE_UNITS_PER_METER - mm).abs() < 0.001,
            "{ruler:?}"
        );
    }
    assert!(state.zoom_stage(100.));
    assert_eq!(state.editor_ui.stage.wheel_zoom, 0.);
    toggle(&mut state, full, 3);
    assert!(state.editor_ui.stage.ruler_fit.is_none());
    assert_eq!(state.history.past.len(), history);
    assert_eq!(serde_json::to_vec(&state.doc).unwrap(), before);
}

#[test]
fn model3d_snap_viewing_the_side_separates_the_three_mm_thickness() {
    let mut spec = panel_model();
    spec.yaw = -62.;
    let (mut state, full) = setup(spec);
    toggle(&mut state, full, 3);
    let (_, scene, r) = view(&state, full);
    for z in [0.15, -0.15] {
        let p = scene.camera.project(r, Vec3::new(-4., 2.5, z)).unwrap();
        assert!(press(&mut state, full, p));
    }
    let ruler = state.stage_ruler().unwrap();
    assert_eq!(ruler.snaps, [Some(Kind::Vertex); 2]);
    let d = Vec3::from(ruler.start).distance(ruler.end.unwrap().into());
    assert!((d * 1000. / STAGE_UNITS_PER_METER - 3.).abs() < 0.001);
    state.clear_selection();
    assert!(state.editor_ui.stage.ruler_fit.is_none());
}

#[test]
fn model3d_snap_thin_stock_prefers_the_front_when_hits_visually_overlap() {
    let (mut state, full) = setup(panel_model());
    toggle(&mut state, full, 3);
    let (stage, scene, r) = view(&state, full);
    let corner = Vec3::new(-4., 2.5, 0.15);
    let at = scene.camera.project(r, Vec3::new(-4., 2.5, 0.)).unwrap();
    let hit = target(&stage, &scene, r, at).unwrap();
    assert_eq!(hit.kind, Kind::Vertex);
    assert!(hit.world.distance(corner) < 0.0001);
}

#[test]
fn model3d_snap_box_uses_nominal_dimensions_and_a_screen_space_threshold() {
    let mut spec = Model3d::default();
    spec.parts[0].rotate = [0., 0., 22.];
    spec.parts[0].size = [84., 55., 27.];
    let (mut state, full) = setup(spec);
    for _ in 0..2 {
        let (stage, scene, r) = view(&state, full);
        let transform = scene.objects[0].transform;
        for (local, kind) in [
            (Vec3::splat(0.5), Kind::Vertex),
            (Vec3::new(0., 0.5, 0.5), Kind::Midpoint),
        ] {
            let world = transform.transform_point3(local);
            let at = scene.camera.project(r, world).unwrap();
            let hit = target(&stage, &scene, r, at + P::new(6., 4.)).unwrap();
            assert_eq!(hit.kind, kind);
            assert_eq!(hit.world, world);
            assert!(target(&stage, &scene, r, at + P::new(0., -12.)).is_none());
        }
        assert!(state.zoom_stage(120.));
    }
}

#[test]
fn model3d_snap_filters_can_be_mixed_and_disabled_without_resetting_points() {
    let (mut state, full) = setup(Model3d {
        yaw: 0.,
        pitch: 0.,
        ..Default::default()
    });
    let (_, scene, r) = view(&state, full);
    let corner = scene.camera.project(r, Vec3::splat(70.)).unwrap();
    assert!(press(&mut state, full, corner + P::new(3., -4.)));
    toggle(&mut state, full, 0);
    assert_eq!(state.stage_ruler().unwrap().start, [70.; 3]);
    let mid = scene.camera.project(r, Vec3::new(0., 70., 70.)).unwrap();
    assert!(press(&mut state, full, mid));
    assert_eq!(
        state.stage_ruler().unwrap().snaps,
        [Some(Kind::Vertex), Some(Kind::Midpoint)]
    );
    toggle(&mut state, full, 1);
    toggle(&mut state, full, 2);
    assert!(press(&mut state, full, mid + P::new(0., 6.)));
    let ruler = state.stage_ruler().unwrap();
    assert_eq!(ruler.snaps, [None, None]);
    assert!(ruler.end.is_none());
}

#[test]
fn model3d_snap_centers_use_the_transformed_cap_and_reject_ellipses() {
    for (kind, angle, local) in [
        (Solid::Cylinder, 90., Vec3::Y * 0.5),
        (Solid::Cone, -90., -Vec3::Y * 0.5),
        (Solid::Torus, 90., Vec3::ZERO),
    ] {
        let mut part = Part::new("disk".into(), kind);
        part.rotate = [angle, 0., 0.];
        part.size = [72., 14., 72.];
        part.at = [15., -4., 12.];
        let mut spec = Model3d {
            parts: vec![part],
            yaw: 0.,
            pitch: 0.,
            ..Default::default()
        };
        let (state, full) = setup(spec.clone());
        let (stage, scene, r) = view(&state, full);
        let world = scene.objects[0].transform.transform_point3(local);
        let at = scene.camera.project(r, world).unwrap();
        let hit = target(&stage, &scene, r, at + P::new(-6., 1.)).unwrap();
        assert_eq!((hit.kind, hit.world), (Kind::Center, world));
        spec.parts[0].size[2] = 45.;
        let (state, full) = setup(spec);
        let (stage, scene, r) = view(&state, full);
        assert!(target(&stage, &scene, r, at).is_none());
    }
}

#[test]
fn model3d_snap_rejects_occluded_and_hidden_features_but_accepts_locked_ones() {
    let mut disk = Part::new("disk".into(), Solid::Cylinder);
    disk.rotate = [90., 0., 0.];
    disk.size = [60., 20., 60.];
    disk.locked = true;
    let mut shield = Part::new("shield".into(), Solid::Box);
    shield.size = [65., 65., 5.];
    shield.at[2] = 45.;
    for (cover, hidden, opacity, expected) in [
        (true, false, 1., false),
        (false, true, 1., false),
        (false, false, 0., false),
        (false, false, 1., true),
    ] {
        shield.hidden = !cover;
        disk.hidden = hidden;
        disk.opacity = opacity;
        let (state, full) = setup(Model3d {
            parts: vec![disk.clone(), shield.clone()],
            yaw: 0.,
            pitch: 0.,
            ..Default::default()
        });
        let (stage, scene, r) = view(&state, full);
        let at = r.origin + r.size * 0.5;
        assert_eq!(target(&stage, &scene, r, at).is_some(), expected);
    }
}

#[test]
fn model3d_snap_flat_diagonals_and_stretched_holes_are_not_targets() {
    let mut spec = panel_model();
    spec.parts[0].size[0] = 10.;
    let (mut state, full) = setup(spec);
    toggle(&mut state, full, 3);
    let (stage, scene, r) = view(&state, full);
    for p in [Vec3::new(0., 0., 0.15), Vec3::new(-4.25, 1.9, 0.15)] {
        let hit = target(&stage, &scene, r, scene.camera.project(r, p).unwrap());
        if let Some(hit) = hit {
            panic!("unexpected {:?} at {:?} near {p:?}", hit.kind, hit.world);
        }
    }
}
