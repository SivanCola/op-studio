//! Two peers working on one 3D scene: merging, undo and large models.

use op_collab::{CollabMessage, OwnerEffect};
use op_editor_core::model3d::{Model3d, Part, Solid};
use op_editor_core::{CollabConnectionPhase, CollabNoticeKind, CollabUiAction, NodeId};

use super::{scene, turn, Pair};
use crate::host::HeadlessCollabHost;
use crate::runtime::local_edit::LocalEditOutcome;

const LARGE_SESSION: &str = "session-xl-shared-scene-test";

fn change(host: &mut HeadlessCollabHost, id: &NodeId, edit: impl FnOnce(&mut Model3d)) {
    let mut spec = scene(host, id);
    edit(&mut spec);
    assert!(host.editor_state_mut().set_model_3d(id, &spec));
}

/// A pair whose shared layer has two parts.
fn two_parts(session: &'static str) -> (Pair, NodeId) {
    let mut pair = Pair::in_session(session);
    let id = pair.create();
    pair.guest_edit(|host| {
        change(host, &id, |m| {
            m.parts.push(Part::new("Ball".into(), Solid::Sphere));
        });
    });
    pair.exchange();
    pair.assert_same();
    (pair, id)
}

/// A mesh of the largest supported size, about 3 MB once encoded.
fn dense_part(id: &str) -> Part {
    let mut seed = id.len() as u32 + 7;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216. - 0.5
    };
    let faces: Vec<[[f32; 3]; 3]> = (0..65_536)
        .map(|_| std::array::from_fn(|_| std::array::from_fn(|_| next())))
        .collect();
    let mut part = Part::new(id.into(), Solid::Box);
    part.surface = Some(serde_json::from_value(serde_json::json!(faces)).unwrap());
    part
}

fn add_dense_parts(model: &mut Model3d) {
    model
        .parts
        .extend([dense_part("Statue"), dense_part("Pedestal")]);
}

#[test]
fn edits_to_different_parts_are_merged_without_a_notice() {
    let (mut pair, id) = two_parts("desktop-collab-test");
    pair.guest_edit(|host| change(host, &id, |m| m.parts[0].at[0] = 12.));
    let stale = pair.next_submit();
    pair.owner_edit(|host| change(host, &id, |m| m.parts[1].color = "#102030".into()));
    pair.submit(stale);
    pair.exchange();

    pair.assert_same();
    let merged = scene(&pair.owner_host, &id);
    assert_eq!(merged.parts[0].at[0], 12.);
    assert_eq!(merged.parts[1].color, "#102030");
    assert_eq!(pair.notice(), None);
    assert!(pair.runtime.discarded_property_edit.is_none());
}

#[test]
fn undo_takes_back_only_the_authors_part() {
    let (mut pair, id) = two_parts("desktop-collab-test");
    pair.guest_edit(|host| change(host, &id, |m| m.parts[0].at[0] = 12.));
    pair.exchange();
    pair.owner_edit(|host| change(host, &id, |m| m.parts[1].bump = 3.));
    assert!(pair.runtime.request_undo(&mut pair.guest));
    pair.exchange_undo();

    pair.assert_same();
    let restored = scene(&pair.guest, &id);
    assert_eq!(restored.parts[0].at[0], 0.);
    assert_eq!(restored.parts[1].bump, 3.);
    assert_eq!(pair.notice(), None);

    // The owner's undo works the same way round.
    pair.guest_edit(|host| change(host, &id, |m| m.parts[0].bump = 2.));
    pair.exchange();
    let target = pair.owner.session.latest_own_undo_target().unwrap();
    let request = pair.owner.session.next_own_undo_request(target).unwrap();
    let output = (pair.owner.session)
        .request_own_undo(request, &mut pair.owner_host)
        .unwrap();
    pair.deliver(output);
    pair.assert_same();
    let restored = scene(&pair.guest, &id);
    assert_eq!(restored.parts[0].bump, 2.);
    assert_eq!(restored.parts[1].bump, 1.);
}

#[test]
fn a_conflict_in_another_field_can_be_reapplied_without_losing_scene_edits() {
    let (mut pair, id) = two_parts("desktop-collab-test");
    let rename = |host: &mut HeadlessCollabHost, name: &str| {
        let doc = &mut host.editor_state_mut().doc;
        let mut value = serde_json::to_value(&**doc).unwrap();
        value["children"][0]["name"] = name.into();
        **doc = serde_json::from_value(value).unwrap();
    };
    pair.guest_edit(|host| {
        change(host, &id, |m| m.parts[0].at[0] = 12.);
        rename(host, "Guest");
    });
    let lost = pair.next_submit();
    pair.owner_edit(|host| {
        change(host, &id, |m| {
            m.parts[0].at[0] = 40.;
            m.parts[1].bump = 3.;
        });
        rename(host, "Owner");
    });
    pair.submit(lost);
    assert_eq!(pair.notice(), Some(CollabNoticeKind::EditConflictDiscarded));

    let collab = &mut pair.guest.editor_state_mut().editor_ui.collab;
    collab.pending_action = Some(CollabUiAction::ReapplyDiscarded);
    assert!(pair.runtime.drain_ui_action(&mut pair.guest));
    pair.exchange();
    pair.assert_same();
    let merged = scene(&pair.owner_host, &id);
    assert_eq!(merged.parts[0].at[0], 12.);
    assert_eq!(merged.parts[1].bump, 3.);
}

#[test]
fn models_above_four_megabytes_travel_both_ways_and_can_be_undone() {
    let (mut pair, id) = two_parts(LARGE_SESSION);
    let outcome = pair.guest_edit(|host| change(host, &id, add_dense_parts));
    assert_eq!(outcome, LocalEditOutcome::Committed);
    let submit = pair.next_submit();
    let limits = submit
        .session_id()
        .edit_limits(op_collab::WireLimits::default());
    assert!(submit.encoded_len_with_limits(limits).unwrap() > 5_000_000);
    pair.submit(submit);
    pair.assert_same();
    assert_eq!(scene(&pair.owner_host, &id).parts.len(), 4);
    assert_eq!(pair.notice(), None);

    // The author is free to go on, with a small change to the large scene.
    pair.guest_edit(|host| turn(host, &id, 10.));
    let stale = pair.next_submit();
    pair.owner_edit(|host| change(host, &id, |m| m.parts[1].bump = 2.));
    pair.submit(stale);
    pair.exchange();
    pair.assert_same();
    let merged = scene(&pair.guest, &id);
    assert_eq!((merged.yaw, merged.parts[1].bump), (10., 2.));

    // Undo the turn, then the meshes themselves.
    for (yaw, parts) in [(32., 4), (32., 2)] {
        assert!(pair.runtime.request_undo(&mut pair.guest));
        pair.exchange_undo();
        pair.assert_same();
        let restored = scene(&pair.guest, &id);
        assert_eq!((restored.yaw, restored.parts.len()), (yaw, parts));
        assert_eq!(restored.parts[1].bump, 2.);
        assert_eq!(pair.notice(), None);
    }
    let phase = pair.guest.editor_state().editor_ui.collab.phase;
    assert_eq!(phase, CollabConnectionPhase::Active);
}

#[test]
fn a_large_commit_is_sent_as_one_shared_snapshot() {
    let (mut pair, id) = two_parts(LARGE_SESSION);
    pair.guest_edit(|host| change(host, &id, add_dense_parts));
    let submit = pair.next_submit();
    let output = (pair.owner.session)
        .accept_frame(pair.connection, submit, &mut pair.owner_host)
        .unwrap();
    let [OwnerEffect::Reply { message: first, .. }, OwnerEffect::Broadcast { message: second }] =
        output.effects.as_slice()
    else {
        panic!("unexpected effects: {:?}", output.effects);
    };
    assert!(matches!(first, CollabMessage::SubmitAccepted(_)));
    assert!(matches!(second, CollabMessage::Snapshot(_)));
}
