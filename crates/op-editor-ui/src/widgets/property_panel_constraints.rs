//! Constraint rows of the Layer section: which edges of its frame a layer
//! follows when the frame is resized. One row per axis, its caption naming
//! the current choice.

use crate::theme::Theme;
use crate::widgets::icons::Icon;
use crate::widgets::property_panel::PropertyPanelAction;
use crate::widgets::property_panel_inputs::PAD_X;
use crate::widgets::property_panel_text::{text_button_height, ALIGN_LABEL_H};
use crate::widgets::PaintCx;
use crate::{Point2D, Rect, TextLayout};
use jian_ops_schema::constraints::{Constraints, HConstraint, VConstraint};

const ROW_GAP: f32 = 6.0;

const HORIZONTAL: [(HConstraint, Icon, &str); 5] = [
    (HConstraint::Left, Icon::AlignLeft, "constraints.left"),
    (
        HConstraint::Center,
        Icon::AlignCenterH,
        "constraints.center",
    ),
    (HConstraint::Right, Icon::AlignRight, "constraints.right"),
    (
        HConstraint::LeftRight,
        Icon::DistributeH,
        "constraints.leftRight",
    ),
    (HConstraint::Scale, Icon::Maximize, "constraints.scale"),
];

const VERTICAL: [(VConstraint, Icon, &str); 5] = [
    (VConstraint::Top, Icon::AlignTop, "constraints.top"),
    (
        VConstraint::Center,
        Icon::AlignCenterV,
        "constraints.center",
    ),
    (VConstraint::Bottom, Icon::AlignBottom, "constraints.bottom"),
    (
        VConstraint::TopBottom,
        Icon::DistributeV,
        "constraints.topBottom",
    ),
    (VConstraint::Scale, Icon::Maximize, "constraints.scale"),
];

fn row_height(touch_controls: bool) -> f32 {
    ROW_GAP + ALIGN_LABEL_H + text_button_height(touch_controls)
}

pub(crate) fn constraints_height(touch_controls: bool) -> f32 {
    row_height(touch_controls) * 2.0
}

/// The buttons of both rows, below `y`.
pub(crate) fn constraint_action_rects(
    x: f32,
    y: f32,
    width: f32,
    touch_controls: bool,
) -> Vec<(PropertyPanelAction, Rect)> {
    let cell = |row: usize, index: usize| {
        let cell_w = (width - PAD_X * 2.0) / 5.0;
        Rect::xywh(
            x + PAD_X + index as f32 * cell_w,
            y + row as f32 * row_height(touch_controls) + ROW_GAP + ALIGN_LABEL_H,
            cell_w,
            text_button_height(touch_controls),
        )
    };
    let horizontal = HORIZONTAL.iter().enumerate().map(|(index, (value, ..))| {
        (
            PropertyPanelAction::SetHorizontalConstraint(*value),
            cell(0, index),
        )
    });
    let vertical = VERTICAL.iter().enumerate().map(|(index, (value, ..))| {
        (
            PropertyPanelAction::SetVerticalConstraint(*value),
            cell(1, index),
        )
    });
    horizontal.chain(vertical).collect()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_constraints(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    locale: op_editor_core::Locale,
    current: Constraints,
    touch_controls: bool,
    x: f32,
    y: f32,
    width: f32,
) {
    let row = Rect::xywh(x, y, width, row_height(touch_controls));
    let h = HORIZONTAL.map(|(value, icon, key)| (value == current.h, icon, key));
    paint_row(cx, theme, locale, "constraints.h", h, row);
    let v = VERTICAL.map(|(value, icon, key)| (value == current.v, icon, key));
    let below = Rect::xywh(x, y + row.size.y, width, row.size.y);
    paint_row(cx, theme, locale, "constraints.v", v, below);
}

fn paint_row(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    locale: op_editor_core::Locale,
    title: &'static str,
    cells: [(bool, Icon, &'static str); 5],
    row: Rect,
) {
    let active = cells.iter().position(|(active, ..)| *active).unwrap_or(0);
    let width = row.size.x - PAD_X * 2.0;
    let caption = crate::widgets::text_metrics::fit_chrome(
        cx.backend,
        &format!(
            "{} · {}",
            op_i18n::translate(locale, title),
            op_i18n::translate(locale, cells[active].2)
        ),
        width,
        11.0,
    );
    let caption = TextLayout::single_run(
        &caption,
        "system-ui",
        11.0,
        theme.muted_foreground.to_jian(),
        Point2D::new(0.0, 0.0),
    );
    let y = row.origin.y + ROW_GAP;
    cx.backend
        .draw_text(&caption, Point2D::new(row.origin.x + PAD_X, y + 13.0));
    let icons = cells.map(|(_, icon, _)| icon.paths());
    jian_widgets::components::toggle_group::ToggleGroup {
        options: &[""; 5],
        icons: Some(&icons),
        active,
        hover: None,
        font_size: 12.0,
    }
    .paint(
        cx.backend,
        Rect::xywh(
            row.origin.x + PAD_X,
            y + ALIGN_LABEL_H,
            width,
            row.size.y - ROW_GAP - ALIGN_LABEL_H,
        ),
        &crate::widgets::button::tokens_from_theme(theme),
    );
}

#[cfg(test)]
#[path = "property_panel_constraints_tests.rs"]
mod tests;
