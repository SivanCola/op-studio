use super::PreviewSession;

#[test]
fn large_deck_starts_on_requested_slide_and_preserves_bounds_across_revisits() {
    let frames = (0..12).map(|index| serde_json::json!({
        "type":"frame", "id":format!("slide-{index}"), "x":index*350, "y":200,
        "width":300, "height":180, "children":[{"type":"rectangle", "id":format!("leaf-{index}"),"width":70,"height":20}]
    })).collect::<Vec<_>>();
    let source = serde_json::json!({"version":"1.0", "pages":[{"id":"empty","name":"Empty","children":[]},{"id":"slides","name":"Slides","children":frames}]});
    let mut state = op_editor_core::EditorState::from_document(
        jian_ops_schema::load_str(&source.to_string())
            .unwrap()
            .value,
    );
    state.ui.active_page_index = 1;
    let mut session = PreviewSession::enter_large_deck(
        &state,
        9,
        (800., 600.),
        op_pen_loader::layout_measure_backend(),
        crate::EDITOR_PREVIEW_CAPABILITIES,
        jian_ops_schema::motion::MotionPreference::Full,
        0,
    )
    .unwrap();
    let full = PreviewSession::enter(
        &state.doc,
        (800., 600.),
        &Default::default(),
        1,
        false,
        true,
        op_pen_loader::layout_measure_backend(),
        0,
    )
    .unwrap();
    for index in [9, 10, 11, 9, 0, 1, 4, 11] {
        let board = format!("slide-{index}");
        session.show_slide(&board, 100);
        assert_eq!(
            session.root_scene_rect(&board),
            full.root_scene_rect(&board)
        );
        assert_eq!(session.scene.active_page().unwrap().children.len(), 1);
        assert!(session.offstage.is_empty());
        assert!(session.slide_cache.is_some());
    }
    session.reset().unwrap();
    assert_eq!(session.framed_root().unwrap().0, "slide-11");
    session.show_slide("slide-0", 200);
    assert_eq!(session.framed_root().unwrap().0, "slide-0");
}

fn opacity(session: &PreviewSession, id: &str) -> f32 {
    session
        .overlay_runtime_state(&session.scene)
        .active_page()
        .unwrap()
        .find(id)
        .unwrap()
        .effective_opacity()
}

#[test]
fn slideshow_motion_is_scoped_and_restarts_only_on_board_changes() {
    let board = |id: &str| {
        serde_json::json!({
            "type":"frame","id":id,"width":200,"height":200,
            "children":[{"type":"rectangle","id":format!("{id}-title"),"width":100,"height":100,
                "animations":[{"trigger":"mount","durationMs":1000,"easing":"linear","keyframes":[
                    {"offset":0,"values":{"opacity":0}}, {"offset":1,"values":{"opacity":1}}
                ]}]}]
        })
    };
    let source = serde_json::json!({"version":"1.1","formatVersion":"1.1", "children":[board("first"),board("second")]});
    let doc = jian_ops_schema::load_str(&source.to_string())
        .unwrap()
        .value;
    let mut session = PreviewSession::enter(
        &doc,
        (400., 400.),
        &Default::default(),
        0,
        false,
        true,
        op_pen_loader::layout_measure_backend(),
        0,
    )
    .unwrap();
    session.show_slide("second", 0);
    assert_eq!(session.active_animation_track_count(), 1);
    assert!(session.root_scene_rect("first").is_some());
    session.pump(5000);
    session.show_slide("first", 5000);
    assert!(opacity(&session, "first-title") < 0.001);
    session.pump(5500);
    session.show_slide("first", 5500);
    assert!((opacity(&session, "first-title") - 0.5).abs() < 0.001);
    session.pump(6000);
    assert!(opacity(&session, "first-title") > 0.999);
    session.show_slide("second", 6000);
    assert!(opacity(&session, "second-title") < 0.001);
    assert_eq!(session.scene.active_page().unwrap().children.len(), 1);
}
