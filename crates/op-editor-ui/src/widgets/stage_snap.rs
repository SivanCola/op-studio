//! Stage ruler snapping. Screen-space attraction never changes the world point.
//! Hover and click resolve independently against the same displayed pose.
use super::super::cad_chrome as chrome;
use super::{
    centered, dot, fitted_text, text_metrics, translate, PaintCx, Rect, Stage, Theme, Vec3, P,
};
use jian_widgets::scene3d::{Object3d, Scene3d};
use op_editor_core::model3d::{Solid, StageSnap as Kind};
use std::cmp::Ordering;

#[path = "stage_snap_mesh.rs"]
mod mesh;
#[cfg(test)]
#[path = "stage_snap_tests.rs"]
mod tests;

const RANGE: f32 = 10.;
pub(super) const LABELS: [&str; 4] = [
    "stage.snapVertex",
    "stage.snapMidpoint",
    "stage.snapCenter",
    "statusbar.focusContent",
];
const ICONS: [&str; 4] = [
    "M5 5h14v14H5z",
    "M12 4l9 16H3z",
    "M12 3a9 9 0 1 1 0 18 9 9 0 1 1 0-18M9 12h6M12 9v6",
    "M3 9V4h5M16 4h5v5M21 15v5h-5M8 20H3v-5M8 9h8v6H8z",
];

pub(super) fn panel_width(full: Rect) -> f32 {
    if full.size.x >= 900. {
        350.
    } else {
        134.
    }
}

fn panel(full: Rect) -> Option<Rect> {
    let y = if full.size.x < 256. { 151. } else { 63. };
    (full.size.x >= 150. && full.size.y >= y + 34.).then(|| {
        Rect::xywh(
            full.origin.x + 10.,
            full.origin.y + y,
            panel_width(full),
            34.,
        )
    })
}

fn button(r: Rect, i: usize) -> Rect {
    if r.size.x > 134. {
        let x = [4., 84., 200., 316., 348.];
        Rect::xywh(
            r.origin.x + x[i],
            r.origin.y + 3.,
            x[i + 1] - x[i] - 4.,
            28.,
        )
    } else {
        centered(r.origin + P::new(19. + 32. * i as f32, 17.), 28., 28.)
    }
}

pub(super) fn in_panel(full: Rect, p: P) -> bool {
    panel(full).is_some_and(|r| r.contains(p))
}

pub(super) fn button_at(full: Rect, p: P) -> Option<(usize, Rect)> {
    let r = panel(full)?;
    (0..LABELS.len())
        .map(|i| (i, button(r, i)))
        .find(|(_, b)| b.contains(p))
}

pub(super) fn paint_panel(stage: &Stage, cx: &mut PaintCx<'_>, full: Rect, t: &Theme) {
    let Some(r) = panel(full) else { return };
    chrome::card(cx, r, t);
    for (i, icon) in ICONS.iter().enumerate() {
        let b = button(r, i);
        let enabled = stage.snap_disabled.get(i).map_or(stage.fitted, |off| !off);
        if enabled || stage.hover == Some(LABELS[i]) {
            cx.backend.fill_round_rect(
                b,
                7.,
                if enabled {
                    t.row_selected_primary
                } else {
                    t.button_hover
                },
            );
        }
        let color = if enabled {
            chrome::accent(t)
        } else {
            t.muted_foreground
        };
        let center = b.origin + b.size * 0.5;
        if b.size.x > 32. {
            let text = translate(stage.locale, LABELS[i]);
            let width = chrome::measure(cx, text).min(b.size.x - 30.);
            chrome::icon(cx, center - P::X * (width * 0.5 + 7.), icon, 18., color);
            chrome::left(
                cx,
                center + P::X * (7. - width * 0.5),
                width + 1.,
                text,
                color,
            );
        } else {
            chrome::icon(cx, center, icon, 18., color);
        }
    }
}

pub(super) fn mark(cx: &mut PaintCx<'_>, at: P, kind: Option<Kind>, hover: bool, t: &Theme) {
    let Some(kind) = kind else {
        dot(cx, at, 5., t.popover);
        dot(cx, at, 3.5, t.primary);
        return;
    };
    let size = if hover { 24. } else { 17. };
    let radius = size * 0.5;
    let origin = at - P::splat(radius);
    dot(cx, at, radius, t.popover);
    cx.backend
        .stroke_svg_path(ICONS[kind as usize], origin, size, t.primary, 2.4);
}

pub(super) struct Target {
    pub world: Vec3,
    pub kind: Kind,
    screen: P,
    nominal: bool,
    distance: f32,
    depth: f32,
}

impl Target {
    fn compare(&self, other: &Self) -> Ordering {
        self.distance
            .total_cmp(&other.distance)
            .then_with(|| self.depth.total_cmp(&other.depth))
            .then_with(|| (self.kind as usize).cmp(&(other.kind as usize)))
    }

    pub(super) fn paint(&self, stage: &Stage, cx: &mut PaintCx<'_>, rect: Rect, t: &Theme) {
        let key = match (self.nominal, self.kind) {
            (true, Kind::Vertex) => "stage.boxVertex",
            (true, Kind::Midpoint) => "stage.boxMidpoint",
            _ => LABELS[self.kind as usize],
        };
        let label = translate(stage.locale, key);
        let w = (text_metrics::measure_chrome(cx.backend, label, 12.) + 18.).min(rect.size.x - 8.);
        if w > 30. && rect.size.y > 60. {
            let local = self.screen - rect.origin;
            let x = (local.x + 17. + w * 0.5).min(rect.size.x - 4. - w * 0.5);
            let y = if local.y < 44. {
                local.y + 29.
            } else {
                local.y - 29.
            };
            let at = rect.origin + P::new(x, y);
            cx.backend
                .fill_round_rect(centered(at, w, 24.), 7., t.primary);
            fitted_text(cx, at, w - 10., label, t.primary_foreground);
        }
        mark(cx, self.screen, Some(self.kind), true, t);
    }
}

// A rounded box has no sharp corners. Use its authored dimensions and
// suppress features for which every adjacent face is turned away.
fn solid_features(kind: Solid, obj: &Object3d, eye: Vec3, mut emit: impl FnMut(Kind, Vec3)) {
    let local_eye = obj.transform.inverse().transform_point3(eye);
    if kind == Solid::Box {
        for x in [-0.5, 0., 0.5] {
            for y in [-0.5, 0., 0.5] {
                for z in [-0.5, 0., 0.5] {
                    let p = Vec3::new(x, y, z);
                    if (p * local_eye).max_element() <= 0.25 {
                        continue;
                    }
                    match p.to_array().iter().filter(|&&v| v == 0.).count() {
                        0 => emit(Kind::Vertex, p),
                        1 => emit(Kind::Midpoint, p),
                        _ => {}
                    }
                }
            }
        }
        return;
    }
    if kind == Solid::Cone {
        emit(Kind::Vertex, Vec3::Y * 0.5);
    }
    // A non-uniformly stretched rim is an ellipse, not a circle.
    let x = obj.transform.transform_vector3(Vec3::X);
    let z = obj.transform.transform_vector3(Vec3::Z);
    let eps = x.length_squared().max(z.length_squared()) * 1e-5;
    if (x.length_squared() - z.length_squared()).abs() > eps || x.dot(z).abs() > eps {
        return;
    }
    match kind {
        Solid::Cylinder | Solid::Cone if local_eye.y < -0.5 => emit(Kind::Center, -Vec3::Y * 0.5),
        Solid::Cylinder if local_eye.y > 0.5 => emit(Kind::Center, Vec3::Y * 0.5),
        Solid::Torus => emit(Kind::Center, Vec3::ZERO),
        _ => {}
    }
}

pub(super) fn target(stage: &Stage, scene: &Scene3d, rect: Rect, pointer: P) -> Option<Target> {
    if !rect.contains(pointer) || stage.snap_disabled.iter().all(|&off| off) {
        return None;
    }
    let camera = &scene.camera;
    let vp = camera.view_projection(rect.size.x / rect.size.y)?;
    let mut nearby = Vec::new();
    for obj in &scene.objects {
        if !obj.is_affine() || obj.mesh.opacity() <= 0. {
            continue;
        }
        let Some(part) = stage.spec.parts.get(obj.id as usize) else {
            continue;
        };
        let nominal = part.surface.is_none() && part.kind == Solid::Box;
        let mut offer = |kind: Kind, local: Vec3| {
            if stage.snap_disabled[kind as usize] {
                return;
            }
            let world = obj.transform.transform_point3(local);
            let ndc = vp.project_point3(world);
            if !(0.0..=1.).contains(&ndc.z) || ndc.x.abs() > 1. || ndc.y.abs() > 1. {
                return;
            }
            let screen = rect.origin + P::new(1. + ndc.x, 1. - ndc.y) * rect.size * 0.5;
            let distance = screen.distance_squared(pointer);
            if distance <= RANGE * RANGE {
                nearby.push(Target {
                    world,
                    kind,
                    screen,
                    nominal,
                    distance,
                    depth: world.distance(camera.eye),
                });
            }
        };
        // The displayed coordinates of a blended skin can differ from all
        // nominal features. Never offer its undeformed construction points.
        let deformed = part.skin.as_ref().is_some_and(|skin| !skin.rigid())
            || stage
                .transport
                .as_ref()
                .is_some_and(|p| p.binding.is_some());
        if part.surface.is_some() {
            mesh::features(obj, &mut offer);
        } else if !deformed {
            solid_features(part.kind, obj, camera.eye, offer);
        }
    }

    // Check visibility on the candidate's ray, not the cursor's. This allows
    // acquisition just outside a silhouette or in the opening of a ring.
    nearby.sort_unstable_by(Target::compare);
    // Thin stock can project a front corner and the midpoint of a short
    // thickness edge only a pixel apart. Prefer the near side in that case.
    let closest = nearby.first()?.distance.sqrt();
    let tied = nearby.partition_point(|hit| hit.distance <= (closest + 3.).powi(2));
    nearby[..tied].sort_unstable_by(|a, b| a.depth.total_cmp(&b.depth).then_with(|| a.compare(b)));
    // Each visibility ray visits all triangles. Bound work on dense,
    // completely obscured meshes rather than testing every hidden vertex.
    let triangles = scene
        .objects
        .iter()
        .map(|o| o.mesh.indices().len() / 3)
        .sum::<usize>();
    let rays = (1_200_000 / triangles.max(1)).clamp(2, 32);
    nearby.into_iter().take(rays).find(|candidate| {
        scene.pick(rect, candidate.screen).is_none_or(|hit| {
            hit.position.distance(camera.eye) + candidate.depth * 1e-5 >= candidate.depth
        })
    })
}
