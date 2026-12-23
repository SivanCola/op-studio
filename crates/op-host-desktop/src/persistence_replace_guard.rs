//! Ask before New / Open / Open Recent throws away unsaved edits.
//!
//! Only the window close and the Git reloads asked; every other path that
//! replaces the document (File ▸ New, Open, Open Recent — from the menu, the
//! file popover, ⌘N / ⌘O, or Home's recent list) dropped unsaved work without
//! a word. The guard lives on the persistence side so every one of those
//! entry points passes through it — including documents forwarded by a
//! second launch (`single_instance`) or the macOS open-documents event.

use std::path::{Path, PathBuf};

use op_editor_core::EditorState;
use op_host_native::widget_host::WidgetHostNative;

use crate::message_dialog::{ask_yes_no_cancel, Choice};

/// Replacing this document would lose edits that were never saved.
pub(crate) fn replace_needs_confirmation(state: &EditorState) -> bool {
    state.is_dirty()
}

/// `true` = go ahead with the replacement (nothing unsaved, the user saved,
/// or chose to discard); `false` = keep the current document.
pub(crate) fn confirm_replace(
    host: &mut WidgetHostNative,
    current_path: &mut Option<PathBuf>,
    window: Option<&winit::window::Window>,
) -> bool {
    confirm_replace_with(host, current_path, window, |title, body| {
        ask_yes_no_cancel(title, body, rfd::MessageLevel::Warning)
    })
}

/// What to do with a document another launch (or the OS) asked this window
/// to open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExternalOpen {
    /// It is already the open document: keep it (and its edits) as is.
    AlreadyOpen,
    /// Replace the current document with it.
    Replace,
    /// The user kept the current document.
    Keep,
}

/// Guard an externally requested open (second-launch forward, Finder
/// double-click) the same way File ▸ Open is guarded.
/// App-level open guard: drains any in-flight background save before the
/// dirty check or a synchronous Save so an older worker can never finish
/// writing over the newer save after the document is replaced.
pub(crate) fn confirm_external_open_for_app(
    app: &mut crate::DesktopApp,
    target: &Path,
) -> ExternalOpen {
    confirm_external_open_for_app_with(app, target, |title, body| {
        ask_yes_no_cancel(title, body, rfd::MessageLevel::Warning)
    })
}

fn confirm_external_open_for_app_with(
    app: &mut crate::DesktopApp,
    target: &Path,
    ask: impl FnOnce(&str, &str) -> Option<Choice>,
) -> ExternalOpen {
    if app
        .current_path
        .as_deref()
        .is_some_and(|current| same_file(current, target))
    {
        return ExternalOpen::AlreadyOpen;
    }
    app.host.commit_pending_input_pub();
    if app.save_session.is_active() && !app.finish_background_saves() {
        return ExternalOpen::Keep;
    }
    confirm_external_open_with(
        &mut app.host,
        &mut app.current_path,
        app.window.as_ref(),
        target,
        ask,
    )
}

fn confirm_external_open_with(
    host: &mut WidgetHostNative,
    current_path: &mut Option<PathBuf>,
    window: Option<&winit::window::Window>,
    target: &Path,
    ask: impl FnOnce(&str, &str) -> Option<Choice>,
) -> ExternalOpen {
    // Re-launching with the file that is already open must not reload it
    // from disk over unsaved edits; just surface the window.
    if current_path
        .as_deref()
        .is_some_and(|current| same_file(current, target))
    {
        return ExternalOpen::AlreadyOpen;
    }
    if confirm_replace_with(host, current_path, window, ask) {
        ExternalOpen::Replace
    } else {
        ExternalOpen::Keep
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn confirm_replace_with(
    host: &mut WidgetHostNative,
    current_path: &mut Option<PathBuf>,
    window: Option<&winit::window::Window>,
    ask: impl FnOnce(&str, &str) -> Option<Choice>,
) -> bool {
    host.commit_pending_input_pub();
    if !replace_needs_confirmation(host.editor_state()) {
        return true;
    }
    let locale = host.editor_state().editor_ui.locale;
    let name = current_path
        .as_ref()
        .and_then(|path| path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| op_i18n::translate(locale, "dialog.untitledDocument").to_string());
    let body = op_i18n::translate(locale, "dialog.replaceBody").replace("{{name}}", &name);
    match ask(op_i18n::translate(locale, "dialog.unsavedTitle"), &body) {
        // Yes — or no dialog backend (`None`): never drop the edits silently;
        // save first and replace only if the save really happened.
        Some(Choice::Yes) | None => {
            host.commit_variable_row_focus_if_any_pub();
            matches!(
                crate::persistence::handle_save(host, current_path, window),
                crate::persistence::SaveActionOutcome::Saved
            )
        }
        Some(Choice::No) => true,
        Some(Choice::Cancel) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_unsaved_edits_need_a_question() {
        let mut state = EditorState::starter();
        assert!(!replace_needs_confirmation(&state), "a pristine document");
        state.revision += 1;
        assert!(replace_needs_confirmation(&state), "an unsaved edit");
        state.mark_saved_revision();
        assert!(!replace_needs_confirmation(&state), "saved again");
    }

    fn dirty_host() -> WidgetHostNative {
        let mut host = WidgetHostNative::new();
        host.editor_state_mut().revision += 1;
        assert!(host.editor_state().is_dirty());
        host
    }

    #[test]
    fn external_open_of_another_file_asks_before_dropping_unsaved_edits() {
        let mut host = dirty_host();
        let revision = host.editor_state().revision;
        let mut current_path = Some(PathBuf::from("/tmp/openpencil-current.op"));
        let mut asked = false;
        let outcome = confirm_external_open_with(
            &mut host,
            &mut current_path,
            None,
            Path::new("/tmp/openpencil-other.op"),
            |_, _| {
                asked = true;
                Some(Choice::Cancel)
            },
        );
        assert!(asked, "a dirty document must prompt before replacement");
        assert_eq!(outcome, ExternalOpen::Keep);
        assert!(host.editor_state().is_dirty(), "edits are kept");
        assert_eq!(host.editor_state().revision, revision);
        assert_eq!(
            current_path.as_deref(),
            Some(Path::new("/tmp/openpencil-current.op"))
        );
    }

    #[test]
    fn external_open_replaces_after_discard_or_when_clean() {
        let mut host = dirty_host();
        let mut current_path = None;
        let target = Path::new("/tmp/openpencil-other.op");
        let outcome =
            confirm_external_open_with(&mut host, &mut current_path, None, target, |_, _| {
                Some(Choice::No)
            });
        assert_eq!(outcome, ExternalOpen::Replace, "Don't Save discards");

        let mut clean = WidgetHostNative::new();
        let outcome =
            confirm_external_open_with(&mut clean, &mut current_path, None, target, |_, _| {
                panic!("a clean document must not prompt")
            });
        assert_eq!(outcome, ExternalOpen::Replace);
    }

    #[test]
    fn external_open_of_the_current_file_keeps_unsaved_edits_without_asking() {
        let mut host = dirty_host();
        let path = PathBuf::from("/tmp/openpencil-current.op");
        let mut current_path = Some(path.clone());
        let outcome =
            confirm_external_open_with(&mut host, &mut current_path, None, &path, |_, _| {
                panic!("re-opening the current file must not prompt")
            });
        assert_eq!(outcome, ExternalOpen::AlreadyOpen);
        assert!(host.editor_state().is_dirty());
    }

    #[test]
    fn app_external_open_drains_background_saves_before_asking() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("op-guard-drain-{}-{nanos}.op", std::process::id()));
        let mut app = crate::DesktopApp::new(None);
        app.current_path = Some(path.clone());
        app.host.editor_state_mut().doc.name = Some("saved-in-background".into());
        app.host.editor_state_mut().mark_document_changed();
        assert_eq!(
            app.save_session.enqueue(
                app.host.editor_state(),
                app.host.document_epoch(),
                path.clone(),
                false,
                None,
            ),
            crate::save_session::EnqueueOutcome::Started
        );
        assert!(app.save_session.is_active());

        let target =
            path.with_file_name(format!("op-guard-target-{}-{nanos}.op", std::process::id()));
        // Document stays dirty from the drained edit's perspective only if a
        // newer edit lands after the background snapshot; choose Don't Save
        // via the closure seam so no native dialog opens.
        app.host.editor_state_mut().doc.name = Some("edited-after-snapshot".into());
        app.host.editor_state_mut().mark_document_changed();
        let mut asked = false;
        let outcome = confirm_external_open_for_app_with(&mut app, &target, |_, _| {
            asked = true;
            Some(Choice::No)
        });

        assert!(!app.save_session.is_active(), "background worker drained");
        assert!(asked, "unsaved newer edit still prompts after draining");
        assert_eq!(outcome, ExternalOpen::Replace);
        let saved =
            op_host_services::doc_io::load_editor_state(&path, op_editor_core::Locale::EnUs)
                .expect("background save persisted the file");
        assert_eq!(saved.doc.name.as_deref(), Some("saved-in-background"));

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&target);
    }
}
