use super::WidgetHostNative;
use jian_ops_schema::PenDocument;
use op_editor_core::{
    AuthenticatedCollabSession, CollabAvailability, CollabConnectionPathUi, CollabConnectionPhase,
    CollabInviteCode, CollabNoticeKind, CollabRelayRegion, CollabShareEndpoint, CollabUiRole,
    EditOrigin, PeerNamespace, Tool,
};
use op_editor_ui::widgets::{CollabPanel, TopBar, TOP_BAR_HEIGHT};
use op_editor_ui::{Point2D, Rect};

fn set_active_role(host: &mut WidgetHostNative, role: CollabUiRole) {
    assert!(host
        .editor_state_mut()
        .editor_ui
        .collab
        .set_authenticated_session(
            CollabConnectionPhase::Active,
            AuthenticatedCollabSession {
                session_name: "Test session".to_string(),
                role,
                share_endpoint: None,
            },
            Vec::new(),
        ));
}

fn document_with_rect(id: &str) -> PenDocument {
    serde_json::from_value(serde_json::json!({
        "version": "1.0",
        "children": [{
            "type": "rectangle",
            "id": id,
            "name": "Rect",
            "x": 0,
            "y": 0,
            "width": 10,
            "height": 10
        }]
    }))
    .expect("valid test document")
}

#[test]
fn owner_share_copy_queues_clipboard_text_in_the_pointer_event() {
    let endpoint = "192.168.1.8:43120";
    let mut host = WidgetHostNative::new();
    host.editor_state_mut().editor_ui.collab.availability = CollabAvailability::Ready;
    host.editor_state_mut().editor_ui.collab.panel.open = true;
    assert!(host
        .editor_state_mut()
        .editor_ui
        .collab
        .set_authenticated_session(
            CollabConnectionPhase::Active,
            AuthenticatedCollabSession {
                session_name: "Test".into(),
                role: CollabUiRole::Owner,
                share_endpoint: CollabShareEndpoint::new(endpoint),
            },
            Vec::new(),
        ));
    let viewport = Rect::xywh(0.0, 0.0, 1_000.0, 800.0);
    let topbar_rect = Rect::xywh(0.0, 0.0, viewport.size.x, TOP_BAR_HEIGHT);
    let topbar = TopBar::for_editor_ui(&host.editor_state().editor_ui);
    let panel = CollabPanel::for_editor_ui(&host.editor_state().editor_ui).unwrap();
    let panel_rect = panel.rect_at(
        topbar.collaboration_chip_rect_estimated(topbar_rect),
        viewport,
    );
    let copy = panel
        .share_endpoint_copy_rect(panel_rect)
        .expect("owner copy target");

    assert!(host.apply_press(
        copy.origin.x + copy.size.x / 2.0,
        copy.origin.y + copy.size.y / 2.0,
        viewport.size.x,
        viewport.size.y,
    ));
    assert_eq!(
        host.editor_state().chat.pending_copy_text.as_deref(),
        Some(endpoint)
    );
    assert!(host
        .editor_state()
        .editor_ui
        .collab
        .pending_action
        .is_none());
}

#[test]
fn owner_invite_copy_queues_clipboard_text_in_the_pointer_event() {
    let invite = "opc1_secret-route";
    let mut host = WidgetHostNative::new();
    host.editor_state_mut().editor_ui.collab.availability = CollabAvailability::Ready;
    host.editor_state_mut().editor_ui.collab.panel.open = true;
    assert!(host
        .editor_state_mut()
        .editor_ui
        .collab
        .set_authenticated_session(
            CollabConnectionPhase::Active,
            AuthenticatedCollabSession {
                session_name: "Test".into(),
                role: CollabUiRole::Owner,
                share_endpoint: None,
            },
            Vec::new(),
        ));
    host.editor_state_mut().editor_ui.collab.set_public_session(
        CollabInviteCode::new(invite),
        CollabConnectionPathUi::Relay {
            home_region: CollabRelayRegion::China,
        },
    );
    let viewport = Rect::xywh(0.0, 0.0, 1_000.0, 800.0);
    let topbar_rect = Rect::xywh(0.0, 0.0, viewport.size.x, TOP_BAR_HEIGHT);
    let topbar = TopBar::for_editor_ui(&host.editor_state().editor_ui);
    let panel = CollabPanel::for_editor_ui(&host.editor_state().editor_ui).unwrap();
    let panel_rect = panel.rect_at(
        topbar.collaboration_chip_rect_estimated(topbar_rect),
        viewport,
    );
    let copy = panel
        .invite_copy_rect(panel_rect)
        .expect("owner invite target");

    assert!(host.apply_press(
        copy.origin.x + copy.size.x / 2.0,
        copy.origin.y + copy.size.y / 2.0,
        viewport.size.x,
        viewport.size.y,
    ));
    assert_eq!(
        host.editor_state().chat.pending_copy_text.as_deref(),
        Some(invite)
    );
    assert!(host
        .editor_state()
        .editor_ui
        .collab
        .pending_action
        .is_none());
}

#[test]
fn supported_native_creation_paths_share_one_collaboration_allocator() {
    let mut host = WidgetHostNative::new();
    host.enable_collaboration_ids(PeerNamespace::try_from("peer-a").unwrap())
        .unwrap();
    set_active_role(&mut host, CollabUiRole::Editor);

    host.editor_state_mut().tool = Tool::Rect;
    let rect = host
        .create_node_for_active_tool(Point2D::new(10.0, 20.0))
        .expect("rectangle created");
    assert_eq!(rect.as_str(), "c_peer-a_0");

    host.editor_state_mut().set_single_selection(rect);
    assert!(host.apply_group());
    assert_eq!(host.editor_state().selection.anchor.as_str(), "c_peer-a_1");
    assert_eq!(host.collaboration_id_next_counter(), Some(2));
}

#[test]
fn a_viewer_consumes_no_ids_and_an_editor_may_duplicate() {
    let mut host = WidgetHostNative::new();
    host.enable_collaboration_ids(PeerNamespace::try_from("viewer").unwrap())
        .unwrap();
    set_active_role(&mut host, CollabUiRole::Viewer);
    host.editor_state_mut().tool = Tool::Rect;
    let before = host.editor_state().doc.clone();

    assert!(host
        .create_node_for_active_tool(Point2D::new(1.0, 2.0))
        .is_none());
    assert_eq!(&host.editor_state().doc, &before);
    assert_eq!(host.collaboration_id_next_counter(), Some(0));

    set_active_role(&mut host, CollabUiRole::Editor);
    let rect = host
        .create_node_for_active_tool(Point2D::new(1.0, 2.0))
        .expect("editor may create");
    host.editor_state_mut().set_single_selection(rect);
    assert!(host.apply_duplicate());
    assert_eq!(host.editor_state().selection.anchor.as_str(), "c_viewer_1");
    assert_eq!(host.collaboration_id_next_counter(), Some(2));
}

#[test]
fn exhausted_namespace_keeps_snapshot_readable_and_creation_atomic() {
    let mut host = WidgetHostNative::new();
    host.enable_collaboration_ids(PeerNamespace::try_from("peer").unwrap())
        .unwrap();
    set_active_role(&mut host, CollabUiRole::Editor);
    host.install_collaboration_document(
        document_with_rect("c_peer_18446744073709551615"),
        EditOrigin::Snapshot,
    )
    .unwrap();

    host.editor_state_mut().tool = Tool::Rect;
    let before = host.editor_state().doc.clone();
    assert!(host
        .create_node_for_active_tool(Point2D::new(10.0, 20.0))
        .is_none());
    assert_eq!(&host.editor_state().doc, &before);
    assert_eq!(host.collaboration_id_next_counter(), Some(u64::MAX));
    assert!(matches!(
        host.editor_state()
            .editor_ui
            .collab
            .notice
            .map(|notice| notice.kind),
        Some(CollabNoticeKind::Reject(
            op_editor_core::CollabRejectUiCode::ResourceLimit
        ))
    ));
}

#[test]
fn viewer_property_step_discards_draft_without_mutating_document() {
    let mut host = WidgetHostNative::new();
    *host.editor_state_mut().doc = document_with_rect("rect");
    host.editor_state_mut()
        .set_single_selection(op_editor_core::NodeId::new("rect"));
    set_active_role(&mut host, CollabUiRole::Viewer);
    host.editor_state_mut().ui.property_focus = Some(op_editor_core::PropertyFocus::PositionX);
    host.editor_state_mut().ui.property_input.set_text("10");
    host.editor_state_mut().ui.property_input_draft = "10".to_string();
    let before = host.editor_state().doc.clone();

    assert!(host.apply_property_step(1.0));
    assert_eq!(host.editor_state().doc, before);
    assert!(host.editor_state().ui.property_focus.is_none());
    assert!(matches!(
        host.editor_state()
            .editor_ui
            .collab
            .notice
            .map(|notice| notice.kind),
        Some(CollabNoticeKind::Reject(
            op_editor_core::CollabRejectUiCode::ReadOnly
        ))
    ));
}

fn assert_read_only_notice(host: &WidgetHostNative) {
    assert_eq!(
        host.editor_state()
            .editor_ui
            .collab
            .notice
            .map(|notice| notice.kind),
        Some(CollabNoticeKind::Reject(
            op_editor_core::CollabRejectUiCode::ReadOnly
        ))
    );
}

#[test]
fn a_viewer_cannot_start_a_pen_path() {
    let mut host = WidgetHostNative::new();
    host.enable_collaboration_ids(PeerNamespace::try_from("pen-viewer").unwrap())
        .unwrap();
    set_active_role(&mut host, CollabUiRole::Viewer);
    host.editor_state_mut().tool = Tool::Pen;
    let before = host.editor_state().doc.clone();
    let revision = host.editor_state().document_revision();

    assert!(host.apply_pen_tool_press(10.0, 10.0, 800.0, 600.0));
    assert!(host
        .create_node_for_active_tool(Point2D::new(20.0, 20.0))
        .is_none());

    assert_eq!(host.editor_state().doc, before);
    assert_eq!(host.editor_state().document_revision(), revision);
    assert!(host.editor_state().ui.pen_in_progress.is_none());
    assert_eq!(host.collaboration_id_next_counter(), Some(0));
    assert_read_only_notice(&host);
}

#[test]
fn members_who_may_edit_draw_with_the_pen_under_session_ids() {
    for role in [CollabUiRole::Owner, CollabUiRole::Editor] {
        let mut host = WidgetHostNative::new();
        host.enable_collaboration_ids(PeerNamespace::try_from("pen").unwrap())
            .unwrap();
        set_active_role(&mut host, role);
        let before = host.editor_state().active_children().len();
        host.editor_state_mut().tool = Tool::Pen;
        assert!(host.apply_pen_tool_press(10.0, 10.0, 800.0, 600.0));
        host.apply_pen_release();
        assert!(host.apply_pen_tool_press(40.0, 40.0, 800.0, 600.0));
        host.apply_pen_release();
        assert_eq!(host.apply_pen_enter(), Some(true));

        assert!(host.editor_state().ui.pen_in_progress.is_none(), "{role:?}");
        assert_eq!(host.editor_state().active_children().len(), before + 1);
        assert_eq!(host.collaboration_id_next_counter(), Some(1), "{role:?}");
        assert!(host.editor_state().editor_ui.collab.notice.is_none());
    }
}

#[test]
fn every_pen_mutation_sink_rechecks_a_viewer_after_a_standalone_start() {
    let mut host = WidgetHostNative::new();
    host.enable_collaboration_ids(PeerNamespace::try_from("race-viewer").unwrap())
        .unwrap();
    host.editor_state_mut().tool = Tool::Pen;
    assert!(host.apply_pen_tool_press(10.0, 10.0, 800.0, 600.0));
    host.apply_pen_release();
    assert!(host.apply_pen_tool_press(40.0, 40.0, 800.0, 600.0));

    set_active_role(&mut host, CollabUiRole::Viewer);
    let before = host.editor_state().doc.clone();
    let revision = host.editor_state().document_revision();
    let next_id = host.collaboration_id_next_counter();

    assert_eq!(host.apply_pen_cursor_move(80.0, 80.0), Some(true));
    assert!(host.apply_pen_tool_press(70.0, 70.0, 800.0, 600.0));
    assert!(host.apply_pen_backspace());
    assert_eq!(host.apply_pen_enter(), Some(true));
    host.apply_set_tool(Tool::Rect);
    assert_eq!(host.editor_state().tool, Tool::Pen);
    assert!(host.apply_pen_escape());

    assert_eq!(host.editor_state().doc, before);
    assert_eq!(host.editor_state().document_revision(), revision);
    assert_eq!(host.collaboration_id_next_counter(), next_id);
    assert!(host.editor_state().ui.pen_in_progress.is_some());
    assert_read_only_notice(&host);
}

#[test]
fn model3d_viewer_can_enter_and_measure_without_editing_the_shared_camera() {
    use op_editor_core::model3d::StageTool;
    use op_editor_ui::widgets::{PropertyPanelAction, ToolbarAction};

    let mut host = WidgetHostNative::new();
    let (w, h) = (1440., 900.);
    host.last_viewport_w = w;
    host.last_viewport_h = h;
    assert!(host.dispatch_toolbar_action(ToolbarAction::Create3d));
    assert!(host.editor_state_mut().close_stage());
    set_active_role(&mut host, CollabUiRole::Viewer);
    assert!(host.editor_state().model_3d_gate().is_err());
    host.apply_property_action(PropertyPanelAction::OpenStage);
    let before = host.editor_state().stage_spec().unwrap();
    let past = host.editor_state().history.past.len();
    let (x, y, width, height) = host.canvas_region(w, h);
    host.editor_state_mut().editor_ui.stage.tool = StageTool::Measure;
    for dx in [0., 30.] {
        host.apply_press(x + width * 0.5 + dx, y + height * 0.5, w, h);
        host.apply_release_with_viewport(w, h);
    }
    assert!(host.editor_state().stage_ruler().unwrap().end.is_some());
    host.apply_press(x + 10., y + 130., w, h);
    assert!(host.editor_state().editor_ui.model_orbit.is_none());
    host.apply_release_with_viewport(w, h);
    assert_eq!(host.editor_state().stage_spec().unwrap(), before);
    assert_eq!(host.editor_state().history.past.len(), past);
}

#[test]
fn creating_a_3d_layer_uses_session_ids_and_explains_a_refusal() {
    use op_editor_ui::widgets::ToolbarAction::Create3d;
    let mut host = WidgetHostNative::new();
    host.enable_collaboration_ids(PeerNamespace::try_from("peer-a").unwrap())
        .unwrap();
    set_active_role(&mut host, CollabUiRole::Viewer);
    let before = host.editor_state().doc.clone();
    host.dispatch_toolbar_action(Create3d);
    assert_eq!(&host.editor_state().doc, &before);
    let notice = host.editor_state().editor_ui.collab.notice.unwrap();
    assert_eq!(
        notice.kind,
        CollabNoticeKind::Reject(op_editor_core::CollabRejectUiCode::ReadOnly)
    );

    set_active_role(&mut host, CollabUiRole::Editor);
    assert!(host.dispatch_toolbar_action(Create3d));
    let id = host.editor_state().selection.anchor.clone();
    assert_eq!(id.as_str(), "c_peer-a_0");
    assert!(host.editor_state().model_editable(&id));
    assert!(!host.editor_state().model_view_only(&id));

    // Waiting for the previous edit blocks a new one without turning the
    // whole panel view-only.
    host.editor_state_mut().editor_ui.collab.pending_edit =
        op_editor_core::CollabPendingEditUi::Submitting;
    assert!(!host.editor_state().model_editable(&id));
    assert!(!host.editor_state().model_view_only(&id));
}

#[test]
fn cad_read_only_members_cannot_add_geometry() {
    let mut host = WidgetHostNative::new();
    let (write, _) = host
        .editor_state()
        .cad_command(None, "CIRCLE 6,6 1.6")
        .unwrap();
    set_active_role(&mut host, CollabUiRole::Viewer);
    assert!(host.editor_state().cad_inspect(None, 0).is_ok());
    assert!(host
        .editor_state()
        .cad_command(None, "CIRCLE 6,6 1.6")
        .is_err());
    assert!(!host.editor_state_mut().apply(write));
    host.editor_state_mut().cad_start();
    let before = (*host.editor_state().doc).clone();
    for text in ["1,2", "@30,0"] {
        for c in text.chars() {
            assert!(host.apply_cad_key(&c.to_string()));
        }
        assert!(host.apply_cad_key("Enter"));
    }
    assert_eq!(*host.editor_state().doc, before);
    assert_eq!(
        host.editor_state().cad.as_ref().unwrap().error,
        Some(op_editor_core::cad_2d::DraftError::ReadOnly)
    );
}
