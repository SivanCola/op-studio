//! The desktop shell owns file dialogs. CAD import is an ordinary document edit.
use op_editor_core::cad_2d::exchange::{FileAction, Plot};
use op_host_native::WidgetHostNative;

pub fn drain(host: &mut WidgetHostNative) -> bool {
    let Some(action) = host.editor_state_mut().cad_file_action() else {
        return false;
    };
    match execute(host, action) {
        Ok(_) if action == FileAction::Import => {}
        Err(e) if action == FileAction::Import => host.editor_state_mut().cad_import_error(e),
        Ok(warnings) => host
            .editor_state_mut()
            .cad_file_notice(warnings.into_iter().next()),
        Err(e) => host.editor_state_mut().cad_file_notice(Some(e)),
    }
    host.mark_editor_state_dirty();
    true
}

fn execute(host: &mut WidgetHostNative, action: FileAction) -> Result<Vec<String>, String> {
    if action == FileAction::Import {
        if !host.gate_collaboration_action(
            op_editor_core::CollabGateAction::Document(
                op_editor_core::CollabDocumentMutation::NodeBatch,
            ),
            op_editor_core::CollabEditSource::Import,
        ) {
            return Err("DXF import requires edit access".into());
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("DXF", &["dxf"])
            .pick_file()
        else {
            return Ok(vec![]);
        };
        if path.metadata().map_err(|e| e.to_string())?.len() > Plot::DXF_LIMIT as u64 {
            return Err("DXF exceeds 32 MiB".into());
        }
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let text = String::from_utf8(bytes).map_err(|_| "DXF requires UTF-8")?;
        return host.import_cad_dxf(&text);
    }
    if matches!(action, FileAction::Cut | FileAction::Stl) {
        let file = host.editor_state().cad_part_file(action)?;
        save(file.name, file.extension, file.bytes)?;
        return Ok(vec![]);
    }
    let plot = host.editor_state().cad_plot()?;
    let (ext, bytes) = match action {
        FileAction::Pdf(page) => (
            "pdf",
            plot.pdf(
                page,
                Some(include_bytes!(
                    "../../../packaging/shared/fonts/NotoSansSC-VF.ttf"
                )),
            )?,
        ),
        FileAction::Dxf => ("dxf", plot.dxf()?.into_bytes()),
        _ => unreachable!(),
    };
    save(&format!("drawing.{ext}"), ext, bytes)?;
    Ok(plot.warnings)
}
fn save(name: &str, ext: &str, bytes: Vec<u8>) -> Result<(), String> {
    let Some(path) = rfd::FileDialog::new()
        .set_file_name(name)
        .add_filter(ext, &[ext])
        .save_file()
    else {
        return Ok(());
    };
    if !path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
    {
        return Err(format!("Expected .{ext} extension"));
    }
    std::fs::write(path, bytes).map_err(|e| e.to_string())?;
    Ok(())
}
