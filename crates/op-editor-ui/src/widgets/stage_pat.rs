//! Transient soft contact. All geometry is derived from the resting scene on
//! each frame. The animation neither enters undo history nor changes a mesh
//! held by the stage cache or by an export.
use super::model3d;
use crate::{Color, Rect};
use jian_widgets::scene3d::{Camera3d, Hit3d, Mat3, Mat4, Object3d, Quat, Scene3d, Vec3};
use op_editor_core::{
    model3d::{Model3d, Solid, StagePat, StageTool},
    EditorState,
};

const MAX_CONTACTS: usize = 4;
const DURATION: f32 = 1.21;
const IMPACT: f32 = 0.074;

pub(super) fn active(state: &EditorState) -> Vec<StagePat> {
    let now = crate::shader_clock::last_time_seconds();
    if state.editor_ui.stage.tool != StageTool::Pat {
        return Vec::new();
    }
    state
        .editor_ui
        .stage
        .pats
        .iter()
        .filter(|p| p.root == state.selection.anchor && (0.0..DURATION).contains(&(now - p.start)))
        .cloned()
        .collect()
}
pub(super) fn strike(
    state: &mut EditorState,
    spec: &Model3d,
    camera: &Camera3d,
    r: Rect,
    hit: Hit3d,
    time: f32,
) {
    let Some(part) = spec.parts.get(hit.id as usize) else {
        return;
    };
    if part.locked || part.hidden {
        return;
    }
    let forward = (camera.target - camera.eye).normalize_or_zero();
    let span = camera.vertical_span_at(hit.position);
    let width = span * (r.size.x / r.size.y).min(1.0);
    let radius = (0.225 * width).min(Vec3::from(part.size).max_element() * 0.56);
    if !radius.is_finite() || radius <= 0.0 {
        return;
    }
    let root = state.selection.anchor.clone();
    let taps = &mut state.editor_ui.stage.pats;
    taps.retain(|p| p.root == root && (0.0..DURATION).contains(&(time - p.start)));
    if taps.len() >= MAX_CONTACTS {
        taps.remove(0);
    }
    let side = if (hit.position - camera.target).dot(forward.cross(camera.up)) < 0.0 {
        -1.0
    } else {
        1.0
    };
    taps.push(StagePat {
        root,
        part: part.id.clone(),
        position: hit.position.into(),
        normal: hit.normal.into(),
        radius,
        start: time,
        side,
    });
}

fn ease(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

// Displacement of a damped spring with a smooth contact ramp. Use absolute
// frame time: sleeping or dropping frames cannot inject energy into the mesh.
fn response(t: f32) -> f32 {
    if !(0.0..DURATION).contains(&t) {
        return 0.0;
    }
    if t < IMPACT {
        return ease(t / IMPACT);
    }
    let s = t - IMPACT;
    let (sin, cos) = (s * 24.5).sin_cos();
    (cos + 0.245 * sin) * (-6.0 * s).exp() * ease((DURATION - t) / 0.16)
}

// The pressure wave dies out quickly. A broader, slower mode follows the
// downward momentum of the hand, then springs back past the rest position.
fn follow_through(hit: &StagePat, age: f32) -> Vec3 {
    let t = (age - 0.036).max(0.);
    let axis = Vec3::new(hit.side * 0.18, -1., 0.) - Vec3::from(hit.normal) * 0.35;
    let amplitude = 0.337 * hit.radius * (16.5 * t).sin() * (-3.97 * t).exp();
    axis * (amplitude * ease((DURATION - age) / 0.20))
}

struct Wave {
    center: Vec3,
    dir: Vec3,
    radius_sq: f32,
    amplitude: f32,
    sway: Vec3,
}
impl Wave {
    fn new(hit: &StagePat, age: f32) -> Self {
        Self {
            center: hit.position.into(),
            dir: hit.normal.into(),
            radius_sq: hit.radius.powi(2),
            amplitude: response(age) * 0.187 * hit.radius,
            sway: follow_through(hit, age),
        }
    }
    fn sample(&self, p: Vec3, shift: &mut Vec3, jac: &mut Mat3) {
        let d = p - self.center;
        let q = d.length_squared() / self.radius_sq;
        const SPREAD_SQ: f32 = 3.78;
        if q >= SPREAD_SQ {
            return;
        }
        let broad = 1. - q / SPREAD_SQ;
        *shift += self.sway * broad.powi(3);
        let mut slope = self.sway * (-3. * broad * broad / SPREAD_SQ);
        if q < 1. {
            // A compressed patch pushes up a small annulus around the palm.
            let w = 1.0 - q;
            *shift -= self.dir * (self.amplitude * w.powi(3) * (1. - 5. * q));
            slope -= self.dir * (self.amplitude * w * w * (20. * q - 8.));
        }
        let grad = d * (2. / self.radius_sq);
        *jac += Mat3::from_cols(slope * grad.x, slope * grad.y, slope * grad.z);
    }
}
fn deform(object: &mut Object3d, waves: &[Wave]) {
    let original = &object.mesh;
    let basis = Mat3::from_mat4(object.transform);
    let inverse = basis.inverse();
    if !inverse.is_finite() {
        return;
    }
    let mut positions = Vec::with_capacity(original.positions().len());
    let mut normals = original.normals().map(|ns| ns.to_vec());
    let mut changed = false;
    for (i, &v) in original.positions().iter().enumerate() {
        let pt = object.transform.transform_point3(v.into());
        let mut shift = Vec3::ZERO;
        let mut jac = Mat3::IDENTITY;
        for w in waves {
            w.sample(pt, &mut shift, &mut jac);
        }
        if shift == Vec3::ZERO {
            positions.push(v);
            continue;
        }
        changed = true;
        positions.push((Vec3::from(v) + inverse * shift).to_array());
        if let Some(ns) = &mut normals {
            // Cofactors transform normals for a non-uniform deformation.
            let n = inverse.transpose() * Vec3::from(ns[i]);
            let world = jac.y_axis.cross(jac.z_axis) * n.x
                + jac.z_axis.cross(jac.x_axis) * n.y
                + jac.x_axis.cross(jac.y_axis) * n.z;
            if let Some(out) = (basis.transpose() * world).try_normalize() {
                ns[i] = out.to_array();
            }
        }
    }
    if !changed {
        return;
    }
    let Ok(mut mesh) = original.clone().with_positions(positions) else {
        return;
    };
    if let Some(ns) = normals {
        let Ok(shaded) = mesh.with_normals(ns) else {
            return;
        };
        mesh = shaded;
    }
    object.mesh = mesh;
}

pub(super) fn animate(scene: &mut Scene3d, spec: &Model3d, pats: &[StagePat], now: f32) {
    let mut current = None;
    for object in &mut scene.objects {
        let Some(part) = spec.parts.get(object.id as usize) else {
            continue;
        };
        if part.locked {
            continue;
        }
        let mut waves = Vec::new();
        for p in pats {
            let age = now - p.start;
            if !(0.0..DURATION).contains(&age) {
                continue;
            }
            let Some(source) = spec
                .parts
                .iter()
                .find(|v| v.id == p.part && !v.locked && !v.hidden)
            else {
                continue;
            };
            // Follow piping and seams when they share the touched part's group.
            if source.id == part.id || (!source.group.is_empty() && source.group == part.group) {
                if current.is_none_or(|(last, _): (&StagePat, f32)| last.start <= p.start) {
                    current = Some((p, age));
                }
                waves.push(Wave::new(p, age));
            }
        }
        if !waves.is_empty() {
            // Bound the stroke when multiple taps coincide.
            let load = waves
                .iter()
                .map(|w| {
                    (w.amplitude.abs() / 0.22).max(w.sway.length() / 0.27) / w.radius_sq.sqrt()
                })
                .sum::<f32>();
            let gain = 1. / load.max(1.);
            for w in &mut waves {
                w.amplitude *= gain;
                w.sway *= gain;
            }
            deform(object, &waves);
        }
    }
    if let Some((last, age)) = current {
        glove(scene, last, age);
    }
}

// The hand is only a stage overlay. It is never added to the author's parts.
fn glove(scene: &mut Scene3d, tap: &StagePat, age: f32) {
    let lift = 1.0 - ease(age / IMPACT) + ease((age - IMPACT - 0.010) / 0.153);
    let fade = ease(age / 0.042) * ease((0.253 - age) / 0.127);
    if fade < 0.015 {
        return;
    }
    let n = Vec3::from(tap.normal);
    let view = (scene.camera.eye - scene.camera.target).normalize();
    let z = (n * 0.65 + view * 0.35).normalize();
    let x = scene.camera.up.cross(z).normalize_or_zero();
    if x.length_squared() < 0.5 {
        return;
    }
    let y = z.cross(x);
    let center = Vec3::from(tap.position)
        + follow_through(tap, age) * (1. - lift)
        + tap.radius
            * (z * (0.155 + lift * 0.62) - n * 0.166 * response(age) + x * tap.side * lift * 0.55
                - y * lift * 0.68);
    let base = Mat4::from_cols(x.extend(0.), y.extend(0.), z.extend(0.), center.extend(1.))
        * Mat4::from_rotation_z(tap.side * (0.37 + lift * 0.2))
        * Mat4::from_rotation_x(-0.48 * lift)
        * Mat4::from_scale(Vec3::new(tap.side, 1., 1.) * (tap.radius * 0.726 * fade));
    let ivory = Color::rgb_u8(255, 239, 211);
    let mut add = |p: [f32; 3], size: [f32; 3], turn: f32, kind: Solid, c: Color| {
        let mat = base
            * Mat4::from_scale_rotation_translation(
                size.into(),
                Quat::from_rotation_z(turn),
                p.into(),
            );
        scene
            .objects
            .push(Object3d::new(u64::MAX, model3d::mesh(kind), mat, c));
    };
    add(
        [0., -0.01, 0.],
        [0.755, 0.84, 0.321],
        0.,
        Solid::Sphere,
        ivory,
    );
    for (x, y, width, turn) in [
        (-0.245, 0.28, 0.189, 0.15),
        (-0.082, 0.317, 0.19, 0.047),
        (0.089, 0.292, 0.18, -0.048),
        (0.243, 0.262, 0.162, -0.19),
    ] {
        add(
            [x, y, 0.],
            [width, 2. * y + 0.192, width * 1.14],
            turn,
            Solid::Capsule,
            ivory,
        );
    }
    add(
        [-0.356, 0.008, 0.026],
        [0.229, 0.523, 0.224],
        0.78,
        Solid::Capsule,
        ivory,
    );
    add(
        [0., -0.358, 0.],
        [0.584, 0.156, 0.333],
        0.,
        Solid::Cylinder,
        Color::rgb_u8(40, 65, 96),
    );
    add(
        [0., -0.441, 0.],
        [0.572, 0.053, 0.327],
        0.,
        Solid::Cylinder,
        Color::rgb_u8(68, 216, 196),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::stage3d::{bar, press, scene_bounds};
    use crate::Point2D as Point;
    fn fixture() -> (EditorState, Rect, Point) {
        let mut state = EditorState::starter();
        let mut spec = Model3d::default();
        spec.parts[0].kind = Solid::Sphere;
        state.create_model_3d(spec, (0., 0.)).unwrap();
        let rect = Rect::xywh(127., 53., 660., 710.);
        let tool = bar(rect)[4];
        assert!(press(&mut state, rect, tool.origin + tool.size * 0.5));
        let r = scene_bounds(rect);
        (state, rect, r.origin + r.size * 0.5)
    }

    #[test]
    fn model3d_pat_is_local_transient_and_non_destructive() {
        let (mut state, rect, center) = fixture();
        let spec = state.stage_spec().unwrap();
        let before = state.history.past.len();
        let r = scene_bounds(rect);
        let aspect = r.size.x / r.size.y;
        let base = model3d::scene(&spec, aspect, 0.);
        let _clock = crate::shader_clock::begin_frame(99);
        assert!(press(&mut state, rect, center));
        assert!(state.editor_ui.model_orbit.is_none());
        let taps = active(&state);
        assert_eq!(taps.len(), 1);
        let t = taps[0].start;
        let mut frame = base.clone();
        animate(&mut frame, &spec, &taps, t + IMPACT);
        let a = &base.objects[0].mesh;
        let b = &frame.objects[0].mesh;
        assert!(frame.objects.len() > 1);
        assert_ne!(a.normals(), b.normals());
        assert_eq!(a.indices(), b.indices());
        let changed = a
            .positions()
            .iter()
            .zip(b.positions())
            .filter(|(a, b)| a != b)
            .count();
        assert!(changed > 0 && changed < a.positions().len());
        let mut rebound = base.clone();
        animate(&mut rebound, &spec, &taps, t + 0.30);
        assert_eq!(rebound.objects.len(), base.objects.len());
        let after = rebound.objects[0].mesh.positions();
        assert!(a
            .positions()
            .iter()
            .zip(b.positions())
            .zip(after)
            .any(|((&orig, &down), &up)| {
                let (orig, down, up) = (Vec3::from(orig), Vec3::from(down), Vec3::from(up));
                (down - orig).dot(up - orig) < -1.0e-8
            }));
        let mut settling = base.clone();
        animate(&mut settling, &spec, &taps, t + 0.43);
        assert_eq!(settling.objects.len(), base.objects.len());
        assert_ne!(settling.objects[0].mesh.positions(), a.positions());
        let mut rest = base.clone();
        animate(&mut rest, &spec, &taps, t + DURATION + 0.1);
        assert_eq!(rest.objects, base.objects);
        assert_eq!(spec, state.stage_spec().unwrap());
        assert_eq!(before, state.history.past.len());
    }
    #[test]
    fn model3d_pat_repeats_are_bounded_and_background_orbits() {
        let (mut state, rect, center) = fixture();
        let _clock = crate::shader_clock::begin_frame(200);
        for _ in 0..11 {
            assert!(press(&mut state, rect, center));
        }
        let taps = active(&state);
        assert_eq!(taps.len(), MAX_CONTACTS);
        assert!(response(IMPACT) > 0.99);
        assert!(response(IMPACT + 0.12) < 0.0);
        assert_eq!(response(DURATION), 0.0);
        assert!(press(&mut state, rect, rect.origin + Point::new(36., 95.)));
        assert!(state.editor_ui.model_orbit.is_some());
        assert_eq!(active(&state).len(), MAX_CONTACTS);
    }
}
