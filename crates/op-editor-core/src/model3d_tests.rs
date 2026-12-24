use super::*;
#[test]
fn create_roundtrip_and_orbit_record_one_change_each() {
    let mut state = EditorState::starter();
    let node = state
        .create_model_3d(Model3d::default(), (500., 400.))
        .unwrap();
    assert_eq!(state.selection.anchor, node);
    assert_eq!(state.history.past.len(), 1);
    assert!(state.begin_model_orbit(node.clone(), [10., 30.], None, 0.));
    for i in 1..31 {
        assert!(state.move_model_orbit(10. + i as f32, 44.));
    }
    state.editor_ui.model_orbit = None;
    let scene = Model3d::read(state.selected_node().unwrap()).unwrap();
    assert_eq!(scene.yaw, 14.);
    assert_eq!(scene.pitch, 29.);
    assert_eq!(state.history.past.len(), 2);
    let raw = serde_json::to_string(&state.doc).unwrap();
    let reloaded = EditorState::from_document(jian_ops_schema::load_str(&raw).unwrap().value);
    assert_eq!(
        Model3d::read(walkers::find_node(reloaded.active_children(), &node).unwrap()),
        Some(scene.clone())
    );
    assert!(state.undo());
    assert_eq!(
        Model3d::read(state.selected_node().unwrap()),
        Some(Model3d::default())
    );
    assert!(state.redo());
    assert_eq!(Model3d::read(state.selected_node().unwrap()), Some(scene));
}
#[test]
fn edits_validate_and_protect_locked_nodes() {
    let mut s = EditorState::starter();
    let id = s.create_model_3d(Model3d::default(), (0., 0.)).unwrap();
    for c in [
        Control3d::Add,
        Control3d::Kind(Solid::Cone),
        Control3d::Move(0, 1),
        Control3d::Duplicate,
        Control3d::Remove,
    ] {
        assert!(s.change_selected_model_3d(c));
    }
    let mut m = Model3d::read(s.selected_node().unwrap()).unwrap();
    assert_eq!(m.parts.len(), 2);
    assert_eq!(m.parts[1].at[0], 74.);
    let raw = m.encode().unwrap();
    m.parts[1].id = m.parts[0].id.clone();
    assert!(!s.set_model_3d(&id, &m));
    walkers::find_node_mut(s.active_children_mut(), &id)
        .unwrap()
        .base_mut()
        .locked = Some(true);
    assert!(!s.change_selected_model_3d(Control3d::Spin));
    assert_eq!(
        s.selected_node().unwrap().base().explain.as_deref(),
        Some(raw.as_str())
    );
}

#[test]
fn reflectance_round_trip_and_invalid_field_rollback() {
    let mut state = EditorState::starter();
    state
        .create_model_3d(Model3d::default(), (400., 400.))
        .unwrap();
    for field in [
        Field3d::Specular,
        Field3d::Clearcoat,
        Field3d::CoatRoughness,
        Field3d::Sheen,
        Field3d::SheenRoughness,
        Field3d::Anisotropy,
    ] {
        assert!(state.edit_stage_field(field, "0.37"), "{field:?}");
        assert!(!state.edit_stage_field(field, "-0.5"));
        assert!(!state.edit_stage_field(field, "NaN"));
        let m = state.stage_spec().unwrap();
        assert_eq!(
            field.seed(&Model3d::parse(m.encode().unwrap().strip_prefix(PREFIX).unwrap()).unwrap()),
            "0.37"
        );
    }
}

#[test]
fn stage_preview_is_transient_and_commits_exactly_one_undoable_pose() {
    let mut state = EditorState::starter();
    let original = Model3d::default();
    let root = state
        .create_model_3d(original.clone(), (500., 400.))
        .unwrap();
    let revision = state.document_revision();
    let history = state.history.past.len();
    assert!(state.begin_model_orbit(root.clone(), [20., 30.], None, 0.));
    assert!(state.preview_model_orbit(21., 30.));
    assert!(state.finish_model_orbit());
    assert_eq!(state.history.past.len(), history);
    assert!(state.begin_model_orbit(root, [20., 30.], None, 0.));
    for i in 1..=30 {
        assert!(state.preview_model_orbit(20. + i as f32, 44.));
        assert_eq!(state.document_revision(), revision);
        assert_eq!(state.history.past.len(), history);
    }
    assert_eq!(
        Model3d::read(state.selected_node().unwrap()).unwrap(),
        original
    );
    let expected = state.stage_spec().unwrap();
    assert_eq!((expected.yaw, expected.pitch), (14., 29.));
    assert!(state.finish_model_orbit());
    assert!(!state.finish_model_orbit());
    assert_eq!(state.history.past.len(), history + 1);
    assert_ne!(state.document_revision(), revision);
    assert_eq!(state.stage_spec().unwrap(), expected);
    let json = serde_json::to_string(&state.doc).unwrap();
    let doc = jian_ops_schema::load_str(&json).unwrap().value;
    let node = walkers::find_node(&doc.children, &state.selection.anchor)
        .or_else(|| {
            doc.pages
                .as_ref()
                .and_then(|pages| walkers::find_node(&pages[0].children, &state.selection.anchor))
        })
        .unwrap();
    assert_eq!(Model3d::read(node).unwrap(), expected);
    assert!(state.undo());
    assert_eq!(state.stage_spec().unwrap(), original);
    assert!(state.redo());
    assert_eq!(state.stage_spec().unwrap(), expected);
}

#[test]
fn stale_or_locked_stage_capture_cannot_overwrite_an_edit() {
    let mut s = EditorState::starter();
    let id = s.create_model_3d(Model3d::default(), (0., 0.)).unwrap();
    let history = s.history.past.len();
    for lock in [false, true] {
        assert!(s.begin_model_orbit(id.clone(), [0., 0.], None, 0.));
        assert!(s.preview_model_orbit(40., 2.));
        if lock {
            walkers::find_node_mut(s.active_children_mut(), &id)
                .unwrap()
                .base_mut()
                .locked = Some(true);
        } else {
            s.mark_document_changed();
        }
        assert!(s.finish_model_orbit());
        assert_eq!(
            Model3d::read(s.selected_node().unwrap()).unwrap(),
            Model3d::default()
        );
        assert_eq!(s.history.past.len(), history);
    }
}

#[test]
fn inline_model_still_writes_through_while_the_pointer_moves() {
    let mut s = EditorState::starter();
    let id = s.create_model_3d(Model3d::default(), (0., 0.)).unwrap();
    assert!(s.close_stage());
    assert!(s.begin_model_orbit(id, [0., 0.], None, 0.));
    assert!(s.preview_model_orbit(20., 0.));
    assert_eq!(Model3d::read(s.selected_node().unwrap()).unwrap().yaw, 20.);
    assert!(s.finish_model_orbit());
}

#[test]
fn cached_pose_is_bound_to_one_page_revision_and_selection() {
    let mut state = EditorState::starter();
    let other = state.create_model_3d(Model3d::default(), (0., 0.)).unwrap();
    let id = state
        .create_model_3d(Model3d::default(), (400., 400.))
        .unwrap();
    let revision = state.document_revision();
    assert!(state.begin_model_orbit(id.clone(), [0., 0.], None, 0.));
    assert!(state.preview_model_orbit(20., 12.));
    let expected = state.stage_preview().unwrap().clone();
    assert!(state.finish_model_orbit());
    assert!(state.stage_preview().is_none());
    assert_eq!(state.stage_pose(), Some(&expected));
    let (node, raw) = state.model_pose_since(revision).unwrap();
    assert_eq!(node, id.as_str());
    assert_eq!(serde_json::from_str::<Model3d>(raw).unwrap(), expected);
    assert!(state.model_pose_since(state.document_revision()).is_none());
    state.set_single_selection(other);
    assert!(state.stage_pose().is_none());
    assert_eq!(state.stage_spec(), Some(Model3d::default()));
    state.set_single_selection(id);
    let mut fork = state.clone();
    let _ = fork.active_children_mut();
    assert!(fork.stage_pose().is_none());
    assert!(state.stage_pose().is_some());
    assert!(state.undo());
    assert!(state.stage_pose().is_none());
    assert_eq!(state.stage_spec(), Some(Model3d::default()));
    assert!(state.redo());
    assert_eq!(state.stage_spec(), Some(expected));
    state.mark_document_changed();
    assert!(state.stage_pose().is_none());
}

#[test]
fn model3d_full_detail_budget_counts_instances_and_hidden_surfaces() {
    let faces = vec![[0u32, 1, 2]; 64_000];
    let mesh: crate::model_surface::Surface = serde_json::from_value(serde_json::json!({
        "vertices": [[0,0,0], [0,0.5,0], [0.5,0,0]],
        "colors": [[30,30,30], [20,20,20], [40,40,40]],
        "faces": faces
    }))
    .unwrap();
    let mut spec = Model3d::default();
    spec.parts.clear();
    for i in 0..25 {
        let mut part = Part::new(format!("Layer {i}"), Solid::Box);
        part.surface = Some(mesh.clone());
        spec.parts.push(part);
    }
    assert_eq!(spec.parts.len() * 64_000, MAX_CUSTOM_TRIANGLES);
    spec.validate().unwrap();
    let mut extra = Part::new("Hidden".into(), Solid::Box);
    extra.hidden = true;
    extra.surface = Some(serde_json::from_str("[[[0,0,0],[0,0.5,0],[0.5,0,0]]]").unwrap());
    spec.parts.push(extra);
    assert!(spec.validate().unwrap_err().contains("custom triangles"));
}
