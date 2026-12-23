use super::layer_context_menu::LayerContextMenu;
use super::path_anchor_context_menu::PathAnchorContextMenu;
use super::PaintCx;
use crate::{Color, Point2D, Rect};
use jian_widgets::components::menu::MenuHit;
use op_editor_core::editor_ui_state::pickers::ContextMenuState;
use op_editor_core::EditorState;

#[cfg(test)]
mod tests;

pub(super) const EDGE: f32 = 6.0;

pub(super) fn place(after: f32, before: f32, length: f32, min: f32, max: f32) -> f32 {
    let end = (max - length).max(min);
    if after > end && before - length >= min {
        return (before - length).min(end);
    }
    after.clamp(min, end)
}

#[derive(Clone, Copy)]
pub(super) struct Rows {
    pub total: usize,
    pub visible: usize,
    pub first: usize,
    pub height: f32,
}

impl Rows {
    pub fn new(total: usize, height: f32, space: f32, offset: usize) -> Self {
        let visible = total.min(((space / height) as usize).max(1));
        Self {
            total,
            visible,
            first: offset.min(total - visible),
            height,
        }
    }

    pub fn range(self) -> std::ops::Range<usize> {
        self.first..self.first + self.visible
    }

    pub fn scroll(self, delta: f32) -> usize {
        if delta < 0.0 {
            (self.first + 1).min(self.total - self.visible)
        } else if delta > 0.0 {
            self.first.saturating_sub(1)
        } else {
            self.first
        }
    }

    pub fn hit(self, rect: Rect, top: f32, point: Point2D) -> MenuHit {
        if !rect.contains(point) {
            return MenuHit::Outside;
        }
        let local = point.y - rect.origin.y - top;
        if local >= 0.0 && local < self.visible as f32 * self.height {
            MenuHit::Row(self.first + (local / self.height) as usize)
        } else {
            MenuHit::Inside
        }
    }

    pub fn scrollbar(self, cx: &mut PaintCx<'_>, rect: Rect, top: f32, color: Color) {
        if self.total <= self.visible {
            return;
        }
        let track = self.visible as f32 * self.height;
        let length = (track * self.visible as f32 / self.total as f32).max(10.0);
        let offset = (track - length) * self.first as f32 / (self.total - self.visible) as f32;
        cx.backend.fill_round_rect(
            Rect {
                origin: Point2D::new(
                    rect.origin.x + rect.size.x - 5.0,
                    rect.origin.y + top + offset,
                ),
                size: Point2D::new(3.0, length),
            },
            1.5,
            color,
        );
    }
}

pub(super) fn fit(
    menu: &mut ContextMenuState,
    origin: Point2D,
    size: Point2D,
    viewport: [f32; 2],
) -> Point2D {
    let [x, y] = *menu.anchor.get_or_insert([origin.x, origin.y]);
    menu.viewport = Some(viewport);
    menu.hover = None;
    Point2D::new(
        place(x, x, size.x, EDGE, viewport[0] - EDGE),
        place(y, y, size.y, EDGE, viewport[1] - EDGE),
    )
}

pub fn resize(state: &mut EditorState, width: f32, height: f32) {
    let viewport = [width, height];
    if let Some(current) = state.editor_ui.layer_context_menu.take() {
        state.editor_ui.layer_context_menu = Some(if current.menu.viewport == Some(viewport) {
            current
        } else {
            LayerContextMenu::for_state(state, current).fitted(viewport)
        });
    }
    if let Some(current) = state.ui.path_anchor_menu.as_mut() {
        if current.menu.viewport != Some(viewport) {
            PathAnchorContextMenu::fit(current, viewport);
        }
    }
}

pub fn wheel(state: &mut EditorState, point: Point2D, delta: f32) -> bool {
    if let Some(current) = state.editor_ui.layer_context_menu.take() {
        let mut menu = LayerContextMenu::for_state(state, current);
        let inside = menu.rect().contains(point);
        if inside {
            menu.state.menu.offset = menu.visible_rows().scroll(delta);
            menu.state.menu.hover = menu.hovered_row_at(point);
        }
        state.editor_ui.layer_context_menu = Some(menu.state);
        if inside {
            return true;
        }
    }
    if let Some(current) = state.ui.path_anchor_menu.take() {
        let mut menu = PathAnchorContextMenu::for_state(state, current);
        let inside = menu.rect().contains(point);
        if inside {
            menu.state.menu.offset = menu.visible_rows().scroll(delta);
            menu.state.menu.hover = menu.hovered_row_at(point);
        }
        state.ui.path_anchor_menu = Some(menu.state);
        return inside;
    }
    false
}
