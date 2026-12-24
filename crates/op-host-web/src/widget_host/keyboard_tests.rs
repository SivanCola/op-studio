use super::WidgetHost;
use op_editor_core::{
    agent_settings::SettingsFocus, figma_import_state::ImportSource, ui_draft::ColorTarget,
    EditorState, NodeId, PropertyFocus,
};
use op_editor_ui::{
    widgets::ImportMenu, KeyCode, KeyEvent, KeyLocation, KeyState, KeyValue, Modifiers, Point2D,
};

fn seed_text_edit(host: &mut WidgetHost, content: &str) {
    let doc = jian_ops_schema::load_str(&format!(
        r##"{{"version":"1.0.0","children":[
          {{"type":"text","id":"t1","name":"Title","x":0,"y":0,"width":100,"height":24,
           "content":{content:?},"font_size":16,"fills":[{{"type":"solid","color":"#111827"}}]}}
        ]}}"##
    ))
    .expect("fixture JSON parses")
    .value;
    host.editor_state = EditorState::from_document(doc);
    host.editor_state.set_single_selection(NodeId::new("t1"));
    assert!(host.editor_state.start_text_edit(NodeId::new("t1")));
}

#[test]
fn model3d_escape_clears_the_first_point_before_exiting_measure_mode() {
    use op_editor_core::model3d::{Model3d, StageTool};
    let mut host = WidgetHost::new();
    host.editor_state = EditorState::starter();
    host.editor_state
        .create_model_3d(Model3d::default(), (0., 0.))
        .unwrap();
    host.editor_state.editor_ui.stage.tool = StageTool::Measure;
    let (w, h) = (1440., 900.);
    host.last_viewport_w = w;
    host.last_viewport_h = h;
    let (x, y, width, height) = host.canvas_region(w, h);
    let (cx, cy) = (x + width * 0.5, y + height * 0.5);
    assert_eq!(host.resize_cursor_css(cx, cy), "crosshair");
    assert_ne!(host.resize_cursor_css(cx, y + 34.), "crosshair");
    assert!(host.apply_cursor_move(cx, cy));
    assert_eq!(
        host.editor_state.editor_ui.stage.ruler_pointer,
        Some([cx, cy])
    );
    assert!(host.apply_cursor_move(cx, y + 34.));
    assert!(host.editor_state.editor_ui.stage.ruler_pointer.is_none());
    assert!(host.apply_press(cx, cy, w, h));
    host.apply_release_with_viewport(w, h);
    assert!(host.editor_state.stage_ruler().is_some());
    assert!(host.apply_escape());
    assert!(host.editor_state.stage_ruler().is_none());
    assert!(host.editor_state.stage_active());
    assert!(host.apply_escape());
    assert!(!host.editor_state.stage_active());
    assert_ne!(host.resize_cursor_css(cx, cy), "crosshair");
}

#[test]
fn apply_key_unhandled_event_reports_no_change() {
    let mut host = WidgetHost::new();
    host.editor_state_dirty = false;

    let event = KeyEvent {
        key: KeyValue::Char('a'),
        code: KeyCode::KeyA,
        location: KeyLocation::Standard,
        modifiers: Modifiers::empty(),
        state: KeyState::Pressed,
        repeat: false,
        is_composing: false,
    };

    assert!(!host.apply_key(&event));
    assert!(!host.editor_state_dirty);
}

#[test]
fn keydown_shortcut_cmd_shift_k_toggles_component_browser() {
    let mut host = WidgetHost::new();
    host.editor_state_dirty = false;

    assert!(host.apply_keydown_shortcut("K", true, true, false));
    assert!(host.editor_state.editor_ui.component_browser_open);
    assert!(host.editor_state_dirty);

    host.editor_state_dirty = false;
    host.editor_state
        .editor_ui
        .component_browser_kit_picker_open = true;
    assert!(
        host.input_active(),
        "the open component browser owns keyboard input"
    );

    assert!(host.apply_keydown_shortcut("k", true, true, false));
    assert!(!host.editor_state.editor_ui.component_browser_open);
    assert!(
        !host
            .editor_state
            .editor_ui
            .component_browser_kit_picker_open
    );
    assert!(host.editor_state_dirty);

    host.editor_state_dirty = false;
    assert!(!host.apply_keydown_shortcut("K", true, true, true));
    assert!(!host.editor_state.editor_ui.component_browser_open);
    assert!(!host.editor_state_dirty);
}

#[test]
fn keydown_component_shortcut_does_not_escape_settings_or_git_inputs() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.agent_settings_open = true;
    host.editor_state.editor_ui.agent_settings.focus = Some(SettingsFocus::McpPort);
    host.editor_state_dirty = false;

    assert!(host.apply_keydown_shortcut("K", true, true, false));
    assert!(!host.editor_state.editor_ui.component_browser_open);
    assert_eq!(
        host.editor_state.editor_ui.agent_settings.focus,
        Some(SettingsFocus::McpPort)
    );
    assert!(!host.editor_state_dirty);

    host.editor_state.editor_ui.agent_settings.focus = None;
    host.editor_state.editor_ui.agent_settings_open = false;
    host.editor_state.editor_ui.git_panel.open = true;
    host.editor_state.editor_ui.git_panel.commit_focused = true;

    assert!(host.apply_keydown_shortcut("K", true, true, false));
    assert!(!host.editor_state.editor_ui.component_browser_open);
    assert!(host.editor_state.editor_ui.git_panel.commit_focused);
    assert!(!host.editor_state_dirty);
}

#[test]
fn keydown_import_shortcuts_select_their_source_without_stale_state() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.import_source = ImportSource::Html;
    host.editor_state.editor_ui.import_menu_open = true;
    host.editor_state.editor_ui.import_menu.open = true;
    host.editor_state_dirty = false;

    assert!(host.apply_keydown_shortcut("F", true, true, false));
    assert!(host.editor_state.editor_ui.figma_import_open);
    assert_eq!(
        host.editor_state.editor_ui.import_source,
        ImportSource::Figma
    );
    assert!(!host.editor_state.editor_ui.import_menu_open);
    assert!(host.editor_state_dirty);

    host.editor_state.editor_ui.figma_import_open = false;
    host.editor_state.editor_ui.import_source = ImportSource::Figma;
    host.editor_state_dirty = false;
    assert!(host.apply_keydown_shortcut("h", true, true, false));
    assert!(host.editor_state.editor_ui.figma_import_open);
    assert_eq!(
        host.editor_state.editor_ui.import_source,
        ImportSource::Html
    );
    assert!(host.editor_state_dirty);
}

#[test]
fn keydown_import_shortcuts_require_unmodified_cmd_shift() {
    let mut host = WidgetHost::new();

    assert!(!host.apply_keydown_shortcut("F", false, true, false));
    assert!(!host.apply_keydown_shortcut("H", true, false, false));
    assert!(!host.apply_keydown_shortcut("f", true, true, true));
    assert!(!host.editor_state.editor_ui.figma_import_open);
}

#[test]
fn keydown_import_shortcut_does_not_open_beneath_an_existing_modal() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.import_source = ImportSource::Html;
    host.editor_state.editor_ui.agent_settings_open = true;
    host.editor_state_dirty = false;

    assert!(host.apply_keydown_shortcut("F", true, true, false));

    let ui = &host.editor_state.editor_ui;
    assert!(ui.agent_settings_open);
    assert!(!ui.figma_import_open);
    assert_eq!(ui.import_source, ImportSource::Html);
    assert!(!host.editor_state_dirty);
}

#[test]
fn keydown_import_shortcut_blurs_covered_text_and_ime_owners() {
    let mut host = WidgetHost::new();
    seed_text_edit(&mut host, "hello");
    assert!(host
        .editor_state
        .open_color_picker(ColorTarget::Fill, 120.0));
    host.editor_state.ui.property_focus = Some(PropertyFocus::SizeW);
    host.editor_state.chat.focused = true;
    {
        let ui = &mut host.editor_state.editor_ui;
        ui.chat_model_picker.open = true;
        ui.chat_model_picker_input.set_text("model");
        ui.font_picker.open = true;
        ui.icon_picker.open = true;
        ui.component_browser_open = true;
        ui.ime_preedit = Some(Default::default());
    }

    assert!(host.apply_keydown_shortcut("F", true, true, false));

    assert!(
        host.editor_state.ui.text_editing.is_none(),
        "canvas text edit blurs"
    );
    assert!(
        host.editor_state.ui.property_focus.is_none(),
        "property input blurs"
    );
    assert!(!host.editor_state.chat.focused, "chat input blurs");
    assert!(!host.editor_state.editor_ui.chat_model_picker.open);
    assert!(host
        .editor_state
        .editor_ui
        .chat_model_picker_input
        .text()
        .is_empty());
    assert!(!host.editor_state.editor_ui.font_picker.open);
    assert!(!host.editor_state.editor_ui.icon_picker.open);
    assert!(!host.editor_state.editor_ui.component_browser_open);
    assert!(host.editor_state.editor_ui.ime_preedit.is_none());
    assert!(host.editor_state.ui.color_picker.is_none());
    assert!(!host.input_active(), "no covered input keeps IME ownership");
}

#[test]
fn import_menu_choice_uses_the_shortcut_focus_cleanup() {
    let (vw, vh) = (1200.0, 800.0);
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.import_menu_open = true;
    host.editor_state.editor_ui.import_menu.open = true;
    host.editor_state.chat.focused = true;
    host.editor_state.editor_ui.chat_model_picker.open = true;
    let (anchor, viewport) = host.import_menu_anchor(vw, vh);
    let menu = ImportMenu::for_editor_ui(&host.editor_state.editor_ui);
    let panel = menu.popup_rect(anchor, viewport);
    let point = Point2D::new(
        panel.origin.x + panel.size.x / 2.0,
        panel.origin.y + menu.row_height() / 2.0,
    );

    assert!(host.apply_press(point.x, point.y, vw, vh));

    assert!(host.editor_state.editor_ui.figma_import_open);
    assert!(!host.editor_state.chat.focused);
    assert!(!host.editor_state.editor_ui.chat_model_picker.open);
}

#[test]
fn keydown_import_shortcut_is_inert_while_import_is_in_progress() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.import_source = ImportSource::Figma;
    host.editor_state.editor_ui.figma_import_in_progress = true;
    host.editor_state.chat.focused = true;
    host.editor_state.editor_ui.chat_model_picker.open = true;
    host.editor_state_dirty = false;

    assert!(
        host.apply_keydown_shortcut("H", true, true, false),
        "the chord stays consumed"
    );

    assert_eq!(
        host.editor_state.editor_ui.import_source,
        ImportSource::Figma
    );
    assert!(!host.editor_state.editor_ui.figma_import_open);
    assert!(
        host.editor_state.chat.focused,
        "rejected shortcut has no blur side effect"
    );
    assert!(host.editor_state.editor_ui.chat_model_picker.open);
    assert!(!host.editor_state_dirty);
}

#[test]
fn keydown_import_shortcuts_do_not_escape_settings_or_git_inputs() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.agent_settings_open = true;
    host.editor_state.editor_ui.agent_settings.focus = Some(SettingsFocus::McpPort);
    host.editor_state_dirty = false;

    assert!(host.apply_keydown_shortcut("F", true, true, false));
    assert!(!host.editor_state.editor_ui.figma_import_open);
    assert_eq!(
        host.editor_state.editor_ui.agent_settings.focus,
        Some(SettingsFocus::McpPort)
    );
    assert!(!host.editor_state_dirty);

    host.editor_state.editor_ui.agent_settings.focus = None;
    host.editor_state.editor_ui.agent_settings_open = false;
    host.editor_state.editor_ui.git_panel.open = true;
    host.editor_state.editor_ui.git_panel.commit_focused = true;

    assert!(host.apply_keydown_shortcut("H", true, true, false));
    assert!(!host.editor_state.editor_ui.figma_import_open);
    assert!(host.editor_state.editor_ui.git_panel.commit_focused);
    assert!(!host.editor_state_dirty);
}

#[test]
fn text_edit_horizontal_arrows_move_caret_and_consume_event() {
    let mut host = WidgetHost::new();
    seed_text_edit(&mut host, "hi");
    host.editor_state_dirty = false;

    assert!(host.apply_text_edit_caret(false));
    assert_eq!(host.editor_state.ui.text_edit_input.caret(), 1);
    assert!(host.editor_state_dirty);

    host.editor_state_dirty = false;
    assert!(host.apply_text_edit_caret(true));
    assert_eq!(host.editor_state.ui.text_edit_input.caret(), 2);
    assert!(host.editor_state_dirty);

    host.editor_state_dirty = false;
    assert!(host.apply_text_edit_caret(true));
    assert_eq!(host.editor_state.ui.text_edit_input.caret(), 2);

    assert!(host.editor_state.text_edit_commit());
    assert!(!host.apply_text_edit_caret(true));
}

#[test]
fn text_edit_vertical_arrows_move_caret_and_consume_event() {
    let mut host = WidgetHost::new();
    seed_text_edit(&mut host, "hello\nworld");
    assert!(host.editor_state.text_edit_set_caret(11, false, 0));
    host.editor_state_dirty = false;

    assert!(host.apply_text_edit_vertical(false));
    assert_eq!(host.editor_state.ui.text_edit_input.caret(), 5);
    assert!(host.editor_state_dirty);

    host.editor_state_dirty = false;
    assert!(host.apply_text_edit_vertical(true));
    assert_eq!(host.editor_state.ui.text_edit_input.caret(), 11);
    assert!(host.editor_state_dirty);

    assert!(host.editor_state.text_edit_commit());
    assert!(!host.apply_text_edit_vertical(true));
}

#[test]
fn text_edit_line_edge_jumps_within_current_line() {
    let mut host = WidgetHost::new();
    seed_text_edit(&mut host, "hello\nworld");
    assert!(host.editor_state.text_edit_set_caret(8, false, 0));
    host.editor_state_dirty = false;

    assert!(host.apply_text_edit_line_edge(false));
    assert_eq!(host.editor_state.ui.text_edit_input.caret(), 6);
    assert!(host.editor_state_dirty);

    host.editor_state_dirty = false;
    assert!(host.apply_text_edit_line_edge(true));
    assert_eq!(host.editor_state.ui.text_edit_input.caret(), 11);
    assert!(host.editor_state_dirty);

    assert!(host.editor_state.text_edit_commit());
    assert!(!host.apply_text_edit_line_edge(true));
}

#[test]
fn text_edit_enter_inserts_newline_instead_of_committing() {
    let mut host = WidgetHost::new();
    seed_text_edit(&mut host, "hello\nworld");
    host.editor_state_dirty = false;

    assert!(host.apply_send());
    assert_eq!(
        host.editor_state.ui.text_editing,
        Some(NodeId::new("t1")),
        "Enter must keep the text edit session open"
    );
    assert_eq!(
        host.editor_state.text_edit_content(),
        Some("hello\nworld\n")
    );
    assert_eq!(host.editor_state.ui.text_edit_input.caret(), 12);
    assert!(host.editor_state_dirty);

    assert!(host.apply_text('!'));
    assert_eq!(
        host.editor_state.text_edit_content(),
        Some("hello\nworld\n!")
    );
}

#[test]
fn text_edit_delete_removes_character_after_caret() {
    let mut host = WidgetHost::new();
    seed_text_edit(&mut host, "abcd");
    assert!(host.editor_state.text_edit_set_caret(1, false, 0));
    host.editor_state_dirty = false;

    assert!(host.apply_delete());

    assert_eq!(host.editor_state.text_edit_content(), Some("acd"));
    assert_eq!(host.editor_state.ui.text_edit_input.caret(), 1);
    assert!(host.editor_state_dirty);
}

#[test]
fn shift_c_hides_comments_and_plain_c_arms_comment_mode() {
    use op_editor_core::comment_ui;
    let mut host = WidgetHost::new();
    let state = &mut host.editor_state;
    let anchor = comment_ui::comment_anchor_at(state, None, [1.0, 2.0]);
    comment_ui::begin_comment_draft(state, anchor);
    comment_ui::comment_insert_str(state, "Hi", 1);
    assert_eq!(comment_ui::comment_submit(state, 5), Some(Ok(true)));
    // An open popover types the letter instead.
    comment_ui::close_comment_popover(state);
    assert!(host.apply_tool_shortcut("C", true));
    assert!(host.editor_state.editor_ui.comments.hidden);
    assert!(host.apply_tool_shortcut("c", false));
    let comments = &host.editor_state.editor_ui.comments;
    assert!(comments.mode && !comments.hidden);
}

#[test]
fn single_key_tool_shortcut_switches_tool_when_no_input_focused() {
    use op_editor_core::Tool;
    let mut host = WidgetHost::new();

    // Bare letters switch the active tool (native-host parity); shape variants
    // also sync the toolbar shape slot.
    assert!(host.apply_tool_shortcut("r", false));
    assert_eq!(host.editor_state.tool, Tool::Rect);
    assert_eq!(host.editor_state.editor_ui.shape_tool, Tool::Rect);

    assert!(host.apply_tool_shortcut("t", false));
    assert_eq!(host.editor_state.tool, Tool::Text);
    // Non-shape tool leaves the shape slot on its last shape (Rect).
    assert_eq!(host.editor_state.editor_ui.shape_tool, Tool::Rect);

    assert!(host.apply_tool_shortcut("v", false));
    assert_eq!(host.editor_state.tool, Tool::Select);

    // Unmapped letters are not consumed, so they fall through to apply_text.
    assert!(!host.apply_tool_shortcut("q", false));
    assert_eq!(host.editor_state.tool, Tool::Select);
}

#[test]
fn tool_shortcut_is_suppressed_while_an_input_owns_the_keyboard() {
    use op_editor_core::Tool;
    let mut host = WidgetHost::new();

    // While a text node is being edited, a bare "r" must type into the field,
    // not switch tools — apply_tool_shortcut declines so apply_text wins.
    seed_text_edit(&mut host, "hello");
    host.editor_state.tool = Tool::Select;
    assert!(host.input_active());
    assert!(!host.apply_tool_shortcut("r", false));
    assert_eq!(host.editor_state.tool, Tool::Select);
}

#[test]
fn tool_shortcut_does_not_steal_keys_from_preset_name_input() {
    use op_editor_core::Tool;
    let mut host = WidgetHost::new();
    host.editor_state.tool = Tool::Select;

    // The variables preset dropdown's save-as-name input owns the keyboard.
    host.editor_state.editor_ui.variables_preset_menu_open = true;
    host.editor_state.editor_ui.variables_preset_name_focus = true;
    assert!(host.editor_state.editor_ui.preset_name_input_active());
    assert!(host.input_active());

    // A bare "r" must type into the preset name, not switch to the Rect tool.
    assert!(!host.apply_tool_shortcut("r", false));
    assert_eq!(host.editor_state.tool, Tool::Select);
}

#[test]
fn preset_name_input_receives_typed_keys_backspace_and_commit() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.variables_preset_menu_open = true;
    host.editor_state.editor_ui.variables_preset_name_focus = true;
    host.editor_state.ui.property_input_draft.clear();
    assert!(host.editor_state.editor_ui.preset_name_input_active());

    // Typed keys land in the shared draft the preset menu widget paints.
    assert!(host.apply_text('M'));
    assert!(host.apply_text('i'));
    assert!(host.apply_text('d'));
    assert_eq!(host.editor_state.ui.property_input_draft, "Mid");

    // Backspace pops the last char.
    assert!(host.apply_backspace());
    assert_eq!(host.editor_state.ui.property_input_draft, "Mi");

    // Enter commits the preset and defocuses the name input.
    assert!(host.apply_send());
    assert!(!host.editor_state.editor_ui.variables_preset_name_focus);
    assert!(host.editor_state.ui.property_input_draft.is_empty());
}

#[test]
fn preset_name_input_escape_cancels_without_saving() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.variables_preset_menu_open = true;
    host.editor_state.editor_ui.variables_preset_name_focus = true;
    host.editor_state.ui.property_input_draft = "Draft".to_string();

    // Escape closes just the name input; the dropdown stays open.
    assert!(host.apply_escape());
    assert!(!host.editor_state.editor_ui.variables_preset_name_focus);
    assert!(host.editor_state.editor_ui.variables_preset_menu_open);
    assert!(host.editor_state.ui.property_input_draft.is_empty());
}

#[test]
fn font_picker_owns_keyboard_and_resets_import_hover_while_searching() {
    use op_editor_core::Tool;

    let mut host = WidgetHost::new();
    host.editor_state.tool = Tool::Select;
    host.editor_state.editor_ui.toggle_font_picker();
    host.editor_state.editor_ui.font_picker_import_hover = true;

    assert!(host.input_active());
    assert!(!host.apply_tool_shortcut("r", false));
    assert_eq!(host.editor_state.tool, Tool::Select);

    let ime = crate::event::ime::composition_end("苹方".to_string());
    assert!(host.apply_ime(&ime));
    assert_eq!(host.editor_state.editor_ui.font_picker_search, "苹方");
    assert!(!host.editor_state.editor_ui.font_picker_import_hover);

    host.editor_state.editor_ui.font_picker_import_hover = true;
    assert!(host.apply_backspace());
    assert_eq!(host.editor_state.editor_ui.font_picker_search, "苹");
    assert!(!host.editor_state.editor_ui.font_picker_import_hover);
}

#[test]
fn escape_closes_settings_font_picker_before_settings() {
    let mut host = WidgetHost::new();
    host.editor_state.editor_ui.agent_settings_open = true;
    host.editor_state.editor_ui.toggle_font_picker();

    assert!(host.apply_escape());
    assert!(!host.editor_state.editor_ui.font_picker.open);
    assert!(host.editor_state.editor_ui.agent_settings_open);

    assert!(host.apply_escape());
    assert!(!host.editor_state.editor_ui.agent_settings_open);
}

/// Forward Delete while a settings-modal input is focused must edit the
/// draft and never fall through to canvas node deletion behind the
/// modal (the "API key cannot be deleted" report).
#[test]
fn delete_edits_focused_settings_input_and_keeps_nodes() {
    use op_editor_core::agent_settings::BuiltinAgentField;
    use op_editor_core::PenNodeExt;

    let mut host = WidgetHost::new();
    let node_count = host.editor_state.active_children().len();
    assert!(node_count > 0, "starter document must have nodes");
    let first = host.editor_state.active_children()[0].base().id.clone();
    host.editor_state.set_single_selection(NodeId::new(first));
    let ui = &mut host.editor_state.editor_ui;
    ui.agent_settings_open = true;
    ui.agent_settings
        .add_builtin_agent_with_defaults("Provider", "sk-old", "model-0");
    ui.agent_settings.focus = Some(SettingsFocus::BuiltinAgent {
        index: 0,
        field: BuiltinAgentField::ApiKey,
    });
    op_editor_core::host_ui_transitions::set_settings_input_text(ui, "sk-old".into(), 0);
    ui.settings_input.set_caret(0, 0);

    assert!(host.apply_delete());
    assert_eq!(host.editor_state.editor_ui.settings_input.text(), "k-old");
    assert_eq!(
        host.editor_state.active_children().len(),
        node_count,
        "Delete in a settings field must never remove canvas nodes"
    );
}

#[test]
fn cad_pointer_and_numeric_input_share_the_same_board_on_web() {
    use op_editor_core::cad_2d::{Entity, Point};
    use op_editor_ui::widgets::ToolbarAction;
    let mut host = WidgetHost::new();
    host.editor_state = EditorState::starter();
    let (w, h) = (1280., 860.);
    host.last_viewport_w = w;
    host.last_viewport_h = h;
    host.dispatch_toolbar_action(ToolbarAction::ToggleCad);
    let (left, top, _, _) = host.canvas_region(w, h);
    let view = host.editor_state.viewport;
    let board = host
        .editor_state
        .cad
        .as_ref()
        .unwrap()
        .board(&host.editor_state)
        .unwrap();
    let at = |mm| {
        board.to_document(mm).as_vec2() * view.zoom
            + Point2D::new(left + view.pan_x, top + view.pan_y)
    };
    let start = at(Point::ZERO);
    assert_eq!(host.resize_cursor_css(start.x, start.y), "crosshair");
    host.apply_cursor_move(start.x, start.y);
    host.apply_press(start.x, start.y, w, h);
    host.apply_release_with_viewport(w, h);
    let to = at(Point::new(100., 0.));
    host.apply_cursor_move(to.x, to.y);
    for key in ["1", "0", "0", "Enter", "c"] {
        assert!(host.apply_cad_key(key));
    }
    let half = at(Point::new(50., 0.)) + Point2D::new(2., 3.);
    host.apply_cursor_move(half.x, half.y);
    assert!(host.editor_state.cad.as_ref().unwrap().pointer.is_some());
    host.apply_press(half.x, half.y, w, h);
    host.apply_release_with_viewport(w, h);
    for key in ["1", "0", "Enter"] {
        assert!(host.apply_cad_key(key));
    }
    let board = host
        .editor_state
        .cad
        .as_ref()
        .unwrap()
        .board(&host.editor_state)
        .unwrap();
    let curves = board.features(&host.editor_state);
    assert_eq!(curves.len(), 2);
    let Entity::Circle { center, radius } = curves[1].geometry else {
        panic!()
    };
    assert!((radius - 10.).abs() < 0.001);
    assert!(center.distance(Point::new(50., 0.)) < 0.001);
    assert!(host.apply_cad_key("Escape"));
    assert!(host.editor_state.cad.is_none());
}

#[test]
fn backspace_and_delete_in_preview_never_delete_canvas_selection() {
    let doc = jian_ops_schema::load_str(
        r#"{"version":"1.0","children":[
            {"type":"frame","id":"screen","x":0,"y":0,"width":390,"height":844,"children":[
                {"type":"rectangle","id":"card","x":10,"y":10,"width":100,"height":50},
                {"type":"text_input","id":"input","x":10,"y":80,"width":200,"height":40,"value":"abc"}
            ]}
        ]}"#,
    )
    .expect("preview fixture")
    .value;
    let mut host = WidgetHost::new();
    host.editor_state = EditorState::from_document(doc);
    host.editor_state.set_single_selection(NodeId::new("card"));
    let session = op_preview_core::PreviewSession::enter(
        &host.editor_state.doc,
        (390.0, 844.0),
        &std::collections::BTreeMap::new(),
        0,
        false,
        false,
        jian_core::layout::measure::default_backend(),
        0,
    )
    .expect("preview session");
    host.editor_state.editor_ui.enter_preview();
    host.preview = Some(session);

    assert!(host.is_preview_active());
    let before = serde_json::to_value(host.editor_state.active_children()).unwrap();
    assert!(host.apply_backspace());
    assert!(host.apply_delete());
    assert_eq!(
        serde_json::to_value(host.editor_state.active_children()).unwrap(),
        before,
        "underlying canvas subtree must be untouched in preview mode"
    );

    host.editor_state.editor_ui.exit_preview();
    assert!(!host.is_preview_active());
    assert!(host.apply_delete());
    assert!(op_editor_core::walkers::find_node(
        host.editor_state.active_children(),
        &NodeId::new("card")
    )
    .is_none());
}
