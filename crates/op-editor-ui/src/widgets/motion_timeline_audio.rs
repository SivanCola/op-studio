//! Recordings on the motion timeline: the lane's menu button and trim
//! grip, and the menu that edits one recording.

use crate::widgets::motion_timeline_menu::{
    delete_row, sound_rows, trigger_rows, LaneMenu, LaneMenuRow,
};
use crate::Rect;
use op_editor_core::audio_edit::AudioEdit;
use op_editor_core::audio_tracks::AudioTrack;
use op_editor_core::editor_ui_state::MotionTimelineDrag;
use op_editor_core::motion_timeline_drag::dragged;
use op_editor_core::page_navigation::Panel;
use op_editor_core::{CollabDocumentMutation, CollabNodeField, EditorState, Locale};

/// The menu button at the end of a recording's label.
pub const MENU_BUTTON_W: f32 = 22.0;
/// The grip at the start of a recording's strip.
const TRIM_HANDLE_W: f32 = 8.0;

#[derive(Debug, Clone, PartialEq)]
pub enum AudioMenuAction {
    Rename,
    Edit(AudioEdit),
}

pub type AudioMenu = LaneMenu<AudioMenuAction>;

/// The open menu of one recording.
pub(crate) fn menu(state: &EditorState, manual_ids: &[String]) -> Option<AudioMenu> {
    let (node_id, item_id) = state.editor_ui.motion_timeline.audio_menu.clone()?;
    let track = state.audio_track(&node_id, &item_id)?;
    let locale = state.editor_ui.effective_locale();
    Some(LaneMenu {
        rows: rows(track, manual_ids, locale),
        node_id,
        item_id,
    })
}

fn rows(
    track: &AudioTrack,
    manual_ids: &[String],
    locale: Locale,
) -> Vec<LaneMenuRow<AudioMenuAction>> {
    let edit = AudioMenuAction::Edit;
    let mut rows = vec![LaneMenuRow::new(
        op_i18n::translate(locale, "common.rename"),
        AudioMenuAction::Rename,
    )];
    rows.extend(sound_rows(
        track.muted,
        track.volume,
        locale,
        edit(AudioEdit::ToggleMuted),
        |percent| edit(AudioEdit::Volume(percent)),
    ));
    rows.extend(trigger_rows(
        (track.trigger, track.clip_id.as_deref()),
        manual_ids,
        locale,
        |trigger, clip_id| edit(AudioEdit::Trigger(trigger, clip_id)),
    ));
    rows.push(delete_row(locale, edit(AudioEdit::Remove)));
    rows
}

/// The grip that trims a recording's beginning, when its strip has room
/// for one beside the part that moves it.
pub(crate) fn trim_handle(strip: Rect) -> Option<Rect> {
    (strip.size.x >= TRIM_HANDLE_W * 2.5)
        .then(|| Rect::xywh(strip.origin.x, strip.origin.y, TRIM_HANDLE_W, strip.size.y))
}

/// Where a drag in flight would leave a recording.
pub(crate) fn previewed(
    track: &AudioTrack,
    owner: &str,
    drag: Option<&MotionTimelineDrag>,
) -> AudioTrack {
    match drag {
        Some(MotionTimelineDrag::Audio {
            node_id,
            track_id,
            trim,
            start_ms,
        }) if node_id == owner && *track_id == track.id => dragged(track, *trim, *start_ms),
        _ => track.clone(),
    }
}

/// Run the pressed row of the open menu.
pub(crate) fn activate(
    state: &mut EditorState,
    menu: &AudioMenu,
    row: usize,
    viewport_h: f32,
    now_ms: u64,
) {
    let Some(row) = menu.rows.get(row) else {
        return;
    };
    let mutation = CollabDocumentMutation::NodeProperty(CollabNodeField::AudioTracks);
    if !state.allows_document_edit(mutation, now_ms) {
        return;
    }
    match row.action.clone() {
        AudioMenuAction::Rename => crate::widgets::page_organizer::open_dialog(
            state,
            Panel::RenameAudio(menu.node_id.clone(), menu.item_id.clone()),
            [0.0, viewport_h],
        ),
        AudioMenuAction::Edit(edit) => {
            state.edit_audio_track(&menu.node_id, &menu.item_id, edit);
        }
    }
}

#[cfg(test)]
#[path = "motion_timeline_audio_tests.rs"]
mod tests;
