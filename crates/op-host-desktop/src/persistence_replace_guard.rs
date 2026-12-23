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

/// Drain in-flight background saves (and commit pending text drafts) before
/// a document replacement checks dirtiness or performs a synchronous save.
pub(crate) fn drain_before_replace_for_app(app: &mut crate::DesktopApp) -> bool {
    app.host.commit_pending_input_pub();
    if app.save_session.is_active() && !app.finish_background_saves() {
        return false;
    }
    true
}

pub(crate) fn confirm_external_open_for_app_with(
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
    if !drain_before_replace_for_app(app) {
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

#[cfg(test)]
mod app_replace_tests {
    use super::*;
    use crate::save_session::EnqueueOutcome;

    fn temp_op_path(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("op-guard-{tag}-{}-{nanos}.op", std::process::id()))
    }

    fn start_background_snapshot_save(app: &mut crate::DesktopApp, path: &Path) {
        app.host.editor_state_mut().doc.name = Some("snapshot-name".into());
        app.host.editor_state_mut().mark_document_changed();
        assert_eq!(
            app.save_session.enqueue(
                app.host.editor_state(),
                app.host.document_epoch(),
                path.to_path_buf(),
                false,
                None,
            ),
            EnqueueOutcome::Started
        );
        assert!(app.save_session.is_active());
    }

    #[test]
    fn ordinary_replace_drains_background_save_and_skips_prompt_when_clean_after_drain() {
        let path = temp_op_path("clean-after-drain");
        let mut app = crate::DesktopApp::new(None);
        app.current_path = Some(path.clone());
        start_background_snapshot_save(&mut app, &path);

        let ok = drain_before_replace_for_app(&mut app)
            && confirm_replace_with(
                &mut app.host,
                &mut app.current_path,
                app.window.as_ref(),
                |_, _| panic!("drained clean document must not prompt"),
            );
        assert!(ok);
        assert!(!app.save_session.is_active(), "worker drained");
        assert!(
            !app.host.editor_state().is_dirty(),
            "saved baseline advanced"
        );
        assert!(path.exists(), "snapshot written to disk");

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn ordinary_replace_yes_saves_newer_edits_after_drain_without_stale_overwrite() {
        let path = temp_op_path("yes-after-drain");
        let mut app = crate::DesktopApp::new(None);
        app.current_path = Some(path.clone());
        start_background_snapshot_save(&mut app, &path);
        // A newer edit lands after the worker snapshot was taken.
        app.host.editor_state_mut().doc.name = Some("newer-edit".into());
        app.host.editor_state_mut().mark_document_changed();

        let mut asked = false;
        let ok = drain_before_replace_for_app(&mut app)
            && confirm_replace_with(
                &mut app.host,
                &mut app.current_path,
                app.window.as_ref(),
                |_, _| {
                    asked = true;
                    Some(Choice::Yes)
                },
            );
        assert!(ok);
        assert!(asked, "still dirty after drain, so user chose Yes");
        assert!(!app.save_session.is_active(), "no background worker left");

        let saved =
            op_host_services::doc_io::load_editor_state(&path, op_editor_core::Locale::EnUs)
                .expect("synchronously saved file loads");
        assert_eq!(saved.doc.name.as_deref(), Some("newer-edit"));

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn run_file_action_new_drains_background_save_before_confirm_replace() {
        let path = temp_op_path("run-action-drain");
        let mut app = crate::DesktopApp::new(None);
        app.current_path = Some(path.clone());
        start_background_snapshot_save(&mut app, &path);

        // FileAction::New prompts if dirty; after the drain the saved baseline
        // catches up so New proceeds without any native dialog and replaces.
        let outcome = app.run_file_action(op_editor_core::editor_ui_state::FileAction::New);
        assert_eq!(outcome, op_host_services::doc_io::ActionOutcome::Saved);
        assert!(
            !app.save_session.is_active(),
            "worker drained by run_file_action"
        );
        assert_eq!(app.current_path, None);
        assert!(path.exists(), "background save reached disk before New");

        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn dropped_html_and_zip_imports_prompt_and_cancel_keeps_dirty_document() {
        for extension in ["html", "zip"] {
            let current = temp_op_path("drop-current");
            let mut app = crate::DesktopApp::new(None);
            app.current_path = Some(current.clone());
            app.host.editor_state_mut().doc.name = Some("dirty-edit".into());
            app.host.editor_state_mut().mark_document_changed();
            let revision = app.host.editor_state().revision;

            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let drop_path = std::env::temp_dir().join(format!(
                "op-drop-import-{}-{nanos}.{extension}",
                std::process::id()
            ));
            let target = drop_path.clone();
            let mut prompted = false;
            let started = app.begin_html_import_with(drop_path, |app, target_arg| {
                assert_eq!(target_arg, target.as_path());
                confirm_external_open_for_app_with(app, target_arg, |_, _| {
                    prompted = true;
                    Some(Choice::Cancel)
                })
            });

            assert!(!started, ".{extension} import aborted on Cancel");
            assert!(prompted, "dirty document prompted for .{extension}");
            assert!(
                app.current_html_import.is_none(),
                "no import session started"
            );
            assert_eq!(app.host.editor_state().revision, revision);
            assert!(app.host.editor_state().is_dirty(), "edits preserved");
            assert_eq!(app.current_path, Some(current));
        }
    }

    #[test]
    fn dropped_figma_import_prompts_before_spawning_worker() {
        let dir = std::env::temp_dir().join(format!("op-fig-drop-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        // Unique file stem so no adjacent .op exists and prompt_output_mode
        // picks CreateFixed without opening a native overwrite dialog.
        let fig_path = dir.join("dropped-untitled-fixture.fig");
        let mut app = crate::DesktopApp::new(None);
        app.host.editor_state_mut().doc.name = Some("dirty-fig-target".into());
        app.host.editor_state_mut().mark_document_changed();
        let revision = app.host.editor_state().revision;

        let mut prompted = false;
        let started = app.begin_figma_import_with(fig_path, |app, target| {
            confirm_external_open_for_app_with(app, target, |_, _| {
                prompted = true;
                Some(Choice::Cancel)
            })
        });
        assert!(!started, "Cancel aborts the .fig import before spawn");
        assert!(prompted, "dirty document prompted for .fig drop");
        assert!(app.current_figma_import.is_none());
        assert_eq!(app.host.editor_state().revision, revision);
        assert!(app.host.editor_state().is_dirty());

        // Don't Save consent allows the background import to start.
        let started = app
            .begin_figma_import_with(dir.join("dropped-untitled-fixture-2.fig"), |app, target| {
                confirm_external_open_for_app_with(app, target, |_, _| Some(Choice::No))
            });
        assert!(started, "Don't Save proceeds with the import");
        crate::figma_import_session::cancel(&mut app.host, &mut app.current_figma_import);
        assert!(app.current_figma_import.is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
