//! How two people's simultaneous edits of one layer field are combined.
//!
//! The collaboration protocol treats these fields as single values, so
//! without this any two edits of them would collide.

use jian_ops_schema::audio::AudioTrack;
use jian_ops_schema::motion::{validate_animations, NodeAnimation, Transition};
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::audio_tracks::validate_audio_tracks;
use crate::value_merge::{objects, unnamed, Merge, Merged};

/// Combine the edits `before -> desired` and `before -> current` of the node
/// field called `field` in the file format; `None` stands for an absent
/// field. Where both changed one property, `prefer_desired` says whose value
/// stays. The outer `None` means the field has no merge rules or the
/// combination would not be valid.
pub fn merge_shared_field(
    field: &str,
    before: Option<&Value>,
    desired: Option<&Value>,
    current: Option<&Value>,
    prefer_desired: bool,
) -> Option<Option<Value>> {
    let merge = Merge { prefer_desired };
    let sides = [before, desired, current];
    match field {
        "explain" => {
            let [before, desired, current] = sides.map(|side| side.and_then(Value::as_str));
            crate::model3d::merge_scene_text(before?, desired?, current?, prefer_desired)
                .map(|text| Some(text.into()))
        }
        "transition" => {
            let merged = match sides {
                [Some(before), Some(desired), Some(current)] => {
                    merge.object([before, desired, current], &[]).ok()
                }
                [before, desired, current] => merge.pick(&before, &desired, &current).cloned(),
            };
            let valid = |value: &Value| Transition::deserialize(value).is_ok();
            merged.as_ref().is_none_or(valid).then_some(merged)
        }
        "animations" => merge_animations(merge, sides),
        "audioTracks" => {
            let owners = sides.map(|side| owner_of(side.and_then(Value::as_array).cloned()));
            let (tracks, _) = merge
                .list("entries", "id", owners.each_ref(), |tracks| {
                    // A clip's length only makes sense for its own recording.
                    merge.object(tracks, &["source", "durationMs", "trimStartMs"])
                })
                .ok()?;
            let valid = |value: &Value| {
                Vec::<AudioTrack>::deserialize(value)
                    .is_ok_and(|tracks| validate_audio_tracks(&tracks).is_ok())
            };
            list_field(unnamed(tracks), valid)
        }
        "comments" => crate::comments_merge::merge_comments(merge, sides),
        "motion" => Some(merge.pick(&before, &desired, &current).cloned()),
        // Tables of named entries: everyone's entries are kept.
        "variables" | "themes" | "state" | "designMd" => {
            let empty = Value::Object(Map::new());
            let merged = merge
                .object(sides.map(|side| side.unwrap_or(&empty)), &[])
                .ok()?;
            let gone = merged.as_object().is_some_and(Map::is_empty);
            Some((!gone).then_some(merged))
        }
        _ => None,
    }
}

fn owner_of(entries: Option<Vec<Value>>) -> Map<String, Value> {
    [("entries".to_owned(), entries.unwrap_or_default().into())]
        .into_iter()
        .collect()
}

/// An emptied list is an absent field, as the editor itself writes it.
fn list_field(list: Value, valid: impl Fn(&Value) -> bool) -> Option<Option<Value>> {
    if list.as_array().is_some_and(Vec::is_empty) {
        return Some(None);
    }
    valid(&list).then_some(Some(list))
}

fn merge_animations(merge: Merge, sides: [Option<&Value>; 3]) -> Option<Option<Value>> {
    let lists = sides.map(|side| side.and_then(Value::as_array).cloned().unwrap_or_default());
    let keys = animation_keys(&lists);
    let owners: Vec<_> = (lists.into_iter().zip(keys))
        .map(|(list, keys)| {
            let entries = (list.into_iter().zip(keys))
                .map(|(animation, key)| serde_json::json!({ "key": key, "animation": animation }))
                .collect();
            owner_of(Some(entries))
        })
        .collect();
    let valid = |value: &Value| {
        Vec::<NodeAnimation>::deserialize(value)
            .is_ok_and(|list| validate_animations(&list, "animations").is_ok())
    };
    // Merged keyframes may end up out of order; then one side's are kept.
    [true, false].into_iter().find_map(|merge_keyframes| {
        let (merged, _) = merge
            .list(
                "entries",
                "key",
                [&owners[0], &owners[1], &owners[2]],
                |entries| {
                    let [b, d, c] = entries.map(|entry| &entry["animation"]);
                    let animation = animation([b, d, c], merge, merge_keyframes)?;
                    Ok(serde_json::json!({ "key": entries[2]["key"], "animation": animation }))
                },
            )
            .ok()?;
        let list = (merged.into_iter())
            .map(|(_, mut entry)| entry["animation"].take())
            .collect();
        list_field(list, valid)
    })
}

fn animation(sides: [&Value; 3], merge: Merge, merge_keyframes: bool) -> Merged<Value> {
    let maps = objects(sides)?;
    let mut merged = merge.fields(maps, &["keyframes"]);
    let [b, d, c] = maps.map(|map| map.get("keyframes").and_then(Value::as_array));
    let keyframes = match [b, d, c] {
        [Some(b), Some(d), Some(c)]
            if merge_keyframes && b.len() == d.len() && b.len() == c.len() =>
        {
            let mut keyframes = Vec::with_capacity(b.len());
            for ((b, d), c) in b.iter().zip(d).zip(c) {
                keyframes.push(keyframe([b, d, c], merge)?);
            }
            Some(keyframes)
        }
        [b, d, c] => merge.pick(&b, &d, &c).cloned(),
    };
    if let Some(keyframes) = keyframes {
        merged.insert("keyframes".into(), keyframes.into());
    }
    Ok(Value::Object(merged))
}

fn keyframe(sides: [&Value; 3], merge: Merge) -> Merged<Value> {
    let maps = objects(sides)?;
    let mut merged = merge.fields(maps, &["values"]);
    if let [Some(b), Some(d), Some(c)] = maps.map(|map| map.get("values")) {
        merged.insert("values".into(), merge.object([b, d, c], &[])?);
    }
    Ok(Value::Object(merged))
}

/// Names that tell which animations of three versions of a list are the same
/// one. Most animations have no id of their own.
fn animation_keys(lists: &[Vec<Value>; 3]) -> [Vec<String>; 3] {
    let [before, desired, current] = lists;
    let old: Vec<String> = (0..before.len())
        .map(|index| format!("old {index}"))
        .collect();
    let name = |list: &Vec<Value>, side: &str| -> Vec<String> {
        (matched(before, list).into_iter().enumerate())
            .map(|(index, found)| match found {
                Some(found) => old[found].clone(),
                None => format!("{side} {index}"),
            })
            .collect()
    };
    let mut desired_keys = name(desired, "desired");
    let current_keys = name(current, "current");
    // The same animation added on both sides is one animation.
    let mut taken = vec![false; current.len()];
    for (animation, key) in desired.iter().zip(&mut desired_keys) {
        if !key.starts_with("desired") {
            continue;
        }
        let same = |other: &Value| {
            other == animation || (id_of(animation).is_some() && id_of(other) == id_of(animation))
        };
        let twin = (0..current.len()).find(|&index| {
            !taken[index] && current_keys[index].starts_with("current") && same(&current[index])
        });
        if let Some(index) = twin {
            taken[index] = true;
            *key = current_keys[index].clone();
        }
    }
    [old, desired_keys, current_keys]
}

fn id_of(animation: &Value) -> Option<&str> {
    animation.get("id").and_then(Value::as_str)
}

fn same_id(before: &Value, after: &Value) -> bool {
    id_of(after).is_some() && id_of(after) == id_of(before)
}

/// For each entry of `after`, the entry of `before` it came from.
fn matched(before: &[Value], after: &[Value]) -> Vec<Option<usize>> {
    let mut found: Vec<Option<usize>> = vec![None; after.len()];
    let mut free: Vec<bool> = vec![true; before.len()];
    let rules: [fn(&Value, &Value) -> bool; 3] = [same_id, |b, a| a == b, alike];
    for rule in rules {
        for (index, animation) in after.iter().enumerate() {
            if found[index].is_some() {
                continue;
            }
            let origin = (0..before.len())
                .filter(|&origin| free[origin] && rule(&before[origin], animation))
                .min_by_key(|origin| origin.abs_diff(index));
            if let Some(origin) = origin {
                free[origin] = false;
                found[index] = Some(origin);
            }
        }
    }
    found
}

/// Whether one animation could be an edited version of the other: at least
/// half of their settings agree.
fn alike(before: &Value, after: &Value) -> bool {
    let (Some(before), Some(after)) = (before.as_object(), after.as_object()) else {
        return false;
    };
    let equal = (before.iter())
        .filter(|(key, value)| after.get(*key) == Some(*value))
        .count();
    let all = before.len()
        + after
            .keys()
            .filter(|key| !before.contains_key(*key))
            .count();
    equal * 2 >= all
}

#[cfg(test)]
#[path = "shared_merge_tests.rs"]
mod tests;
