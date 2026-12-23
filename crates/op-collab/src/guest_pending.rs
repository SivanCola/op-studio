use std::{collections::BTreeMap, sync::Arc};

use jian_ops_schema::PenDocument;

use crate::{
    apply_txn, apply_txn_tracked,
    diff_index::TreeIndex,
    diff_supported,
    document_field::{current_target, replace_fields, ReplaceError},
    field_merge::{rebased_value, FieldMerge},
    guest::GuestSessionCore,
    ApplyContext, CollabMessage, CollabTxn, DiffContext, DiffError, EditChanges,
    GuestConnectionState, GuestEffect, GuestError, NodeFieldChange, PendingCancelReason,
    PendingEdit, PendingEditStatus, Role, Submit,
};

pub(crate) enum PendingRebase {
    Rebased {
        desired: PenDocument,
        txn: CollabTxn,
        changes: EditChanges,
    },
    AlreadySatisfied {
        desired: PenDocument,
    },
    Conflict(PendingCancelReason),
}

/// What a stale edit may do when it is replayed over newer history.
pub(crate) struct RebasePolicy {
    pub namespace: crate::PeerNamespace,
    pub role: Role,
    pub session_id: crate::SessionId,
    pub merge: Option<FieldMerge>,
}

pub(crate) struct CarriedPending {
    pub displayed: Arc<PenDocument>,
    pub pending: Option<PendingEdit>,
    pub cancel: Option<crate::CancelledPendingEdit>,
    /// True when the new confirmed document already contains the edit's
    /// result (`AlreadySatisfied`) rather than an optimistic rebase.
    pub already_satisfied: bool,
}

impl GuestSessionCore {
    pub(crate) fn rebase_policy(&self) -> RebasePolicy {
        RebasePolicy {
            namespace: self.namespace.clone(),
            role: self.role,
            session_id: self.session_id.clone(),
            merge: self.field_merge,
        }
    }

    /// Build a selective-undo request in its own idempotency counter domain.
    pub fn request_undo(
        &mut self,
        target_client_op_id: crate::ClientOpId,
    ) -> Result<GuestEffect, GuestError> {
        match self.state {
            GuestConnectionState::Active => {}
            GuestConnectionState::AwaitingSnapshot => return Err(GuestError::AwaitingSnapshot),
            GuestConnectionState::Disconnected => return Err(GuestError::Disconnected),
            GuestConnectionState::Ended => return Err(GuestError::SessionEnded),
        }
        if self.role == Role::Viewer {
            return Err(GuestError::ViewerReadOnly);
        }
        if self.prepared.is_some() {
            return Err(GuestError::InstallPending);
        }
        if self.pending.is_some() {
            return Err(GuestError::PendingEditExists);
        }
        if self.pending_undo.is_some() || self.expected_compensation.is_some() {
            return Err(GuestError::UndoPending);
        }
        if target_client_op_id.peer_id != self.peer_id {
            return Err(GuestError::InvalidUndoTarget);
        }
        if !self
            .undo_index
            .iter()
            .any(|entry| entry.client_op_id == target_client_op_id)
        {
            return Err(GuestError::UnknownUndoTarget);
        }
        let counter = self
            .next_undo_counter
            .ok_or(GuestError::UndoCounterExhausted)?;
        self.next_undo_counter = counter.checked_add(1);
        let request = crate::UndoRequest {
            request_id: crate::UndoRequestId {
                peer_id: self.peer_id.clone(),
                local_counter: counter,
            },
            target_client_op_id,
        };
        self.pending_undo = Some(request.clone());
        Ok(GuestEffect::Send(CollabMessage::UndoRequest(request)))
    }

    /// Record one already-authored optimistic local document edit and return
    /// the Submit that the host should send to the owner.
    ///
    /// M1 permits only one pending document edit. Callers must use
    /// [`Self::next_id_counter`] for their collaboration id allocator before
    /// authoring `desired_after`.
    pub fn begin_local_edit(
        &mut self,
        desired_after: &PenDocument,
    ) -> Result<GuestEffect, GuestError> {
        match self.state {
            GuestConnectionState::Active => {}
            GuestConnectionState::AwaitingSnapshot => return Err(GuestError::AwaitingSnapshot),
            GuestConnectionState::Disconnected => return Err(GuestError::Disconnected),
            GuestConnectionState::Ended => return Err(GuestError::SessionEnded),
        }
        if self.role == Role::Viewer {
            return Err(GuestError::ViewerReadOnly);
        }
        if self.prepared.is_some() {
            return Err(GuestError::InstallPending);
        }
        if self.pending.is_some() {
            return Err(GuestError::PendingEditExists);
        }
        if self.pending_undo.is_some() || self.expected_compensation.is_some() {
            return Err(GuestError::UndoPending);
        }
        let confirmed = self
            .confirmed_document
            .as_ref()
            .ok_or(GuestError::NoConfirmedDocument)?;
        let confirmed_seq = self.confirmed_seq.ok_or(GuestError::NoConfirmedDocument)?;
        let counter = self
            .next_client_counter
            .ok_or(GuestError::ClientCounterExhausted)?;
        let id_counter_before = self.next_id_counter;
        let context = DiffContext::new(self.namespace.clone(), self.role, id_counter_before)
            .in_session(&self.session_id);
        let supported = diff_supported(confirmed, desired_after, &context)?;

        let mut apply_context = ApplyContext::for_peer_namespace_at(
            self.namespace.clone(),
            self.role,
            id_counter_before,
        );
        apply_context.limits = context.limits;
        let applied = apply_txn_tracked(confirmed, &supported.txn, &apply_context)?;
        let client_op_id = crate::ClientOpId {
            peer_id: self.peer_id.clone(),
            local_counter: counter,
        };
        let submit = Submit {
            client_op_id: client_op_id.clone(),
            base_seq: confirmed_seq,
            txn: supported.txn.clone(),
        };
        self.next_client_counter = counter.checked_add(1);
        self.next_id_counter = applied.next_id_counter;
        let desired = Arc::new(desired_after.clone());
        self.displayed_document = Some(desired.clone());
        self.pending = Some(PendingEdit {
            client_op_id,
            base_seq: confirmed_seq,
            before: confirmed.clone(),
            desired_after: desired,
            submitted_txn: supported.txn,
            changes: supported.changes,
            status: PendingEditStatus::Submitted,
            deferred_reject: None,
            accepted_seq: None,
            id_counter_before,
        });
        Ok(GuestEffect::Send(CollabMessage::Submit(submit)))
    }

    pub(crate) fn retry_stale_pending(
        &mut self,
        mut pending: PendingEdit,
    ) -> Result<Vec<GuestEffect>, GuestError> {
        let confirmed = self
            .confirmed_document
            .as_ref()
            .ok_or(GuestError::NoConfirmedDocument)?
            .clone();
        match rebase_pending(&pending, &confirmed, &self.rebase_policy())? {
            PendingRebase::Rebased {
                desired,
                txn,
                changes,
            } => {
                let counter = self
                    .next_client_counter
                    .ok_or(GuestError::ClientCounterExhausted)?;
                let client_op_id = crate::ClientOpId {
                    peer_id: self.peer_id.clone(),
                    local_counter: counter,
                };
                let base_seq = self.confirmed_seq.ok_or(GuestError::NoConfirmedDocument)?;
                self.next_client_counter = counter.checked_add(1);
                pending.client_op_id = client_op_id.clone();
                pending.base_seq = base_seq;
                pending.before = confirmed;
                pending.desired_after = Arc::new(desired);
                pending.submitted_txn = txn.clone();
                pending.changes = changes;
                pending.status = PendingEditStatus::Submitted;
                pending.deferred_reject = None;
                self.displayed_document = Some(pending.desired_after.clone());
                self.pending = Some(pending);
                Ok(vec![GuestEffect::Send(CollabMessage::Submit(Submit {
                    client_op_id,
                    base_seq,
                    txn,
                }))])
            }
            PendingRebase::AlreadySatisfied { .. } => self.stage_pending_rollback(
                pending.client_op_id,
                PendingCancelReason::AlreadySatisfied,
                pending.changes,
            ),
            PendingRebase::Conflict(reason) => {
                self.stage_pending_rollback(pending.client_op_id, reason, pending.changes)
            }
        }
    }

    pub(crate) fn stage_pending_rollback(
        &mut self,
        client_op_id: crate::ClientOpId,
        reason: PendingCancelReason,
        changes: EditChanges,
    ) -> Result<Vec<GuestEffect>, GuestError> {
        let confirmed = self
            .confirmed_document
            .as_ref()
            .ok_or(GuestError::NoConfirmedDocument)?
            .clone();
        let confirmed_seq = self.confirmed_seq.ok_or(GuestError::NoConfirmedDocument)?;
        let confirmed_hash = self.confirmed_hash.ok_or(GuestError::NoConfirmedDocument)?;
        let candidate = confirmed.as_ref().clone();
        let effect = self.stage_install(
            crate::GuestInstallReason::RejectRollback,
            candidate,
            crate::guest_types::GuestPostInstall {
                confirmed_document: confirmed.clone(),
                confirmed_seq,
                confirmed_hash,
                displayed_document: confirmed,
                pending: None,
                state: self.state,
                discard_buffer_through: None,
                pending_cancel: Some(crate::CancelledPendingEdit {
                    client_op_id,
                    reason,
                    changes,
                }),
                undo_index_add: None,
            },
        )?;
        Ok(vec![effect])
    }
}

pub(crate) fn rebase_pending(
    pending: &PendingEdit,
    confirmed: &PenDocument,
    policy: &RebasePolicy,
) -> Result<PendingRebase, GuestError> {
    let desired = match &pending.changes {
        EditChanges::Property(changes) => {
            let Some(desired) = rebase_property_changes(confirmed, changes, policy.merge)? else {
                let conflict = property_conflict(confirmed, changes, policy.merge)?;
                return Ok(PendingRebase::Conflict(conflict));
            };
            desired
        }
        EditChanges::Structure(structure) => {
            // Only this peer creates ids in its namespace, so layers that are
            // already there mean the edit was committed.
            let index = TreeIndex::build(confirmed).map_err(GuestError::UnsupportedEdit)?;
            let inserted = &structure.inserted_ids;
            if !inserted.is_empty() && inserted.iter().all(|id| index.entry(id).is_some()) {
                return Ok(PendingRebase::AlreadySatisfied {
                    desired: confirmed.clone(),
                });
            }
            let mut context = ApplyContext::for_peer_namespace_at(
                policy.namespace.clone(),
                policy.role,
                pending.id_counter_before,
            );
            context.limits = crate::ApplyLimits::default();
            match apply_txn(confirmed, &pending.submitted_txn, &context) {
                Ok(desired) => desired,
                Err(_) => {
                    return Ok(PendingRebase::Conflict(
                        PendingCancelReason::StructuralConflict,
                    ));
                }
            }
        }
    };
    let context = DiffContext::new(
        policy.namespace.clone(),
        policy.role,
        pending.id_counter_before,
    )
    .in_session(&policy.session_id);
    match diff_supported(confirmed, &desired, &context) {
        Ok(supported) => Ok(PendingRebase::Rebased {
            desired,
            txn: supported.txn,
            changes: supported.changes,
        }),
        Err(DiffError::NoDocumentChange) => Ok(PendingRebase::AlreadySatisfied { desired }),
        Err(_) => Ok(PendingRebase::Conflict(match &pending.changes {
            EditChanges::Property(changes) => property_conflict(confirmed, changes, policy.merge)?,
            EditChanges::Structure(_) => PendingCancelReason::StructuralConflict,
        })),
    }
}

fn rebase_property_changes(
    confirmed: &PenDocument,
    changes: &[NodeFieldChange],
    merge: Option<FieldMerge>,
) -> Result<Option<PenDocument>, GuestError> {
    let current_index = TreeIndex::build(confirmed).map_err(GuestError::UnsupportedEdit)?;
    let mut grouped: BTreeMap<&str, Vec<NodeFieldChange>> = BTreeMap::new();
    for change in changes {
        let target = current_target(confirmed, &current_index, change);
        let current = match target.map_err(GuestError::UnsupportedEdit)? {
            Some((page, current)) if page == change.page => current,
            _ => return Ok(None),
        };
        let Some(desired) = rebased_value(change, &current, merge) else {
            return Ok(None);
        };
        grouped
            .entry(change.node_id.as_str())
            .or_default()
            .push(NodeFieldChange {
                before: current,
                desired,
                ..change.clone()
            });
    }
    let mut desired = confirmed.clone();
    for (node_id, changes) in grouped {
        let context = ApplyContext::standalone_trusted();
        desired = replace_fields(&desired, node_id, &changes, &context)
            .map_err(|error| match error {
                ReplaceError::Missing => GuestError::NoConfirmedDocument,
                ReplaceError::Diff(error) => GuestError::UnsupportedEdit(error),
                ReplaceError::Hash(error) => error.into(),
                ReplaceError::Apply(error) => error.into(),
            })?
            .0;
    }
    Ok(Some(desired))
}

fn property_conflict(
    confirmed: &PenDocument,
    changes: &[NodeFieldChange],
    merge: Option<FieldMerge>,
) -> Result<PendingCancelReason, GuestError> {
    let index = TreeIndex::build(confirmed).map_err(GuestError::UnsupportedEdit)?;
    for change in changes {
        let target =
            current_target(confirmed, &index, change).map_err(GuestError::UnsupportedEdit)?;
        let keeps = target.is_some_and(|(page, current)| {
            page == change.page && rebased_value(change, &current, merge).is_some()
        });
        if !keeps {
            return Ok(PendingCancelReason::PropertyConflict {
                node_id: change.node_id.clone(),
                field: change.field.wire_name().to_owned(),
            });
        }
    }
    Ok(PendingCancelReason::StructuralConflict)
}

/// Re-project an in-flight pending edit onto a newer confirmed document for
/// optimistic display. The wire `submitted_txn` is NEVER rewritten: the owner
/// keys its verdict cache by `client_op_id` and rejects a resend carrying a
/// different `txn` with `ClientOpReuse`. Optimistic `desired_after` / `changes`
/// carry the rebase, while `submitted_txn` stays byte-identical to what was
/// sent under this `client_op_id` until the owner's verdict arrives.
pub(crate) fn carry_pending_over_confirmed(
    pending: &PendingEdit,
    confirmed: &Arc<PenDocument>,
    policy: &RebasePolicy,
) -> Result<CarriedPending, GuestError> {
    match rebase_pending(pending, confirmed, policy)? {
        PendingRebase::Rebased {
            desired, changes, ..
        } => {
            let mut rebased = pending.clone();
            rebased.before = confirmed.clone();
            rebased.desired_after = Arc::new(desired);
            rebased.changes = changes;
            Ok(CarriedPending {
                displayed: rebased.desired_after.clone(),
                pending: Some(rebased),
                cancel: None,
                already_satisfied: false,
            })
        }
        PendingRebase::AlreadySatisfied { desired } => {
            // The authoritative document currently contains these values, but
            // an owner verdict (or its replay reply) is still in flight. Keep
            // the pending entry so a covered Commit can still be matched for
            // the undo index, or a Reject resolves it cleanly via
            // `retry_stale_pending` / `stage_pending_rollback`.
            let mut rebased = pending.clone();
            rebased.before = confirmed.clone();
            rebased.desired_after = Arc::new(desired);
            Ok(CarriedPending {
                displayed: rebased.desired_after.clone(),
                pending: Some(rebased),
                cancel: None,
                already_satisfied: true,
            })
        }
        PendingRebase::Conflict(reason) => Ok(CarriedPending {
            displayed: confirmed.clone(),
            pending: None,
            cancel: Some(crate::CancelledPendingEdit {
                client_op_id: pending.client_op_id.clone(),
                reason,
                changes: pending.changes.clone(),
            }),
            already_satisfied: false,
        }),
    }
}
