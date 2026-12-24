use super::*;

fn run(s: &mut EditorState, ops: &str) {
    let (cmd, _) = s
        .cad_command(None, ops)
        .unwrap_or_else(|e| panic!("{ops}: {e}"));
    assert!(s.apply(cmd));
}
fn sheet(shape: &str) -> (EditorState, Board) {
    let mut state = EditorState::starter();
    state.cad_start();
    run(&mut state, shape);
    let b = Board::initial(&state);
    (state, b)
}
fn part(s: &EditorState) -> Plate {
    Board::initial(s).plate(s).unwrap().unwrap()
}
fn center(o: &Object) -> Point {
    let (a, b) = o.shape.bounds().unwrap();
    (a + b) * 0.5
}
fn panel() -> EditorState {
    let (mut s, b) =
        sheet("RECT 0,0 80,50; LAYER Notes; TEXT 0,60 4 Controller; LINE 0,25 80,25; LAYER 0");
    let outline = b.objects(&s)[0].id.clone();
    run(
        &mut s,
        &format!(
            "PLATE {} 3; GRID 2 2 6,6 3.2; LAYER Dims; DIMX 6,6 74,6 40,-8; DIMY 6,6 6,44 -8,25",
            outline.as_str()
        ),
    );
    s
}
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-7, "{a} vs {b}")
}
#[test]
fn duplicating_a_board_keeps_dimensions_and_openings_local_to_each_copy() {
    let mut s = panel();
    let original = Board::initial(&s);
    s.set_single_selection(original.id.clone());
    let id = s.duplicate_selected(&mut 500, 10.).unwrap();
    let copy = Board::initial(&s);
    assert_eq!(copy.id, id);
    let first = original.plate(&s).unwrap().unwrap();
    let second = copy.plate(&s).unwrap().unwrap();
    assert_ne!(first.outer.id, second.outer.id);
    assert_ne!(first.cuts[0].id, second.cuts[0].id);
    let (command, _) = s.cad_command(Some(id.as_str()), "SIZE 100 50 3").unwrap();
    assert!(s.apply(command));
    near(original.annotations(&s)[0].value, 68.);
    near(copy.annotations(&s)[0].value, 88.);
    near(original.plate(&s).unwrap().unwrap().size().x, 80.);
}

#[test]
fn resize_keeps_the_feature_ids_spacing_annotations_and_notes_through_reload_and_undo() {
    let mut s = panel();
    let b = Board::initial(&s);
    let p = part(&s);
    near(p.clearance.unwrap(), 4.4);
    near(p.area, 4000. - 4. * std::f64::consts::PI * 1.6 * 1.6);
    let before = (*s.doc).clone();
    let check = |s: &EditorState, w: f64| {
        let p2 = part(s);
        assert_eq!(p2.cuts.len(), 4);
        near(p2.size().x, w);
        for (i, cut) in p2.cuts.iter().enumerate() {
            assert_eq!(p.cuts[i].id, cut.id);
            near(center(cut).x, if i % 2 == 0 { 6. } else { w - 6. });
            near(center(cut).y, if i < 2 { 6. } else { 44. });
        }
        let dims = b.annotations(s);
        near(dims[0].value, w - 12.);
        near(dims[1].value, 38.);
        assert!(b
            .plot(s)
            .unwrap()
            .labels
            .iter()
            .any(|l| l.text == "Controller"));
        assert_eq!(b.objects(s).len(), 6);
    };
    check(&s, 80.);
    run(&mut s, "SIZE 100 50 3");
    check(&s, 100.);
    let text = serde_json::to_string(&*s.doc).unwrap();
    let reopened = EditorState::from_document(serde_json::from_str(&text).unwrap());
    check(&reopened, 100.);
    assert!(s.undo());
    assert_eq!(*s.doc, before);
    check(&s, 80.);
    assert!(s.redo());
    check(&s, 100.);
}

#[test]
fn rejects_open_crossing_partial_nested_and_tangent_profiles_without_changes() {
    for shape in [
        "LINE 0,0 80,50",
        "PLINE 0,0 80,0 80,50",
        "PLINE 0,0 80,50 0,50 80,0 CLOSE",
        "PLINE 0,0 10,0 5,0 5,20 0,20 CLOSE",
    ] {
        let (s, b) = sheet(shape);
        assert!(s
            .cad_command(None, &format!("PLATE {} 3", b.objects(&s)[0].id.as_str()))
            .is_err());
    }
    let s = panel();
    let before = (*s.doc).clone();
    let p = part(&s);
    for bad in [
        "SIZE 0 20 0",
        "SIZE 10 50 3",
        "WINDOW 6,6 10 9",
        "HOLE 40,1 2",
        "HOLE 9.2,6 3.2",
        "WINDOW 40,25 22 12; HOLE 40,25 1",
        "GRID 99999 99999 2,3 3.2",
        "SIZE 100 50 3; WINDOW 50,25 102 18",
    ] {
        assert!(s.cad_command(None, bad).is_err(), "{bad}");
        assert_eq!(*s.doc, before);
    }
    assert!(s
        .cad_command(None, &format!("DELETE {}", p.outer.id.as_str()))
        .is_err());
    assert!(s
        .cad_command(None, &format!("MOVE {} -5,0", p.cuts[0].id.as_str()))
        .is_err());
}

#[test]
fn a_concave_outline_rejects_an_opening_straddling_its_notch() {
    let (mut s, b) =
        sheet("PLINE 0,0 90,0 90,70 62,70 62,30 30,30 30,70 0,70 CLOSE; CIRCLE 14,35 4");
    let objs = b.objects(&s);
    run(
        &mut s,
        &format!(
            "PLATE {} 2 {}; WINDOW 74,40 12 32",
            objs[0].id.as_str(),
            objs[1].id.as_str()
        ),
    );
    assert!(s.cad_command(None, "WINDOW 45,30 55 10").is_err());
    assert!(s.cad_command(None, "HOLE 45,40 2").is_err());
    run(&mut s, "SIZE 120 70 4");
    near(center(&part(&s).cuts[1]).x, 104.);
    near(center(&part(&s).cuts[0]).x, 14.);
}

#[test]
fn rectangular_window_grid_symmetry_equal_steps_manual_detach_and_deletion() {
    let (mut s, b) = sheet("RECT -50,-30 50,30");
    let shell = b.objects(&s)[0].id.clone();
    run(
        &mut s,
        &format!(
            "PLATE {} 2; GRID 4 2 5,5 3; WINDOW 0,0 20 10",
            shell.as_str()
        ),
    );
    run(&mut s, "INSETS 8,6 4; SIZE 136 60 3");
    let p = part(&s);
    for i in 0..4 {
        near(center(&p.cuts[i]).x, -42. + 40. * i as f64);
        near(center(&p.cuts[i]).y, -24.);
    }
    near(center(&p.cuts[8]).x, 18.);
    let id = p.cuts[0].id.as_str();
    run(&mut s, &format!("MOVE {id} 5,0; SIZE 140 60 3"));
    near(center(&part(&s).cuts[0]).x, -37.);
    run(&mut s, &format!("DELETE {id}"));
    assert_eq!(part(&s).cuts.len(), 8);
    assert!(s.undo());
    assert_eq!(part(&s).cuts[0].id.as_str(), id);
    run(&mut s, "UNLINK");
    assert!(b.plate(&s).unwrap().is_none());
    assert_eq!(b.objects(&s).len(), 10);
}

#[test]
fn linked_mesh_is_closed_contains_real_openings_and_rebuilds_after_resize() {
    let mut s = panel();
    for w in [80, 100] {
        if w == 100 {
            run(&mut s, "SIZE 100 50 3")
        }
        let p = part(&s);
        let mesh = p.mesh().unwrap();
        assert_eq!(mesh.walls.len(), 5);
        assert!((mesh.checked_volume().unwrap() - p.area * 3.).abs() < 0.2);
        for (o, (id, _)) in p.cuts.iter().zip(mesh.walls.iter().skip(1)) {
            assert_eq!(&o.id, id);
            let at = center(o) - mesh.center;
            for face in mesh.faces.indices().chunks_exact(3) {
                let [a, b, c] = [face[0], face[1], face[2]].map(|i| {
                    let [x, y, _] = mesh.faces.positions()[i as usize];
                    Point::new(x.into(), y.into())
                });
                let signs = [(a, b), (b, c), (c, a)].map(|(u, v)| (v - u).perp_dot(at - u));
                assert!(
                    !signs.iter().all(|&x| x >= 0.) && !signs.iter().all(|&x| x <= 0.),
                    "face fills a through hole"
                );
            }
        }
    }
}

#[test]
fn dense_and_concave_mesh_volume_agrees_with_analytic_area() {
    for (shape, ops, n) in [
        ("RECT -20,-5 120,75", "GRID 14 8 5,5 5", 112),
        (
            "PLINE 0,0 105,0 105,39 70,39 70,68 0,68 CLOSE",
            "WINDOW 35,31 37 19; HOLE 63,61 5; HOLE 98,32 5",
            3,
        ),
        ("CIRCLE 10,10 20", "HOLE 10,10 12", 1),
    ] {
        let (mut state, b) = sheet(shape);
        let id = b.objects(&state)[0].id.clone();
        run(&mut state, &format!("PLATE {} 3; {ops}", id.as_str()));
        let p = part(&state);
        let mesh = p.mesh().unwrap();
        assert_eq!(mesh.walls.len(), n + 1);
        assert!((mesh.checked_volume().unwrap() / (p.area * p.thickness) - 1.).abs() < 0.002);
    }
}

#[test]
fn fabrication_exports_are_contour_only_and_follow_the_same_undo_step() {
    use crate::cad_2d::exchange::{FileAction, Plot};
    let mut state = panel();
    let inspect = |s: &EditorState, width: f64, count: usize| {
        let cut = s.cad_part_file(FileAction::Cut).unwrap();
        let plot = Plot::read_dxf(std::str::from_utf8(&cut.bytes).unwrap()).unwrap();
        assert_eq!(plot.graphics.len(), 1 + count);
        assert!(plot.warnings.is_empty() && plot.labels.is_empty());
        let (a, b) = plot.bounds().unwrap();
        near(b.x - a.x, width);
        let mesh = s.cad_part_file(FileAction::Stl).unwrap();
        let faces = u32::from_le_bytes(mesh.bytes[80..84].try_into().unwrap()) as usize;
        assert_eq!(mesh.bytes.len(), 84 + faces * 50);
        let x = mesh.bytes[84..]
            .chunks_exact(50)
            .flat_map(|face| face[12..48].chunks_exact(12))
            .map(|p| f32::from_le_bytes(p[..4].try_into().unwrap()))
            .fold(0., f32::max);
        near(2. * x as f64, width);
    };
    inspect(&state, 80., 4);
    run(&mut state, "SIZE 100 50 3; WINDOW 50,25 24 12");
    inspect(&state, 100., 5);
    assert!(state.undo());
    inspect(&state, 80., 4);
    run(&mut state, "UNLINK");
    assert!(state.cad_part_file(FileAction::Cut).is_err());
}

#[test]
fn hiding_a_linked_layer_keeps_material_and_locked_openings_cannot_move() {
    use crate::cad_2d::LayerAction;
    let (mut state, b) = sheet("RECT 0,0 80,50; LAYER Holes; CIRCLE 74,6 1.6");
    let objs = b.objects(&state);
    run(
        &mut state,
        &format!("PLATE {} 3 {}", objs[0].id.as_str(), objs[1].id.as_str()),
    );
    let layer = b.layers(&state)[0].id.clone();
    assert!(state.cad_layer(None, LayerAction::Visible(layer.clone()), 0));
    assert_eq!(b.objects(&state).len(), 1);
    assert_eq!(part(&state).cuts.len(), 1);
    assert!(state.cad_command(None, "SIZE 100 50 3").is_err());
    assert!(state.cad_layer(None, LayerAction::Visible(layer.clone()), 0));
    assert!(state.cad_layer(None, LayerAction::Lock(layer), 0));
    assert!(state.cad_command(None, "SIZE 100 50 3").is_err());
    assert_eq!(part(&state).size().x, 80.);
}
