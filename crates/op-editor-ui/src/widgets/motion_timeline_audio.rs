//! Recordings on the motion timeline: the lane's menu button and trim
//! grip, and the menu that edits one recording. The menu rises over the
//! canvas like the screen dropdown.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::motion_timeline_layout::{MENU_ROW_H, STRIP_H};
use crate::widgets::{text_metrics, PaintCx};
use crate::{Point2D, Rect, TextLayout};
use jian_ops_schema::motion::MotionTrigger;
use op_editor_core::audio_edit::AudioEdit;
use op_editor_core::audio_tracks::AudioTrack;
use op_editor_core::editor_ui_state::MotionTimelineDrag;
use op_editor_core::motion_timeline_drag::dragged;
use op_editor_core::page_navigation::Panel;
use op_editor_core::{CollabDocumentMutation, CollabNodeField, EditorState, Locale};

const MENU_W: f32 = 200.0;
const MENU_PAD: f32 = 4.0;
/// The menu button at the end of a recording's label.
pub const MENU_BUTTON_W: f32 = 22.0;
/// The grip at the start of a recording's strip.
const TRIM_HANDLE_W: f32 = 8.0;
/// Volumes the menu offers, in percent.
const VOLUMES: [u8; 5] = [25, 50, 75, 100, 150];

#[derive(Debug, Clone, PartialEq)]
pub enum AudioMenuAction {
    Rename,
    Edit(AudioEdit),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AudioMenuRow {
    pub label: String,
    pub checked: bool,
    pub action: AudioMenuAction,
}

/// The open menu of one recording.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioMenu {
    pub node_id: String,
    pub track_id: String,
    pub rows: Vec<AudioMenuRow>,
}

impl AudioMenu {
    pub(crate) fn for_editor(state: &EditorState, manual_ids: &[String]) -> Option<Self> {
        let (node_id, track_id) = state.editor_ui.motion_timeline.audio_menu.clone()?;
        let track = state.audio_track(&node_id, &track_id)?;
        let locale = state.editor_ui.effective_locale();
        Some(Self {
            rows: rows(track, manual_ids, locale),
            node_id,
            track_id,
        })
    }

    /// The menu's frame, its bottom at `bottom`, and one rect per row.
    pub(crate) fn layout(&self, x: f32, bottom: f32) -> (Rect, Vec<Rect>) {
        let height = self.rows.len() as f32 * MENU_ROW_H + MENU_PAD * 2.0;
        let frame = Rect::xywh(x, (bottom - height).max(MENU_PAD), MENU_W, height);
        let rows = (0..self.rows.len())
            .map(|index| {
                Rect::xywh(
                    x + MENU_PAD,
                    frame.origin.y + MENU_PAD + index as f32 * MENU_ROW_H,
                    MENU_W - MENU_PAD * 2.0,
                    MENU_ROW_H,
                )
            })
            .collect();
        (frame, rows)
    }

    pub(crate) fn paint(&self, cx: &mut PaintCx<'_>, theme: &Theme, layout: &(Rect, Vec<Rect>)) {
        let (frame, rows) = layout;
        cx.backend.fill_round_rect(*frame, 8.0, theme.popover);
        cx.backend.stroke_round_rect(*frame, 8.0, theme.border, 1.0);
        for (row, rect) in self.rows.iter().zip(rows) {
            let color = if row.action == AudioMenuAction::Edit(AudioEdit::Remove) {
                theme.destructive
            } else {
                theme.popover_foreground
            };
            if row.checked {
                draw_icon(
                    cx.backend,
                    Icon::Check,
                    Point2D::new(rect.origin.x + 6.0, rect.origin.y + 7.0),
                    12.0,
                    color,
                    1.4,
                );
            }
            let label = text_metrics::fit_chrome(cx.backend, &row.label, rect.size.x - 34.0, 12.0);
            let text = TextLayout::single_run(
                &label,
                "system-ui",
                12.0,
                color.to_jian(),
                Point2D::new(0.0, 0.0),
            );
            cx.backend.draw_text(
                &text,
                Point2D::new(
                    rect.origin.x + 26.0,
                    jian_widgets::centered_text_baseline_y(*rect, 12.0),
                ),
            );
        }
    }
}

fn rows(track: &AudioTrack, manual_ids: &[String], locale: Locale) -> Vec<AudioMenuRow> {
    let tr = |key| op_i18n::translate(locale, key);
    let row = |label: String, checked, action| AudioMenuRow {
        label,
        checked,
        action,
    };
    let edit = AudioMenuAction::Edit;
    let mut rows = vec![
        row(tr("common.rename").into(), false, AudioMenuAction::Rename),
        row(
            tr("audio.mute").into(),
            track.muted,
            edit(AudioEdit::ToggleMuted),
        ),
    ];
    rows.extend(VOLUMES.map(|percent| {
        row(
            format!("{} {percent}%", tr("audio.volume")),
            (track.volume * 100.0).round() == f32::from(percent),
            edit(AudioEdit::Volume(percent)),
        )
    }));
    for (key, trigger) in [
        ("motion.trigger.mount", MotionTrigger::Mount),
        ("motion.trigger.inView", MotionTrigger::InView),
    ] {
        rows.push(row(
            format!("{}: {}", tr("audio.playsOn"), tr(key)),
            track.trigger == trigger,
            edit(AudioEdit::Trigger(trigger, None)),
        ));
    }
    rows.extend(manual_ids.iter().map(|id| {
        row(
            format!("{}: {id}", tr("audio.playsOn")),
            track.trigger == MotionTrigger::Manual && track.clip_id.as_ref() == Some(id),
            edit(AudioEdit::Trigger(MotionTrigger::Manual, Some(id.clone()))),
        )
    }));
    rows.push(row(
        tr("common.delete").into(),
        false,
        edit(AudioEdit::Remove),
    ));
    rows
}

/// The grip that trims a recording's beginning, when its strip has room
/// for one beside the part that moves it.
pub(crate) fn trim_handle(strip: Rect) -> Option<Rect> {
    (strip.size.x >= TRIM_HANDLE_W * 2.5)
        .then(|| Rect::xywh(strip.origin.x, strip.origin.y, TRIM_HANDLE_W, STRIP_H))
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
            Panel::RenameAudio(menu.node_id.clone(), menu.track_id.clone()),
            [0.0, viewport_h],
        ),
        AudioMenuAction::Edit(edit) => {
            state.edit_audio_track(&menu.node_id, &menu.track_id, edit);
        }
    }
}

#[cfg(test)]
#[path = "motion_timeline_audio_tests.rs"]
mod tests;
