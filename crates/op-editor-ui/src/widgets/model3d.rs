//! Geometry for the native 3D design widget. All meshes are made in memory,
//! share immutable vertex data, and are used for both drawing and picking.
use super::{canvas_viewport_overlay, PaintCx};
use crate::layout_scene::SceneNode;
use crate::{Color, ImageBlendMode, Point2D, Rect};
use jian_widgets::scene3d::{Camera3d, EulerRot, Mat4, Mesh3d, Object3d, Quat, Scene3d, Vec3};
use op_editor_core::model3d::{Model3d, Solid};
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, OnceLock};

#[path = "rig_skin.rs"]
pub(super) mod rig_skin;

pub(super) const MERIDIANS: usize = 56;
fn grid(n: usize, m: usize, f: impl Fn(f32, f32) -> (Vec3, Vec3)) -> Mesh3d {
    let (mut pos, mut normals, mut triangles) = (Vec::new(), Vec::new(), Vec::new());
    for j in 0..=m {
        for i in 0..=n {
            let (point, normal) = f(i as f32 / n as f32, j as f32 / m as f32);
            pos.push(point.to_array());
            normals.push(normal.normalize_or_zero().to_array());
            if i < n && j < m {
                let a = (j * (n + 1) + i) as u32;
                let b = a + n as u32 + 1;
                triangles.extend([a, a + 1, b, b, a + 1, b + 1]);
            }
        }
    }
    Mesh3d::new(pos, triangles)
        .unwrap()
        .with_normals(normals)
        .unwrap()
}

fn rounded_cube() -> Mesh3d {
    let (mut pos, mut normals, mut triangles) = (Vec::new(), Vec::new(), Vec::new());
    let steps = [
        -0.5, -0.488, -0.476, -0.464, -0.452, -0.44, 0.44, 0.452, 0.464, 0.476, 0.488, 0.5,
    ];
    for n in [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        let a = if n.x.abs() > 0.5 { Vec3::Y } else { Vec3::X };
        let b = n.cross(a);
        for (j, &y) in steps.iter().enumerate() {
            for (i, &x) in steps.iter().enumerate() {
                let p = n * 0.5 + a * x + b * y;
                let inner = p.clamp(Vec3::splat(-0.44), Vec3::splat(0.44));
                let normal = (p - inner).normalize();
                let v = pos.len() as u32;
                pos.push((inner + normal * 0.06).to_array());
                normals.push(normal.to_array());
                if j + 1 < steps.len() && i + 1 < steps.len() {
                    let next = v + steps.len() as u32;
                    triangles.extend([v, v + 1, next, next, v + 1, next + 1]);
                }
            }
        }
    }
    Mesh3d::new(pos, triangles)
        .unwrap()
        .with_normals(normals)
        .unwrap()
}
fn build_mesh(kind: Solid) -> Mesh3d {
    if kind == Solid::Box {
        return rounded_cube();
    }
    let rows = match kind {
        Solid::Cone => 3,
        Solid::Cylinder => 7,
        Solid::Capsule => 33,
        _ => 32,
    };
    grid(MERIDIANS, rows, |u, v| {
        let (s, c) = (TAU * (u - 0.5)).sin_cos();
        let radial = Vec3::new(s, 0., c);
        match kind {
            Solid::Box => unreachable!(),
            Solid::Sphere => {
                let (h, r) = (PI * (v - 0.5)).sin_cos();
                let axis = radial * r + Vec3::Y * h;
                (axis * 0.5, axis)
            }
            Solid::Torus => {
                let (h, r) = (TAU * v).sin_cos();
                let normal = radial * r + Vec3::Y * h;
                (
                    radial * 0.342 + normal * Vec3::new(0.158, 0.5, 0.158),
                    normal * Vec3::new(1., 0.316, 1.),
                )
            }
            Solid::Capsule => {
                let j = (v * 33.).round();
                let sign = if j <= 16. { -1. } else { 1. };
                let (h, r) = ((j - if j <= 16. { 16. } else { 17. }) * PI / 32.).sin_cos();
                (
                    radial * (0.5 * r) + Vec3::Y * (0.25 * sign + h * 0.25),
                    radial * r + Vec3::Y * (2. * h),
                )
            }
            Solid::Cylinder | Solid::Cone => {
                let ring = if kind == Solid::Cylinder {
                    [
                        (0., -0.5, 0., -1.),
                        (0.46, -0.5, 0., -1.),
                        (0.49, -0.49, 0.7, -0.7),
                        (0.5, -0.46, 1., 0.),
                        (0.5, 0.46, 1., 0.),
                        (0.49, 0.49, 0.7, 0.7),
                        (0.46, 0.5, 0., 1.),
                        (0., 0.5, 0., 1.),
                    ][(v * 7.).round() as usize]
                } else {
                    [
                        (0., -0.5, 0., -1.),
                        (0.5, -0.5, 0., -1.),
                        (0.5, -0.5, 1., 0.5),
                        (0., 0.5, 1., 0.5),
                    ][(v * 3.).round() as usize]
                };
                let (radius, y, nx, ny) = ring;
                (radial * radius + Vec3::Y * y, radial * nx + Vec3::Y * ny)
            }
        }
    })
}

pub(crate) fn mesh(kind: Solid) -> Mesh3d {
    static CACHE: [OnceLock<Mesh3d>; 6] = [const { OnceLock::new() }; 6];
    CACHE[kind as usize]
        .get_or_init(|| build_mesh(kind))
        .clone()
}

/// Posed CPU geometry for export and tools that edit individual vertices.
pub fn scene(spec: &Model3d, aspect: f32, seconds: f32) -> Scene3d {
    posed_scene(spec, aspect, seconds, rig_skin::Target::Geometry)
}

/// A viewport scene with shared rest vertices and a per-instance joint palette.
/// Use [scene] when the caller needs the deformed positions directly.
pub fn render_scene(spec: &Model3d, aspect: f32, seconds: f32) -> Scene3d {
    posed_scene(spec, aspect, seconds, rig_skin::Target::Viewport)
}

fn posed_scene(spec: &Model3d, aspect: f32, seconds: f32, target: rig_skin::Target) -> Scene3d {
    let mut stage = bind_scene(spec, aspect, seconds);
    if spec.rig.as_ref().is_none_or(|r| capture_pose(r, r.active)) {
        apply_capture(spec, &mut stage, seconds, target);
    }
    rig_skin::apply(spec, &mut stage.objects, seconds, target);
    stage
}
pub(super) fn radius(spec: &Model3d) -> f32 {
    let target = Vec3::from(spec.camera_target.unwrap_or_default());
    spec.parts
        .iter()
        .filter(|p| !p.hidden)
        .map(|p| (Vec3::from(p.at) - target).length() + 0.501 * Vec3::from(p.size).length())
        .fold(0.0_f32, f32::max)
}

// Measured views refer to the bind pose. A constant, identity clip is
// equivalent to that pose. Never freeze the lighting on a moving joint.
pub(super) fn capture_pose(rig: &op_editor_core::model3d::Rig, clip: usize) -> bool {
    rig.clips.get(clip).is_some_and(|c| {
        c.tracks.iter().all(|track| {
            track.keys.iter().all(|key| {
                key.translation == [0.; 3] && key.rotation == [0.; 3] && key.scale == [1.; 3]
            })
        })
    })
}

// Only apply view-dependent data in the viewport. A GLB export of the
// bind pose must keep relightable materials, independent of the camera.
pub(super) fn apply_capture(
    spec: &Model3d,
    stage: &mut Scene3d,
    seconds: f32,
    target: rig_skin::Target,
) {
    if spec.orthographic_height.is_none() || !spec.softbox || spec.shadows {
        return;
    }
    let yaw = spec.yaw + if spec.spin { seconds * 30. } else { 0. };
    for object in &mut stage.objects {
        let p = &spec.parts[object.id as usize];
        let Some(surface) = &p.surface else { continue };
        let [x, y, z] = p.rotate;
        if x != 0. || z != 0. || p.emission != 0. {
            continue;
        }
        let lit = match target {
            rig_skin::Target::Viewport => surface.viewport_radiance(
                &object.mesh,
                yaw - y,
                spec.pitch,
                spec.light,
                spec.fill_light,
            ),
            rig_skin::Target::Geometry => surface
                .sampled_radiance(yaw - y, spec.pitch, spec.light, spec.fill_light)
                .and_then(|samples| object.mesh.clone().with_radiance(samples).ok()),
        };
        if let Some(mesh) = lit {
            object.mesh = mesh;
        }
    }
}

pub(crate) fn bind_scene(spec: &Model3d, aspect: f32, seconds: f32) -> Scene3d {
    let angle = spec.yaw + if spec.spin { seconds * 30. } else { 0. };
    let (s, c) = angle.to_radians().sin_cos();
    let (v, h) = spec.pitch.to_radians().sin_cos();
    let (lx, lz) = (angle + spec.light).to_radians().sin_cos();
    let fov_y = spec.fov.to_radians();
    let distance = (432. * 18f32.to_radians().tan())
        / ((fov_y * 0.5).tan() * spec.zoom * aspect.clamp(0.01, 1.));
    // The authored geometry fits a centred unit box before scaling. Fit the
    // near plane conservatively so a long-lens camera can distinguish layers
    // of fabric and trim without depth-buffer flicker. Retain clearance for
    // the transient pat deformation and the hand in front of the surface.
    let radius = radius(spec);
    let target = Vec3::from(spec.camera_target.unwrap_or_default());
    let orthographic_height = spec.orthographic_height.map(|height| height / spec.zoom);
    let distance = if orthographic_height.is_some() {
        2. * radius + 256.
    } else {
        distance
    };
    let camera = Camera3d {
        orthographic_height,
        eye: target + Vec3::new(s * h, v, c * h) * distance,
        target,
        near: ((distance - radius) * 0.25).max(0.5),
        far: distance + 5000_f32.max(radius + 1.),
        fov_y,
        ..Default::default()
    };
    let objects = spec
        .parts
        .iter()
        .enumerate()
        .filter(|(_, p)| !p.hidden)
        .map(|(i, p)| {
            let [rx, ry, rz] = p.rotate.map(f32::to_radians);
            let transform = Mat4::from_scale_rotation_translation(
                Vec3::from(p.size),
                Quat::from_euler(EulerRot::XYZ, rx, ry, rz),
                Vec3::from(p.at),
            );
            let [r, g, b] = p.rgb().unwrap_or([120, 120, 120]);
            Object3d::new(
                i as u64,
                super::material3d::material_mesh(p),
                transform,
                Color::rgb_u8(r, g, b),
            )
        })
        .collect();
    Scene3d {
        camera,
        objects,
        light_direction: Vec3::new(lx, 1.15, lz),
        ambient: spec.fill_light,
        softbox: spec.softbox,
        shadow: spec.shadows.then_some((Vec3::ZERO, 160.)),
        ..Default::default()
    }
}

pub fn pick(spec: &Model3d, rect: Rect, point: Point2D) -> Option<usize> {
    scene(
        spec,
        rect.size.x / rect.size.y,
        crate::shader_clock::last_time_seconds(),
    )
    .pick(rect, point)
    .map(|h| h.id as usize)
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    node: &SceneNode,
    rect: Rect,
    zoom: f32,
    raw: &str,
) -> bool {
    let Ok(spec) = Model3d::parse(raw) else {
        return false;
    };
    let time = if spec.spin || spec.rig.as_ref().is_some_and(|r| r.playing) {
        crate::shader_clock::animated_time_seconds()
    } else {
        0.
    };
    let scene = render_scene(&spec, rect.size.x / rect.size.y, time);
    // Preserve normal 2D background fill, opacity, outline and clipping.
    canvas_viewport_overlay::paint_node_fill(cx, node, rect, zoom, node.fill);
    cx.backend.save();
    if let Some(r) = canvas_viewport_overlay::scaled_non_uniform_corner_radii(node, zoom) {
        cx.backend.clip_round_rect_per_corner(rect, r);
    } else if node.corner_radius > 0. {
        cx.backend.clip_round_rect(rect, node.corner_radius * zoom);
    }
    if node.opacity < 1. {
        cx.backend
            .push_composite_layer(rect, node.opacity, ImageBlendMode::Normal);
    }
    let drawn = cx.backend.draw_scene_3d(rect, Arc::new(scene));
    if node.opacity < 1. {
        cx.backend.restore();
    }
    cx.backend.restore();
    canvas_viewport_overlay::paint_node_stroke(cx, node, rect, zoom);
    drawn
}

/// Desktop and browser use the same canvas-local center, even after pan/zoom.
///
/// In a shared session the id comes from the session's `allocator`. A refusal
/// is returned as the notice to show.
pub fn insert(
    state: &mut op_editor_core::EditorState,
    allocator: Option<&mut op_editor_core::DocumentIdAllocator>,
    w: f32,
    h: f32,
) -> Result<(), op_editor_core::CollabNoticeKind> {
    state
        .model_3d_gate()
        .map_err(|reason| reason.notice_kind())?;
    let center = super::host_canvas_geometry::canvas_centre_doc_point(state, w, h);
    let center = (center.x as f64, center.y as f64);
    let created = match allocator {
        Some(ids) => state.create_model_3d_with_allocator(Model3d::default(), center, ids),
        None => state.create_model_3d(Model3d::default(), center),
    };
    if created.is_none() {
        return Err(op_editor_core::CollabNoticeKind::Reject(
            op_editor_core::CollabRejectUiCode::ResourceLimit,
        ));
    }
    state
        .editor_ui
        .set_property_tab(op_editor_core::PropertyTab::Design);
    state.editor_ui.property_panel_scroll.offset = 0.;
    state.tool = op_editor_core::Tool::Select;
    Ok(())
}

/// Invert the same ancestor transforms as the editor's 2D hit test before
/// casting the camera ray into the selected viewport.
pub(super) fn orbit_target(
    state: &op_editor_core::EditorState,
    scene: &crate::layout_scene::LayoutScene,
    path: &[op_editor_core::NodeId],
    x: f32,
    y: f32,
) -> Option<(op_editor_core::NodeId, Option<usize>)> {
    let id = path.last()?;
    let spec =
        op_editor_core::walkers::find_node(state.active_children(), id).and_then(Model3d::read)?;
    let mut point = super::host_canvas_geometry::canvas_doc_point_unclamped(state, x, y);
    let page = scene.active_page()?;
    let mut bounds = Rect::ZERO;
    for key in path {
        let node = page.find(key.as_str())?;
        bounds = node.bounds;
        let rect = node.aggregate_bounds();
        let center = rect.origin + rect.size * 0.5;
        let delta = point - center;
        let (sin, cos) = (-node.rotation).sin_cos();
        let mut local = Point2D::new(delta.x * cos - delta.y * sin, delta.x * sin + delta.y * cos);
        if node.flip_x {
            local.x = -local.x;
        }
        if node.flip_y {
            local.y = -local.y;
        }
        point = center + local;
    }
    Some((id.clone(), pick(&spec, bounds, point)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::model3d::{Control3d, Part};
    #[test]
    fn model3d_mesh_and_ray_test_every_kind() {
        for kind in Solid::ALL {
            let mut spec = Model3d::default();
            spec.parts[0].kind = kind;
            let objects = scene(&spec, 1., 0.).objects;
            assert!(!objects[0].mesh.indices().is_empty());
            assert!(objects[0]
                .mesh
                .positions()
                .iter()
                .flatten()
                .all(|v| v.is_finite()));
            let b = Rect::xywh(15., 43., 300., 300.);
            assert!(
                (0..20).any(|i| pick(&spec, b, Point2D::new(15. + i as f32 * 15., 193.)).is_some()),
                "{kind:?}"
            );
        }
    }
    #[test]
    fn model3d_capture_accepts_rest_but_not_motion_or_unknown_clips() {
        let mut r: op_editor_core::model3d::Rig = serde_json::from_str(
            r#"{"bones":[{"name":"root","pivot":[0,0,0]}],"clips":[{"name":"rest","duration":2,"tracks":[{"bone":0,"keys":[{"time":0},{"time":2}]}]}]}"#,
        ).unwrap();
        assert!(capture_pose(&r, 0));
        assert!(!capture_pose(&r, 1));
        r.clips[0].tracks[0].keys[1].rotation[0] = 1.;
        assert!(!capture_pose(&r, 0));
    }

    #[test]
    fn model3d_parallel_turntable_keeps_native_pixels() {
        let mut model = Model3d {
            orthographic_height: Some(362.),
            pitch: 0.,
            ..Default::default()
        };
        let bounds = Rect::xywh(0., 0., 362., 362.);
        for angle in (0..360).step_by(30) {
            model.yaw = angle as f32;
            let (s, c) = model.yaw.to_radians().sin_cos();
            let cam = scene(&model, 1., 0.).camera;
            for z in [-100., 100.] {
                let world = Vec3::new(c * 62. + s * z, 48., -s * 62. + c * z);
                let pixel = cam.project(bounds, world).unwrap();
                assert!((pixel.x - 243.).abs() < 0.001 && (pixel.y - 133.).abs() < 0.001);
            }
        }
        model.zoom = 2.;
        assert_eq!(scene(&model, 1., 0.).camera.orthographic_height, Some(181.));
        let encoded = serde_json::to_string(&model).unwrap();
        assert_eq!(
            Model3d::parse(&encoded).unwrap().orthographic_height,
            Some(362.)
        );
        model.orthographic_height = Some(0.);
        assert!(model.validate().is_err());
        assert!(!Model3d::default()
            .encode()
            .unwrap()
            .contains("orthographic_height"));
    }

    #[test]
    fn model3d_orbit_target_frames_detail_without_moving_parts() {
        let mut spec = Model3d::default();
        assert!(!spec.encode().unwrap().contains("camera_target"));
        let centre = Vec3::new(-9., 77.2, 4.);
        spec.camera_target = Some(centre.to_array());
        let decoded = Model3d::parse(&serde_json::to_string(&spec).unwrap()).unwrap();
        assert_eq!(decoded.camera_target, spec.camera_target);
        let rect = Rect::xywh(0., 0., 362., 362.);
        for height in [None, Some(31.)] {
            spec.orthographic_height = height;
            for yaw in (0..360).step_by(30) {
                spec.yaw = yaw as f32;
                let frame = scene(&spec, 1., 0.);
                let px = frame.camera.project(rect, centre).unwrap();
                assert!((px.x - 181.).abs() < 0.01 && (px.y - 181.).abs() < 0.01);
                assert_eq!(spec.parts, decoded.parts);
            }
        }
        for x in [f32::NAN, f32::INFINITY, -100_001.] {
            spec.camera_target = Some([0., x, 0.]);
            assert!(spec.validate().is_err());
        }
    }

    #[test]
    fn model3d_long_lens_resolves_layered_surfaces() {
        let mut m = Model3d {
            yaw: 0.,
            pitch: 0.,
            fov: 6.,
            softbox: true,
            ..Default::default()
        };
        let stage = scene(&m, 1., 0.);
        assert!(stage.softbox);
        let c = stage.camera;
        let vp = c.view_projection(1.).unwrap();
        let front = vp.project_point3(Vec3::Z * 70.01);
        let nested = vp.project_point3(Vec3::Z * 70.);
        assert!(nested.z - front.z > 1. / 16_777_216.);
        m.parts[0].size = [1000.; 3];
        m.zoom = 4.;
        m.fov = 80.;
        assert_eq!(scene(&m, 1., 0.).camera.near, 0.5);
        m.change(Control3d::Softbox);
        assert!(!scene(&m, 1., 0.).softbox);
        assert!(!m.encode().unwrap().contains("softbox"));
    }
    #[test]
    fn model3d_depth_pick_and_spin() {
        let mut spec = Model3d {
            yaw: 0.,
            pitch: 0.,
            ..Default::default()
        };
        let mut front = Part::new("front".into(), Solid::Sphere);
        front.at[2] = 92.;
        front.size = [50.; 3];
        spec.parts.push(front);
        assert_eq!(
            pick(&spec, Rect::xywh(0., 0., 200., 200.), Point2D::splat(100.)),
            Some(1)
        );
        spec.change(Control3d::Spin);
        assert_ne!(scene(&spec, 1., 0.).camera, scene(&spec, 1., 1.).camera);
    }
}
