//! 3D scenes travel in a rectangle's `explain`; no other `explain` text does.

use jian_ops_schema::PenDocument;
use op_collab::{
    diff_supported, DiffContext, DiffError, EditChanges, PeerNamespace, Role, SupportedNodeField,
    MAX_AUTHORED_TXN_BYTES,
};

fn layer(kind: &str, id: &str, x: f64, explain: Option<&str>) -> PenDocument {
    let mut node = serde_json::json!({ "type": kind, "id": id, "x": x });
    if let Some(text) = explain {
        node["explain"] = text.into();
    }
    serde_json::from_value(serde_json::json!({ "version": "1.0", "children": [node] })).unwrap()
}

fn empty() -> PenDocument {
    serde_json::from_str(r#"{"version":"1.0","children":[]}"#).unwrap()
}

fn diff(before: &PenDocument, after: &PenDocument) -> Result<EditChanges, DiffError> {
    let context = DiffContext::new(
        PeerNamespace::try_from("guest").unwrap(),
        Role::Editor,
        Some(0),
    );
    diff_supported(before, after, &context).map(|supported| supported.changes)
}

fn refused(result: Result<EditChanges, DiffError>) -> bool {
    matches!(
        result,
        Err(DiffError::UnsupportedNodeField { field, .. }) if field == "explain"
    )
}

#[test]
fn a_scene_can_be_edited_and_inserted() {
    let before = layer("rectangle", "a", 0., Some(r#"op:3d {"yaw":1}"#));
    let after = layer("rectangle", "a", 0., Some(r#"op:3d {"yaw":2}"#));
    let EditChanges::Property(changes) = diff(&before, &after).unwrap() else {
        panic!("editing a scene is a property edit");
    };
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].field, SupportedNodeField::Model3d);

    let inserted = layer("rectangle", "c_guest_0", 0., Some(r#"op:3d {"yaw":2}"#));
    assert!(matches!(
        diff(&empty(), &inserted),
        Ok(EditChanges::Structure(_))
    ));
}

#[test]
fn other_explain_text_stays_refused() {
    let scene = Some(r#"op:3d {"yaw":1}"#);
    for (before, after) in [
        (Some("note"), Some("other note")),
        (None, scene),
        (Some("note"), scene),
        (scene, None),
        (scene, Some("note")),
        (scene, Some("op:3d not json")),
        (scene, Some("op:3d [1]")),
    ] {
        assert!(
            refused(diff(
                &layer("rectangle", "a", 0., before),
                &layer("rectangle", "a", 0., after),
            )),
            "{before:?} -> {after:?}"
        );
    }
    for (kind, text) in [
        ("rectangle", "note"),
        ("rectangle", "op:3d not json"),
        ("ellipse", r#"op:3d {"yaw":1}"#),
    ] {
        assert!(
            refused(diff(&empty(), &layer(kind, "c_guest_0", 0., Some(text)))),
            "{kind} {text}"
        );
    }
}

#[test]
fn an_edit_too_large_to_send_is_refused_before_it_is_sent() {
    let scene = |bytes: usize| format!(r#"op:3d {{"mesh":"{}"}}"#, "a".repeat(bytes));
    let limit = MAX_AUTHORED_TXN_BYTES as usize;
    let small = layer("rectangle", "a", 0., Some(&scene(8)));

    let fits = layer("rectangle", "a", 0., Some(&scene(limit - 1024)));
    assert!(diff(&small, &fits).is_ok());

    let large = layer("rectangle", "a", 0., Some(&scene(limit)));
    assert!(matches!(
        diff(&small, &large),
        Err(DiffError::TransactionTooLarge { .. })
    ));
    // Moving the layer sends the whole node, so it meets the same limit.
    let moved = layer("rectangle", "a", 9., Some(&scene(limit)));
    assert!(matches!(
        diff(&large, &moved),
        Err(DiffError::TransactionTooLarge { .. })
    ));
}

#[test]
fn animations_must_be_valid_to_be_shared() {
    let with = |offset: f64| -> PenDocument {
        serde_json::from_value(serde_json::json!({ "version": "1.0", "children": [{
            "type": "text", "id": "a", "content": "Hi",
            "transition": { "durationMs": 200 },
            "animations": [{ "trigger": "mount", "durationMs": 400, "keyframes": [
                { "offset": 0, "values": { "opacity": 0 } },
                { "offset": offset, "values": { "opacity": 1 } }
            ]}]
        }]}))
        .unwrap()
    };
    let mut plain = serde_json::to_value(with(1.)).unwrap();
    let node = plain["children"][0].as_object_mut().unwrap();
    node.remove("transition");
    node.remove("animations");
    let plain = serde_json::from_value(plain).unwrap();

    let Ok(EditChanges::Property(changes)) = diff(&plain, &with(1.)) else {
        panic!("animating a layer is a property edit");
    };
    let fields: Vec<_> = changes.iter().map(|change| change.field).collect();
    assert_eq!(
        fields,
        [
            SupportedNodeField::Animations,
            SupportedNodeField::Transition
        ]
    );
    assert!(diff(&plain, &with(5.)).is_err());
}

#[test]
fn only_embedded_recordings_can_be_shared() {
    let with = |kind: &str, sources: &[&str]| -> PenDocument {
        let tracks: Vec<_> = (sources.iter())
            .map(|source| {
                serde_json::json!({
                    "id": source, "name": "Voice", "source": source, "durationMs": 900
                })
            })
            .collect();
        let mut node = serde_json::json!({ "type": kind, "id": "a" });
        if !tracks.is_empty() {
            node["audioTracks"] = tracks.into();
        }
        serde_json::from_value(serde_json::json!({ "version": "1.0", "children": [node] })).unwrap()
    };
    let (one, two) = ("data:audio/wav;base64,AAAA", "data:audio/mp3;base64,AAAA");
    let shared = |sources: &[&str]| diff(&with("frame", &[]), &with("frame", sources)).is_ok();
    assert!(shared(&[one, two]));
    assert!(!shared(&["file:///Users/me/voice.wav"]));
    assert!(!shared(&[one, one]));
}
