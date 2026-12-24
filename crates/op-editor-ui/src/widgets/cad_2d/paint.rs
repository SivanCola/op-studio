//! Transient, screen-space CAD overlay. Actual geometry is painted only by
//! the regular vector renderer, so crosshairs and grips never reach export.
use super::chrome::label;
use super::{active, chrome, pointer, Button, Edit, PaintCx, Panel, Rect, COMMANDS, ITEMS, P};
use crate::widgets::editor_state_ext::{theme_for, translate};
use crate::{Color, Theme};
use op_editor_core::cad_2d::{
    Board, CadSession, CadTool, DraftError, DraftPreview, Entity, Point, SnapKind,
};
use op_editor_core::EditorState;

fn center(at: P, d: f32) -> Rect {
    Rect {
        origin: at - P::splat(d * 0.5),
        size: P::splat(d),
    }
}

pub(super) fn number(value: f64) -> String {
    let rounded = format!("{value:.3}");
    let s = rounded.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".to_owned()
    } else {
        s.to_owned()
    }
}

fn buttons(cx: &mut PaintCx<'_>, state: &EditorState, t: &Theme, panel: &Panel, cad: &CadSession) {
    let r = panel.rect;
    chrome::card(cx, r, t);
    for i in [6, 9, 12, 15] {
        if panel.wrap && i == 9 {
            continue;
        }
        let button = panel.button(i);
        cx.backend.fill_rect(
            Rect::xywh(
                (button.origin.x - 1.).round(),
                button.origin.y + 7.,
                1.,
                button.size.y - 14.,
            ),
            t.border,
        );
    }
    for (i, (action, key, icon)) in ITEMS.iter().enumerate() {
        let rect = panel.button(i);
        let at = rect.origin + rect.size * 0.5;
        let selected = match action {
            Button::Tool(tool) => cad.tool == *tool,
            Button::Snap => cad.snapping,
            Button::Ortho => cad.ortho,
            Button::Chain => cad.chain,
            Button::Files => cad.output.open,
            Button::Part => cad.part.open,
            Button::Preview => cad.view.open,
            Button::Layers => cad.layer_page.is_some(),
            Button::Examples => cad.examples,
            Button::Grid => cad.grid,
            Button::Menu => {
                cad.menu || matches!(cad.tool, CadTool::Modify(_) | CadTool::Dimension(_))
            }
            Button::Fit | Button::Exit => false,
        };
        let hover = cad.pointer.is_some_and(|p| rect.contains(P::from_array(p)));
        let color = if selected {
            chrome::accent(t)
        } else {
            t.foreground
        };
        if selected || hover {
            cx.backend.fill_round_rect(
                rect,
                7.,
                if selected {
                    t.row_selected_primary
                } else {
                    t.button_hover
                },
            );
        }
        let caption = match action {
            Button::Tool(CadTool::Arc) => "cad.shortArc",
            Button::Tool(CadTool::Polyline) => "cad.shortPath",
            Button::Snap => "cad.shortSnap",
            Button::Chain => "cad.shortChain",
            Button::Menu => "cad.tools",
            Button::Files => "cad.io",
            Button::Fit => "cad.fit",
            Button::Exit => "cad.exit",
            _ => *key,
        };
        let title = translate(&state.editor_ui, caption);
        if rect.size.y >= 48. {
            chrome::icon(cx, at - P::Y * 9., icon, 18., color);
            label(cx, at + P::Y * 11., rect.size.x, title, color);
        } else if i >= 9 && rect.size.x > 37. {
            label(cx, at, rect.size.x, title, color);
        } else {
            chrome::icon(cx, at, icon, rect.size.x.clamp(1., 19.), color);
        }
    }
    chrome::rule(cx, r, r.size.y - 31., t);
}

fn menu(cx: &mut PaintCx<'_>, state: &EditorState, t: &Theme, panel: &Panel, cad: &CadSession) {
    if !cad.menu {
        return;
    }
    let r = panel.popover();
    chrome::card(cx, r, t);
    let mid = r.origin.x + r.size.x * 0.5;
    cx.backend.fill_rect(
        Rect::xywh(mid, r.origin.y + 12., 1., r.size.y - 24.),
        t.border,
    );
    for (i, (button, key, shortcut)) in COMMANDS.iter().enumerate() {
        let r = panel.item(i);
        let active = match button {
            Button::Tool(tool) => *tool == cad.tool,
            Button::Grid => cad.grid,
            Button::Preview => cad.view.open,
            _ => false,
        };
        if active || cad.pointer.is_some_and(|p| r.contains(P::from_array(p))) {
            cx.backend.fill_round_rect(
                r,
                6.,
                if active {
                    t.row_selected_primary
                } else {
                    t.button_hover
                },
            );
        }
        let color = if active {
            chrome::accent(t)
        } else {
            t.foreground
        };
        let at = r.origin + P::new(10., 16.);
        chrome::left(
            cx,
            at,
            r.size.x - 52.,
            translate(&state.editor_ui, key),
            color,
        );
        let keycap = Rect::xywh(r.origin.x + r.size.x - 34., r.origin.y + 6., 24., 20.);
        cx.backend.fill_round_rect(keycap, 4., t.muted);
        label(
            cx,
            keycap.origin + keycap.size * 0.5,
            22.,
            shortcut,
            t.muted_foreground,
        );
    }
}

fn edit_hint(cad: &CadSession, kind: Edit) -> &'static str {
    match (kind, cad.edit_count()) {
        (Edit::Trim | Edit::Extend, 0) => "cad.boundary",
        (_, 0) => "cad.pick",
        (Edit::Trim, _) => "cad.discard",
        (Edit::Extend, _) => "cad.extendEnd",
        (Edit::Fillet | Edit::Chamfer, 1) => "cad.secondEdge",
        (Edit::Fillet | Edit::Chamfer, _) => "cad.size",
        (Edit::Offset, _) => "cad.side",
        (Edit::Mirror, _) if cad.anchor.is_none() => "cad.axis",
        (_, _) if cad.anchor.is_none() => "cad.base",
        (Edit::Rotate, _) => "fill.angle",
        _ => "cad.end",
    }
}

fn status(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    t: &Theme,
    panel: &Panel,
    cad: &CadSession,
    preview: Option<DraftPreview>,
    problem: Option<DraftError>,
) {
    let ui = &state.editor_ui;
    let at = panel.rect.origin + P::new(0., panel.rect.size.y - 16.);
    let width = panel.rect.size.x;
    let error = problem.map(|e| match e {
        DraftError::Invalid => "cad.invalid",
        DraftError::Plate(issue) => issue.key(),
        DraftError::ReadOnly => "cad.locked",
        DraftError::BoardUnavailable => "cad.missing",
        DraftError::Rejected => "cad.failed",
    });
    if let Some(message) = cad
        .output
        .notice
        .as_ref()
        .filter(|_| error.is_none() && cad.input.is_empty())
    {
        label(
            cx,
            at + P::new(width * 0.5, 0.),
            width - 14.,
            message,
            t.foreground,
        );
        return;
    }
    if let Some(readout) = cad
        .measurement_readout()
        .filter(|_| error.is_none() && cad.input.is_empty())
    {
        label(
            cx,
            at + P::new(width * 0.5, 0.),
            width - 14.,
            readout,
            t.primary,
        );
        return;
    }
    if error.is_none() {
        let sheet = if cad.examples {
            Some(("cad.examplePage", ""))
        } else if cad.output.open {
            Some((
                if cad.output.report_page.is_some() {
                    "cad.importReport"
                } else {
                    "cad.files"
                },
                "F2",
            ))
        } else if cad.layer_page.is_some() {
            Some(("layers.title", "Y"))
        } else if cad.menu {
            Some(("menu.edit", "Esc"))
        } else {
            None
        };
        if let Some((key, shortcut)) = sheet {
            chrome::left(
                cx,
                at + P::X * 16.,
                width - 74.,
                translate(ui, key),
                t.foreground,
            );
            chrome::right(
                cx,
                at + P::X * (width - 16.),
                48.,
                shortcut,
                t.muted_foreground,
            );
            return;
        }
    }
    let hint = error.unwrap_or(match (cad.tool, cad.anchor.is_some()) {
        (CadTool::Dimension(kind), _) => super::annotations::hint(kind, cad.measure_count()),
        (CadTool::Modify(kind), _) => edit_hint(cad, kind),
        (CadTool::Fill, _) => "cad.closed",
        (CadTool::Text, true) => "cad.height",
        (CadTool::InsertBlock, false) | (CadTool::Explode, _) => "cad.pickBlock",
        (CadTool::InsertBlock, true) => "cad.insertAt",
        (CadTool::Block, false) => "cad.blockStart",
        (CadTool::Block | CadTool::Window, true) => "cad.corner",
        (CadTool::Select, _) => "cad.pick",
        (CadTool::Circle, false) => "cad.center",
        (_, false) => "cad.start",
        (CadTool::Arc, true) if cad.vertices.len() == 1 => "cad.via",
        (CadTool::Polyline, true) if cad.vertices.len() >= 2 => "cad.next",
        (CadTool::Line | CadTool::Arc | CadTool::Polyline, true) => "cad.end",
        (CadTool::Circle, true) => "cad.radius",
        (CadTool::Rectangle, true) => "cad.corner",
    });
    let data = if !cad.input.is_empty() {
        cad.input.clone()
    } else if matches!(cad.tool, CadTool::Modify(_) | CadTool::Dimension(_)) {
        COMMANDS
            .iter()
            .find(|(b, _, _)| *b == Button::Tool(cad.tool))
            .map(|(_, k, _)| translate(ui, k).to_owned())
            .unwrap_or_default()
    } else if let Some(p) = preview {
        match p.entity {
            Some(Entity::Line { start, end }) => format!(
                "{} mm   {}°",
                number(start.distance(end)),
                number((end - start).to_angle().to_degrees())
            ),
            Some(Entity::Arc(arc)) => format!(
                "R {} mm  {}°",
                number(arc.radius),
                number(arc.sweep.to_degrees())
            ),
            Some(Entity::Circle { radius, .. }) => format!("R {} mm", number(radius)),
            Some(Entity::Rectangle { a, b }) => format!(
                "{} × {} mm",
                number((b.x - a.x).abs()),
                number((b.y - a.y).abs())
            ),
            None => format!("{}, {} mm", number(p.point.x), number(p.point.y)),
        }
    } else {
        String::from("X, Y    mm")
    };
    let mut width = width;
    for (key, r) in panel.actions(cad) {
        let cancel = key == "common.cancel";
        let hover = cad.pointer.is_some_and(|p| r.contains(P::from_array(p)));
        cx.backend.fill_round_rect(
            r,
            5.,
            if !cancel {
                t.primary
            } else if hover {
                t.button_hover
            } else {
                t.muted
            },
        );
        label(
            cx,
            r.origin + r.size * 0.5,
            r.size.x - 6.,
            translate(ui, key),
            if cancel {
                t.foreground
            } else {
                t.primary_foreground
            },
        );
        width = r.origin.x - at.x;
    }
    let (prompt, data) = if error.is_none() && cad.view.open && cad.view.measure {
        (translate(ui, "cad.centerGap"), String::new())
    } else if error.is_none() && cad.part.open {
        (translate(ui, super::part::prompt(cad)), String::new())
    } else {
        (translate(ui, hint), data)
    };
    let right = (width * 0.52).min(chrome::measure(cx, &data) + 4.);
    let color = if error.is_some() {
        t.destructive
    } else {
        t.foreground
    };
    chrome::left(cx, at + P::X * 16., width - right - 42., prompt, color);
    chrome::right(
        cx,
        at + P::X * (width - 16.),
        right,
        &data,
        if cad.input.is_empty() && cad.part.input.is_empty() {
            t.muted_foreground
        } else {
            chrome::accent(t)
        },
    );
}

fn draw_arc(
    cx: &mut PaintCx<'_>,
    arc: op_editor_core::cad_2d::Arc,
    screen: impl Fn(Point) -> P,
    color: Color,
) {
    let mut prev = screen(arc.at(0.));
    for i in 1..=96 {
        let next = screen(arc.at(i as f64 / 96.));
        if prev.is_finite() && next.is_finite() {
            cx.backend.stroke_line(prev, next, color, 1.6);
        }
        prev = next;
    }
}

fn guides(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    full: Rect,
    t: &Theme,
    board: &Board,
    cad: &CadSession,
    preview: Option<DraftPreview>,
) {
    let view = state.viewport;
    let screen = |p: Point| {
        full.origin + P::new(view.pan_x, view.pan_y) + board.to_document(p).as_vec2() * view.zoom
    };
    let zero = screen(Point::ZERO);
    if cad.grid && zero.is_finite() {
        let px = board.units_per_mm() as f32 * view.zoom;
        let unit = 10f32.powf((24. / px).log10().floor());
        let step = [1., 2., 5., 10.]
            .into_iter()
            .map(|x| x * px * unit)
            .find(|x| *x >= 24.)
            .unwrap_or(48.);
        let grid = t.muted_foreground.with_alpha(0.23);
        for (origin, extent, across) in [
            (zero.x - full.origin.x, full.size.x, P::X),
            (zero.y - full.origin.y, full.size.y, P::Y),
        ] {
            for i in 0..(extent / step).ceil().min(512.) as usize {
                let at = full.origin + across * (origin.rem_euclid(step) + i as f32 * step);
                cx.backend
                    .stroke_line(at, at + full.size * (P::ONE - across), grid, 0.6);
            }
        }
    }
    if let CadTool::Modify(kind) = cad.tool {
        for curve in cad.edit_curves(state, board, pointer(state, full), kind) {
            match curve {
                Entity::Line { start, end } => {
                    cx.backend
                        .stroke_line(screen(start), screen(end), t.primary, 2.2)
                }
                Entity::Circle { center: p, radius } => cx.backend.stroke_oval(
                    center(
                        screen(p),
                        2. * radius as f32 * view.zoom * board.units_per_mm() as f32,
                    ),
                    t.primary,
                    2.2,
                ),
                Entity::Arc(arc) => draw_arc(cx, arc, screen, t.primary),
                Entity::Rectangle { .. } => {}
            }
        }
    }
    if full.contains(zero) {
        cx.backend
            .stroke_line(zero, zero + P::new(16., 0.), t.muted_foreground, 1.);
        cx.backend
            .stroke_line(zero, zero - P::new(0., 16.), t.muted_foreground, 1.);
        cx.backend
            .stroke_rect(center(zero, 5.), t.muted_foreground, 1.);
    }
    if let Some(p) = cad.anchor.map(screen).filter(|p| full.contains(*p)) {
        cx.backend.fill_oval(center(p, 8.), t.primary);
        cx.backend.fill_oval(center(p, 4.), t.popover);
    }
    if cad.tool == CadTool::Polyline {
        for pair in cad.vertices.windows(2) {
            cx.backend
                .stroke_line(screen(pair[0]), screen(pair[1]), t.primary, 1.6)
        }
    }
    if let Some(&p) = cad.vertices.first() {
        cx.backend
            .stroke_rect(center(screen(p), 8.), t.primary, 1.5);
    }
    let Some(preview) = preview else { return };
    if let Some(a) = cad.annotation_preview(state, board, preview.point) {
        super::annotations::draw(cx, state, board, full, &a, t.primary);
    }
    let point = screen(preview.point);
    if cad.anchor.is_some_and(|a| {
        let at = screen(a);
        !at.is_finite() || (at - full.origin).abs().max_element() > 1e7
    }) {
        return;
    }
    // Do not tessellate unbounded coordinates typed in a partial draft.
    if !point.is_finite() || (point - full.origin).abs().max_element() > 1e7 {
        return;
    }
    match preview.entity {
        Some(Entity::Arc(arc)) => draw_arc(cx, arc, screen, t.primary),
        Some(Entity::Line { start, .. }) => {
            cx.backend.stroke_line(screen(start), point, t.primary, 1.6)
        }
        Some(Entity::Circle { center: origin, .. }) => {
            let p = screen(origin);
            cx.backend.stroke_line(p, point, t.primary, 1.);
            cx.backend
                .stroke_oval(center(p, 2. * p.distance(point)), t.primary, 1.6);
        }
        Some(Entity::Rectangle { a, .. }) => {
            let p = screen(a);
            cx.backend.stroke_rect(
                Rect {
                    origin: p.min(point),
                    size: (p - point).abs(),
                },
                t.primary,
                1.6,
            );
        }
        None => {}
    }
    if !full.contains(point) {
        return;
    }
    for v in [P::X, P::Y] {
        for d in [-1., 1.] {
            cx.backend
                .stroke_line(point + v * d * 6., point + v * d * 15., t.primary, 1.4);
        }
    }
    let Some(snap) = preview.snap else {
        cx.backend.stroke_rect(center(point, 6.), t.primary, 1.);
        return;
    };
    let (symbol, key) = match snap.kind {
        SnapKind::Endpoint => ("M5 5h14v14H5z", "cad.endpoint"),
        SnapKind::Midpoint => ("M3 20l9-16 9 16z", "stage.snapMidpoint"),
        SnapKind::Center => ("M12 3a9 9 0 1 1 0 18 9 9 0 1 1 0-18", "stage.snapCenter"),
        SnapKind::Perpendicular => ("M3 19h18M7 3v16M7 12h7v7", "cad.perpendicular"),
        SnapKind::Tangent => ("M2 5h20M12 5a8 8 0 1 1 0 16 8 8 0 1 1 0-16", "cad.tangent"),
        SnapKind::Intersection => ("M5 5l14 14M5 19L19 5", "cad.intersection"),
    };
    cx.backend.fill_oval(center(point, 19.), t.popover);
    cx.backend
        .stroke_svg_path(symbol, point - P::splat(10.), 20., t.primary, 2.5);
    let text = translate(&state.editor_ui, key);
    let width = (chrome::measure(cx, text) + 18.).min(full.size.x);
    let x = (point.x + 18.).min(full.origin.x + full.size.x - width);
    let y = if point.y < full.origin.y + 120. {
        point.y + 18.
    } else {
        point.y - 39.
    };
    let rect = Rect::xywh(x, y, width, 24.);
    cx.backend.fill_round_rect(rect, 6., t.primary);
    label(
        cx,
        rect.origin + rect.size * 0.5,
        width - 10.,
        text,
        t.primary_foreground,
    );
}

pub(in crate::widgets) fn paint(state: &EditorState, cx: &mut PaintCx<'_>, full: Rect) {
    if !active(state) || full.size.x < 120. || full.size.y < 90. {
        return;
    }
    let Some(cad) = state.cad.as_ref() else {
        return;
    };
    let t = theme_for(&state.editor_ui);
    let panel = Panel::layout(full);
    cx.backend.save();
    cx.backend.clip_rect(full);
    let board = cad.board(state);
    let preview = board.as_ref().and_then(|b| {
        if cad.tool == CadTool::Select || (matches!(cad.tool,CadTool::Modify(k) if cad.edit_count()==0 || !matches!(k,Edit::Move|Edit::Copy|Edit::Mirror|Edit::Rotate))) {
            return None;
        }
        cad.preview(state, b, pointer(state, full)).ok()
    });
    let mut problem = cad.error;
    if let Some(board) = &board {
        guides(cx, state, full, &t, board, cad, preview);
        if board.locked {
            problem = Some(DraftError::ReadOnly)
        }
    } else {
        problem = Some(DraftError::BoardUnavailable)
    }
    super::part::paint(cx, state, full, &t, cad);
    super::preview::paint(cx, state, full, &t, cad);
    buttons(cx, state, &t, &panel, cad);
    status(cx, state, &t, &panel, cad, preview, problem);
    menu(cx, state, &t, &panel, cad);
    super::layers::paint(cx, state, &t, &panel, cad);
    super::files::paint(cx, state, &t, &panel, cad);
    super::examples::paint(cx, state, &t, &panel, cad);
    cx.backend.restore();
}
