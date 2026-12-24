//! Browser file handoff for the shared CAD sheet.
use crate::{
    dom_io::{js_bytes, open_file_picker, read_file, ReadMode},
    repaint_ctx::RepaintContext,
};
use op_editor_core::cad_2d::exchange::{FileAction, Plot};
use std::{cell::RefCell, rc::Rc};

fn notice<C: RepaintContext>(inner: &Rc<RefCell<C>>, message: String) {
    let mut b = inner.borrow_mut();
    b.host_mut()
        .editor_state_mut()
        .cad_file_notice(Some(message));
    b.host_mut().mark_editor_state_dirty();
    let _ = b.repaint();
}

fn download<C: RepaintContext>(
    inner: &Rc<RefCell<C>>,
    action: FileAction,
    plot: Plot,
    font: Option<&[u8]>,
) {
    let (name, mime, data) = match action {
        FileAction::Dxf => (
            "drawing.dxf",
            "image/vnd.dxf",
            plot.dxf().map(String::into_bytes),
        ),
        FileAction::Pdf(page) => ("drawing.pdf", "application/pdf", plot.pdf(page, font)),
        _ => return,
    };
    match data {
        Ok(bytes) => {
            if crate::web_clipboard::download_bytes(name, mime, &bytes).is_err() {
                notice(inner, "Download failed".into())
            } else if let Some(message) = plot.warnings.into_iter().next() {
                notice(inner, message)
            }
        }
        Err(e) => notice(inner, e),
    }
}

fn finish_import<C: RepaintContext>(b: &mut C, result: Result<Vec<String>, String>) {
    let state = b.host_mut().editor_state_mut();
    if let Err(e) = result {
        state.cad_import_error(e);
    } else if crate::live_sync_glue::exceeds_sync_limit(&state.doc) {
        let locale = state.editor_ui.effective_locale();
        if let Some(report) = state.cad.as_mut().and_then(|s| s.output.report.as_mut()) {
            report.details.insert(
                0,
                op_editor_core::cad_2d::exchange::ImportDetail {
                    text: op_i18n::translate(locale, "cad.syncLimit").to_string(),
                    loss: true,
                },
            );
        }
    }
    b.host_mut().mark_editor_state_dirty();
    let _ = b.repaint();
}

pub(crate) fn drain<C: RepaintContext + 'static>(inner: &Rc<RefCell<C>>) {
    let Some(action) = inner
        .borrow_mut()
        .host_mut()
        .editor_state_mut()
        .cad_file_action()
    else {
        return;
    };
    if action == FileAction::Import {
        let inner = inner.clone();
        // Opening another document can reset its revision to the same number.
        let identity = |s: &op_editor_core::EditorState| {
            (
                s.document_generation(),
                s.document_revision(),
                s.ui.active_page_index,
            )
        };
        let initial = identity(inner.borrow().host().editor_state());
        open_file_picker(
            ".dxf",
            Box::new(move |file| {
                if file.size() > Plot::DXF_LIMIT as f64 {
                    let mut b = inner.borrow_mut();
                    if identity(b.host().editor_state()) == initial {
                        finish_import(&mut *b, Err("DXF exceeds 32 MiB".into()));
                    }
                    return;
                }
                let target = inner.clone();
                read_file(
                    file,
                    ReadMode::Bytes,
                    Box::new(move |value| {
                        let mut b = target.borrow_mut();
                        let state = b.host().editor_state();
                        if identity(state) != initial || state.cad.is_none() {
                            return;
                        }
                        let result = js_bytes(&value)
                            .and_then(|bytes| String::from_utf8(bytes).ok())
                            .ok_or_else(|| "DXF requires UTF-8".to_owned())
                            .and_then(|text| crate::widget_host::import_dxf(b.host_mut(), &text));
                        finish_import(&mut *b, result);
                    }),
                );
            }),
        );
        return;
    }
    if matches!(action, FileAction::Cut | FileAction::Stl) {
        let result = inner.borrow().host().editor_state().cad_part_file(action);
        if let Err(e) = result.and_then(|file| {
            crate::web_clipboard::download_bytes(file.name, file.mime, &file.bytes)
                .map_err(|_| "Download failed".to_string())
        }) {
            notice(inner, e)
        }
        return;
    }
    let plot = inner.borrow().host().editor_state().cad_plot();
    match plot {
        Err(e) => notice(inner, e),
        Ok(plot) if matches!(action, FileAction::Pdf(_)) && plot.needs_font() => {
            let url = crate::daemon_base::daemon_url("/pkg/assets/fonts/NotoSansSC-VF.ttf");
            let inner = inner.clone();
            crate::web_asset_fetch::fetch_bytes(&url, move |result| {
                download(&inner, action, plot, result.ok().as_deref())
            });
        }
        Ok(plot) => download(inner, action, plot, None),
    }
}
