//! VariablesPanel dropdown / popover painting (row overflow menu,
//! preset / add-variable / theme / variant menus, axis dropdown) —
//! split from `paint.rs` to honor the 800-line cap.

use super::paint::paint_text;
use super::*;
use crate::widgets::button::paint_button_feedback_wash;
use crate::widgets::property_panel_inputs::{paint_popover_card, paint_surface_pill};
use crate::widgets::{draw_icon, Icon, PaintCx};
use crate::{Point2D, Rect};
use op_editor_core::variables_panel_state::PresetMenuButton;
use op_editor_core::VariablesPanelButton;

fn paint_feedback(
    panel: &VariablesPanel,
    cx: &mut PaintCx<'_>,
    target: VariablesPanelButton,
    rect: Rect,
    radius: f32,
) {
    let hovered = panel.hover == Some(target);
    let pressed = panel.pressed == Some(target);
    if hovered || pressed {
        paint_button_feedback_wash(cx.backend, &panel.theme, rect, radius, hovered, pressed);
    }
}

fn preset_menu_row(button: PresetMenuButton) -> usize {
    match button {
        PresetMenuButton::SaveCurrent | PresetMenuButton::NameInput => 0,
        PresetMenuButton::Load(idx) | PresetMenuButton::Delete(idx) => 1 + idx,
        PresetMenuButton::Import => 2,
        PresetMenuButton::Export => 3,
    }
}

pub(super) fn paint_menus(
    panel: &VariablesPanel,
    cx: &mut PaintCx<'_>,
    rect: Rect,
    labels: &VariablePanelLabels,
) {
    let theme = panel.theme;
    // Row `⋯` overflow menu — Rename + a destructive Delete (TS
    // `variable-row.tsx:183-211`). Painted manually instead of via
    // `paint_popover_rows` for the destructive tint on Delete.
    if let Some((_, menu)) = panel.row_menu_rect(rect) {
        paint_popover_card(cx, &theme, menu, 12.0);
        let rows = [
            (labels.rename, Icon::Pencil, theme.popover_foreground),
            (labels.delete, Icon::Trash, theme.destructive),
        ];
        for (idx, (label, icon, color)) in rows.iter().enumerate() {
            let row_y = menu.origin.y + idx as f32 * ADD_VARIABLE_MENU_ROW_HEIGHT;
            paint_feedback(
                panel,
                cx,
                VariablesPanelButton::RowMenuItem(idx),
                Rect {
                    origin: Point2D::new(menu.origin.x + 4.0, row_y + 3.0),
                    size: Point2D::new(menu.size.x - 8.0, ADD_VARIABLE_MENU_ROW_HEIGHT - 6.0),
                },
                8.0,
            );
            draw_icon(
                cx.backend,
                *icon,
                Point2D::new(menu.origin.x + 12.0, row_y + 8.5),
                13.0,
                *color,
                1.6,
            );
            paint_text(cx, label, 12.0, *color, menu.origin.x + 33.0, row_y + 20.0);
        }
    }
    if panel.preset_menu_open {
        paint_popover_rows(
            cx,
            theme,
            panel.preset_menu_rect(rect),
            &[
                labels.save_preset,
                labels.no_presets,
                labels.import,
                labels.export,
            ],
            match panel.hover {
                Some(VariablesPanelButton::PresetMenuItem(button)) => Some(preset_menu_row(button)),
                _ => None,
            },
            match panel.pressed {
                Some(VariablesPanelButton::PresetMenuItem(button)) => Some(preset_menu_row(button)),
                _ => None,
            },
        );
    }
    if panel.add_menu_open {
        paint_popover_rows(
            cx,
            theme,
            add_variable_menu_rect(rect),
            &[labels.color, labels.number, labels.string],
            match panel.hover {
                Some(VariablesPanelButton::AddVariableMenuItem(idx)) => Some(idx),
                _ => None,
            },
            match panel.pressed {
                Some(VariablesPanelButton::AddVariableMenuItem(idx)) => Some(idx),
                _ => None,
            },
        );
    }
    if let Some(axis) = panel.theme_menu_open.as_deref() {
        let mut rows = vec![labels.rename];
        if panel.theme_tab_labels().len() > 1 {
            rows.push(labels.delete);
        }
        paint_popover_rows(
            cx,
            theme,
            panel.theme_menu_rect(rect, axis),
            &rows,
            match panel.hover {
                Some(VariablesPanelButton::ThemeMenuItem(idx)) => Some(idx),
                _ => None,
            },
            match panel.pressed {
                Some(VariablesPanelButton::ThemeMenuItem(idx)) => Some(idx),
                _ => None,
            },
        );
    }
    if let Some(value) = panel.variant_menu_open.as_deref() {
        let mut rows = vec![labels.rename];
        if panel.variant_column_labels().len() > 1 {
            rows.push(labels.delete);
        }
        paint_popover_rows(
            cx,
            theme,
            panel.variant_menu_rect(rect, value),
            &rows,
            match panel.hover {
                Some(VariablesPanelButton::VariantMenuItem(idx)) => Some(idx),
                _ => None,
            },
            match panel.pressed {
                Some(VariablesPanelButton::VariantMenuItem(idx)) => Some(idx),
                _ => None,
            },
        );
    }
    paint_axis_dropdown(panel, cx, rect);
}

impl VariablesPanel {
    pub(super) fn menu_left(rect: Rect, left: f32, width: f32) -> f32 {
        let min = rect.origin.x + PAD_X;
        left.clamp(min, (rect.origin.x + rect.size.x - PAD_X - width).max(min))
    }

    pub(super) fn axis_dropdown(&self, rect: Rect) -> Option<(&AxisChip, &[String], Rect)> {
        let axis = self.dropdown_open.as_deref()?;
        let (_, chip) = self.active_chip()?;
        if chip.axis != axis {
            return None;
        }
        let values = self.axis_values(axis)?;
        let anchor = self.chip_rect(rect);
        let top = anchor.origin.y + anchor.size.y + 4.0;
        let rows = self.dropdown_rows(
            values.len(),
            rect.origin.y + rect.size.y - RESIZE_EDGE_PX - top,
        );
        let menu = Rect::xywh(
            Self::menu_left(rect, anchor.origin.x, DROPDOWN_WIDTH),
            top,
            DROPDOWN_WIDTH,
            rows.visible as f32 * DROPDOWN_ROW_HEIGHT,
        );
        Some((chip, values, menu))
    }

    pub(super) fn dropdown_rows(
        &self,
        total: usize,
        space: f32,
    ) -> crate::widgets::menu_bounds::Rows {
        crate::widgets::menu_bounds::Rows::new(
            total,
            DROPDOWN_ROW_HEIGHT,
            space,
            self.dropdown_offset,
        )
    }

    pub(crate) fn scroll_menu(
        &mut self,
        state: &mut EditorState,
        rect: Rect,
        point: Point2D,
        delta: f32,
    ) -> Option<bool> {
        if let Some((_, values, menu)) = self.axis_dropdown(rect) {
            if menu.contains(point) {
                let rows = self.dropdown_rows(values.len(), menu.size.y);
                let next = rows.scroll(delta);
                self.dropdown_offset = next;
                state.editor_ui.axis_dropdown_offset = next;
                state.editor_ui.variables_panel_hover = self.hover_at(rect, point);
                return Some(next != rows.first);
            }
        }
        self.row_menu_rect(rect)
            .filter(|(_, menu)| menu.contains(point))
            .map(|_| false)
    }
}

fn paint_axis_dropdown(panel: &VariablesPanel, cx: &mut PaintCx<'_>, rect: Rect) {
    let theme = panel.theme;
    let Some((chip, values, menu_rect)) = panel.axis_dropdown(rect) else {
        return;
    };
    paint_popover_card(cx, &theme, menu_rect, 12.0);
    let rows = panel.dropdown_rows(values.len(), menu_rect.size.y);
    for (slot, i) in rows.range().enumerate() {
        let v = &values[i];
        let row_y = menu_rect.origin.y + slot as f32 * DROPDOWN_ROW_HEIGHT;
        paint_feedback(
            panel,
            cx,
            VariablesPanelButton::DropdownItem(i),
            Rect {
                origin: Point2D::new(menu_rect.origin.x + 4.0, row_y + 3.0),
                size: Point2D::new(menu_rect.size.x - 8.0, DROPDOWN_ROW_HEIGHT - 6.0),
            },
            8.0,
        );
        if *v == chip.value {
            let highlight = Rect {
                origin: Point2D::new(menu_rect.origin.x + 4.0, row_y + 3.0),
                size: Point2D::new(menu_rect.size.x - 8.0, DROPDOWN_ROW_HEIGHT - 6.0),
            };
            paint_surface_pill(cx, &theme, highlight, 8.0, theme.muted);
        }
        let label = crate::widgets::settings_form::ellipsize(cx, v, menu_rect.size.x - 24.0, 13.0);
        paint_text(
            cx,
            &label,
            13.0,
            theme.foreground,
            menu_rect.origin.x + 12.0,
            row_y + 23.0,
        );
    }
    rows.scrollbar(cx, menu_rect, 0.0, theme.muted_foreground);
}

fn paint_popover_rows(
    cx: &mut PaintCx<'_>,
    theme: Theme,
    rect: Rect,
    rows: &[&str],
    hover_row: Option<usize>,
    pressed_row: Option<usize>,
) {
    paint_popover_card(cx, &theme, rect, 12.0);
    for (idx, label) in rows.iter().enumerate() {
        let row_y = rect.origin.y + idx as f32 * ADD_VARIABLE_MENU_ROW_HEIGHT;
        let hovered = hover_row == Some(idx);
        let pressed = pressed_row == Some(idx);
        if hovered || pressed {
            paint_button_feedback_wash(
                cx.backend,
                &theme,
                Rect {
                    origin: Point2D::new(rect.origin.x + 4.0, row_y + 3.0),
                    size: Point2D::new(rect.size.x - 8.0, ADD_VARIABLE_MENU_ROW_HEIGHT - 6.0),
                },
                8.0,
                hovered,
                pressed,
            );
        }
        paint_text(
            cx,
            label,
            12.0,
            theme.popover_foreground,
            rect.origin.x + 12.0,
            row_y + 20.0,
        );
    }
}
