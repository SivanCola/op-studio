//! Geometry mutator tests — translate / bounds / rotation /
//! property edits + the locked / hidden editability gates. Ported
//! from `openpencil-shell-core::document::tests_geometry`.

#![cfg(test)]

use crate::geometry::{aggregate_bounds, DocRect};
use crate::node_id::NodeId;
use crate::pen_node_ext::PenNodeExt;
use crate::test_support::{frame, rect, state_with};
use crate::ui_draft::PropertyFocus;
use crate::walkers::find_node;

fn node_x(s: &crate::state::EditorState, id: &str) -> f64 {
    find_node(s.active_children(), &NodeId::new(id))
        .unwrap()
        .base()
        .x
        .unwrap_or(0.0)
}

#[test]
fn translate_selected_shifts_a_leaf() {
    let mut s = state_with(vec![rect("n1", "A", 10.0, 10.0, 50.0, 50.0)]);
    s.set_single_selection(NodeId::new("n1"));
    s.translate_selected(7.0, 3.0);
    let n = find_node(s.active_children(), &NodeId::new("n1")).unwrap();
    assert_eq!(n.base().x, Some(17.0));
    assert_eq!(n.base().y, Some(13.0));
}

#[test]
fn translate_selected_moves_only_the_container_origin() {
    let mut s = state_with(vec![frame(
        "n1",
        "Frame",
        10.0,
        10.0,
        100.0,
        100.0,
        vec![rect("n2", "Child", 20.0, 20.0, 10.0, 10.0)],
    )]);
    s.set_single_selection(NodeId::new("n1"));
    s.translate_selected(5.0, 5.0);
    assert_eq!(node_x(&s, "n1"), 15.0);
    // Child coords are parent-relative — they must NOT shift, or the
    // layout pass moves the child twice (TS commit writes only the
    // dragged node: skia-interaction-select.ts updateNode(orig.id)).
    assert_eq!(node_x(&s, "n2"), 20.0);
}

#[test]
fn translate_selected_keeps_flex_children_flow_positioned() {
    // A flex (auto-layout) frame positions its children via the
    // layout engine — they carry NO authored x / y. Moving the frame
    // must shift ONLY the frame's own origin; materializing an
    // explicit x / y onto a flow child turns it into an absolutely
    // positioned node (jian-core `explicit_position`), pulling it out
    // of flex flow so the next re-layout stacks every child at the
    // frame's top-left. Regression for "first frame select crowds the
    // contents".
    use crate::test_support::{flex_frame, flow_rect};
    let mut s = state_with(vec![flex_frame(
        "n1",
        "Flex",
        100.0,
        100.0,
        200.0,
        300.0,
        vec![
            flow_rect("n2", "A", 80.0, 24.0),
            flow_rect("n3", "B", 80.0, 24.0),
        ],
    )]);
    s.set_single_selection(NodeId::new("n1"));
    s.translate_selected(5.0, 7.0);

    // The frame's own origin moved.
    let f = find_node(s.active_children(), &NodeId::new("n1")).unwrap();
    assert_eq!(f.base().x, Some(105.0));
    assert_eq!(f.base().y, Some(107.0));

    // The flow children stay un-positioned — the core invariant.
    for id in ["n2", "n3"] {
        let c = find_node(s.active_children(), &NodeId::new(id)).unwrap();
        assert_eq!(c.base().x, None, "flow child {id} must keep x == None");
        assert_eq!(c.base().y, None, "flow child {id} must keep y == None");
    }
}

#[test]
fn translate_selected_skips_a_directly_selected_flex_child() {
    // The actual first-click bug path: the click selects the DEEPEST
    // node, which inside an auto-layout form is a flow CHILD — not the
    // frame. Dragging that child must NOT move it (it is engine-
    // positioned); materializing x/y would detach it from flex flow and
    // collapse the siblings. A free-layout child of a free frame still
    // drags (see `translate_selected_moves_only_the_container_origin`).
    use crate::test_support::{flex_frame, flow_rect};
    let mut s = state_with(vec![flex_frame(
        "n1",
        "Flex",
        0.0,
        0.0,
        200.0,
        300.0,
        vec![flow_rect("n2", "A", 80.0, 24.0)],
    )]);
    s.set_single_selection(NodeId::new("n2"));
    s.translate_selected(9.0, 11.0);
    let c = find_node(s.active_children(), &NodeId::new("n2")).unwrap();
    assert_eq!(
        c.base().x,
        None,
        "a dragged flex child must stay unpositioned"
    );
    assert_eq!(
        c.base().y,
        None,
        "a dragged flex child must stay unpositioned"
    );
}

#[test]
fn translate_selected_dedups_ancestor_and_descendant() {
    let mut s = state_with(vec![frame(
        "n1",
        "Frame",
        0.0,
        0.0,
        100.0,
        100.0,
        vec![rect("n2", "Child", 10.0, 10.0, 10.0, 10.0)],
    )]);
    // Both ancestor + descendant selected — the dedup skips the
    // descendant, so its parent-relative coord stays put and it moves
    // exactly once (carried by the ancestor's origin shift).
    s.clear_selection();
    s.toggle_selection(NodeId::new("n1"));
    s.toggle_selection(NodeId::new("n2"));
    s.translate_selected(5.0, 0.0);
    assert_eq!(node_x(&s, "n1"), 5.0);
    assert_eq!(node_x(&s, "n2"), 10.0);
}

#[test]
fn set_selected_bounds_overwrites_a_leaf_rect() {
    let mut s = state_with(vec![rect("n1", "A", 0.0, 0.0, 50.0, 50.0)]);
    s.set_single_selection(NodeId::new("n1"));
    s.set_selected_bounds(DocRect {
        x: 100.0,
        y: 200.0,
        w: 30.0,
        h: 40.0,
    });
    let n = find_node(s.active_children(), &NodeId::new("n1")).unwrap();
    assert_eq!(n.base().x, Some(100.0));
    assert_eq!(n.base().y, Some(200.0));
    assert_eq!(n.width_px(), Some(30.0));
    assert_eq!(n.height_px(), Some(40.0));
}

#[test]
fn set_selected_bounds_keeps_flex_children_flow_positioned() {
    use crate::test_support::{flex_frame, flow_rect};
    let mut s = state_with(vec![flex_frame(
        "n1",
        "Flex",
        0.0,
        0.0,
        200.0,
        300.0,
        vec![flow_rect("n2", "A", 80.0, 24.0)],
    )]);
    s.set_single_selection(NodeId::new("n2"));

    s.set_selected_bounds(DocRect {
        x: 100.0,
        y: 200.0,
        w: 96.0,
        h: 32.0,
    });

    let c = find_node(s.active_children(), &NodeId::new("n2")).unwrap();
    assert_eq!(c.base().x, None, "flex child must not materialize x");
    assert_eq!(c.base().y, None, "flex child must not materialize y");
    assert_eq!(c.width_px(), Some(96.0));
    assert_eq!(c.height_px(), Some(32.0));
}

/// The canvas drag mutators each edit document content, so each must advance
/// the revision — it is what the layout-scene cache treats as the document's
/// identity, and a drag frame that leaves it alone paints the pre-drag scene.
///
/// Runs `mutate` on a freshly selected rect and asserts the revision moved.
fn assert_records_the_edit(name: &str, mutate: impl FnOnce(&mut crate::state::EditorState)) {
    let mut s = state_with(vec![rect("n1", "A", 0.0, 0.0, 50.0, 50.0)]);
    s.set_single_selection(NodeId::new("n1"));
    let before = s.document_revision();
    mutate(&mut s);
    assert_ne!(
        s.document_revision(),
        before,
        "{name} edited the document without recording it"
    );
}

#[test]
fn canvas_drag_mutators_advance_the_document_revision() {
    let bounds = DocRect {
        x: 0.0,
        y: 0.0,
        w: 80.0,
        h: 90.0,
    };
    assert_records_the_edit("resize_selected_bounds", |s| {
        s.resize_selected_bounds(bounds, crate::drag_mutators::ResizeAxes::Both, None, None)
    });
    assert_records_the_edit("set_selected_bounds", |s| s.set_selected_bounds(bounds));
    assert_records_the_edit("set_selected_rotation", |s| s.set_selected_rotation(0.5));
    assert_records_the_edit("translate_selected", |s| {
        assert!(s.translate_selected(4.0, 6.0));
    });
}

/// Same contract for the pen / path-anchor drags, which edit anchors and
/// handles rather than the node box.
#[test]
fn path_anchor_mutators_advance_the_document_revision() {
    use crate::pen::PathHandleSide;
    use jian_ops_schema::node::PenPathPointType;

    // A committed 3-anchor path to edit; the pen session that authored it is
    // finished so each mutator below is the only edit in its frame.
    let mut base = state_with(vec![]);
    let mut next_id = 1u64;
    let id = base
        .start_pen_path(&mut next_id, (0.0, 0.0))
        .expect("start");
    base.add_pen_point((30.0, 0.0));
    base.add_pen_point((60.0, 30.0));
    base.ui.pen_dragging_handle = false;
    assert!(base.finish_pen_path());

    for (name, moved) in [
        ("set_path_anchor_position", {
            let mut s = base.clone();
            let before = s.document_revision();
            assert!(s.set_path_anchor_position(id.clone(), 1, (40.0, 5.0)));
            s.document_revision() != before
        }),
        ("set_path_anchor_handle", {
            let mut s = base.clone();
            let before = s.document_revision();
            assert!(s.set_path_anchor_handle(id.clone(), 1, PathHandleSide::Out, Some((8.0, 8.0))));
            s.document_revision() != before
        }),
        ("move_path_anchor_handle_ts", {
            let mut s = base.clone();
            let before = s.document_revision();
            assert!(s.move_path_anchor_handle_ts(&id, 1, PathHandleSide::Out, (9.0, 9.0)));
            s.document_revision() != before
        }),
        ("set_path_anchor_point_type_ts", {
            let mut s = base.clone();
            let before = s.document_revision();
            assert!(s.set_path_anchor_point_type_ts(&id, 1, PenPathPointType::Mirrored));
            s.document_revision() != before
        }),
        ("reset_path_anchor_handles", {
            let mut s = base.clone();
            let before = s.document_revision();
            assert!(s.reset_path_anchor_handles(&id, 1));
            s.document_revision() != before
        }),
        ("pen_drag_handle_to", {
            let mut s = base.clone();
            let mut next = next_id;
            let _ = s.start_pen_path(&mut next, (0.0, 0.0));
            s.add_pen_point((30.0, 0.0));
            let before = s.document_revision();
            assert!(s.pen_drag_handle_to((60.0, 60.0)));
            s.document_revision() != before
        }),
    ] {
        assert!(moved, "{name} edited the document without recording it");
    }
}

#[test]
fn set_selected_rotation_writes_degrees() {
    let mut s = state_with(vec![rect("n1", "A", 0.0, 0.0, 50.0, 50.0)]);
    s.set_single_selection(NodeId::new("n1"));
    s.set_selected_rotation(std::f32::consts::FRAC_PI_2); // 90 deg
    let rot = find_node(s.active_children(), &NodeId::new("n1"))
        .unwrap()
        .base()
        .rotation
        .unwrap();
    assert!((rot - 90.0).abs() < 1e-3);
}

#[test]
fn commit_property_edit_writes_position_and_size() {
    let mut s = state_with(vec![rect("n1", "A", 0.0, 0.0, 50.0, 50.0)]);
    s.set_single_selection(NodeId::new("n1"));
    assert!(s.commit_property_edit(PropertyFocus::PositionX, 123.0));
    assert!(s.commit_property_edit(PropertyFocus::SizeW, 88.0));
    let n = find_node(s.active_children(), &NodeId::new("n1")).unwrap();
    assert_eq!(n.base().x, Some(123.0));
    assert_eq!(n.width_px(), Some(88.0));
}

#[test]
fn commit_property_edit_writes_node_opacity_from_percent() {
    use jian_ops_schema::node::base::NumberOrExpression;

    let mut s = state_with(vec![rect("n1", "A", 0.0, 0.0, 50.0, 50.0)]);
    s.set_single_selection(NodeId::new("n1"));

    assert!(s.commit_property_edit(PropertyFocus::Opacity, 42.5));
    let n = find_node(s.active_children(), &NodeId::new("n1")).unwrap();
    let Some(NumberOrExpression::Number(opacity)) = n.base().opacity else {
        panic!("numeric node opacity");
    };
    assert!((opacity - 0.425).abs() < 1e-6);

    assert!(s.commit_property_edit(PropertyFocus::Opacity, 150.0));
    let n = find_node(s.active_children(), &NodeId::new("n1")).unwrap();
    assert_eq!(n.base().opacity, Some(NumberOrExpression::Number(1.0)));
}

// --- Editability gates ----------------------------------------------

#[test]
fn locked_selection_blocks_translate_bounds_rotation_and_property_edit() {
    let mut locked = rect("n40", "locked", 10.0, 10.0, 50.0, 50.0);
    locked.base_mut().locked = Some(true);
    let mut s = state_with(vec![locked]);
    s.set_single_selection(NodeId::new("n40"));

    s.translate_selected(7.0, 3.0);
    assert_eq!(node_x(&s, "n40"), 10.0);
    s.set_selected_bounds(DocRect {
        x: 0.0,
        y: 0.0,
        w: 1.0,
        h: 1.0,
    });
    assert_eq!(node_x(&s, "n40"), 10.0);
    s.set_selected_rotation(1.5);
    assert!(find_node(s.active_children(), &NodeId::new("n40"))
        .unwrap()
        .base()
        .rotation
        .is_none());
    assert!(!s.commit_property_edit(PropertyFocus::PositionX, 999.0));
    assert_eq!(node_x(&s, "n40"), 10.0);
}

#[test]
fn hidden_selection_blocks_translate_and_property_edit() {
    let mut hidden = rect("n41", "hidden", 10.0, 10.0, 50.0, 50.0);
    hidden.base_mut().visible = Some(false);
    let mut s = state_with(vec![hidden]);
    s.set_single_selection(NodeId::new("n41"));
    s.translate_selected(7.0, 3.0);
    assert_eq!(node_x(&s, "n41"), 10.0);
    assert!(!s.commit_property_edit(PropertyFocus::PositionX, 999.0));
}

// --- Aggregate bounds ------------------------------------------------

#[test]
fn aggregate_bounds_of_leaf_is_its_own_rect() {
    let n = rect("n1", "A", 5.0, 6.0, 30.0, 40.0);
    let b = aggregate_bounds(&n);
    assert_eq!(
        b,
        DocRect {
            x: 5.0,
            y: 6.0,
            w: 30.0,
            h: 40.0
        }
    );
}

#[test]
fn aggregate_bounds_of_bounded_frame_uses_own_rect() {
    let f = frame(
        "n1",
        "Frame",
        0.0,
        0.0,
        200.0,
        100.0,
        vec![rect("n2", "Child", 500.0, 500.0, 10.0, 10.0)],
    );
    // Bounded frame: own rect wins even though the child is outside.
    let b = aggregate_bounds(&f);
    assert_eq!(b.w, 200.0);
    assert_eq!(b.h, 100.0);
}

#[test]
fn selection_bounds_unions_multiple_nodes() {
    let mut s = state_with(vec![
        rect("n1", "A", 0.0, 0.0, 10.0, 10.0),
        rect("n2", "B", 90.0, 90.0, 10.0, 10.0),
    ]);
    s.clear_selection();
    s.toggle_selection(NodeId::new("n1"));
    s.toggle_selection(NodeId::new("n2"));
    let b = s.selection_bounds().expect("union");
    assert_eq!(
        b,
        DocRect {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 100.0
        }
    );
}

#[test]
fn commit_property_edit_rejects_non_finite_coordinates_and_sizes() {
    let mut s = state_with(vec![rect("n1", "A", 10.0, 20.0, 50.0, 60.0)]);
    s.set_single_selection(NodeId::new("n1"));
    let before = serde_json::to_value(s.selected_node().expect("selected node")).unwrap();

    for focus in [
        PropertyFocus::PositionX,
        PropertyFocus::PositionY,
        PropertyFocus::Rotation,
        PropertyFocus::SizeW,
        PropertyFocus::SizeH,
    ] {
        for value in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(!s.commit_property_edit(focus, value));
        }
    }

    let after = serde_json::to_value(s.selected_node().expect("selected node")).unwrap();
    assert_eq!(after, before);
}
