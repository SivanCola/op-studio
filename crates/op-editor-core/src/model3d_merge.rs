//! Three-way merge of 3D scenes edited by two people at once.
//!
//! A scene travels as one text field, so without this any two edits of the
//! same 3D layer would collide. Parts, animation clips and their tracks are
//! matched by name and merged property by property; two different values for
//! the same property are still a conflict.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

use super::{Model3d, PREFIX};

/// Two edits that cannot both be kept.
struct Conflict;
type Merged<T> = Result<T, Conflict>;
type Named = Vec<(String, Value)>;

/// Where one person left off, relative to the scene both started from.
const VIEW_STATE: [&str; 3] = ["active", "playing", "time"];

/// Combine the edits `before -> desired` and `before -> current`. `None` when
/// they overlap or the combination is not a valid scene. With `insist` the
/// author asked for their edit anyway, so `desired` wins where they overlap.
pub fn merge_scene_text(
    before: &str,
    desired: &str,
    current: &str,
    insist: bool,
) -> Option<String> {
    let merge = Merge { insist };
    let read = |text: &str| Model3d::parse(text.strip_prefix(PREFIX)?).ok();
    let (before, desired, current) = (read(before)?, read(desired)?, read(current)?);
    if bones_moved_under_edits(&before, &desired, &current) {
        return None;
    }
    let value = |model: &Model3d| serde_json::to_value(model).ok();
    let merged = merge
        .scene(&value(&before)?, &value(&desired)?, &value(&current)?)
        .ok()?;
    let mut merged: Model3d = serde_json::from_str(&merged.to_string()).ok()?;
    if let Some(rig) = &mut merged.rig {
        let duration = rig.clips.get(rig.active)?.duration;
        rig.time = rig.time.clamp(0., duration.max(0.));
    }
    merged.encode().ok()
}

/// Tracks and bindings name bones by position, so a changed skeleton cannot be
/// combined with the other person's new tracks or bindings.
fn bones_moved_under_edits(before: &Model3d, desired: &Model3d, current: &Model3d) -> bool {
    let bones = |m: &Model3d| m.rig.as_ref().map(|rig| rig.bones.clone());
    let uses_changed = |m: &Model3d| {
        let clips = |m: &Model3d| m.rig.as_ref().map(|rig| rig.clips.clone());
        let skins = |m: &Model3d| {
            (m.parts.iter())
                .filter_map(|part| Some((part.id.clone(), part.skin.clone()?)))
                .collect::<Vec<_>>()
        };
        clips(m) != clips(before) || skins(m) != skins(before)
    };
    let (old, mine, theirs) = (bones(before), bones(desired), bones(current));
    mine != theirs
        && ((mine != old && uses_changed(current)) || (theirs != old && uses_changed(desired)))
}

struct Merge {
    insist: bool,
}

impl Merge {
    fn pick<T: PartialEq + Clone>(&self, before: &T, desired: &T, current: &T) -> Merged<T> {
        if desired == before || desired == current {
            Ok(current.clone())
        } else if current == before || self.insist {
            Ok(desired.clone())
        } else {
            Err(Conflict)
        }
    }

    fn scene(&self, before: &Value, desired: &Value, current: &Value) -> Merged<Value> {
        let [b, d, c] = objects([before, desired, current])?;
        let (parts, renamed) = self.list("parts", "id", [b, d, c], |parts| self.part(parts))?;
        let mut merged = self.fields([b, d, c], &["parts", "active", "rig"])?;
        let active = active_name("parts", "id", [b, d, c], &renamed);
        merged.insert("active".into(), position(&parts, active).into());
        merged.insert("parts".into(), unnamed(parts));
        let rigs = [b, d, c].map(|scene| scene.get("rig"));
        let rig = match rigs {
            [Some(b), Some(d), Some(c)] => Some(self.rig([b, d, c])?),
            [b, d, c] => self.pick(&b, &d, &c)?.cloned(),
        };
        if let Some(rig) = rig {
            merged.insert("rig".into(), rig);
        }
        Ok(Value::Object(merged))
    }

    fn rig(&self, rigs: [&Value; 3]) -> Merged<Value> {
        let rigs = objects(rigs)?;
        let (clips, renamed) = self.list("clips", "name", rigs, |clips| {
            let clips = objects(clips)?;
            let mut merged = self.fields(clips, &["tracks"])?;
            let tracks = match self.list("tracks", "bone", clips, |tracks| self.object(tracks, &[]))
            {
                Ok((tracks, _)) => unnamed(tracks),
                Err(Conflict) => {
                    let [b, d, c] = clips.map(|clip| clip.get("tracks"));
                    self.pick(&b, &d, &c)?.cloned().ok_or(Conflict)?
                }
            };
            merged.insert("tracks".into(), tracks);
            Ok(Value::Object(merged))
        })?;
        let mut merged = self.fields(rigs, &["clips", "active"])?;
        let active = active_name("clips", "name", rigs, &renamed);
        merged.insert("active".into(), position(&clips, active).into());
        merged.insert("clips".into(), unnamed(clips));
        Ok(Value::Object(merged))
    }

    /// The base shape and its sculpted mesh are one choice: switching the shape
    /// drops the mesh.
    fn part(&self, parts: [&Value; 3]) -> Merged<Value> {
        self.object(parts, &["kind", "surface"])
    }

    fn object(&self, values: [&Value; 3], together: &[&str]) -> Merged<Value> {
        let maps = objects(values)?;
        let mut merged = self.fields(maps, together)?;
        let group = maps.map(|map| {
            (together.iter())
                .filter_map(|key| Some((key.to_string(), map.get(*key)?.clone())))
                .collect::<Vec<_>>()
        });
        merged.extend(self.pick(&group[0], &group[1], &group[2])?);
        Ok(Value::Object(merged))
    }

    fn fields(&self, maps: [&Map<String, Value>; 3], skip: &[&str]) -> Merged<Map<String, Value>> {
        let keys: BTreeSet<&String> = maps.iter().flat_map(|map| map.keys()).collect();
        let mut merged = Map::new();
        for key in keys {
            if skip.contains(&key.as_str()) {
                continue;
            }
            let [b, d, c] = maps.map(|map| map.get(key));
            let value = match self.pick(&b, &d, &c) {
                Ok(value) => value,
                Err(Conflict) if VIEW_STATE.contains(&key.as_str()) => d,
                Err(Conflict) => return Err(Conflict),
            };
            if let Some(value) = value {
                merged.insert(key.clone(), value.clone());
            }
        }
        Ok(merged)
    }

    /// Merge lists whose entries are told apart by `key`. Entries both people
    /// added under one name are both kept; the returned map gives the new names of
    /// the ones from `desired`.
    fn list(
        &self,
        list: &str,
        key: &str,
        owners: [&Map<String, Value>; 3],
        merge: impl Fn([&Value; 3]) -> Merged<Value>,
    ) -> Merged<(Named, BTreeMap<String, String>)> {
        let mut lists = Vec::new();
        for owner in owners {
            lists.push(named(owner, list, key)?);
        }
        let maps: Vec<BTreeMap<&str, &Value>> = (lists.iter())
            .map(|list| {
                list.iter()
                    .map(|(name, value)| (name.as_str(), value))
                    .collect()
            })
            .collect();
        if maps
            .iter()
            .zip(&lists)
            .any(|(map, list)| map.len() != list.len())
        {
            return Err(Conflict);
        }
        let names: BTreeSet<&str> = maps.iter().flat_map(|map| map.keys().copied()).collect();
        let mut merged: BTreeMap<String, Value> = BTreeMap::new();
        let mut renamed = BTreeMap::new();
        for name in &names {
            let [b, d, c] = [0, 1, 2].map(|i| maps[i].get(name).copied());
            let value = match (b, d, c) {
                (Some(b), Some(d), Some(c)) => Some(merge([b, d, c])?),
                (None, Some(d), Some(c)) if d != c => {
                    let mut added = d.clone();
                    let field = added
                        .get_mut(key)
                        .filter(|v| v.is_string())
                        .ok_or(Conflict)?;
                    let fresh = free_name(name, |new| {
                        names.contains(new) || renamed.values().any(|used| used == new)
                    });
                    *field = fresh.clone().into();
                    merged.insert(fresh.clone(), added);
                    renamed.insert(name.to_string(), fresh);
                    Some(c.clone())
                }
                _ => self.pick(&b, &d, &c)?.cloned(),
            };
            if let Some(value) = value {
                merged.insert(name.to_string(), value);
            }
        }
        let mut result = Vec::with_capacity(merged.len());
        for name in self.order(&lists)? {
            let name = name.to_string();
            if let Some(value) = merged.remove(&name) {
                result.push((name, value));
            }
        }
        // Renamed additions, and any the chosen order did not know about.
        let additions = lists[1].iter().chain(&lists[2]).map(|(name, _)| name);
        for name in additions
            .flat_map(|name| [Some(name), renamed.get(name)])
            .flatten()
        {
            if let Some(value) = merged.remove(name) {
                result.push((name.clone(), value));
            }
        }
        Ok((result, renamed))
    }

    /// The entry order of whoever rearranged the list.
    fn order<'a>(&self, lists: &'a [Named]) -> Merged<Vec<&'a str>> {
        let shared = |list: &Named| -> Vec<String> {
            (list.iter().map(|(name, _)| name))
                .filter(|name| {
                    lists
                        .iter()
                        .all(|l| l.iter().any(|(other, _)| other == *name))
                })
                .cloned()
                .collect()
        };
        let [b, d, c] = [0, 1, 2].map(|i| shared(&lists[i]));
        let order = if self.pick(&b, &d, &c)? == c {
            &lists[2]
        } else {
            &lists[1]
        };
        Ok(order.iter().map(|(name, _)| name.as_str()).collect())
    }
}

/// `Sphere 2` becomes `Sphere 3`, or the next number nobody uses.
fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let stem = name
        .trim_end_matches(|c: char| c.is_ascii_digit())
        .trim_end();
    (2..)
        .map(|i| format!("{stem} {i}"))
        .find(|name| !taken(name))
        .expect("an unused number exists")
}

/// The entry that ends up selected: the author's own choice when they made
/// one, otherwise whatever is selected now.
fn active_name(
    list: &str,
    key: &str,
    owners: [&Map<String, Value>; 3],
    renamed: &BTreeMap<String, String>,
) -> Option<String> {
    let [b, d, c] = owners.map(|owner| {
        let index = owner.get("active")?.as_u64()? as usize;
        named(owner, list, key)
            .ok()?
            .get(index)
            .map(|(name, _)| name.clone())
    });
    if d == b {
        return c;
    }
    d.map(|name| renamed.get(&name).cloned().unwrap_or(name))
}

fn position(list: &Named, name: Option<String>) -> usize {
    name.and_then(|name| list.iter().position(|(other, _)| *other == name))
        .unwrap_or(0)
}

fn named(owner: &Map<String, Value>, list: &str, key: &str) -> Merged<Named> {
    let entries = owner.get(list).and_then(Value::as_array).ok_or(Conflict)?;
    (entries.iter())
        .map(|entry| {
            let name = match entry.get(key).ok_or(Conflict)? {
                Value::String(name) => name.clone(),
                other => other.to_string(),
            };
            Ok((name, entry.clone()))
        })
        .collect()
}

fn unnamed(list: Named) -> Value {
    list.into_iter().map(|(_, value)| value).collect()
}

fn objects(values: [&Value; 3]) -> Merged<[&Map<String, Value>; 3]> {
    match values.map(Value::as_object) {
        [Some(b), Some(d), Some(c)] => Ok([b, d, c]),
        _ => Err(Conflict),
    }
}

#[cfg(test)]
#[path = "model3d_merge_tests.rs"]
mod tests;
