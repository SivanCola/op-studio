//! Shared drawing controls for the desktop and browser hosts.
use super::{
    host_canvas_geometry as canvas, host_scene_home_flow::HostInteractionSurface, PaintCx,
};
use crate::{Point2D as P, Rect};
use op_editor_core::cad_2d::{CadTool, Edit, Point};
use op_editor_core::{EditorState, Tool};

mod annotations;
use super::cad_chrome as chrome;
mod examples;
mod files;
mod layers;
mod part;
mod preview;
pub(super) use annotations::paint_annotations;
pub use files::import_dxf;
use op_editor_core::cad_2d::DimensionKind as Dim;
mod paint;
pub(super) use paint::paint;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Tool(CadTool),
    Snap,
    Ortho,
    Chain,
    Menu,
    Grid,
    Layers,
    Files,
    Part,
    Preview,
    Examples,
    Fit,
    Exit,
}

const ITEMS: [(Button, &str, &str); 17] = [
    (
        Button::Tool(CadTool::Select),
        "toolbar.select",
        "M5 3l14 9-7 1-3 7Z",
    ),
    (
        Button::Tool(CadTool::Line),
        "shapes.line",
        "M4 17h4v4H4zM16 3h4v4h-4zM8 17L16 7",
    ),
    (
        Button::Tool(CadTool::Rectangle),
        "shapes.rectangle",
        "M3 5h18v14H3z",
    ),
    (
        Button::Tool(CadTool::Circle),
        "cad.circle",
        "M12 3a9 9 0 1 1 0 18 9 9 0 1 1 0-18M10 12h4M12 10v4",
    ),
    (
        Button::Tool(CadTool::Arc),
        "cad.arc",
        "M3 18a9 9 0 0 1 18 0M2 17h3v3H2zM19 17h3v3h-3zM10 7h4v4h-4z",
    ),
    (
        Button::Tool(CadTool::Polyline),
        "cad.polyline",
        "M3 18l5-12 8 12 5-12M2 16h3v3H2zM7 5h3v3H7zM14 16h3v3h-3zM19 5h3v3h-3z",
    ),
    (
        Button::Snap,
        "cad.snap",
        "M4 4h5v10a3 3 0 0 0 6 0V4h5v10a8 8 0 0 1-16 0zM4 9h5m6 0h5",
    ),
    (Button::Ortho, "cad.ortho", "M5 3v16h16M5 13h6v6"),
    (
        Button::Chain,
        "cad.chain",
        "M8 13l5-5a4 4 0 0 1 6 6l-3 3M16 11l-5 5a4 4 0 0 1-6-6l3-3",
    ),
    (
        Button::Menu,
        "menu.edit",
        "M3 5h18M3 12h18M3 19h18M8 3v4M16 10v4M11 17v4",
    ),
    (Button::Files, "cad.files", chrome::FOLDER),
    (Button::Layers, "layers.title", chrome::LAYERS),
    (Button::Part, "cad.part", chrome::PART),
    (Button::Preview, "cad.preview3d", chrome::CUBE),
    (
        Button::Examples,
        "cad.examples",
        "M3 3h7v7H3zM14 3h7v7h-7zM3 14h7v7H3zM14 14h7v7h-7z",
    ),
    (
        Button::Fit,
        "statusbar.focusContent",
        "M3 9V4h5M16 4h5v5M21 15v5h-5M8 20H3v-5M8 9h8v6H8z",
    ),
    (Button::Exit, "common.close", chrome::CLOSE),
];

const COMMANDS: &[(Button, &str, &str)] = &[
    (Button::Tool(CadTool::Modify(Edit::Move)), "stage.move", "M"),
    (Button::Tool(CadTool::Modify(Edit::Copy)), "menu.copy", "D"),
    (
        Button::Tool(CadTool::Modify(Edit::Rotate)),
        "stage.rotate",
        "Q",
    ),
    (
        Button::Tool(CadTool::Modify(Edit::Mirror)),
        "cad.mirror",
        "I",
    ),
    (
        Button::Tool(CadTool::Modify(Edit::Offset)),
        "cad.offset",
        "O",
    ),
    (Button::Tool(CadTool::Modify(Edit::Trim)), "cad.trim", "T"),
    (
        Button::Tool(CadTool::Modify(Edit::Extend)),
        "cad.extend",
        "E",
    ),
    (
        Button::Tool(CadTool::Modify(Edit::Fillet)),
        "cad.fillet",
        "F",
    ),
    (
        Button::Tool(CadTool::Modify(Edit::Chamfer)),
        "cad.chamfer",
        "H",
    ),
    (Button::Tool(CadTool::Text), "toolbar.text", "N"),
    (Button::Tool(CadTool::Fill), "fill.title", "U"),
    (Button::Tool(CadTool::Block), "cad.block", "B"),
    (Button::Tool(CadTool::InsertBlock), "cad.insertBlock", "J"),
    (Button::Tool(CadTool::Explode), "cad.explode", "X"),
    (
        Button::Tool(CadTool::Dimension(Dim::Horizontal)),
        "cad.horizontal",
        "S",
    ),
    (
        Button::Tool(CadTool::Dimension(Dim::Vertical)),
        "cad.vertical",
        "K",
    ),
    (
        Button::Tool(CadTool::Dimension(Dim::Aligned)),
        "cad.aligned",
        "W",
    ),
    (
        Button::Tool(CadTool::Dimension(Dim::Angular)),
        "cad.angular",
        "Z",
    ),
    (
        Button::Tool(CadTool::Dimension(Dim::Radius)),
        "cad.radial",
        "[",
    ),
    (
        Button::Tool(CadTool::Dimension(Dim::Diameter)),
        "cad.diameter",
        "]",
    ),
    (
        Button::Tool(CadTool::Dimension(Dim::Distance)),
        "cad.measure",
        "=",
    ),
    (
        Button::Tool(CadTool::Dimension(Dim::Inspect)),
        "cad.inspect",
        "/",
    ),
    (Button::Grid, "cad.grid", "G"),
    (Button::Layers, "layers.title", "Y"),
    (Button::Files, "cad.files", "F2"),
    (Button::Part, "cad.part", "F4"),
    (Button::Preview, "cad.preview3d", "F6"),
];

fn active(state: &EditorState) -> bool {
    let ui = &state.editor_ui;
    state.cad.is_some()
        && state.tool == Tool::Select
        && state.ui.text_editing.is_none()
        && !state.stage_active()
        && !ui.preview.mode
        && !ui.workspace.visible
        && !ui.home.visible
        && !ui.comments.mode
        && !ui.works_reader_visible()
}

struct Panel {
    rect: Rect,
    wrap: bool,
}

// Icons and captions share one target. Give longer names more space,
// and wrap at a group boundary before stealing space from the labels.
const WIDTHS: [f32; ITEMS.len()] = [
    52., 48., 64., 52., 48., 66., 58., 56., 56., 88., 70., 56., 78., 86., 72., 48., 46.,
];

impl Panel {
    fn layout(full: Rect) -> Self {
        let w = (full.size.x - 80.).clamp(1., 1060.);
        let left = full.origin.x + 64. + ((full.size.x - 80. - w) * 0.5).max(0.);
        let wrap = w < 876.;
        let height = if wrap {
            if w < 445. {
                108.
            } else {
                148.
            }
        } else {
            94.
        };
        Self {
            rect: Rect::xywh(left, full.origin.y + 12., w, height),
            wrap,
        }
    }
    fn button(&self, i: usize) -> Rect {
        let row = self.wrap && i >= 9;
        let start = if row { 9 } else { 0 };
        let end = if self.wrap && !row { 9 } else { ITEMS.len() };
        let span = |n| WIDTHS[start..n].iter().sum::<f32>();
        let scale = (self.rect.size.x - 12.).max(1.) / span(end);
        let h = if self.rect.size.x < 445. { 34. } else { 54. };
        Rect::xywh(
            self.rect.origin.x + 7. + scale * span(i),
            self.rect.origin.y + 5. + if row { h } else { 0. },
            (scale * WIDTHS[i] - 2.).max(1.),
            h - 2.,
        )
    }
    fn popover(&self) -> Rect {
        let r = self.rect;
        let h = COMMANDS.len().div_ceil(2) as f32 * 33. + 12.;
        let w = r.size.x.min(488.);
        Rect::xywh(
            r.origin.x + (r.size.x - w) * 0.5,
            r.origin.y + r.size.y + 6.,
            w,
            h,
        )
    }
    fn item(&self, i: usize) -> Rect {
        let r = self.popover();
        // Editing and drawing on the left, dimensions and view controls on the right.
        let rows = COMMANDS.len().div_ceil(2);
        let w = (r.size.x - 12.) * 0.5;
        Rect::xywh(
            r.origin.x + 8. + (i / rows) as f32 * w,
            r.origin.y + 6. + (i % rows) as f32 * 33.,
            w - 4.,
            32.,
        )
    }
    fn actions(&self, cad: &op_editor_core::cad_2d::CadSession) -> Vec<(&'static str, Rect)> {
        if cad.examples
            || cad.output.open
            || cad.menu
            || cad.layer_page.is_some()
            || cad.part.open
            || cad.measurement_readout().is_some()
            || cad.output.notice.is_some()
        {
            return vec![];
        }
        let mut actions = vec![];
        let end = self.rect.origin + self.rect.size;
        if cad.anchor.is_some()
            || cad.edit_count() > 0
            || cad.measure_count() > 0
            || !cad.input.is_empty()
            || cad.error.is_some()
        {
            actions.push((
                "common.cancel",
                Rect::xywh(end.x - 74., end.y - 28., 66., 24.),
            ));
        }
        if !cad.input.is_empty() || (cad.tool == CadTool::Polyline && cad.vertices.len() >= 2) {
            let key = if cad.input.is_empty() {
                "cad.finish"
            } else {
                "common.apply"
            };
            actions.push((key, Rect::xywh(end.x - 148., end.y - 28., 70., 24.)));
        }
        actions
    }

    fn hit(&self, p: P) -> Option<usize> {
        (0..ITEMS.len()).find(|i| self.button(*i).contains(p))
    }
}

pub(super) fn hint_at(
    full: Rect,
    p: P,
    cad: &op_editor_core::cad_2d::CadSession,
) -> Option<(&'static str, Rect, Option<&'static str>)> {
    let panel = Panel::layout(full);
    if let Some(i) = panel.hit(p) {
        let (button, key, _) = ITEMS[i];
        let shortcut = match button {
            Button::Tool(CadTool::Select) => Some("V"),
            Button::Tool(CadTool::Line) => Some("L"),
            Button::Tool(CadTool::Rectangle) => Some("R"),
            Button::Tool(CadTool::Circle) => Some("C"),
            Button::Tool(CadTool::Arc) => Some("A"),
            Button::Tool(CadTool::Polyline) => Some("P"),
            Button::Snap => Some("F3"),
            Button::Ortho => Some("F8"),
            _ => COMMANDS
                .iter()
                .find(|(b, _, _)| *b == button)
                .map(|(_, _, s)| *s),
        };
        return Some((key, panel.button(i), shortcut));
    }
    if cad.examples || cad.output.open || cad.layer_page.is_some() || cad.menu {
        return None;
    }
    preview::hint_at(full, cad, p).or_else(|| part::hint_at(full, cad, p))
}

pub fn drawing_cursor(state: &EditorState, p: P, w: f32, h: f32) -> bool {
    if !active(state) || state.cad.as_ref().is_none_or(|c| c.tool == CadTool::Select) {
        return false;
    }
    let full = canvas::canvas_rect(state, w, h);
    full.contains(p)
        && !state.cad.as_ref().is_some_and(|s| {
            s.examples
                || s.menu
                || s.output.open
                || s.layer_page.is_some()
                || preview::contains(full, s, p)
        })
        && !Panel::layout(full).rect.contains(p)
        && !canvas::toolbar_rect_for(state).contains(p)
        && !canvas::status_bar_rect(state, w, h).is_some_and(|r| r.contains(p))
}

pub(super) fn track(state: &mut EditorState, p: P, viewport: P, blocked: bool) -> bool {
    let canvas = canvas::canvas_rect(state, viewport.x, viewport.y);
    let inside = !blocked
        && active(state)
        && canvas.contains(p)
        && !canvas::toolbar_rect_for(state).contains(p)
        && !canvas::status_bar_rect(state, viewport.x, viewport.y).is_some_and(|r| r.contains(p));
    let Some(cad) = &mut state.cad else {
        return false;
    };
    let next = inside.then_some(p.to_array());
    let changed = next != cad.pointer;
    cad.pointer = next;
    changed
}

fn pointer(state: &EditorState, full: Rect) -> Option<Point> {
    let cad = state.cad.as_ref()?;
    if cad.examples || cad.menu || cad.layer_page.is_some() || cad.output.open {
        return None;
    }
    let p = P::from_array(cad.pointer?);
    (full.contains(p) && !Panel::layout(full).rect.contains(p) && !preview::contains(full, cad, p))
        .then(|| canvas::canvas_doc_point_unclamped(state, p.x, p.y).as_dvec2())
}

pub(super) fn fit_active(state: &mut EditorState, w: f32, h: f32) -> bool {
    if !active(state) {
        return false;
    }
    fit(state, canvas::canvas_rect(state, w, h));
    true
}

fn fit(state: &mut EditorState, full: Rect) {
    // Keep a readable drawing between the inspectors. On small screens
    // Part and Preview use the same space, with one visible at a time.
    if full.size.x < 865. {
        if let Some(cad) = state.cad.as_mut().filter(|s| s.part.open) {
            cad.view.open = false;
        }
    }
    let Some(cad) = &state.cad else { return };
    let Some(board) = cad.board(state) else {
        return;
    };
    let mut content = Rect {
        origin: board.at.as_vec2(),
        size: board.size.as_vec2(),
    };
    let mut left = 60.;
    let mut width = (full.size.x - left).max(1.);
    let mut top = Panel::layout(full).rect.size.y + 14.;
    let mut padding = if full.size.y >= 420. && full.size.x >= 420. {
        40.
    } else {
        8.
    };
    // Frame the dimension lines as well as the solid. On smaller screens
    // choose the larger of the spaces between and below the inspectors.
    if cad.part.open || cad.view.open {
        if let Ok((lo, hi)) = board.plot(state).and_then(|p| p.bounds()) {
            let origin = board.to_document(Point::new(lo.x, hi.y)).as_vec2();
            let size = (hi - lo).as_vec2() * board.units_per_mm() as f32;
            if size.is_finite() && size.min_element() > 0. {
                content = Rect { origin, size };
                padding = 36.;
                let mut end = full.size.x;
                let mut below = top;
                if cad.part.open {
                    let part = part::region(full, cad);
                    left = part.origin.x - full.origin.x + part.size.x;
                    below = part.origin.y - full.origin.y + part.size.y;
                }
                if let Some(card) = preview::region(full, cad) {
                    end = card.origin.x - full.origin.x;
                    below = below.max(card.origin.y - full.origin.y + card.size.y);
                }
                width = end - left;
                let room = full.size.y - below - 110.;
                if room > 124. && width < 365. && room * size.x / size.y > width - 50. {
                    top = below;
                    left = 60.;
                    width = full.size.x - left;
                    padding = 18.;
                } else if width < 150. {
                    left = 60.;
                    width = full.size.x - left;
                }
            }
        }
    }
    let bottom = if top > full.size.y * 0.5 { 110. } else { 28. };
    state.viewport.fit_to(
        content,
        width.max(1.),
        (full.size.y - top - bottom).max(1.),
        padding,
    );
    state.viewport.pan_x += left;
    state.viewport.pan_y += top;
}

pub(super) fn toggle(host: &mut (impl HostInteractionSurface + ?Sized)) {
    let (_, _, w, h) = host.ix_flags();
    let state = host.host_editor_state_mut();
    if state.cad.take().is_none() {
        op_editor_core::host_keyboard_transitions::set_active_tool(state, Tool::Select);
        state.chat.focused = false;
        state.cad_start();
        state.cad_inspect_linked();
        let full = canvas::canvas_rect(state, w, h);
        fit(state, full);
    }
    host.host_mark_dirty();
}

fn activate(state: &mut EditorState, action: Button, full: Rect) {
    let Some(cad) = &mut state.cad else { return };
    let showing_examples = std::mem::take(&mut cad.examples);
    match action {
        Button::Examples => {
            cad.examples = !showing_examples;
            cad.menu = false;
            cad.output.open = false;
            cad.layer_page = None;
        }
        Button::Tool(tool) => {
            cad.set_tool(tool);
            state.clear_selection();
        }
        Button::Menu => {
            cad.part.open = false;
            cad.output.open = false;
            cad.menu = !cad.menu;
            cad.layer_page = None;
        }
        Button::Files => {
            let open = !cad.output.open || cad.output.report_page.is_some();
            cad.cancel();
            cad.output.open = open;
        }
        Button::Layers => {
            let open = cad.layer_page.is_none();
            cad.cancel();
            cad.layer_page = open.then_some(0);
        }
        Button::Grid => {
            cad.grid = !cad.grid;
            cad.menu = false;
        }
        Button::Part => {
            state.cad_part_input(None, op_editor_core::cad_2d::PartInput::Open, 0);
        }
        Button::Preview => {
            cad.menu = false;
            cad.layer_page = None;
            cad.output.open = false;
            cad.output.report_page = None;
            cad.view.open = !cad.view.open;
            if cad.view.open && full.size.x < 865. {
                cad.part.open = false;
            }
        }
        Button::Snap => cad.snapping = !cad.snapping,
        Button::Ortho => cad.ortho = !cad.ortho,
        Button::Chain => cad.chain = !cad.chain,
        Button::Exit => state.cad = None,
        Button::Fit => fit(state, full),
    }
    if matches!(action, Button::Part | Button::Preview) && full.size.x < 865. {
        fit(state, full);
    }
}

fn confirm(host: &mut impl HostInteractionSurface, doc: Option<Point>) {
    let now = host.host_now_ms();
    let (state, ids, _, _) = host.ix_alloc_fields_mut();
    state.cad_confirm(ids, doc, now);
}

pub(super) fn press(host: &mut impl HostInteractionSurface, p: P, full: Rect) -> bool {
    let state = host.host_editor_state_mut();
    if !active(state) || !full.contains(p) {
        return false;
    }
    let panel = Panel::layout(full);
    if let Some(i) = panel.hit(p) {
        activate(state, ITEMS[i].0, full);
    } else if let Some((title, _)) = panel
        .actions(state.cad.as_ref().unwrap())
        .into_iter()
        .find(|(_, r)| r.contains(p))
    {
        if title == "common.cancel" {
            state.cad.as_mut().unwrap().cancel();
        } else {
            confirm(host, None);
        }
    } else if state.cad.as_ref().is_some_and(|s| s.examples) {
        examples::click(host, full, &panel, p);
    } else if let Some(cad) = state.cad.as_mut().filter(|s| s.output.open) {
        files::click(cad, &panel, p);
    } else if state.cad.as_ref().is_some_and(|s| s.layer_page.is_some()) {
        layers::click(host, &panel, p);
    } else if state.cad.as_ref().is_some_and(|s| s.menu) {
        if let Some((action, _, _)) = COMMANDS
            .iter()
            .enumerate()
            .find_map(|(i, item)| panel.item(i).contains(p).then_some(*item))
        {
            activate(state, action, full)
        } else if let Some(cad) = &mut state.cad {
            cad.menu = false
        }
    } else if !panel.rect.contains(p) && preview::click(state, full, p) {
        host.host_mark_dirty();
        return true;
    } else if state.cad.as_ref().is_some_and(|c| c.part.open) && !panel.rect.contains(p) {
        part::click(host, full, p);
    } else if !panel.rect.contains(p) {
        if let Some(cad) = &mut state.cad {
            cad.pointer = Some(p.to_array());
        }
        let doc = canvas::canvas_doc_point_unclamped(state, p.x, p.y).as_dvec2();
        confirm(host, Some(doc));
    }
    host.host_mark_dirty();
    true
}

/// Called before single-letter design shortcuts. The host owns modifier
/// shortcuts, text fields, IME composition, Space-pan, and document history.
pub fn key(host: &mut impl HostInteractionSurface, key: &str) -> bool {
    let (_, _, w, h) = host.ix_flags();
    let state = host.host_editor_state_mut();
    let ui = &state.editor_ui;
    if !active(state)
        || state.navigation_open()
        || ui.file_menu_open
        || ui.import_menu_open
        || ui.layer_context_menu.is_some()
        || ui.save_name_dialog.open
        || ui.agent_settings_open
        || ui.login_modal_open
        || ui.export_dialog_open
        || ui.shape_picker.open
        || ui.missing_fonts_modal_open
        || ui.icon_picker.open
        || ui.locale_picker.open
        || ui.collab.panel.open
        || ui.account_menu_open
        || ui.prompt_center.open
    {
        return false;
    }
    let full = canvas::canvas_rect(state, w, h);
    if let Some(cad) = state.cad.as_mut().filter(|s| s.examples) {
        if key == "Escape" {
            cad.examples = false;
            host.host_mark_dirty();
        }
        return true;
    }
    if part::key(host, key) {
        return true;
    }
    let state = host.host_editor_state_mut();
    let Some(cad) = &mut state.cad else {
        return false;
    };
    if cad.output.open && cad.output.report_page.is_some() && key != "F2" {
        files::report_key(cad, &Panel::layout(full), key);
        host.host_mark_dirty();
        return true;
    }
    if let Some((action, _, _)) = COMMANDS
        .iter()
        .find(|(_, _, s)| s.eq_ignore_ascii_case(key))
    {
        activate(state, *action, full);
        host.host_mark_dirty();
        return true;
    }
    match key {
        "Escape" if cad.layer_page.is_some() => cad.layer_page = None,
        _ if cad.layer_page.is_some() => return true,
        "Escape" if cad.output.open || cad.output.notice.is_some() => {
            cad.output.open = false;
            cad.output.notice = None;
        }
        _ if cad.output.open => return true,
        "Escape" if cad.menu => cad.menu = false,
        "Escape"
            if cad.measurement_readout().is_some()
                || cad.edit_count() > 0
                || cad.anchor.is_some()
                || !cad.input.is_empty()
                || cad.error.is_some() =>
        {
            cad.cancel()
        }
        "Escape" => state.cad = None,
        "Enter" if cad.tool != CadTool::Select => {
            let point =
                if cad.tool == CadTool::Polyline && cad.input.is_empty() && cad.vertices.len() >= 2
                {
                    None
                } else {
                    pointer(state, full)
                };
            confirm(host, point);
        }
        "Delete" | "Backspace" if cad.tool != CadTool::Select => {
            if cad.input.pop().is_none() && !cad.vertices.is_empty() {
                cad.vertices.pop();
                cad.anchor = cad.vertices.last().copied();
            }
            cad.error = None;
        }
        "a" | "A" => activate(state, Button::Tool(CadTool::Arc), full),
        "p" | "P" => activate(state, Button::Tool(CadTool::Polyline), full),
        "l" | "L" => activate(state, Button::Tool(CadTool::Line), full),
        "c" | "C" => activate(state, Button::Tool(CadTool::Circle), full),
        "r" | "R" => activate(state, Button::Tool(CadTool::Rectangle), full),
        "v" | "V" => activate(state, Button::Tool(CadTool::Select), full),
        "F8" => activate(state, Button::Ortho, full),
        "F3" => activate(state, Button::Snap, full),
        _ => {
            let mut chars = key.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else {
                return false;
            };
            if !cad.type_char(c) {
                return false;
            }
        }
    }
    host.host_mark_dirty();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::cad_2d::CadSession;

    #[test]
    fn toolbar_wrap_keeps_every_button_and_shortcut_reachable() {
        let cad = CadSession::new(&EditorState::starter());
        for width in [360., 540., 568., 680., 1200.] {
            let full = Rect::xywh(240., 40., width, 860.);
            let panel = Panel::layout(full);
            for (i, (button, key, _)) in ITEMS.iter().enumerate() {
                let r = panel.button(i);
                let center = r.origin + r.size * 0.5;
                assert!(panel.rect.contains(center));
                assert_eq!(panel.hit(center), Some(i));
                let (title, _, shortcut) = hint_at(full, center, &cad).unwrap();
                assert_eq!(*key, title);
                if matches!(
                    button,
                    Button::Files | Button::Layers | Button::Part | Button::Preview
                ) {
                    assert!(shortcut.is_some());
                }
            }
            for i in 0..COMMANDS.len() {
                let item = panel.item(i);
                let p = item.origin + item.size * 0.5;
                assert!(panel.popover().contains(p));
                assert_eq!(
                    (0..COMMANDS.len())
                        .filter(|&j| panel.item(j).contains(p))
                        .count(),
                    1
                );
            }
        }
    }
}
