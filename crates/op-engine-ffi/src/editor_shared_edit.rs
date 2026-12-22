//! Edits in a shared document that no gesture opened.

use op_collab_host::BackgroundEdit;

use crate::lifecycle::Session;

impl Session {
    /// Run `write`, which no gesture opened, as one shared edit. Inside a
    /// gesture it joins that gesture's edit.
    pub(crate) fn with_shared_edit<T>(&mut self, write: impl FnOnce(&mut Self) -> T) -> T {
        let edit = match (self.editor_collab.as_mut(), self.editor.as_mut()) {
            (Some(collab), Some(host)) => collab.runtime.open_background_edit(host),
            _ => BackgroundEdit::NotShared,
        };
        let result = write(self);
        if let (Some(collab), Some(host)) = (self.editor_collab.as_mut(), self.editor.as_mut()) {
            collab.runtime.close_background_edit(edit, host);
        }
        result
    }
}
