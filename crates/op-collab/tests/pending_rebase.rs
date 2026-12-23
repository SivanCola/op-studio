use jian_ops_schema::{node::PenNode, PenDocument};
use op_collab::{
    apply_txn, canonical_document_hash, diff_supported, ApplyContext, ClientOpId, CollabMessage,
    Commit, CommitAuthor, CommitSeq, DiffContext, Epoch, FrameEnvelope, GuestConnectionState,
    GuestEffect, GuestSessionConfig, GuestSessionCore, Participant, ParticipantId, PeerId,
    PeerNamespace, PendingCancelReason, Role, SessionId, Snapshot, Submit, Welcome, WireLimits,
    CANONICAL_HASH_VERSION,
};

fn initial_document() -> PenDocument {
    serde_json::from_str(
        r#"{"version":"1.0","children":[{"type":"rectangle","id":"base","x":0,"y":0}]}"#,
    )
    .unwrap()
}

fn set_position(document: &PenDocument, x: f64, y: f64) -> PenDocument {
    let mut document = document.clone();
    let PenNode::Rectangle(rectangle) = &mut document.children[0] else {
        panic!("fixture is a rectangle");
    };
    rectangle.base.x = Some(x);
    rectangle.base.y = Some(y);
    document
}

fn guest() -> GuestSessionCore {
    GuestSessionCore::new(
        SessionId::from("session"),
        Epoch(7),
        Welcome {
            participant_id: ParticipantId::from("participant-guest"),
            peer_id: PeerId::from("guest"),
            role: Role::Editor,
            seq: CommitSeq(0),
            peer_namespace: "guest".into(),
            document_schema_version: "1.0".into(),
            hash_version: CANONICAL_HASH_VERSION,
            limits: WireLimits::default(),
            participants: vec![
                Participant {
                    participant_id: ParticipantId::from("participant-owner"),
                    peer_id: PeerId::from("owner"),
                    role: Role::Owner,
                    display_name: None,
                    avatar_url: None,
                },
                Participant {
                    participant_id: ParticipantId::from("participant-guest"),
                    peer_id: PeerId::from("guest"),
                    role: Role::Editor,
                    display_name: None,
                    avatar_url: None,
                },
            ],
        },
        GuestSessionConfig::default(),
    )
    .unwrap()
}

fn frame(message: CollabMessage) -> FrameEnvelope {
    FrameEnvelope::new(SessionId::from("session"), Epoch(7), message)
}

fn snapshot(document: &PenDocument, seq: CommitSeq) -> Snapshot {
    Snapshot {
        seq,
        document: document.clone(),
        doc_hash: canonical_document_hash(document).unwrap(),
    }
}

fn take_install(effects: Vec<GuestEffect>) -> op_collab::PreparedGuestInstall {
    effects
        .into_iter()
        .find_map(|effect| match effect {
            GuestEffect::PrepareInstall(prepared) => Some(*prepared),
            _ => None,
        })
        .expect("effects contain an install")
}

fn finalize(
    core: &mut GuestSessionCore,
    prepared: op_collab::PreparedGuestInstall,
) -> Vec<GuestEffect> {
    let hash = prepared.candidate_hash();
    core.finalize_install(prepared, hash).unwrap()
}

fn install_initial(core: &mut GuestSessionCore, document: &PenDocument) {
    assert_eq!(core.state(), GuestConnectionState::AwaitingSnapshot);
    let effects = core
        .accept_frame(frame(CollabMessage::Snapshot(Box::new(snapshot(
            document,
            CommitSeq(0),
        )))))
        .unwrap();
    finalize(core, take_install(effects));
}

fn extract_submit(effect: GuestEffect) -> Submit {
    let GuestEffect::Send(CollabMessage::Submit(submit)) = effect else {
        panic!("local edit emits Submit");
    };
    submit
}

fn owner_commit(seq: u64, counter: u64, before: &PenDocument, after: &PenDocument) -> Commit {
    let supported = diff_supported(
        before,
        after,
        &DiffContext::new(
            PeerNamespace::try_from("owner").unwrap(),
            Role::Owner,
            Some(0),
        ),
    )
    .unwrap();
    Commit {
        client_op_id: ClientOpId {
            peer_id: PeerId::from("owner"),
            local_counter: counter,
        },
        seq: CommitSeq(seq),
        author: CommitAuthor {
            participant_id: ParticipantId::from("participant-owner"),
            peer_id: PeerId::from("owner"),
        },
        txn: supported.txn,
        doc_hash: canonical_document_hash(after).unwrap(),
    }
}

#[test]
fn carried_pending_keeps_rebased_txn_matching_before_and_desired() {
    let initial = initial_document();
    let mut core = guest();
    install_initial(&mut core, &initial);
    let local = set_position(&initial, 10.0, 0.0);
    let first = extract_submit(core.begin_local_edit(&local).unwrap());

    // Remote changes y on the same node: the old ReplaceExact expected_hash
    // (and pre-remote node payload) no longer matches confirmed.
    let mut remote = initial.clone();
    let PenNode::Rectangle(rect) = &mut remote.children[0] else {
        panic!("fixture is a rectangle");
    };
    rect.base.y = Some(5.0);
    let prepared = take_install(
        core.accept_frame(frame(CollabMessage::Commit(owner_commit(
            1, 1, &initial, &remote,
        ))))
        .unwrap(),
    );
    finalize(&mut core, prepared);

    let pending = core
        .pending_edit()
        .expect("non-conflicting edit stays pending");
    assert_ne!(pending.submitted_txn(), &first.txn);
    let ctx =
        ApplyContext::for_peer_namespace(PeerNamespace::try_from("guest").unwrap(), Role::Editor);
    let replayed = apply_txn(pending.before_document(), pending.submitted_txn(), &ctx)
        .expect("rebased txn applies cleanly over rebased before");
    assert_eq!(
        canonical_document_hash(&replayed).unwrap(),
        canonical_document_hash(pending.desired_document()).unwrap()
    );
    assert_eq!(
        canonical_document_hash(pending.desired_document()).unwrap(),
        canonical_document_hash(&set_position(&initial, 10.0, 5.0)).unwrap()
    );
}

#[test]
fn already_satisfied_pending_from_snapshot_clears_and_allows_local_edit() {
    let initial = initial_document();
    let mut core = guest();
    install_initial(&mut core, &initial);
    core.begin_local_edit(&set_position(&initial, 10.0, 0.0))
        .unwrap();

    // Snapshot already contains our desired value and no resume replay is due.
    let already = set_position(&initial, 10.0, 0.0);
    let effects = core
        .accept_frame(frame(CollabMessage::Snapshot(Box::new(snapshot(
            &already,
            CommitSeq(1),
        )))))
        .unwrap();
    let prepared = take_install(effects);
    let effects = finalize(&mut core, prepared);
    assert!(effects.iter().any(|effect| matches!(
        effect,
        GuestEffect::PendingCancelled {
            reason: PendingCancelReason::AlreadySatisfied,
            ..
        }
    )));
    assert!(core.pending_edit().is_none());
    assert!(core.document_mutation_allowed());
    assert!(core
        .begin_local_edit(&set_position(&initial, 20.0, 0.0))
        .is_ok());
}
