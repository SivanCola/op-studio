//! End-to-end drawing through native host events. No direct geometry writes.
use super::WidgetHostNative as Host;
use op_editor_core::{
    cad_2d::{CadTool, DraftError, Entity, Point},
    PenNodeExt, Tool,
};
use op_editor_ui::{
    widgets::{
        host_canvas_geometry::{canvas_region, toolbar_rect_for},
        Toolbar, ToolbarAction, ToolbarHit,
    },
    Point2D as P,
};

const W: f32 = 1440.;
const H: f32 = 900.;

fn click(host: &mut Host, at: P) {
    host.apply_cursor_move(at.x, at.y);
    host.apply_press(at.x, at.y, W, H);
    host.apply_release_with_viewport(W, H);
}

fn enter_mode(host: &mut Host) {
    let state = host.editor_state();
    let toolbar = Toolbar::for_editor(state);
    let rect = toolbar_rect_for(state);
    let at = (0..rect.size.y as i32)
        .map(|dy| rect.origin + P::new(rect.size.x * 0.5, dy as f32))
        .find(|p| toolbar.hit_test(rect, *p) == Some(ToolbarHit::Action(ToolbarAction::ToggleCad)))
        .unwrap();
    click(host, at + P::Y * 12.);
    assert_eq!(
        host.editor_state().cad.as_ref().unwrap().tool,
        CadTool::Line
    );
}

fn screen(host: &Host, p: Point) -> P {
    let state = host.editor_state();
    let board = state.cad.as_ref().unwrap().board(state).unwrap();
    let (x, y, _, _) = canvas_region(state, W, H);
    board.to_document(p).as_vec2() * state.viewport.zoom
        + P::new(x + state.viewport.pan_x, y + state.viewport.pan_y)
}

fn input(host: &mut Host, s: &str) {
    for c in s.chars() {
        assert!(host.apply_cad_key(&c.to_string()));
    }
    assert!(host.apply_cad_key("Enter"));
}

fn geometry(host: &Host) -> Vec<Entity> {
    let s = host.editor_state();
    s.cad
        .as_ref()
        .unwrap()
        .board(s)
        .unwrap()
        .features(s)
        .into_iter()
        .map(|f| f.geometry)
        .collect()
}

fn close(a: Point, b: Point) {
    assert!(a.distance(b) < 0.001, "{a} differs from {b}");
}

#[test]
fn cad_draw_snap_pan_save_reopen_and_continue() {
    for (start, dir, len, radius) in [
        (Point::ZERO, Point::X, 100., 10.),
        (Point::new(13., -6.), Point::Y, 80., 7.5),
    ] {
        let mut host = Host::new();
        let baseline = host.editor_state().document_revision();
        enter_mode(&mut host);
        let origin = screen(&host, start);
        click(&mut host, origin);
        let to = screen(&host, start + dir * 32.);
        host.apply_cursor_move(to.x, to.y);
        assert_eq!(host.editor_state().document_revision(), baseline);
        input(&mut host, &len.to_string());
        let [Entity::Line { start: a, end: b }] = geometry(&host)[..] else {
            panic!("missing line")
        };
        close(a, start);
        close(b, start + dir * len);
        host.apply_cad_key("c");
        let center = start + dir * len * 0.5;
        let mid = screen(&host, center) + P::new(3., -2.);
        click(&mut host, mid);
        input(&mut host, &radius.to_string());
        let Entity::Circle {
            center: actual,
            radius: r,
        } = geometry(&host)[1]
        else {
            panic!("missing circle")
        };
        close(actual, center);
        assert!((r - radius).abs() < 0.001);
        let text = serde_json::to_string(&*host.editor_state().doc).unwrap();
        assert!(host.apply_undo());
        assert_eq!(geometry(&host).len(), 1);
        assert!(host.apply_redo());
        assert_eq!(geometry(&host).len(), 2);
        assert!(host.apply_cad_key("l"));
        for sign in [-1., 1.] {
            if sign > 0. {
                host = Host::new();
                let doc = jian_ops_schema::load_str(&text).unwrap().value;
                host.install_open_document(doc, None, Some("cad.op".into()))
                    .unwrap();
                enter_mode(&mut host);
            }
            let expected = center + dir * sign * radius;
            let p = screen(&host, expected);
            let zoom = host.editor_state().viewport.zoom;
            host.apply_wheel(p.x, p.y, 285., W, H);
            assert_ne!(host.editor_state().viewport.zoom, zoom);
            let x = host.editor_state().viewport.pan_x;
            host.apply_pan_gesture(p.x, p.y, 22., -16., W, H);
            assert_ne!(host.editor_state().viewport.pan_x, x);
            let at = screen(&host, expected) + P::new(1., -3.);
            host.apply_cursor_move(at.x, at.y);
            assert!(host.editor_state().cad.as_ref().unwrap().pointer.is_some());
            click(&mut host, at);
            close(
                host.editor_state().cad.as_ref().unwrap().anchor.unwrap(),
                expected,
            );
            input(&mut host, "@5,20");
            let Entity::Line { start: a, end: b } = geometry(&host)[2] else {
                panic!("missing new line")
            };
            close(a, expected);
            close(b, expected + Point::new(5., 20.));
        }
    }
}

#[test]
fn cad_invalid_cancel_delete_and_normal_tools() {
    let mut host = Host::new();
    enter_mode(&mut host);
    let before = host.editor_state().document_revision();
    input(&mut host, "0,0");
    input(&mut host, "0");
    assert_eq!(
        host.editor_state().cad.as_ref().unwrap().error,
        Some(DraftError::Invalid)
    );
    assert!(host.apply_cad_key("Backspace"));
    assert!(host.apply_cad_key("Escape"));
    assert_eq!(host.editor_state().document_revision(), before);
    assert!(host.editor_state().cad.as_ref().unwrap().anchor.is_none());
    assert!(host.apply_cad_key("r"));
    input(&mut host, "-10,-5");
    input(&mut host, "@80,50");
    assert_eq!(geometry(&host).len(), 4);
    host.apply_cad_key("v");
    let side = screen(&host, Point::new(10., 45.));
    click(&mut host, side);
    assert_eq!(host.editor_state().selection_count(), 1);
    assert!(host.apply_delete());
    assert!(geometry(&host).is_empty());
    assert!(host.apply_undo());
    assert_eq!(geometry(&host).len(), 4);
    host.apply_cad_key("Escape");
    assert!(host.editor_state().cad.is_none());
    assert!(!host.apply_cad_key("1"));
    host.apply_set_tool(Tool::Rect);
    assert_eq!(host.editor_state().tool, Tool::Rect);
}

#[test]
fn cad_text_focus_and_regular_shortcuts_take_precedence() {
    let mut host = Host::new();
    enter_mode(&mut host);
    host.editor_state_mut().chat.focused = true;
    assert!(!host.apply_cad_key("c"));
    assert!(!host.apply_cad_key("9"));
    host.editor_state_mut().chat.focused = false;
    host.apply_set_tool(Tool::Text);
    assert!(host.editor_state().cad.is_none());
}

#[test]
fn cad_polyline_and_arc_keep_one_undo_step_after_reload() {
    let mut host = Host::new();
    enter_mode(&mut host);
    assert!(host.apply_cad_key("p"));
    let rev = host.editor_state().document_revision();
    for s in ["-20,0", "0,35", "30,15"] {
        input(&mut host, s);
    }
    assert_eq!(host.editor_state().document_revision(), rev);
    let start = screen(&host, Point::new(-20., 0.));
    click(&mut host, start + P::splat(1.));
    assert_eq!(geometry(&host).len(), 3);
    assert!(host.apply_cad_key("a"));
    for s in ["50,0", "60,10", "70,0"] {
        input(&mut host, s);
    }
    let doc = serde_json::to_string(&*host.editor_state().doc).unwrap();
    assert!(host.apply_undo());
    assert_eq!(geometry(&host).len(), 3);
    assert!(host.apply_undo());
    assert!(geometry(&host).is_empty());
    let mut fresh = Host::new();
    fresh
        .install_open_document(
            jian_ops_schema::load_str(&doc).unwrap().value,
            None,
            Some("arc.op".into()),
        )
        .unwrap();
    enter_mode(&mut fresh);
    let Entity::Arc(arc) = geometry(&fresh)[3] else {
        panic!()
    };
    close(arc.center, Point::new(60., 0.));
    close(arc.at(0.5), Point::new(60., 10.));
    let p = screen(&fresh, Point::new(60., 10.));
    click(&mut fresh, p + P::new(2., -1.));
    close(
        fresh.editor_state().cad.as_ref().unwrap().anchor.unwrap(),
        Point::new(60., 10.),
    );
}
#[test]
fn cad_offset_trim_extend_and_cancel_with_pointer_and_keyboard() {
    let mut host = Host::new();
    enter_mode(&mut host);
    let pick = |host: &mut Host, x, y| {
        let p = screen(host, Point::new(x, y));
        click(host, p);
        assert_eq!(host.editor_state().cad.as_ref().unwrap().error, None);
    };
    for s in ["0,0", "100,0"] {
        input(&mut host, s)
    }
    host.apply_cad_key("o");
    pick(&mut host, 15., 0.);
    host.apply_cad_key("9");
    pick(&mut host, 10., 20.);
    let Entity::Line { start, .. } = geometry(&host)[1] else {
        panic!()
    };
    close(start, Point::new(0., 9.));
    host.apply_cad_key("l");
    for s in ["40,-10", "40,30"] {
        input(&mut host, s)
    }
    host.apply_cad_key("t");
    pick(&mut host, 40., 20.);
    host.apply_cad_key("Escape");
    assert_eq!(host.editor_state().cad.as_ref().unwrap().edit_count(), 0);
    pick(&mut host, 40., 20.);
    pick(&mut host, 10., 0.);
    let Entity::Line { start, .. } = geometry(&host)[0] else {
        panic!()
    };
    close(start, Point::new(40., 0.));
    assert!(host.apply_undo());
    let Entity::Line { start, .. } = geometry(&host)[0] else {
        panic!()
    };
    close(start, Point::ZERO);
}

#[test]
fn cad_layer_ui_and_ime_keep_native_text_and_dashes() {
    let mut host = Host::new();
    enter_mode(&mut host);
    let (x, y, w, _) = canvas_region(host.editor_state(), W, H);
    let left = x + w * 0.5 + 24. - 244.;
    assert!(host.apply_cad_key("y"));
    click(&mut host, P::new(left + 60., y + 134.));
    assert!(host.editor_state().cad.as_ref().unwrap().layer.is_real());
    click(&mut host, P::new(left + 332., y + 206.));
    assert!(host.apply_cad_key("Escape"));
    input(&mut host, "0,0");
    input(&mut host, "45,0");
    assert_eq!(
        op_editor_core::cad_2d::dash_patterns(host.editor_state()).len(),
        1
    );
    assert!(host.apply_cad_key("n"));
    input(&mut host, "5,20");
    input(&mut host, "4.5");
    assert!(!host.apply_cad_key("m"));
    assert!(host.apply_ime_commit("图纸 A1"));
    assert_eq!(host.editor_state().text_edit_content(), Some("图纸 A1"));
    assert!(host.apply_escape());
    assert!(host.apply_cad_key("v"));
}

#[test]
fn cad_dimension_snaps_survive_reopen_and_source_deletion_is_visible() {
    let mut host = Host::new();
    enter_mode(&mut host);
    host.apply_cad_key("c");
    for s in ["6,6", "1.6", "74,6", "1.6"] {
        input(&mut host, s)
    }
    host.apply_cad_key("s");
    for x in [6., 74.] {
        let p = screen(&host, Point::new(x, 6.));
        click(&mut host, p + P::splat(0.8));
    }
    input(&mut host, "40,-10");
    let annotations = |h: &Host| {
        let s = h.editor_state();
        s.cad.as_ref().unwrap().board(s).unwrap().annotations(s)
    };
    assert_eq!(annotations(&host)[0].text, "68");
    let doc = serde_json::to_string(&*host.editor_state().doc).unwrap();
    let mut h = Host::new();
    h.install_open_document(
        jian_ops_schema::load_str(&doc).unwrap().value,
        None,
        Some("dimensions.op".into()),
    )
    .unwrap();
    enter_mode(&mut h);
    h.apply_cad_key("m");
    for p in ["75.6,6", "0,0", "@20,0"] {
        input(&mut h, p)
    }
    assert_eq!(annotations(&h)[0].text, "88");
    h.apply_cad_key("v");
    let p = screen(&h, Point::new(95.6, 6.));
    click(&mut h, p);
    assert!(h.apply_delete());
    assert!(annotations(&h)[0].failed);
    assert!(h.apply_undo());
    assert_eq!(annotations(&h)[0].text, "88");
}

#[test]
fn cad_part_selection_grid_invalid_resize_and_hole_deletion() {
    let mut host = Host::new();
    enter_mode(&mut host);
    host.apply_cad_key("r");
    input(&mut host, "0,0");
    input(&mut host, "80,50");
    assert!(host.apply_cad_key("F4"));
    let edge = screen(&host, Point::new(40., 50.));
    click(&mut host, edge);
    input(&mut host, "3");
    assert!(host.apply_cad_key("g"));
    input(&mut host, "2,2,6,6,3.2");
    let board = op_editor_core::cad_2d::Board::initial(host.editor_state());
    let read = |h: &Host| board.plate(h.editor_state()).unwrap().unwrap();
    let panel = read(&host);
    assert_eq!(panel.cuts.len(), 4);
    input(&mut host, "100,50,3");
    assert_eq!(read(&host).size().x, 100.);
    let before = host.editor_state().revision;
    input(&mut host, "10,50,3");
    assert_eq!(host.editor_state().revision, before);
    assert!(host.apply_undo());
    assert_eq!(read(&host).size().x, 80.);
    let hole = screen(&host, Point::new(7.6, 6.));
    click(&mut host, hole);
    assert!(host.apply_cad_key("Delete"));
    assert_eq!(read(&host).cuts.len(), 3);
    assert!(host.apply_undo());
    assert_eq!(read(&host).cuts[0].id, panel.cuts[0].id);
}

#[test]
fn cad_preview_uses_stable_picks_for_measurement_and_two_way_selection() {
    let mut h = Host::new();
    enter_mode(&mut h);
    h.apply_cad_key("r");
    input(&mut h, "0,0");
    input(&mut h, "80,50");
    h.apply_cad_key("F4");
    let edge = screen(&h, Point::new(40., 50.));
    click(&mut h, edge);
    input(&mut h, "3");
    h.apply_cad_key("g");
    input(&mut h, "2,2,6,6,3.2");
    let board = op_editor_core::cad_2d::Board::initial(h.editor_state());
    let p = board.plate(h.editor_state()).unwrap().unwrap();
    let before = h.editor_state().revision;
    let rect = canvas_region(h.editor_state(), W, H);
    // Top view, then the ruler. The right rail must stay put after a pick.
    for pos in [[1313., 224.], [1383., 224.], [1112., 443.], [1374., 443.]] {
        click(&mut h, P::from_array(pos));
        assert_eq!(canvas_region(h.editor_state(), W, H), rect);
    }
    assert_eq!(
        h.editor_state().cad.as_ref().unwrap().view.anchor,
        p.cuts[0].id
    );
    assert_eq!(h.editor_state().selection.anchor, p.cuts[1].id);
    assert_eq!(h.editor_state().revision, before);
    h.apply_cad_key("Delete");
    assert_eq!(
        board.plate(h.editor_state()).unwrap().unwrap().cuts.len(),
        3
    );
    assert!(h.apply_undo());
    let edge = screen(&h, Point::new(7.6, 44.));
    click(&mut h, edge);
    assert_eq!(h.editor_state().selection.anchor, p.cuts[2].id);
}

#[test]
fn cad_dxf_report_pages_can_be_reopened_without_editing_the_import() {
    let mut host = Host::new();
    enter_mode(&mut host);
    let unknown = (0..16)
        .map(|i| format!("0\nFOREIGN{i}\n"))
        .collect::<String>();
    let dxf = format!(
        "0\nSECTION\n2\nENTITIES\n0\nCIRCLE\n10\n1\n20\n2\n40\n3\n{unknown}0\nENDSEC\n0\nEOF\n"
    );
    let warnings = host.import_cad_dxf(&dxf).unwrap();
    let revision = host.editor_state().document_revision();
    let output = &host.editor_state().cad.as_ref().unwrap().output;
    assert_eq!(output.report_page, Some(0));
    let report = output.report.as_ref().unwrap();
    assert_eq!(report.details.len(), warnings.len());
    assert_eq!(report.skipped, 16);
    assert_eq!(report.objects, Some([1, 0, 0]));
    for key in ["ArrowRight", "ArrowRight", "ArrowRight"] {
        assert!(host.apply_cad_key(key));
    }
    assert_eq!(
        host.editor_state().cad.as_ref().unwrap().output.report_page,
        Some(2)
    );
    assert!(host.apply_cad_key("Escape"));
    assert!(host.apply_cad_key("F2"));
    let (x, y, w, _) = canvas_region(host.editor_state(), W, H);
    // The report is a full-width footer below the plot controls.
    click(&mut host, P::new(x + w * 0.5, y + 390.));
    assert_eq!(
        host.editor_state().cad.as_ref().unwrap().output.report_page,
        Some(0)
    );
    assert!(host.apply_cad_key("Enter"));
    assert_eq!(host.editor_state().document_revision(), revision);
    assert_eq!(geometry(&host).len(), 1);
    assert!(host.apply_undo());
}

#[test]
fn cad_toolbar_opens_files_layers_and_preview_without_drawing() {
    let mut h = Host::new();
    enter_mode(&mut h);
    let before = h.editor_state().revision;
    click(&mut h, P::new(965., 82.));
    assert!(h.editor_state().cad.as_ref().unwrap().output.open);
    click(&mut h, P::new(700., 341.));
    click(&mut h, P::new(868., 341.));
    click(&mut h, P::new(1000., 341.));
    let page = h.editor_state().cad.as_ref().unwrap().output.page;
    assert_eq!(page.paper_mm, [297., 420.]);
    assert_eq!(page.scale, 0.5);
    click(&mut h, P::new(1029., 82.));
    let cad = h.editor_state().cad.as_ref().unwrap();
    assert_eq!(cad.layer_page, Some(0));
    assert!(!cad.output.open);
    click(&mut h, P::new(1178., 82.));
    let cad = h.editor_state().cad.as_ref().unwrap();
    assert!(cad.view.open && cad.layer_page.is_none());
    click(&mut h, P::new(1243., 546.));
    let cad = h.editor_state().cad.as_ref().unwrap();
    assert!(cad.part.open);
    assert!(cad.anchor.is_none());
    assert_eq!(h.editor_state().revision, before);
}

#[test]
fn cad_dimension_fields_preserve_untouched_precision_and_support_tab() {
    let mut h = Host::new();
    enter_mode(&mut h);
    h.apply_cad_key("r");
    input(&mut h, "0,0");
    input(&mut h, "80.123456,50.98765");
    click(&mut h, P::new(1096., 82.));
    let edge = screen(&h, Point::new(40., 50.98765));
    click(&mut h, edge);
    input(&mut h, "3");
    let board = op_editor_core::cad_2d::Board::initial(h.editor_state());
    let read = |h: &Host| board.plate(h.editor_state()).unwrap().unwrap();
    let size = read(&h).size();
    click(&mut h, P::new(515., 415.));
    input(&mut h, "4.5");
    assert_eq!(read(&h).thickness, 4.5);
    close(read(&h).size(), size);
    assert!(h.apply_cad_key("Tab"));
    for key in ["9", "0", "Tab", "5", "2", ",", "3"] {
        assert!(h.apply_cad_key(key));
    }
    close(read(&h).size(), size);
    click(&mut h, P::new(435., 460.));
    close(read(&h).size(), Point::new(90., 52.));
    assert_eq!(read(&h).thickness, 3.);
    assert!(h.apply_undo());
    assert_eq!(read(&h).thickness, 4.5);
    close(read(&h).size(), size);
}

#[test]
fn cad_field_examples_stay_out_of_partial_edits() {
    let mut h = Host::new();
    enter_mode(&mut h);
    h.apply_cad_key("r");
    input(&mut h, "0,0");
    input(&mut h, "80,50");
    h.apply_cad_key("F4");
    let edge = screen(&h, Point::new(40., 50.));
    click(&mut h, edge);
    input(&mut h, "3");
    let before = h.editor_state().revision;
    click(&mut h, P::new(503., 255.));
    click(&mut h, P::new(517., 415.));
    input(&mut h, "5");
    let cad = h.editor_state().cad.as_ref().unwrap();
    assert!(cad.error.is_some());
    assert_eq!(h.editor_state().revision, before);
    click(&mut h, P::new(358., 415.));
    input(&mut h, "20,20");
    let cad = h.editor_state().cad.as_ref().unwrap();
    let part = cad
        .board(h.editor_state())
        .unwrap()
        .plate(h.editor_state())
        .unwrap()
        .unwrap();
    assert_eq!(part.cuts.len(), 1);
    assert!(cad.error.is_none());
    assert!(cad.part.focus.is_none());
}

fn linked_part(h: &Host) -> op_editor_core::cad_2d::Plate {
    let state = h.editor_state();
    let cad = state.cad.as_ref().unwrap();
    let board = cad.board(state).unwrap();
    board.plate(state).unwrap().unwrap()
}

fn open_sample(h: &mut Host, index: usize) {
    click(h, P::new(1258., 82.));
    assert!(h.editor_state().cad.as_ref().unwrap().examples);
    click(h, P::new(855., 225. + 64. * index as f32));
    let cad = h.editor_state().cad.as_ref().unwrap();
    assert!(cad.part.open && cad.view.open && !cad.examples);
    assert_eq!(cad.tool, CadTool::Select);
}

#[test]
fn cad_samples_are_editable_isolated_pages_with_resolved_links_and_closed_meshes() {
    let mut h = Host::new();
    enter_mode(&mut h);
    input(&mut h, "0,0");
    input(&mut h, "42,0");
    let original = h.editor_state().active_children().to_vec();
    let mut ids = std::collections::HashSet::new();
    for (index, cuts) in [4, 13, 70, 32, 2].into_iter().enumerate() {
        open_sample(&mut h, index);
        let state = h.editor_state();
        assert_eq!(state.ui.active_page_index, index + 1);
        let board = state.cad.as_ref().unwrap().board(state).unwrap();
        assert!(ids.insert(board.id.clone()));
        let dims = board.annotations(state);
        assert!(dims.len() >= 3 && dims.iter().all(|d| !d.failed));
        let plate = linked_part(&h);
        assert_eq!(plate.cuts.len(), cuts);
        assert!(plate.mesh().unwrap().checked_volume().unwrap() > 0.);
        let revision = state.document_revision();
        // Stage a one-millimetre thickness change without committing.
        click(&mut h, P::new(551., 415.));
        assert_eq!(h.editor_state().document_revision(), revision);
        click(&mut h, P::new(440., 461.));
        assert_eq!(linked_part(&h).thickness, plate.thickness + 1.);
        assert!(h.apply_undo());
        assert_eq!(linked_part(&h).thickness, plate.thickness);
    }
    let before = h.editor_state().viewport;
    open_sample(&mut h, 0);
    assert!(h.apply_undo());
    assert_eq!(h.editor_state().viewport, before);
    assert_eq!(linked_part(&h).cuts.len(), 2);
    assert!(h.apply_redo());
    assert_eq!(linked_part(&h).cuts.len(), 4);
    assert!(h.editor_state_mut().set_active_page(0));
    assert_eq!(h.editor_state().active_children(), original);
    assert!(h.editor_state().cad.is_none());
}

#[test]
fn cad_open_part_is_clean_and_width_step_updates_the_hole_spacing_without_keys() {
    let raw = include_str!("../../../../docs/examples/linked-panel.op");
    let mut h = Host::new();
    let doc = jian_ops_schema::load_str(raw).unwrap().value;
    h.install_open_document(doc.clone(), None, Some("plate.op".into()))
        .unwrap();
    h.fit_content_to_viewport(W, H);
    let cad = h.editor_state().cad.as_ref().unwrap();
    assert!(cad.view.open && cad.part.open);
    assert_eq!(*h.editor_state().doc, doc);
    click(&mut h, P::new(386., 415.));
    click(&mut h, P::new(440., 461.));
    let s = h.editor_state();
    let b = s.cad.as_ref().unwrap().board(s).unwrap();
    assert_eq!(linked_part(&h).size().x, 81.);
    assert!(b.annotations(s).iter().any(|d| d.text == "69"));
    // A second root must not capture a mixed design canvas.
    let mut mixed = doc;
    let mut other = mixed.children[0].clone();
    other.base_mut().id = "unrelated".into();
    other.children_mut().unwrap().clear();
    mixed.children.push(other);
    h.install_open_document(mixed, None, None).unwrap();
    assert!(h.editor_state().cad.is_none());
}

#[test]
fn cad_pointer_only_can_create_a_solid_and_apply_an_explicit_hole_example() {
    let mut h = Host::new();
    enter_mode(&mut h);
    click(&mut h, P::new(472., 82.));
    for point in [Point::ZERO, Point::new(80., 50.)] {
        let at = screen(&h, point);
        click(&mut h, at);
    }
    click(&mut h, P::new(1096., 82.));
    click(&mut h, P::new(412., 254.)); // Select all closed contours.
    click(&mut h, P::new(352., 408.)); // Explicit thickness example.
    click(&mut h, P::new(480., 408.));
    assert_eq!(linked_part(&h).thickness, 3.);
    click(&mut h, P::new(497., 255.));
    click(&mut h, P::new(360., 461.));
    assert_eq!(linked_part(&h).cuts.len(), 0);
    click(&mut h, P::new(442., 461.));
    assert_eq!(linked_part(&h).cuts.len(), 1);
    assert!(h.apply_undo());
    assert!(linked_part(&h).cuts.is_empty());
}
