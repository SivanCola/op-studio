//! Cross-page, read-only search. The result list and click targets use the
//! same dimensions on desktop and in the browser.
use super::{
    button::paint_kit_surface, host_canvas_geometry::canvas_rect,
    host_surface_bridge::EditorHostSurface,
};
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout, Theme};
use op_editor_core::{EditorState, Locale};

const ROW: f32 = 49.;
const HEADER: f32 = 74.;
fn layout(w: f32, h: f32) -> (Rect, usize) {
    let rows = (((h - 190.) / ROW).floor() as usize).clamp(1, 9);
    let width = (w - 28.).clamp(206., 386.);
    (
        Rect::xywh(14., 60., width, HEADER + ROW * rows as f32 + 38.),
        rows,
    )
}
pub fn input(host: &mut impl EditorHostSurface, text: &str) -> bool {
    let state = host.host_editor_state_mut();
    if state.find.is_none() {
        return false;
    }
    state.refresh_document_find();
    if let Some(f) = state.find.as_mut() {
        f.insert(&text.replace(['\r', '\n'], " "));
    }
    host.host_mark_dirty();
    true
}
fn visit(host: &mut impl EditorHostSurface, row: usize, w: f32, h: f32) {
    if let Some(hit) = host.host_editor_state_mut().visit_find_hit(row) {
        host.host_invalidate_scene_cache();
        host.host_refresh_layout_scene();
        let (state, scene) = host.host_state_and_scene_mut();
        let canvas = canvas_rect(state, w, h);
        let covered =
            (layout(w, h).0.size.x + 24. - canvas.origin.x).clamp(0., canvas.size.x * 0.48);
        let area = (canvas.size.x - covered).max(1.);
        let bounds = match hit.node {
            Some(id) => scene
                .active_page()
                .and_then(|p| p.find(id.as_str()))
                .map(|n| n.bounds),
            None => scene.content_bounds(),
        };
        if let Some(bounds) = bounds {
            let center = bounds.origin + bounds.size * 0.5;
            let zoom = state
                .viewport
                .zoom
                .clamp(0.55, 2.)
                .min(area * 0.88 / bounds.size.x.max(1.))
                .min(canvas.size.y * 0.86 / bounds.size.y.max(1.))
                .max(op_editor_core::Viewport::MIN_ZOOM);
            state.viewport.zoom = zoom;
            state.viewport.pan_x = covered + area * 0.5 - center.x * zoom;
            state.viewport.pan_y = canvas.size.y * 0.5 - center.y * zoom;
        }
    }
    host.host_mark_dirty();
}
pub fn key(
    host: &mut impl EditorHostSurface,
    key: &str,
    shortcut: bool,
    shift: bool,
    w: f32,
    h: f32,
) -> bool {
    let now_ms = host.host_now_ms();
    let state = host.host_editor_state_mut();
    if shortcut && !shift && key.eq_ignore_ascii_case("f") {
        let ui = &state.editor_ui;
        if ui.home.visible
            || ui.agent_settings_open
            || ui.save_name_dialog.open
            || ui.prompt_center.open
            || ui.component_browser_open
            || state.stage_active()
            || super::host_canvas_geometry::immersive_preview(state)
        {
            return false;
        }
        state.open_document_find();
    } else {
        if state.find.is_none() {
            return false;
        }
        state.refresh_document_find();
        let f = state.find.as_mut().unwrap();
        if f.input.composition().is_some() {
            if key == "Escape" {
                f.cancel_preedit(now_ms);
                host.host_mark_dirty();
                return true;
            }
            // Arrows, deletion and Enter belong to the candidate window.
            if !shortcut {
                return true;
            }
            if key.eq_ignore_ascii_case("a") {
                f.cancel_preedit(now_ms);
            } else {
                return !key.eq_ignore_ascii_case("v");
            }
        }
        let rows = layout(w, h).1;
        match key {
            "Escape" => state.close_document_find(false),
            "Enter" => {
                let row = f.current;
                visit(host, row, w, h);
                return true;
            }
            "ArrowUp" => f.move_cursor(-1, rows),
            "ArrowDown" => f.move_cursor(1, rows),
            "PageUp" => f.move_cursor(-(rows as isize), rows),
            "PageDown" => f.move_cursor(rows as isize, rows),
            "ArrowLeft" => f.input.move_left(shift, 0),
            "ArrowRight" => f.input.move_right(shift, 0),
            "Home" => f.input.move_home(shift, 0),
            "End" => f.input.move_end(shift, 0),
            "Delete" | "Backspace" => f.erase(key == "Delete"),
            "a" | "A" if shortcut => f.input.select_all(),
            _ => return false,
        }
    }
    host.host_mark_dirty();
    true
}
pub fn press(host: &mut impl EditorHostSurface, x: f32, y: f32, w: f32, h: f32) -> bool {
    let now_ms = host.host_now_ms();
    let Some(f) = host.host_editor_state_mut().find.as_mut() else {
        return false;
    };
    f.cancel_preedit(now_ms);
    let (panel, rows) = layout(w, h);
    let pos = Point2D::new(x, y) - panel.origin;
    let footer = HEADER + rows as f32 * ROW;
    if !panel.contains(Point2D::new(x, y)) || (pos.y < 34. && pos.x > panel.size.x - 48.) {
        host.host_editor_state_mut().close_document_find(false);
    } else if pos.y >= footer && pos.x < panel.size.x * 0.65 && f.visited {
        host.host_editor_state_mut().close_document_find(true);
        host.host_invalidate_scene_cache();
        host.host_refresh_layout_scene();
    } else if (HEADER..footer).contains(&pos.y) {
        let row = f.top + ((pos.y - HEADER) / ROW) as usize;
        visit(host, row, w, h);
    } else if (34.0..HEADER).contains(&pos.y) {
        host.host_editor_state_mut()
            .find
            .as_mut()
            .unwrap()
            .input
            .select_all();
    }
    host.host_mark_dirty();
    true
}
pub fn wheel(host: &mut impl EditorHostSurface, x: f32, y: f32, dy: f32, w: f32, h: f32) -> bool {
    let (panel, rows) = layout(w, h);
    if !panel.contains(Point2D::new(x, y)) {
        return false;
    }
    let Some(f) = host.host_editor_state_mut().find.as_mut() else {
        return false;
    };
    if dy != 0. {
        f.move_cursor(if dy < 0. { 1 } else { -1 }, rows);
    }
    host.host_mark_dirty();
    true
}
pub fn paint(state: &EditorState, theme: &Theme, backend: &mut dyn RenderBackend, w: f32, h: f32) {
    let Some(f) = state.find.as_ref() else { return };
    let zh = matches!(
        state.editor_ui.effective_locale(),
        Locale::ZhCn | Locale::ZhTw
    );
    let (panel, rows) = layout(w, h);
    let (x, y, width) = (panel.origin.x, panel.origin.y, panel.size.x);
    paint_kit_surface(
        backend,
        theme,
        panel,
        12.,
        Some(theme.popover),
        Some((theme.border, 1.)),
    );
    let text = |b: &mut dyn RenderBackend, s: &str, x: f32, y: f32, size: f32, c: Color| {
        let layout = TextLayout::single_run(s, "system-ui", size, c.to_jian(), Point2D::ZERO);
        b.draw_text(&layout, Point2D::new(x, y));
    };
    let fg = theme.popover_foreground;
    let muted = theme.muted_foreground;
    backend.save();
    backend.clip_rect(panel);
    text(
        backend,
        if zh {
            "跨页查找"
        } else {
            "Find across pages"
        },
        x + 15.,
        y + 23.,
        14.,
        fg,
    );
    text(backend, "×", x + width - 27., y + 24., 19., fg);
    let field = Rect::xywh(x + 10., y + 35., width - 20., 31.);
    paint_kit_surface(
        backend,
        theme,
        field,
        7.,
        Some(theme.background),
        Some((theme.primary, 1.)),
    );
    backend.save();
    backend.clip_rect(field);
    let mut query = f.input.effective_text();
    if query.is_empty() {
        text(
            backend,
            if zh {
                "搜索文案、页面、画板或图层名"
            } else {
                "Text, pages, boards or layers"
            },
            x + 18.,
            y + 55.,
            13.,
            muted,
        );
    } else {
        if f.input.is_select_all() {
            backend.fill_round_rect(field, 6., theme.accent);
        } else {
            let i = f.input.caret().min(query.len());
            if query.is_char_boundary(i) {
                query.insert(i, '│');
            }
        }
        text(backend, &query, x + 18., y + 55., 13., fg);
    }
    backend.restore();
    if f.hits.is_empty() && !query.trim().is_empty() {
        text(
            backend,
            if zh {
                "未找到匹配项"
            } else {
                "No results"
            },
            x + 18.,
            y + 100.,
            13.,
            muted,
        );
    }
    for (i, hit) in f.hits.iter().skip(f.top).take(rows).enumerate() {
        let yy = y + HEADER + i as f32 * ROW;
        let rect = Rect::xywh(x + 9., yy, width - 18., ROW - 2.);
        if i + f.top == f.current {
            backend.fill_round_rect(rect, 6., theme.accent);
        }
        backend.save();
        backend.clip_rect(rect);
        let trail = format!("{}  {}  ›  {}", hit.page + 1, hit.page_name, hit.trail);
        text(backend, &trail, x + 17., yy + 17., 11., muted);
        text(backend, &hit.excerpt, x + 17., yy + 36., 13., fg);
        backend.restore();
    }
    let bottom = y + panel.size.y - 14.;
    text(
        backend,
        if f.visited {
            if zh {
                "返回原位置"
            } else {
                "Return to origin"
            }
        } else if zh {
            "↑ ↓ 选择    Enter 定位"
        } else {
            "↑ ↓ Select   Enter Go"
        },
        x + 15.,
        bottom,
        12.,
        if f.visited { theme.primary } else { muted },
    );
    text(
        backend,
        &format!(
            "{} / {}",
            if f.hits.is_empty() { 0 } else { f.current + 1 },
            f.hits.len()
        ),
        x + width - 89.,
        bottom,
        12.,
        muted,
    );
    backend.restore();
}
