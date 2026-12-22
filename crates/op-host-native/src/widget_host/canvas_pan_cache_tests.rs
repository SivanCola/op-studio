//! Layer planning: blits while the view holds still, strip updates from
//! the previous layer on whole device pixels while it pans.

use super::super::WidgetHostNative;
use op_editor_ui::{Point2D, Rect};

const DPI: f32 = 2.0;

fn canvas() -> Rect {
    Rect {
        origin: Point2D::new(240.0, 48.0),
        size: Point2D::new(1000.5, 700.0),
    }
}

fn host() -> WidgetHostNative {
    let mut host = WidgetHostNative::new();
    host.set_now_ms(1_000);
    host
}

#[test]
fn an_unchanged_view_reuses_the_layer() {
    let mut host = host();
    let first = host.plan_pan_layer(canvas(), DPI).expect("layer");
    assert!(first.source.is_none());
    let again = host.plan_pan_layer(canvas(), DPI).expect("layer");
    assert_eq!(again, first);
    assert_eq!(host.pan_cache_stats(), (1, 0, 1));
    let b = first.bounds;
    assert!(b.origin.x <= canvas().origin.x && b.origin.y <= canvas().origin.y);
    assert!(b.origin.x + b.size.x >= canvas().origin.x + canvas().size.x);
    assert!(b.origin.y + b.size.y >= canvas().origin.y + canvas().size.y);
}

#[test]
fn a_pan_builds_from_the_previous_layer_on_whole_device_pixels() {
    let mut host = host();
    let first = host.plan_pan_layer(canvas(), DPI).expect("layer");
    host.editor_state_mut().viewport.pan(10.3, -4.7);
    let next = host.plan_pan_layer(canvas(), DPI).expect("layer");
    assert_ne!(next.key, first.key);
    let (source_key, source_bounds) = next.source.expect("source");
    assert_eq!(source_key, first.key);
    // The previous layer moved with the document.
    assert!((source_bounds.origin.x - (first.bounds.origin.x + 10.3)).abs() < 1e-3);
    assert!((source_bounds.origin.y - (first.bounds.origin.y - 4.7)).abs() < 1e-3);
    for d in [
        (source_bounds.origin.x - next.bounds.origin.x) * DPI,
        (source_bounds.origin.y - next.bounds.origin.y) * DPI,
    ] {
        assert!((d - d.round()).abs() < 1e-3, "{d} is not whole device px");
    }
}

#[test]
fn zoom_gestures_and_rebuilt_scenes_start_over() {
    let mut host = host();
    let first = host.plan_pan_layer(canvas(), DPI).expect("layer");
    host.note_viewport_zoom_gesture();
    assert!(host.plan_pan_layer(canvas(), DPI).is_none());
    host.set_now_ms(10_000);
    let after_zoom = host.plan_pan_layer(canvas(), DPI).expect("layer");
    assert!(after_zoom.source.is_none());
    assert_ne!(after_zoom.key, first.key);
    host.drop_pan_cache();
    assert!(host
        .plan_pan_layer(canvas(), DPI)
        .expect("layer")
        .source
        .is_none());
}

fn dense_host() -> WidgetHostNative {
    use op_editor_ui::layout_scene::{NodeKind, SceneNode};

    let mut host = host();
    host.layout_scene.pages[0].children = (0..100)
        .map(|board| {
            let mut root = SceneNode::leaf(format!("board-{board}"), NodeKind::Frame);
            root.children = (0..12)
                .map(|i| SceneNode::leaf(format!("label-{board}-{i}"), NodeKind::Text))
                .collect();
            root
        })
        .collect();
    host.editor_state_mut().viewport.zoom = 1.0;
    host
}

#[test]
fn dense_pinch_projects_one_anchor_then_retires_the_wake_after_one_exact_paint() {
    let mut host = dense_host();
    let v = &mut host.editor_state_mut().viewport;
    v.pan_x = -100.0;
    v.pan_y = 20.0;
    let first = host.plan_pan_layer(canvas(), DPI).unwrap();
    for (ms, zoom) in [(1_000, 1.125), (1_050, 0.875)] {
        host.set_now_ms(ms);
        host.note_viewport_zoom_gesture();
        let v = &mut host.editor_state_mut().viewport;
        v.zoom = zoom;
        v.pan_x = -150.0;
        v.pan_y = 5.0;
        let preview = host.plan_pan_layer(canvas(), DPI).unwrap();
        assert_eq!(preview.key, first.key);
        assert_eq!(preview.preview_from_zoom, Some(1.0));
        assert_eq!(
            preview.bounds.origin.x,
            canvas().origin.x - 150.0 + 100.0 * zoom
        );
        assert_eq!(
            preview.bounds.origin.y,
            canvas().origin.y + 5.0 - 20.0 * zoom
        );
        assert_eq!(preview.bounds.size.x, first.bounds.size.x * zoom);
        assert_eq!(
            host.next_animation_deadline_ms(),
            Some(ms + super::super::host_requests::INTERACTION_HOT_MS)
        );
    }
    let due = host.next_animation_deadline_ms().unwrap();
    host.set_now_ms(due + 1);
    assert_eq!(host.next_animation_deadline_ms(), Some(due));
    let exact = host.plan_pan_layer(canvas(), DPI).unwrap();
    assert_ne!(exact.key, first.key);
    assert!(exact.source.is_none() && exact.preview_from_zoom.is_none());
    assert_eq!(host.next_animation_deadline_ms(), None);
    assert_eq!(host.plan_pan_layer(canvas(), DPI), Some(exact));
}

#[test]
fn large_zoom_jumps_and_invalidations_discard_the_preview() {
    let mut host = dense_host();
    // A smaller root list is still expensive when boards have many children.
    host.layout_scene.pages[0].children.truncate(90);
    let first = host.plan_pan_layer(canvas(), DPI).unwrap();
    host.note_viewport_zoom_gesture();
    host.editor_state_mut().viewport.zoom = 2.0;
    let next = host.plan_pan_layer(canvas(), DPI).unwrap();
    assert_ne!(next.key, first.key);
    assert!(next.preview_from_zoom.is_none());
    host.editor_state_mut().viewport.zoom = 2.1;
    assert_eq!(host.plan_pan_layer(canvas(), DPI).unwrap().key, next.key);
    host.drop_pan_cache();
    assert_eq!(host.next_animation_deadline_ms(), None);
    assert_ne!(host.plan_pan_layer(canvas(), DPI).unwrap().key, next.key);
}

#[test]
fn a_drag_background_is_reused_only_while_moving_the_same_selection() {
    use op_editor_core::NodeId;
    let mut host = dense_host();
    let still = host.plan_pan_layer(canvas(), DPI).unwrap();
    let mut drag = super::super::NodeDragState::at(500.0, 320.0);
    drag.moved = true;
    host.node_drag = Some(drag);
    host.editor_state_mut()
        .set_single_selection(NodeId::new("label-2-3"));
    let moving = host.plan_pan_layer(canvas(), DPI).unwrap();
    assert_ne!(moving.key, still.key);
    assert!(moving.source.is_none());
    assert_eq!(host.plan_pan_layer(canvas(), DPI), Some(moving));
    host.editor_state_mut()
        .set_single_selection(NodeId::new("board-7"));
    let changed = host.plan_pan_layer(canvas(), DPI).unwrap();
    assert_ne!(changed.key, moving.key);
    host.node_drag = None;
    let released = host.plan_pan_layer(canvas(), DPI).unwrap();
    assert_ne!(released.key, changed.key);
    assert!(released.source.is_none());
    assert_eq!(host.next_animation_deadline_ms(), None);
}

#[test]
fn inspector_resize_crops_cached_pixels_at_their_original_scale() {
    let mut host = host();
    let wide = host.plan_pan_layer(canvas(), DPI).unwrap();
    let mut narrow = canvas();
    narrow.size.x -= 280.0;
    let cropped = host.plan_pan_layer(narrow, DPI).unwrap();
    assert_eq!(cropped, wide);
    assert_eq!(host.plan_pan_layer(canvas(), DPI), Some(wide));
    assert_eq!(host.pan_cache_stats(), (2, 0, 1));
    let mut larger = canvas();
    larger.size.x += 160.0;
    let extended = host.plan_pan_layer(larger, DPI).unwrap();
    assert_eq!(extended.source, Some((wide.key, wide.bounds)));
    assert_eq!(extended.bounds.size.x, wide.bounds.size.x + 160.0);
    assert!(host.plan_pan_layer(narrow, 1.0).unwrap().source.is_none());
}

#[test]
fn independent_board_can_be_lifted_then_recomposited_on_release() {
    use op_editor_ui::widgets::canvas_pan_layer::DragPatch;
    let mut host = dense_host();
    let old = Rect::xywh(0., 50., 150., 80.);
    let board = &mut host.layout_scene.pages[0].children[0];
    board.bounds = old;
    board.clip_content = true;
    let still = host.plan_pan_layer(canvas(), DPI).unwrap();
    host.editor_state_mut()
        .set_single_selection(op_editor_core::NodeId::new("label-0-0"));
    host.prepare_drag_layer("label-0-0");
    host.node_drag = Some(super::super::NodeDragState::commit_stub(true, 25., 0.));
    let lifted = host.plan_pan_layer(canvas(), DPI).unwrap();
    assert_eq!(lifted.source, Some((still.key, still.bounds)));
    assert_eq!(lifted.patch, Some(DragPatch::Lift { index: 0, old }));
    assert!(host.plan_pan_layer(canvas(), DPI).unwrap().patch.is_none());
    host.node_drag = None;
    host.finish_drag_layer(0);
    let dropped = host.plan_pan_layer(canvas(), DPI).unwrap();
    assert_eq!(dropped.source, Some((lifted.key, lifted.bounds)));
    assert_eq!(dropped.patch, Some(DragPatch::Drop { index: 0 }));
    assert!(host.plan_pan_layer(canvas(), DPI).unwrap().patch.is_none());
}

#[test]
fn sustained_shrink_records_one_viewport_sized_border_and_keeps_the_sharp_center() {
    let mut host = dense_host();
    let original = host.plan_pan_layer(canvas(), DPI).unwrap();
    let mut border = None;
    for i in 1..=12 {
        host.set_now_ms(1_000 + i * 10);
        let v = &mut host.editor_state_mut().viewport;
        v.zoom = 1.0 - i as f32 * 0.02;
        v.pan_x = (1.0 - v.zoom) * 300.;
        v.pan_y = (1.0 - v.zoom) * 200.;
        host.note_viewport_zoom_gesture();
        let layer = host.plan_pan_layer(canvas(), DPI).unwrap();
        assert_eq!(layer.key, original.key);
        if i == 1 {
            assert!(layer.border.is_none());
        } else {
            let band = layer.border.expect("shrink needs a border");
            assert_ne!(band.key, original.key);
            assert_eq!(band.bounds.size, original.bounds.size);
            assert_eq!(band, *border.get_or_insert(band));
        }
    }
    assert_eq!(host.pan_cache_stats().2, 2);
    host.editor_state_mut().viewport.zoom = 1.1;
    let reverse = host.plan_pan_layer(canvas(), DPI).unwrap();
    assert!(reverse.border.is_none());
    assert_eq!(reverse.key, original.key);
    host.set_now_ms(2000);
    let sharp = host.plan_pan_layer(canvas(), DPI).unwrap();
    assert!(sharp.border.is_none() && sharp.preview_from_zoom.is_none());
    assert_eq!(host.next_animation_deadline_ms(), None);
}
