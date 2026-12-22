use crate::DesktopApp;
use op_editor_core::{page_groups::Change, EditorState, LeftPanelTab};
use op_editor_ui::widgets::{control_tooltip, host_canvas_geometry, slides_panel_flow, LayerPanel};

struct Rail {
    app: DesktopApp,
    right: f32,
    header: f32,
    top: f32,
}
impl Rail {
    fn new() -> Self {
        let mut app = DesktopApp::new(None);
        let doc=jian_ops_schema::load_str(r#"{"version":"1.0.0","children":[],"pages":[{"id":"a","name":"A","children":[]},{"id":"b","name":"B","children":[]},{"id":"c","name":"C","children":[]}]}"#).unwrap().value;
        app.host
            .install_imported_state(EditorState::from_document(doc));
        let state = app.host.editor_state_mut();
        state.editor_ui.home.visible = false;
        state.editor_ui.sidebar_open = true;
        state.editor_ui.slides_panel.tab = LeftPanelTab::Layers;
        let rail = host_canvas_geometry::layer_panel_rect(state, app.viewport_height);
        let rect = slides_panel_flow::layers_content_rect(state, rail);
        let regions = LayerPanel::from_editor(state).regions(rect);
        let header = (regions.pages_header_y + regions.pages_rows_top) * 0.5;
        Self {
            app,
            right: rect.origin.x + rect.size.x,
            header,
            top: regions.pages_rows_top,
        }
    }
    fn hover(&mut self, left: f32, top: f32) {
        self.app.pending_cursor_move = Some((left, top));
        self.app.drain_pending_cursor_move();
    }
    fn press(&mut self, left: f32, top: f32) {
        self.hover(left, top);
        assert!(self.app.host.apply_press(
            left,
            top,
            self.app.viewport_width,
            self.app.viewport_height
        ));
    }
    fn release(&mut self) {
        self.app.drain_pending_cursor_move();
        self.app
            .host
            .apply_release_with_viewport(self.app.viewport_width, self.app.viewport_height);
    }
    fn create_dialog() -> Self {
        let mut rail = Self::new();
        rail.press(rail.right - 46., rail.header);
        rail.release();
        assert!(rail.dialog().input.is_select_all());
        rail
    }
    fn dialog(&self) -> &op_editor_core::page_navigation::PageDialog {
        self.app
            .host
            .editor_state()
            .page_nav
            .dialog
            .as_deref()
            .unwrap()
    }
    fn key(&mut self, key: winit::keyboard::NamedKey) {
        self.app
            .handle_key_pressed(&winit::keyboard::Key::Named(key), None);
    }
    fn order(&self) -> Vec<&str> {
        self.app
            .host
            .editor_state()
            .doc
            .pages
            .as_ref()
            .unwrap()
            .iter()
            .map(|page| page.id.as_str())
            .collect()
    }
}
#[test]
fn ime_end_then_deleting_group_name_leaves_no_stale_byte_range() {
    use winit::keyboard::{Key, NamedKey};
    let mut rail = Rail::create_dialog();
    for letter in ["r", "t"] {
        rail.app
            .handle_key_pressed(&Key::Character(letter.into()), Some(letter));
    }
    assert_eq!(rail.dialog().input.text(), "rt");
    rail.app.host.apply_ime_preedit("", None);
    rail.app.zoom_modifier = true;
    rail.app
        .handle_key_pressed(&Key::Character("a".into()), None);
    rail.app.zoom_modifier = false;
    rail.key(NamedKey::Delete);
    assert_eq!(rail.dialog().input.effective_text(), "");
    assert!(rail.dialog().input.composition().is_none());
}
#[test]
fn transfer_search_accepts_ime_and_applies_the_selected_group_only() {
    use winit::keyboard::NamedKey;
    let mut rail = Rail::new();
    let state = rail.app.host.editor_state_mut();
    for index in 0..12 {
        assert!(state.organize_pages(Change::Create(format!("项目 {index}"), vec![])));
    }
    let target = state.page_groups[11].id.clone();
    assert!(rail.app.host.apply_right_press(
        60.,
        rail.top + 16.,
        rail.app.viewport_width,
        rail.app.viewport_height,
    ));
    let menu = rail
        .app
        .host
        .editor_state()
        .editor_ui
        .layer_context_menu
        .as_ref()
        .unwrap();
    let point = (menu.anchor_x + 36., menu.anchor_y + 20.);
    rail.press(point.0, point.1);
    rail.release();
    assert!(rail.dialog().filtering);
    rail.app.host.apply_ime_preedit("xiang", Some((5, 5)));
    rail.key(NamedKey::Enter);
    assert!(rail.dialog().before_preedit.is_some());
    rail.app.host.apply_ime_commit("项目 1");
    assert_eq!(rail.dialog().filter.text(), "项目 1");
    rail.key(NamedKey::Enter);
    assert!(rail.dialog().filtering);
    rail.key(NamedKey::Tab);
    assert!(rail.dialog().confirm);
    rail.key(NamedKey::ArrowUp);
    assert!(!rail.dialog().confirm);
    rail.key(NamedKey::Enter);
    let state = rail.app.host.editor_state_mut();
    assert!(state.page_nav.dialog.is_none());
    assert_eq!(state.page_group(&target).unwrap().page_ids, ["a"]);
    assert!(state.undo());
    assert_eq!(rail.order(), ["a", "b", "c"]);
}

#[test]
fn keyboard_checks_only_the_focused_page_and_renames_the_group_in_place() {
    use winit::keyboard::NamedKey;
    let mut rail = Rail::create_dialog();
    rail.key(NamedKey::ArrowDown);
    rail.key(NamedKey::Space);
    assert_eq!(rail.dialog().checked.len(), 1);
    rail.key(NamedKey::Enter);
    let state = rail.app.host.editor_state_mut();
    assert_eq!(state.page_groups[0].page_ids, ["a"]);
    state.page_nav.focused_group = Some(state.page_groups[0].id.clone());
    rail.key(NamedKey::F2);
    assert!(rail.dialog().inline.is_some());
    rail.app.host.apply_ime_commit("库存");
    rail.key(NamedKey::Enter);
    assert_eq!(rail.app.host.editor_state().page_groups[0].name, "库存");
    assert_eq!(rail.order(), ["a", "b", "c"]);
}

#[test]
fn group_name_composition_owns_confirmation_and_cancellation() {
    use winit::keyboard::NamedKey;
    let mut rail = Rail::create_dialog();
    rail.app.host.apply_ime_preedit("", None);
    assert!(rail.dialog().input.is_select_all());
    rail.app.host.apply_ime_commit("数据");
    rail.app.host.apply_ime_preedit("yuan", Some((4, 4)));
    rail.key(NamedKey::Enter);
    assert_eq!(rail.dialog().input.effective_text(), "数据yuan");
    rail.app.host.apply_ime_preedit("", None);
    rail.app.host.apply_ime_commit("源");
    rail.app.host.apply_ime_preedit("x", None);
    rail.key(NamedKey::Escape);
    assert_eq!(rail.dialog().input.effective_text(), "数据源");
    rail.key(NamedKey::Backspace);
    assert_eq!(rail.dialog().input.effective_text(), "数据");
    rail.key(NamedKey::Enter);
    assert_eq!(rail.app.host.editor_state().page_groups[0].name, "数据");
}
#[test]
fn group_fields_take_pointer_selection_and_move_the_ime_anchor() {
    use winit::keyboard::NamedKey;
    let mut rail = Rail::create_dialog();
    let (width, height) = (rail.app.viewport_width, rail.app.viewport_height);
    rail.app.host.set_now_ms(1300);
    rail.app.host.apply_ime_commit("页面分组");
    rail.key(NamedKey::Home);
    let anchor = rail.app.host.ime_anchor_rect(width, height).unwrap();
    let left = anchor.origin.x;
    let top = anchor.origin.y + 8.;
    assert!(left > width * 0.5 - 216.);
    rail.press(left + 13., top);
    assert_eq!(rail.dialog().input.caret(), "页".len());
    assert!(rail.dialog().input.caret_visible(1300));
    rail.hover(left + 39., top);
    rail.release();
    assert_eq!(rail.dialog().input.highlight_range(), Some((3, 9)));
    rail.app.host.apply_ime_preedit("mian", None);
    rail.key(NamedKey::Tab);
    assert!(rail.dialog().filtering);
    assert_eq!(rail.dialog().input.effective_text(), "页面分组");
    assert!(
        rail.app
            .host
            .ime_anchor_rect(width, height)
            .unwrap()
            .origin
            .y
            > top + 20.
    );
    rail.app.host.apply_ime_commit("过滤");
    rail.key(NamedKey::Tab);
    rail.app.host.apply_ime_preedit("mian", None);
    rail.app.host.apply_ime_preedit("", None);
    rail.app.host.apply_ime_commit("面");
    assert_eq!(rail.dialog().input.text(), "页面组");
    assert_eq!(rail.dialog().filter.text(), "过滤");
}
#[test]
fn find_field_can_erase_after_an_empty_preedit() {
    let mut rail = Rail::new();
    assert!(rail.app.host.document_find_key("f", true, false));
    rail.app.host.apply_ime_commit("查找");
    rail.app.host.apply_ime_preedit("", None);
    rail.key(winit::keyboard::NamedKey::Backspace);
    let find = rail.app.host.editor_state().find.as_ref().unwrap();
    assert_eq!(find.input.effective_text(), "查");
}
#[test]
fn group_modal_cursor_follows_text_choices_and_disabled_submit() {
    use op_host_native::CursorHint;
    let mut rail = Rail::create_dialog();
    let (width, height) = (rail.app.viewport_width, rail.app.viewport_height);
    let field = rail.app.host.ime_anchor_rect(width, height).unwrap();
    let left = width * 0.5 - 216.;
    let top = field.origin.y - 53.;
    let submit = (left + 392., top + 406.);
    for (horizontal, vertical, hint) in [
        (left + 40., top + 62., CursorHint::Text),
        (left + 30., top + 140., CursorHint::Pointer),
        (left + 408., top + 22., CursorHint::Pointer),
        (submit.0, submit.1, CursorHint::Pointer),
        (left + 20., top + 20., CursorHint::Default),
    ] {
        rail.hover(horizontal, vertical);
        assert_eq!(
            rail.app
                .host
                .cursor_hint(horizontal, vertical, width, height),
            hint
        );
    }
    rail.key(winit::keyboard::NamedKey::Backspace);
    assert_eq!(
        rail.app.host.cursor_hint(submit.0, submit.1, width, height),
        CursorHint::Default
    );
    rail.press(submit.0, submit.1);
    rail.release();
    assert!(rail.app.host.editor_state().page_groups.is_empty());
    rail.press(left + 408., top + 22.);
    rail.release();
    assert!(rail.app.host.editor_state().page_nav.dialog.is_none());
}
#[test]
fn header_tooltips_reach_the_desktop_dwell_timer() {
    let mut rail = Rail::new();
    rail.app.host.set_now_ms(200);
    for (inset, key) in [
        (46., "pages.newGroup"),
        (74., "pages.organize"),
        (18., "pages.addPage"),
    ] {
        rail.hover(rail.right - inset, rail.header);
        let ui = &rail.app.host.editor_state().editor_ui;
        assert_eq!(ui.control_hint.map(|hint| hint.key), Some(key));
        assert!(!control_tooltip::visible(ui, 200));
        assert!(control_tooltip::visible(ui, 650));
    }
    rail.hover(46., rail.top + 16.);
    assert!(rail
        .app
        .host
        .editor_state()
        .editor_ui
        .control_hint
        .is_none());
}
#[test]
fn organizer_menu_owns_hover_and_click_above_another_page() {
    let mut rail = Rail::new();
    rail.press(rail.right - 74., rail.header);
    rail.release();
    let menu = rail
        .app
        .host
        .editor_state()
        .page_nav
        .dialog
        .as_ref()
        .unwrap();
    let [left, top] = menu.anchor;
    let point = (left + 48., top + 54.);
    rail.hover(point.0, point.1);
    let state = rail.app.host.editor_state();
    assert_eq!(state.editor_ui.hovered_page_index, None);
    assert_eq!(state.page_nav.dialog.as_ref().unwrap().cursor, 1);
    rail.press(point.0, point.1);
    rail.release();
    assert_eq!(rail.order().len(), 4);
    assert_eq!(rail.app.host.editor_state().ui.active_page_index, 3);
}
#[test]
fn reorder_within_rail_preserves_active_page_and_undo() {
    let mut rail = Rail::new();
    rail.press(60., rail.top + 80.);
    rail.hover(60., rail.top + 6.);
    rail.release();
    assert_eq!(rail.order(), ["c", "a", "b"]);
    assert_eq!(rail.app.host.editor_state().ui.active_page_index, 1);
    assert!(rail.app.host.editor_state_mut().undo());
    assert_eq!(rail.order(), ["a", "b", "c"]);
}
#[test]
fn organizer_expand_collapse_and_cancel_do_not_navigate() {
    let mut rail = Rail::new();
    let state = rail.app.host.editor_state_mut();
    assert!(state.organize_pages(Change::Create("Group".into(), vec![1, 2])));
    let id = state.page_groups[0].id.clone();
    let revision = state.document_revision();
    for (row, closed) in [(3, true), (2, false)] {
        rail.press(rail.right - 74., rail.header);
        rail.release();
        let [left, top] = rail
            .app
            .host
            .editor_state()
            .page_nav
            .dialog
            .as_ref()
            .unwrap()
            .anchor;
        rail.press(left + 24., top + 22. + row as f32 * 32.);
        rail.release();
        let state = rail.app.host.editor_state();
        assert!(state.page_nav.dialog.is_none());
        assert_eq!(state.page_nav.collapsed.contains(&id), closed);
        assert_eq!(state.document_revision(), revision);
        assert_eq!(state.ui.active_page_index, 0);
    }
    rail.press(60., rail.top + 80.);
    rail.hover(60., rail.top + 8.);
    assert!(rail.app.host.document_find_key("Escape", false, false));
    rail.release();
    assert_eq!(rail.order(), ["a", "b", "c"]);
    assert_eq!(rail.app.host.editor_state().document_revision(), revision);
}
#[test]
fn page_drag_down_and_outside_have_different_results() {
    let mut rail = Rail::new();
    rail.press(60., rail.top + 16.);
    rail.hover(rail.right + 240., rail.top + 80.);
    rail.release();
    assert_eq!(rail.order(), ["a", "b", "c"]);
    rail.press(60., rail.top + 16.);
    rail.hover(60., rail.top + 91.);
    rail.release();
    assert_eq!(rail.order(), ["b", "c", "a"]);
    assert_eq!(rail.app.host.editor_state().ui.active_page_index, 2);
}
#[test]
fn move_into_folded_group_then_reorder_the_whole_group() {
    let mut rail = Rail::new();
    let state = rail.app.host.editor_state_mut();
    assert!(state.organize_pages(Change::Create("Group".into(), vec![2])));
    let id = state.page_groups[0].id.clone();
    state.page_nav.collapsed.insert(id.clone());
    rail.press(60., rail.top + 16.);
    rail.hover(60., rail.top + 80.);
    rail.release();
    assert_eq!(rail.order(), ["b", "c", "a"]);
    assert!(rail
        .app
        .host
        .editor_state()
        .page_nav
        .collapsed
        .contains(&id));
    rail.press(60., rail.top + 48.);
    rail.hover(60., rail.top + 7.);
    rail.release();
    assert_eq!(rail.order(), ["c", "a", "b"]);
    assert!(rail
        .app
        .host
        .editor_state()
        .page_nav
        .collapsed
        .contains(&id));
}
