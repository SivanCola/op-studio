use super::*;
use serde_json::json;

fn fade(ms: u64) -> Value {
    json!({
        "trigger": "mount", "durationMs": ms, "easing": "linear",
        "keyframes": [
            { "offset": 0.0, "values": { "opacity": 0.0 } },
            { "offset": 0.5, "values": { "opacity": 0.5 } },
            { "offset": 1.0, "values": { "opacity": 1.0 } }
        ]
    })
}

fn slide() -> Value {
    json!({
        "trigger": "inView", "durationMs": 700, "easing": "easeOut", "delayMs": 50,
        "keyframes": [
            { "offset": 0.0, "values": { "y": 40.0 } },
            { "offset": 1.0, "values": { "y": 0.0 } }
        ]
    })
}

fn merge(field: &str, before: Value, desired: Value, current: Value) -> Value {
    let side = |value: &Value| (!value.is_null()).then(|| value.clone());
    let sides = [side(&before), side(&desired), side(&current)];
    let [b, d, c] = sides.each_ref().map(Option::as_ref);
    merge_shared_field(field, b, d, c, true)
        .expect("the edits combine")
        .unwrap_or_default()
}

#[test]
fn animations_added_by_two_people_are_both_kept() {
    let merged = merge(
        "animations",
        Value::Null,
        json!([fade(400)]),
        json!([slide()]),
    );
    assert_eq!(merged, json!([slide(), fade(400)]));
    // Unless they added the same one.
    let merged = merge(
        "animations",
        Value::Null,
        json!([fade(400)]),
        json!([fade(400)]),
    );
    assert_eq!(merged, json!([fade(400)]));
}

#[test]
fn edits_to_one_animation_are_merged_setting_by_setting() {
    let mut longer = fade(400);
    longer["durationMs"] = 900.into();
    longer["keyframes"][1]["offset"] = 0.25.into();
    let mut softer = fade(400);
    softer["delayMs"] = 120.into();
    softer["keyframes"][1]["values"]["opacity"] = 0.8.into();
    softer["keyframes"][2]["values"]["x"] = 10.0.into();

    let merged = merge(
        "animations",
        json!([slide(), fade(400)]),
        json!([slide(), longer]),
        json!([softer]),
    );
    let mut both = longer;
    both["delayMs"] = 120.into();
    both["keyframes"][1]["values"]["opacity"] = 0.8.into();
    both["keyframes"][2]["values"]["x"] = 10.0.into();
    assert_eq!(merged, json!([both]));
}

#[test]
fn the_later_value_wins_and_undo_leaves_it_alone() {
    let sides = [fade(400), fade(500), fade(600)].map(|animation| json!([animation]));
    let [before, desired, current] = &sides;
    for (prefer_desired, kept) in [(true, desired), (false, current)] {
        let merged = merge_shared_field(
            "animations",
            Some(before),
            Some(desired),
            Some(current),
            prefer_desired,
        );
        assert_eq!(merged, Some(Some(kept.clone())));
    }
}

#[test]
fn keyframes_that_no_longer_fit_together_come_from_one_person() {
    let mut before = fade(400);
    before["keyframes"][1]["offset"] = 0.3.into();
    let extra = json!({ "offset": 0.6, "values": { "opacity": 0.7 } });
    before["keyframes"].as_array_mut().unwrap().insert(2, extra);
    let (mut mine, mut theirs) = (before.clone(), before.clone());
    mine["keyframes"][1]["offset"] = 0.5.into();
    theirs["keyframes"][2]["offset"] = 0.4.into();
    let merged = merge(
        "animations",
        json!([before]),
        json!([mine.clone()]),
        json!([theirs]),
    );
    assert_eq!(merged, json!([mine]));

    let mut fewer = fade(400);
    fewer["keyframes"].as_array_mut().unwrap().remove(1);
    let merged = merge(
        "animations",
        json!([fade(400)]),
        json!([fewer.clone()]),
        json!([mine]),
    );
    assert_eq!(merged, json!([fewer]));
}

#[test]
fn removing_every_animation_clears_the_field() {
    let merged = merge(
        "animations",
        json!([slide(), fade(400)]),
        json!([slide()]),
        json!([fade(400)]),
    );
    assert_eq!(merged, Value::Null);
}

#[test]
fn transitions_and_soundtracks_are_merged() {
    let merged = merge(
        "transition",
        json!({ "durationMs": 200 }),
        json!({ "durationMs": 300 }),
        json!({ "durationMs": 200, "delayMs": 40 }),
    );
    assert_eq!(merged, json!({ "durationMs": 300, "delayMs": 40 }));

    let track = |id: &str, volume: f64| {
        json!({
            "id": id, "name": id, "source": "data:audio/wav;base64,AAAA", "durationMs": 900,
            "startMs": 0, "trimStartMs": 0, "volume": volume, "muted": false, "trigger": "mount"
        })
    };
    let merged = merge(
        "audioTracks",
        json!([track("a", 1.0)]),
        json!([track("a", 0.5), track("b", 1.0)]),
        json!([track("a", 1.0), track("c", 1.0)]),
    );
    assert_eq!(
        merged,
        json!([track("a", 0.5), track("c", 1.0), track("b", 1.0)])
    );
    assert!(merge_shared_field("fill", None, None, None, true).is_none());
}
