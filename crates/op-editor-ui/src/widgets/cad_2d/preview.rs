//! Linked 3D inspection, local to the drawing. Picking uses the same
//! perspective projection and indexed triangles as the renderer.
use super::{chrome, chrome::label, paint::number, PaintCx, Rect, P};
use crate::{widgets::editor_state_ext::translate, Color, Theme};
use jian_widgets::scene3d::{Camera3d, Mat4, Object3d, Scene3d, Vec3};
use op_editor_core::{
    cad_2d::{Board, CadSession, Entity, Object, Plate, PlateMesh, Point, Shape},
    tracked_doc::DocEpoch,
    EditorState, NodeId,
};
use std::{cell::RefCell, rc::Rc, sync::Arc};

pub(super) struct Model {
    pub(super) part: Plate,
    mesh: PlateMesh,
}
struct Cached {
    epoch: DocEpoch,
    id: NodeId,
    model: Option<Rc<Model>>,
}
thread_local! {static LAST:RefCell<Option<Cached>>=const{RefCell::new(None)};}

pub(super) fn model(state: &EditorState, b: &Board) -> Option<Rc<Model>> {
    let epoch = state.doc.epoch();
    LAST.with(|slot| {
        if let Some(entry) = slot
            .borrow()
            .as_ref()
            .filter(|c| c.epoch == epoch && c.id == b.id)
        {
            return entry.model.clone();
        }
        let model = b.plate(state).ok().flatten().and_then(|part| {
            let mesh = part.mesh().ok()?;
            Some(Rc::new(Model { part, mesh }))
        });
        *slot.borrow_mut() = Some(Cached {
            epoch,
            id: b.id.clone(),
            model: model.clone(),
        });
        model
    })
}

struct Viewport {
    card: Rect,
    scene: Rect,
}
impl Viewport {
    fn layout(full: Rect, cad: &CadSession) -> Option<Self> {
        if !cad.view.open || full.size.x < 335. || full.size.y < 360. {
            return None;
        }
        let mut top = super::Panel::layout(full).rect.size.y + 30.;
        let mut w = (full.size.x * 0.305)
            .clamp(280., 458.)
            .min(full.size.x - 82.);
        if cad.part.open {
            let part = super::part::region(full, cad);
            let remaining = full.size.x - (part.origin.x - full.origin.x) - part.size.x - 26.;
            if remaining >= 250. {
                w = w.min(remaining);
            } else {
                top += part.size.y + 12.;
            }
        }
        // The composer occupies the lower left corner on small canvases.
        let bottom = if full.size.x - w < 456. { 122. } else { 54. };
        let h = (0.64 * w + 192.).min(full.size.y - top - bottom);
        if h < 237. {
            return None;
        }
        let card = Rect::xywh(
            full.origin.x + full.size.x - w - 14.,
            full.origin.y + top,
            w,
            h,
        );
        let scene = Rect::xywh(card.origin.x + 8., card.origin.y + 88., w - 16., h - 185.);
        Some(Self { card, scene })
    }
    fn define(&self) -> Rect {
        let c = self.card;
        Rect::xywh(
            c.origin.x + 16.,
            c.origin.y + c.size.y - 64.,
            c.size.x - 32.,
            34.,
        )
    }
    fn button(&self, i: usize) -> Rect {
        let c = self.card;
        if i == 5 {
            return Rect::xywh(c.origin.x + c.size.x - 36., c.origin.y + 7., 28., 28.);
        }
        let step = (c.size.x - 16.) / 5.;
        Rect::xywh(
            c.origin.x + 8. + i as f32 * step,
            c.origin.y + 39.,
            step - 2.,
            44.,
        )
    }
}

fn camera(m: &Model, cad: &CadSession, r: Rect) -> Camera3d {
    let yaw = cad.view.yaw.to_radians();
    let tilt = cad.view.pitch.to_radians();
    let side = Vec3::new(yaw.cos(), yaw.sin(), 0.);
    let up = side.cross(Vec3::Z) * (-tilt.cos()) + Vec3::Z * tilt.sin();
    let direction = side.cross(up);
    let fov = 28_f32.to_radians();
    let tan = (fov * 0.5).tan();
    let aspect = r.size.x / r.size.y;
    let sz = m.part.size();
    let half = Vec3::new(sz.x as f32, sz.y as f32, m.part.thickness as f32) * 0.5;
    let mut dist = 0f32;
    // A tilted bounding box wastes much of the card for round and thin parts.
    // The projected outer wall bounds both faces and every interior cutout.
    for &xyz in m.mesh.walls[0].1.positions() {
        let p = Vec3::from_array(xyz);
        let need = p.dot(up).abs().max(p.dot(side).abs() / aspect);
        dist = dist.max(p.dot(direction) + need * 1.14 / tan);
    }
    Camera3d {
        eye: direction * dist,
        up,
        target: Vec3::ZERO,
        fov_y: fov,
        orthographic_height: None,
        near: dist * 0.001,
        far: dist + half.length() * 2.,
    }
}

fn scene(m: &Model, cad: &CadSession, r: Rect, selected: &NodeId) -> Scene3d {
    let camera = camera(m, cad, r);
    let light = Vec3::new(-0.54, -0.45, 0.78);
    let accent = Color::rgb_u8(247, 145, 45);
    let top = if &m.part.outer.id == selected {
        accent
    } else {
        Color::rgb_u8(111, 177, 230)
    };
    let mut objects = vec![Object3d::new(0, m.mesh.faces.clone(), Mat4::IDENTITY, top)];
    for (index, (id, wall)) in m.mesh.walls.iter().enumerate() {
        let color = if id == selected {
            accent
        } else {
            Color::rgb_u8(62, 124, 193)
        };
        objects.push(Object3d::new(
            index as u64,
            wall.clone(),
            Mat4::IDENTITY,
            color,
        ));
    }
    Scene3d {
        camera,
        objects,
        ambient: 0.46,
        light_direction: light,
        ..Default::default()
    }
}

fn middle(obj: &Object) -> Option<Point> {
    let (lo, hi) = obj.shape.bounds().ok()?;
    Some(lo + (hi - lo) * 0.5)
}
fn project(m: &Model, c: &Camera3d, r: Rect, p: Point) -> Option<P> {
    let q = (p - m.mesh.center).as_vec2();
    c.project(r, Vec3::new(q.x, q.y, m.part.thickness as f32 * 0.5))
}
fn pick(m: &Model, s: &Scene3d, r: Rect, p: P) -> Option<NodeId> {
    // Empty space in the center of a through-cut has no triangle to hit.
    // Offer its projected center as an additional, explicit pick target.
    let nearest = m
        .part
        .cuts
        .iter()
        .filter_map(|o| {
            let point = project(m, &s.camera, r, middle(o)?)?;
            let d = point.distance(p);
            (d <= 7.).then_some((d, o.id.clone()))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, id)) = nearest {
        return Some(id);
    }
    let hit = s.pick(r, p)?;
    m.mesh.walls.get(hit.id as usize).map(|(id, _)| id.clone())
}

pub(super) fn click(state: &mut EditorState, full: Rect, p: P) -> bool {
    let Some(cad) = state.cad.as_ref() else {
        return false;
    };
    let Some(v) = Viewport::layout(full, cad) else {
        return false;
    };
    if !v.card.contains(p) {
        return false;
    }
    if let Some(i) = (0..6).find(|i| v.button(*i).contains(p)) {
        let view = &mut state.cad.as_mut().unwrap().view;
        match i {
            0 => view.yaw = (view.yaw - 15.).rem_euclid(360.),
            1 => view.yaw = (view.yaw + 15.).rem_euclid(360.),
            2 => {
                view.pitch = if view.pitch >= 70. {
                    12.
                } else {
                    view.pitch + 15.
                }
            }
            3 => {
                view.pitch = if view.pitch == 0. { 36. } else { 0. };
                view.yaw = if view.pitch == 0. { 0. } else { -25. };
            }
            4 => {
                view.measure = !view.measure;
                view.anchor = NodeId::NONE;
            }
            _ => view.open = false,
        }
    } else if !cad.part.open
        && v.define().contains(p)
        && cad
            .board(state)
            .is_some_and(|b| matches!(b.plate(state), Ok(None)))
    {
        super::activate(state, super::Button::Part, full);
    } else if v.scene.contains(p) {
        let Some(m) = cad.board(state).and_then(|b| model(state, &b)) else {
            return true;
        };
        let s = scene(&m, cad, v.scene, &state.selection.anchor);
        if let Some(id) = pick(&m, &s, v.scene, p) {
            let cad = state.cad.as_mut().unwrap();
            if cad.view.measure
                && (!cad.view.anchor.is_real() || cad.view.anchor != state.selection.anchor)
            {
                cad.view.anchor = id.clone();
            }
            cad.part.selected = id.clone();
            state.set_single_selection(id);
        }
    }
    true
}

const ICONS: [&str; 6] = [
    "M18 5l-8 7 8 7M6 5v14",
    "M6 5l8 7-8 7M18 5v14",
    "M5 10l7-6 7 6M12 4v16M4 20h16",
    "M4 5h16v14H4zM8 9h8v6H8z",
    chrome::RULER,
    chrome::CLOSE,
];

pub(super) fn region(full: Rect, cad: &CadSession) -> Option<Rect> {
    Viewport::layout(full, cad).map(|v| v.card)
}

pub(super) fn contains(full: Rect, cad: &CadSession, p: P) -> bool {
    Viewport::layout(full, cad).is_some_and(|v| v.card.contains(p))
}

pub(super) fn hint_at(
    full: Rect,
    cad: &CadSession,
    p: P,
) -> Option<(&'static str, Rect, Option<&'static str>)> {
    let v = Viewport::layout(full, cad)?;
    [
        "cad.turnLeft",
        "cad.turnRight",
        "cad.tilt",
        "cad.topView",
        "cad.centerGap",
        "common.close",
    ]
    .into_iter()
    .enumerate()
    .find(|(i, _)| v.button(*i).contains(p))
    .map(|(i, key)| (key, v.button(i), (i == 5).then_some("F6")))
}

fn details(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    cad: &CadSession,
    m: &Model,
    r: Rect,
    camera: &Camera3d,
) -> String {
    let selected = &state.selection.anchor;
    let Some(obj) = m.part.cuts.iter().find(|o| &o.id == selected) else {
        return format!(
            "{} × {} × {} mm",
            number(m.part.size().x),
            number(m.part.size().y),
            number(m.part.thickness)
        );
    };
    let Some(center) = middle(obj) else {
        return String::new();
    };
    let accent = Color::rgb_u8(246, 153, 42);
    if let Some(c) = project(m, camera, r, center) {
        cx.backend
            .stroke_oval(Rect::xywh(c.x - 7., c.y - 7., 14., 14.), accent, 2.);
        if cad.view.measure {
            if let Some(a) = m
                .part
                .cuts
                .iter()
                .find(|o| o.id == cad.view.anchor && &o.id != selected)
                .and_then(middle)
            {
                if let Some(p) = project(m, camera, r, a) {
                    cx.backend.stroke_line(p, c, accent, 2.);
                    return format!(
                        "{} mm    ΔX {}    ΔY {}",
                        number(a.distance(center)),
                        number(center.x - a.x),
                        number(center.y - a.y)
                    );
                }
            }
        }
    }
    let info = if let Shape::Curve(Entity::Circle { radius, .. }) = obj.shape {
        format!("Ø{}", number(2. * radius))
    } else {
        let (l, h) = obj.shape.bounds().unwrap();
        format!("{} × {}", number(h.x - l.x), number(h.y - l.y))
    };
    format!(
        "{info} mm    X {}    Y {}",
        number(center.x),
        number(center.y)
    )
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    full: Rect,
    t: &Theme,
    cad: &CadSession,
) {
    let Some(v) = Viewport::layout(full, cad) else {
        return;
    };
    let Some(b) = cad.board(state) else { return };
    let tr = |key| translate(&state.editor_ui, key);
    let card = v.card;
    let width = card.size.x;
    chrome::card(cx, card, t);
    let primary = chrome::accent(t);
    let start = if width >= 324. {
        chrome::icon(
            cx,
            card.origin + P::new(22., 21.),
            chrome::CUBE,
            19.,
            t.foreground,
        );
        38.
    } else {
        12.
    };
    chrome::heading(
        cx,
        card.origin + P::new(start, 21.),
        v.button(5).origin.x - card.origin.x - start - 2.,
        tr("cad.preview3d"),
        t.foreground,
    );
    for (i, icon) in ICONS.iter().enumerate() {
        let r = v.button(i);
        let selected = (i == 4 && cad.view.measure) || (i == 3 && cad.view.pitch == 0.);
        let hover = cad.pointer.is_some_and(|p| r.contains(P::from_array(p)));
        if selected || hover {
            cx.backend.fill_round_rect(
                r,
                6.,
                if selected {
                    t.row_selected_primary
                } else {
                    t.button_hover
                },
            );
        }
        let center = r.origin + r.size * 0.5;
        let ink = if selected { primary } else { t.foreground };
        if i == 5 {
            chrome::icon(cx, center, icon, 18., ink);
        } else {
            let key = [
                "cad.left",
                "cad.right",
                "cad.angle",
                if cad.view.pitch == 0. {
                    "cad.iso"
                } else {
                    "cad.top"
                },
                "cad.gap",
            ][i];
            chrome::icon(cx, center - P::Y * 9., icon, 17., ink);
            label(cx, center + P::Y * 10., r.size.x, tr(key), ink);
        }
    }
    let r = v.scene;
    let middle = r.origin + r.size * 0.5;
    let background = if t.background.r > 0.5 {
        Color::rgb_u8(234, 242, 252)
    } else {
        Color::rgb_u8(27, 36, 51)
    };
    cx.backend.fill_round_rect(r, 8., background);
    let dot = primary.with_alpha(0.20);
    for row in 0..(r.size.y / 16.) as usize {
        for col in 0..(r.size.x / 16.) as usize {
            let p = r.origin + P::new(col as f32, row as f32) * 16. + P::splat(10.);
            cx.backend.fill_rect(
                Rect {
                    origin: p.round(),
                    size: P::splat(1.),
                },
                dot,
            );
        }
    }
    let Some(m) = model(state, &b) else {
        let hint = if matches!(b.plate(state), Ok(None)) {
            "cad.partFirst"
        } else {
            "cad.meshInvalid"
        };
        let color = if hint == "cad.partFirst" {
            primary
        } else {
            t.destructive
        };
        chrome::icon(cx, middle - P::Y * 12., chrome::CUBE, 24., color);
        label(
            cx,
            middle + P::Y * 16.,
            r.size.x - 10.,
            tr(hint),
            t.foreground,
        );
        let button = v.define();
        let mid = button.origin + button.size * 0.5;
        if hint == "cad.partFirst" && !cad.part.open {
            cx.backend.fill_round_rect(button, 7., t.primary);
            label(
                cx,
                mid,
                button.size.x - 8.,
                tr("cad.makePart"),
                t.primary_foreground,
            );
        } else if cad.part.open {
            label(
                cx,
                mid,
                button.size.x - 8.,
                tr(super::part::prompt(cad)),
                t.muted_foreground,
            );
        }
        return;
    };
    let scene = scene(&m, cad, r, &state.selection.anchor);
    let camera = scene.camera;
    cx.backend.draw_scene_3d(r, Arc::new(scene));
    let info = details(cx, state, cad, &m, r, &camera);
    let pos = |dy| P::new(middle.x, r.origin.y + r.size.y + dy);
    let area = format!("{} mm²", number(m.part.area));
    let volume = format!("{} mm³", number(m.part.area * m.part.thickness));
    let step = (width - 12.) / 3.;
    let columns = [
        ("model3d.size", &info),
        ("cad.area", &area),
        ("cad.volume", &volume),
    ];
    if columns
        .iter()
        .all(|(_, v)| chrome::measure(cx, v) <= step - 12.)
    {
        for (i, (key, s)) in columns.iter().enumerate() {
            let at = pos(17.) + P::X * (i as f32 - 1.) * step;
            if i > 0 {
                let edge = at.x - step * 0.5;
                cx.backend
                    .fill_rect(Rect::xywh(edge.round(), at.y - 5., 1., 30.), t.border);
            }
            label(cx, at, step - 6., tr(key), t.muted_foreground);
            label(cx, at + P::Y * 20., step - 6., s, t.foreground);
        }
    } else {
        // Keep the entire distance or opening readout on a dedicated row.
        label(cx, pos(17.), width - 20., &info, primary);
        label(
            cx,
            pos(37.),
            width - 20.,
            &format!("{area}     {volume}"),
            t.foreground,
        );
    }
    chrome::rule(cx, card, card.size.y - 41., t);
    let note = if cad.view.measure {
        tr("cad.centerGap").to_owned()
    } else {
        m.part.clearance.map_or_else(
            || tr("cad.validSolid").into(),
            |d| {
                format!(
                    "{}   ·   {} {} mm",
                    tr("cad.validSolid"),
                    tr("cad.clearance"),
                    number(d)
                )
            },
        )
    };
    let color = if cad.view.measure {
        primary
    } else {
        chrome::success(t)
    };
    let w = chrome::measure(cx, &note).min(width - 46.);
    let at = pos(75.) - P::X * (w * 0.5 + 11.);
    if cad.view.measure {
        chrome::icon(cx, at, chrome::RULER, 18., color);
    } else {
        cx.backend.fill_oval(
            Rect {
                origin: at - P::splat(7.5),
                size: P::splat(15.),
            },
            color,
        );
        chrome::icon(cx, at, chrome::CHECK, 13., t.popover);
    }
    chrome::left(cx, at + P::X * 16., w + 2., &note, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inspectors_clear_the_toolbar_and_each_other_after_resize() {
        let mut cad = CadSession::new(&EditorState::starter());
        cad.part.open = true;
        cad.part.mode = op_editor_core::cad_2d::PartMode::Size;
        cad.view.open = true;
        for width in [500., 550., 568., 607., 608., 784., 1200.] {
            let full = Rect::xywh(240., 40., width, 860.);
            let part = super::super::part::region(full, &cad);
            let top = super::super::Panel::layout(full).rect;
            let v = Viewport::layout(full, &cad).unwrap();
            assert!(part.origin.y > top.origin.y + top.size.y);
            assert!(v.card.origin.y > top.origin.y + top.size.y);
            assert!(
                v.card.origin.x > part.origin.x + part.size.x
                    || v.card.origin.y > part.origin.y + part.size.y
            );
            assert!(v.card.origin.y + v.card.size.y < full.origin.y + full.size.y - 110.);
            for i in 0..6 {
                let b = v.button(i);
                assert!(v.card.contains(b.origin + b.size * 0.5));
            }
        }
    }
}
