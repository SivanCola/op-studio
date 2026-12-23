//! How the author of a comment is shown: a name and a round face.
//!
//! A message stores only a display name, so a member of the current session
//! is recognised by it and gets their session colour and picture. Anyone else
//! gets their initials on a colour derived from the name, which is therefore
//! the same on every machine.

use op_editor_core::account_state::AccountState;
use op_editor_core::comments::{CommentAuthor, CommentAuthorKind};
use op_editor_core::{CollabParticipantUi, CollabUiRole, EditorState};
use op_i18n::{translate, Locale};

use crate::theme::Theme;
use crate::widgets::collab_avatar_paint::paint_collab_avatar;
use crate::widgets::collab_ui::CollabAvatarModel;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::PaintCx;
use crate::{Point2D, Rect};

/// Readable under white initials; the session roster uses the same set.
const COLORS: [u32; 8] = [
    0x4f46e5ff, 0x0891b2ff, 0x059669ff, 0xca8a04ff, 0xea580cff, 0xdc2626ff, 0xdb2777ff, 0x7c3aedff,
];

pub(super) enum CommentFace {
    Person(CollabAvatarModel),
    Agent,
    /// Nobody was signed in when the message was written.
    Unnamed,
}

pub(super) fn face(state: &EditorState, author: &CommentAuthor) -> CommentFace {
    let name = author.name.trim();
    match author.kind {
        CommentAuthorKind::Agent => CommentFace::Agent,
        CommentAuthorKind::User if name.is_empty() => CommentFace::Unnamed,
        CommentAuthorKind::User => {
            let members = state.editor_ui.collab.participants();
            if let Some(member) = members.iter().find(|m| m.display_name == name) {
                return CommentFace::Person(member.into());
            }
            let is_self = matches!(
                &state.editor_ui.account,
                AccountState::SignedIn { display_name, .. } if display_name == name
            );
            let role = CollabUiRole::Editor;
            CommentFace::Person(
                (&CollabParticipantUi::new("", name, color(name), role, is_self)).into(),
            )
        }
    }
}

fn color(name: &str) -> u32 {
    let hash = (name.bytes()).fold(0_u32, |hash, byte| {
        hash.wrapping_mul(16_777_619) ^ u32::from(byte)
    });
    COLORS[hash as usize % COLORS.len()]
}

/// The name above a message. "You" only fits a nameless message on the
/// machine that wrote it, so a guest sees a neutral word instead.
pub(super) fn label(state: &EditorState, locale: Locale, author: &CommentAuthor) -> String {
    let name = author.name.trim();
    if !name.is_empty() {
        return name.to_owned();
    }
    let guest = (state.editor_ui.collab.authenticated_session())
        .is_some_and(|session| session.role != CollabUiRole::Owner);
    let key = match author.kind {
        CommentAuthorKind::Agent => "comments.agent",
        CommentAuthorKind::User if guest => "comments.unnamed",
        CommentAuthorKind::User => "comments.you",
    };
    translate(locale, key).to_owned()
}

pub(super) fn paint_face(cx: &mut PaintCx<'_>, theme: &Theme, face: &CommentFace, rect: Rect) {
    let icon = match face {
        CommentFace::Person(person) => {
            let size = rect.size.x * 0.42;
            let baseline = jian_widgets::centered_text_baseline_y(rect, size);
            paint_collab_avatar(cx, person, rect, size, baseline);
            return;
        }
        CommentFace::Agent => {
            cx.backend.fill_oval(rect, theme.primary);
            (Icon::Sparkles, theme.primary_foreground)
        }
        CommentFace::Unnamed => {
            cx.backend.fill_oval(rect, theme.muted);
            (Icon::User, theme.muted_foreground)
        }
    };
    let glyph = rect.size.x * 0.58;
    let inset = (rect.size.x - glyph) / 2.0;
    let at = Point2D::new(rect.origin.x + inset, rect.origin.y + inset);
    draw_icon(cx.backend, icon.0, at, glyph, icon.1, 1.6);
}

#[cfg(test)]
#[path = "comment_author_tests.rs"]
mod tests;
