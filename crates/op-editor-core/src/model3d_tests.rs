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
