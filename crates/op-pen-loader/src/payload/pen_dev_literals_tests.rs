//! pen.dev variables in literal-only fields resolve on load (issue #362).

use super::*;
use crate::payload::load_canonical;

fn load(node: Value) -> Value {
    let source = json!({
        "version": "2.28",
        "themes": { "mode": ["light", "dark"] },
        "variables": {
            "n": { "type": "number", "value": 5 },
            "half": { "type": "number", "value": 50 },
            "alias": { "type": "number", "value": "$n" },
            "loop": { "type": "number", "value": "$loop" },
            "on": { "type": "boolean", "value": true },
            "style": { "type": "string", "value": "italic" },
            "themed": { "type": "number", "value": [
                { "value": 1 },
                { "value": 2, "theme": { "mode": "light" } },
                { "value": 3, "theme": { "mode": "dark" } }
            ] }
        },
        "children": [{ "type": "page", "id": "page", "children": [node] }]
    });
    let doc = load_canonical(&source.to_string())
        .expect("pen.dev document loads")
        .value;
    serde_json::to_value(&doc.pages.expect("pages")[0].children[0]).expect("serialize")
}

#[test]
fn node_fields_take_the_default_theme_value() {
    let node = load(json!({
        "type": "text", "id": "t", "rotation": "$themed", "flipX": "$on", "underline": "$on",
        "letterSpacing": "$alias", "lineHeight": "$missing", "fontStyle": "$style",
        "fontSize": "$n", "opacity": "$half"
    }));
    assert_eq!(node["rotation"], 2.0);
    assert_eq!(node["flipX"], true);
    assert_eq!(node["underline"], true);
    assert_eq!(node["letterSpacing"], 5.0);
    assert_eq!(node["fontStyle"], "italic");
    assert!(node.get("lineHeight").is_none());
    // Fields that can hold a link keep it.
    assert_eq!(node["fontSize"], "$n");
    assert_eq!(node["opacity"], "$half");
}

#[test]
fn shape_fields_resolve_with_their_units() {
    let ellipse = load(
        json!({ "type": "ellipse", "id": "e", "innerRadius": "$half", "sweepAngle": "$loop" }),
    );
    assert_eq!(ellipse["innerRadius"], 0.5);
    assert!(ellipse.get("sweepAngle").is_none());

    let polygon =
        load(json!({ "type": "polygon", "id": "p", "polygonCount": "$n", "cornerRadius": "$n" }));
    assert_eq!(polygon["polygonCount"], 5);
    assert_eq!(polygon["cornerRadius"], 5.0);
}

#[test]
fn paint_stroke_and_effect_fields_resolve() {
    let node = load(json!({
        "type": "frame", "id": "f", "clip": "$on", "cornerRadius": "$n",
        "fill": { "type": "gradient", "gradientType": "linear", "opacity": "$half", "rotation": "$n",
                  "colors": [{ "color": "#000000", "position": 0 }, { "color": "#FFFFFF", "position": "$n" }] },
        "stroke": "#000000", "strokeWidth": { "top": "$n", "left": 1 },
        "effect": { "type": "shadow", "blur": "$n", "offset": { "x": 0, "y": "$n" } }
    }));
    assert_eq!(node["clipContent"], true);
    assert_eq!(node["cornerRadius"], "$n");
    assert_eq!(node["fill"][0]["opacity"], 0.5);
    assert_eq!(node["fill"][0]["angle"], 355.0);
    assert_eq!(node["fill"][0]["stops"][1]["offset"], 5.0);
    assert_eq!(
        node["stroke"]["thickness"],
        json!({ "top": 5.0, "left": 1.0 })
    );
    assert_eq!(node["effects"][0]["blur"], 5.0);
    assert_eq!(node["effects"][0]["offsetY"], 5.0);
}
