//! Cross-page, read-only search. The result list and click targets use the
//! same dimensions on desktop and in the browser.
use super::{
    button::paint_kit_surface,
    host_canvas_geometry::canvas_rect,
    host_surface_bridge::EditorHostSurface,
    property_panel_text_input::paint_text_input_view,
    text_input::{single_line_byte_offset_at, single_line_caret_rect, SingleLinePaintGeometry},
    PaintCx,
};
use crate::{Color, Point2D, Rect, RenderBackend, TextLayout, Theme};
use op_editor_core::{document_find::DocumentFind, EditorState, Locale};

const ROW: f32 = 49.;
const HEADER: f32 = 74.;
const FONT: f32 = 13.;
const PAD: f32 = 8.;
fn layout(w: f32, h: f32) -> (Rect, usize) {
    let rows = (((h - 190.) / ROW).floor() as usize).clamp(1, 9);
    let width = (w - 28.).clamp(206., 386.);
    (
        Rect::xywh(14., 60., width, HEADER + ROW * rows as f32 + 38.),
        rows,
    )
}
fn field_rect(panel: Rect) -> Rect {
    Rect::xywh(
        panel.origin.x + 10.,
        panel.origin.y + 35.,
        panel.size.x - 20.,
        31.,
    )
}

pub fn ime_anchor(
    find: &DocumentFind,
    geometry: Option<&SingleLinePaintGeometry>,
    w: f32,
    h: f32,
) -> Rect {
    let field = field_rect(layout(w, h).0);
    let input = &find.input;
    geometry
        .filter(|g| g.rect() == field)
        .and_then(|g| g.caret_rect(input))
        .unwrap_or_else(|| single_line_caret_rect(input, field, FONT, PAD))
}

/// Only override the underlying surface inside the panel or during a drag.
pub fn text_cursor(state: &EditorState, x: f32, y: f32, w: f32, h: f32) -> Option<bool> {
    let find = state.find.as_ref()?;
    let panel = layout(w, h).0;
    let point = Point2D::new(x, y);
    (find.selecting || panel.contains(point))
        .then(|| find.selecting || field_rect(panel).contains(point))
}

fn byte_at(host: &impl EditorHostSurface, field: Rect, x: f32) -> Option<usize> {
    let input = &host.host_editor_state().find.as_ref()?.input;
    if x <= field.origin.x {
        return Some(0);
    }
    if x >= field.origin.x + field.size.x {
        return Some(input.text().len());
    }
    let point = Point2D::new(x, field.origin.y + field.size.y * 0.5);
    host.host_find_geometry()
        .filter(|g| g.rect() == field)
        .and_then(|g| g.byte_offset_at(input, point, true))
        .or_else(|| single_line_byte_offset_at(input, field, point, FONT, PAD))
}

pub fn pointer_move(
    host: &mut impl EditorHostSurface,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) -> Option<bool> {
    let find = host.host_editor_state().find.as_ref()?;
    let panel = layout(w, h).0;
    if !find.selecting || find.input.composition().is_some() {
        return panel.contains(Point2D::new(x, y)).then_some(false);
    }
    let byte = byte_at(host, field_rect(panel), x)?;
    if byte == find.input.caret() {
        return Some(false);
    }
    let now_ms = host.host_now_ms();
    host.host_editor_state_mut()
        .find
        .as_mut()?
        .input
        .drag_to(byte, now_ms);
    host.host_mark_dirty();
    Some(true)
}

pub fn release(state: &mut EditorState) -> bool {
    state
        .find
        .as_mut()
        .is_some_and(|f| std::mem::take(&mut f.selecting))
}

pub fn input(host: &mut impl EditorHostSurface, text: &str) -> bool {
    if super::page_organizer::input(host, text) {
        return true;
    }
    let now_ms = host.host_now_ms();
    let state = host.host_editor_state_mut();
    if state.find.is_none() {
        return false;
    }
    state.refresh_document_find();
    if let Some(f) = state.find.as_mut() {
        f.insert(&text.replace(['\r', '\n'], " "));
        f.input.touch(now_ms);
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
    if super::page_organizer::key(host, key, shortcut, shift, w, h) {
        return true;
    }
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
            "ArrowLeft" => f.input.move_left(shift, now_ms),
            "ArrowRight" => f.input.move_right(shift, now_ms),
            "Home" => f.input.move_home(shift, now_ms),
            "End" => f.input.move_end(shift, now_ms),
            "Delete" | "Backspace" => f.erase(key == "Delete"),
            "a" | "A" if shortcut => f.input.select_all(),
            _ => return false,
        }
    }
    if let Some(f) = state.find.as_mut() {
        f.input.touch(now_ms);
    }
    host.host_mark_dirty();
    true
}
pub fn press(host: &mut impl EditorHostSurface, x: f32, y: f32, w: f32, h: f32) -> bool {
    if super::page_organizer::press(host, x, y, w, h) {
        return true;
    }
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
    } else if field_rect(panel).contains(Point2D::new(x, y)) {
        let Some(byte) = byte_at(host, field_rect(panel), x) else {
            return false;
        };
        let now_ms = host.host_now_ms();
        let f = host.host_editor_state_mut().find.as_mut().unwrap();
        f.input.set_caret(byte, now_ms);
        f.selecting = true;
    }
    host.host_mark_dirty();
    true
}
pub fn wheel(host: &mut impl EditorHostSurface, x: f32, y: f32, dy: f32, w: f32, h: f32) -> bool {
    if super::page_organizer::wheel(host, dy, w, h) {
        return true;
    }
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
pub fn paint(
    state: &EditorState,
    theme: &Theme,
    backend: &mut dyn RenderBackend,
    w: f32,
    h: f32,
    now_ms: u64,
) -> Option<SingleLinePaintGeometry> {
    let page_geometry = super::page_organizer::paint(state, theme, backend, w, h, now_ms);
    if state.page_nav.dialog.is_some() {
        return page_geometry;
    }
    let f = state.find.as_ref()?;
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
    let field = field_rect(panel);
    paint_kit_surface(
        backend,
        theme,
        field,
        7.,
        Some(theme.background),
        Some((theme.primary, 1.)),
    );
    let input = &f.input;
    backend.save();
    backend.clip_rect(super::text_input::single_line_content_clip(field, PAD));
    paint_text_input_view(
        &mut PaintCx { backend },
        theme,
        input,
        field,
        FONT,
        PAD,
        field.origin.y + 20.,
        now_ms,
        if zh {
            "搜索文案、页面、画板或图层名"
        } else {
            "Text, pages, boards or layers"
        },
        true,
    );
    let geometry = SingleLinePaintGeometry::measure(input, field, FONT, PAD, backend);
    if input.highlight_range().is_some() {
        if let Some(caret) = geometry.caret_rect(input) {
            backend.fill_rect(caret, theme.foreground);
        }
    }
    backend.restore();
    if f.hits.is_empty() && !f.input.text().trim().is_empty() {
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
    let owners: std::collections::HashMap<_, _> = state
        .page_groups
        .iter()
        .flat_map(|group| group.page_ids.iter().map(move |id| (id, group)))
        .collect();
    for (i, hit) in f.hits.iter().skip(f.top).take(rows).enumerate() {
        let yy = y + HEADER + i as f32 * ROW;
        let rect = Rect::xywh(x + 9., yy, width - 18., ROW - 2.);
        if i + f.top == f.current {
            backend.fill_round_rect(rect, 6., theme.accent);
        }
        backend.save();
        backend.clip_rect(rect);
        let group = state
            .doc
            .pages
            .as_ref()
            .and_then(|pages| pages.get(hit.page))
            .and_then(|page| owners.get(&page.id))
            .map_or_else(String::new, |group| format!("{}  ›  ", group.name));
        let mut trail = format!("{}  {group}{}", hit.page + 1, hit.page_name);
        if !hit.trail.is_empty() {
            trail.push_str("  ›  ");
            trail.push_str(&hit.trail);
        }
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
    Some(geometry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_capture_backend::CaptureBackend;
    use crate::widgets::test_family_gap_backend::FamilyGapBackend;

    #[test]
    fn page_group_find_distinguishes_same_named_pages_even_when_collapsed() {
        let mut state = EditorState::new();
        state.add_page();
        for (index, name) in ["Hotels", "Flights"].into_iter().enumerate() {
            state.rename_page(index, "Refund request");
            assert!(
                state.organize_pages(op_editor_core::page_groups::Change::Create(
                    name.into(),
                    vec![index]
                ))
            );
        }
        state
            .page_nav
            .collapsed
            .insert(state.page_groups[1].id.clone());
        state.open_document_find();
        state.find.as_mut().unwrap().insert("Refund");
        let mut backend = CaptureBackend::default();
        paint(&state, &Theme::dark(), &mut backend, 1200., 800., 0);
        for row in [
            "1  Hotels  ›  Refund request",
            "2  Flights  ›  Refund request",
        ] {
            assert!(backend.texts.iter().any(|(text, _)| text == row));
        }
    }

    #[test]
    fn document_find_keeps_scrolled_text_inside_the_border_and_caret_visible() {
        let mut state = EditorState::new();
        state.open_document_find();
        let query = "订单详情".repeat(20);
        state.find.as_mut().unwrap().insert(&query);
        let mut backend = FamilyGapBackend::default();
        let geometry = paint(&state, &Theme::dark(), &mut backend, 400., 300., 0).unwrap();
        let run = backend.runs.iter().find(|run| run.text == query).unwrap();
        let clip = run.clip.unwrap();
        let field = geometry.rect();
        let caret = geometry
            .caret_rect(&state.find.as_ref().unwrap().input)
            .unwrap();
        assert!(run.origin.x < field.origin.x);
        assert!(clip.origin.x > field.origin.x);
        assert!(clip.origin.x + clip.size.x < field.origin.x + field.size.x);
        assert!(caret.origin.x + caret.size.x <= clip.origin.x + clip.size.x);
    }

    #[test]
    fn document_find_paints_a_blinking_caret_and_partial_selection_in_both_themes() {
        for theme in [Theme::dark(), Theme::light()] {
            let mut state = EditorState::new();
            state.open_document_find();
            let mut backend = CaptureBackend::default();
            let geometry = paint(&state, &theme, &mut backend, 1200., 800., 0).unwrap();
            let input = &state.find.as_ref().unwrap().input;
            let caret = geometry.caret_rect(input).unwrap();
            assert!(backend.rect_fills.contains(&(caret, theme.foreground)));
            let mut hidden = CaptureBackend::default();
            paint(&state, &theme, &mut hidden, 1200., 800., 500);
            assert!(!hidden.rect_fills.contains(&(caret, theme.foreground)));

            let find = state.find.as_mut().unwrap();
            find.insert("查找");
            find.input.move_left(true, 700);
            let mut selected = CaptureBackend::default();
            let geometry = paint(&state, &theme, &mut selected, 1200., 800., 700).unwrap();
            let caret = geometry
                .caret_rect(&state.find.as_ref().unwrap().input)
                .unwrap();
            assert!(selected.texts.iter().any(|(text, _)| text == "查找"));
            assert!(selected.rect_fills.contains(&(caret, theme.foreground)));
            assert!(selected.round_fills.iter().any(|(rect, _, _)| {
                rect.origin.x == caret.origin.x && rect.size.x < geometry.rect().size.x
            }));
        }
    }
}
