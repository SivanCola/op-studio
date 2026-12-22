//! The daemon's writes on an assistant's or MCP client's behalf.
//!
//! In a shared document each is captured like a browser's own push, so the
//! session orders and merges it.

use std::ops::{Deref, DerefMut};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use op_collab_host::BackgroundEdit;

use super::WebCanvasState;

/// How long a write waits for a shared document that is busy.
const BUSY_TIMEOUT: Duration = Duration::from_secs(15);
const BUSY_RETRY: Duration = Duration::from_millis(20);

/// The locked editor, open for one write.
pub(crate) struct BackgroundWrite<'a> {
    state: MutexGuard<'a, WebCanvasState>,
    edit: BackgroundEdit,
}

impl<'a> BackgroundWrite<'a> {
    /// `None` when the shared document stayed busy.
    pub(crate) fn begin(state: &'a Mutex<WebCanvasState>) -> Option<Self> {
        let deadline = Instant::now() + BUSY_TIMEOUT;
        loop {
            let mut guard = state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let (runtime, mut host) = guard.collab_runtime_and_host();
            let edit = runtime.open_background_edit(&mut host);
            if edit != BackgroundEdit::Busy {
                return Some(Self { state: guard, edit });
            }
            drop(guard);
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(BUSY_RETRY);
        }
    }

    /// Hand the change to the session. `false` when it was not accepted and
    /// the document went back.
    pub(crate) fn finish(&mut self) -> bool {
        let edit = std::mem::replace(&mut self.edit, BackgroundEdit::NotShared);
        let (runtime, mut host) = self.state.collab_runtime_and_host();
        runtime.close_background_edit(edit, &mut host)
    }
}

/// An edit left open would block every later one.
impl Drop for BackgroundWrite<'_> {
    fn drop(&mut self) {
        self.finish();
    }
}

impl Deref for BackgroundWrite<'_> {
    type Target = WebCanvasState;

    fn deref(&self) -> &WebCanvasState {
        &self.state
    }
}

impl DerefMut for BackgroundWrite<'_> {
    fn deref_mut(&mut self) -> &mut WebCanvasState {
        &mut self.state
    }
}
