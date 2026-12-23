use serde_json::{json, Value};

use crate::shared_merge::merge_shared_field;

fn message(text: &str) -> Value {
    json!({ "author": { "kind": "user", "name": "Ada" }, "text": text, "createdAt": 1 })
}

fn thread(id: &str, status: &str, texts: &[&str]) -> Value {
    let messages: Vec<Value> = texts.iter().map(|text| message(text)).collect();
    json!({ "id": id, "status": status, "anchor": { "x": 1.0, "y": 2.0 }, "messages": messages })
}

fn merge(before: Value, desired: Value, current: Value) -> Option<Value> {
    let side = |value: &Value| (!value.is_null()).then(|| value.clone());
    let sides = [&before, &desired, &current].map(side);
    let [before, desired, current] = sides.each_ref().map(Option::as_ref);
    merge_shared_field("comments", before, desired, current, true).expect("comments always merge")
}

#[test]
fn threads_opened_at_once_are_both_kept() {
    let mine = thread("a", "pending", &["mine"]);
    let theirs = thread("b", "pending", &["theirs"]);
    let merged = merge(Value::Null, json!([mine]), json!([theirs])).unwrap();
    assert_eq!(merged.as_array().unwrap().len(), 2);
    assert!(merged.as_array().unwrap().contains(&mine));
    assert!(merged.as_array().unwrap().contains(&theirs));
}

#[test]
fn simultaneous_replies_and_a_status_change_all_survive() {
    let merged = merge(
        json!([thread("a", "pending", &["open"])]),
        json!([thread("a", "pending", &["open", "mine"])]),
        json!([thread("a", "addressed", &["open", "theirs"])]),
    );
    let expected = thread("a", "addressed", &["open", "theirs", "mine"]);
    assert_eq!(merged, Some(json!([expected])));
}

#[test]
fn taking_back_a_reply_leaves_later_ones() {
    let merged = merge(
        json!([thread("a", "pending", &["open", "mine"])]),
        json!([thread("a", "pending", &["open"])]),
        json!([thread("a", "pending", &["open", "mine", "later"])]),
    );
    let expected = thread("a", "pending", &["open", "later"]);
    assert_eq!(merged, Some(json!([expected])));
}

#[test]
fn deleting_the_last_thread_removes_the_field() {
    let only = json!([thread("a", "pending", &["open"])]);
    assert_eq!(merge(only.clone(), Value::Null, only), None);
}

#[test]
fn deleting_one_thread_keeps_a_new_one() {
    let a = thread("a", "pending", &["open"]);
    let b = thread("b", "pending", &["new"]);
    let merged = merge(json!([a]), Value::Null, json!([a, b]));
    assert_eq!(merged, Some(json!([b])));
}
