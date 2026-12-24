//! Flat part inspector. The drawing remains interactive outside the panel.
use super::{canvas, chrome, chrome::label, HostInteractionSurface, PaintCx, Rect, P};
use crate::{widgets::editor_state_ext::translate, Color, Theme};
use op_editor_core::{
    cad_2d::{Board, CadSession, Entity, PartInput as Input, PartMode as Mode, PlateEdit, Point},
    EditorState,
};

pub(super) fn act(host: &mut impl HostInteractionSurface, event: Input) {
    let now = host.host_now_ms();
    let (state, ids, _, _) = host.ix_alloc_fields_mut();
    state.cad_part_input(ids, event, now);
    host.host_mark_dirty();
}

const MODES: [(Mode,&str,&str,&str);6]=[
    (Mode::Size,"cad.partDims","S","M3 5h18v14H3zM7 5v3M12 5v5M17 5v3"),
    (Mode::Hole,"cad.partHole","H","M12 3a9 9 0 1 1 0 18 9 9 0 1 1 0-18M12 10v4M10 12h4"),
    (Mode::Window,"cad.partWindow","W","M2 4h20v16H2zM7 9h10v6H7z"),
    (Mode::Grid,"cad.partGrid","G","M3 3h3v3H3zM11 3h3v3h-3zM19 3h3v3h-3zM3 11h3v3H3zM11 11h3v3h-3zM19 11h3v3h-3zM3 19h3v3H3zM11 19h3v3h-3zM19 19h3v3h-3z"),
    (Mode::Pattern,"cad.partInsets","I","M3 5v14M21 5v14M3 12h18M8 8l-4 4 4 4M16 8l4 4-4 4"),
    (Mode::Unlink,"cad.partUnlink","U","M3 3l18 18M10 6l2-2a5.6 5.6 0 0 1 8 8l-2 2M14 18l-2 2a5.6 5.6 0 0 1-8-8l2-2"),
];

pub(super) fn prompt(cad: &CadSession) -> &'static str {
    let part = &cad.part;
    match part.mode {
        Mode::Define if part.picks.is_empty() => "cad.partPick",
        Mode::Define => "cad.partCuts",
        Mode::Size => "cad.editHint",
        Mode::Unlink => "cad.unlinkHint",
        Mode::Hole | Mode::Window => "cad.centerHint",
        Mode::Grid | Mode::Pattern => "cad.gridHint",
    }
}

pub(super) fn region(full: Rect, cad: &CadSession) -> Rect {
    let w = if cad.view.open && (550.0..608.).contains(&full.size.x) {
        full.size.x - 344.
    } else {
        (full.size.x - 82.).clamp(152., 264.)
    };
    let h = if cad.part.mode == Mode::Define {
        274.
    } else {
        326.
    };
    let top = super::Panel::layout(full).rect.size.y + 30.;
    Rect::xywh(full.origin.x + 68., full.origin.y + top, w, h)
}

struct Entry {
    rect: Rect,
    event: Input,
    title: &'static str,
    icon: &'static str,
    shortcut: Option<&'static str>,
}

fn entries(cad: &CadSession, r: Rect) -> Vec<Entry> {
    let m = cad.part.mode;
    let mut items = Vec::with_capacity(14);
    let w = r.size.x;
    let cell = |x, y, width, h| Rect::xywh(r.origin.x + x, r.origin.y + y, width, h);
    let mut add = |rect, title, event, icon, shortcut| {
        items.push(Entry {
            rect,
            title,
            event,
            icon,
            shortcut,
        })
    };
    add(
        cell(w - 38., 7., 28., 28.),
        "common.close",
        Input::Open,
        chrome::CLOSE,
        Some("Esc"),
    );
    if m == Mode::Define {
        add(
            cell(12., 73., w - 24., 34.),
            "cad.partAll",
            Input::All,
            "",
            Some("A"),
        );
        add(
            cell(12., 113., w - 24., 34.),
            "common.cancel",
            Input::Clear,
            "",
            Some("Delete"),
        );
    } else {
        let width = (w - 32.) * 0.5;
        for (i, (mode, key, shortcut, icon)) in MODES.into_iter().enumerate() {
            let rect = cell(
                12. + (i % 2) as f32 * (width + 8.),
                74. + (i / 2) as f32 * 40.,
                width,
                34.,
            );
            add(rect, key, Input::Mode(mode), icon, Some(shortcut));
        }
    }
    if m != Mode::Unlink {
        let fields = cad.part.fields();
        let n = fields.split(',').count();
        let width = (w - 18.) / n as f32 - 6.;
        for (i, name) in fields.split(',').enumerate() {
            let title = match name {
                "W" => "cad.fieldW",
                "H" => "cad.fieldH",
                "T" => "cad.fieldT",
                "Cx" => "cad.cx",
                "Cy" => "cad.cy",
                "Ø" => "cad.dia",
                "Nx" => "cad.cols",
                "Ny" => "cad.rows",
                "ΔX" => "cad.marginX",
                "ΔY" => "cad.marginY",
                _ => name,
            };
            let rect = cell(12. + i as f32 * (width + 6.), r.size.y - 92., width, 34.);
            add(rect, title, Input::Focus(i), "", None);
        }
    }
    let y = r.size.y - 46.;
    let remove = m != Mode::Define && m != Mode::Unlink && cad.part.selected.is_real();
    if remove {
        add(
            cell(12., y, 70., 34.),
            "common.delete",
            Input::Remove,
            "",
            Some("Delete"),
        );
    }
    let offer = !remove && m != Mode::Size && m != Mode::Unlink && cad.part.input.is_empty();
    if offer {
        add(
            cell(12., y, 98., 34.),
            "cad.fillExample",
            Input::Example,
            "",
            None,
        );
    }
    let x = if remove {
        90.
    } else if offer {
        118.
    } else {
        12.
    };
    let title = if m == Mode::Unlink {
        "cad.partUnlink"
    } else if m == Mode::Define {
        "cad.makePart"
    } else {
        "common.apply"
    };
    add(
        cell(x, y, w - x - 12., 34.),
        title,
        Input::Apply,
        "",
        Some("Enter"),
    );
    items
}

pub(super) fn hint_at(
    full: Rect,
    cad: &CadSession,
    p: P,
) -> Option<(&'static str, Rect, Option<&'static str>)> {
    if !cad.part.open {
        return None;
    }
    let r = region(full, cad);
    if !r.contains(p) {
        return None;
    }
    entries(cad, r)
        .into_iter()
        .find(|e| e.rect.contains(p) && e.shortcut.is_some())
        .map(|e| (e.title, e.rect, e.shortcut))
}

pub(super) fn click(host: &mut impl HostInteractionSurface, full: Rect, p: P) {
    let state = host.host_editor_state_mut();
    let cad = state.cad.as_ref().unwrap();
    let r = region(full, cad);
    if r.contains(p) {
        if let Some(item) = entries(cad, r).into_iter().find(|e| e.rect.contains(p)) {
            let mut event = item.event;
            if let Input::Focus(i) = event {
                if cad.part.mode == Mode::Size && item.rect.size.x >= 72. {
                    let offset = p.x - item.rect.origin.x;
                    if offset <= 18. {
                        event = Input::Step(i, -1);
                    }
                    if offset >= item.rect.size.x - 18. {
                        event = Input::Step(i, 1);
                    }
                }
            }
            let reframe =
                matches!(event, Input::Apply) && matches!(cad.part.mode, Mode::Size | Mode::Define);
            act(host, event);
            let state = host.host_editor_state_mut();
            if reframe && state.cad.as_ref().is_some_and(|c| c.error.is_none()) {
                super::fit(state, full);
            }
        }
    } else if let Some(board) = cad.board(state) {
        let doc = canvas::canvas_doc_point_unclamped(state, p.x, p.y);
        act(host, Input::Pick(board.to_mm(doc.as_dvec2())));
    }
}

pub(super) fn key(host: &mut impl HostInteractionSurface, key: &str) -> bool {
    let state = host.host_editor_state_mut();
    let Some(cad) = &state.cad else {
        return false;
    };
    if !cad.part.open {
        if key == "Delete" || key == "Backspace" {
            let id = state.selection.anchor.clone();
            let Some(b) = cad.board(state) else {
                return false;
            };
            if id.is_real()
                && b.plate(state)
                    .ok()
                    .flatten()
                    .is_some_and(|p| p.contains(&id))
            {
                let now = host.host_now_ms();
                let (s, ids, _, _) = host.ix_alloc_fields_mut();
                let result = b.edit_plate(
                    s,
                    ids.map(|a| a as &mut dyn op_editor_core::IdAllocator),
                    PlateEdit::Remove(id),
                    now,
                );
                s.cad.as_mut().unwrap().error = result.err();
                host.host_mark_dirty();
                return true;
            }
        }
        return false;
    }
    let cad = state.cad.as_mut().unwrap();
    cad.error = None;
    let mode = cad.part.mode;
    let event = match key {
        "Escape" | "F4" => Input::Open,
        "Enter" => Input::Apply,
        "Tab" if mode != Mode::Unlink => Input::Focus(cad.part.next_field()),
        "Backspace" | "Delete" if key == "Backspace" || cad.part.focus.is_some() => {
            cad.part.backspace();
            host.host_mark_dirty();
            return true;
        }
        "Delete" if mode != Mode::Define => Input::Remove,
        "a" | "A" if mode == Mode::Define => Input::All,
        "Delete" => Input::Clear,
        "F2" | "F6" => return false,
        _ if key.len() == 1 && cad.part.enter_char(key.chars().next().unwrap()) => {
            host.host_mark_dirty();
            return true;
        }
        _ if mode == Mode::Define => return true,
        _ => Input::Mode(match key.to_ascii_uppercase().as_str() {
            "S" => Mode::Size,
            "H" => Mode::Hole,
            "W" => Mode::Window,
            "G" => Mode::Grid,
            "I" => Mode::Pattern,
            "U" => Mode::Unlink,
            _ => return true,
        }),
    };
    act(host, event);
    true
}

fn highlight(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    full: Rect,
    b: &Board,
    cad: &CadSession,
    t: &Theme,
) {
    let panel = &cad.part;
    let view = state.viewport;
    let at = |p: Point| {
        full.origin + P::new(view.pan_x, view.pan_y) + b.to_document(p).as_vec2() * view.zoom
    };
    for obj in b.objects(state) {
        let color = if panel.picks.first() == Some(&obj.id) || obj.id == state.selection.anchor {
            t.primary
        } else if panel.picks.contains(&obj.id) {
            Color::rgb_u8(10, 173, 126)
        } else {
            continue;
        };
        for edge in obj.shape.edges() {
            match edge {
                Entity::Line { start, end } => {
                    cx.backend.stroke_line(at(start), at(end), color, 2.5)
                }
                Entity::Circle { center, radius } => {
                    let c = at(center);
                    let r = radius as f32 * b.units_per_mm() as f32 * view.zoom;
                    cx.backend.stroke_oval(
                        Rect::xywh(c.x - r, c.y - r, 2. * r, 2. * r),
                        color,
                        2.5,
                    );
                }
                _ => {}
            }
        }
    }
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    full: Rect,
    t: &Theme,
    cad: &CadSession,
) {
    let panel = &cad.part;
    let Some(b) = cad.board(state) else { return };
    if !panel.open {
        if cad.view.open && state.selection.anchor.is_real() {
            highlight(cx, state, full, &b, cad, t);
        }
        return;
    }
    let r = region(full, cad);
    let tr = |s| translate(&state.editor_ui, s);
    // Share validation with the 3D view instead of checking all contour
    // pairs again on every pointer movement.
    let model = cad
        .view
        .open
        .then(|| super::preview::model(state, &b))
        .flatten();
    let fallback;
    let plate = if let Some(m) = &model {
        Ok(Some(&m.part))
    } else {
        fallback = b.plate(state);
        fallback.as_ref().map(Option::as_ref)
    };
    highlight(cx, state, full, &b, cad, t);
    chrome::card(cx, r, t);
    let w = r.size.x;
    let primary = chrome::accent(t);
    chrome::icon(
        cx,
        r.origin + P::new(22., 21.),
        chrome::PART,
        19.,
        t.foreground,
    );
    chrome::heading(
        cx,
        r.origin + P::new(38., 21.),
        w - 100.,
        tr("cad.part"),
        t.foreground,
    );
    chrome::right(
        cx,
        r.origin + P::new(w - 46., 21.),
        32.,
        "mm",
        t.muted_foreground,
    );
    chrome::rule(cx, r, 42., t);
    let dimensions = plate
        .as_ref()
        .ok()
        .and_then(|p| p.as_ref())
        .map(|p| [p.size().x, p.size().y, p.thickness].map(super::paint::number));
    let info = match &plate {
        Ok(None) if panel.picks.is_empty() => tr("cad.partPick").to_owned(),
        Ok(None) => format!("{}   ·   {}", tr("cad.partCuts"), panel.picks.len() - 1),
        Ok(Some(p)) => format!(
            "{} mm   ·   {} {}",
            dimensions.as_ref().unwrap().join(" × "),
            tr("cad.openings"),
            p.cuts.len()
        ),
        Err(_) => tr("cad.partMissing").into(),
    };
    label(cx, r.origin + P::new(w * 0.5, 58.), w - 20., &info, primary);
    let example: Vec<_> = panel.example().split(',').collect();
    if panel.mode == Mode::Unlink {
        chrome::icon(
            cx,
            r.origin + P::new(w * 0.5, 218.),
            MODES[5].3,
            26.,
            t.destructive,
        );
        label(
            cx,
            r.origin + P::new(w * 0.5, 252.),
            w - 20.,
            tr("cad.unlinkHint"),
            t.muted_foreground,
        );
    }
    let values: Vec<_> = panel.input.splitn(example.len(), ',').collect();
    let editing = panel
        .focus
        .or_else(|| (!panel.input.is_empty()).then_some(values.len().saturating_sub(1)));
    for entry in entries(cad, r) {
        let rect = entry.rect;
        let center = rect.origin + rect.size * 0.5;
        let hover = cad.pointer.is_some_and(|p| rect.contains(P::from_array(p)));
        let width = rect.size.x;
        if let Input::Focus(i) = entry.event {
            let focused = editing == Some(i);
            let dim = entry.title.starts_with("cad.");
            let name = if dim { tr(entry.title) } else { entry.title };
            let title = if dim && width >= 70. {
                let symbol = panel.fields().split(',').nth(i).unwrap_or("");
                let both = format!("{name}  {symbol}");
                if chrome::measure(cx, &both) < width - 2. {
                    both
                } else {
                    name.to_owned()
                }
            } else {
                name.to_owned()
            };
            chrome::left(
                cx,
                rect.origin + P::new(2., -13.),
                width - 2.,
                &title,
                if focused { primary } else { t.muted_foreground },
            );
            let value = values.get(i).copied().unwrap_or_default();
            let current = dimensions
                .as_ref()
                .filter(|_| panel.mode == Mode::Size && panel.input.is_empty());
            let (text, color) = if !value.is_empty() {
                (value, t.foreground)
            } else if let Some(d) = current {
                (d[i].as_str(), t.foreground)
            } else {
                (example[i], t.muted_foreground)
            };
            if focused && panel.select_all {
                cx.backend.fill_round_rect(rect, 7., t.row_selected_primary);
            }
            let edge = if focused && cad.error.is_some() {
                t.destructive
            } else if focused || hover {
                t.primary
            } else {
                t.border
            };
            cx.backend
                .stroke_round_rect(rect, 7., edge, if focused { 1.5 } else { 1. });
            if panel.mode == Mode::Size && width >= 72. {
                for (dx, sign) in [(-1., "−"), (1., "+")] {
                    label(
                        cx,
                        center + P::X * (width * 0.5 - 9.) * dx,
                        16.,
                        sign,
                        primary,
                    );
                }
                let compact;
                let shown = if chrome::measure(cx, text) > width - 32. {
                    compact = text
                        .parse::<f64>()
                        .map(super::paint::number)
                        .unwrap_or_else(|_| text.to_owned());
                    &compact
                } else {
                    text
                };
                label(cx, center, width - 30., shown, color);
            } else {
                label(cx, center, width - 6., text, color);
            }
            continue;
        }
        let active = matches!(entry.event, Input::Mode(m) if m==panel.mode);
        let apply = matches!(entry.event, Input::Apply);
        let danger = matches!(entry.event, Input::Remove) || (apply && panel.mode == Mode::Unlink);
        let close = matches!(entry.event, Input::Open);
        let bg = if apply {
            if danger {
                t.destructive
            } else {
                t.primary
            }
        } else if active {
            t.row_selected_primary
        } else if hover {
            t.button_hover
        } else {
            t.popover
        };
        let fg = if apply {
            t.primary_foreground
        } else if danger {
            t.destructive
        } else if active {
            primary
        } else {
            t.foreground
        };
        cx.backend.fill_round_rect(rect, 7., bg);
        if close {
            chrome::icon(cx, center, entry.icon, 17., fg);
            continue;
        }
        if !apply {
            cx.backend.stroke_round_rect(
                rect,
                7.,
                if active {
                    t.primary.with_alpha(0.56)
                } else {
                    t.border
                },
                1.,
            );
        }
        if !entry.icon.is_empty() && width >= 92. {
            chrome::icon(cx, rect.origin + P::new(18., 17.), entry.icon, 17., fg);
            chrome::left(
                cx,
                rect.origin + P::new(34., 17.),
                width - 39.,
                tr(entry.title),
                fg,
            );
        } else {
            label(cx, center, width - 8., tr(entry.title), fg);
        }
    }
}
