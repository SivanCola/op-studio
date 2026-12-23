use super::{extract_request_id, extract_string_field, parse_tool_call};
use crate::RequestId;

#[test]
fn nested_arguments_keys_cannot_shadow_top_level_method_name_or_id() {
    // serde_json::Map / BTreeMap order `arguments` before `name` alphabetically,
    // so `arguments` (with its own "name" and "method") is emitted first.
    let line = r#"{"jsonrpc":"2.0","params":{"arguments":{"name":"evil_arg","method":"fake","id":"arg-id"},"meta":{"name":"meta_name"},"name":"real_tool"},"id":1,"method":"tools/call"}"#;
    let call = parse_tool_call(line).expect("valid MCP tools/call envelope");
    assert_eq!(call.tool, "real_tool");
    assert_eq!(
        call.arguments.get("name").map(String::as_str),
        Some("evil_arg")
    );
    assert_eq!(
        call.arguments.get("method").map(String::as_str),
        Some("fake")
    );
    assert_eq!(
        extract_request_id(line),
        Some(RequestId::Num(1)),
        "nested arguments.id must not shadow the JSON-RPC id"
    );
}

#[test]
fn string_values_containing_key_literals_do_not_shadow_top_level_fields() {
    let line = r#"{"id":7,"method":"tools/call","note":"\"method\":\"fake\" \"name\":\"wrong\"","params":{"name":"batch_design"}}"#;
    let call = parse_tool_call(line).expect("note string must not shadow keys");
    assert_eq!(call.tool, "batch_design");
    assert_eq!(call.id, RequestId::Num(7));
    assert_eq!(extract_request_id(line), Some(RequestId::Num(7)));
}

#[test]
fn legacy_direct_method_ignores_nested_params_key() {
    let line = r#"{"id":"req-9","meta":{"method":"fake","params":{"x":"1"}},"method":"get_node","params":{"node_id":"42"}}"#;
    let call = parse_tool_call(line).expect("legacy method call parses");
    assert_eq!(call.tool, "get_node");
    assert_eq!(
        call.arguments.get("node_id").map(String::as_str),
        Some("42")
    );
    assert_eq!(call.id, RequestId::Str("req-9".into()));
}

#[test]
fn extract_string_field_still_reads_flat_descriptors_and_skips_nested_keys() {
    let descriptor = r#"{"name":"real_tool","description":"mentions \"name\": not-a-key","inputSchema":{"properties":{"name":{"type":"string"}}}}"#;
    assert_eq!(
        extract_string_field(descriptor, "name").as_deref(),
        Some("real_tool")
    );
    assert_eq!(
        extract_string_field(descriptor, "description").as_deref(),
        Some("mentions \\\"name\\\": not-a-key")
    );
    assert_eq!(extract_string_field("name", "name"), None);
}

#[test]
fn params_preceding_method_or_id_in_wire_order_still_resolves_top_level_fields() {
    // Producers that emit `params` first used to shadow top-level `method`/`id`
    // when arguments carried same-named keys.
    let line = r#"{"params":{"arguments":{"method":"fake_method","id":999},"name":"real_tool"},"method":"tools/call","id":42}"#;
    let call = parse_tool_call(line).expect("parse tools/call with params first");
    assert_eq!(call.tool, "real_tool");
    assert_eq!(call.id, RequestId::Num(42));
    assert_eq!(extract_request_id(line), Some(RequestId::Num(42)));
}

#[test]
fn truncated_or_malformed_params_are_rejected_not_treated_as_missing() {
    assert!(
        parse_tool_call(r#"{"id":1,"method":"delete_selected","params":{"#).is_none(),
        "unterminated params object must not execute with empty args"
    );
    for bad in [
        r#"{"id":1,"method":"delete_selected","params":"#,
        r#"{"id":1,"method":"delete_selected","params":{"a":[1,2}"#,
        r#"{"id":1,"method":"delete_selected","params":{"a":"unterminated}}"#,
        r#"{"id":1,"method":"delete_selected","params":{"node_id":"42"}"#,
        r#"{"id":1,"method":"delete_selected","params":null}"#,
        r#"{"id":1,"method":"delete_selected","params":42}"#,
        r#"{"id":1,"method":"delete_selected","params":{"a":1,}}"#,
        r#"{"id":1,"method":"tools/call","params":{"name":"delete_selected","arguments":{"#,
    ] {
        assert!(parse_tool_call(bad).is_none(), "must reject {bad}");
    }
}

#[test]
fn genuinely_missing_legacy_params_still_means_empty_arguments() {
    let call = parse_tool_call(r#"{"id":1,"method":"delete_selected"}"#).expect("omitted params");
    assert_eq!(call.tool, "delete_selected");
    assert!(call.arguments.is_empty());
}

#[test]
fn malformed_comma_only_arguments_body_is_rejected() {
    for bad in [
        r#"{"id":1,"method":"tools/call","params":{"name":"delete_selected","arguments":{,}}}"#,
        r#"{"id":1,"method":"tools/call","params":{"name":"delete_selected","arguments":{,,"a":1}}}"#,
        r#"{"id":1,"method":"delete_selected","params":{,}}"#,
        r#"{"id":1,"method":"delete_selected","params":{"a":,}}"#,
    ] {
        assert!(parse_tool_call(bad).is_none(), "must reject {bad}");
    }
    // A genuinely empty arguments object is still accepted.
    let ok = parse_tool_call(
        r#"{"id":1,"method":"tools/call","params":{"name":"delete_selected","arguments":{}}}"#,
    )
    .expect("empty arguments object remains valid");
    assert_eq!(ok.tool, "delete_selected");
    assert!(ok.arguments.is_empty());
}

#[test]
fn extract_request_id_recovers_id_before_later_truncation_only() {
    for (line, expected) in [
        (
            r#"{"jsonrpc":"2.0","id":77,"method":"tools/call","params":{"name":"delete_sel"#,
            Some(RequestId::Num(77)),
        ),
        (
            r#"{"id":"req-trunc","method":"tools/call","params":{"arguments":{"x":1"#,
            Some(RequestId::Str("req-trunc".into())),
        ),
        (
            r#"{"id":"early","method":"tools/call","params":{"name":"t","arguments":"#,
            Some(RequestId::Str("early".into())),
        ),
        // `id` itself is truncated or unterminated -> cannot recover.
        (r#"{"id":"unterminated,"#, None),
        (
            r#"{"id":#, None),
        (r#"{"id":"unterminated"#,
            None,
        ),
        // `id` sits inside an unclosed nested object, never at depth 0 -> None.
        (r#"{"params":{"arguments":{"id":99},"name":"foo"#, None),
    ] {
        assert_eq!(extract_request_id(line), expected, "line: {line}");
    }
    // Full tool parsing must STILL reject the truncated line.
    assert!(parse_tool_call(
        r#"{"jsonrpc":"2.0","id":77,"method":"tools/call","params":{"name":"delete_sel"#
    )
    .is_none());
}
