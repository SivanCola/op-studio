//! Two peers creating and editing 3D layers through encoded frames.

use std::sync::mpsc::Receiver;
use std::time::Duration;

use op_collab::{
    canonical_document_hash, CollabMessage, CommitSeq, ConnectionKey, Epoch, FrameEnvelope,
    OwnerEffect, PeerNamespace, Reject, RejectCode, SessionId,
};
use op_editor_core::model3d::{Model3d, PREFIX};
use op_editor_core::{
    CollabConnectionPhase, CollabNoticeKind, CollabRejectUiCode, DocumentIdAllocator, NodeId,
    PenNodeExt,
};
use op_editor_host_core::collab::OwnerEditorOutput;

use super::actor::OwnerActor;
use super::conflict_tests::guest_runtime_with_owner_in;
use super::local_edit::LocalEditOutcome;
use super::tests::SESSION;
use super::types::{GuestNetworkCommand, NetworkEvent};
use super::CollabRuntime;
use crate::host::HeadlessCollabHost;

#[path = "shared_background_tests.rs"]
mod shared_background_tests;
#[path = "shared_comment_tests.rs"]
mod shared_comment_tests;
#[path = "shared_motion_tests.rs"]
mod shared_motion_tests;
#[path = "shared_scene_tests.rs"]
mod shared_scene_tests;

struct Pair {
    session: &'static str,
    runtime: CollabRuntime,
    guest: HeadlessCollabHost,
    commands: Receiver<GuestNetworkCommand>,
    connection: ConnectionKey,
    namespace: String,
    owner: OwnerActor,
    owner_host: HeadlessCollabHost,
}

impl Pair {
    fn new() -> Self {
        Self::in_session(SESSION)
    }

    fn in_session(session: &'static str) -> Self {
        let (runtime, guest, commands, connection, welcome, owner, owner_host) =
            guest_runtime_with_owner_in(session, 8);
        Self {
            session,
            runtime,
            guest,
            commands,
            connection,
            namespace: welcome.peer_namespace,
            owner,
            owner_host,
        }
    }

    /// Run one guest gesture and leave its edit on the wire.
    fn guest_edit(&mut self, edit: impl FnOnce(&mut HeadlessCollabHost)) -> LocalEditOutcome {
        assert!(self.runtime.begin_local_edit(&mut self.guest));
        edit(&mut self.guest);
        self.runtime.finish_local_edit(&mut self.guest)
    }

    /// The guest's next edit, past its receipts for earlier commits.
    fn next_submit(&mut self) -> FrameEnvelope {
        self.next_frame(|body| matches!(body, CollabMessage::Submit(_)))
    }

    fn next_frame(&mut self, wanted: impl Fn(&CollabMessage) -> bool) -> FrameEnvelope {
        loop {
            let command = self.commands.recv_timeout(Duration::from_secs(1)).unwrap();
            if let GuestNetworkCommand::Send { frame, .. } = command {
                let frame = frame.decode_for_test();
                if wanted(frame.body()) {
                    return frame;
                }
            }
        }
    }

    /// Carry the guest's encoded edit to the owner and the commit back.
    fn exchange(&mut self) {
        let frame = self.next_submit();
        self.submit(frame);
    }

    /// Carry the guest's undo request to the owner and the result back.
    fn exchange_undo(&mut self) {
        let frame = self.next_frame(|body| matches!(body, CollabMessage::UndoRequest(_)));
        self.submit(frame);
    }

    fn submit(&mut self, frame: FrameEnvelope) {
        let output = self
            .owner
            .session
            .accept_frame(self.connection, frame, &mut self.owner_host)
            .unwrap();
        self.deliver(output);
    }

    fn owner_edit(&mut self, edit: impl FnOnce(&mut HeadlessCollabHost)) {
        self.owner
            .session
            .begin_local_edit(&self.owner_host)
            .unwrap();
        edit(&mut self.owner_host);
        let output = self
            .owner
            .session
            .finish_local_edit(&mut self.owner_host)
            .unwrap();
        self.deliver(output);
    }

    fn deliver(&mut self, output: OwnerEditorOutput) {
        for effect in output.effects {
            match effect {
                OwnerEffect::BroadcastCommit { commit } => {
                    self.receive(CollabMessage::Commit(commit.as_ref().clone()));
                }
                OwnerEffect::Reply { to, message } if to == self.connection => {
                    self.receive(message);
                }
                OwnerEffect::Broadcast { message } => self.receive(message),
                OwnerEffect::UndoCommitted {
                    reply_to,
                    result,
                    commit,
                } => {
                    if reply_to == self.connection {
                        self.receive(CollabMessage::UndoResult(result));
                    }
                    self.receive(CollabMessage::Commit(commit.as_ref().clone()));
                }
                _ => {}
            }
        }
    }

    fn receive(&mut self, message: CollabMessage) {
        self.runtime.handle_event(
            NetworkEvent::Frame {
                connection: self.connection,
                frame: FrameEnvelope::new(SessionId::from(self.session), Epoch(1), message),
            },
            &mut self.guest,
        );
    }

    fn create(&mut self) -> NodeId {
        let namespace = PeerNamespace::try_from(self.namespace.as_str()).unwrap();
        let mut created = None;
        let outcome = self.guest_edit(|host| {
            let mut ids =
                DocumentIdAllocator::namespaced_for_document(&host.editor_state().doc, namespace)
                    .unwrap();
            created = host.editor_state_mut().create_model_3d_with_allocator(
                Model3d::default(),
                (200., 200.),
                &mut ids,
            );
        });
        assert_eq!(outcome, LocalEditOutcome::Committed);
        self.exchange();
        self.assert_same();
        created.expect("an editor may create a 3D layer")
    }

    fn assert_same(&self) {
        assert_eq!(
            canonical_document_hash(&self.guest.editor_state().doc).unwrap(),
            canonical_document_hash(&self.owner_host.editor_state().doc).unwrap(),
        );
    }

    fn notice(&self) -> Option<CollabNoticeKind> {
        let collab = &self.guest.editor_state().editor_ui.collab;
        collab.notice.map(|notice| notice.kind)
    }
}

fn scene(host: &HeadlessCollabHost, id: &NodeId) -> Model3d {
    let children = &host.editor_state().doc.children;
    Model3d::read(op_editor_core::walkers::find_node(children, id).unwrap()).unwrap()
}

fn turn(host: &mut HeadlessCollabHost, id: &NodeId, yaw: f32) {
    let mut spec = scene(host, id);
    spec.yaw = yaw;
    assert!(host.editor_state_mut().set_model_3d(id, &spec));
}

#[test]
fn model3d_ruler_stays_local_and_expires_on_a_remote_geometry_change() {
    use op_editor_core::model3d::StageTool;
    use op_editor_ui::{widgets::stage3d, Point2D, Rect};

    let mut pair = Pair::new();
    let id = pair.create();
    let state = pair.guest.editor_state_mut();
    state.set_single_selection(id.clone());
    state.editor_ui.stage.tool = StageTool::Measure;
    let full = Rect::xywh(0., 0., 800., 600.);
    for x in [370., 430.] {
        let outcome = pair.guest_edit(|host| {
            assert!(stage3d::press_at(
                host.editor_state_mut(),
                full,
                Point2D::new(x, 320.),
                0,
            ));
        });
        assert_eq!(outcome, LocalEditOutcome::NoChange);
    }
    assert!(pair
        .guest
        .editor_state()
        .stage_ruler()
        .unwrap()
        .end
        .is_some());
    assert!(pair.owner_host.editor_state().stage_ruler().is_none());
    for command in pair.commands.try_iter() {
        if let GuestNetworkCommand::Send { frame, .. } = command {
            assert!(!matches!(
                frame.decode_for_test().body(),
                CollabMessage::Submit(_)
            ));
        }
    }
    pair.assert_same();
    pair.owner_edit(|host| {
        let mut model = scene(host, &id);
        model.parts[0].at[0] += 5.;
        assert!(host.editor_state_mut().set_model_3d(&id, &model));
    });
    pair.assert_same();
    assert!(pair.guest.editor_state().stage_ruler().is_none());
}

#[test]
fn both_peers_create_and_edit_a_3d_layer() {
    let mut pair = Pair::new();
    let id = pair.create();
    assert!(id.as_str().starts_with("c_"), "{id:?} uses the session ids");

    // A stage drag is one edit, written when the pointer is released.
    pair.guest
        .editor_state_mut()
        .set_single_selection(id.clone());
    let before = scene(&pair.guest, &id);
    let drag = id.clone();
    let outcome = pair.guest_edit(|host| {
        let state = host.editor_state_mut();
        assert!(state.begin_model_orbit(drag, [0., 0.], None, 0.));
        assert!(state.preview_model_orbit(30., 10.));
        assert!(state.preview_model_orbit(60., 20.));
        assert!(state.finish_model_orbit());
    });
    assert_eq!(outcome, LocalEditOutcome::Committed);
    pair.exchange();
    pair.assert_same();
    assert_ne!(scene(&pair.owner_host, &id).yaw, before.yaw);

    // The guest still has the layer selected, with its last pose cached.
    pair.owner_edit(|host| turn(host, &id, 77.));
    pair.assert_same();
    assert_eq!(scene(&pair.guest, &id).yaw, 77.);
    let state = pair.guest.editor_state();
    let node = op_editor_core::walkers::find_node(&state.doc.children, &id).unwrap();
    assert_eq!(state.read_model_3d(node).unwrap().yaw, 77.);
    assert!(state.stage_pose().is_none_or(|pose| pose.yaw == 77.));
}

#[test]
fn the_later_of_two_edits_to_one_setting_wins_and_undo_restores_the_other() {
    let mut pair = Pair::new();
    let id = pair.create();
    pair.guest_edit(|host| turn(host, &id, 10.));
    let stale = pair.next_submit();
    pair.owner_edit(|host| turn(host, &id, 20.));
    pair.submit(stale);
    pair.exchange();

    pair.assert_same();
    assert_eq!(scene(&pair.owner_host, &id).yaw, 10.);
    assert_eq!(pair.notice(), None);
    assert!(pair.runtime.request_undo(&mut pair.guest));
    pair.exchange_undo();
    pair.assert_same();
    assert_eq!(scene(&pair.guest, &id).yaw, 20.);
}

#[test]
fn moving_the_layer_and_editing_the_scene_do_not_conflict() {
    let mut pair = Pair::new();
    let id = pair.create();
    pair.guest_edit(|host| turn(host, &id, 10.));
    let stale = pair.next_submit();
    pair.owner_edit(|host| {
        let state = host.editor_state_mut();
        let index = (state.doc.children.iter())
            .position(|node| node.base().id == id.as_str())
            .unwrap();
        state.doc.children[index].base_mut().x = Some(5.);
    });
    pair.submit(stale);
    pair.exchange();
    pair.assert_same();
    assert_eq!(scene(&pair.owner_host, &id).yaw, 10.);
    assert_eq!(pair.notice(), None);
}

#[test]
fn an_oversized_scene_is_rolled_back_and_the_session_continues() {
    let mut pair = Pair::new();
    let id = pair.create();
    let before = pair.guest.editor_state().doc.clone();
    let outcome = pair.guest_edit(|host| {
        let text = format!(r#"{PREFIX}{{"mesh":"{}"}}"#, "a".repeat(5 * 1024 * 1024));
        let state = host.editor_state_mut();
        let index = (state.doc.children.iter())
            .position(|node| node.base().id == id.as_str())
            .unwrap();
        state.doc.children[index].base_mut().explain = Some(text);
    });

    assert_eq!(outcome, LocalEditOutcome::Rejected);
    assert_eq!(pair.guest.editor_state().doc, before);
    assert_eq!(
        pair.notice(),
        Some(CollabNoticeKind::Reject(CollabRejectUiCode::ResourceLimit))
    );
    assert_eq!(
        pair.guest.editor_state().editor_ui.collab.phase,
        CollabConnectionPhase::Active
    );
    // The next edit still goes through.
    pair.guest_edit(|host| turn(host, &id, 33.));
    pair.exchange();
    pair.assert_same();
}

#[test]
fn an_owner_without_3d_support_only_undoes_that_edit() {
    let mut pair = Pair::new();
    let id = pair.create();
    let before = pair.guest.editor_state().doc.clone();
    pair.guest_edit(|host| turn(host, &id, 10.));
    let frame = pair.next_submit();
    let CollabMessage::Submit(submit) = frame.body() else {
        unreachable!("next_submit returns submits");
    };
    // What an owner built before 3D support answers.
    pair.receive(CollabMessage::Reject(Reject {
        client_op_id: submit.client_op_id.clone(),
        owner_seq: CommitSeq(1),
        code: RejectCode::UnsupportedEdit,
        details: None,
    }));

    assert_eq!(pair.guest.editor_state().doc, before);
    assert_eq!(
        pair.notice(),
        Some(CollabNoticeKind::Reject(CollabRejectUiCode::Unsupported))
    );
    assert_eq!(
        pair.guest.editor_state().editor_ui.collab.phase,
        CollabConnectionPhase::Active
    );
}
