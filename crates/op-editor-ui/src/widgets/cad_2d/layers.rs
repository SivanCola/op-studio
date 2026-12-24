use super::{chrome, chrome::label, HostInteractionSurface, PaintCx, Panel, Rect, P};
use crate::{widgets::editor_state_ext::translate, Color, Theme};
use op_editor_core::{
    cad_2d::{CadSession, Layer, LayerAction, LineType, Style, COLORS, WEIGHTS},
    EditorState, NodeId,
};

const ROWS: usize = 5;
const HEIGHT: f32 = 36.;
const EYE: &str = "M2 12Q12-3 22 12Q12 27 2 12ZM12 9a3 3 0 1 1 0 6 3 3 0 1 1 0-6";
const LOCK: &str = "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0v3";

struct Sheet {
    rect: Rect,
    step: f32,
    page: usize,
    total: usize,
    rows: Vec<Layer>,
}
impl Sheet {
    fn layout(state: &EditorState, panel: &Panel, cad: &CadSession) -> Option<Self> {
        let mut page = cad.layer_page?;
        let mut rows = cad.board(state)?.layers(state);
        let total = rows.len();
        rows.insert(
            0,
            Layer {
                id: NodeId::NONE,
                name: "0".into(),
                style: Style::default(),
                locked: false,
                visible: true,
            },
        );
        page = page.min(total / ROWS);
        let rows: Vec<_> = rows.into_iter().skip(page * ROWS).take(ROWS).collect();
        let mut rect = panel.popover();
        rect.size.y = (rows.len() + 2) as f32 * HEIGHT + 12.;
        Some(Self {
            rect,
            step: (rect.size.x - 12.) / 12.,
            page,
            total,
            rows,
        })
    }
    fn cell(&self, row: usize, slot: usize) -> Rect {
        let offsets = [0., 1.2, 6., 7.6, 9., 10., 11., 12.];
        Rect::xywh(
            self.rect.origin.x + 6. + self.step * offsets[slot],
            self.rect.origin.y + 6. + (row + 1) as f32 * HEIGHT,
            (offsets[slot + 1] - offsets[slot]) * self.step,
            HEIGHT,
        )
    }
    fn nav(&self, i: usize) -> Rect {
        let w = self.rect.size.x;
        let (x, width) = match i {
            0 => (6., (w * 0.5 - 72.).clamp(42., 122.)),
            1 => (w * 0.5 - 64., 32.),
            2 => (w * 0.5 + 32., 32.),
            _ => (w - 40., 32.),
        };
        Rect::xywh(
            self.rect.origin.x + x,
            self.rect.origin.y + 6.,
            width,
            HEIGHT,
        )
    }
}

fn next<T: Copy + PartialEq>(all: &[T], v: T) -> T {
    all[all
        .iter()
        .position(|x| *x == v)
        .map_or(0, |i| (i + 1) % all.len())]
}

pub(super) fn click(host: &mut impl HostInteractionSurface, panel: &Panel, p: P) {
    let now = host.host_now_ms();
    let (state, ids, _, _) = host.ix_alloc_fields_mut();
    let Some(cad) = state.cad.as_ref() else {
        return;
    };
    let Some(s) = Sheet::layout(state, panel, cad) else {
        return;
    };
    if !s.rect.contains(p) || s.nav(3).contains(p) {
        if let Some(cad) = &mut state.cad {
            cad.layer_page = None
        }
        return;
    }
    if s.nav(0).contains(p) {
        let prefix = translate(&state.editor_ui, "appearance.layer");
        let layers = cad
            .board(state)
            .map(|b| b.layers(state))
            .unwrap_or_default();
        let name = (1..)
            .map(|n| format!("{prefix} {n}"))
            .find(|name| layers.iter().all(|l| &l.name != name))
            .unwrap();
        if state.cad_layer(ids, LayerAction::New(name), now) {
            if let Some(cad) = &mut state.cad {
                cad.layer_page = Some((s.total + 1) / ROWS)
            }
        }
        return;
    }
    for i in [1, 2] {
        if s.nav(i).contains(p) {
            if let Some(cad) = &mut state.cad {
                cad.layer_page = Some(if i == 1 {
                    s.page.saturating_sub(1)
                } else {
                    (s.page + 1).min(s.total / ROWS)
                })
            }
            return;
        }
    }
    for (row, l) in s.rows.iter().enumerate() {
        let Some(index) = (0..7).find(|&j| s.cell(row, j).contains(p)) else {
            continue;
        };
        let id = l.id.clone();
        let mut style = l.style.clone();
        let action = match index {
            6 => LayerAction::Assign(id),
            1 => LayerAction::Active(id),
            _ if !id.is_real() => return,
            4 => LayerAction::Visible(id),
            5 => LayerAction::Lock(id),
            _ => {
                match index {
                    0 => style.color = next(&COLORS, style.color.as_str()).to_owned(),
                    2 => style.width = next(&WEIGHTS, style.width),
                    _ => {
                        style.line_type = next(
                            &[
                                LineType::Continuous,
                                LineType::Dashed,
                                LineType::Center,
                                LineType::Dotted,
                            ],
                            style.line_type,
                        )
                    }
                }
                LayerAction::Style(id, style)
            }
        };
        state.cad_layer(ids, action, now);
        return;
    }
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    t: &Theme,
    panel: &Panel,
    cad: &CadSession,
) {
    let Some(s) = Sheet::layout(state, panel, cad) else {
        return;
    };
    let tr = |k| translate(&state.editor_ui, k);
    chrome::card(cx, s.rect, t);
    chrome::rule(cx, s.rect, HEIGHT + 6., t);
    chrome::rule(cx, s.rect, s.rect.size.y - HEIGHT - 6., t);
    let hovered = |r: Rect| cad.pointer.is_some_and(|p| r.contains(P::from_array(p)));
    let footer = s.rect.origin + P::new(s.rect.size.x / 2., s.rect.size.y - HEIGHT / 2. - 6.);
    let mut hint = "cad.layerEdit";
    for i in 0..4 {
        let r = s.nav(i);
        if hovered(r) {
            cx.backend.fill_round_rect(r, 5., t.button_hover)
        }
        let mid = r.origin + r.size * 0.5;
        let color = chrome::accent(t);
        if i == 0 {
            cx.backend.fill_round_rect(
                Rect {
                    origin: r.origin + P::new(6., 3.),
                    size: r.size - P::new(12., 6.),
                },
                6.,
                t.row_selected_primary,
            );
            label(
                cx,
                mid,
                r.size.x - 12.,
                &format!("+ {}", tr("appearance.layer")),
                color,
            );
        } else if i == 3 {
            chrome::icon(
                cx,
                P::new(r.origin.x + r.size.x - 18., mid.y),
                chrome::CLOSE,
                18.,
                t.foreground,
            );
        } else {
            let enabled = if i == 1 {
                s.page > 0
            } else {
                s.page < s.total / ROWS
            };
            let path = if i == 1 {
                "M15 5l-7 7 7 7"
            } else {
                "M9 5l7 7-7 7"
            };
            chrome::icon(
                cx,
                mid,
                path,
                18.,
                if enabled { t.foreground } else { t.border },
            );
        }
    }
    label(
        cx,
        s.rect.origin + P::new(s.rect.size.x * 0.5, 24.),
        60.,
        &format!("{} / {}", s.page + 1, s.total / ROWS + 1),
        t.muted_foreground,
    );
    for (row, l) in s.rows.iter().enumerate() {
        for slot in 0..7 {
            if !l.id.is_real() && matches!(slot, 4 | 5) {
                continue;
            }
            let r = s.cell(row, slot);
            let mid = r.origin + r.size * 0.5;
            if hovered(r) {
                cx.backend.fill_round_rect(r, 6., t.button_hover);
                hint = [
                    "effects.color",
                    "cad.activeLayer",
                    "model3d.lineWidth",
                    "cad.lineType",
                    "cad.visibility",
                    "cad.lock",
                    "cad.assign",
                ][slot];
            }
            let color = if l.id == cad.layer {
                t.primary
            } else {
                t.foreground
            };
            let icon = |cx: &mut PaintCx<'_>, path: &str, color: Color| {
                cx.backend
                    .stroke_svg_path(path, mid - P::splat(8.), 16., color, 1.8)
            };
            match slot {
                0 => {
                    let hex = u32::from_str_radix(&l.style.color[1..], 16).unwrap_or_default();
                    let color = Color::rgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
                    let rect = Rect {
                        origin: mid - P::splat(8.),
                        size: P::splat(16.),
                    };
                    cx.backend.fill_round_rect(rect, 5., color);
                    cx.backend.stroke_round_rect(rect, 5., t.border, 1.);
                }
                1 => {
                    if l.id == cad.layer {
                        cx.backend
                            .fill_round_rect(r, 6., t.primary.with_alpha(0.13))
                    }
                    chrome::left(
                        cx,
                        r.origin + P::new(10., HEIGHT * 0.5),
                        r.size.x - 16.,
                        &l.name,
                        color,
                    )
                }
                2 => label(cx, mid, r.size.x - 2., &l.style.width.to_string(), color),
                3 => icon(
                    cx,
                    match l.style.line_type {
                        LineType::Continuous => "M0 12h24",
                        LineType::Dashed => "M0 12h6m3 0h6m3 0h6",
                        LineType::Center => "M0 12h9m2 0h2m2 0h9",
                        LineType::Dotted => "M0 12h2m3 0h2m3 0h2m3 0h2m3 0h2",
                    },
                    color,
                ),
                4 => icon(
                    cx,
                    if l.visible {
                        EYE
                    } else {
                        "M2 12Q12 27 22 12M3 3l18 18"
                    },
                    color,
                ),
                5 => icon(
                    cx,
                    if l.locked {
                        LOCK
                    } else {
                        "M5 10h14v11H5zM8 10V7a4 4 0 0 1 8 0"
                    },
                    if l.locked { t.destructive } else { color },
                ),
                _ => icon(cx, "M3 12h17l-6-6m6 6-6 6M22 4v16", color),
            }
        }
    }
    label(
        cx,
        footer,
        s.rect.size.x - 16.,
        tr(hint),
        t.muted_foreground,
    );
}
