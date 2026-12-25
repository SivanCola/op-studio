//! Optimistic concurrency for long-lived, file-backed MCP sessions.
use super::{tool_profile, McpServeError};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io;
use std::path::Path;

#[derive(Default)]
pub(super) struct FileVersion(Option<[u8; 32]>);

fn fingerprint(path: &Path) -> io::Result<[u8; 32]> {
    let mut hash = Sha256::new();
    io::copy(&mut File::open(path)?, &mut hash)?;
    Ok(hash.finalize().into())
}

impl FileVersion {
    pub(super) fn load(&mut self, path: &Path) -> Result<super::EditorState, McpServeError> {
        let version = fingerprint(path).map_err(|e| McpServeError::Document(e.to_string()))?;
        let state = super::load_editor_state(path)?;
        self.0 = Some(version);
        Ok(state)
    }

    pub(super) fn for_request(
        &self,
        path: &Path,
        call: &op_mcp::ToolCall,
    ) -> io::Result<Option<File>> {
        let write = tool_profile::profile_for(&call.tool)
            .is_some_and(|profile| profile.access == tool_profile::ToolAccess::Write);
        let same_file_save = call.tool == "save_document"
            && call.arguments.get("filePath").is_some_and(|dest| {
                let dest = Path::new(dest);
                dest == path
                    || matches!((dest.canonicalize(),path.canonicalize()),(Ok(a),Ok(b)) if a==b)
            });
        // Ordinary writes to another document do not depend on the primary
        // session's version. For save_document only the destination matters.
        let primary_write =
            write && super::file_path::secondary_path(call, "filePath", Some(path)).is_none();
        if primary_write || same_file_save {
            self.lock_current(path)
        } else {
            Ok(None)
        }
    }

    pub(super) fn lock_current(&self, path: &Path) -> io::Result<Option<File>> {
        let Some(expected) = self.0 else {
            return Ok(None);
        };
        // The document inode changes on every atomic save. Lock a stable
        // path instead, keeping the handle until the new version is recorded.
        // Never unlink the lock: a waiter may already have opened it.
        let key = Sha256::digest(path.canonicalize()?.as_os_str().as_encoded_bytes());
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(std::env::temp_dir().join(format!("op-mcp-{key:x}.lock")))?;
        lock.try_lock().map_err(|_| {
            io::Error::other("another session is saving this document; retry the edit")
        })?;
        if fingerprint(path)? != expected {
            return Err(io::Error::other(
                "document changed on disk; reopen it before editing",
            ));
        }
        Ok(Some(lock))
    }

    pub(super) fn committed(&mut self, path: &Path) -> Result<(), McpServeError> {
        if self.0.is_some() {
            self.0 = Some(fingerprint(path).map_err(|e| McpServeError::Document(e.to_string()))?);
        }
        Ok(())
    }
}
