use super::*;
use crate::widgets::{button::paint_kit_surface, editor_state_ext::translate};
use crate::widgets::{
    prompt_center_panel::estimated_text_width, text_input::SingleLinePaintGeometry,
};
use crate::{RenderBackend, TextLayout, Theme};
use jian_core::text_input::TextInputState;
use op_editor_core::page_navigation::PageDialog;
mod fields;
use fields::{field_at, field_rect};
pub use fields::{hover, ime_anchor};
mod render;
mod styles;
#[cfg(test)]
mod tests;
mod transfer;
pub use render::paint;

#[derive(Clone)]
enum Action {
    Open(Panel),
    Set(Change),
    Step(String, bool),
    Collapse(bool),
    Check(usize),
    New(usize),
    Style(usize),
}
impl Action {
    fn enabled(&self, state: &EditorState) -> bool {
        match self {
            Self::Collapse(close) => state
                .page_groups
                .iter()
                .any(|group| state.page_nav.collapsed.contains(&group.id) != *close),
            Self::Style(_) => true,
            _ => state.can_organize_pages(),
        }
    }
}
struct Item {
    label: String,
    action: Action,
}
struct View {
    total: usize,
    pinned: Option<(Rect, Item)>,
    rect: Rect,
    items: Vec<Item>,
    rows: usize,
    start: f32,
    top: usize,
    menu: bool,
    valid: bool,
}
const ROW: f32 = 32.;
const FONT: f32 = 13.;
const PAD: f32 = 10.;

enum Hit {
    Outside,
    None,
    Cancel,
    Submit,
    Pinned,
    Row(usize),
    Field(bool, Rect),
}
fn close_rect(rect: Rect) -> Rect {
    Rect::xywh(
        rect.origin.x + rect.size.x - 38.,
        rect.origin.y + 8.,
        28.,
        28.,
    )
}
pub fn cursor_hint(
    state: &EditorState,
    point: Point2D,
    width: f32,
    height: f32,
) -> Option<jian_core::CursorHint> {
    use jian_core::CursorHint;
    let dialog = state.page_nav.dialog.as_deref()?;
    if dialog.selecting {
        return Some(CursorHint::Text);
    }
    let view = View::new(state, dialog, width, height);
    Some(match view.hit(state, dialog, point) {
        Hit::Field(..) => CursorHint::Text,
        Hit::Cancel | Hit::Pinned | Hit::Submit | Hit::Row(_) => CursorHint::Pointer,
        Hit::None | Hit::Outside => CursorHint::Default,
    })
}
struct Buttons {
    cancel: Rect,
    submit: Option<(Rect, &'static str)>,
}
impl Buttons {
    fn new(state: &EditorState, dialog: &PageDialog, rect: Rect) -> Self {
        let action = match dialog.panel {
            Panel::Rename(_) if dialog.inline.is_some() => None,
            Panel::Create if dialog.checked.is_empty() => Some("pages.createEmpty"),
            Panel::Create => Some("pages.create"),
            Panel::Append(_) => Some("pages.append"),
            Panel::Delete(_) => Some("common.delete"),
            Panel::Rename(_) | Panel::RenameAudio(..) => Some("common.save"),
            Panel::ReplaceStyles => Some("styles.replace"),
            _ => None,
        }
        .map(|key| tr(state, key));
        let mut right = rect.origin.x + rect.size.x - 16.;
        let available = rect.size.x - 32.;
        let natural = |label: &str| (estimated_text_width(label, FONT) + 28.).ceil().max(64.);
        let cancel_width = natural(tr(state, "common.cancel")).min(if action.is_some() {
            (available - 8.) * 0.45
        } else {
            available
        });
        let mut place = |width| {
            right -= width;
            let area = Rect::xywh(right, rect.origin.y + rect.size.y - 46., width, 32.);
            right -= 8.;
            area
        };
        let submit = action.map(|label| {
            (
                place(natural(label).min(available - cancel_width - 8.)),
                label,
            )
        });
        Self {
            cancel: place(cancel_width),
            submit,
        }
    }
}
fn tr(state: &EditorState, key: &'static str) -> &'static str {
    translate(&state.editor_ui, key)
}
fn title(panel: &Panel) -> &'static str {
    match panel {
        Panel::Menu(_) => "pages.organize",
        Panel::Create => "pages.newGroup",
        Panel::Append(_) => "pages.append",
        Panel::Rename(_) | Panel::RenameAudio(..) => "common.rename",
        Panel::ReplaceStyles => "styles.title",
        Panel::Transfer(_) => "pages.moveToGroup",
        Panel::Delete(_) => "pages.deleteGroup",
    }
}
fn items(state: &EditorState, dialog: &PageDialog) -> Vec<Item> {
    let mut list = Vec::new();
    let mut push = |key, action| {
        list.push(Item {
            label: tr(state, key).to_owned(),
            action,
        })
    };
    match &dialog.panel {
        Panel::Menu(None) => {
            push("pages.newGroup", Action::Open(Panel::Create));
            push("pages.independent", Action::Set(Change::Add(None)));
            if !state.page_groups.is_empty() {
                push("pages.expandAll", Action::Collapse(false));
                push("pages.collapseAll", Action::Collapse(true));
            }
        }
        Panel::Menu(Some(Entry::Group(id))) => {
            let Some(group) = state.page_group(id) else {
                return list;
            };
            push(
                "pages.addToGroup",
                Action::Set(Change::Add(Some(id.clone()))),
            );
            push("pages.append", Action::Open(Panel::Append(id.clone())));
            push("common.rename", Action::Open(Panel::Rename(id.clone())));
            push("pages.moveUp", Action::Step(id.clone(), false));
            push("pages.moveDown", Action::Step(id.clone(), true));
            if !group.page_ids.is_empty() {
                push("pages.dissolve", Action::Set(Change::Dissolve(id.clone())));
            }
            push(
                if group.page_ids.is_empty() {
                    "pages.deleteEmpty"
                } else {
                    "pages.deleteGroup"
                },
                Action::Open(Panel::Delete(id.clone())),
            );
            if let Some(item) = list
                .iter_mut()
                .find(|item| matches!(item.action, Action::Set(Change::Dissolve(_))))
            {
                item.label = format!("{} ({})", item.label, group.page_ids.len());
            }
        }
        _ => {}
    }
    list
}
fn page_name(state: &EditorState, index: usize) -> &str {
    state
        .doc
        .pages
        .as_ref()
        .and_then(|pages| pages.get(index))
        .map_or("Page 1", |page| page.name.as_str())
}
impl View {
    fn bounds(
        dialog: &PageDialog,
        width: f32,
        height: f32,
        item_count: usize,
    ) -> (Rect, usize, f32) {
        if let Some([left, top, wide]) = dialog.inline {
            return (Rect::xywh(left, top, wide, 30.), 0, 0.);
        }
        let menu = matches!(dialog.panel, Panel::Menu(_));
        let start = match dialog.panel {
            Panel::Menu(_) => 6.,
            Panel::Create | Panel::ReplaceStyles => 126.,
            Panel::Append(_) => 88.,
            Panel::Transfer(_) if dialog.filtering => 88.,
            Panel::Transfer(_) => 46.,
            Panel::Rename(_) | Panel::RenameAudio(..) => 84.,
            Panel::Delete(_) => 94.,
        };
        let footer = if menu {
            6.
        } else if dialog.picks_rows() {
            86.
        } else {
            62.
        };
        let limit = (((height - start - footer - 28.) / ROW) as usize).clamp(1, 10);
        let rows = if dialog.picks_rows() {
            limit.min(7)
        } else if matches!(dialog.panel, Panel::Transfer(_)) && dialog.filtering {
            limit
        } else {
            limit.min(item_count)
        };
        let wide = (width - 24.).max(100.).min(if menu { 282. } else { 432. });
        let tall = start + rows as f32 * ROW + footer;
        let [left, top] = if menu {
            dialog.anchor
        } else {
            [(width - wide) * 0.5, (height - tall) * 0.5]
        };
        let rect = Rect::xywh(
            left.min(width - wide - 6.).max(4.),
            top.min(height - tall - 6.).max(4.),
            wide,
            tall,
        );
        (rect, rows, start)
    }
    fn new(state: &EditorState, dialog: &PageDialog, width: f32, height: f32) -> Self {
        if let Panel::Transfer(index) = dialog.panel {
            return transfer::view(state, dialog, index, width, height);
        }
        let mut items = items(state, dialog);
        let choices = dialog.picks_rows().then(|| {
            dialog.filtered.get_or_init(|| {
                if matches!(dialog.panel, Panel::ReplaceStyles) {
                    return styles::matching(state, dialog);
                }
                let query = dialog.filter.text().trim().to_lowercase();
                state
                    .page_blocks()
                    .into_iter()
                    .filter(|block| block.group.is_none())
                    .map(|block| block.pages[0])
                    .filter(|index| {
                        query.is_empty() || page_name(state, *index).to_lowercase().contains(&query)
                    })
                    .collect()
            })
        });
        let total = choices.map_or(items.len(), Vec::len);
        let (rect, rows, start) = Self::bounds(dialog, width, height, total);
        let top = dialog.top.min(total.saturating_sub(rows));
        if let Some(indices) = choices {
            items = indices
                .iter()
                .copied()
                .skip(top)
                .take(rows)
                .map(|index| match dialog.panel {
                    Panel::ReplaceStyles => styles::item(state, dialog, index),
                    _ => Item {
                        label: format!("{:02}    {}", index + 1, page_name(state, index)),
                        action: Action::Check(index),
                    },
                })
                .collect();
        } else {
            items = items.into_iter().skip(top).take(rows).collect();
        }
        let menu = matches!(dialog.panel, Panel::Menu(_));
        let valid = dialog.before_preedit.is_none()
            && (styles::edits_design(&dialog.panel) || state.can_organize_pages())
            && match &dialog.panel {
                Panel::ReplaceStyles | Panel::RenameAudio(..) => styles::valid(dialog),
                Panel::Create => state.valid_group_name(dialog.input.text(), None),
                Panel::Rename(id) => state.valid_group_name(dialog.input.text(), Some(id)),
                Panel::Append(_) => !dialog.checked.is_empty(),
                Panel::Delete(id) => state
                    .page_group(id)
                    .is_some_and(|group| group.page_ids.len() < state.page_count()),
                _ => false,
            };
        Self {
            rect,
            rows,
            start,
            top,
            total,
            items,
            pinned: None,
            menu,
            valid,
        }
    }
    fn hit(&self, state: &EditorState, dialog: &PageDialog, point: Point2D) -> Hit {
        if !self.rect.contains(point) {
            return Hit::Outside;
        }
        if dialog.inline.is_some() {
            return Hit::Field(false, self.rect);
        }
        if let Some(index) = self.row(point) {
            return if self.items[index - self.top].action.enabled(state) {
                Hit::Row(index)
            } else {
                Hit::None
            };
        }
        if self.menu {
            return Hit::None;
        }
        if let Some((filtering, area)) = field_at(dialog, self.rect, point) {
            return Hit::Field(filtering, area);
        }
        let buttons = Buttons::new(state, dialog, self.rect);
        if self
            .pinned
            .as_ref()
            .is_some_and(|(area, item)| area.contains(point) && item.action.enabled(state))
        {
            return Hit::Pinned;
        }
        if close_rect(self.rect).contains(point) || buttons.cancel.contains(point) {
            Hit::Cancel
        } else if self.valid && buttons.submit.is_some_and(|(area, _)| area.contains(point)) {
            Hit::Submit
        } else {
            Hit::None
        }
    }
    fn row(&self, point: Point2D) -> Option<usize> {
        let delta = point.y - self.rect.origin.y - self.start;
        if point.x < self.rect.origin.x + 7.
            || point.x >= self.rect.origin.x + self.rect.size.x - 7.
            || delta < 0.
            || delta >= self.rows as f32 * ROW
        {
            return None;
        }
        let index = self.top + (delta / ROW) as usize;
        (index < self.total).then_some(index)
    }
}
pub(super) fn open(state: &mut EditorState, panel: Panel, anchor: [f32; 2]) {
    if !matches!(panel, Panel::Menu(None))
        && !styles::edits_design(&panel)
        && !state.can_organize_pages()
    {
        return;
    }
    let name = match &panel {
        Panel::Create => (1..)
            .map(|number| format!("{} {}", tr(state, "pages.group"), number))
            .find(|name| state.valid_group_name(name, None))
            .unwrap(),
        Panel::Rename(id) => state
            .page_group(id)
            .map(|group| group.name.clone())
            .unwrap_or_default(),
        Panel::RenameAudio(node, track) => state
            .audio_track(node, track)
            .map(|track| track.name.clone())
            .unwrap_or_default(),
        _ => String::new(),
    };
    let mut input = TextInputState::with_text(name);
    input.select_all();
    let styles = if matches!(panel, Panel::ReplaceStyles) {
        state.style_uses()
    } else {
        Vec::new()
    };
    let filtering = matches!(panel, Panel::Append(_) | Panel::ReplaceStyles)
        || (matches!(panel, Panel::Transfer(_))
            && state.page_groups.len() > transfer::SEARCH_THRESHOLD);
    crate::widgets::hover_clear_flow::clear_layer_panel_hover(state);
    state.editor_ui.control_hint = None;
    state.page_nav.drag = None;
    let inline = if let Panel::Rename(id) = &panel {
        let rail = super::super::host_canvas_geometry::layer_panel_rect(state, anchor[1].max(1.));
        let bounds = super::super::slides_panel_flow::layers_content_rect(state, rail);
        let list = LayerPanel::from_editor(state);
        let regions = list.regions(bounds);
        list.pages
            .iter()
            .position(|row| row.header.as_ref().is_some_and(|header| header.0 == *id))
            .map(|row| {
                let top = regions.pages_rows_top + row as f32 * list.metrics.page_row_height
                    - regions.pages.offset;
                [bounds.origin.x + 26., top, (bounds.size.x - 36.).max(48.)]
            })
    } else {
        None
    };
    let transfer_origin = transfer::origin(state, &panel);
    state.page_nav.dialog = Some(Box::new(PageDialog {
        transfer_origin,
        panel,
        layout: state.page_layout(),
        inline,
        keyboard_rows: false,
        filtered: Default::default(),
        anchor,
        input,
        filter: Default::default(),
        filtering,
        selecting: false,
        pointer: None,
        before_preedit: None,
        checked: Default::default(),
        styles,
        top: 0,
        cursor: usize::MAX,
        confirm: false,
    }));
}
fn activate(host: &mut impl EditorHostSurface, action: Action, height: f32) {
    if !action.enabled(host.host_editor_state()) {
        return;
    }
    let state = host.host_editor_state_mut();
    if let Action::Style(index) = action {
        styles::pick(state.page_nav.dialog.as_mut().unwrap(), index);
        return;
    }
    if let Action::Check(index) = action {
        let dialog = state.page_nav.dialog.as_mut().unwrap();
        if !dialog.checked.remove(&index) {
            dialog.checked.insert(index);
        }
        return;
    }
    state.page_nav.dialog = None;
    match action {
        Action::Open(panel) => open(state, panel, [0., height]),
        Action::New(index) => {
            open(state, Panel::Create, [0., 0.]);
            if let Some(dialog) = state.page_nav.dialog.as_mut() {
                dialog.checked.insert(index);
            }
        }
        Action::Step(id, down) => {
            step(state, Entry::Group(id), down);
        }
        Action::Collapse(closed) => {
            state.page_nav.collapsed.clear();
            if closed {
                state
                    .page_nav
                    .collapsed
                    .extend(state.page_groups.iter().map(|group| group.id.clone()));
            }
            state.page_nav.remember();
        }
        Action::Set(change) => finish(host, change),
        Action::Check(_) | Action::Style(_) => unreachable!(),
    }
}
fn submit(host: &mut impl EditorHostSurface) {
    let Some(dialog) = host.host_editor_state_mut().page_nav.dialog.take() else {
        return;
    };
    if styles::edits_design(&dialog.panel) {
        return styles::submit(host, *dialog);
    }
    let pages = dialog.checked.into_iter().collect();
    let name = dialog.input.text().to_owned();
    let change = match dialog.panel {
        Panel::Create => Change::Create(name, pages),
        Panel::Append(id) => Change::Append(id, pages),
        Panel::Rename(id) => Change::Rename(id, name),
        Panel::Delete(id) => Change::Delete(id),
        _ => return,
    };
    finish(host, change);
}
pub fn input(host: &mut impl EditorHostSurface, text: &str) -> bool {
    let now_ms = host.host_now_ms();
    let Some(dialog) = host.host_editor_state_mut().page_nav.dialog.as_mut() else {
        return false;
    };
    dialog.cancel_preedit();
    if dialog.active_field().is_some() && !text.is_empty() {
        dialog.keyboard_rows = false;
        dialog.confirm = false;
        let field = dialog.field();
        let clean = text.replace(['\r', '\n'], " ");
        let (start, end) = field.selection().ordered();
        let retained = field.text()[..start].chars().count() + field.text()[end..].chars().count();
        if retained < 128 {
            field.insert_str(
                &clean.chars().take(128 - retained).collect::<String>(),
                now_ms,
            );
        }
        if dialog.filtering {
            dialog.top = 0;
            dialog.cursor = usize::MAX;
        }
    }
    host.host_mark_dirty();
    true
}
fn stale(state: &mut EditorState, now_ms: u64) -> bool {
    if state
        .page_nav
        .dialog
        .as_ref()
        .is_some_and(|dialog| !styles::edits_design(&dialog.panel) && !dialog.layout.matches(state))
    {
        state.page_nav.dialog = None;
        state.editor_ui.show_toast(
            "pages.stale",
            vec![],
            op_editor_core::editor_toast::EditorToastLevel::Warn,
            now_ms,
        );
        true
    } else {
        false
    }
}
pub fn key(
    host: &mut impl EditorHostSurface,
    key: &str,
    shortcut: bool,
    shift: bool,
    width: f32,
    height: f32,
) -> bool {
    let now_ms = host.host_now_ms();
    let state = host.host_editor_state_mut();
    if state.page_nav.focused_group.is_some()
        && !state.navigation_open()
        && matches!(key, "Delete" | "Backspace" | "Escape")
    {
        state.page_nav.focused_group = None;
        host.host_mark_dirty();
        return true;
    }
    if let Some(id) = state
        .page_nav
        .focused_group
        .clone()
        .filter(|_| !state.navigation_open() && !shortcut)
    {
        if let Some(pos) = state.page_groups.iter().position(|group| group.id == id) {
            match key {
                "ArrowUp" | "ArrowDown" => {
                    let next = if key == "ArrowUp" {
                        pos.saturating_sub(1)
                    } else {
                        (pos + 1).min(state.page_groups.len() - 1)
                    };
                    let target = state.page_groups[next].id.clone();
                    state.page_nav.focused_group = Some(target.clone());
                    state.page_nav.reveal = Some(Entry::Group(target));
                }
                "ArrowLeft" | "ArrowRight" | " " | "Enter" => {
                    if !matches!(key, "ArrowLeft" | "ArrowRight")
                        || state.page_nav.collapsed.contains(&id) == (key == "ArrowRight")
                    {
                        click(state, LayerPanelHit::Group(id));
                    }
                }
                "F2" => open(state, Panel::Rename(id), [0., height]),
                "ContextMenu" | "F10" => group_menu(state, id, [110., 115.]),
                _ => return false,
            }
            host.host_mark_dirty();
            return true;
        }
    }
    if key == "Escape" && state.page_nav.drag.take().is_some() {
        host.host_mark_dirty();
        return true;
    }
    if stale(state, now_ms) {
        host.host_mark_dirty();
        return true;
    }
    let Some(dialog) = state.page_nav.dialog.as_ref() else {
        return false;
    };
    let view = View::new(state, dialog, width, height);
    let dialog = state.page_nav.dialog.as_mut().unwrap();
    let editable = dialog.active_field().is_some();
    if dialog.before_preedit.is_some() {
        if shortcut || matches!(key, "Escape" | "Tab") {
            dialog.cancel_preedit();
        }
        if !shortcut && key != "Tab" {
            host.host_mark_dirty();
            return true;
        }
    }
    dialog.selecting = false;
    match key {
        "Escape" => state.page_nav.dialog = None,
        " " if dialog.keyboard_rows => {
            if let Some(item) = view.items.get(dialog.cursor.wrapping_sub(view.top)) {
                activate(host, item.action.clone(), height);
            }
        }
        "Tab" if matches!(dialog.panel, Panel::Create | Panel::ReplaceStyles) => {
            dialog.keyboard_rows = false;
            dialog.filtering = !dialog.filtering;
            dialog.field().touch(now_ms);
        }
        "Tab" if view.pinned.is_some() => {
            dialog.confirm = !dialog.confirm;
            dialog.keyboard_rows = false;
            dialog.cursor = usize::MAX;
        }
        "Enter" if view.pinned.is_some() => {
            if let Some(action) = transfer::selection(&view, dialog) {
                activate(host, action, height);
            }
        }
        "Tab" if matches!(dialog.panel, Panel::Delete(_)) => dialog.confirm = !dialog.confirm,
        "Enter" if matches!(dialog.panel, Panel::Delete(_)) && !dialog.confirm => {
            state.page_nav.dialog = None
        }
        "Enter" if view.valid => submit(host),
        "Enter" | " " if !editable => {
            if let Some(item) = view.items.get(dialog.cursor.wrapping_sub(view.top)) {
                activate(host, item.action.clone(), height);
            }
        }
        "ArrowUp" | "ArrowDown" => {
            if view.pinned.is_some() {
                dialog.confirm = false;
            }
            dialog.keyboard_rows = view.pinned.is_none() && view.total > 0;
            let last = view.total.saturating_sub(1);
            dialog.cursor = if key == "ArrowUp" {
                dialog.cursor.saturating_sub(1).min(last)
            } else if dialog.cursor >= last {
                0
            } else {
                dialog.cursor + 1
            };
            dialog.top = dialog
                .top
                .min(dialog.cursor)
                .max((dialog.cursor + 1).saturating_sub(view.rows));
        }
        "ArrowLeft" => dialog.field().move_left(shift, now_ms),
        "ArrowRight" => dialog.field().move_right(shift, now_ms),
        "Home" => dialog.field().move_home(shift, now_ms),
        "End" => dialog.field().move_end(shift, now_ms),
        "Backspace" | "Delete" => {
            if key == "Backspace" {
                dialog.field().backspace(now_ms);
            } else {
                dialog.field().delete_forward(now_ms);
            }
            if dialog.filtering {
                dialog.confirm = false;
                dialog.keyboard_rows = false;
                dialog.cursor = usize::MAX;
                dialog.top = 0;
            }
        }
        "a" | "A" if shortcut => dialog.field().select_all(),
        _ if editable
            && ((!shortcut && key.chars().count() == 1)
                || (shortcut && key.eq_ignore_ascii_case("v"))) =>
        {
            return false
        }
        _ => {}
    }
    host.host_mark_dirty();
    true
}
pub fn wheel(host: &mut impl EditorHostSurface, delta: f32, width: f32, height: f32) -> bool {
    let state = host.host_editor_state_mut();
    let Some(dialog) = state.page_nav.dialog.as_ref() else {
        return state.page_nav.drag.is_some();
    };
    let view = View::new(state, dialog, width, height);
    let dialog = state.page_nav.dialog.as_mut().unwrap();
    dialog.top = view
        .top
        .saturating_add_signed(if delta < 0. { 1 } else { -1 })
        .min(view.total.saturating_sub(view.rows));
    dialog.cursor = usize::MAX;
    host.host_mark_dirty();
    true
}
pub fn press(
    host: &mut impl EditorHostSurface,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
) -> bool {
    let now_ms = host.host_now_ms();
    let state = host.host_editor_state_mut();
    state.page_nav.focused_group = None;
    if stale(state, now_ms) {
        host.host_mark_dirty();
        return true;
    }
    let Some(dialog) = state.page_nav.dialog.as_ref() else {
        return false;
    };
    let view = View::new(state, dialog, width, height);
    let point = Point2D::new(left, top);
    match view.hit(state, dialog, point) {
        Hit::Outside | Hit::Cancel => state.page_nav.dialog = None,
        Hit::Submit => submit(host),
        Hit::Pinned => {
            if let Some((_, item)) = view.pinned {
                activate(host, item.action, height);
            }
        }
        Hit::Row(row) => activate(host, view.items[row - view.top].action.clone(), height),
        Hit::None => {}
        Hit::Field(filtering, area) => {
            let geometry = host.host_find_geometry().cloned();
            let dialog = host
                .host_editor_state_mut()
                .page_nav
                .dialog
                .as_mut()
                .unwrap();
            dialog.cancel_preedit();
            dialog.keyboard_rows = false;
            dialog.confirm = false;
            dialog.filtering = filtering;
            if let Some(byte) = fields::byte_at(dialog.field(), area, point, geometry.as_ref()) {
                dialog.field().set_caret(byte, now_ms);
                dialog.selecting = true;
            }
        }
    }
    host.host_mark_dirty();
    true
}
