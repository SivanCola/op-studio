//! The same cell list drives painting and hit testing. Avoid adding parallel
//! y-offset tables for the two hosts or editable-input layout walkers.
use super::property_panel_inputs::{paint_section_divider, PAD_X};
use super::{text_metrics, PaintCx, PropertyPanelAction};
use crate::{Color, Point2D, Rect, TextLayout, Theme};
use op_editor_core::{
    model3d::{Control3d as C, Model3d, Solid, SWATCHES},
    Locale,
};
use op_i18n::{translate, translate_with};

use super::{
    icons::{draw_icon, Icon},
    property_panel_sections::EditContext,
    PropertyPanel,
};
use op_editor_core::{
    model3d::{Field3d as Field, Finish, MAX_PARTS},
    EditorState, PropertyFocus,
};
pub const SUMMARY_HEIGHT: f32 = 54.;
const GAP: f32 = 6.;
const SHAPES_H: f32 = 106.;
const KINDS: [(&str, &str); 6] = [
    (
        "model3d.box",
        "M12 2l9 5v10l-9 5-9-5V7zM3 7l9 5 9-5M12 12v10",
    ),
    (
        "model3d.ball",
        "M12 2a10 10 0 1 1 0 20 10 10 0 1 1 0-20M6 10q1-4 5-4",
    ),
    (
        "model3d.cylinder",
        "M4 6a8 4 0 1 1 16 0 8 4 0 1 1-16 0M4 6v12a8 4 0 0 0 16 0V6",
    ),
    (
        "model3d.cone",
        "M3 18L12 2l9 16M3 18a9 4 0 1 1 18 0 9 4 0 1 1-18 0",
    ),
    (
        "model3d.ring",
        "M12 4a10 8 0 1 1 0 16 10 8 0 1 1 0-16M12 9a4 3 0 1 1 0 6 4 3 0 1 1 0-6",
    ),
    (
        "model3d.pill",
        "M4 12l8-8a5.66 5.66 0 0 1 8 8l-8 8a5.66 5.66 0 0 1-8-8zM8 8l8 8",
    ),
];

// One geometry walk drives text focus, action targets and pixels for both hosts.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StageLayout {
    locked: bool,
    single: bool,
    full: bool,
    mesh: bool,
    sculpt: Option<bool>,
    material: bool,
    shapes: bool,
    readonly: bool,
}
impl StageLayout {
    pub fn new(state: &EditorState, model: Option<&Model3d>) -> Option<Self> {
        let m = model?;
        if !state.stage_active() {
            return None;
        }
        let part = &m.parts[m.active];
        let mesh = part.surface.is_some();
        let readonly = state.model_view_only(&state.selection.anchor);
        Some(Self {
            locked: part.locked || readonly,
            single: m.parts.len() == 1,
            full: m.parts.len() >= MAX_PARTS,
            mesh,
            sculpt: part.surface.as_ref().and_then(|s| s.sculpt).map(|c| c.0),
            material: state.editor_ui.stage.material_open,
            shapes: !mesh || state.editor_ui.stage.expanded_shapes,
            readonly,
        })
    }
    fn extra(self) -> f32 {
        (if self.shapes { SHAPES_H } else { 0. }) + if self.sculpt.is_some() { 36. } else { 0. }
    }
    pub fn height(self) -> f32 {
        780. + self.extra() + if self.material { 353. } else { 0. }
    }
    fn disabled(self, cell: Cell) -> bool {
        match cell {
            Cell::Tool(c) => {
                self.readonly
                    || match c {
                        C::Remove => self.locked || self.single,
                        C::Previous | C::Next => self.single,
                        C::Duplicate | C::Add => self.full,
                        C::Kind(_) | C::Sculpt(_) | C::FinishType(_) | C::Color(_) => self.locked,
                        _ => false,
                    }
            }
            Cell::Value(f) => self.readonly || self.locked && !f.is_view(),
            _ => false,
        }
    }
}
#[derive(Clone, Copy)]
enum Cell {
    Title(usize),
    Divider,
    Counter,
    Group,
    Axis(usize),
    Row(usize),
    Value(Field),
    Tool(C),
    Material,
    Geometry,
    Open,
    Export,
}
fn walk(x: f32, y: f32, width: f32, stage: Option<StageLayout>, mut visit: impl FnMut(Cell, Rect)) {
    let w = (width - 2. * PAD_X).max(1.);
    let r = |dx, dy, rw, rh| Rect::xywh(x + PAD_X + dx, y + dy, rw, rh);
    let half = (w - GAP) / 2.;
    let Some(stage) = stage else {
        visit(Cell::Open, r(0., 3., half, 32.));
        visit(Cell::Export, r(half + GAP, 3., half, 32.));
        visit(Cell::Divider, Rect::xywh(x, y + 45., width, 1.));
        return;
    };
    let div = |dy| Rect::xywh(x, y + dy, width, 1.);
    visit(Cell::Title(0), r(0., 11., w - 113., 25.));
    visit(Cell::Tool(C::Previous), r(w - 111., 10., 26., 27.));
    visit(Cell::Counter, r(w - 85., 10., 59., 27.));
    visit(Cell::Tool(C::Next), r(w - 26., 10., 26., 27.));
    visit(Cell::Value(Field::Name), r(0., 44., w - 59., 32.));
    visit(Cell::Tool(C::Visibility), r(w - 54., 46., 26., 28.));
    visit(Cell::Tool(C::Lock), r(w - 26., 46., 26., 28.));
    visit(Cell::Group, r(1., 79., w - 2., 22.));
    let third = (w - GAP * 2.) / 3.;
    for (i, c) in [C::Add, C::Duplicate, C::Remove].into_iter().enumerate() {
        visit(Cell::Tool(c), r(i as f32 * (third + GAP), 108., third, 29.));
    }
    visit(Cell::Divider, div(151.));
    let lead = (w * 0.18).clamp(32., 49.);
    let column = (w - lead - GAP * 2.) / 3.;
    visit(Cell::Title(1), r(0., 162., lead, 24.));
    for axis in 0..3 {
        let dx = lead + axis as f32 * (column + GAP);
        visit(Cell::Axis(axis), r(dx, 162., column, 24.));
    }
    for (i, field) in [
        Field::Position as fn(usize) -> Field,
        Field::Size,
        Field::Rotation,
    ]
    .into_iter()
    .enumerate()
    {
        let dy = 193. + i as f32 * 37.;
        visit(Cell::Row(i), r(0., dy, lead, 30.));
        for a in 0..3 {
            visit(
                Cell::Value(field(a)),
                r(lead + a as f32 * (column + GAP), dy, column, 30.),
            );
        }
    }
    visit(Cell::Divider, div(312.));
    visit(Cell::Title(2), r(0., 326., w - 110., 30.));
    visit(Cell::Value(Field::Color), r(w - 109., 326., 109., 30.));
    let sw = w / SWATCHES.len() as f32;
    for i in 0..SWATCHES.len() {
        visit(Cell::Tool(C::Color(i)), r(sw * i as f32, 361., sw, 28.));
    }
    visit(Cell::Geometry, r(0., 397., w, 30.));
    let offset = if let Some(has_relief) = stage.sculpt {
        if has_relief {
            visit(Cell::Value(Field::Depth), r(0., 434., half, 30.));
        }
        visit(
            Cell::Value(Field::Thickness),
            if has_relief {
                r(half + GAP, 434., half, 30.)
            } else {
                r(0., 434., w, 30.)
            },
        );
        36.
    } else {
        0.
    };
    if stage.shapes {
        visit(Cell::Tool(C::Sculpt(true)), r(0., offset + 502., half, 29.));
        visit(
            Cell::Tool(C::Sculpt(false)),
            r(half + GAP, offset + 502., half, 29.),
        );
        for (i, kind) in Solid::ALL.into_iter().enumerate() {
            visit(
                Cell::Tool(C::Kind(kind)),
                r(
                    (i % 3) as f32 * (third + GAP),
                    434. + offset + (i / 3) as f32 * 34.,
                    third,
                    29.,
                ),
            );
        }
    }
    let mut dy = stage.extra();
    visit(Cell::Material, r(0., dy + 435., w, 30.));
    if stage.material {
        let quarter = (w - 12.) * 0.25;
        for (i, finish) in Finish::ALL.into_iter().enumerate() {
            visit(
                Cell::Tool(C::FinishType(finish)),
                r(
                    (quarter + 4.) * (i % 4) as f32,
                    dy + 473. + (i / 4) as f32 * 31.,
                    quarter,
                    27.,
                ),
            );
        }
        for (i, f) in [
            Field::Opacity,
            Field::Openwork,
            Field::Metallic,
            Field::Roughness,
            Field::Specular,
            Field::Clearcoat,
            Field::CoatRoughness,
            Field::Sheen,
            Field::SheenRoughness,
            Field::Anisotropy,
            Field::TileSize,
            Field::Bump,
            Field::Smooth,
            Field::Emission,
        ]
        .into_iter()
        .enumerate()
        {
            visit(
                Cell::Value(f),
                r(
                    (half + GAP) * (i % 2) as f32,
                    dy + 570. + (i / 2) as f32 * 36.,
                    half,
                    30.,
                ),
            );
        }
        dy += 353.;
    }
    dy += 40.;
    visit(Cell::Divider, div(dy + 442.));
    visit(Cell::Title(3), r(0., dy + 453., w - 72., 26.));
    visit(Cell::Tool(C::Reset), r(w - 66., dy + 453., 66., 26.));
    for (i, f) in [
        Field::Orbit,
        Field::Tilt,
        Field::Zoom,
        Field::Fov,
        Field::Light,
        Field::FillLight,
    ]
    .into_iter()
    .enumerate()
    {
        visit(
            Cell::Value(f),
            r(
                (half + GAP) * (i % 2) as f32,
                dy + 486. + (i / 2) as f32 * 36.,
                half,
                30.,
            ),
        );
    }
    visit(Cell::Tool(C::Spin), r(0., dy + 597., half, 28.));
    visit(Cell::Tool(C::Shadows), r(half + GAP, dy + 597., half, 28.));
    visit(Cell::Tool(C::Softbox), r(0., dy + 631., w, 28.));
    visit(Cell::Divider, div(dy + 672.));
    visit(Cell::Export, r(0., dy + 690., w, 34.));
}

pub(super) fn actions(
    out: &mut Vec<(PropertyPanelAction, Rect)>,
    x: f32,
    y: f32,
    w: f32,
    stage: Option<StageLayout>,
) {
    walk(x, y, w, stage, |cell, rect| {
        if stage.is_some_and(|s| s.disabled(cell)) {
            return;
        }
        let action = match cell {
            Cell::Material => PropertyPanelAction::ToggleStageMaterial,
            Cell::Tool(c) => PropertyPanelAction::Model3d(c),
            Cell::Geometry if stage.is_some_and(|s| s.mesh) => {
                PropertyPanelAction::ToggleStageShapes
            }
            Cell::Open => PropertyPanelAction::OpenStage,
            Cell::Export => PropertyPanelAction::ExportGlb,
            _ => return,
        };
        out.push((action, rect));
    });
}
pub(super) fn fields(x: f32, y: f32, w: f32, stage: StageLayout) -> Vec<(PropertyFocus, Rect)> {
    let mut out = Vec::new();
    walk(x, y, w, Some(stage), |cell, rect| {
        if let Cell::Value(f) = cell {
            if !stage.disabled(cell) {
                out.push((PropertyFocus::Stage(f), rect));
            }
        }
    });
    out
}

fn slot(r: Rect, dx: f32, width: f32) -> Rect {
    Rect::xywh(r.origin.x + dx, r.origin.y, width.max(0.), r.size.y)
}
fn center(r: Rect) -> Point2D {
    r.origin + r.size * 0.5
}
fn icon(cx: &mut PaintCx<'_>, r: Rect, i: Icon, size: f32, color: Color) {
    draw_icon(
        cx.backend,
        i,
        center(r) - Point2D::splat(size * 0.5),
        size,
        color,
        1.5,
    );
}
fn text(cx: &mut PaintCx<'_>, r: Rect, s: &str, fg: Color, size: f32, align: f32, bold: bool) {
    let weight = if bold { 600 } else { 400 };
    let label = crate::util::ellipsize_to_width(s, (r.size.x - 1.).max(0.), |v| {
        text_metrics::measure_chrome_weighted(cx.backend, v, size, weight)
    });
    let w = text_metrics::measure_chrome_weighted(cx.backend, &label, size, weight);
    let layout = TextLayout::single_run(&label, "system-ui", size, fg.to_jian(), Point2D::ZERO)
        .with_font_weight(weight);
    cx.backend.draw_text(
        &layout,
        r.origin + Point2D::new((r.size.x - w) * align, r.size.y / 2. + size * 0.34),
    );
}
/// [`text`] for a translated label: one that is too long shrinks before it is
/// cut.
fn label_text(
    cx: &mut PaintCx<'_>,
    r: Rect,
    s: &str,
    fg: Color,
    size: f32,
    align: f32,
    bold: bool,
) {
    let weight = if bold { 600 } else { 400 };
    let natural = text_metrics::measure_chrome_weighted(cx.backend, s, size, weight);
    let fitted = size * (r.size.x - 1.) / natural.max(1.);
    text(cx, r, s, fg, fitted.clamp(size.min(9.), size), align, bold);
}
fn glyph_label(cx: &mut PaintCx<'_>, r: Rect, glyph: Icon, label: &str, fg: Color) {
    let natural = text_metrics::measure_chrome(cx.backend, label, 12.);
    let size = (12. * (r.size.x - 24.) / natural.max(1.)).min(12.);
    if size < 9. {
        icon(cx, r, glyph, 15., fg);
        return;
    }
    let w = text_metrics::measure_chrome(cx.backend, label, size);
    let left = (r.size.x - w - 20.) * 0.5;
    icon(cx, slot(r, left, 15.), glyph, 15., fg);
    text(cx, slot(r, left + 20., w + 2.), label, fg, size, 0., false);
}

pub(super) fn header(cx: &mut PaintCx<'_>, panel: &PropertyPanel, rect: Rect) -> f32 {
    let t = &panel.theme;
    let h = super::property_panel_inputs::TAB_HEIGHT;
    let r = Rect::xywh(
        rect.origin.x + PAD_X,
        rect.origin.y,
        rect.size.x - 2. * PAD_X,
        h,
    );
    icon(cx, slot(r, 0., 17.), Icon::Package, 17., t.primary);
    text(
        cx,
        slot(r, 25., r.size.x - 94.),
        &panel.snapshot.name,
        t.foreground,
        13.,
        0.,
        true,
    );
    text(
        cx,
        slot(r, r.size.x - 66., 66.),
        translate(panel.locale, "stage.title"),
        t.muted_foreground,
        11.,
        1.,
        false,
    );
    paint_section_divider(cx, t, rect.origin.x, rect.origin.y + h - 1., rect.size.x);
    rect.origin.y + h
}
fn compact(v: f32) -> String {
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" {
        "0".into()
    } else {
        s.into()
    }
}
#[allow(clippy::too_many_arguments)]
fn input(
    cx: &mut PaintCx<'_>,
    t: &Theme,
    edit: &EditContext<'_>,
    m: &Model3d,
    r: Rect,
    field: Field,
    locale: Locale,
    fg: Color,
) {
    let focus = PropertyFocus::Stage(field);
    let p = &m.parts[m.active];
    let focused = edit.input_at(focus);
    cx.backend.fill_round_rect(r, 7., t.muted);
    if focused.is_some() {
        cx.backend.stroke_round_rect(r, 7., t.primary, 1.5);
    }
    let mut value = slot(r, 5., r.size.x - 10.);
    let mut align = 0.5;
    let label = match field {
        Field::Name => {
            align = 0.;
            value = slot(r, 10., r.size.x - 19.);
            p.id.clone()
        }
        Field::Color => {
            let color = super::property_panel_snapshot::color_from_hex(&p.color).unwrap_or(fg);
            let swatch = Rect::xywh(r.origin.x + 7., center(r).y - 8., 16., 16.);
            cx.backend.fill_round_rect(swatch, 4., color);
            cx.backend.stroke_round_rect(swatch, 4., t.border, 1.);
            value = slot(r, 28., r.size.x - 32.);
            p.color.to_uppercase()
        }
        Field::Position(i) => compact(p.at[i]),
        Field::Size(i) => compact(p.size[i]),
        Field::Rotation(i) => format!("{}°", compact(p.rotate[i])),
        _ => {
            let (name, n, unit) = match field {
                Field::Depth => (
                    "model3d.depth",
                    p.surface.as_ref().and_then(|s| s.sculpt).unwrap().1,
                    "×",
                ),
                Field::Thickness => (
                    "model3d.lineWidth",
                    p.surface.as_ref().and_then(|s| s.sculpt).unwrap().2,
                    "×",
                ),
                Field::Opacity => ("model3d.opacity", p.opacity * 100., "%"),
                Field::Openwork => ("model3d.holes", p.openwork * 100., "%"),
                Field::Metallic => ("model3d.metal", p.metallic, ""),
                Field::Specular => ("model3d.specular", p.specular, ""),
                Field::Clearcoat => ("model3d.coat", p.clearcoat, ""),
                Field::CoatRoughness => ("model3d.coatBlur", p.coat_roughness, ""),
                Field::Sheen => ("model3d.sheen", p.sheen, ""),
                Field::SheenRoughness => ("model3d.napBlur", p.sheen_roughness, ""),
                Field::Anisotropy => ("model3d.anisotropy", p.anisotropy, ""),
                Field::Roughness => ("model3d.roughness", p.roughness, ""),
                Field::TileSize => ("model3d.tile", p.tile_size, ""),
                Field::Bump if p.finish == Finish::Fur => ("model3d.furLength", p.bump, "×"),
                Field::Bump => ("model3d.bump", p.bump, ""),
                Field::Smooth => ("model3d.smoothAngle", p.smooth, "°"),
                Field::Emission => ("model3d.glow", p.emission, ""),
                Field::Fov => ("model3d.fov", m.fov, "°"),
                Field::FillLight => ("model3d.fillLight", m.fill_light, ""),
                Field::Orbit => ("model3d.yaw", m.yaw, "°"),
                Field::Tilt => ("model3d.tilt", m.pitch, "°"),
                Field::Zoom => ("model3d.zoom", m.zoom * 100., "%"),
                _ => ("model3d.light", m.light, "°"),
            };
            // Reserve the measured label width, including the margin used
            // by text(). The opacity label is longer than a two-glyph axis.
            // Long names leave room for the number.
            let name = translate(locale, name);
            let cjk = matches!(locale, Locale::ZhCn | Locale::ZhTw);
            let lead = (text_metrics::measure_chrome_weighted(cx.backend, name, 11., 400).ceil()
                + 11.)
                .max(if cjk { 35. } else { 42. })
                .min((r.size.x - 47.).max(42.));
            label_text(
                cx,
                slot(r, 9., lead - 7.),
                name,
                t.muted_foreground,
                11.,
                0.,
                false,
            );
            value = slot(r, lead, r.size.x - lead - 9.);
            align = 1.;
            format!("{}{unit}", compact(n))
        }
    };
    if let Some(input) = focused {
        super::property_panel_inputs::paint_text_input_view_value(
            cx,
            t,
            input,
            value,
            12.,
            2.,
            center(r).y + 4.,
            edit.now_ms,
        );
    } else {
        let size = if text_metrics::measure_chrome(cx.backend, &label, 12.) > value.size.x
            && !matches!(field, Field::Name)
        {
            10.5
        } else {
            12.
        };
        text(
            cx,
            value,
            &label,
            fg,
            size,
            align,
            matches!(field, Field::Name),
        );
    }
}

#[path = "property_panel_3d_buttons.rs"]
mod buttons;
use buttons::button;
pub(super) fn paint(
    panel: &PropertyPanel,
    cx: &mut PaintCx<'_>,
    m: &Model3d,
    edit: &EditContext<'_>,
    rect: Rect,
    stage: Option<StageLayout>,
) {
    let t = &panel.theme;
    let p = &m.parts[m.active];
    let word = |key| translate(panel.locale, key);
    let titles = [
        word("model3d.part"),
        word("model3d.axes"),
        word("model3d.appearance"),
        word("model3d.view"),
    ];
    let labels = [
        word("model3d.position"),
        word("model3d.size"),
        word("model3d.rotation"),
    ];
    walk(
        rect.origin.x,
        rect.origin.y,
        rect.size.x,
        stage,
        |cell, r| {
            let disabled = stage.is_some_and(|s| s.disabled(cell));
            let fg = if disabled {
                t.muted_foreground
            } else {
                t.foreground
            };
            let w = r.size.x;
            match cell {
                Cell::Title(i) => label_text(cx, r, titles[i], fg, 13., 0., true),
                Cell::Divider => cx.backend.fill_rect(r, t.border),
                Cell::Row(i) => label_text(cx, r, labels[i], t.muted_foreground, 12., 0., false),
                Cell::Axis(i) => {
                    let [r8, g, b] = if t.card.r > 0.5 {
                        [[192, 49, 69], [16, 134, 78], [33, 98, 211]][i]
                    } else {
                        [[255, 132, 137], [83, 211, 142], [104, 166, 255]][i]
                    };
                    text(
                        cx,
                        r,
                        ["X", "Y", "Z"][i],
                        Color::rgb_u8(r8, g, b),
                        12.,
                        0.5,
                        true,
                    );
                }
                Cell::Counter => text(
                    cx,
                    r,
                    &format!("{} / {}", m.active + 1, m.parts.len()),
                    t.muted_foreground,
                    11.,
                    0.5,
                    false,
                ),
                Cell::Group => {
                    let group = if p.group.is_empty() {
                        word("model3d.ungrouped")
                    } else {
                        &p.group
                    };
                    icon(
                        cx,
                        slot(r, 0., 14.),
                        Icon::FolderOpen,
                        13.,
                        t.muted_foreground,
                    );
                    text(
                        cx,
                        slot(r, 20., w - 20.),
                        group,
                        t.muted_foreground,
                        11.,
                        0.,
                        false,
                    );
                }
                Cell::Value(f) => input(cx, t, edit, m, r, f, panel.locale, fg),
                Cell::Tool(c) => button(cx, t, m, r, c, panel.locale, disabled),
                Cell::Open | Cell::Export => {
                    let export = matches!(cell, Cell::Export);
                    let (surface, ink, i, s) = if export {
                        (
                            t.primary,
                            t.primary_foreground,
                            Icon::Download,
                            word("model3d.exportGlb"),
                        )
                    } else {
                        (t.muted, fg, Icon::Package, word("model3d.openStage"))
                    };
                    cx.backend.fill_round_rect(r, 8., surface);
                    glyph_label(cx, r, i, s, ink);
                }
                Cell::Material => {
                    let open = stage.is_some_and(|s| s.material);
                    cx.backend.fill_round_rect(r, 7., t.muted);
                    icon(cx, slot(r, 7., 16.), Icon::Palette, 15., t.muted_foreground);
                    text(
                        cx,
                        slot(r, 30., w - 58.),
                        &format!(
                            "{} · {}",
                            word("model3d.material"),
                            word(p.finish.label_key())
                        ),
                        fg,
                        11.,
                        0.,
                        false,
                    );
                    icon(
                        cx,
                        slot(r, w - 22., 16.),
                        if open {
                            Icon::ChevronUp
                        } else {
                            Icon::ChevronDown
                        },
                        14.,
                        t.muted_foreground,
                    );
                }
                Cell::Geometry => {
                    if let Some(mesh) = &p.surface {
                        let open = stage.is_some_and(|s| s.shapes);
                        cx.backend.fill_round_rect(r, 7., t.muted);
                        icon(cx, slot(r, 7., 16.), Icon::Package, 15., t.muted_foreground);
                        let count = mesh.mesh.indices().len() / 3;
                        let s = if open {
                            word("model3d.replaceMesh").to_owned()
                        } else {
                            let key = match stage.and_then(|s| s.sculpt) {
                                Some(true) => "model3d.reliefFaces",
                                Some(false) => "model3d.sweepFaces",
                                None => "model3d.meshFaces",
                            };
                            translate_with(panel.locale, key, &[("count", &count.to_string())])
                        };
                        label_text(cx, slot(r, 30., w - 58.), &s, fg, 11., 0., false);
                        icon(
                            cx,
                            slot(r, w - 22., 16.),
                            if open {
                                Icon::ChevronUp
                            } else {
                                Icon::ChevronDown
                            },
                            14.,
                            t.muted_foreground,
                        );
                    } else {
                        text(
                            cx,
                            r,
                            word("model3d.shape"),
                            t.muted_foreground,
                            12.,
                            0.,
                            false,
                        );
                    }
                }
            }
        },
    );
}
