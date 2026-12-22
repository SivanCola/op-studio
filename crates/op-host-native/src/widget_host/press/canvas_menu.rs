use super::{press_flow, Point2D, WidgetHostNative};
use op_editor_core::selection_resolve::resolve_canvas_depth_targets;
use op_editor_core::Tool;
use op_editor_ui::widgets::layer_context_menu::{LayerContextMenu, PickerHit};
use op_editor_ui::widgets::LayerPanelHit;

impl WidgetHostNative {
    pub(super) fn open_canvas_menu(&mut self, x: f32, y: f32, width: f32, height: f32) -> bool {
        if self.home_visible()
            || self.preview.is_some()
            || self.editor_state.editor_ui.preview.mode
            || !matches!(self.editor_state.tool, Tool::Select)
            || self.editor_state.ui.text_editing.is_some()
            || self.editor_state.editor_ui.image_crop_editing.is_some()
            || !self.over_canvas(x, y, width, height)
            || self.over_floating_overlay(x, y, width, height)
        {
            return false;
        }
        self.refresh_layout_scene();
        let path = self.canvas_pick_path(x, y, width, height);
        let Some(targets) = resolve_canvas_depth_targets(
            &path,
            self.editor_state.editor_ui.entered_container.as_ref(),
        ) else {
            return false;
        };
        let target = path
            .iter()
            .rev()
            .find(|id| self.editor_state.is_selected(id))
            .cloned()
            .unwrap_or(targets.primary);
        press_flow::open_layer_context_menu(
            &mut self.editor_state,
            Some(LayerPanelHit::Layer(target)),
            x,
            y,
        );
        let Some(state) = self.editor_state.editor_ui.layer_context_menu.take() else {
            return false;
        };
        let menu = LayerContextMenu::for_state(&self.editor_state, state);
        self.editor_state.editor_ui.layer_context_menu =
            Some(menu.with_picker(path, width, height));
        self.editor_state.editor_ui.last_canvas_click = None;
        self.editor_state.editor_ui.canvas_hover_node = None;
        self.last_hover_probe = None;
        self.mark_dirty();
        true
    }

    fn canvas_menu(&self) -> Option<LayerContextMenu> {
        let state = self.editor_state.editor_ui.layer_context_menu.as_ref()?;
        state.picker.as_ref()?;
        Some(LayerContextMenu::for_state(
            &self.editor_state,
            state.clone(),
        ))
    }

    pub(in crate::widget_host) fn hover_canvas_menu(
        &mut self,
        point: Point2D,
        wheel: f32,
    ) -> Option<bool> {
        let mut menu = self.canvas_menu()?;
        let hit = menu.picker_hit(point);
        menu.state.menu.hover = menu.hovered_row_at(point);
        let picker = menu.state.picker.as_mut()?;
        picker.preview = None;
        match hit {
            PickerHit::Header => picker.expanded = true,
            PickerHit::Layer(id) => {
                if wheel > 0.0 {
                    picker.offset = picker.offset.saturating_sub(1);
                } else if wheel < 0.0 {
                    picker.offset = (picker.offset + 1).min(picker.layers.len() - picker.capacity);
                }
                if wheel == 0.0 {
                    picker.preview = Some(id);
                } else if let PickerHit::Layer(next) = menu.picker_hit(point) {
                    menu.state.picker.as_mut()?.preview = Some(next);
                }
            }
            PickerHit::Padding => {}
            PickerHit::Outside => picker.expanded = false,
        }
        if self.editor_state.editor_ui.layer_context_menu.as_ref() == Some(&menu.state) {
            return Some(false);
        }
        self.editor_state.editor_ui.layer_context_menu = Some(menu.state);
        self.mark_dirty();
        Some(true)
    }

    pub(super) fn press_canvas_menu(&mut self, point: Point2D) -> bool {
        let Some(menu) = self.canvas_menu() else {
            return false;
        };
        match menu.picker_hit(point) {
            PickerHit::Header => {
                self.hover_canvas_menu(point, 0.0);
            }
            PickerHit::Padding => {}
            PickerHit::Layer(id) => {
                self.editor_state.editor_ui.layer_context_menu = None;
                self.editor_state.select_canvas_layer(id, false);
                self.scroll_layer_panel_selection_into_view(
                    self.last_viewport_w,
                    self.last_viewport_h,
                );
            }
            PickerHit::Outside => {
                if let Some(action) = menu.hit_test(point) {
                    self.dispatch_layer_context_action(action, menu.state.target);
                }
                self.editor_state.editor_ui.layer_context_menu = None;
            }
        }
        self.mark_dirty();
        true
    }
}
