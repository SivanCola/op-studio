//! Document save tool used by the Rust HTTP CLI transport.

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use op_editor_core::EditorState;
use serde::Serialize;

use super::{McpTool, ToolErrorCode, ToolOutcome};

pub struct SaveDocument {
    document_payload: Result<Vec<u8>, String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EditorMeta {
    #[serde(skip_serializing_if = "serde_json::Value::is_null")]
    page_groups: serde_json::Value,
    active_page_index: usize,
    preserve_authored_geometry: bool,
}

impl McpTool for SaveDocument {
    fn name(&self) -> &str {
        "save_document"
    }

    fn call(&self, args: &BTreeMap<String, String>) -> ToolOutcome {
        let Some(path) = args.get("filePath").filter(|path| !path.trim().is_empty()) else {
            return ToolOutcome::Err(
                ToolErrorCode::MissingArgument,
                "filePath is required".into(),
            );
        };
        let path = resolve_path(path);
        let bytes = match &self.document_payload {
            Ok(bytes) => bytes,
            Err(error) => return ToolOutcome::Err(ToolErrorCode::ToolFailed, error.clone()),
        };
        if let Err(e) = publish(&path, |file| file.write_all(bytes)) {
            return ToolOutcome::Err(
                ToolErrorCode::ToolFailed,
                format!("save document failed: {e}"),
            );
        }
        let mut out = BTreeMap::new();
        out.insert("ok".into(), "true".into());
        out.insert("filePath".into(), path.display().to_string());
        ToolOutcome::Ok(out)
    }
}

pub fn save_document_snapshot(state: &EditorState) -> SaveDocument {
    // Stream once into the immutable MCP snapshot. The schema writer
    // externalizes shared images while serializing, avoiding both a
    // document-sized `Value` and a second final `String` allocation.
    let mut document_payload = Vec::new();
    let thumbnails = jian_ops_schema::image_thumbs::capture_snapshot();
    let document_payload = jian_ops_schema::image_table::write_document_with_extension(
        &mut document_payload,
        &state.doc,
        &thumbnails,
        "editorMeta",
        &EditorMeta {
            page_groups: state.serialized_page_groups(),
            active_page_index: state.ui.active_page_index,
            preserve_authored_geometry: state.editor_ui.preserve_authored_geometry,
        },
    )
    .map(|_| document_payload)
    .map_err(|error| format!("serialize document failed: {error}"));
    SaveDocument { document_payload }
}

fn resolve_path(raw: &str) -> PathBuf {
    let path = PathBuf::from(raw);
    if path.is_absolute() {
        path
    } else {
        std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(path)
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn publish(
    path: &Path,
    write: impl FnOnce(&mut std::fs::File) -> io::Result<()>,
) -> io::Result<()> {
    // Resolve existing links before replacing the entry, as File::create follows them.
    let target = if path.is_symlink() {
        path.canonicalize()?
    } else {
        path.to_owned()
    };
    let parent = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut staged = tempfile::NamedTempFile::new_in(parent)?;
    if let Ok(metadata) = target.metadata() {
        if !metadata.is_file() || metadata.permissions().readonly() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        staged.as_file().set_permissions(metadata.permissions())?;
    }
    write(staged.as_file_mut())?;
    staged.as_file().sync_all()?;
    staged.persist(target).map_err(|e| e.error)?;
    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn publish(_: &Path, _: impl FnOnce(&mut std::fs::File) -> io::Result<()>) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn failed_snapshot_write_keeps_previous_document_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("design.op");
    std::fs::write(&target, b"original").unwrap();
    let result = publish(&target, |file| {
        file.write_all(b"partial")?;
        Err(io::Error::other("interrupted"))
    });
    assert!(result.is_err());
    assert_eq!(std::fs::read(&target).unwrap(), b"original");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    publish(&target, |file| file.write_all(b"complete")).unwrap();
    assert_eq!(std::fs::read(target).unwrap(), b"complete");
}
