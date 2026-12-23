//! pen.dev 2.28 page nodes load as `.op` pages (issue #362).

use super::*;
use crate::payload::load_canonical;
use op_editor_core::PenNodeExt;

const PAGED_DOC: &str = r##"{
  "version": "2.28",
  "children": [
    { "type": "page", "id": "cashier", "name": "Cashier", "children": [
      { "type": "frame", "id": "a", "name": "Board A", "x": 0, "y": 0, "width": 375, "height": 812 },
      { "type": "frame", "id": "b", "name": "Board B", "x": 400, "y": 0, "width": 375, "height": 812,
        "layout": "none", "fill": "#FFFFFF", "children": [
          { "type": "rectangle", "id": "under", "name": "under", "width": 10, "height": 10 },
          { "type": "text", "id": "over", "name": "over", "content": "Pay", "fill": "#000000" }
        ] }
    ] },
    { "type": "page", "id": "empty" }
  ]
}"##;

fn names(nodes: &[jian_ops_schema::node::PenNode]) -> Vec<&str> {
    nodes
        .iter()
        .map(|node| node.base().name.as_deref().unwrap_or(""))
        .collect()
}

#[test]
fn page_nodes_load_as_document_pages() {
    let doc = load_canonical(PAGED_DOC)
        .expect("paged document loads")
        .value;
    assert!(doc.children.is_empty());
    let pages = doc.pages.as_deref().expect("pages");
    assert_eq!(pages.len(), 2);
    assert_eq!(
        (pages[0].id.as_str(), pages[0].name.as_str()),
        ("cashier", "Cashier")
    );
    // The name is optional in pen.dev and required in `.op`.
    assert_eq!(
        (pages[1].id.as_str(), pages[1].name.as_str()),
        ("empty", "Page 2")
    );
    assert!(pages[1].children.is_empty());
    // The page's nodes still go through the pen.dev paint-order conversion.
    assert_eq!(names(&pages[0].children), ["Board B", "Board A"]);
    assert_eq!(
        names(pages[0].children[0].children().expect("board children")),
        ["over", "under"]
    );
}

#[test]
fn paged_document_opens_in_the_editor_and_round_trips() {
    let doc = load_canonical(PAGED_DOC).expect("loads").value;
    let saved = serde_json::to_string(&doc).expect("save");
    assert_eq!(load_canonical(&saved).expect("reload").value, doc);

    let state = op_editor_core::EditorState::from_document(doc);
    assert_eq!(names(state.active_children()), ["Board B", "Board A"]);
    let scene = crate::editor_state_to_active_page_layout_scene(&state);
    assert!(!scene.pages.is_empty());
}

#[test]
fn existing_pages_and_stray_nodes_are_kept() {
    let mut root = json!({
        "pages": [{ "id": "p0", "name": "Kept", "children": [] }],
        "children": [
            { "type": "rectangle", "id": "stray" },
            { "type": "page", "children": [{ "type": "frame", "id": "a" }] }
        ]
    });
    assert!(lift_page_nodes(&mut root));
    assert_eq!(root["children"], json!([]));
    assert_eq!(root["pages"][0]["name"], "Kept");
    assert_eq!(root["pages"][1]["id"], "page-2");
    assert_eq!(root["pages"][1]["children"][0]["id"], "a");
    assert_eq!(root["pages"][1]["children"][1]["id"], "stray");
}

#[test]
fn documents_without_page_nodes_are_untouched() {
    let mut root = json!({ "children": [{ "type": "frame", "id": "a" }] });
    let before = root.clone();
    assert!(!lift_page_nodes(&mut root));
    assert_eq!(root, before);
}
