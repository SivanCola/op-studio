//! Reading and replacing one target's fields, whether it is a layer or the
//! document itself.
//!
//! A change to the document carries [`DOCUMENT_ID`] where others name a layer,
//! so undo, rebase and reapply treat both alike.

use jian_ops_schema::PenDocument;
use serde::{de::DeserializeOwned, de::Error as _};
use serde_json::Value;

use crate::{
    apply_txn, canonical_node_hash,
    diff_fields::{current_field_value, field_value, replacement_with_changes},
    diff_index::TreeIndex,
    ApplyContext, CanonicalHashError, CollabApplyError, CollabOp, CollabTxn, DiffError,
    DocumentFieldChange, FieldValue, NodeFieldChange, PageRef, SupportedNodeField,
};

/// No layer has an empty id.
pub(crate) const DOCUMENT_ID: &str = "";

/// The canvas review threads; see [`crate::SessionId::accepts_comments`].
pub(crate) const COMMENTS: &str = "comments";

/// The document settings everyone may change during a session.
pub(crate) const DOCUMENT_FIELDS: &[&str] = &[
    "motion",
    "variables",
    "themes",
    "state",
    "designMd",
    COMMENTS,
];

/// The changed settings between two documents.
pub(crate) fn document_changes(
    before: &PenDocument,
    after: &PenDocument,
) -> Result<Vec<NodeFieldChange>, DiffError> {
    let mut changes = Vec::new();
    for field in DOCUMENT_FIELDS {
        let (old, new) = (read(before, field)?, read(after, field)?);
        if old != new {
            changes.push(NodeFieldChange {
                page: PageRef::DocumentRoot,
                node_id: DOCUMENT_ID.to_owned(),
                field: SupportedNodeField::Document(field),
                before: field_value(old.as_ref()),
                desired: field_value(new.as_ref()),
            });
        }
    }
    Ok(changes)
}

fn read(document: &PenDocument, field: &str) -> Result<Option<Value>, serde_json::Error> {
    match field {
        "motion" => document.motion.map(serde_json::to_value).transpose(),
        "variables" => (document.variables.as_ref())
            .map(serde_json::to_value)
            .transpose(),
        "themes" => (document.themes.as_ref())
            .map(serde_json::to_value)
            .transpose(),
        "state" => (document.state.as_ref())
            .map(serde_json::to_value)
            .transpose(),
        "designMd" => (document.design_md.as_ref())
            .map(serde_json::to_value)
            .transpose(),
        COMMENTS => (document.comments.as_ref())
            .map(serde_json::to_value)
            .transpose(),
        _ => Ok(None),
    }
}

fn write(
    document: &mut PenDocument,
    field: &str,
    value: Option<Value>,
) -> Result<(), serde_json::Error> {
    fn typed<T: DeserializeOwned>(value: Option<Value>) -> Result<Option<T>, serde_json::Error> {
        value.map(serde_json::from_value).transpose()
    }
    match field {
        "motion" => document.motion = typed(value)?,
        "variables" => document.variables = typed(value)?,
        "themes" => document.themes = typed(value)?,
        "state" => document.state = typed(value)?,
        "designMd" => document.design_md = typed(value)?,
        COMMENTS => document.comments = typed(value)?,
        other => {
            return Err(serde_json::Error::custom(format!(
                "unknown setting `{other}`"
            )))
        }
    }
    Ok(())
}

/// Write `changes` when every setting still holds what its author saw.
pub(crate) fn apply(
    document: &mut PenDocument,
    changes: &[DocumentFieldChange],
) -> Result<(), CollabApplyError> {
    for change in changes {
        let mismatch = |_| CollabApplyError::DocumentFieldMismatch;
        if read(document, &change.field).map_err(mismatch)? != change.expected {
            return Err(CollabApplyError::DocumentFieldMismatch);
        }
        write(document, &change.field, change.value.clone()).map_err(mismatch)?;
    }
    Ok(())
}

/// Where the target of `change` is now and what the field holds, or `None`
/// when the layer is gone.
pub(crate) fn current_target(
    document: &PenDocument,
    index: &TreeIndex<'_>,
    change: &NodeFieldChange,
) -> Result<Option<(PageRef, FieldValue)>, DiffError> {
    if change.node_id == DOCUMENT_ID {
        let value = read(document, change.field.wire_name())?;
        return Ok(Some((PageRef::DocumentRoot, field_value(value.as_ref()))));
    }
    index
        .entry(&change.node_id)
        .map(|entry| {
            Ok((
                entry.page.clone(),
                current_field_value(entry.node, change.field)?,
            ))
        })
        .transpose()
}

#[derive(Debug)]
pub(crate) enum ReplaceError {
    Missing,
    Diff(DiffError),
    Hash(CanonicalHashError),
    Apply(CollabApplyError),
}

/// The operation that writes `changes`, all of one target, to `document`.
pub(crate) fn replace_operation(
    document: &PenDocument,
    node_id: &str,
    changes: &[NodeFieldChange],
) -> Result<CollabOp, ReplaceError> {
    if node_id == DOCUMENT_ID {
        let changes = (changes.iter())
            .map(|change| {
                let field = change.field.wire_name();
                Ok(DocumentFieldChange {
                    field: field.to_owned(),
                    expected: read(document, field)?,
                    value: match &change.desired {
                        FieldValue::Value(value) => Some(value.clone()),
                        FieldValue::Missing => None,
                    },
                })
            })
            .collect::<Result<_, serde_json::Error>>()
            .map_err(|error| ReplaceError::Diff(error.into()))?;
        return Ok(CollabOp::SetDocument { changes });
    }
    let index = TreeIndex::build(document).map_err(ReplaceError::Diff)?;
    let entry = index.entry(node_id).ok_or(ReplaceError::Missing)?;
    Ok(CollabOp::ReplaceExact {
        page: entry.page.clone(),
        node_id: node_id.to_owned(),
        expected_hash: canonical_node_hash(entry.node).map_err(ReplaceError::Hash)?,
        node: replacement_with_changes(entry.node, changes).map_err(ReplaceError::Diff)?,
    })
}

/// `document` with `changes`, all of one target, written to it.
pub(crate) fn replace_fields(
    document: &PenDocument,
    node_id: &str,
    changes: &[NodeFieldChange],
    context: &ApplyContext,
) -> Result<(PenDocument, CollabOp), ReplaceError> {
    let operation = replace_operation(document, node_id, changes)?;
    let txn = CollabTxn::new(vec![operation.clone()]);
    let next = apply_txn(document, &txn, context).map_err(ReplaceError::Apply)?;
    Ok((next, operation))
}
