//! pen.dev 2.28 node kinds degrade instead of rejecting the file (#362).

use super::*;
use crate::payload::load_canonical;

/// Load `nodes` on one pen.dev page and return them re-serialized by id.
fn load(nodes: Value) -> HashMap<String, Value> {
    let source = json!({
        "version": "2.28",
        "children": [{ "type": "page", "id": "page", "children": nodes }]
    });
    let doc = load_canonical(&source.to_string())
        .expect("pen.dev document loads")
        .value;
    let pages = doc.pages.expect("pages");
    pages[0]
        .children
        .iter()
        .map(|node| serde_json::to_value(node).expect("serialize"))
        .map(|node| (node["id"].as_str().expect("id").to_owned(), node))
        .collect()
}

#[test]
fn component_sets_become_frames_and_refs_pick_their_variant() {
    let nodes = load(json!([
        { "type": "variants", "id": "button", "reusable": { "size": ["s", "l"], "tone": ["plain", "loud"] },
          "children": [
            { "type": "frame", "id": "small", "reusable": { "size": "s" } },
            { "type": "frame", "id": "row", "children": [
              { "type": "frame", "id": "large-loud", "reusable": { "size": "l", "tone": "loud" } },
              { "type": "frame", "id": "large", "reusable": { "size": "l" } }
            ] }
          ] },
        { "type": "ref", "id": "default", "ref": "button" },
        { "type": "ref", "id": "l", "ref": "button", "variant": { "size": "l" } },
        { "type": "ref", "id": "l-loud", "ref": "button", "variant": { "size": "l", "tone": "loud" } },
        { "type": "ref", "id": "unknown", "ref": "button", "variant": { "size": "xl" } }
    ]));
    assert_eq!(nodes["button"]["type"], "frame");
    assert!(nodes["button"].get("reusable").is_none());
    assert_eq!(nodes["button"]["children"][0]["reusable"], true);
    assert_eq!(nodes["default"]["ref"], "small");
    assert_eq!(nodes["l"]["ref"], "large");
    assert_eq!(nodes["l-loud"]["ref"], "large-loud");
    assert_eq!(nodes["unknown"]["ref"], "small");
}

#[test]
fn live_content_nodes_keep_their_box() {
    let nodes = load(json!([
        { "type": "browser", "id": "web", "x": 5, "width": 320, "height": 200, "url": "https://pen.dev" },
        { "type": "script", "id": "gen", "width": 40, "height": 30, "scriptUri": "grid.js", "inputs": { "n": 3 } }
    ]));
    let web = &nodes["web"];
    assert_eq!(
        (&web["type"], &web["name"]),
        (&json!("frame"), &json!("https://pen.dev"))
    );
    assert_eq!((&web["x"], &web["width"]), (&json!(5.0), &json!(320.0)));
    assert_eq!(web["fill"][0]["color"], "#FFFFFF");
    assert_eq!(nodes["gen"]["type"], "frame");
    assert_eq!(nodes["gen"]["height"], 30.0);
}

#[test]
fn omitted_optional_fields_take_pen_dev_defaults() {
    let nodes = load(json!([
        { "type": "note", "id": "note" },
        { "type": "icon", "id": "icon", "library": "lucide" },
        { "type": "polygon", "id": "polygon" },
        { "type": "frame", "id": "slot", "slot": false },
        { "type": "rectangle", "id": "image", "fill": { "type": "image" } }
    ]));
    assert_eq!(nodes["note"]["content"], "");
    assert_eq!(nodes["icon"]["iconFontName"], "");
    // pen.dev draws nothing without a corner count.
    assert_eq!(nodes["polygon"]["visible"], false);
    assert!(nodes["slot"].get("slot").is_none());
    assert_eq!(nodes["image"]["fill"][0]["url"], "");
}

#[test]
fn mesh_gradients_and_blend_modes_are_respelled() {
    let nodes = load(json!([
        { "type": "rectangle", "id": "mesh", "fill": {
            "type": "mesh_gradient", "columns": 3, "rows": 2, "blendMode": "softLight",
            "colors": ["#000001", "#000002", "#000003", "#000004", "#000005", "#000006"] } },
        { "type": "rectangle", "id": "partial", "fill": {
            "type": "mesh_gradient", "columns": 3, "rows": 2, "colors": ["#000001"] } },
        { "type": "rectangle", "id": "blend", "fill": [
            { "type": "color", "color": "#000000", "blendMode": "light" },
            { "type": "color", "color": "#000000", "blendMode": "someday" }] }
    ]));
    let mesh = &nodes["mesh"]["fill"][0];
    assert_eq!((&mesh["rows"], &mesh["cols"]), (&json!(2), &json!(3)));
    assert_eq!(
        mesh["stops"][4],
        json!({ "row": 1, "col": 1, "color": "#000005" })
    );
    assert_eq!(mesh["blendMode"], "soft_light");
    assert_eq!(nodes["partial"]["fill"], json!([]));
    assert_eq!(nodes["blend"]["fill"][0]["blendMode"], "lighten");
    assert!(nodes["blend"]["fill"][1].get("blendMode").is_none());
}
