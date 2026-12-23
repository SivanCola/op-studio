use super::{
    enabled, square, tools, CanvasViewport, EditorState, Icon, LayoutScene, LinkKind, PaintCx,
    Point2D, Rect,
};
use crate::widgets::editor_state_ext::{theme_for, translate};
use crate::widgets::tooltip::{
    paint_tooltip, TooltipPlacement, TOOLTIP_ANCHOR_GAP, TOOLTIP_HEIGHT,
};
use crate::widgets::top_bar_tooltip::TOOLTIP_DWELL_MS;
use op_editor_core::editor_ui_state::EditorUiState;
use op_editor_core::prototype::PrototypeHover;

pub(super) fn eligible(ui: &EditorUiState) -> bool {
    !ui.touch_chrome()
        && !ui.hint_pointer_down
        && !ui.prototype.menu_open
        && !ui.preview.mode
        && !ui.workspace.visible
        && !ui.works_reader_visible()
        && ui.prototype.drag.is_none()
        && ui.pressed_button.is_none()
        && !ui.file_menu_open
        && !ui.shape_picker.open
        && !ui.variables_panel_open
        && !ui.design_md_panel.open
        && !ui.agent_settings_open
        && !ui.chat_model_picker.open
        && ui.layer_context_menu.is_none()
        && !ui.collab.panel.open
        && ui.comments.open.is_none()
}

pub(crate) fn hit(
    state: &EditorState,
    scene: &LayoutScene,
    canvas: Rect,
    point: Point2D,
) -> Option<(Point2D, &'static str)> {
    let ui = &state.editor_ui;
    if !enabled(state)
        || !eligible(ui)
        || !canvas.contains(point)
        || state.ui.layer_rename.is_some()
    {
        return None;
    }
    let selected = ui
        .prototype
        .selected
        .as_ref()
        .filter(|link| state.selection.is_empty() && link.editable());
    if selected.is_none() && state.selection_count() != 1 {
        return None;
    }
    let view = CanvasViewport::from_editor(state, scene);
    if view.node_drag_overlay.is_some() {
        return None;
    }
    let links = state.prototype_links();
    let geometry = super::retained::geometry(state, &view, canvas, &links);
    if let Some(handles) = geometry.handles(state) {
        for (center, note) in handles {
            if square(center, 12.).contains(point) {
                return Some((
                    center,
                    if !note {
                        "flow.dragJump"
                    } else {
                        let visible = ui.connection_visibility();
                        match (visible.relationships, visible.elements) {
                            (true, true) => "flow.dragNote",
                            (true, false) => "flow.dragRelationship",
                            _ => "flow.clickElement",
                        }
                    },
                ));
            }
        }
    }
    let link = selected?;
    if !state.editor_ui.connection_visibility().shows(link) || !links.contains(link) {
        return None;
    }
    let path = &geometry.route(link)?;
    let scale = super::label_scale(state, geometry.zoom);
    for (center, icon) in tools(state, link, path, canvas, scale) {
        if !square(center, 13.).contains(point) {
            continue;
        }
        let label = match (&link.kind, icon) {
            (LinkKind::Annotation { style, .. }, Icon::Minus) => {
                if style.dashed {
                    "flow.solid"
                } else {
                    "flow.dashed"
                }
            }
            (_, Icon::ArrowLeft) => "flow.goSource",
            (_, Icon::ArrowRight) => "flow.goTarget",
            (LinkKind::Annotation { style, .. }, Icon::ArrowUpRight) => {
                if style.arrow {
                    "flow.dot"
                } else {
                    "flow.arrow"
                }
            }
            (_, Icon::Maximize) => "flow.expandNote",
            (_, Icon::Minimize) => "flow.collapseNote",
            (_, Icon::Copy) => "flow.copyNote",
            (_, Icon::Pencil) => "flow.edit",
            (_, Icon::RotateCw) => "flow.resetCurve",
            (_, Icon::Trash) if ui.prototype.selected_waypoint.is_some() => "flow.deleteWaypoint",
            (LinkKind::Annotation { .. }, Icon::Trash) => "flow.deleteNote",
            (_, Icon::Trash) => "flow.deleteJump",
            _ => return None,
        };
        return Some((center, label));
    }
    if link.annotation()
        && !link.element_note()
        && super::labels::edge(super::layout::label_rect(link, path.middle, scale), point)
    {
        return Some((point, "flow.resizeNote"));
    }
    if link.annotation() && super::layout::label_rect(link, path.middle, scale).contains(point) {
        return None;
    }
    for handle in super::layout::handles(link, path) {
        if square(handle, 8.).contains(point) {
            let hint = if link.routing.via.is_empty() {
                "flow.addWaypoint"
            } else {
                "flow.moveWaypoint"
            };
            return Some((handle, hint));
        }
    }
    None
}

pub fn update(
    state: &mut EditorState,
    scene: &LayoutScene,
    viewport: Point2D,
    point: Point2D,
    now_ms: u64,
) -> bool {
    let previous = state.editor_ui.prototype.hover;
    let canvas = crate::widgets::host_canvas_geometry::canvas_rect(state, viewport.x, viewport.y);
    let status =
        crate::widgets::host_canvas_geometry::status_bar_rect(state, viewport.x, viewport.y);
    let next = if let Some(rect) = status.filter(|rect| rect.contains(point)) {
        crate::widgets::StatusBar::for_editor(state).connection_hint(rect, point)
    } else {
        hit(state, scene, canvas, point)
            .or_else(|| super::labels::peek(state, scene, canvas, point, now_ms))
    }
    .map(|(center, label)| PrototypeHover {
        center: (center.x, center.y),
        label,
        since_ms: previous
            .filter(|hover| hover.label == label && hover.center == (center.x, center.y))
            .map_or(now_ms, |hover| hover.since_ms),
    });
    if next != previous && next.is_some_and(|hit| hit.label == "flow.peek") {
        state.editor_ui.prototype.note_scroll = 0;
    }
    state.editor_ui.prototype.hover = next;
    previous != next
}

pub fn deadline(ui: &EditorUiState) -> Option<u64> {
    let hover = ui.prototype.hover?;
    eligible(ui).then(|| hover.since_ms.saturating_add(TOOLTIP_DWELL_MS))
}

pub(crate) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    canvas: Rect,
    hovered: Option<PrototypeHover>,
    now_ms: u64,
) {
    let ui = &state.editor_ui;
    let Some(hover) = hovered.filter(|_| deadline(ui).is_some_and(|due| now_ms >= due)) else {
        return;
    };
    let anchor = square(Point2D::new(hover.center.0, hover.center.1), 13.);
    let placement = if anchor.origin.y - TOOLTIP_HEIGHT - TOOLTIP_ANCHOR_GAP >= canvas.origin.y {
        TooltipPlacement::Above
    } else {
        TooltipPlacement::Below
    };
    let title = translate(ui, hover.label);
    let side = match hover.label {
        "flow.goSource" => Some(super::Endpoint::Source),
        "flow.goTarget" => Some(super::Endpoint::Target),
        _ => None,
    };
    let hint = side
        .and_then(|endpoint| super::navigation::destination_name(state, endpoint))
        .map(|name| {
            let text = format!("{title} · {name}");
            crate::util::ellipsize_to_width(&text, (canvas.size.x - 40.).clamp(60., 380.), |part| {
                super::text_metrics::measure_chrome(cx.backend, part, 13.)
            })
        });
    paint_tooltip(
        cx,
        &theme_for(ui),
        anchor,
        hint.as_deref().unwrap_or(title),
        None,
        placement,
        Some((canvas.origin.x + 4., canvas.origin.x + canvas.size.x - 4.)),
    );
}

#[cfg(test)]
mod comment_tests {
    use super::*;

    #[test]
    fn an_open_comment_keeps_the_pointer_from_the_connections_below() {
        let mut state = EditorState::new();
        state.editor_ui.home.visible = false;
        assert!(eligible(&state.editor_ui));
        let id = "c1".to_owned();
        state.editor_ui.comments.open =
            Some(op_editor_core::comment_ui::CommentPopover::Thread { id });
        assert!(!eligible(&state.editor_ui));
    }
}
