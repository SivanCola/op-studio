//! Combining two edits of one 3D scene.
//!
//! A scene is a single text field to this crate, so the rules for merging it
//! are supplied by the editor. Without them the field behaves like any other:
//! two different values are a conflict.

use serde_json::Value;

use crate::{FieldValue, NodeFieldChange, SupportedNodeField};

/// Combines the scene edits `before -> desired` and `before -> current`.
/// The last argument asks for `desired` to win where the two overlap;
/// otherwise an overlap yields `None`.
pub type SceneMerge = fn(&str, &str, &str, bool) -> Option<String>;

/// The value a stale `change` should write over `current`, or `None` when the
/// two edits conflict.
pub(crate) fn rebased_value(
    change: &NodeFieldChange,
    current: &FieldValue,
    merge: Option<SceneMerge>,
) -> Option<FieldValue> {
    if *current == change.before || *current == change.desired {
        return Some(change.desired.clone());
    }
    merge_change(change, current, merge, false)
}

/// Only the scene edits in which `change` differs from its `before`.
pub(crate) fn merge_change(
    change: &NodeFieldChange,
    current: &FieldValue,
    merge: Option<SceneMerge>,
    insist: bool,
) -> Option<FieldValue> {
    if change.field != SupportedNodeField::Model3d {
        return None;
    }
    let text = |value: &FieldValue| match value {
        FieldValue::Value(Value::String(text)) => Some(text.clone()),
        _ => None,
    };
    let (before, desired) = (text(&change.before)?, text(&change.desired)?);
    let merged = merge?(&before, &desired, &text(current)?, insist)?;
    Some(FieldValue::Value(Value::String(merged)))
}
