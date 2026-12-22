//! Edits above the ordinary transaction limit, from message bytes to
//! installed documents on both sides.

mod peers {
    use jian_ops_schema::PenDocument;
    use op_collab::*;

    const EPOCH: Epoch = Epoch(3);
    pub const GUESTS: [&str; 2] = ["ann", "bob"];

    fn connection(raw: u64) -> ConnectionKey {
        ConnectionKey::new(raw).unwrap()
    }

    fn grant(peer: &str, role: Role) -> AdmissionGrant {
        AdmissionGrant::new(
            ConnectionPrincipal::from_verified(
                VerifiedAuthMetadata {
                    issuer: "https://issuer.example".into(),
                    subject: format!("subject-{peer}"),
                    device_id: format!("device-{peer}"),
                    proof_binding: format!("proof-{peer}"),
                    expires_at_unix_ms: 100,
                    display_name: None,
                    avatar_url: None,
                },
                ParticipantId::from(format!("participant-{peer}")),
                PeerId::from(peer),
                role,
            ),
            PeerNamespace::try_from(peer).unwrap(),
        )
    }

    fn encode(session: &SessionId, message: CollabMessage) -> Vec<u8> {
        let limits = edit_limits(session);
        FrameEnvelope::new(session.clone(), EPOCH, message)
            .to_json_vec_with_limits(limits)
            .unwrap()
    }

    fn decode(session: &SessionId, bytes: &[u8]) -> FrameEnvelope {
        FrameEnvelope::from_json_slice_with_limits(bytes, edit_limits(session)).unwrap()
    }

    fn edit_limits(session: &SessionId) -> WireLimits {
        session.edit_limits(WireLimits::default())
    }

    fn expand(core: &OwnerSessionCore, e: OwnerEffect, doc: &PenDocument) -> Vec<OwnerEffect> {
        core.large_commit_effects(e, doc).unwrap()
    }

    fn is_large(prepared: &PreparedCommit) -> bool {
        prepared.is_large()
    }

    pub struct Owner {
        pub core: OwnerSessionCore,
        pub doc: PenDocument,
        /// Encoded messages waiting for each guest.
        pub outbox: [Vec<Vec<u8>>; 2],
    }

    impl Owner {
        pub fn new(session: &str, doc: &PenDocument) -> Self {
            let core = OwnerSessionCore::new(
                SessionId::from(session),
                EPOCH,
                CommitSeq(0),
                connection(1),
                grant("owner", Role::Owner),
                doc,
                OwnerSessionConfig::default(),
            )
            .unwrap();
            Self {
                core,
                doc: doc.clone(),
                outbox: [Vec::new(), Vec::new()],
            }
        }

        /// The Welcome and Snapshot for a guest, encoded.
        pub fn join(&mut self, guest: usize, resume: bool) -> Vec<u8> {
            let key = connection(guest as u64 + 2);
            let grant = grant(GUESTS[guest], Role::Editor);
            let activation = if resume {
                self.core.disconnect(key).unwrap();
                self.core.resume_peer(key, grant).unwrap()
            } else {
                self.core.activate_peer(key, grant, &self.doc).unwrap()
            };
            let session = self.core.session_id().clone();
            let others: Vec<_> = (self.core.active_participants().iter())
                .filter_map(|other| {
                    GUESTS
                        .iter()
                        .position(|g| other.peer_id == PeerId::from(*g))
                })
                .filter(|other| *other != guest)
                .map(|other| connection(other as u64 + 2))
                .collect();
            self.send(&others, CollabMessage::ParticipantJoined(activation.joined));
            if let Some(snapshot) = activation.snapshot {
                let snapshot = CollabMessage::Snapshot(Box::new(snapshot));
                self.outbox[guest].push(encode(&session, snapshot));
            }
            encode(&session, CollabMessage::Welcome(activation.welcome))
        }

        pub fn receive(&mut self, guest: usize, bytes: &[u8]) {
            let session = self.core.session_id().clone();
            let mut effects = (self.core)
                .accept_frame(
                    connection(guest as u64 + 2),
                    decode(&session, bytes),
                    &self.doc,
                )
                .unwrap();
            while !effects.is_empty() {
                match effects.remove(0) {
                    OwnerEffect::PrepareInstall(mut prepared) => {
                        self.doc = prepared.take_candidate_document().unwrap();
                        let hash = canonical_document_hash(&self.doc).unwrap();
                        let large = is_large(&prepared);
                        let effect = self.core.finalize_install(*prepared, hash).unwrap();
                        if large {
                            effects.extend(expand(&self.core, effect, &self.doc));
                        } else {
                            effects.push(effect);
                        }
                    }
                    OwnerEffect::Reply { to, message } => self.send(&[to], message),
                    OwnerEffect::ReplyCommit { to, commit } => {
                        self.send(&[to], CollabMessage::Commit((*commit).clone()));
                    }
                    OwnerEffect::CommitBatch { to, commits } => {
                        for commit in commits {
                            self.send(&[to], CollabMessage::Commit((*commit).clone()));
                        }
                    }
                    OwnerEffect::Snapshot { to, snapshot } => {
                        self.send(&[to], CollabMessage::Snapshot(snapshot));
                    }
                    OwnerEffect::Broadcast { message } => {
                        self.send(&[connection(2), connection(3)], message);
                    }
                    OwnerEffect::BroadcastCommit { commit } => {
                        let message = CollabMessage::Commit((*commit).clone());
                        self.send(&[connection(2), connection(3)], message);
                    }
                    OwnerEffect::UndoCommitted {
                        reply_to,
                        result,
                        commit,
                    } => {
                        self.send(&[reply_to], CollabMessage::UndoResult(result));
                        let message = CollabMessage::Commit((*commit).clone());
                        self.send(&[connection(2), connection(3)], message);
                    }
                    other => panic!("unexpected owner effect: {other:?}"),
                }
            }
        }

        fn send(&mut self, to: &[ConnectionKey], message: CollabMessage) {
            let bytes = encode(self.core.session_id(), message);
            for key in to {
                let guest = usize::from(*key == connection(3));
                self.outbox[guest].push(bytes.clone());
            }
        }
    }

    pub struct Guest {
        pub core: GuestSessionCore,
        /// Encoded messages waiting for the owner.
        pub outbox: Vec<Vec<u8>>,
        pub cancelled: usize,
        session: SessionId,
    }

    impl Guest {
        pub fn new(session: &str, welcome: &[u8]) -> Self {
            let session = SessionId::from(session);
            let CollabMessage::Welcome(welcome) = decode(&session, welcome).into_body() else {
                panic!("not a Welcome");
            };
            let config = GuestSessionConfig::default();
            Self {
                core: GuestSessionCore::new(session.clone(), EPOCH, welcome, config).unwrap(),
                outbox: Vec::new(),
                cancelled: 0,
                session,
            }
        }

        /// Whether the edit could be sent.
        pub fn edit(&mut self, edit: impl FnOnce(&mut serde_json::Value)) -> bool {
            let document = self.core.displayed_document().unwrap();
            let mut value = serde_json::to_value(document).unwrap();
            edit(&mut value);
            let desired = serde_json::from_value(value).unwrap();
            match self.core.begin_local_edit(&desired) {
                Ok(effect) => {
                    self.run(vec![effect]);
                    true
                }
                Err(_) => false,
            }
        }

        pub fn undo(&mut self) {
            let target = self.core.latest_undo_target().unwrap().clone();
            let effect = self.core.request_undo(target).unwrap();
            self.run(vec![effect]);
        }

        pub fn reconnect(&mut self, welcome: &[u8]) {
            self.core.disconnect();
            self.outbox.clear();
            let CollabMessage::Welcome(welcome) = decode(&self.session, welcome).into_body() else {
                panic!("not a Welcome");
            };
            let effects = (self.core)
                .resume(self.session.clone(), EPOCH, welcome)
                .unwrap();
            self.run(effects);
        }

        pub fn receive(&mut self, bytes: &[u8]) {
            let frame = decode(&self.session, bytes);
            let effects = self.core.accept_frame(frame).unwrap();
            self.run(effects);
        }

        fn run(&mut self, mut effects: Vec<GuestEffect>) {
            while !effects.is_empty() {
                match effects.remove(0) {
                    GuestEffect::Send(message) => self.outbox.push(encode(&self.session, message)),
                    GuestEffect::PrepareInstall(prepared) => {
                        let hash = prepared.candidate_hash();
                        effects.extend(self.core.finalize_install(*prepared, hash).unwrap());
                    }
                    GuestEffect::PendingCancelled { .. } => self.cancelled += 1,
                    _ => {}
                }
            }
        }
    }
}

use jian_ops_schema::PenDocument;
use op_collab::MAX_TXN_BYTES;
use peers::{Guest, Owner};

const SESSION: &str = "session-xl-test";
const LARGE: usize = MAX_TXN_BYTES as usize + 1024;

fn document() -> PenDocument {
    serde_json::from_str(
        r#"{"version":"1.0","children":[{"type":"rectangle","id":"box","x":0,"y":0}]}"#,
    )
    .unwrap()
}

fn insert(id: &'static str, size: usize) -> impl FnOnce(&mut serde_json::Value) {
    move |doc| {
        let node = serde_json::json!({ "type": "text", "id": id, "content": "a".repeat(size) });
        doc["children"].as_array_mut().unwrap().push(node);
    }
}

fn set_text(size: usize) -> impl FnOnce(&mut serde_json::Value) {
    move |doc| doc["children"][1]["content"] = "b".repeat(size).into()
}

struct Room {
    owner: Owner,
    ann: Guest,
    bob: Guest,
}

impl Room {
    fn new() -> Self {
        let mut owner = Owner::new(SESSION, &document());
        let welcome = owner.join(0, false);
        let ann = Guest::new(SESSION, &welcome);
        let welcome = owner.join(1, false);
        let bob = Guest::new(SESSION, &welcome);
        let mut room = Self { owner, ann, bob };
        room.exchange();
        room
    }

    fn exchange(&mut self) {
        loop {
            let to_owner = [
                std::mem::take(&mut self.ann.outbox),
                std::mem::take(&mut self.bob.outbox),
            ];
            for (guest, messages) in to_owner.iter().enumerate() {
                for bytes in messages {
                    self.owner.receive(guest, bytes);
                }
            }
            let [to_ann, to_bob] = std::mem::take(&mut self.owner.outbox);
            for bytes in &to_ann {
                self.ann.receive(bytes);
            }
            for bytes in &to_bob {
                self.bob.receive(bytes);
            }
            if self.ann.outbox.is_empty() && self.bob.outbox.is_empty() {
                break;
            }
        }
        assert!(self.ann.core.displayed_document() == Some(&self.owner.doc));
        assert!(self.bob.core.displayed_document() == Some(&self.owner.doc));
        assert_eq!((self.ann.cancelled, self.bob.cancelled), (0, 0));
    }

    fn content(&self) -> &str {
        match &self.owner.doc.children[1] {
            jian_ops_schema::node::PenNode::Text(text) => match &text.content {
                jian_ops_schema::node::text::TextContent::Plain(text) => text,
                _ => panic!("rich text"),
            },
            _ => panic!("not text"),
        }
    }
}

#[test]
fn a_large_edit_reaches_everyone_and_can_be_undone() {
    let mut room = Room::new();
    assert!(room.ann.edit(insert("c_ann_0", LARGE)));
    assert!(room.ann.outbox[0].len() > MAX_TXN_BYTES as usize);
    room.exchange();

    assert!(room.ann.edit(set_text(LARGE + 1)));
    room.exchange();
    assert_eq!(room.content().len(), LARGE + 1);
    // Taking back a large change is itself a large change.
    room.ann.undo();
    room.exchange();
    assert_eq!(room.content().len(), LARGE);

    // Nothing is left waiting: both people can go on.
    assert!(room.ann.edit(|doc| doc["children"][0]["x"] = 5.into()));
    assert!(room.bob.edit(|doc| doc["children"][0]["y"] = 7.into()));
    room.exchange();
}

#[test]
fn small_edits_waiting_during_a_large_one_are_kept() {
    let mut room = Room::new();
    assert!(room.bob.edit(|doc| doc["children"][0]["y"] = 7.into()));
    let waiting = std::mem::take(&mut room.bob.outbox);
    assert!(room.ann.edit(insert("c_ann_0", LARGE)));
    for bytes in std::mem::take(&mut room.ann.outbox) {
        room.owner.receive(0, &bytes);
    }
    room.bob.outbox = waiting;
    room.exchange();
    let value = serde_json::to_value(&room.owner.doc.children[0]).unwrap();
    assert_eq!(value["y"].as_f64(), Some(7.));
}

#[test]
fn a_large_edit_survives_losing_the_connection() {
    // Lost on the way to the owner.
    let mut room = Room::new();
    assert!(room.ann.edit(insert("c_ann_0", LARGE)));
    let welcome = room.owner.join(0, true);
    room.ann.reconnect(&welcome);
    room.exchange();
    assert_eq!(room.content().len(), LARGE);

    // Taken by the owner, whose answer was lost.
    assert!(room.ann.edit(set_text(LARGE + 1)));
    for bytes in std::mem::take(&mut room.ann.outbox) {
        room.owner.receive(0, &bytes);
    }
    room.owner.outbox[0].clear();
    let welcome = room.owner.join(0, true);
    room.ann.reconnect(&welcome);
    room.exchange();
    assert_eq!(room.content().len(), LARGE + 1);
    assert!(room.ann.core.pending_edit().is_none());
    assert!(room.ann.edit(set_text(3)));
    room.exchange();
}

#[test]
fn other_sessions_keep_the_ordinary_limit() {
    let session = "session-test";
    let mut owner = Owner::new(session, &document());
    let welcome = owner.join(0, false);
    let mut guest = Guest::new(session, &welcome);
    for bytes in std::mem::take(&mut owner.outbox[0]) {
        guest.receive(&bytes);
    }
    guest.outbox.clear();
    assert!(!guest.edit(insert("c_ann_0", LARGE)));
    assert!(guest.outbox.is_empty());
    assert!(guest.edit(insert("c_ann_0", 10)));
}
