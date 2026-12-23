//! `EditorCommand::UpdateNode` field and page targeting tests.

#![cfg(test)]

use crate::command::EditorCommand;
use crate::node_id::NodeId;
use crate::pen_node_ext::PenNodeExt;
use crate::test_support::{rect, state_with, text};
use crate::walkers::find_node;
use jian_ops_schema::node::{PenNode, TextContent};
use jian_ops_schema::page::PenPage;

fn id(s: &str) -> NodeId {
    NodeId::new(s)
}

#[test]
fn update_node_patches_fields() {
    let mut s = state_with(vec![rect("n1", "r", 0.0, 0.0, 10.0, 10.0)]);
    assert!(s.apply(EditorCommand::UpdateNode {
        node_id: id("n1"),
        x: Some(50),
        y: None,
        width: Some(80),
        height: None,
        name: Some("Renamed".into()),
        fill_hex: None,
        page_id: None,
    }));
    let n = find_node(s.active_children(), &id("n1")).unwrap();
    assert_eq!(n.base().x, Some(50.0));
    assert_eq!(n.base().y, Some(0.0));
    assert_eq!(n.width_px(), Some(80.0));
    assert_eq!(n.base().name.as_deref(), Some("Renamed"));
}

#[test]
fn update_node_atomic_on_negative_width() {
    let mut s = state_with(vec![rect("n1", "r", 0.0, 0.0, 10.0, 10.0)]);
    assert!(!s.apply(EditorCommand::UpdateNode {
        node_id: id("n1"),
        x: Some(99),
        y: None,
        width: Some(-5),
        height: None,
        name: None,
        fill_hex: None,
        page_id: None,
    }));
    let n = find_node(s.active_children(), &id("n1")).unwrap();
    assert_eq!(n.base().x, Some(0.0));
}

#[test]
fn update_node_rejects_unknown_id() {
    let mut s = state_with(vec![rect("n1", "r", 0.0, 0.0, 10.0, 10.0)]);
    assert!(!s.apply(EditorCommand::UpdateNode {
        node_id: id("ghost"),
        x: Some(1),
        y: None,
        width: None,
        height: None,
        name: None,
        fill_hex: None,
        page_id: None,
    }));
}

#[test]
fn update_node_can_patch_requested_page_without_switching_active_page() {
    let mut s = state_with(vec![]);
    s.doc.pages = Some(vec![
        PenPage {
            id: "page-1".into(),
            name: "Page 1".into(),
            children: vec![rect("n1", "Current", 0.0, 0.0, 10.0, 10.0)],
            background_color: None,
            state: None,
            lifecycle: None,
        },
        PenPage {
            id: "page-2".into(),
            name: "Page 2".into(),
            children: vec![rect("n2", "Other", 0.0, 0.0, 10.0, 10.0)],
            background_color: None,
            state: None,
            lifecycle: None,
        },
    ]);
    s.ui.active_page_index = 0;

    assert!(s.apply(EditorCommand::UpdateNode {
        node_id: id("n2"),
        x: Some(42),
        y: None,
        width: None,
        height: None,
        name: Some("Other Updated".into()),
        fill_hex: None,
        page_id: Some("page-2".into()),
    }));

    let pages = s.doc.pages.as_ref().expect("pages");
    assert_eq!(pages[0].children[0].base().name.as_deref(), Some("Current"));
    assert_eq!(
        pages[1].children[0].base().name.as_deref(),
        Some("Other Updated")
    );
    assert_eq!(pages[1].children[0].base().x, Some(42.0));
    assert_eq!(s.ui.active_page_index, 0);
}

#[test]
fn patch_node_data_shallow_merges_ts_text_fields() {
    let mut s = state_with(vec![text("n1", "Title", 0.0, 0.0, 100.0, 24.0, "Old")]);

    assert!(s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: r#"{"content":"New","fontSize":24}"#.into(),
        page_id: None,
    }));

    let PenNode::Text(text) = find_node(s.active_children(), &id("n1")).unwrap() else {
        panic!("expected text node");
    };
    assert_eq!(text.content, TextContent::Plain("New".into()));
    assert_eq!(text.font_size_px(), Some(24.0));
}

#[test]
fn patch_node_data_rebuilds_a_same_id_leaf_as_another_leaf_type() {
    let mut s = state_with(vec![text(
        "action",
        "See all",
        0.0,
        0.0,
        100.0,
        24.0,
        "View all >",
    )]);

    assert!(s.apply(EditorCommand::PatchNodeData {
        node_id: id("action"),
        patch_json: r#"{
          "type":"icon_font",
          "iconFontName":"chevron-right",
          "width":20,
          "height":20,
          "content":null,
          "fontSize":null
        }"#
        .into(),
        page_id: None,
    }));

    let replacement = find_node(s.active_children(), &id("action")).unwrap();
    let PenNode::IconFont(icon) = replacement else {
        panic!("expected same-id icon_font replacement");
    };
    assert_eq!(icon.base.id, "action");
    assert_eq!(icon.icon_font_name, "chevron-right");
    let canonical = serde_json::to_value(replacement).unwrap();
    assert!(canonical.get("content").is_none());
    assert!(canonical.get("fontSize").is_none());
}

#[test]
fn patch_node_data_rejects_id_changes_and_preserves_matching_id() {
    let mut s = state_with(vec![
        rect("n1", "One", 0.0, 0.0, 10.0, 10.0),
        rect("n2", "Two", 20.0, 20.0, 10.0, 10.0),
    ]);
    let before = serde_json::to_value(&s.doc).unwrap();

    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: r#"{"id":"n2","name":"Hijacked"}"#.into(),
        page_id: None,
    }));
    assert_eq!(serde_json::to_value(&s.doc).unwrap(), before);
    assert_eq!(s.find_duplicate_id(), None);

    assert!(s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: r#"{"id":"n1","name":"Renamed"}"#.into(),
        page_id: None,
    }));
    let renamed = find_node(s.active_children(), &id("n1")).unwrap();
    assert_eq!(renamed.id_str(), "n1");
    assert_eq!(renamed.base().name.as_deref(), Some("Renamed"));
}

fn frame_with_children(id_str: &str, child_id: &str) -> PenNode {
    serde_json::from_value(serde_json::json!({
        "type": "frame",
        "id": id_str,
        "x": 0, "y": 0, "width": 100, "height": 100,
        "children": [{
            "type": "rectangle",
            "id": child_id,
            "x": 0, "y": 0, "width": 20, "height": 20
        }]
    }))
    .expect("frame fixture")
}

#[test]
fn patch_node_data_rejects_duplicate_descendant_ids() {
    let mut s = state_with(vec![
        frame_with_children("n1", "old-child"),
        rect("outside", "Outside", 200.0, 0.0, 10.0, 10.0),
    ]);
    let before = serde_json::to_value(&s.doc).unwrap();

    // Sibling duplicate inside the patched children array.
    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "children": [
                {"type":"rectangle","id":"dup","x":0,"y":0,"width":10,"height":10},
                {"type":"rectangle","id":"dup","x":20,"y":0,"width":10,"height":10}
            ]
        })
        .to_string(),
        page_id: None,
    }));

    // Nested grandchild colliding with a higher descendant id.
    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "children": [{
                "type":"frame","id":"branch","width":50,"height":50,
                "children":[
                    {"type":"rectangle","id":"branch","width":10,"height":10}
                ]
            }]
        })
        .to_string(),
        page_id: None,
    }));

    // Descendant colliding with the patched root's own id.
    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "children": [{"type":"rectangle","id":"n1","width":10,"height":10}]
        })
        .to_string(),
        page_id: None,
    }));

    assert_eq!(serde_json::to_value(&s.doc).unwrap(), before);
    assert_eq!(s.find_duplicate_id(), None);
}

#[test]
fn patch_node_data_rejects_empty_descendant_id() {
    let mut s = state_with(vec![frame_with_children("n1", "old-child")]);
    let before = serde_json::to_value(&s.doc).unwrap();

    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "children": [
                {"type":"rectangle","id":"","width":10,"height":10}
            ]
        })
        .to_string(),
        page_id: None,
    }));

    assert_eq!(serde_json::to_value(&s.doc).unwrap(), before);
    assert_eq!(s.find_duplicate_id(), None);
}

#[test]
fn patch_node_data_rejects_outside_id_collision_but_allows_own_subtree_ids() {
    let mut s = state_with(vec![
        frame_with_children("n1", "old-child"),
        rect("n2", "Outside", 200.0, 0.0, 10.0, 10.0),
    ]);
    let before = serde_json::to_value(&s.doc).unwrap();

    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "children": [{
                "type":"frame","id":"wrap","width":50,"height":50,
                "children":[
                    {"type":"rectangle","id":"n2","width":10,"height":10}
                ]
            }]
        })
        .to_string(),
        page_id: None,
    }));
    assert_eq!(serde_json::to_value(&s.doc).unwrap(), before);

    // Keeping an existing descendant's id while introducing a fresh one is valid.
    assert!(s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "children": [
                {"type":"rectangle","id":"old-child","width":30,"height":30},
                {"type":"rectangle","id":"fresh-child","width":10,"height":10}
            ]
        })
        .to_string(),
        page_id: None,
    }));
    assert_eq!(s.find_duplicate_id(), None);
    assert!(find_node(s.active_children(), &id("fresh-child")).is_some());
}

#[test]
fn patch_node_data_rejects_implicit_subtree_drop_without_explicit_children() {
    let mut s = state_with(vec![frame_with_children("n1", "old-child")]);
    let before = serde_json::to_value(&s.doc).unwrap();

    // Changing kind to a non-container without `drop_children` semantics drops children.
    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: r#"{"type":"icon_font","iconFontName":"star"}"#.into(),
        page_id: None,
    }));
    // Explicit null children without clearing the container payload is fine
    // (promotion replay uses it), whereas changing to a non-container kind
    // whose schema drops an explicit non-empty `children` array is refused.
    // Explicit `children` key on a kind whose schema discards children is refused.
    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "type":"icon_font","iconFontName":"star",
            "children":[{"type":"rectangle","id":"x","width":5,"height":5}]
        })
        .to_string(),
        page_id: None,
    }));

    assert_eq!(serde_json::to_value(&s.doc).unwrap(), before);
    assert!(find_node(s.active_children(), &id("old-child")).is_some());
}

#[test]
fn patch_node_data_rejects_nested_icon_font_with_nonempty_children() {
    let mut s = state_with(vec![frame_with_children("n1", "old-child")]);
    let before = serde_json::to_value(&s.doc).unwrap();

    // A nested `icon_font` inside the patched children array silently drops
    // its own `children` field on decode, so a root-level count check alone
    // would miss the discarded grandchild.
    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "children": [{
                "type": "frame",
                "id": "wrap",
                "width": 50,
                "height": 50,
                "children": [{
                    "type": "icon_font",
                    "id": "icon",
                    "iconFontName": "star",
                    "width": 24,
                    "height": 24,
                    "children": [{
                        "type": "rectangle",
                        "id": "lost-grandchild",
                        "width": 8,
                        "height": 8
                    }]
                }]
            }]
        })
        .to_string(),
        page_id: None,
    }));
    assert_eq!(serde_json::to_value(&s.doc).unwrap(), before);

    // Also refused one level deeper (leaf nested two containers below root).
    assert!(!s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "children": [{
                "type": "frame",
                "id": "outer",
                "width": 50,
                "height": 50,
                "children": [{
                    "type": "frame",
                    "id": "inner",
                    "width": 30,
                    "height": 30,
                    "children": [{
                        "type": "icon_font",
                        "id": "deep-icon",
                        "iconFontName": "heart",
                        "children": [{
                            "type": "rectangle",
                            "id": "lost-deep",
                            "width": 4,
                            "height": 4
                        }]
                    }]
                }]
            }]
        })
        .to_string(),
        page_id: None,
    }));
    assert_eq!(serde_json::to_value(&s.doc).unwrap(), before);

    // An explicit empty `children` array on a nested icon_font drops nothing
    // and still applies.
    assert!(s.apply(EditorCommand::PatchNodeData {
        node_id: id("n1"),
        patch_json: serde_json::json!({
            "children": [{
                "type": "icon_font",
                "id": "ok-icon",
                "iconFontName": "star",
                "width": 24,
                "height": 24,
                "children": []
            }]
        })
        .to_string(),
        page_id: None,
    }));
    assert!(find_node(s.active_children(), &id("ok-icon")).is_some());
}
