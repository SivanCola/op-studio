//! Three-way merge of JSON values two people changed at once.
//!
//! Objects are merged property by property and lists entry by entry. Where
//! both people gave one property different values, a [`Merge`] keeps the side
//! it was told to prefer.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value};

/// Values that do not have the shape needed to combine them.
pub(crate) struct Conflict;
pub(crate) type Merged<T> = Result<T, Conflict>;
pub(crate) type Named = Vec<(String, Value)>;

/// Combines the edits `before -> desired` and `before -> current`.
#[derive(Clone, Copy)]
pub(crate) struct Merge {
    /// Which side wins where the two edits overlap.
    pub prefer_desired: bool,
}

impl Merge {
    pub(crate) fn pick<T: PartialEq + Clone>(&self, before: &T, desired: &T, current: &T) -> T {
        let desired_wins = current == before || self.prefer_desired;
        if desired != before && desired_wins {
            desired.clone()
        } else {
            current.clone()
        }
    }

    pub(crate) fn object(&self, values: [&Value; 3], together: &[&str]) -> Merged<Value> {
        let maps = objects(values)?;
        let mut merged = self.fields(maps, together);
        let group = maps.map(|map| {
            (together.iter())
                .filter_map(|key| Some((key.to_string(), map.get(*key)?.clone())))
                .collect::<Vec<_>>()
        });
        merged.extend(self.pick(&group[0], &group[1], &group[2]));
        Ok(Value::Object(merged))
    }

    pub(crate) fn fields(
        &self,
        maps: [&Map<String, Value>; 3],
        skip: &[&str],
    ) -> Map<String, Value> {
        let keys: BTreeSet<&String> = maps.iter().flat_map(|map| map.keys()).collect();
        let mut merged = Map::new();
        for key in keys {
            if skip.contains(&key.as_str()) {
                continue;
            }
            let [b, d, c] = maps.map(|map| map.get(key));
            if let Some(value) = self.pick(&b, &d, &c) {
                merged.insert(key.clone(), value.clone());
            }
        }
        merged
    }

    /// Merge lists whose entries are told apart by `key`. Entries both people
    /// added under one name are both kept; the returned map gives the new names of
    /// the ones from `desired`.
    pub(crate) fn list(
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
                _ => self.pick(&b, &d, &c).cloned(),
            };
            if let Some(value) = value {
                merged.insert(name.to_string(), value);
            }
        }
        let mut result = Vec::with_capacity(merged.len());
        for name in self.order(&lists) {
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
    fn order<'a>(&self, lists: &'a [Named]) -> Vec<&'a str> {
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
        let order = if self.pick(&b, &d, &c) == c {
            &lists[2]
        } else {
            &lists[1]
        };
        order.iter().map(|(name, _)| name.as_str()).collect()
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

pub(crate) fn named(owner: &Map<String, Value>, list: &str, key: &str) -> Merged<Named> {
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

pub(crate) fn unnamed(list: Named) -> Value {
    list.into_iter().map(|(_, value)| value).collect()
}

pub(crate) fn objects(values: [&Value; 3]) -> Merged<[&Map<String, Value>; 3]> {
    match values.map(Value::as_object) {
        [Some(b), Some(d), Some(c)] => Ok([b, d, c]),
        _ => Err(Conflict),
    }
}
