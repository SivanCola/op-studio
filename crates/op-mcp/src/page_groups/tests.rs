use super::*;
use serde_json::{json, Value};

#[test]
fn page_group_transport_accepts_only_declared_arrays() {
    for (tool, field, allowed) in [
        ("create_page_group", "pageIds", true),
        ("move_pages", "pageIds", true),
        ("delete_page_group", "confirmPageIds", true),
        ("delete_page_group", "pageIds", false),
        ("rename_page_group", "name", false),
    ] {
        let call = json!({"jsonrpc":"2.0","id":1,"method":"tools/call",
            "params":{"name":tool,"arguments":{(field):["a","b"]}}});
        assert_eq!(crate::parse_tool_call(&call.to_string()).is_some(), allowed);
    }
}
fn sample() -> EditorState {
    EditorState::from_document(serde_json::from_value(json!({"version":"1.0","pages":[{"id":"a","name":"List","children":[]},{"id":"b","name":"Detail","children":[]},{"id":"c","name":"List","children":[]}]})).unwrap())
}
fn args(value: Value) -> Args {
    value
        .as_object()
        .unwrap()
        .iter()
        .map(|(key, value)| {
            (
                key.clone(),
                value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string()),
            )
        })
        .collect()
}
fn apply(state: &mut EditorState, name: &'static str, value: Value) -> bool {
    let result = snapshot(state, name).call(&args(value));
    match result {
        ToolOutcome::OkWithCommand(_, cmd) => state.apply(cmd),
        _ => false,
    }
}
#[test]
fn page_groups_use_ids_preserve_order_and_reject_stale_delete() {
    let mut state = sample();
    assert!(apply(
        &mut state,
        NAMES[0],
        json!({"name":"Orders","pageIds":["b","a"]})
    ));
    assert!(apply(&mut state, NAMES[0], json!({"name":"Other"})));
    let orders = state.page_groups[0].id.clone();
    let other = state.page_groups[1].id.clone();
    assert_eq!(state.page_groups[0].page_ids, ["a", "b"]);
    assert!(apply(
        &mut state,
        NAMES[1],
        json!({"name":"Archive","groupId":other})
    ));
    assert!(apply(
        &mut state,
        NAMES[3],
        json!({"groupId":orders,"index":2})
    ));
    assert_eq!(state.page_blocks()[2].group.as_ref(), Some(&orders));
    let pending = snapshot(&state, NAMES[4]).call(&args(
        json!({"groupId":orders,"deletePages":true,"confirmPageIds":["a","b"]}),
    ));
    let ToolOutcome::OkWithCommand(_, delete) = pending else {
        panic!("Expected guarded delete")
    };
    assert!(apply(
        &mut state,
        NAMES[2],
        json!({"groupId":other,"pageIds":["a","c"]})
    ));
    assert!(!state.apply(delete));
    assert_eq!(state.page_groups[0].page_ids, ["c", "a"]);
    assert!(apply(
        &mut state,
        NAMES[2],
        json!({"pageIds":["c"],"index":0})
    ));
    assert!(state.group_at_page(0).is_none());
    assert!(!apply(
        &mut state,
        NAMES[4],
        json!({"groupId":orders,"deletePages":true})
    ));
    assert!(apply(
        &mut state,
        NAMES[4],
        json!({"groupId":orders,"deletePages":true,"confirmPageIds":["b"]})
    ));
    assert_eq!(state.page_count(), 2);
    assert!(apply(&mut state, NAMES[4], json!({"groupId":other})));
    assert_eq!(state.page_count(), 2);
    assert!(state.page_groups.is_empty());
}
#[test]
fn page_groups_reject_unknown_ids_duplicates_and_deleting_the_last_pages() {
    let mut state = sample();
    assert!(!apply(
        &mut state,
        NAMES[0],
        json!({"name":"A","pageIds":["a","a"]})
    ));
    assert!(!apply(
        &mut state,
        NAMES[0],
        json!({"name":"A","pageIds":["missing"]})
    ));
    assert!(apply(
        &mut state,
        NAMES[0],
        json!({"name":"A","pageIds":["a","b","c"]})
    ));
    let id = state.page_groups[0].id.clone();
    assert!(!apply(
        &mut state,
        NAMES[4],
        json!({"groupId":id,"deletePages":true,"confirmPageIds":["a","b","c"]})
    ));
    state.editor_ui.preview.mode = true;
    assert!(!apply(
        &mut state,
        NAMES[1],
        json!({"groupId":id,"name":"Blocked"})
    ));
    assert_eq!(state.page_count(), 3);
}
