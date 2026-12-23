use jian_ops_schema::{node::PenNode, PenDocument};
use op_collab::{
    canonical_document_hash, diff_supported, ClientOpId, CollabMessage, Commit, CommitAuthor,
    CommitSeq, DiffContext, Epoch, FrameEnvelope, GuestConnectionState, GuestEffect,
    GuestSessionConfig, GuestSessionCore, Participant, ParticipantId, PeerId, PeerNamespace, Role,
    SessionId, Snapshot, Submit, Welcome, WireLimits, CANONICAL_HASH_VERSION,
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

fn find_submit(effects: Vec<GuestEffect>) -> Submit {
    effects
        .into_iter()
        .find_map(|effect| match effect {
            GuestEffect::Send(CollabMessage::Submit(submit)) => Some(submit),
            _ => None,
        })
        .expect("effects contain a Submit")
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
fn carried_pending_keeps_wire_submitted_txn_immutable() {
    let initial = initial_document();
    let mut core = guest();
    install_initial(&mut core, &initial);
    let local = set_position(&initial, 10.0, 0.0);
    let first = extract_submit(core.begin_local_edit(&local).unwrap());

    // Remote changes y on the same node: optimistic desired_after and changes
    // carry the rebase, while the wire submitted_txn stays byte-identical.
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
    assert_eq!(
        pending.submitted_txn(),
        &first.txn,
        "wire submitted_txn must never be overwritten before the owner verdict"
    );
    assert_eq!(
        canonical_document_hash(pending.desired_document()).unwrap(),
        canonical_document_hash(&set_position(&initial, 10.0, 5.0)).unwrap()
    );
}

#[test]
fn remote_commit_before_disconnect_replays_exact_wire_txn_without_client_op_reuse() {
    let initial = initial_document();
    let mut core = guest();
    install_initial(&mut core, &initial);
    let original = extract_submit(
        core.begin_local_edit(&set_position(&initial, 10.0, 0.0))
            .unwrap(),
    );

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

    core.disconnect();
    let effects = core
        .resume(SessionId::from("session"), Epoch(7), welcome_with_seq(1))
        .unwrap();
    let replay = effects
        .into_iter()
        .find_map(|effect| match effect {
            GuestEffect::Send(CollabMessage::Submit(submit)) => Some(submit),
            _ => None,
        })
        .expect("resume replays the pending Submit");
    assert_eq!(
        replay, original,
        "resume must resend the exact wire Submit so an owner-cached StaleBase verdict is returned instead of ClientOpReuse"
    );

    // Owner returns the cached StaleBase verdict; only a fresh id/counter may
    // carry a rebased txn.
    let effects = core
        .accept_frame(frame(CollabMessage::Reject(op_collab::Reject {
            client_op_id: original.client_op_id.clone(),
            owner_seq: CommitSeq(1),
            code: op_collab::RejectCode::StaleBase,
            details: None,
        })))
        .unwrap();
    let retry = extract_submit(effects.into_iter().next().expect("stale retry"));
    assert_ne!(retry.client_op_id, original.client_op_id);
    assert_eq!(retry.base_seq, CommitSeq(1));
    assert_ne!(retry.txn, original.txn);
}

fn welcome_with_seq(seq: u64) -> Welcome {
    Welcome {
        participant_id: ParticipantId::from("participant-guest"),
        peer_id: PeerId::from("guest"),
        role: Role::Editor,
        seq: CommitSeq(seq),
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
    }
}

#[test]
fn already_satisfied_pending_from_snapshot_waits_for_verdict_without_losing_undo() {
    let initial = initial_document();
    let desired = set_position(&initial, 10.0, 0.0);
    let mut core = guest();
    install_initial(&mut core, &initial);
    let original = extract_submit(core.begin_local_edit(&desired).unwrap());

    // Snapshot already contains our desired value, so it may have covered our
    // own Commit. Pending must survive until the verdict is fetched.
    let prepared = take_install(
        core.accept_frame(frame(CollabMessage::Snapshot(Box::new(snapshot(
            &desired,
            CommitSeq(1),
        )))))
        .unwrap(),
    );
    let effects = finalize(&mut core, prepared);
    assert!(core.pending_edit().is_some());
    assert_eq!(find_submit(effects), original);
    assert!(!core.document_mutation_allowed());

    // The replay elicits the cached Commit reply for seq 1, which is already
    // covered by confirmed_seq=1. It must resolve pending AND restore undo.
    let cached_commit = Commit {
        client_op_id: original.client_op_id.clone(),
        seq: CommitSeq(1),
        author: CommitAuthor {
            participant_id: ParticipantId::from("participant-guest"),
            peer_id: PeerId::from("guest"),
        },
        txn: original.txn.clone(),
        doc_hash: canonical_document_hash(&desired).unwrap(),
    };
    let prepared = take_install(
        core.accept_frame(frame(CollabMessage::Commit(cached_commit)))
            .unwrap(),
    );
    finalize(&mut core, prepared);
    assert!(core.pending_edit().is_none());
    assert_eq!(core.undo_targets(), vec![original.client_op_id.clone()]);
    assert!(core.document_mutation_allowed());
}

#[test]
fn already_satisfied_after_replay_sent_still_recovers_covered_commit_undo() {
    let initial = initial_document();
    let desired = set_position(&initial, 10.0, 0.0);
    let latest = set_position(&initial, 10.0, 5.0);
    let after_three = set_position(&initial, 10.0, 7.0);
    let mut core = guest();
    install_initial(&mut core, &initial);
    let original = extract_submit(core.begin_local_edit(&desired).unwrap());
    let cached_commit = Commit {
        client_op_id: original.client_op_id.clone(),
        seq: CommitSeq(1),
        author: CommitAuthor {
            participant_id: ParticipantId::from("participant-guest"),
            peer_id: PeerId::from("guest"),
        },
        txn: original.txn.clone(),
        doc_hash: canonical_document_hash(&desired).unwrap(),
    };

    core.disconnect();
    core.resume(SessionId::from("session"), Epoch(7), welcome_with_seq(2))
        .unwrap();
    let prepared = take_install(
        core.accept_frame(frame(CollabMessage::Snapshot(Box::new(snapshot(
            &latest,
            CommitSeq(2),
        )))))
        .unwrap(),
    );
    let effects = finalize(&mut core, prepared);
    assert_eq!(find_submit(effects), original);

    // A later remote commit arrives AFTER the replay was sent; the cached
    // Commit verdict for our replay is still outstanding. It is AlreadySatisfied
    // again and must NOT clear the pending edit or reset replay tracking.
    let prepared = take_install(
        core.accept_frame(frame(CollabMessage::Commit(owner_commit(
            3,
            2,
            &latest,
            &after_three,
        ))))
        .unwrap(),
    );
    finalize(&mut core, prepared);
    assert!(core.pending_edit().is_some());
    assert_eq!(
        core.pending_edit().map(|pending| pending.submitted_txn()),
        Some(&original.txn)
    );

    let prepared = take_install(
        core.accept_frame(frame(CollabMessage::Commit(cached_commit)))
            .unwrap(),
    );
    let effects = finalize(&mut core, prepared);
    assert!(effects.iter().any(|effect| matches!(
        effect,
        GuestEffect::Send(CollabMessage::Applied(applied)) if applied.through_seq == CommitSeq(3)
    )));
    assert!(core.pending_edit().is_none());
    assert_eq!(core.undo_targets(), vec![original.client_op_id]);
}

fn rect_x(document: &PenDocument) -> f64 {
    let PenNode::Rectangle(rect) = &document.children[0] else {
        panic!("fixture is a rectangle");
    };
    rect.base.x.unwrap()
}

#[test]
fn covered_verdict_after_remote_reset_stages_corrective_install_to_confirmed() {
    // Step 1: local edit x=10, then a snapshot covers it (x=10). AlreadySatisfied
    // keeps pending and replays the wire Submit to fetch the cached verdict.
    let initial = initial_document();
    let local = set_position(&initial, 10.0, 0.0);
    let mut core = guest();
    install_initial(&mut core, &initial);
    let original = extract_submit(core.begin_local_edit(&local).unwrap());
    assert_eq!(rect_x(core.displayed_document().unwrap()), 10.0);

    let prepared = take_install(
        core.accept_frame(frame(CollabMessage::Snapshot(Box::new(snapshot(
            &local,
            CommitSeq(1),
        )))))
        .unwrap(),
    );
    let effects = finalize(&mut core, prepared);
    assert_eq!(find_submit(effects), original);
    assert!(core.pending_edit().is_some());

    // Step 2: a remote commit resets x to 0. Rebase keeps optimistic x=10 for
    // display, so the editor canvas continues showing x=10 while confirmed is x=0.
    let after_remote = set_position(&initial, 0.0, 5.0);
    let prepared = take_install(
        core.accept_frame(frame(CollabMessage::Commit(owner_commit(
            2,
            1,
            &local,
            &after_remote,
        ))))
        .unwrap(),
    );
    assert_eq!(
        rect_x(prepared.candidate_document().unwrap()),
        10.0,
        "editor is showing optimistic x=10 before the verdict arrives"
    );
    finalize(&mut core, prepared);

    // Step 3: the cached Commit verdict for our edit (seq 1, already covered by
    // confirmed_seq=2) arrives. Resolving pending must emit a corrective install
    // to confirmed x=0, not leave the editor displaying stale x=10.
    let cached_commit = Commit {
        client_op_id: original.client_op_id.clone(),
        seq: CommitSeq(1),
        author: CommitAuthor {
            participant_id: ParticipantId::from("participant-guest"),
            peer_id: PeerId::from("guest"),
        },
        txn: original.txn.clone(),
        doc_hash: canonical_document_hash(&local).unwrap(),
    };
    let effects = core
        .accept_frame(frame(CollabMessage::Commit(cached_commit)))
        .unwrap();
    let prepared = effects
        .into_iter()
        .find_map(|effect| match effect {
            GuestEffect::PrepareInstall(prepared) => Some(*prepared),
            _ => None,
        })
        .expect("covered verdict must stage a corrective install effect");
    assert_eq!(
        prepared.reason(),
        op_collab::GuestInstallReason::OwnCommit,
        "covered own verdict installs via OwnCommit reason"
    );
    assert_eq!(
        canonical_document_hash(prepared.candidate_document().unwrap()).unwrap(),
        canonical_document_hash(&after_remote).unwrap(),
        "corrective candidate must be confirmed x=0, not stale optimistic x=10"
    );

    let finalize_effects = finalize(&mut core, prepared);
    assert!(core.pending_edit().is_none());
    assert_eq!(core.undo_targets(), vec![original.client_op_id]);
    assert_eq!(rect_x(core.displayed_document().unwrap()), 0.0);
    assert!(finalize_effects.iter().any(|effect| matches!(
        effect,
        GuestEffect::Send(CollabMessage::Applied(applied)) if applied.through_seq == CommitSeq(2)
    )));
}
