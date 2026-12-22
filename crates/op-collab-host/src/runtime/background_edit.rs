//! Edits that no pointer or key press opened: an assistant's tool calls,
//! finished downloads, pasted content that took a moment to decode.
//!
//! They go through the same capture as a person's gesture, so the session
//! orders, merges and undoes them alike. A write outside a capture would be
//! invisible to the session and split the document from everyone else's.

use std::cell::RefCell;
use std::sync::mpsc::SyncSender;

use op_editor_core::{CollabUiRole, EditorState};

use super::actor::EditorActor;
use super::local_edit::LocalEditOutcome;
use super::CollabRuntime;
use crate::host::CollabHost;

/// Whether background work may write to the document right now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use = "an open edit has to be closed"]
pub enum BackgroundEdit {
    /// The document is not shared; write freely.
    NotShared,
    /// Captured; close it to send the change.
    Open,
    /// This member may only watch. Reading is fine, writes are refused by the
    /// session policy.
    ReadOnly,
    /// Someone's gesture or an unconfirmed edit holds the document. Try again
    /// on a later pass.
    Busy,
}

type Reply = Box<dyn FnOnce(bool, &mut EditorState)>;

thread_local! {
    /// Answers waiting for the open edit's verdict. `None`: nothing is open.
    static WAITING: RefCell<Option<Vec<Reply>>> = const { RefCell::new(None) };
}

/// Run `reply` once it is known whether the change just made stays: at once
/// normally, or when the open background edit is closed. It gets `false` when
/// the session did not accept the change and the document went back.
pub fn when_settled(state: &mut EditorState, reply: impl FnOnce(bool, &mut EditorState) + 'static) {
    let open = WAITING.with_borrow(Option::is_some);
    if open {
        WAITING.with_borrow_mut(|waiting| waiting.get_or_insert_default().push(Box::new(reply)));
    } else {
        reply(true, state);
    }
}

/// Answer a waiting worker once it is known whether its change stays.
pub fn reply_when_settled<T: 'static>(
    state: &mut EditorState,
    ack: SyncSender<T>,
    kept: T,
    lost: fn() -> T,
) {
    when_settled(state, move |stays, _| {
        let _ = ack.send(if stays { kept } else { lost() });
    });
}

/// An editor whose document background work can change, shared or not.
pub trait BackgroundEditor {
    fn state(&mut self) -> &mut EditorState;

    fn open(&mut self) -> BackgroundEdit {
        BackgroundEdit::NotShared
    }

    /// Whether the change stays; see [`CollabRuntime::close_background_edit`].
    fn close(&mut self, _edit: BackgroundEdit) -> bool {
        true
    }
}

/// An editor on its own, never shared.
impl BackgroundEditor for EditorState {
    fn state(&mut self) -> &mut EditorState {
        self
    }
}

/// A host's editor together with the session that may share it.
pub struct SharedEditor<'a, H> {
    pub runtime: &'a mut CollabRuntime,
    pub host: &'a mut H,
}

impl<H: CollabHost> BackgroundEditor for SharedEditor<'_, H> {
    fn state(&mut self) -> &mut EditorState {
        self.host.editor_state_mut()
    }

    fn open(&mut self) -> BackgroundEdit {
        self.runtime.open_background_edit(self.host)
    }

    fn close(&mut self, edit: BackgroundEdit) -> bool {
        self.runtime.close_background_edit(edit, self.host)
    }
}

impl CollabRuntime {
    pub fn open_background_edit(&mut self, host: &mut impl CollabHost) -> BackgroundEdit {
        let allowed = match self.actor.as_ref() {
            None => return BackgroundEdit::NotShared,
            Some(EditorActor::Owner(owner)) => !owner.session.core().install_pending(),
            Some(EditorActor::Guest(guest)) => guest.session.core().document_mutation_allowed(),
        };
        let role = host.editor_state().editor_ui.collab.authenticated_session();
        if role.is_some_and(|session| session.role == CollabUiRole::Viewer) {
            return BackgroundEdit::ReadOnly;
        }
        if !allowed || self.transaction_active || !self.begin_local_edit(host) {
            return BackgroundEdit::Busy;
        }
        WAITING.set(Some(Vec::new()));
        BackgroundEdit::Open
    }

    /// Send what was written since the edit opened. `false` when the session
    /// refused it and the document went back.
    pub fn close_background_edit(
        &mut self,
        edit: BackgroundEdit,
        host: &mut impl CollabHost,
    ) -> bool {
        if edit != BackgroundEdit::Open {
            return true;
        }
        let kept = match self.finish_local_edit(host) {
            LocalEditOutcome::Committed | LocalEditOutcome::NoChange => true,
            LocalEditOutcome::Rejected => false,
            LocalEditOutcome::Failed {
                document_rolled_back,
            } => !document_rolled_back,
        };
        for reply in WAITING.take().unwrap_or_default() {
            reply(kept, host.editor_state_mut());
        }
        kept
    }
}
