use super::*;

fn state() -> EditorState {
    EditorState::from_document(
        serde_json::from_value(serde_json::json!({"version":"1.0.0","children":[
            {"id":"card","type":"frame","gap":8,"padding":[4,8],"cornerRadius":6,
                "fill":[{"type":"solid","color":"#FFFFFF"}],"children":[
                {"id":"a","type":"rectangle","fill":[{"type":"solid","color":"#2563EB"}]},
                {"id":"b","type":"rectangle","fill":[{"type":"solid","color":"#2563EB"}]},
                {"id":"t","type":"text","content":"Hi","fontSize":14,
                    "fill":[{"type":"solid","color":"#2563EB"}]}]},
            {"id":"other","type":"rectangle","fill":[{"type":"solid","color":"#2563EB"}]}
        ]}))
        .unwrap(),
    )
}

fn uses(state: &EditorState) -> Vec<(&'static str, String, usize)> {
    state
        .style_uses()
        .into_iter()
        .map(|entry| (entry.property, style_value_text(&entry.value), entry.count))
        .collect()
}

#[test]
fn lists_styles_on_the_page_or_in_the_selection() {
    let mut state = state();
    state.clear_selection();
    assert_eq!(uses(&state)[0], ("fillColor", "#2563EB".into(), 3));
    state.set_single_selection(NodeId::new("card"));
    state.toggle_selection(NodeId::new("a"));
    assert_eq!(
        uses(&state),
        [
            ("fillColor", "#2563EB".into(), 2),
            ("fillColor", "#FFFFFF".into(), 1),
            ("textColor", "#2563EB".into(), 1),
            ("fontSize", "14".into(), 1),
            ("cornerRadius", "6".into(), 1),
            ("gap", "8".into(), 1),
            ("padding", "4, 8".into(), 1),
        ]
    );
}

#[test]
fn replacing_stays_in_the_selection_and_undoes_once() {
    let mut state = state();
    state.set_single_selection(NodeId::new("card"));
    let from = state.style_uses().remove(0).value;
    let replacement = |to: &str| {
        vec![StylePropertyReplacement {
            property: "fillColor".into(),
            from: from.clone(),
            to: parse_style_value("fillColor", to).unwrap(),
        }]
    };
    assert!(state.replace_styles(replacement("#111111")));
    assert_eq!(uses(&state)[0], ("fillColor", "#111111".into(), 2));
    assert!(state.undo());
    assert_eq!(uses(&state)[0], ("fillColor", "#2563EB".into(), 2));
}

#[test]
fn typed_values_must_fit_their_property() {
    assert!(parse_style_value("fillColor", "blue-ish").is_none());
    assert!(parse_style_value("fillColor", "$brand").is_some());
    assert!(parse_style_value("fontSize", "0").is_none());
    assert!(parse_style_value("fontSize", "12, 13").is_none());
    assert!(parse_style_value("gap", "-4").is_none());
    assert_eq!(
        parse_style_value("padding", "4, 8"),
        Some(StylePropValue::NumberArray(vec![4.0, 8.0]))
    );
    assert_eq!(
        parse_style_value("cornerRadius", " 12 "),
        Some(StylePropValue::Number(12.0))
    );
}
