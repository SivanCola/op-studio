//! Shared screen-space surfaces and typography for CAD controls.
use super::PaintCx;
use crate::{widgets::text_metrics, Color, TextLayout, Theme};
use crate::{Point2D as P, Rect};

pub(super) const CLOSE: &str = "M6 6l12 12M6 18L18 6";
pub(super) const PART: &str = "M2 8l13-5 7 6-13 5zM2 8v6l7 6 13-5V9M9 14v6M10 8l4-1";
pub(super) const CUBE: &str = "M3 7l9-5 9 5v10l-9 5-9-5zM3 7l9 5 9-5M12 12v10";
pub(super) const FOLDER: &str = "M3 18V5h6l3 3h8v3M3 19l3-8h16l-3 8z";
pub(super) const LAYERS: &str = "M2 7l10-5 10 5-10 5zM2 12l10 5 10-5M2 17l10 5 10-5";
pub(super) const CHECK: &str = "M5 12l5 5 9-10";
pub(super) const RULER: &str = "M3 15L15 3l6 6L9 21zM7 11l3 3M11 7l2 2M15 3l3 3";

pub(super) fn card(cx: &mut PaintCx<'_>, r: Rect, t: &Theme) {
    let light = t.background.r > 0.5;
    let shadow = Color::rgb_u8(14, 24, 43).with_alpha(if light { 0.11 } else { 0.26 });
    cx.backend.fill_drop_shadow(
        Rect {
            origin: r.origin + P::Y * 4.,
            ..r
        },
        12.,
        12.,
        shadow,
    );
    cx.backend.fill_round_rect(r, 12., t.popover);
    cx.backend.stroke_round_rect(r, 12., t.border, 1.);
}

pub(super) fn accent(t: &Theme) -> Color {
    // Primary is tuned for filled controls. Keep small accent text legible.
    if t.background.r > 0.5 {
        Color::rgb_u8(27, 96, 205)
    } else {
        Color::rgb_u8(133, 188, 255)
    }
}

pub(super) fn success(t: &Theme) -> Color {
    if t.background.r > 0.5 {
        Color::rgb_u8(14, 119, 81)
    } else {
        Color::rgb_u8(87, 211, 159)
    }
}

pub(super) fn rule(cx: &mut PaintCx<'_>, r: Rect, y: f32, t: &Theme) {
    cx.backend.fill_rect(
        Rect::xywh(
            r.origin.x + 12.,
            r.origin.y + y,
            (r.size.x - 24.).max(0.),
            1.,
        ),
        t.border.with_alpha(0.55),
    );
}

pub(super) fn icon(cx: &mut PaintCx<'_>, at: P, path: &str, size: f32, color: Color) {
    cx.backend
        .stroke_svg_path(path, (at - P::splat(size * 0.5)).round(), size, color, 1.65);
}

enum Style {
    Left,
    Right,
    Center,
    Heading,
}

const BODY_WEIGHT: u16 = 500;

pub(super) fn measure(cx: &mut PaintCx<'_>, text: &str) -> f32 {
    text_metrics::measure_chrome_weighted(cx.backend, text, 12., BODY_WEIGHT)
}

pub(super) fn left(cx: &mut PaintCx<'_>, at: P, width: f32, text: &str, color: Color) {
    draw(cx, at, width, text, color, Style::Left);
}

pub(super) fn right(cx: &mut PaintCx<'_>, at: P, width: f32, text: &str, color: Color) {
    draw(cx, at, width, text, color, Style::Right);
}

pub(super) fn label(cx: &mut PaintCx<'_>, at: P, width: f32, text: &str, color: Color) {
    draw(cx, at, width, text, color, Style::Center);
}

pub(super) fn heading(cx: &mut PaintCx<'_>, at: P, width: f32, text: &str, color: Color) {
    draw(cx, at, width, text, color, Style::Heading);
}

fn draw(cx: &mut PaintCx<'_>, at: P, width: f32, text: &str, color: Color, style: Style) {
    if width < 8. {
        return;
    }
    let (size, weight) = if matches!(style, Style::Heading) {
        (14., 600)
    } else {
        (12., BODY_WEIGHT)
    };
    let mut width_of = |s: &str| text_metrics::measure_chrome_weighted(cx.backend, s, size, weight);
    let s = crate::util::ellipsize_to_width(text, width, &mut width_of);
    let dx = match style {
        Style::Left | Style::Heading => 0.,
        Style::Center => width_of(&s) * 0.5,
        Style::Right => width_of(&s),
    };
    let layout = TextLayout::single_run(&s, "system-ui", size, color.to_jian(), P::ZERO)
        .with_font_weight(weight);
    cx.backend
        .draw_text(&layout, (at + P::new(-dx, size * 0.33)).round());
}
