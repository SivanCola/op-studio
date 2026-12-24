//! A transient ruler between surface hits or snapped reference points.
use super::super::cad_chrome as chrome;
use super::{centered, project, snap, translate, PaintCx, Rect, Stage, Theme, Vec3, P};
use jian_widgets::scene3d::Scene3d;
use op_editor_core::model3d::STAGE_UNITS_PER_METER;

pub(super) fn available(stage: &Stage) -> bool {
    !stage.spec.spin && stage.transport.as_ref().is_none_or(|p| !p.playing)
}

fn readout(distance: f32, units: &str) -> String {
    let mm = distance * (1000. / STAGE_UNITS_PER_METER);
    format!("≈ {distance:.2} {units}  ·  {mm:.1} mm (GLB)")
}

fn badge(full: Rect, text_width: f32) -> Option<Rect> {
    // Fit between the snap controls and compass or move below them.
    let desired = text_width + 46.;
    let reserve = 2. * (snap::panel_width(full) + 20.);
    let below = desired > full.size.x - reserve && full.size.y >= 220.;
    let limit = full.size.x - if below { 20. } else { reserve };
    if limit < 48. || full.size.y < 90. {
        return None;
    }
    let width = desired.min(limit);
    let y = if full.size.x < 256. {
        204.
    } else if below {
        166.
    } else {
        80.
    };
    let at = full.origin + P::new(full.size.x * 0.5, y);
    Some(centered(at, width, 30.))
}

// Keep the final value close to the measured line. While choosing the
// second point the prompt stays still, outside the snapping area.
fn beside_segment(full: Rect, bubble: Rect, a: P, b: P) -> Rect {
    let center = (a + b) * 0.5;
    // Project the whole label onto the line normal, including its corners.
    let mut normal = P::new(b.y - a.y, a.x - b.x)
        .try_normalize()
        .unwrap_or(-P::Y);
    if normal.y > 0. || (normal.y == 0. && normal.x < 0.) {
        normal = -normal;
    }
    let offset = normal * (bubble.size.dot(normal.abs()) * 0.5 + 19.);
    for at in [center + offset, center - offset] {
        let candidate = centered(at, bubble.size.x, bubble.size.y);
        let from = candidate.origin - full.origin;
        let to = from + candidate.size;
        let reserved = if full.size.x < 256. { 190. } else { 150. };
        if from.x >= 10.
            && from.y >= reserved
            && to.x <= full.size.x - 10.
            && to.y <= full.size.y - 60.
        {
            return candidate;
        }
    }
    bubble
}

pub(super) fn paint(
    stage: &Stage,
    cx: &mut PaintCx<'_>,
    full: Rect,
    rect: Rect,
    scene: &Scene3d,
    theme: &Theme,
) {
    let camera = &scene.camera;
    let preview = stage
        .pointer
        .filter(|&p| {
            available(stage)
                && !snap::in_panel(full, p)
                && !super::pill(&super::bar(full)).contains(p)
                && !super::rig::on_controls(stage, full, p)
                && super::compass(camera, full)
                    .1
                    .iter()
                    .all(|q| p.distance(*q) > 11.)
        })
        .and_then(|p| snap::target(stage, scene, rect, p));
    let word = |key| translate(stage.locale, key);
    let mut segment = None;
    let label = if !available(stage) {
        word("stage.measurePause").to_owned()
    } else if let Some(ruler) = &stage.ruler {
        let start = Vec3::from(ruler.start);
        let end = ruler
            .end
            .map(Vec3::from)
            .or_else(|| preview.as_ref().map(|hit| hit.world));
        // Project past the viewport edges so zooming in keeps the visible
        // portion of a segment. The canvas already clips the stage.
        let a = project(camera, rect, start);
        let b = end.and_then(|v| project(camera, rect, v));
        if let (Some(a), Some(b)) = (a, b) {
            if ruler.end.is_some() {
                segment = Some((a, b));
            }
            cx.backend.stroke_line(a, b, theme.popover, 4.);
            cx.backend.stroke_line(a, b, theme.primary, 2.);
        }
        if let Some(at) = a {
            snap::mark(cx, at, ruler.snaps[0], false, theme);
        }
        if let Some(at) = b.filter(|_| ruler.end.is_some()) {
            snap::mark(cx, at, ruler.snaps[1], false, theme);
        }
        match end {
            Some(end) => readout(start.distance(end), word("stage.units")),
            None => word("stage.measureEnd").to_owned(),
        }
    } else {
        word("stage.measureStart").to_owned()
    };

    let natural = chrome::measure(cx, &label);
    if let Some(bubble) = badge(full, natural) {
        let bubble = segment.map_or(bubble, |(a, b)| beside_segment(full, bubble, a, b));
        chrome::card(cx, bubble, theme);
        let at = bubble.origin + bubble.size * 0.5;
        let icon = bubble.size.x >= natural + 40.;
        if icon {
            chrome::icon(
                cx,
                bubble.origin + P::new(18., 15.),
                chrome::RULER,
                17.,
                chrome::accent(theme),
            );
            chrome::left(
                cx,
                bubble.origin + P::new(32., 15.),
                bubble.size.x - 40.,
                &label,
                theme.foreground,
            );
        } else {
            super::fitted_text(cx, at, bubble.size.x - 12., &label, theme.foreground);
        }
    }
    if let Some(hit) = preview {
        hit.paint(stage, cx, rect, theme);
    }
    snap::paint_panel(stage, cx, full, theme);
}

#[cfg(test)]
mod tests {
    use super::super::{
        bar, compass, press, rig, scene_bounds, EditorState, Model3d, StageTool, TOOLS,
    };
    use super::*;
    use op_editor_core::model3d::{Control3d, Field3d, Part, Solid};

    fn setup(spec: Model3d) -> (EditorState, Rect) {
        let mut state = EditorState::starter();
        state.create_model_3d(spec, (0., 0.)).unwrap();
        let full = Rect::xywh(91., 35., 780., 650.);
        let button = bar(full)[TOOLS.iter().position(|&t| t == StageTool::Measure).unwrap()];
        assert!(press(&mut state, full, button.origin + button.size * 0.5));
        assert_eq!(state.editor_ui.stage.tool, StageTool::Measure);
        (state, full)
    }

    fn center(full: Rect) -> P {
        let r = scene_bounds(full);
        r.origin + r.size * 0.5
    }

    #[test]
    fn model3d_ruler_badge_avoids_the_compass_on_narrow_stages() {
        for width in [220., 280., 400., 800.] {
            let full = Rect::xywh(240., 40., width, 520.);
            let bubble = badge(full, 208.).unwrap();
            let offset = bubble.origin - full.origin;
            let right = offset.x + bubble.size.x;
            assert!(offset.x >= 10. && right <= width - 10.);
            assert!(offset.y > 147. || right <= width - 106.);
            assert!(bubble.size.x >= 200.);
        }
    }

    #[test]
    fn model3d_ruler_result_avoids_toolbar_and_visible_segment() {
        let full = Rect::xywh(240., 40., 944., 860.);
        let fallback = badge(full, 180.).unwrap();
        let p = full.origin + full.size * 0.5;
        let horizontal = beside_segment(full, fallback, p - P::X * 100., p + P::X * 100.);
        assert!(horizontal.origin.y + horizontal.size.y < p.y);
        let vertical = beside_segment(full, fallback, p - P::Y * 100., p + P::Y * 100.);
        assert!(vertical.origin.x > p.x);
        let diagonal = beside_segment(full, fallback, p - P::splat(75.), p + P::splat(75.));
        let corner = diagonal.origin + P::Y * diagonal.size.y - p;
        assert!(corner.y < corner.x);
        let offscreen = beside_segment(full, fallback, P::ZERO, P::X * 10.);
        assert_eq!(offscreen.origin, fallback.origin);
    }

    #[test]
    fn model3d_ruler_measures_world_distance_across_parts_without_editing() {
        // The two front faces differ by 30 units in X and 40 in Z.
        let block = |id: &str, x, z| {
            let mut p = Part::new(id.into(), Solid::Box);
            p.size = [16., 40., 20.];
            p.at = [x, 0., z];
            p
        };
        let mut hidden = block("hidden", -15., 60.);
        hidden.hidden = true;
        let mut front = block("front", 15., 30.);
        front.locked = true;
        let (mut state, full) = setup(Model3d {
            yaw: 0.,
            pitch: 0.,
            parts: vec![
                block("back", -15., -10.),
                block("occluded", 15., -30.),
                front,
                hidden,
            ],
            ..Model3d::default()
        });
        let before = serde_json::to_vec(&state.doc).unwrap();
        let export = crate::glb_export::selected(&state).unwrap();
        let history = state.history.past.len();
        let revision = state.document_revision();
        let r = scene_bounds(full);
        for (i, point) in [Vec3::new(-15., 0., 0.), Vec3::new(15., 0., 40.)]
            .into_iter()
            .enumerate()
        {
            let stage = Stage::new(&state).unwrap();
            let camera = rig::scene(&stage, r, 0.).camera;
            assert!(stage.handles(&camera, r).is_empty());
            let screen = camera.project(r, point).unwrap();
            assert!(press(&mut state, full, screen));
            let ruler = state.stage_ruler().unwrap();
            assert_eq!(ruler.end.is_some(), i == 1);
            assert!(Vec3::from(ruler.end.unwrap_or(ruler.start)).distance(point) < 0.001);
            assert!(state.zoom_stage(100.));
        }
        let ruler = state.stage_ruler().unwrap();
        let distance = Vec3::from(ruler.start).distance(ruler.end.unwrap().into());
        assert_eq!(
            readout(distance, "units"),
            "≈ 50.00 units  ·  500.0 mm (GLB)"
        );
        assert!(state.editor_ui.model_orbit.is_none());
        assert_eq!(serde_json::to_vec(&state.doc).unwrap(), before);
        assert_eq!(crate::glb_export::selected(&state).unwrap(), export);
        assert_eq!(state.history.past.len(), history);
        assert_eq!(state.document_revision(), revision);
        // A third hit starts a fresh measurement.
        let other = Vec3::new(15., 6., 40.);
        let camera = rig::scene(&Stage::new(&state).unwrap(), r, 0.).camera;
        assert!(press(&mut state, full, camera.project(r, other).unwrap()));
        let ruler = state.stage_ruler().unwrap();
        assert!(ruler.end.is_none());
        assert!(Vec3::from(ruler.start).distance(other) < 0.001);
    }

    #[test]
    fn model3d_ruler_follows_the_camera_and_expires_on_edits_or_tool_changes() {
        let (mut state, full) = setup(Model3d::default());
        let point = center(full);
        assert!(press(&mut state, full, point));
        let start = state.stage_ruler().unwrap().start;
        let scene = rig::scene(&Stage::new(&state).unwrap(), scene_bounds(full), 0.);
        let axis = compass(&scene.camera, full).1[2];
        assert!(press(&mut state, full, axis));
        assert_eq!(state.stage_ruler().unwrap().start, start);
        let bg = full.origin + P::new(10., 130.);
        assert!(press(&mut state, full, bg));
        assert!(state.preview_model_orbit(bg.x + 20., bg.y));
        assert!(state.finish_model_orbit());
        assert_eq!(state.stage_ruler().unwrap().start, start);
        assert!(state.edit_stage_field(Field3d::Orbit, "45"));
        assert!(state.edit_stage_field(Field3d::Zoom, "115"));
        assert_eq!(state.stage_ruler().unwrap().start, start);
        assert!(state.change_selected_model_3d(Control3d::Move(0, 1)));
        assert!(state.stage_ruler().is_none());
        assert!(press(&mut state, full, point));
        assert!(state.stage_ruler().is_some());
        let tool = bar(full)[0];
        assert!(press(&mut state, full, tool.origin + tool.size * 0.5));
        assert!(state.stage_ruler().is_none());
    }

    #[test]
    fn model3d_ruler_does_not_reappear_after_switching_layers() {
        let (mut state, full) = setup(Model3d::default());
        let first = state.selection.anchor.clone();
        let second = state
            .create_model_3d(Model3d::default(), (400., 0.))
            .unwrap();
        state.set_single_selection(first.clone());
        state.editor_ui.stage.tool = StageTool::Measure;
        assert!(press(&mut state, full, center(full)));
        assert!(state.stage_ruler().is_some());
        state.set_single_selection(second);
        assert!(state.stage_ruler().is_none());
        state.set_single_selection(first);
        assert!(state.stage_ruler().is_none());
    }

    #[test]
    fn model3d_ruler_skips_motion_and_clears_on_exit() {
        let (mut state, full) = setup(Model3d {
            spin: true,
            ..Model3d::default()
        });
        assert!(press(&mut state, full, center(full)));
        assert!(state.stage_ruler().is_none());
        assert!(state.change_selected_model_3d(Control3d::Spin));
        assert!(press(&mut state, full, center(full)));
        assert!(state.stage_ruler().is_some());
        assert!(state.close_stage());
        assert!(state.stage_ruler().is_none());
    }
}
