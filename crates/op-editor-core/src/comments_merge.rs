//! Combining two people's simultaneous edits of the canvas comments.
//!
//! Threads are told apart by their id. A thread's message log only ever
//! grows by appending, so replies written at the same moment are all kept; a
//! message has no id of its own and is recognised by its whole content.

use serde_json::{Map, Value};

use crate::comments::CanvasComment;
use crate::value_merge::{objects, unnamed, Conflict, Merge, Merged};
use serde::Deserialize;

/// Merge the document's `comments`; see [`crate::shared_merge`]. The outer
/// `None` means the combination would not be valid.
pub(crate) fn merge_comments(merge: Merge, sides: [Option<&Value>; 3]) -> Option<Option<Value>> {
    let owners = sides.map(|side| {
        let threads = side.and_then(Value::as_array).cloned().unwrap_or_default();
        Map::from_iter([("threads".to_owned(), Value::from(threads))])
    });
    let (threads, _) = merge
        .list("threads", "id", owners.each_ref(), |sides| {
            merge_thread(merge, sides)
        })
        .ok()?;
    if threads.is_empty() {
        // The editor writes no comments as an absent field.
        return Some(None);
    }
    let merged = unnamed(threads);
    Vec::<CanvasComment>::deserialize(&merged)
        .is_ok()
        .then_some(Some(merged))
}

fn merge_thread(merge: Merge, sides: [&Value; 3]) -> Merged<Value> {
    let maps = objects(sides)?;
    let mut merged = merge.fields(maps, &["messages"]);
    let mut logs = Vec::with_capacity(3);
    for map in maps {
        logs.push(
            map.get("messages")
                .and_then(Value::as_array)
                .ok_or(Conflict)?,
        );
    }
    merged.insert(
        "messages".into(),
        merge_messages(logs[0], logs[1], logs[2]).into(),
    );
    Ok(Value::Object(merged))
}

/// `current` with the messages `desired` added at the end and without the
/// ones it took back (undoing a reply).
fn merge_messages(before: &[Value], desired: &[Value], current: &[Value]) -> Vec<Value> {
    let kept = |message: &&Value| desired.contains(message) || !before.contains(message);
    let added = |message: &&Value| !before.contains(message) && !current.contains(message);
    (current.iter().filter(kept))
        .chain(desired.iter().filter(added))
        .cloned()
        .collect()
}

#[cfg(test)]
#[path = "comments_merge_tests.rs"]
mod tests;
