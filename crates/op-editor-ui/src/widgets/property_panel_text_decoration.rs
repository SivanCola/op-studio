//! Underline and strikethrough, the last row of the Typography section.
//! Unlike the alignment rows both can be on at once.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel::PropertyPanelAction;
use crate::widgets::property_panel_inputs::PAD_X;
use crate::widgets::property_panel_snapshot::TextSummary;
use crate::widgets::property_panel_text::{text_button_height, ALIGN_LABEL_H};
use crate::widgets::PaintCx;
use crate::{Point2D, Rect, TextLayout};
use op_editor_core::node_extras::TextDecoration;

const ROW_GAP: f32 = 6.0;
const ICON: f32 = 16.0;
const DECORATIONS: [(TextDecoration, Icon); 2] = [
    (TextDecoration::Underline, Icon::Underline),
    (TextDecoration::Strikethrough, Icon::Strikethrough),
];

pub(crate) fn decoration_height(touch_controls: bool) -> f32 {
    ROW_GAP + ALIGN_LABEL_H + text_button_height(touch_controls)
}

/// The two buttons of a row whose section content starts at `x`.
pub(crate) fn decoration_action_rects(
    x: f32,
    y: f32,
    usable_w: f32,
    touch_controls: bool,
) -> [(PropertyPanelAction, Rect); 2] {
    let half = usable_w / 2.0;
    [0, 1].map(|index| {
        (
            PropertyPanelAction::ToggleTextDecoration(DECORATIONS[index].0),
            Rect::xywh(
                x + PAD_X + index as f32 * half,
                y + ROW_GAP + ALIGN_LABEL_H,
                half,
                text_button_height(touch_controls),
            ),
        )
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn paint_decoration_row(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    locale: op_editor_core::Locale,
    text: &TextSummary,
    touch_controls: bool,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let caption = TextLayout::single_run(
        op_i18n::translate(locale, "text.decoration"),
        "system-ui",
        11.0,
        theme.muted_foreground.to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend
        .draw_text(&caption, Point2D::new(x + PAD_X, y + ROW_GAP + 13.0));
    let cells = decoration_action_rects(x, y, width - PAD_X * 2.0, touch_controls);
    for (((_, cell), (_, icon)), on) in cells
        .iter()
        .zip(DECORATIONS)
        .zip([text.underline, text.strikethrough])
    {
        if on {
            cx.backend.fill_round_rect(*cell, 6.0, theme.primary);
        }
        let color = if on {
            theme.primary_foreground
        } else {
            theme.foreground
        };
        let origin = Point2D::new(
            cell.origin.x + (cell.size.x - ICON) / 2.0,
            cell.origin.y + (cell.size.y - ICON) / 2.0,
        );
        draw_icon(cx.backend, icon, origin, ICON, color, 1.5);
    }
    y + decoration_height(touch_controls)
}
