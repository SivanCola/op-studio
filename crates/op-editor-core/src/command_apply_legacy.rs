//! Standalone compatibility wrapper for command application.

use crate::id_allocator::{IdAllocError, IdAllocator};
use crate::{EditorCommand, EditorState};

impl EditorState {
    /// Apply one command with the historical sequential document id policy.
    ///
    /// Returns `false` on validation or id exhaustion. Collaboration hosts
    /// must call [`Self::apply_with_allocator`] with their session allocator.
    pub fn apply(&mut self, command: EditorCommand) -> bool {
        self.last_apply_pushed_history = false;
        let Ok(mut allocator) = self.document_ids(1) else {
            return false;
        };
        self.apply_with_allocator(command, &mut allocator)
            .unwrap_or(false)
    }

    /// Apply a command using the caller's document-wide id policy, recording
    /// whether THIS apply pushed a new entry onto `history.past`.
    ///
    /// Collaboration hosts pass their session-owned namespaced allocator.
    pub fn apply_with_allocator(
        &mut self,
        cmd: EditorCommand,
        allocator: &mut dyn IdAllocator,
    ) -> Result<bool, IdAllocError> {
        self.last_apply_pushed_history = false;
        let push_before = self.history_push_count;
        let result = self.apply_with_allocator_inner(cmd, allocator);
        self.last_apply_pushed_history =
            matches!(result, Ok(true)) && self.history_push_count > push_before;
        result
    }

    /// Whether the most recent command apply pushed a new undo entry.
    pub fn last_apply_pushed_history(&self) -> bool {
        self.last_apply_pushed_history
    }
}
