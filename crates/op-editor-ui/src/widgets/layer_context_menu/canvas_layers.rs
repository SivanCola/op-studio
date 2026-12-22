use super::*;
use crate::widgets::layer_panel_walkers::{icon_for_node, kind_label};
use crate::widgets::settings_form::{draw_text, ellipsize};
use op_editor_core::editor_ui_state::pickers::CanvasLayerPicker;
use op_editor_core::{NodeId, PenNodeExt};

const WIDTH: f32 = 232.0;
const HEIGHT: f32 = 28.0;

#[derive(Debug, PartialEq)]
pub enum PickerHit {
    Header,
    Layer(NodeId),
    Padding,
    Outside,
}

impl LayerContextMenu {
    pub fn with_picker(
        mut self,
        mut path: Vec<NodeId>,
        width: f32,
        height: f32,
    ) -> LayerContextMenuState {
        let combined = WIDTH + LAYER_CONTEXT_MENU_WIDTH;
        let right = self.state.anchor_x + combined <= width || self.state.anchor_x < width / 2.0;
        let left = if right {
            self.state.anchor_x
        } else {
            self.state.anchor_x - combined
        };
        let left = left.clamp(0.0, (width - combined).max(0.0));
        self.state.anchor_x = if right { left } else { left + WIDTH };
        let menu_height = self.rect().size.y + ROW_HEIGHT;
        self.state.anchor_y = self.state.anchor_y.min((height - menu_height).max(0.0));
        path.reverse();
        let capacity = path
            .len()
            .min((((height - PAD_Y * 2.0) / HEIGHT) as usize).max(1));
        let picker_height = capacity as f32 * HEIGHT + PAD_Y * 2.0;
        self.state.picker = Some(CanvasLayerPicker {
            layers: path,
            left: if right {
                left + LAYER_CONTEXT_MENU_WIDTH
            } else {
                left
            },
            top: self.state.anchor_y.min((height - picker_height).max(0.0)),
            capacity,
            offset: 0,
            expanded: false,
            preview: None,
        });
        self.state
    }

    pub fn picker_hit(&self, point: Point2D) -> PickerHit {
        let Some(picker) = &self.state.picker else {
            return PickerHit::Outside;
        };
        if picker.expanded && picker_rect(picker).contains(point) {
            let local = point.y - picker.top - PAD_Y;
            if local >= 0.0 && local < picker.capacity as f32 * HEIGHT {
                let index = picker.offset + (local / HEIGHT) as usize;
                if let Some(id) = picker.layers.get(index) {
                    return PickerHit::Layer(id.clone());
                }
            }
            return PickerHit::Padding;
        }
        if self.rect().contains(point) && point.y < self.state.anchor_y + PAD_Y + ROW_HEIGHT {
            return PickerHit::Header;
        }
        PickerHit::Outside
    }

    pub fn paint_picker(&self, cx: &mut PaintCx<'_>, state: &EditorState) {
        let Some(picker) = &self.state.picker else {
            return;
        };
        let theme = self.theme.to_jian_kit_theme(crate::Density::Default, false);
        let rect = self.rect();
        let color = self.theme.foreground;
        let left = rect.origin.x;
        let top = rect.origin.y + PAD_Y;
        let arrow = if picker.left < left {
            Icon::ChevronLeft
        } else {
            Icon::ChevronRight
        };
        if picker.expanded {
            self.highlight_picker_row(cx, rect, top, ROW_HEIGHT);
        }
        draw_icon(
            cx.backend,
            Icon::Layers,
            Point2D::new(left + 14.0, top + 9.0),
            ICON_SIZE,
            color,
            1.4,
        );
        draw_icon(
            cx.backend,
            arrow,
            Point2D::new(left + rect.size.x - 24.0, top + 9.0),
            ICON_SIZE,
            color,
            1.4,
        );
        let title = op_i18n::translate(self.locale, "interactions.param.pickLayer");
        let title = ellipsize(cx, title, rect.size.x - 66.0, ROW_FONT);
        draw_text(cx, &title, ROW_FONT, color, left + 40.0, top + 21.0);
        if !picker.expanded {
            return;
        }
        let card = picker_rect(picker);
        let panel = div()
            .id("op-canvas-layer-picker")
            .size_full()
            .rounded(8.0)
            .bg(self.theme.card)
            .border_1()
            .border_color(self.theme.border);
        let _ = paint_element_into(cx.backend, card, &theme, panel);
        for (index, id) in picker
            .layers
            .iter()
            .skip(picker.offset)
            .take(picker.capacity)
            .enumerate()
        {
            let Some(node) = op_editor_core::walkers::find_node(state.active_children(), id) else {
                continue;
            };
            let top = picker.top + PAD_Y + index as f32 * HEIGHT;
            if picker.preview.as_ref() == Some(id) {
                self.highlight_picker_row(cx, card, top, HEIGHT);
            }
            draw_icon(
                cx.backend,
                icon_for_node(node),
                Point2D::new(picker.left + 12.0, top + 7.0),
                ICON_SIZE,
                color,
                1.4,
            );
            let name = node
                .base()
                .name
                .as_deref()
                .filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| kind_label(node));
            let label = ellipsize(cx, name, WIDTH - 50.0, ROW_FONT);
            draw_text(cx, &label, ROW_FONT, color, picker.left + 36.0, top + 19.0);
        }
        if picker.layers.len() > picker.capacity {
            let step = HEIGHT * picker.capacity as f32 / picker.layers.len() as f32;
            let thumb = Rect {
                origin: Point2D::new(
                    picker.left + WIDTH - 5.0,
                    picker.top + PAD_Y + step * picker.offset as f32,
                ),
                size: Point2D::new(3.0, step * picker.capacity as f32),
            };
            let bar = div()
                .id("op-picker-scroll")
                .size_full()
                .rounded(2.0)
                .bg(self.theme.foreground);
            let _ = paint_element_into(cx.backend, thumb, &theme, bar);
        }
    }

    fn highlight_picker_row(&self, cx: &mut PaintCx<'_>, card: Rect, top: f32, height: f32) {
        let rect = Rect {
            origin: Point2D::new(card.origin.x + 4.0, top + 2.0),
            size: Point2D::new(card.size.x - 8.0, height - 4.0),
        };
        let theme = self.theme.to_jian_kit_theme(crate::Density::Default, false);
        let row = div()
            .id("op-picker-highlight")
            .size_full()
            .rounded(4.0)
            .bg(self.theme.row_selected);
        let _ = paint_element_into(cx.backend, rect, &theme, row);
    }
}

fn picker_rect(picker: &CanvasLayerPicker) -> Rect {
    Rect {
        origin: Point2D::new(picker.left, picker.top),
        size: Point2D::new(WIDTH, PAD_Y * 2.0 + picker.capacity as f32 * HEIGHT),
    }
}
