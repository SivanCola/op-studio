use super::WidgetHostNative;
use op_editor_core::model3d::{Control3d, Model3d, Solid};
use op_editor_ui::widgets::{PropertyPanelAction, ToolbarAction};

#[test]
fn model3d_measure_clicks_and_escape_preserve_selection_and_history() {
    let mut host = WidgetHostNative::new();
    let (w, h) = (1440., 900.);
    host.last_viewport_w = w;
    host.last_viewport_h = h;
    assert!(host.dispatch_toolbar_action(ToolbarAction::Create3d));
    host.editor_state_mut().editor_ui.stage.tool = op_editor_core::model3d::StageTool::Measure;
    let before = host.editor_state().selection.clone();
    let past = host.editor_state().history.past.len();
    let revision = host.editor_state().document_revision();
    let (x, y, width, height) = host.canvas_region(w, h);
    assert_eq!(
        host.cursor_hint(x + width * 0.5, y + height * 0.5, w, h),
        super::CursorHint::Crosshair
    );
    for dx in [-35., 35.] {
        assert!(host.apply_cursor_move(x + width * 0.5 + dx, y + height * 0.5));
        assert!(host.editor_state().editor_ui.stage.ruler_pointer.is_some());
        host.apply_press(x + width * 0.5 + dx, y + height * 0.5, w, h);
        assert!(host.editor_state().editor_ui.stage.ruler_pointer.is_none());
        host.apply_release_with_viewport(w, h);
    }
    assert!(host.editor_state().stage_ruler().unwrap().end.is_some());
    host.apply_escape();
    assert!(host.editor_state().stage_active());
    assert!(host.editor_state().stage_ruler().is_none());
    host.apply_escape();
    assert!(!host.editor_state().stage_active());
    assert_eq!(host.editor_state().selection, before);
    assert_eq!(host.editor_state().history.past.len(), past);
    assert_eq!(host.editor_state().document_revision(), revision);
}

#[test]
fn model3d_toolbar_inspector_and_pointer_orbit() {
    let mut host = WidgetHostNative::new();
    let (w, h) = (1440., 900.);
    host.last_viewport_w = w;
    host.last_viewport_h = h;
    assert!(host.dispatch_toolbar_action(ToolbarAction::Create3d));
    let id = host.editor_state().selection.anchor.clone();
    let scene = host
        .layout_scene()
        .active_page()
        .unwrap()
        .find(id.as_str())
        .unwrap();
    assert_eq!(scene.widget.as_ref().unwrap().kind, "model3d");
    let b = scene.bounds;
    let (ox, oy, _, _) = host.canvas_region(w, h);
    let (x, y) = (
        ox + b.origin.x + b.size.x * 0.5,
        oy + b.origin.y + b.size.y * 0.5,
    );
    let old = host.editor_state().history.past.len();
    host.apply_property_action(PropertyPanelAction::Model3d(Control3d::Kind(
        Solid::Cylinder,
    )));
    assert_eq!(
        Model3d::read(host.editor_state().selected_node().unwrap())
            .unwrap()
            .parts[0]
            .kind,
        Solid::Cylinder
    );
    assert_eq!(host.editor_state().history.past.len(), old + 1);
    host.set_now_ms(1000);
    host.apply_press(x, y, w, h);
    host.apply_release_with_viewport(w, h);
    host.set_now_ms(1130);
    host.apply_press(x, y, w, h);
    assert!(host.editor_state().editor_ui.model_orbit.is_some());
    host.apply_cursor_move(x + 20., y + 16.);
    host.apply_release_with_viewport(w, h);
    let final_spec = Model3d::read(host.editor_state().selected_node().unwrap()).unwrap();
    assert_eq!(final_spec.yaw, 20.);
    assert_eq!(final_spec.pitch, 30.);
    assert!(host.editor_state().editor_ui.model_orbit.is_none());
}

#[test]
fn model3d_real_control_hits_create_a_scene_and_add_a_part() {
    use op_editor_ui::{
        widgets::{host_canvas_geometry::toolbar_rect_for, PropertyPanel, Toolbar, ToolbarHit},
        Point2D,
    };
    let mut host = WidgetHostNative::new();
    let (w, h) = (1440., 960.);
    let toolbar = Toolbar::for_editor(host.editor_state());
    let rect = toolbar_rect_for(host.editor_state());
    let x = rect.origin.x + rect.size.x * 0.5;
    let y = (0..rect.size.y as i32)
        .map(|dy| rect.origin.y + dy as f32)
        .find(|&y| {
            toolbar.hit_test(rect, Point2D::new(x, y))
                == Some(ToolbarHit::Action(ToolbarAction::Create3d))
        })
        .unwrap();
    host.apply_press(x, y + 9., w, h);
    host.apply_release_with_viewport(w, h);
    assert_eq!(
        host.editor_state().selected_node().and_then(Model3d::read),
        Some(Model3d::default())
    );
    let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
    let rail = host.property_rect(w, h);
    let point = (0..(h / 5.) as i32)
        .flat_map(|row| {
            (0..(rail.size.x / 7.) as i32).map(move |col| {
                Point2D::new(
                    rail.origin.x + col as f32 * 7.,
                    rail.origin.y + row as f32 * 5.,
                )
            })
        })
        .find(|&p| {
            panel.hit_test_action(rail, p) == Some(PropertyPanelAction::Model3d(Control3d::Add))
        })
        .unwrap();
    host.apply_press(point.x, point.y, w, h);
    host.apply_release_with_viewport(w, h);
    assert_eq!(
        host.editor_state()
            .selected_node()
            .and_then(Model3d::read)
            .unwrap()
            .parts
            .len(),
        2
    );
    if let Some(out) = std::env::var_os("OP_3D_CAPTURE") {
        let mut gpu = crate::WgpuDesktopRenderer::new_headless(w as u32, h as u32, 1.).unwrap();
        let pixels = gpu.paint_host_to_rgba8(&mut host).unwrap();
        std::fs::write(out, pixels).unwrap();
    }
}

#[test]
fn model3d_stage_group_part_visibility_lock_and_export_action() {
    use op_editor_core::model3d::Part;
    use op_editor_ui::widgets::{press_flow, LayerPanel, LayerPanelHit};
    let mut host = WidgetHostNative::new();
    let mut spec = Model3d::default();
    let mut roof = Part::new("飞檐".into(), Solid::Cone);
    roof.group = "塔身".into();
    spec.parts.push(roof);
    let state = host.editor_state_mut();
    let root = state.create_model_3d(spec, (300., 300.)).unwrap();
    let panel = LayerPanel::from_editor(state);
    let id = panel
        .items
        .iter()
        .find(|item| item.label == "飞檐")
        .unwrap()
        .node_id
        .clone();
    let group = panel
        .items
        .iter()
        .find(|item| item.label == "塔身")
        .unwrap()
        .node_id
        .clone();
    press_flow::apply_layer_panel_click(state, LayerPanelHit::Layer(id.clone()), 300, false);
    assert_eq!(state.selection.anchor, root);
    assert_eq!(state.stage_spec().unwrap().active, 1);
    assert!(LayerPanel::from_editor(state).is_row_selected(&id));
    press_flow::apply_layer_panel_click(state, LayerPanelHit::ToggleLocked(id), 500, false);
    assert!(!state.change_selected_model_3d(Control3d::Move(0, 1)));
    press_flow::apply_layer_panel_click(
        state,
        LayerPanelHit::ToggleHidden(group.clone()),
        600,
        false,
    );
    assert!(state.stage_spec().unwrap().parts[1].hidden);
    press_flow::apply_layer_panel_click(state, LayerPanelHit::ToggleCollapsed(group), 800, false);
    assert!(!LayerPanel::from_editor(state)
        .items
        .iter()
        .any(|item| item.label == "飞檐"));
    let past = state.history.past.len();
    host.apply_property_action(PropertyPanelAction::ExportGlb);
    assert_eq!(
        host.editor_state().editor_ui.pending_file_action,
        Some(op_editor_core::FileAction::ExportGlb)
    );
    assert_eq!(host.editor_state().history.past.len(), past);
}

#[test]
fn model3d_draw_optional_stage_fixture() {
    let (Some(file), Some(out)) = (
        std::env::var_os("OP_STAGE_FIXTURE"),
        std::env::var_os("OP_STAGE_CAPTURE"),
    ) else {
        return;
    };
    let s = std::fs::read_to_string(file).unwrap();
    let d = jian_ops_schema::load_str(&s).unwrap().value;
    let mut host = WidgetHostNative::new();
    host.install_open_document(d, None, Some("锁妖塔.op".into()))
        .unwrap();
    let state = host.editor_state_mut();
    let id = op_editor_core::NodeId::new("n1");
    state.set_single_selection(id);
    assert!(state.stage_spec().is_some());
    if let Some(name) = std::env::var_os("OP_STAGE_SHOW_MATERIAL") {
        let mut spec = state.stage_spec().unwrap();
        spec.active = spec
            .parts
            .iter()
            .position(|p| p.id == name.to_string_lossy())
            .unwrap();
        state.set_model_3d(&state.selection.anchor.clone(), &spec);
        state.editor_ui.stage.material_open = true;
        state.editor_ui.stage.tool = op_editor_core::model3d::StageTool::View;
    }
    let mut gpu = crate::WgpuDesktopRenderer::new_headless(1440, 900, 1.).unwrap();
    for (name, theme) in [
        ("dark", op_editor_core::ThemeMode::Dark),
        ("light", op_editor_core::ThemeMode::Light),
    ] {
        host.editor_state_mut().editor_ui.theme_mode = theme;
        let pixels = gpu.paint_host_to_rgba8(&mut host).unwrap();
        std::fs::write(std::path::Path::new(&out).with_extension(name), pixels).unwrap();
    }
}

#[test]
fn model3d_stage_inputs_undo_escape_and_restore_2d_tools() {
    use op_editor_core::{model3d::Field3d as F, PropertyFocus};
    use op_editor_ui::{
        widgets::{host_canvas_geometry as geom, PropertyPanel},
        Point2D,
    };
    let (w, h) = (1420., 900.);
    let mut host = WidgetHostNative::new();
    host.last_viewport_w = w;
    host.last_viewport_h = h;
    assert!(host.dispatch_toolbar_action(ToolbarAction::Create3d));
    assert!(geom::status_bar_rect(host.editor_state(), w, h).is_none());
    assert_eq!(
        geom::toolbar_rect_for(host.editor_state()).size,
        Point2D::ZERO
    );
    assert!(host.editor_state().composer_collapsed());
    let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
    let rail = host.property_rect(w, h);
    let points: Vec<_> = (0..82)
        .flat_map(|i| {
            (0..23)
                .map(move |j| rail.origin + Point2D::new(j as f32 * 10. + 4., i as f32 * 10. + 4.))
        })
        .collect();
    let locate = |f| {
        points
            .iter()
            .copied()
            .find(|&p| panel.hit_test(rail, p) == Some(PropertyFocus::Stage(f)))
            .unwrap()
    };
    assert!(points.iter().all(|&p| matches!(
        panel.hit_test(rail, p),
        None | Some(PropertyFocus::Stage(_))
    )));
    assert!(points.iter().all(|&p| !matches!(
        panel.hit_test_action(rail, p),
        Some(
            PropertyPanelAction::SetPropertyTab(_)
                | PropertyPanelAction::CreateComponent
                | PropertyPanelAction::OpenStage
        )
    )));
    let type_value = |host: &mut WidgetHostNative, f, value: &str| {
        let p = locate(f);
        host.apply_press(p.x, p.y, w, h);
        host.apply_release_with_viewport(w, h);
        assert_eq!(
            host.editor_state().ui.property_focus,
            Some(PropertyFocus::Stage(f))
        );
        host.apply_select_all();
        for c in value.chars() {
            host.apply_text(c);
        }
        host.commit_property_focus_if_any();
    };
    type_value(&mut host, F::Position(1), "-19.25");
    assert_eq!(
        host.editor_state().stage_spec().unwrap().parts[0].at,
        [0., -19.25, 0.]
    );
    assert!(host.editor_state_mut().undo());
    assert_eq!(
        host.editor_state().stage_spec().unwrap().parts[0].at,
        [0.; 3]
    );
    type_value(&mut host, F::Color, "1188FF");
    type_value(&mut host, F::Name, "飞檐");
    type_value(&mut host, F::Rotation(2), "32.5");
    type_value(&mut host, F::Size(0), "28");
    type_value(&mut host, F::Zoom, "126");
    let spec = host.editor_state().stage_spec().unwrap();
    let part = &spec.parts[0];
    assert_eq!(part.color, "#1188FF");
    assert_eq!(part.id, "飞檐");
    assert_eq!(part.rotate[2], 32.5);
    assert_eq!(part.size[0], 28.);
    assert_eq!(spec.zoom, 1.26);
    let point = locate(F::Size(0));
    host.apply_press(point.x, point.y, w, h);
    host.apply_release_with_viewport(w, h);
    host.apply_property_step(1.);
    assert_eq!(
        host.editor_state().stage_spec().unwrap().parts[0].size[0],
        29.
    );
    host.apply_escape();
    assert!(host.editor_state().ui.property_focus.is_none());
    assert!(host.editor_state().stage_active());
    host.apply_escape();
    assert!(!host.editor_state().stage_active());
    assert!(!host.editor_state().composer_collapsed());
    assert!(geom::toolbar_rect_for(host.editor_state()).size.x > 0.);
    assert!(geom::status_bar_rect(host.editor_state(), w, h).is_some());
    let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
    assert!(points
        .iter()
        .any(|&p| panel.hit_test(rail, p) == Some(PropertyFocus::PositionX)));
    assert!(points
        .iter()
        .any(|&p| panel.hit_test_action(rail, p) == Some(PropertyPanelAction::OpenStage)));
}

#[test]
fn model3d_collapsed_mesh_has_no_hidden_shape_targets() {
    use op_editor_ui::{widgets::PropertyPanel, Point2D};
    let spec = Model3d::parse(
        r#"{"parts":[{"id":"roof","kind":"cone","surface":[[[-0.5,0,0],[0.5,0,0],[0,0.5,0]]]}]}"#,
    )
    .unwrap();
    let mut host = WidgetHostNative::new();
    host.editor_state_mut()
        .create_model_3d(spec, (350., 300.))
        .unwrap();
    let rail = host.property_rect(1200., 900.);
    let probes = |host: &WidgetHostNative| {
        let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
        let mut kinds = std::collections::HashSet::new();
        for i in 0..82 {
            for j in 0..22 {
                let p = rail.origin + Point2D::new(5. + j as f32 * 10., 5. + i as f32 * 10.);
                if let Some(PropertyPanelAction::Model3d(Control3d::Kind(k))) =
                    panel.hit_test_action(rail, p)
                {
                    kinds.insert(k);
                }
            }
        }
        kinds.len()
    };
    assert_eq!(probes(&host), 0);
    let history = host.editor_state().history.past.len();
    host.apply_property_action(PropertyPanelAction::ToggleStageShapes);
    assert_eq!(probes(&host), 6);
    assert_eq!(history, host.editor_state().history.past.len());
    assert!(host.editor_state().stage_spec().unwrap().parts[0]
        .surface
        .is_some());
}

#[test]
fn model3d_create_and_edit_sculpt_profiles_in_inspector() {
    use op_editor_core::model3d::{Field3d, Finish};
    use op_editor_ui::widgets::{property_panel_commit, PropertyPanel};
    let mut host = WidgetHostNative::new();
    host.dispatch_toolbar_action(ToolbarAction::Create3d);
    for relief in [true, false] {
        host.apply_property_action(PropertyPanelAction::Model3d(Control3d::Sculpt(relief)));
        let original = host.editor_state().stage_spec().unwrap();
        let p = &original.parts[0];
        assert_eq!(p.finish, if relief { Finish::Stone } else { Finish::Gold });
        let surface = p.surface.as_ref().unwrap();
        assert_eq!(surface.sculpt, Some((relief, 1., 1.)));
        let focus = op_editor_core::PropertyFocus::Stage(if relief {
            Field3d::Depth
        } else {
            Field3d::Thickness
        });
        let panel = PropertyPanel::for_selection(host.editor_state()).unwrap();
        let field = property_panel_commit::property_focus_initial(focus, &panel);
        assert_eq!(field, "1");
        let state = host.editor_state_mut();
        state.ui.property_focus = Some(focus);
        state.ui.property_input.set_text("0.5");
        assert!(property_panel_commit::commit_property_focus(state));
        let changed = state.stage_spec().unwrap();
        let sculpt = changed.parts[0].surface.as_ref().unwrap();
        assert_ne!(surface.mesh.positions(), sculpt.mesh.positions());
        assert!(state.undo());
        assert_eq!(state.stage_spec().unwrap(), original);
        host.apply_property_action(PropertyPanelAction::ToggleStageMaterial);
        host.apply_property_action(PropertyPanelAction::Model3d(Control3d::FinishType(
            Finish::Iron,
        )));
        let iron = host.editor_state().stage_spec().unwrap();
        assert_eq!(iron.parts[0].finish, Finish::Iron);
        assert_eq!(iron.parts[0].surface, original.parts[0].surface);
    }
}

#[test]
fn model3d_rotation_updates_stage_and_inspector_before_pointer_up() {
    use op_editor_core::model3d::{AxisDrag, StageTool};
    use op_editor_ui::widgets::PropertyPanel;
    let mut host = WidgetHostNative::new();
    let m = Model3d::default();
    let state = host.editor_state_mut();
    state.create_model_3d(m.clone(), (400., 300.)).unwrap();
    let revision = state.document_revision();
    assert!(state.begin_axis(
        [800., 450.],
        AxisDrag {
            axis: 1,
            tool: StageTool::Rotate,
            direction: [1., 0.],
            initial: 0.,
            part: m.parts[0].id.clone(),
            units_per_pixel: 1.,
        },
        0.
    ));
    for i in 1..=20 {
        assert!(host.apply_cursor_move(800. + i as f32, 450.));
        assert_eq!(host.editor_state().document_revision(), revision);
    }
    let expected = host.editor_state().stage_spec().unwrap();
    let inspector = PropertyPanel::for_selection(host.editor_state()).unwrap();
    assert_eq!(expected.parts[0].rotate[1], 20.);
    assert_eq!(inspector.snapshot.model3d.as_ref(), Some(&expected));
    assert_eq!(
        Model3d::read(host.editor_state().selected_node().unwrap()),
        Some(m.clone())
    );
    assert!(host.apply_release_with_viewport(1440., 900.));
    assert_eq!(
        Model3d::read(host.editor_state().selected_node().unwrap()),
        Some(expected)
    );
    assert!(host.apply_undo());
    assert_eq!(host.editor_state().stage_spec(), Some(m));
}

#[test]
fn model3d_touch_cancel_drops_the_draft_without_a_history_write() {
    let mut host = WidgetHostNative::new();
    let state = host.editor_state_mut();
    let m = Model3d::default();
    let id = state.create_model_3d(m.clone(), (400., 300.)).unwrap();
    let before = state.history.past.len();
    assert!(state.begin_model_orbit(id, [750., 440.], None, 0.));
    assert!(host.apply_cursor_move(800., 460.));
    assert_ne!(host.editor_state().stage_spec().as_ref(), Some(&m));
    assert!(host.cancel_native_touch_gestures());
    assert_eq!(host.editor_state().stage_spec(), Some(m));
    assert!(host.editor_state().editor_ui.model_orbit.is_none());
    assert_eq!(host.editor_state().history.past.len(), before);
}

#[test]
fn model3d_import_does_not_inherit_a_capture_for_the_same_id_and_revision() {
    let mut host = WidgetHostNative::new();
    let mut new_state = op_editor_core::EditorState::starter();
    let spec = Model3d::default();
    let root = host
        .editor_state_mut()
        .create_model_3d(spec.clone(), (100., 100.))
        .unwrap();
    let new_root = new_state
        .create_model_3d(spec.clone(), (100., 100.))
        .unwrap();
    assert_eq!(root, new_root);
    assert!(host
        .editor_state_mut()
        .begin_model_orbit(root, [700., 450.], None, 0.));
    assert!(host.apply_cursor_move(730., 470.));
    assert_eq!(
        host.editor_state().document_revision(),
        new_state.document_revision()
    );
    assert!(host.install_imported_state(new_state));
    assert!(!host.editor_state_mut().finish_model_orbit());
    assert_eq!(host.editor_state().stage_spec(), Some(spec));
}
