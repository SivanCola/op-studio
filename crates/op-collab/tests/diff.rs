use jian_ops_schema::{node::PenNode, PenDocument};
use op_collab::{
    apply_txn, canonical_document_hash, canonical_node_hash, diff_supported, AdmissionGrant,
    ApplyContext, ClientOpId, CollabMessage, CollabOp, CollabTxn, CommitSeq, ConnectionKey,
    ConnectionPrincipal, DiffContext, DiffError, EditChanges, Epoch, FrameEnvelope, OwnerEffect,
    OwnerSessionConfig, OwnerSessionCore, PageRef, ParticipantId, PeerId, PeerNamespace,
    RejectCode, Role, SessionId, Submit, VerifiedAuthMetadata, COMMENT_SESSION_PREFIX,
    LARGE_EDIT_SESSION_PREFIX,
};

fn document(json: &str) -> PenDocument {
    serde_json::from_str(json).unwrap()
}

fn context() -> DiffContext {
    DiffContext::new(
        PeerNamespace::try_from("guest").unwrap(),
        Role::Editor,
        Some(0),
    )
}

fn replay(before: &PenDocument, txn: &CollabTxn) -> PenDocument {
    apply_txn(
        before,
        txn,
        &ApplyContext::for_peer_namespace(PeerNamespace::try_from("guest").unwrap(), Role::Editor),
    )
    .unwrap()
}

#[test]
fn property_diff_is_deterministic_and_replay_hash_is_exact() {
    let before = document(
        r##"{"version":"1.0","children":[
            {"type":"rectangle","id":"base","x":0,"fill":[{"type":"solid","color":"#000000"}]}
        ]}"##,
    );
    let after = document(
        r##"{"version":"1.0","children":[
            {"type":"rectangle","id":"base","x":12,"fill":[{"type":"solid","color":"#ffffff"}]}
        ]}"##,
    );
    let first = diff_supported(&before, &after, &context()).unwrap();
    let second = diff_supported(&before, &after, &context()).unwrap();
    assert_eq!(first.txn, second.txn);
    let EditChanges::Property(changes) = first.changes else {
        panic!("property-only edit");
    };
    assert_eq!(changes.len(), 2);
    assert_eq!(first.txn.ops.len(), 1, "one exact replace per changed node");
    assert_eq!(
        canonical_document_hash(&replay(&before, &first.txn)).unwrap(),
        canonical_document_hash(&after).unwrap()
    );
}

#[test]
fn structural_diff_reproduces_insert_delete_and_reorder() {
    let before = document(
        r#"{"version":"1.0","children":[
            {"type":"rectangle","id":"a"},
            {"type":"ellipse","id":"b"}
        ]}"#,
    );
    let after = document(
        r#"{"version":"1.0","children":[
            {"type":"ellipse","id":"b"},
            {"type":"rectangle","id":"c_guest_0"}
        ]}"#,
    );
    let supported = diff_supported(&before, &after, &context()).unwrap();
    let EditChanges::Structure(changes) = &supported.changes else {
        panic!("structural edit");
    };
    assert_eq!(changes.inserted_ids, ["c_guest_0"]);
    assert_eq!(changes.deleted_ids, ["a"]);
    assert!(!changes.moves.is_empty());
    assert_eq!(
        canonical_document_hash(&replay(&before, &supported.txn)).unwrap(),
        canonical_document_hash(&after).unwrap()
    );
}

fn child(json: &str) -> PenDocument {
    document(&format!(r#"{{"version":"1.0","children":[{json}]}}"#))
}

#[test]
fn appearance_images_and_controls_are_shared() {
    let before = child(r#"{"type":"rectangle","id":"base","x":0}"#);
    for after in [
        r#"{"type":"rectangle","id":"base","x":0,"visible":false,"flipX":true}"#,
        r##"{"type":"rectangle","id":"base","x":0,"effects":[{"type":"blur","radius":4}]}"##,
        r#"{"type":"rectangle","id":"base","x":0,"blendMode":"multiply","role":"card"}"#,
        r#"{"type":"rectangle","id":"base","x":0,"fill":[{"type":"solid","color":"$brand"}]}"#,
        r#"{"type":"rectangle","id":"base","x":0,
            "fill":[{"type":"image","url":"data:image/png;base64,AA=="}]}"#,
    ] {
        let after = child(after);
        let supported = diff_supported(&before, &after, &context()).unwrap();
        assert_eq!(
            canonical_document_hash(&replay(&before, &supported.txn)).unwrap(),
            canonical_document_hash(&after).unwrap()
        );
    }
    for added in [
        r#"{"type":"icon_font","id":"c_guest_0","iconFontName":"home"}"#,
        r#"{"type":"image","id":"c_guest_0","src":"https://example.com/a.png"}"#,
        r#"{"type":"switch","id":"c_guest_0","checked":true}"#,
    ] {
        let after = child(&format!(
            r#"{{"type":"rectangle","id":"base","x":0}},{added}"#
        ));
        assert!(
            diff_supported(&before, &after, &context()).is_ok(),
            "{added}"
        );
    }
}

#[test]
fn interactions_components_and_local_files_are_refused() {
    let before = child(r#"{"type":"rectangle","id":"base","x":0}"#);
    for (after, refused) in [
        (
            r#"{"type":"rectangle","id":"base","x":0,"route":{"push":"/a"}}"#,
            "route",
        ),
        (
            r#"{"type":"rectangle","id":"base","x":0,"enabled":false}"#,
            "enabled",
        ),
    ] {
        assert!(
            matches!(
                diff_supported(&before, &child(after), &context()),
                Err(DiffError::UnsupportedNodeField { field, .. }) if field == refused
            ),
            "{refused}"
        );
    }
    let local = child(
        r#"{"type":"rectangle","id":"base","x":0,
            "fill":[{"type":"image","url":"/Users/me/a.png"}]}"#,
    );
    assert!(matches!(
        diff_supported(&before, &local, &context()),
        Err(DiffError::UnsupportedFieldValue { field, .. }) if field == "fill"
    ));
    let instance = child(
        r#"{"type":"rectangle","id":"base","x":0},{"type":"ref","id":"c_guest_0","ref":"base"}"#,
    );
    assert!(matches!(
        diff_supported(&before, &instance, &context()),
        Err(DiffError::UnsupportedNodeKind { .. })
    ));
}

#[test]
fn one_edit_may_add_move_and_change_layers() {
    let before = child(
        r#"{"type":"rectangle","id":"a","x":0},{"type":"rectangle","id":"b"},
           {"type":"rectangle","id":"gone"}"#,
    );
    let after = child(
        r#"{"type":"frame","id":"c_guest_0","children":[{"type":"rectangle","id":"a","x":9}]},
           {"type":"rectangle","id":"b","name":"B"}"#,
    );
    let supported = diff_supported(&before, &after, &context()).unwrap();
    assert!(matches!(supported.changes, EditChanges::Structure(_)));
    assert_eq!(
        canonical_document_hash(&replay(&before, &supported.txn)).unwrap(),
        canonical_document_hash(&after).unwrap()
    );
}

#[test]
fn reduced_motion_needs_an_owner_that_understands_it() {
    let before = child(r#"{"type":"rectangle","id":"base"}"#);
    let mut after = before.clone();
    after.motion = Some(jian_ops_schema::motion::MotionPreference::Reduced);
    assert!(matches!(
        diff_supported(&before, &after, &context()),
        Err(DiffError::UnsupportedDocumentField { field }) if field == "motion"
    ));
    let session = SessionId::from(format!("{LARGE_EDIT_SESSION_PREFIX}-1"));
    let supported = diff_supported(&before, &after, &context().in_session(&session)).unwrap();
    assert_eq!(replay(&before, &supported.txn).motion, after.motion);
}

#[test]
fn comments_need_an_owner_that_understands_them() {
    let before = child(r#"{"type":"rectangle","id":"base"}"#);
    let mut after = before.clone();
    after.comments = Some(vec![serde_json::from_str(
        r#"{"id":"c1","anchor":{"x":1,"y":2},"messages":[]}"#,
    )
    .unwrap()]);
    let older = SessionId::from(format!("{LARGE_EDIT_SESSION_PREFIX}-1"));
    assert!(matches!(
        diff_supported(&before, &after, &context().in_session(&older)),
        Err(DiffError::UnsupportedDocumentField { field }) if field == "comments"
    ));
    let session = SessionId::from(format!("{COMMENT_SESSION_PREFIX}-1"));
    assert!(session.accepts_large_edits(), "older guests still know it");
    let supported = diff_supported(&before, &after, &context().in_session(&session)).unwrap();
    assert_eq!(replay(&before, &supported.txn).comments, after.comments);
}

#[test]
fn document_and_page_metadata_changes_are_not_encoded_as_node_ops() {
    let before = document(r#"{"version":"1.0","children":[{"type":"rectangle","id":"base"}]}"#);
    let version = document(r#"{"version":"2.0","children":[{"type":"rectangle","id":"base"}]}"#);
    assert!(matches!(
        diff_supported(&before, &version, &context()),
        Err(DiffError::UnsupportedDocumentField { field }) if field == "version"
    ));

    let page_before = document(
        r#"{"version":"1.0","pages":[
            {"id":"page","name":"Before","children":[{"type":"rectangle","id":"base"}]}
        ],"children":[]}"#,
    );
    let page_after = document(
        r#"{"version":"1.0","pages":[
            {"id":"page","name":"After","children":[{"type":"rectangle","id":"base"}]}
        ],"children":[]}"#,
    );
    assert!(matches!(
        diff_supported(&page_before, &page_after, &context()),
        Err(DiffError::UnsupportedPageChange)
    ));
}

fn principal(peer: &str, role: Role) -> ConnectionPrincipal {
    ConnectionPrincipal::from_verified(
        VerifiedAuthMetadata {
            issuer: "issuer".into(),
            subject: format!("subject-{peer}"),
            device_id: format!("device-{peer}"),
            proof_binding: format!("binding-{peer}"),
            expires_at_unix_ms: 10_000,
            display_name: None,
            avatar_url: None,
        },
        ParticipantId::from(format!("participant-{peer}")),
        PeerId::from(peer),
        role,
    )
}

#[test]
fn owner_rejects_handcrafted_unsupported_replace_and_consumes_result() {
    let initial = document(r#"{"version":"1.0","children":[{"type":"rectangle","id":"base"}]}"#);
    let owner_connection = ConnectionKey::new(1).unwrap();
    let guest_connection = ConnectionKey::new(2).unwrap();
    let mut owner = OwnerSessionCore::new(
        SessionId::from("session"),
        Epoch(1),
        CommitSeq(0),
        owner_connection,
        AdmissionGrant::new(
            principal("owner", Role::Owner),
            PeerNamespace::try_from("owner").unwrap(),
        ),
        &initial,
        OwnerSessionConfig::default(),
    )
    .unwrap();
    owner
        .activate_peer(
            guest_connection,
            AdmissionGrant::new(
                principal("guest", Role::Editor),
                PeerNamespace::try_from("guest").unwrap(),
            ),
            &initial,
        )
        .unwrap();
    let replacement: PenNode =
        serde_json::from_str(r#"{"type":"rectangle","id":"base","enabled":false}"#).unwrap();
    let submit = Submit {
        client_op_id: ClientOpId {
            peer_id: PeerId::from("guest"),
            local_counter: 1,
        },
        base_seq: CommitSeq(0),
        txn: CollabTxn::new(vec![CollabOp::ReplaceExact {
            page: PageRef::DocumentRoot,
            node_id: "base".into(),
            expected_hash: canonical_node_hash(&initial.children[0]).unwrap(),
            node: replacement,
        }]),
    };
    let effects = owner
        .accept_frame(
            guest_connection,
            FrameEnvelope::new(
                SessionId::from("session"),
                Epoch(1),
                CollabMessage::Submit(submit),
            ),
            &initial,
        )
        .unwrap();
    assert!(matches!(
        effects.as_slice(),
        [OwnerEffect::Reply {
            message: CollabMessage::Reject(reject),
            ..
        }] if reject.code == RejectCode::UnsupportedEdit
    ));
    assert_eq!(
        owner
            .peer_progress(&PeerId::from("guest"))
            .unwrap()
            .next_counter,
        Some(2)
    );
    assert_eq!(owner.seq(), CommitSeq(0));
    assert!(!owner.install_pending());
}

#[test]
fn group_and_ungroup_are_structural_transactions_with_exact_replay() {
    let flat = document(
        r#"{"version":"1.0","children":[
            {"type":"rectangle","id":"a"},
            {"type":"ellipse","id":"b"}
        ]}"#,
    );
    let grouped = document(
        r#"{"version":"1.0","children":[
            {"type":"group","id":"c_guest_0","children":[
                {"type":"rectangle","id":"a"},
                {"type":"ellipse","id":"b"}
            ]}
        ]}"#,
    );
    let group = diff_supported(&flat, &grouped, &context()).unwrap();
    assert_eq!(
        canonical_document_hash(&replay(&flat, &group.txn)).unwrap(),
        canonical_document_hash(&grouped).unwrap()
    );

    let ungroup = diff_supported(
        &grouped,
        &flat,
        &DiffContext::new(
            PeerNamespace::try_from("guest").unwrap(),
            Role::Editor,
            Some(1),
        ),
    )
    .unwrap();
    assert_eq!(
        canonical_document_hash(
            &apply_txn(
                &grouped,
                &ungroup.txn,
                &ApplyContext::for_peer_namespace_at(
                    PeerNamespace::try_from("guest").unwrap(),
                    Role::Editor,
                    Some(1),
                ),
            )
            .unwrap()
        )
        .unwrap(),
        canonical_document_hash(&flat).unwrap()
    );
}
