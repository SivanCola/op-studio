use super::*;
use crate::{command::EditorCommand, test_support::state_with, EditorState, NodeId};

const PANEL: &str = "RECT 0,0 @80,50
    CIRCLE 6,6 1.6; CIRCLE 74,6 1.6
    CIRCLE 6,44 1.6; CIRCLE 74,44 1.6";

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

#[test]
fn four_holes_survive_native_save_reload_and_canvas_scale_changes() {
    let drawing = Drawing::parse(PANEL).unwrap();
    for scale in [0.25, 1., 7., 11.7] {
        let doc = drawing.document(scale).unwrap();
        let bytes = serde_json::to_string(&doc).unwrap();
        let loaded = jian_ops_schema::load_str(&bytes).unwrap().value;
        let root = &loaded.children[0];
        let plane: Plane = serde_json::from_str(
            root.base()
                .explain
                .as_ref()
                .unwrap()
                .strip_prefix("op:cad ")
                .unwrap(),
        )
        .unwrap();
        assert_eq!(plane.version, 1);
        let parts = root.children().unwrap();
        assert_eq!(parts.len(), 5);
        assert!(matches!(parts[0], PenNode::Rectangle(_)));
        near(parts[0].width_px().unwrap() / plane.units_per_mm, 80.);
        near(parts[0].height_px().unwrap() / plane.units_per_mm, 50.);
        for (n, (x, y)) in parts[1..]
            .iter()
            .zip([(6., 6.), (74., 6.), (6., 44.), (74., 44.)])
        {
            assert!(matches!(n, PenNode::Ellipse(_)));
            let d = n.width_px().unwrap();
            near(n.height_px().unwrap(), d);
            near(d / plane.units_per_mm, 3.2);
            near(
                plane.top_left_mm[0] + (n.base().x.unwrap() + d / 2.) / plane.units_per_mm,
                x,
            );
            near(
                plane.top_left_mm[1] - (n.base().y.unwrap() + d / 2.) / plane.units_per_mm,
                y,
            );
        }
    }
}

#[test]
fn line_sequences_mix_relative_and_absolute_coordinates_without_losing_slope() {
    let d = Drawing::parse("# outline\nline -8,-4 @4,4 @4,-4 8,-4 8,0 # end").unwrap();
    assert_eq!(d.entities().len(), 4);
    assert_eq!(
        d.entities()[1],
        Shape::Curve(Entity::Line {
            start: DVec2::new(-4., 0.),
            end: DVec2::new(0., -4.)
        })
    );
    let doc = d.document(2.).unwrap();
    let edges = doc.children[0].children().unwrap();
    for (n, (dx, dy)) in edges
        .iter()
        .zip([(8., -8.), (8., 8.), (16., 0.), (0., -8.)])
    {
        let PenNode::Path(path) = n else {
            panic!("line should be editable")
        };
        let a = path.anchors.as_ref().unwrap();
        near(a[1].x - a[0].x, dx);
        near(a[1].y - a[0].y, dy);
    }
}

#[test]
fn rectangle_can_be_drawn_from_either_corner() {
    let a = Drawing::parse("RECT 5,10 -3.25,1")
        .unwrap()
        .document(2.)
        .unwrap();
    let b = Drawing::parse("RECT -3.25,1 @8.25,9")
        .unwrap()
        .document(2.)
        .unwrap();
    assert_eq!(a, b);
}

#[test]
fn reject_malformed_nonfinite_and_degenerate_input_with_source_location() {
    for bad in [
        "LINE 0,0 0,0",
        "RECT 0,0 0,7",
        "CIRCLE 1,2 0",
        "circle 0,0 -1",
        "CIRCLE 0,0 nan",
        "RECT 1,1 2,2 3,3",
        "LINE 0,1 1,2,3",
        "LINE @0,0 1,2",
        "LINE 1,2 1e309,0",
        "SPLINE 0,0 1,1",
        "CIRCLE 0,0 2 extra",
    ] {
        let message = Drawing::parse(&format!("# comment\nLINE 0,0 1,2; {bad}")).unwrap_err();
        assert!(message.contains("line 2, command 2"), "{bad} — {message}");
    }
    assert!(Drawing::parse("# no entities").is_err());
    assert!(Drawing::default().document(1.).is_err());
    let d = Drawing::parse(PANEL).unwrap();
    for s in [0., -1., f64::INFINITY, f64::NAN, 1e-300, 1e300] {
        assert!(d.document(s).is_err());
    }
}

#[test]
fn huge_offsets_are_rebased_before_rendering_and_collapsed_geometry_is_rejected() {
    let d = Drawing::parse("RECT 1000000000,-1000000000 @100,50").unwrap();
    near(
        d.document(1.).unwrap().children[0].children().unwrap()[0]
            .width_px()
            .unwrap(),
        100.,
    );
    let collapsed = Drawing::parse("LINE 0,0 1000000000,0; CIRCLE 990000000,0 0.0001").unwrap();
    assert!(collapsed.document(1.).is_err());
}

#[test]
fn authored_geometry_participates_in_normal_editor_history() {
    let mut state = state_with(vec![]);
    let doc = Drawing::parse(PANEL).unwrap().document(2.).unwrap();
    assert!(state.apply(EditorCommand::InsertSubtree {
        nodes: doc.children,
        parent_id: NodeId::NONE,
        page_id: None
    }));
    assert_eq!(state.active_children()[0].children().unwrap().len(), 5);
    assert!(state.apply(EditorCommand::Undo));
    assert!(state.active_children().is_empty());
    assert!(state.apply(EditorCommand::Redo));
    assert_eq!(state.active_children()[0].children().unwrap().len(), 5);
}

fn crossings(a: Entity, b: Entity) -> Vec<Point> {
    let mut points = Vec::new();
    a.intersections(b, |p| points.push(p));
    points
}

fn segment(x: f64, y: f64) -> Entity {
    Entity::Line {
        start: Point::new(x, 0.),
        end: Point::new(y, 0.),
    }
}

#[test]
fn finite_intersections_handle_tangency_separation_and_reversed_segments() {
    let circle = |x, y| Entity::Circle {
        center: Point::new(x, y),
        radius: 10.,
    };
    let line = segment(0., 100.);
    assert_eq!(
        crossings(line, circle(50., 0.)),
        [Point::new(40., 0.), Point::new(60., 0.)]
    );
    assert_eq!(crossings(circle(50., 10.), line), [Point::new(50., 0.)]);
    assert!(crossings(line, circle(50., 10.001)).is_empty());
    assert!(crossings(line, circle(120., 0.)).is_empty());
    assert_eq!(
        crossings(circle(110., 0.), segment(100., 0.)),
        [Point::new(100., 0.)]
    );
    let v = Entity::Line {
        start: Point::new(20., -3.),
        end: Point::new(20., 7.),
    };
    assert_eq!(crossings(line, v), [Point::new(20., 0.)]);
    assert!(crossings(line, segment(10., 20.)).is_empty());
    assert!(crossings(v, segment(22., 30.)).is_empty());
    assert_eq!(
        crossings(circle(0., 0.), circle(20., 0.)),
        [Point::new(10., 0.)]
    );
    assert_eq!(crossings(circle(0., 0.), circle(16., 0.)).len(), 2);
    assert!(crossings(circle(2., 0.), circle(2., 0.)).is_empty());
}

fn enter(s: &mut EditorState, text: &str) -> bool {
    s.cad.as_mut().unwrap().input = text.into();
    s.cad_confirm(None, None, 0)
}

#[test]
fn cad_first_shape_is_atomic_and_undo_preserves_the_original_starter() {
    let mut s = EditorState::starter();
    let before = (*s.doc).clone();
    let rev = s.document_revision();
    s.cad_start();
    assert!(enter(&mut s, "2.5,-1"));
    for input in ["0", "-1", "1e500", "2.5,-1", "4,", "5<"] {
        assert!(!enter(&mut s, input));
        assert_eq!(s.cad.as_ref().unwrap().anchor, Some(Point::new(2.5, -1.)));
    }
    assert_eq!(rev, s.document_revision());
    assert_eq!(*s.doc, before);
    assert!(enter(&mut s, "80<90"));
    let board = s.cad.as_ref().unwrap().board(&s).unwrap();
    let after = (*s.doc).clone();
    assert_eq!(
        board.features(&s)[0].geometry,
        Entity::Line {
            start: Point::new(2.5, -1.),
            end: Point::new(2.5, 79.)
        }
    );
    assert_eq!(s.active_children().len(), 1);
    assert!(s.undo());
    assert_eq!(*s.doc, before);
    assert!(!s.cad.as_ref().unwrap().board(&s).unwrap().id.is_real());
    assert!(s.redo());
    assert_eq!(*s.doc, after);
    assert_eq!(s.cad.as_ref().unwrap().board(&s).unwrap().id, board.id);
}

#[test]
fn cad_can_share_a_page_with_an_unrelated_empty_frame() {
    let other = crate::test_support::frame("user-frame", "Original", 50., 55., 300., 200., vec![]);
    let mut state = state_with(vec![other.clone()]);
    state.cad_start();
    assert!(enter(&mut state, "0,0"));
    assert!(enter(&mut state, "@20,-10"));
    assert_eq!(state.active_children()[0], other);
    assert_eq!(state.active_children().len(), 2);
    assert_eq!(
        state
            .cad
            .as_ref()
            .unwrap()
            .board(&state)
            .unwrap()
            .features(&state)
            .len(),
        1
    );
}

#[test]
fn snap_candidates_follow_live_moves_and_exclude_hidden_stretched_or_removed_objects() {
    let mut state = state_with(
        Drawing::parse("CIRCLE 50,50 2")
            .unwrap()
            .document(4.)
            .unwrap()
            .children,
    );
    let b = Board::initial(&state);
    let id = b.features(&state)[0].id.clone();
    let snap = |s: &EditorState, p| geometry::snap_at(&b.features(s), p, 0.2, None);
    let old = Point::splat(50.);
    assert_eq!(snap(&state, old).unwrap().kind, SnapKind::Center);
    let n = state.node_mut(&id).unwrap();
    n.base_mut().x = Some(n.base().x.unwrap() + 40.);
    assert_eq!(snap(&state, old), None);
    let new = old + Point::new(10., 0.);
    assert_eq!(snap(&state, new).unwrap().at, new);
    state.node_mut(&id).unwrap().base_mut().visible = Some(false);
    assert!(b.features(&state).is_empty());
    let n = state.node_mut(&id).unwrap();
    n.base_mut().visible = Some(true);
    n.set_height_px(22.);
    assert!(b.features(&state).is_empty());
    state.node_mut(&id).unwrap().set_height_px(16.);
    state.set_single_selection(id);
    assert!(state.apply(EditorCommand::DeleteSelected));
    assert!(b.features(&state).is_empty());
}

#[test]
fn cad_ortho_chain_snap_aperture_and_numeric_override() {
    let mut s = state_with(
        Drawing::parse("LINE 0,0 100,0")
            .unwrap()
            .document(4.)
            .unwrap()
            .children,
    );
    s.cad_start();
    let b = Board::initial(&s);
    for zoom in [0.5_f32, 1., 2., 8.] {
        s.viewport.zoom = zoom;
        for (dx, kind) in [(0., SnapKind::Endpoint), (50., SnapKind::Midpoint)] {
            let cad = s.cad.as_ref().unwrap();
            let at = b.to_document(Point::new(dx, 0.));
            let hit = |dy| {
                cad.preview(&s, &b, Some(at + Point::Y * dy / (zoom as f64)))
                    .unwrap()
            };
            assert_eq!(hit(8.).snap.unwrap().kind, kind);
            assert!(hit(10.).snap.is_none());
        }
    }
    let cad = s.cad.as_mut().unwrap();
    cad.ortho = true;
    cad.chain = true;
    assert!(enter(&mut s, "1,1"));
    assert!(s.cad_confirm(None, Some(b.to_document(Point::new(21., 2.))), 0));
    assert_eq!(s.cad.as_ref().unwrap().anchor, Some(Point::new(21., 1.)));
    assert!(enter(&mut s, "@3,4"));
    assert_eq!(s.cad.as_ref().unwrap().anchor, Some(Point::new(24., 5.)));
}

#[test]
fn arc_round_trip_rejects_modified_controls_and_filters_supporting_circle() {
    let mut s = EditorState::starter();
    s.cad_start();
    s.cad.as_mut().unwrap().set_tool(CadTool::Arc);
    assert!(enter(&mut s, "-10,0"));
    assert!(enter(&mut s, "0,10"));
    assert!(!enter(&mut s, "10,20"));
    assert!(enter(&mut s, "10,0"));
    let b = Board::initial(&s);
    let arc = b.features(&s)[0].geometry;
    let Entity::Arc(a) = arc else { panic!() };
    near(a.sweep, -std::f64::consts::PI);
    near(a.radius, 10.);
    let hits = crossings(
        arc,
        Entity::Line {
            start: Point::new(0., -15.),
            end: Point::new(0., 15.),
        },
    );
    assert_eq!(hits.len(), 1);
    near(hits[0].y, 10.);
    near(arc.distance_squared(Point::new(0., -10.)), 200.);
    let root = &mut s.active_children_mut()[0];
    let child = &mut root.children_mut().unwrap()[0];
    let PenNode::Path(path) = child else { panic!() };
    path.anchors.as_mut().unwrap()[0]
        .handle_out
        .as_mut()
        .unwrap()
        .x += 0.1;
    assert!(b.features(&s).is_empty());
}

#[test]
fn projection_snaps_are_finite_and_tangents_are_analytic() {
    let f = |geometry| Feature {
        id: NodeId::new("x"),
        locked: false,
        geometry,
    };
    let segment = f(Entity::Line {
        start: Point::ZERO,
        end: Point::new(12., 0.),
    });
    let anchor = Point::new(4., 8.);
    let target = Point::new(4., 0.);
    let snap =
        geometry::snap_at(std::slice::from_ref(&segment), target, 0.1, Some(anchor)).unwrap();
    assert_eq!(snap.kind, SnapKind::Perpendicular);
    assert!(geometry::snap_at(
        &[segment],
        Point::new(-4., 0.),
        0.1,
        Some(Point::new(-4., 8.))
    )
    .is_none());
    let circle = f(Entity::Circle {
        center: Point::ZERO,
        radius: 3.,
    });
    for y in [2.4, -2.4] {
        let snap = geometry::snap_at(
            std::slice::from_ref(&circle),
            Point::new(1.8, y),
            0.01,
            Some(Point::new(5., 0.)),
        )
        .unwrap();
        assert_eq!(snap.kind, SnapKind::Tangent);
        near(snap.at.dot(snap.at - Point::new(5., 0.)), 0.);
    }
    assert!(geometry::snap_at(&[circle], Point::new(1.8, 2.4), 0.01, Some(Point::ZERO)).is_none());
}

fn setup(text: &str) -> EditorState {
    let doc = Drawing::parse(text).unwrap().document(4.).unwrap();
    let mut s = state_with(doc.children.to_vec());
    s.cad_start();
    s
}
fn edits(s: &mut EditorState, kind: Edit, inputs: &[&str]) -> bool {
    s.cad.as_mut().unwrap().set_tool(CadTool::Modify(kind));
    inputs.iter().all(|text| enter(s, text))
}
#[test]
fn trim_removes_middle_keeps_both_tails_and_undo_restores_one_id() {
    let mut s = setup("LINE 0,0 100,0; CIRCLE 50,0 10");
    let b = Board::initial(&s);
    let before = (*s.doc).clone();
    assert!(edits(&mut s, Edit::Trim, &["50,10", "50,0"]));
    let f = b.features(&s);
    assert_eq!(f.len(), 3);
    let (Entity::Line { end, .. }, Entity::Line { start, .. }) = (f[0].geometry, f[2].geometry)
    else {
        panic!()
    };
    near(end.x, 40.);
    near(start.x, 60.);
    assert_ne!(f[0].id, f[2].id);
    assert!(s.apply(EditorCommand::Undo));
    assert_eq!(*s.doc, before);
    assert!(edits(&mut s, Edit::Trim, &["10,0", "50,10"]));
    let Entity::Arc(a) = b.features(&s)[1].geometry else {
        panic!()
    };
    near(a.at(0.5).y, -10.);
}
#[test]
fn corner_size_is_atomic_and_round_join_is_tangent() {
    for kind in [Edit::Fillet, Edit::Chamfer] {
        let mut s = setup("LINE 0,40 0,0 40,0");
        let b = Board::initial(&s);
        let before = (*s.doc).clone();
        assert!(!edits(&mut s, kind, &["0,20", "25,0", "50"]));
        assert_eq!(*s.doc, before);
        assert!(enter(&mut s, "5"));
        let f = b.features(&s);
        assert_eq!(f.len(), 3);
        let Entity::Line { end, .. } = f[0].geometry else {
            panic!()
        };
        near(end.y, 5.);
        match f[2].geometry {
            Entity::Arc(a) => {
                assert_eq!(kind, Edit::Fillet);
                near(a.radius, 5.);
                near(a.center.distance(Point::splat(5.)), 0.);
            }
            Entity::Line { start, end } => {
                assert_eq!(kind, Edit::Chamfer);
                near(start.distance(end), 50f64.sqrt());
            }
            _ => panic!(),
        }
        assert!(s.apply(EditorCommand::Undo));
        assert_eq!(*s.doc, before);
    }
}
#[test]
fn edit_open_floor_plan_and_transform_closed_polyline() {
    let mut s = setup("LINE 0,0 60,0; LINE 85,-5 85,25; PLINE 0,40 20,40 20,60 0,60 CLOSE");
    let b = Board::initial(&s);
    assert!(edits(&mut s, Edit::Extend, &["85,15", "56,0"]));
    assert!(edits(&mut s, Edit::Offset, &["25,0", "10"]));
    assert!(edits(&mut s, Edit::Copy, &["25,10", "0,0", "@0,7"]));
    assert!(edits(&mut s, Edit::Move, &["25,17", "0,0", "@0,4"]));
    let f = b.features(&s);
    let Entity::Line { end, .. } = f.last().unwrap().geometry else {
        panic!()
    };
    near(end.x, 85.);
    near(end.y, 21.);
    assert!(!edits(&mut s, Edit::Offset, &["10,40", "11"]));
    assert!(edits(&mut s, Edit::Offset, &["10,40", "4"]));
    assert!(edits(&mut s, Edit::Rotate, &["10,44", "0,0", "90"]));
    assert!(edits(&mut s, Edit::Mirror, &["-44,10", "0,0", "0,10"]));
    let objects = b.objects(&s);
    assert_eq!(objects.len(), 6);
    let (lo, hi) = objects.last().unwrap().shape.bounds().unwrap();
    near(lo.distance(Point::new(44., 4.)), 0.);
    near(hi.distance(Point::new(56., 16.)), 0.);
}

#[test]
fn layers_follow_native_locks_and_transfer_preserves_geometry_and_id() {
    let mut s = setup("LINE 0,0 30,0");
    let b = Board::initial(&s);
    let id = b.features(&s)[0].id.clone();
    assert!(s.cad_layer(None, LayerAction::New("Axes".into()), 0));
    let layer = s.cad.as_ref().unwrap().layer.clone();
    let style = Style {
        color: "#c01837".into(),
        width: 0.35,
        line_type: LineType::Center,
    };
    assert!(s.cad_layer(None, LayerAction::Style(layer.clone(), style), 0));
    s.set_single_selection(id.clone());
    assert!(s.cad_layer(None, LayerAction::Assign(layer.clone()), 0));
    assert_eq!(b.features(&s)[0].id, id);
    assert_eq!(dash_patterns(&s)[id.as_str()], [32., 6., 4., 6.]);
    assert!(edits(&mut s, Edit::Move, &["10,0", "0,0", "@0,7"]));
    assert_eq!(b.features(&s)[0].id, id);
    assert!(s.cad_layer(None, LayerAction::Lock(layer.clone()), 0));
    assert!(b.features(&s)[0].locked);
    let rev = s.document_revision();
    assert!(!edits(&mut s, Edit::Move, &["10,7", "0,0", "@0,7"]));
    assert!(!s.cad_layer(None, LayerAction::Active(layer.clone()), 0));
    assert_eq!(s.document_revision(), rev);
    assert!(s.cad_layer(None, LayerAction::Visible(layer), 0));
    assert!(b.features(&s).is_empty());
    assert!(s.apply(EditorCommand::Undo));
    assert_eq!(b.features(&s).len(), 1);
}

#[test]
fn block_copy_explode_and_fill_round_trip() {
    let mut s = setup("RECT 0,0 40,20; CIRCLE 10,10 5");
    let b = Board::initial(&s);
    s.cad.as_mut().unwrap().set_tool(CadTool::Fill);
    assert!(enter(&mut s, "20,20"));
    s.cad.as_mut().unwrap().set_tool(CadTool::Block);
    assert!(enter(&mut s, "-1,-1") && enter(&mut s, "41,21"));
    assert_eq!(b.features(&s).len(), 5);
    s.cad.as_mut().unwrap().set_tool(CadTool::InsertBlock);
    assert!(enter(&mut s, "0,8") && enter(&mut s, "@55,0"));
    let loaded = jian_ops_schema::load_str(&serde_json::to_string(&*s.doc).unwrap())
        .unwrap()
        .value;
    let mut s = state_with(loaded.children);
    s.cad_start();
    let f = b.features(&s);
    assert_eq!(f.len(), 10);
    assert_ne!(f[0].id, f[5].id);
    let Entity::Circle { center, .. } = f[9].geometry else {
        panic!()
    };
    near(center.distance(Point::new(65., 10.)), 0.);
    s.cad.as_mut().unwrap().set_tool(CadTool::Explode);
    assert!(enter(&mut s, "65,15"));
    assert_eq!(b.objects(&s).len(), 4);
    let nodes = b.root(&s).unwrap().children().unwrap();
    assert!(crate::fills::first_solid_fill_hex(&nodes[1]).is_some());
    assert_eq!(b.features(&s)[9].geometry, f[9].geometry);
    assert!(s.apply(EditorCommand::Undo));
    assert_eq!(b.root(&s).unwrap().children().unwrap().len(), 2);
}

fn dim(s: &mut EditorState, kind: DimensionKind, args: &[&str]) {
    s.cad.as_mut().unwrap().set_tool(CadTool::Dimension(kind));
    for arg in args {
        assert!(enter(s, arg), "{arg}")
    }
}

#[test]
fn center_dimensions_respond_to_moves_history_and_missing_references() {
    let mut s = setup(PANEL);
    let b = Board::initial(&s);
    dim(
        &mut s,
        DimensionKind::Horizontal,
        &["6,44", "74,44", "40,60"],
    );
    dim(&mut s, DimensionKind::Vertical, &["74,6", "74,44", "97,25"]);
    dim(&mut s, DimensionKind::Diameter, &["75.6,44", "90,60"]);
    let doc = jian_ops_schema::load_str(&serde_json::to_string(&*s.doc).unwrap())
        .unwrap()
        .value;
    let mut s = state_with(doc.children);
    s.cad_start();
    let dims = b.annotations(&s);
    near(dims[0].value, 68.);
    near(dims[1].value, 38.);
    near(dims[2].value, 3.2);
    assert!(edits(&mut s, Edit::Move, &["75.6,44", "0,0", "20,0"]));
    let dims = b.annotations(&s);
    near(dims[0].value, 88.);
    near(dims[1].value, 38.);
    near(dims[2].value, 3.2);
    assert!(s.apply(EditorCommand::Undo));
    near(b.annotations(&s)[0].value, 68.);
    s.active_children_mut()[0].children_mut().unwrap().remove(4);
    assert!(b.annotations(&s).iter().all(|a| a.failed));
}
#[test]
fn angular_aligned_radial_and_non_mutating_distance() {
    let mut s = setup("LINE 0,0 30,40; LINE 0,0 30,0; ARC 70,0 80,10 90,0");
    let b = Board::initial(&s);
    dim(&mut s, DimensionKind::Angular, &["15,20", "15,0", "10,10"]);
    dim(&mut s, DimensionKind::Aligned, &["0,0", "30,40", "0,20"]);
    dim(&mut s, DimensionKind::Radius, &["80,10", "85,20"]);
    let annotations = b.annotations(&s);
    near(annotations[0].value, 53.13010235415598);
    near(annotations[1].value, 50.);
    near(annotations[2].value, 10.);
    let rev = s.document_revision();
    dim(&mut s, DimensionKind::Distance, &["0,0", "30,40"]);
    assert!(s
        .cad
        .as_ref()
        .unwrap()
        .measurement_readout()
        .unwrap()
        .contains("50 mm"));
    dim(&mut s, DimensionKind::Inspect, &["80,10"]);
    assert!(s
        .cad
        .as_ref()
        .unwrap()
        .measurement_readout()
        .unwrap()
        .contains("R 10 mm"));
    assert_eq!(s.document_revision(), rev);
    assert_eq!(b.annotations(&s).len(), 3);
}

#[test]
fn cad_program_is_atomic_preserves_references_and_respects_layers() {
    let mut state = EditorState::starter();
    state.cad_start();
    let pristine = (*state.doc).clone();
    let (cmd, _) = state
        .cad_command(
            None,
            &format!("{PANEL}; LAYER Dimensions; DIMX 6,6 74,6 40,-7; TEXT 0,55 3.5 PANEL"),
        )
        .unwrap();
    assert_eq!(*state.doc, pristine);
    assert!(state.apply(cmd.clone()));
    assert!(!state.apply(cmd));
    let b = Board::initial(&state);
    let after = (*state.doc).clone();
    assert!(state.undo());
    assert_eq!(pristine, *state.doc);
    assert!(state.redo());
    assert_eq!(after, *state.doc);
    near(b.annotations(&state)[0].value, 68.);
    let id = b.objects(&state)[2].id.clone();
    let write = format!("MOVE {} 20,0; RADIUS {} 2", id.as_str(), id.as_str());
    assert!(state.cad_command(Some("nonexistent"), &write).is_err());
    let (cmd, _) = state.cad_command(None, &write).unwrap();
    assert!(state.apply(cmd));
    near(b.annotations(&state)[0].value, 88.);
    assert!(state.undo());
    assert_eq!(*state.doc, after);
    let layer = b.layers(&state)[0].id.clone();
    assert!(state.cad_layer(None, LayerAction::Lock(layer), 0));
    assert!(state
        .cad_command(None, "LINE 1,2 3,4; LAYER Dimensions; LINE 0,0 1,1")
        .is_err());
    assert_eq!(b.objects(&state).len(), 5);
}

#[test]
fn cad_program_uses_the_session_allocator_for_new_objects_and_dimensions() {
    let mut s = EditorState::starter();
    let mut ids = s
        .enable_session_ids(crate::PeerNamespace::try_from("draft").unwrap())
        .unwrap();
    let (cmd, preview) = s
        .cad_command(None, "LINE 0,0 100,0 100,50; DIMX 0,0 100,0 50,-10")
        .unwrap();
    assert!(s.apply_with_allocator(cmd, &mut ids).unwrap());
    let data = s.cad_inspect(None, 0).unwrap();
    assert_eq!(preview["objects"], data["objects"]);
    assert!(data["objects"][0]["id"]
        .as_str()
        .unwrap()
        .starts_with("c_draft_"));
    assert_eq!(data["dimensions"][0]["text"], "100");
}
