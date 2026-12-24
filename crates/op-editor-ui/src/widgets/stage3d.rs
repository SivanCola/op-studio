//! Full editor-only stage for the selected layer. Painting and picking use
//! one perspective camera and the same screen-space handle segments.
use super::{model3d, text_metrics, PaintCx};
use crate::{Color, Point2D as P, Rect, TextLayout, Theme};
use jian_widgets::scene3d::{Camera3d, Quat, Vec3};
use op_editor_core::{
    model3d::{AxisDrag, Model3d, StageTool},
    EditorState, Locale,
};
use op_i18n::translate;
use std::{f32::consts::TAU, sync::Arc};

#[path = "stage_pat.rs"]
mod pat;
#[path = "stage_rig.rs"]
mod rig;
#[path = "stage_ruler.rs"]
mod ruler;
#[path = "stage_snap.rs"]
mod snap;
const TOOLS: [StageTool; 6] = [
    StageTool::Move,
    StageTool::Rotate,
    StageTool::Scale,
    StageTool::View,
    StageTool::Pat,
    StageTool::Measure,
];
const BUTTONS: usize = TOOLS.len() + 1;
const XYZ: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];
const LABEL: [&str; 3] = ["X", "Y", "Z"];
fn color(i: usize) -> Color {
    let [r, g, b] = [[234, 68, 82], [26, 174, 105], [50, 127, 255]][i];
    Color::rgb_u8(r, g, b)
}
fn centered(p: P, w: f32, h: f32) -> Rect {
    Rect {
        origin: p - P::new(w, h) * 0.5,
        size: P::new(w, h),
    }
}
fn dot(cx: &mut PaintCx<'_>, p: P, r: f32, c: Color) {
    cx.backend
        .fill_round_rect(centered(p, r * 2., r * 2.), r, c);
}
fn text(cx: &mut PaintCx<'_>, at: P, s: &str, c: Color) {
    let w = text_metrics::measure_chrome(cx.backend, s, 12.);
    let t = TextLayout::single_run(s, "system-ui", 12., c.to_jian(), P::ZERO);
    cx.backend.draw_text(&t, at + P::new(-w * 0.5, 4.));
}
/// [`text`] for a control of fixed width: long translations shrink first and
/// are cut only when that is not enough.
fn fitted_text(cx: &mut PaintCx<'_>, at: P, width: f32, s: &str, c: Color) {
    let natural = text_metrics::measure_chrome(cx.backend, s, 12.);
    let size = (12. * width / natural.max(1.)).clamp(9., 12.);
    let s = crate::util::ellipsize_to_width(s, width.max(0.), |v| {
        text_metrics::measure_chrome(cx.backend, v, size)
    });
    let w = text_metrics::measure_chrome(cx.backend, &s, size);
    let t = TextLayout::single_run(&s, "system-ui", size, c.to_jian(), P::ZERO);
    cx.backend.draw_text(&t, at + P::new(-w * 0.5, size / 3.));
}
// Reserve a band for the manipulator palette. The exact same adjusted
// viewport must be used by the camera, the gizmos, and the picking ray.
fn scene_bounds(rect: Rect) -> Rect {
    let inset = (rect.size.y * 0.075).min(56.);
    Rect::xywh(
        rect.origin.x,
        rect.origin.y + inset,
        rect.size.x,
        rect.size.y - inset,
    )
}

const LABELS: [&str; BUTTONS] = [
    "stage.move",
    "stage.rotate",
    "stage.scale",
    "stage.orbit",
    "stage.pat",
    "stage.measure",
    "stage.exit",
];
const PART_LABELS: [&str; 4] = [
    "stage.previous",
    "stage.next",
    "stage.visible",
    "stage.lock",
];
pub(super) fn part_hint(c: op_editor_core::model3d::Control3d) -> Option<&'static str> {
    use op_editor_core::model3d::Control3d::*;
    Some(
        PART_LABELS[match c {
            Previous => 0,
            Next => 1,
            Visibility => 2,
            Lock => 3,
            _ => return None,
        }],
    )
}
pub(super) fn hint_label(key: &str, locale: Locale) -> Option<&'static str> {
    let key = LABELS
        .iter()
        .chain(&PART_LABELS)
        .chain(&snap::LABELS)
        .find(|label| **label == key)?;
    Some(translate(locale, key))
}
fn bar(rect: Rect) -> [Rect; BUTTONS] {
    let step = ((rect.size.x - 22.) / BUTTONS as f32).clamp(16., 40.);
    let side = (step - 4.).min(34.);
    let x = rect.origin.x + (rect.size.x - BUTTONS as f32 * step - 8.) * 0.5;
    std::array::from_fn(|i| {
        centered(
            P::new(
                x + (i as f32 + 0.5) * step + if i == TOOLS.len() { 8. } else { 0. },
                rect.origin.y + 34.,
            ),
            side,
            side,
        )
    })
}
fn pill(buttons: &[Rect; BUTTONS]) -> Rect {
    let a = buttons[0];
    Rect {
        origin: a.origin - P::splat(5.),
        size: buttons[TOOLS.len()].origin - a.origin + a.size + P::splat(10.),
    }
}
pub(super) fn hint_at(
    rect: Rect,
    p: P,
    mode: StageTool,
) -> Option<(&'static str, Rect, Option<&'static str>)> {
    if mode == StageTool::Measure {
        if let Some((i, button)) = snap::button_at(rect, p) {
            return Some((snap::LABELS[i], button, None));
        }
    }
    let buttons = bar(rect);
    let i = buttons.iter().position(|r| r.contains(p))?;
    Some((LABELS[i], buttons[i], (i == TOOLS.len()).then_some("Esc")))
}
fn palette(
    cx: &mut PaintCx<'_>,
    rect: Rect,
    theme: &Theme,
    mode: StageTool,
    hover: Option<&'static str>,
) {
    let buttons = bar(rect);
    let outer = pill(&buttons);
    let shade = Color {
        r: 0.,
        g: 0.,
        b: 0.,
        a: if theme.card.r > 0.5 { 0.06 } else { 0.19 },
    };
    cx.backend.fill_round_rect(
        Rect {
            origin: outer.origin + P::new(0., 2.),
            ..outer
        },
        13.,
        shade,
    );
    cx.backend.fill_round_rect(outer, 13., theme.popover);
    cx.backend.stroke_round_rect(outer, 13., theme.border, 1.);
    let last = buttons[TOOLS.len() - 1];
    let mark = (last.origin.x + last.size.x + buttons[TOOLS.len()].origin.x) * 0.5;
    cx.backend.fill_rect(
        Rect::xywh(mark, center_y(outer) - 10., 1., 20.),
        theme.border,
    );
    // Distinct silhouettes for translate, rotate, scale, orbit, pat, measure and leave.
    let paths: [&str; BUTTONS] = [
        "M12 3v18M3 12h18M9 6l3-3 3 3M9 18l3 3 3-3M6 9l-3 3 3 3M18 9l3 3-3 3",
        "M3 4v6h6M3 10a9 9 0 1 1 2.3 8.2",
        "M3 13h8v8H3zM14 3h7v7M20 4l-9 9M4 10V4h6M14 20h6v-6",
        "M12 9a3 3 0 1 0 0 6a3 3 0 0 0 0-6M6 5a2 2 0 1 0 0 4a2 2 0 0 0 0-4M18 15a2 2 0 1 0 0 4a2 2 0 0 0 0-4M8 4A9 9 0 0 1 21 14M16 20A9 9 0 0 1 3 10",
        "M7 12V5.5a1.5 1.5 0 0 1 3 0V11V3.5a1.5 1.5 0 0 1 3 0V11V5a1.5 1.5 0 0 1 3 0v7V8a1.5 1.5 0 0 1 3 0v7a7 7 0 0 1-7 7c-3 0-4.5-1.5-6-4l-3-5a1.6 1.6 0 0 1 2.5-2L7 13Z",
        "M2 15L15 2l7 7L9 22zM6 11l3 3M9 8l2 2M12 5l3 3",
        "M10 4H5a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h5M10 12h11M16 7l5 5-5 5",
    ];
    for (i, b) in buttons.iter().enumerate() {
        let active = TOOLS.get(i) == Some(&mode);
        let hovered = hover == Some(LABELS[i]);
        if active || hovered {
            cx.backend.fill_round_rect(
                *b,
                8.,
                if active {
                    theme.primary
                } else {
                    theme.button_hover
                },
            );
        }
        let side = 20f32.min(b.size.x - 3.);
        let color = if active {
            theme.primary_foreground
        } else if i == TOOLS.len() {
            theme.muted_foreground
        } else {
            theme.foreground
        };
        cx.backend.stroke_svg_path(
            paths[i],
            b.origin + (b.size - P::splat(side)) * 0.5,
            side,
            color,
            1.7,
        );
    }
}
fn center_y(r: Rect) -> f32 {
    r.origin.y + r.size.y * 0.5
}
fn project(camera: &Camera3d, rect: Rect, v: Vec3) -> Option<P> {
    let m = camera.view_projection(rect.size.x / rect.size.y)?;
    let q = m.project_point3(v);
    if !(0.0..=1.).contains(&q.z) || !q.is_finite() {
        return None;
    }
    Some(rect.origin + P::new(1. + q.x, 1. - q.y) * rect.size * 0.5)
}
fn compass(c: &Camera3d, r: Rect) -> (P, [P; 3]) {
    let origin = r.origin + P::new(r.size.x - 58., 99.);
    let z = (c.eye - c.target).normalize();
    let x = c.up.cross(z).normalize();
    let y = z.cross(x);
    (
        origin,
        XYZ.map(|v| origin + P::new(x.dot(v), -y.dot(v)) * 37.),
    )
}
struct Handle {
    axis: usize,
    points: Vec<P>,
    units: f32,
}
impl Handle {
    fn closest(&self, p: P) -> Option<(f32, P)> {
        self.points
            .windows(2)
            .filter_map(|s| {
                let delta = s[1] - s[0];
                let dir = delta.try_normalize()?;
                let foot = s[0] + dir * (p - s[0]).dot(dir).clamp(0., delta.length());
                let distance = (p - foot).length();
                (distance <= 8.).then_some((distance, dir))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
    }
}
pub struct Stage {
    transport: Option<op_editor_core::model3d::RigPreview>,
    spec: Model3d,
    mode: StageTool,
    pats: Vec<op_editor_core::model3d::StagePat>,
    ruler: Option<op_editor_core::model3d::StageRuler>,
    pointer: Option<P>,
    snap_disabled: [bool; 3],
    fitted: bool,
    locale: Locale,
    hover: Option<&'static str>,
}
impl Stage {
    pub fn new(state: &EditorState) -> Option<Self> {
        let mut spec = state.stage_spec()?;
        let ui = &state.editor_ui.stage;
        spec.zoom = if let Some(offset) = ui.ruler_fit {
            // Fit the bounding sphere independently of the serialized zoom cap.
            // A parallel projection uses its physical span, not the lens angle.
            let half_span = match spec.orthographic_height {
                Some(height) => height * 0.5,
                None => 432. * 18_f32.to_radians().tan() * (spec.fov.to_radians() * 0.5).cos(),
            };
            half_span * 0.85 * offset.exp() / model3d::radius(&spec).max(1.)
        } else {
            let inset = if spec.orthographic_height.is_some() {
                1.
            } else {
                0.86
            };
            (spec.zoom * inset * ui.wheel_zoom.exp()).clamp(0.05, 4.)
        };
        let transport = rig::transport(state, &spec);
        Some(Self {
            transport,
            spec,
            mode: state.editor_ui.stage.tool,
            pats: pat::active(state),
            ruler: state.stage_ruler().cloned(),
            pointer: state.editor_ui.stage.ruler_pointer.map(P::from),
            snap_disabled: state.editor_ui.stage.snap_disabled,
            fitted: ui.ruler_fit.is_some(),
            hover: state.editor_ui.control_hint.map(|h| h.key),
            locale: state.editor_ui.effective_locale(),
        })
    }
    pub fn label(&self) -> &'static str {
        translate(self.locale, "stage.title")
    }
    fn handles(&self, c: &Camera3d, r: Rect) -> Vec<Handle> {
        let part = &self.spec.parts[self.spec.active];
        if matches!(
            self.mode,
            StageTool::View | StageTool::Pat | StageTool::Measure
        ) || part.locked
            || part.hidden
            || self.spec.spin
            || self
                .transport
                .as_ref()
                .is_some_and(|s| s.playing || s.overlay)
        {
            return vec![];
        }
        let center = Vec3::from(part.at);
        let Some(start) = c.project(r, center) else {
            return vec![];
        };
        let [x, y, z] = part.rotate.map(f32::to_radians);
        let rx = Quat::from_rotation_x(x);
        let rxy = rx * Quat::from_rotation_y(y);
        let local = rxy * Quat::from_rotation_z(z);
        let radius = (r.size.min_element() * 0.09).clamp(38., 72.);
        (0..3)
            .filter_map(|axis| {
                if self.mode == StageTool::Rotate {
                    // XYZ Euler editing rotates about X, Rx Y and Rx Ry Z.
                    let rot = [Quat::IDENTITY, rx, rxy][axis];
                    let a = rot * XYZ[(axis + 1) % 3];
                    let b = rot * XYZ[(axis + 2) % 3];
                    let span = c.vertical_span_at(center);
                    let length = radius * span / r.size.y;
                    let points = (0..=72)
                        .map(|i| {
                            let (s, k) = (TAU * i as f32 / 72.).sin_cos();
                            project(c, r, center + (a * k + b * s) * length)
                        })
                        .collect::<Option<Vec<_>>>()?;
                    Some(Handle {
                        axis,
                        points,
                        units: 57.29578 / radius,
                    })
                } else {
                    let basis = if self.mode == StageTool::Scale {
                        local * XYZ[axis]
                    } else {
                        XYZ[axis]
                    };
                    let delta = project(c, r, center + basis)? - start;
                    let dir = delta.try_normalize()?;
                    let units = 1. / delta.length().max(0.24);
                    let end = start + dir * (radius + 4.);
                    Some(Handle {
                        axis,
                        points: vec![start + dir * 9., end],
                        units,
                    })
                }
            })
            .collect()
    }
    fn grid(&self, cx: &mut PaintCx<'_>, r: Rect, c: &Camera3d, t: &Theme) {
        let floor = self
            .spec
            .parts
            .iter()
            .filter(|p| !p.hidden)
            .map(|p| p.at[1] - p.size[1] * 0.5)
            .reduce(f32::min)
            .unwrap_or(0.);
        let step = 20. / self.spec.zoom;
        for i in -14..=14 {
            for axis in [0, 2] {
                let base = Vec3::Y * floor + XYZ[2 - axis] * i as f32 * step;
                let reach = XYZ[axis] * step * 14.;
                let (Some(a), Some(b)) = (project(c, r, base - reach), project(c, r, base + reach))
                else {
                    continue;
                };
                let mut col = if i == 0 {
                    color(axis)
                } else {
                    t.muted_foreground
                };
                col.a = if i == 0 {
                    0.52
                } else if i % 5 == 0 {
                    0.26
                } else {
                    0.12
                };
                cx.backend.stroke_line(a, b, col, 1.);
            }
        }
    }
    pub fn paint(&self, cx: &mut PaintCx<'_>, r: Rect, t: &Theme) {
        let time = if self.spec.spin || self.transport.as_ref().is_some_and(|s| s.playing) {
            crate::shader_clock::animated_time_seconds()
        } else {
            0.
        };
        let full = r;
        let r = scene_bounds(full);
        let mut scene = rig::scene(self, r, time);
        if !self.pats.is_empty() {
            pat::animate(
                &mut scene,
                &self.spec,
                &self.pats,
                crate::shader_clock::animated_time_seconds(),
            );
        }
        let c = scene.camera;
        let background = if t.background.r > 0.5 {
            Color::rgb_u8(240, 243, 249)
        } else {
            Color::rgb_u8(28, 32, 41)
        };
        cx.backend.fill_rect(full, background);
        self.grid(cx, r, &c, t);
        let scene = Arc::new(scene);
        cx.backend.draw_scene_3d(r, scene.clone());
        let handles = self.handles(&c, r);
        for handle in &handles {
            let col = color(handle.axis);
            for seg in handle.points.windows(2) {
                cx.backend.stroke_line(seg[0], seg[1], col, 2.6);
            }
            if self.mode != StageTool::Rotate {
                let end = handle.points[1];
                let dir = (end - handle.points[0]).normalize();
                if self.mode == StageTool::Scale {
                    cx.backend.fill_round_rect(centered(end, 11., 11.), 2., col);
                } else {
                    for side in [-1., 1.] {
                        let delta = dir.perp() * side * 5. - dir * 10.;
                        cx.backend.stroke_line(end, end + delta, col, 3.);
                    }
                }
                let label = end + dir * 16.;
                dot(cx, label, 9., t.card);
                text(cx, label, LABEL[handle.axis], col);
            }
        }
        let part = &self.spec.parts[self.spec.active];
        if !handles.is_empty() {
            if let Some(center) = c.project(r, part.at.into()) {
                dot(cx, center, 5., t.card);
                dot(cx, center, 3., t.primary);
            }
        }
        if self.mode == StageTool::Measure {
            ruler::paint(self, cx, full, r, &scene, t);
        }
        rig::paint(self, cx, full, r, &c, t, time);
        palette(cx, full, t, self.mode, self.hover);
        let (origin, ends) = compass(&c, full);
        for (i, &p) in ends.iter().enumerate() {
            cx.backend.stroke_line(origin, p, color(i), 2.);
            dot(cx, p, 10., color(i));
            text(cx, p, LABEL[i], Color::rgb_u8(255, 255, 255));
        }
    }
}

/// Use the same stage area on desktop and web, excluding the tool palette.
pub fn measure_cursor(state: &EditorState, p: P, width: f32, height: f32) -> bool {
    if state.editor_ui.stage.tool != StageTool::Measure || !state.stage_active() {
        return false;
    }
    let full = super::host_canvas_geometry::canvas_rect(state, width, height);
    scene_bounds(full).contains(p) && !pill(&bar(full)).contains(p) && !snap::in_panel(full, p)
}

#[cfg(test)]
pub fn press(state: &mut EditorState, r: Rect, p: P) -> bool {
    press_at(state, r, p, 0)
}

pub fn press_at(state: &mut EditorState, r: Rect, p: P, now_ms: u64) -> bool {
    let Some(stage) = Stage::new(state) else {
        return false;
    };
    state.editor_ui.stage.ruler_pointer = None;
    let buttons = bar(r);
    if pill(&buttons).contains(p) {
        if let Some(i) = buttons.iter().position(|b| b.contains(p)) {
            if let Some(tool) = TOOLS.get(i) {
                state.editor_ui.stage.pats.clear();
                state.editor_ui.stage.reset_ruler_view();
                state.editor_ui.stage.tool = *tool;
            } else {
                state.close_stage();
            }
        }
        return true;
    }
    let full = r;
    let r = scene_bounds(full);
    if stage.mode == StageTool::Measure && snap::in_panel(full, p) {
        if let Some((i, _)) = snap::button_at(full, p) {
            let ui = &mut state.editor_ui.stage;
            if let Some(off) = ui.snap_disabled.get_mut(i) {
                *off = !*off;
            } else {
                ui.ruler_fit = ui.ruler_fit.is_none().then_some(0.);
            }
        }
        return true;
    }
    let time = crate::shader_clock::last_time_seconds();
    if rig::press(&stage, state, full, r, p, time) {
        state.editor_ui.stage.ruler = None;
        return true;
    }
    let scene = rig::scene(&stage, r, time);
    let c = scene.camera;
    let root = state.selection.anchor.clone();
    let (_, ends) = compass(&c, full);
    let axis = ends.iter().position(|&q| (q - p).length() <= 11.);
    // Picking is local even in a read-only session. Camera edits keep their
    // normal collaboration gate below.
    if stage.mode == StageTool::Measure && axis.is_none() {
        if !ruler::available(&stage) {
            return true;
        }
        if let Some(hit) = snap::target(&stage, &scene, r, p) {
            state.measure_stage_point(hit.world.into(), Some(hit.kind));
        } else if let Some(hit) = scene.pick(r, p) {
            state.measure_stage_point(hit.position.into(), None);
        } else if state.model_editable(&root) {
            state.begin_model_orbit(root, p.to_array(), None, time);
        }
        return true;
    }
    if let Err(reason) = state.model_3d_gate() {
        let kind = reason.notice_kind();
        state.editor_ui.collab.set_notice(kind, now_ms);
        return true;
    }
    if !state.model_editable(&root) {
        return true;
    }
    if let Some(i) = axis {
        let Some(mut spec) = state.stage_spec() else {
            return false;
        };
        spec.yaw = [90., 0., 0.][i];
        spec.pitch = if i == 1 { 85. } else { 0. };
        spec.spin = false;
        op_editor_core::host_press_transitions::with_doc_history(state, |s| {
            s.set_model_3d(&root, &spec)
        });
        return true;
    }
    if stage.mode == StageTool::Pat {
        if let Some(hit) = scene.pick(r, p) {
            pat::strike(state, &stage.spec, &scene.camera, r, hit, time);
        } else {
            state.begin_model_orbit(root, p.to_array(), None, time);
        }
        return true;
    }
    let part = &stage.spec.parts[stage.spec.active];
    if let Some((_, dir, h)) = stage
        .handles(&c, r)
        .into_iter()
        .filter_map(|h| h.closest(p).map(|(d, dir)| (d, dir, h)))
        .min_by(|a, b| a.0.total_cmp(&b.0))
    {
        let initial = match stage.mode {
            StageTool::Move => part.at,
            StageTool::Rotate => part.rotate,
            StageTool::Scale => part.size,
            StageTool::View | StageTool::Pat | StageTool::Measure => unreachable!(),
        }[h.axis];
        state.begin_axis(
            p.to_array(),
            AxisDrag {
                axis: h.axis,
                tool: stage.mode,
                direction: dir.to_array(),
                initial,
                part: part.id.clone(),
                units_per_pixel: h.units,
            },
            time,
        );
    } else {
        let hit = if stage.mode == StageTool::View {
            None
        } else {
            scene.pick(r, p).map(|h| h.id as usize)
        };
        state.begin_model_orbit(root, p.to_array(), hit, time);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model3d_drag_stage_handles_and_undo_as_one_gesture() {
        let mut state = EditorState::starter();
        state.create_model_3d(Model3d::default(), (0., 0.)).unwrap();
        let r = Rect::xywh(240., 40., 934., 840.);
        for (i, tool) in TOOLS.into_iter().take(3).enumerate() {
            let b = bar(r)[i];
            assert!(press(&mut state, r, b.origin + b.size * 0.5));
            let stage = Stage::new(&state).unwrap();
            assert_eq!(stage.mode, tool);
            let view = scene_bounds(r);
            let c = model3d::scene(&stage.spec, view.size.x / view.size.y, 0.).camera;
            let handles = stage.handles(&c, view);
            assert_eq!(handles.len(), 3);
            for h in &handles {
                let start = h
                    .points
                    .windows(2)
                    .map(|s| (s[0] + s[1]) * 0.5)
                    .find(|&p| handles.iter().filter(|k| k.closest(p).is_some()).count() == 1)
                    .unwrap();
                let dir = h.closest(start).unwrap().1;
                let past = state.history.past.len();
                assert!(press(&mut state, r, start));
                for i in 1..25 {
                    let p = start + dir * (i as f32);
                    assert!(state.move_model_orbit(p.x, p.y));
                }
                state.editor_ui.model_orbit = None;
                let m = state.stage_spec().unwrap();
                let p = &m.parts[0];
                let field = match tool {
                    StageTool::Move => p.at,
                    StageTool::Scale => p.size,
                    StageTool::Rotate => p.rotate,
                    _ => unreachable!(),
                };
                assert!(field[h.axis] > if tool == StageTool::Scale { 140. } else { 0. });
                assert_eq!(state.history.past.len(), past + 1);
                assert!(state.undo());
                assert_eq!(Stage::new(&state).unwrap().spec, stage.spec);
            }
        }
        assert!(state.close_stage());
        assert!(Stage::new(&state).is_none());
    }
}
#[cfg(test)]
mod palette_tests {
    use super::*;
    use crate::widgets::{control_tooltip, host_canvas_geometry};
    #[test]
    fn model3d_stage_palette_hits_and_shows_hints_at_desktop_and_narrow_widths() {
        for w in [810., 1440.] {
            let mut state = EditorState::starter();
            state
                .create_model_3d(Model3d::default(), (100., 100.))
                .unwrap();
            let viewport = P::new(w, 890.);
            let rect = host_canvas_geometry::canvas_rect(&state, w, viewport.y);
            let buttons = bar(rect);
            assert!(rect.contains(pill(&buttons).origin));
            for (i, b) in buttons.iter().enumerate() {
                let point = b.origin + b.size * 0.5;
                control_tooltip::update(&mut state, point, viewport, None, 0, 1000);
                let hint = state.editor_ui.control_hint.unwrap();
                assert_eq!(hint.key, LABELS[i]);
                for locale in [Locale::ZhCn, Locale::ZhTw, Locale::De] {
                    let label = hint_label(hint.key, locale);
                    assert_eq!(label, Some(translate(locale, LABELS[i])));
                    assert_ne!(label, hint_label(hint.key, Locale::EnUs));
                }
                assert!(control_tooltip::visible(&state.editor_ui, 1900));
                assert!(press(&mut state, rect, point));
                if i < TOOLS.len() {
                    assert_eq!(state.editor_ui.stage.tool, TOOLS[i]);
                } else {
                    assert!(!state.stage_active());
                }
                assert!(state.editor_ui.model_orbit.is_none());
            }
        }
    }
}
