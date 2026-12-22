//! Combining two edits of one structured field, such as a 3D scene or a list
//! of animations.
//!
//! Every field is a single value to this crate, so the rules for merging one
//! are supplied by the editor. A field without rules behaves like any other:
//! two different values are a conflict.

use serde_json::Value;

use crate::{FieldValue, NodeFieldChange};

/// Combines the edits `before -> desired` and `before -> current` of the
/// field with the given file-format name; `None` stands for an absent field.
/// The last argument says which side wins where the two overlap: `desired`
/// when true. The outer `None` means they cannot be combined.
pub type FieldMerge =
    fn(&str, Option<&Value>, Option<&Value>, Option<&Value>, bool) -> Option<Option<Value>>;

/// The value a stale `change` should write over `current`, or `None` when the
/// two edits conflict. The stale edit is committed last, so it wins where a
/// mergeable field was changed twice.
pub(crate) fn rebased_value(
    change: &NodeFieldChange,
    current: &FieldValue,
    merge: Option<FieldMerge>,
) -> Option<FieldValue> {
    if *current == change.before || *current == change.desired {
        return Some(change.desired.clone());
    }
    merge_change(change, current, merge, true)
}

/// `current` with only what `change` itself changed.
pub(crate) fn merge_change(
    change: &NodeFieldChange,
    current: &FieldValue,
    merge: Option<FieldMerge>,
    prefer_desired: bool,
) -> Option<FieldValue> {
    let merged = merge?(
        change.field.wire_name(),
        value(&change.before),
        value(&change.desired),
        value(current),
        prefer_desired,
    )?;
    Some(merged.map_or(FieldValue::Missing, FieldValue::Value))
}

fn value(value: &FieldValue) -> Option<&Value> {
    match value {
        FieldValue::Missing => None,
        FieldValue::Value(value) => Some(value),
    }
}
