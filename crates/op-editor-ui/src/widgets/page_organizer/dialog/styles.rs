//! The two dialogs that edit the design rather than its pages: replacing
//! a style everywhere it is used, and renaming a recording.

use super::*;
use op_editor_core::{
    audio_edit::AudioEdit, parse_style_value, style_value_text, CollabDocumentMutation,
    CollabNodeField, StylePropertyReplacement, StyleUse,
};

/// Whether `panel` edits the design. Those dialogs work in shared sessions
/// and survive changes others make meanwhile.
pub(super) fn edits_design(panel: &Panel) -> bool {
    matches!(panel, Panel::ReplaceStyles | Panel::RenameAudio(..))
}

fn property_key(property: &str) -> &'static str {
    match property {
        "fillColor" => "styles.fill",
        "textColor" => "styles.textColor",
        "strokeColor" => "styles.stroke",
        "fontFamily" => "styles.font",
        "fontSize" => "styles.fontSize",
        "fontWeight" => "styles.fontWeight",
        "strokeThickness" => "styles.strokeWidth",
        "cornerRadius" => "styles.radius",
        "gap" => "styles.gap",
        _ => "styles.padding",
    }
}

fn label(state: &EditorState, entry: &StyleUse) -> String {
    format!(
        "{}   {}   ×{}",
        tr(state, property_key(entry.property)),
        style_value_text(&entry.value),
        entry.count
    )
}

/// Indices of the styles the filter keeps.
pub(super) fn matching(state: &EditorState, dialog: &PageDialog) -> Vec<usize> {
    let query = dialog.filter.text().trim().to_lowercase();
    (0..dialog.styles.len())
        .filter(|at| {
            query.is_empty()
                || label(state, &dialog.styles[*at])
                    .to_lowercase()
                    .contains(&query)
        })
        .collect()
}

pub(super) fn item(state: &EditorState, dialog: &PageDialog, index: usize) -> Item {
    Item {
        label: dialog
            .styles
            .get(index)
            .map(|entry| label(state, entry))
            .unwrap_or_default(),
        action: Action::Style(index),
    }
}

/// The colour a row shows a swatch of.
pub(super) fn swatch(dialog: &PageDialog, index: usize) -> Option<crate::Color> {
    let entry = dialog.styles.get(index)?;
    entry
        .property
        .ends_with("Color")
        .then(|| style_value_text(&entry.value))
        .and_then(|hex| crate::widgets::property_panel_snapshot::color_from_hex(&hex))
}

/// Pick the style to replace; its value becomes the draft to edit.
pub(super) fn pick(dialog: &mut PageDialog, index: usize) {
    let Some(entry) = dialog.styles.get(index) else {
        return;
    };
    let mut input = TextInputState::with_text(style_value_text(&entry.value));
    input.select_all();
    dialog.checked = [index].into();
    dialog.input = input;
    dialog.filtering = false;
    dialog.keyboard_rows = false;
    dialog.confirm = false;
}

/// The replacement the dialog describes, once it is complete.
fn replacement(dialog: &PageDialog) -> Option<StylePropertyReplacement> {
    let entry = dialog.styles.get(*dialog.checked.iter().next()?)?;
    let to = parse_style_value(entry.property, dialog.input.text())?;
    (to != entry.value).then(|| StylePropertyReplacement {
        property: entry.property.to_owned(),
        from: entry.value.clone(),
        to,
    })
}

pub(super) fn valid(dialog: &PageDialog) -> bool {
    match dialog.panel {
        Panel::ReplaceStyles => replacement(dialog).is_some(),
        _ => !dialog.input.text().trim().is_empty(),
    }
}

/// The line above the buttons, and whether it reports a problem.
pub(super) fn hint(state: &EditorState, dialog: &PageDialog) -> (String, bool) {
    let Some(entry) = dialog
        .checked
        .iter()
        .next()
        .and_then(|at| dialog.styles.get(*at))
    else {
        return (tr(state, "styles.pick").to_owned(), false);
    };
    if parse_style_value(entry.property, dialog.input.text()).is_none() {
        return (tr(state, "styles.invalid").to_owned(), true);
    }
    let count = tr(state, "styles.count").replace("{{count}}", &entry.count.to_string());
    (count, false)
}

pub(super) fn submit(host: &mut impl EditorHostSurface, dialog: PageDialog) {
    let now_ms = host.host_now_ms();
    if apply(host.host_editor_state_mut(), &dialog, now_ms) {
        host.host_invalidate_scene_cache();
        host.host_refresh_layout_scene();
    }
}

fn apply(state: &mut EditorState, dialog: &PageDialog, now_ms: u64) -> bool {
    match &dialog.panel {
        Panel::RenameAudio(node_id, track_id) => {
            state.allows_document_edit(
                CollabDocumentMutation::NodeProperty(CollabNodeField::AudioTracks),
                now_ms,
            ) && state.edit_audio_track(
                node_id,
                track_id,
                AudioEdit::Rename(dialog.input.text().to_owned()),
            )
        }
        _ => {
            state.allows_document_edit(CollabDocumentMutation::NodePropertyBatch, now_ms)
                && replacement(dialog).is_some_and(|change| state.replace_styles(vec![change]))
        }
    }
}

#[cfg(test)]
#[path = "styles_tests.rs"]
mod tests;
