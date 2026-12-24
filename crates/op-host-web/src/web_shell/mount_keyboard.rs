//! Keyboard listener registration for the pure-Rust `wgpu` web mount.

use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use web_sys::KeyboardEvent;

use super::inner::ShellInner;
use crate::listener::{add_listener, now_ms_perf, now_unix_secs, Listener};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SaveShortcutRoute {
    VsCodeParent,
    LocalFile,
}

fn save_shortcut_route(embed: op_editor_core::EmbedHost) -> SaveShortcutRoute {
    if embed == op_editor_core::EmbedHost::VsCode {
        SaveShortcutRoute::VsCodeParent
    } else {
        SaveShortcutRoute::LocalFile
    }
}

fn queue_local_file_save(host: &mut crate::widget_host::WidgetHost) {
    host.commit_pending_edits_for_save();
    host.editor_state_mut().editor_ui.pending_file_action =
        Some(op_editor_core::editor_ui_state::FileAction::Save);
}

pub(super) fn register_keyboard_listeners(
    inner: &Rc<RefCell<ShellInner>>,
    win_target: &web_sys::EventTarget,
    listeners: &mut Vec<Listener>,
) -> Result<(), JsValue> {
    {
        let inner = Rc::clone(inner);
        add_listener::<KeyboardEvent, _, _>(win_target, "keydown", listeners, move |evt| {
            use op_editor_core::ReorderDirection;
            if evt.is_composing() {
                return;
            }
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            b.host.set_clocks(now_ms_perf(), now_unix_secs());
            let key = evt.key();
            let starts_space_pan = evt.code() == "Space"
                && !evt.repeat()
                && !evt.meta_key()
                && !evt.ctrl_key()
                && !evt.alt_key();
            let is_mod = evt.meta_key() || evt.ctrl_key();
            let shift = evt.shift_key();
            let nudge = if shift { 10.0 } else { 1.0 };
            let image_popover_open = {
                let panel = &b.host.editor_state().editor_ui.image_panel;
                panel.search_open || panel.generate_open
            };
            let prompt_center_open = b.host.editor_state().editor_ui.prompt_center.open;
            let preview_active = b.host.is_preview_active();
            if !preview_active
                && !evt.alt_key()
                && !is_mod
                && b.host.editor_state().cad.is_some()
                && b.host.apply_cad_key(&key)
            {
                evt.prevent_default();
                crate::repaint_coalescer::request();
                return;
            }
            if !preview_active && !evt.alt_key() && b.host.document_find_key(&key, is_mod, shift) {
                evt.prevent_default();
                crate::repaint_coalescer::request();
                return;
            }
            if b.host.editor_state().navigation_open()
                && is_mod
                && !matches!(key.as_str(), "v" | "c" | "x")
            {
                evt.prevent_default();
                return;
            }
            let mut consumed = false;
            if starts_space_pan && b.host.editor_state().find.is_none() && b.host.can_space_pan() {
                b.host.set_space_pan(true);
                evt.prevent_default();
                if preview_active {
                    return;
                }
            }
            match key.as_str() {
                "Backspace" if !is_mod => consumed = b.host.apply_backspace(),
                "Delete" if !is_mod => consumed = b.host.apply_delete(),
                "Enter" if !is_mod => consumed = b.host.apply_send(),
                "Escape" if !is_mod => {
                    if preview_active {
                        b.host.exit_preview(0.0, 0.0);
                        consumed = true;
                    } else {
                        consumed = b.host.apply_escape();
                    }
                }
                "Tab" if !is_mod && preview_active => {
                    consumed = b.host.apply_preview_focus(shift);
                    if consumed {
                        evt.prevent_default();
                    }
                }
                "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight" | "Home" | "End"
                    if !is_mod && preview_active =>
                {
                    consumed = b.host.apply_preview_key(key.as_str(), shift);
                    if consumed {
                        evt.prevent_default();
                    }
                }
                "ArrowUp" | "ArrowDown" if !is_mod && prompt_center_open => consumed = true,
                "ArrowLeft" | "ArrowRight" if is_mod && prompt_center_open => consumed = true,
                "ArrowUp" if !is_mod && image_popover_open => consumed = true,
                "ArrowDown" if !is_mod && image_popover_open => consumed = true,
                "ArrowUp" if !is_mod => {
                    consumed = b.host.apply_home_vertical_caret(false, shift)
                        || b.host.apply_text_edit_vertical(false)
                        || b.host.apply_chat_input_vertical_caret(false, shift)
                        || b.host.apply_slides_step(false)
                        || b.host.apply_nudge(0.0, -nudge)
                }
                "ArrowDown" if !is_mod => {
                    consumed = b.host.apply_home_vertical_caret(true, shift)
                        || b.host.apply_text_edit_vertical(true)
                        || b.host.apply_chat_input_vertical_caret(true, shift)
                        || b.host.apply_slides_step(true)
                        || b.host.apply_nudge(0.0, nudge)
                }
                "ArrowLeft" if is_mod && image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(false, shift)
                }
                "ArrowRight" if is_mod && image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(true, shift)
                }
                "Home" if image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(false, shift)
                }
                "End" if image_popover_open => {
                    consumed = b.host.apply_image_panel_edge(true, shift)
                }
                "ArrowLeft" if is_mod => consumed = b.host.apply_text_edit_line_edge(false),
                "ArrowRight" if is_mod => consumed = b.host.apply_text_edit_line_edge(true),
                "ArrowLeft" if !is_mod => {
                    consumed = b.host.apply_home_caret(false, shift)
                        || b.host.apply_prompt_center_caret(false, shift)
                        || b.host.apply_image_panel_caret(false, shift)
                        || b.host.apply_settings_caret(false)
                        || b.host.apply_chat_model_picker_caret(false)
                        || b.host.apply_chat_input_caret(false, shift)
                        || b.host.apply_rename_caret(false)
                        || b.host.apply_text_edit_caret(false)
                        || b.host.apply_property_caret(false)
                        || b.host.apply_workspace_step_board(false)
                        || b.host.apply_nudge(-nudge, 0.0);
                }
                "ArrowRight" if !is_mod => {
                    consumed = b.host.apply_home_caret(true, shift)
                        || b.host.apply_prompt_center_caret(true, shift)
                        || b.host.apply_image_panel_caret(true, shift)
                        || b.host.apply_settings_caret(true)
                        || b.host.apply_chat_model_picker_caret(true)
                        || b.host.apply_chat_input_caret(true, shift)
                        || b.host.apply_rename_caret(true)
                        || b.host.apply_text_edit_caret(true)
                        || b.host.apply_property_caret(true)
                        || b.host.apply_workspace_step_board(true)
                        || b.host.apply_nudge(nudge, 0.0);
                }
                "[" if !is_mod && !b.host.input_active() => {
                    consumed = b.host.apply_reorder(ReorderDirection::Down)
                }
                "]" if !is_mod && !b.host.input_active() => {
                    consumed = b.host.apply_reorder(ReorderDirection::Up)
                }
                "F" | "f" | "H" | "h" | "K" | "k"
                    if is_mod
                        && shift
                        && !evt.alt_key()
                        && !image_popover_open
                        && !prompt_center_open =>
                {
                    consumed =
                        b.host
                            .apply_keydown_shortcut(key.as_str(), is_mod, shift, evt.alt_key())
                }
                "d" | "D" if is_mod && !shift && !image_popover_open && !prompt_center_open => {
                    consumed = b.host.apply_duplicate()
                }
                "t" | "T" if is_mod && !shift && !image_popover_open && !prompt_center_open => {
                    consumed = b.host.apply_new_chat_tab()
                }
                "a" | "A" if is_mod && !shift => consumed = b.host.apply_select_all(),
                "c" | "C" if is_mod && !shift => consumed = b.host.apply_copy(),
                "x" | "X" if is_mod && !shift => consumed = b.host.apply_cut(),
                "v" | "V" if is_mod && !shift => {}
                _ if is_mod && prompt_center_open => consumed = true,
                "z" | "Z" if is_mod && !image_popover_open => {
                    consumed = if shift {
                        crate::collab_sync::reject_redo(b.host.editor_state_mut())
                            || b.host.apply_redo()
                    } else {
                        crate::collab_sync::request_undo(b.host.editor_state_mut())
                            || b.host.apply_undo()
                    };
                }
                "y" | "Y" if is_mod && !shift && !image_popover_open => {
                    consumed = crate::collab_sync::reject_redo(b.host.editor_state_mut())
                        || b.host.apply_redo()
                }
                "s" | "S" if is_mod && !shift => {
                    match save_shortcut_route(b.host.editor_state().editor_ui.embed) {
                        SaveShortcutRoute::VsCodeParent => {
                            b.host.commit_pending_edits_for_save();
                            crate::web_clipboard::post_save_to_parent();
                        }
                        SaveShortcutRoute::LocalFile => {
                            queue_local_file_save(&mut b.host);
                        }
                    }
                    consumed = true;
                }
                _ if is_mod && image_popover_open => consumed = true,
                _ => {
                    if preview_active && !is_mod {
                        let mut chars = key.chars();
                        if let (Some(c), None) = (chars.next(), chars.next()) {
                            if !c.is_control() && b.host.apply_preview_text(&c.to_string()) {
                                consumed = true;
                            }
                        }
                        if !consumed {
                            consumed = b.host.apply_preview_key(key.as_str(), shift);
                        }
                    }
                    if !consumed && !is_mod {
                        if !evt.alt_key() && b.host.apply_tool_shortcut(key.as_str(), shift) {
                            consumed = true;
                        } else if crate::event::ime::keydown_should_insert_text(
                            b.ime.as_ref().is_some_and(|ime| ime.owns_dom_focus()),
                        ) {
                            let mut chars = key.chars();
                            if let (Some(c), None) = (chars.next(), chars.next()) {
                                if !c.is_control() && b.host.apply_text(c) {
                                    consumed = true;
                                }
                            }
                        }
                    }
                }
            }
            if consumed {
                evt.prevent_default();
                crate::repaint_coalescer::request();
            }
            drop(b);
            crate::dom_io::drain_pending_file_action(&inner);
            crate::studio_web::drain_home_replace_confirm(&inner);
            crate::web_chat::drain_chat_flags(&inner);
            crate::web_image_panel::drain_image_jobs(&inner);
            crate::web_builtin_model_discovery::drain_pending_builtin_model_discovery(&inner);
            crate::studio_web::ensure_workspace_pump(&inner);
        })?;
    }

    {
        let inner = Rc::clone(inner);
        add_listener::<KeyboardEvent, _, _>(win_target, "keyup", listeners, move |evt| {
            if evt.code() != "Space" {
                return;
            }
            let Ok(mut b) = inner.try_borrow_mut() else {
                return;
            };
            b.host.set_space_pan(false);
            evt.prevent_default();
        })?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_shortcut_routes_vscode_to_parent_and_standalone_to_local_save() {
        assert_eq!(
            save_shortcut_route(op_editor_core::EmbedHost::VsCode),
            SaveShortcutRoute::VsCodeParent
        );
        assert_eq!(
            save_shortcut_route(op_editor_core::EmbedHost::None),
            SaveShortcutRoute::LocalFile
        );
    }

    #[test]
    fn local_save_shortcut_commits_active_layer_rename_before_queueing() {
        use op_editor_core::pen_node_ext::PenNodeExt as _;
        let mut host = crate::widget_host::WidgetHost::new();
        let id = op_editor_core::NodeId::new("n10");
        assert!(host.editor_state_mut().start_rename_layer(id.clone()));
        assert!(host.editor_state_mut().rename_append("-Renamed"));

        queue_local_file_save(&mut host);

        assert!(
            host.editor_state().ui.layer_rename.is_none(),
            "layer rename session is committed and closed"
        );
        let node = op_editor_core::walkers::find_node(host.editor_state().active_children(), &id)
            .expect("renamed node still present");
        let renamed = node.base().name.clone().unwrap_or_default();
        assert!(
            renamed.ends_with("-Renamed"),
            "typed rename draft landed in node name, got {renamed:?}"
        );
        assert_eq!(
            host.editor_state().editor_ui.pending_file_action,
            Some(op_editor_core::editor_ui_state::FileAction::Save)
        );
    }

    #[test]
    fn commit_pending_edits_for_save_closes_text_edit_and_variable_focus() {
        let mut host = crate::widget_host::WidgetHost::new();
        let doc = jian_ops_schema::load_str(
            r#"{"version":"1.0.0","children":[
              {"type":"text","id":"t1","name":"Title","x":0,"y":0,"width":100,"height":24,"content":"Hello"}
            ]}"#,
        )
        .expect("fixture doc")
        .value;
        *host.editor_state_mut() = op_editor_core::EditorState::from_document(doc);
        assert!(host
            .editor_state_mut()
            .start_text_edit(op_editor_core::NodeId::new("t1")));
        assert!(host.editor_state_mut().text_edit_insert(" world", 100));

        host.commit_pending_edits_for_save();

        assert!(
            host.editor_state().ui.text_editing.is_none(),
            "inline text edit session is committed"
        );
        let node = op_editor_core::walkers::find_node(
            host.editor_state().active_children(),
            &op_editor_core::NodeId::new("t1"),
        )
        .expect("text node present");
        let canonical = serde_json::to_value(node).expect("serialize node");
        assert_eq!(
            canonical.get("content").and_then(|v| v.as_str()),
            Some("Hello world")
        );
        assert!(
            host.editor_state().is_dirty(),
            "committed edit marks document dirty"
        );
    }
}
