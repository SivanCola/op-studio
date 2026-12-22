//! Commits too large for a Commit frame.
//!
//! Every version of a guest accepts a newer Snapshot at any time, so a large
//! commit reaches the other peers as the whole document. Its author first
//! learns that the pending edit was taken.

use jian_ops_schema::PenDocument;

use crate::{
    codec::encoded_txn_len, session::OwnerSessionCore, CanonicalHash, CollabMessage, CollabOp,
    CollabTxn, Commit, CommitSeq, FrameEnvelope, OwnerEffect, ProtocolError, SessionError,
    Snapshot, SubmitAccepted,
};

impl Commit {
    pub(crate) fn accepted(&self) -> SubmitAccepted {
        SubmitAccepted {
            client_op_id: self.client_op_id.clone(),
            seq: self.seq,
        }
    }
}

impl OwnerSessionCore {
    /// Whether `txn` cannot be sent as a Commit: it exceeds the limit every
    /// guest was told in its Welcome, or older guests cannot read it.
    pub(crate) fn is_large(&self, txn: &CollabTxn) -> Result<bool, SessionError> {
        if (txn.ops.iter()).any(|op| matches!(op, CollabOp::SetDocument { .. })) {
            return Ok(true);
        }
        let size = encoded_txn_len(txn)
            .map_err(|error| SessionError::invalid_frame(ProtocolError::Encode(error)))?;
        Ok(size > self.config.wire_limits.max_txn_bytes as usize)
    }

    /// Whether the document can still be sent once a large edit is in it.
    pub(crate) fn snapshot_fits(
        &self,
        seq: CommitSeq,
        document: &PenDocument,
        doc_hash: CanonicalHash,
    ) -> bool {
        let snapshot = Snapshot {
            seq,
            document: document.clone(),
            doc_hash,
        };
        FrameEnvelope::new(
            self.session_id.clone(),
            self.epoch,
            CollabMessage::Snapshot(Box::new(snapshot)),
        )
        .encoded_len_with_limits(self.config.wire_limits)
        .is_ok()
    }

    /// Replace the effect of a finalized large commit with ones that can be
    /// sent. `document` is the installed result, before any later commit.
    pub fn large_commit_effects(
        &self,
        effect: OwnerEffect,
        document: &PenDocument,
    ) -> Result<Vec<OwnerEffect>, SessionError> {
        let mut effects = Vec::new();
        match effect {
            OwnerEffect::BroadcastCommit { commit } => {
                let author = (self.peers.get(commit.author.peer_id.as_ref()))
                    .filter(|peer| peer.principal.peer_id() != &self.owner_peer_id)
                    .and_then(|peer| peer.connection);
                effects.extend(author.map(|to| OwnerEffect::Reply {
                    to,
                    message: CollabMessage::SubmitAccepted(commit.accepted()),
                }));
            }
            OwnerEffect::UndoCommitted {
                reply_to, result, ..
            } => effects.push(OwnerEffect::Reply {
                to: reply_to,
                message: CollabMessage::UndoResult(result),
            }),
            other => return Ok(vec![other]),
        }
        let guests = (self.peers.values()).any(|peer| {
            peer.connection.is_some() && peer.principal.peer_id() != &self.owner_peer_id
        });
        if guests {
            let snapshot = self.snapshot_for(document)?;
            effects.push(OwnerEffect::Broadcast {
                message: CollabMessage::Snapshot(Box::new(snapshot)),
            });
        }
        Ok(effects)
    }
}
