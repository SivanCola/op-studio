//! Three-way merge of 3D scenes edited by two people at once.
//!
//! A scene travels as one text field, so without this any two edits of the
//! same 3D layer would collide. Parts, animation clips and their tracks are
//! matched by name and merged property by property.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use super::{Model3d, PREFIX};
use crate::value_merge::{named, objects, unnamed, Conflict, Merge, Merged, Named};

/// Combine the edits `before -> desired` and `before -> current`. Where both
/// changed one property, `prefer_desired` says whose value stays. `None` when
/// the combination is not a valid scene.
pub fn merge_scene_text(
    before: &str,
    desired: &str,
    current: &str,
    prefer_desired: bool,
) -> Option<String> {
    let merge = Merge { prefer_desired };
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

impl Merge {
    fn scene(&self, before: &Value, desired: &Value, current: &Value) -> Merged<Value> {
        let [b, d, c] = objects([before, desired, current])?;
        let (parts, renamed) = self.list("parts", "id", [b, d, c], |parts| self.part(parts))?;
        let mut merged = self.fields([b, d, c], &["parts", "active", "rig"]);
        let active = active_name("parts", "id", [b, d, c], &renamed);
        merged.insert("active".into(), position(&parts, active).into());
        merged.insert("parts".into(), unnamed(parts));
        let rigs = [b, d, c].map(|scene| scene.get("rig"));
        let rig = match rigs {
            [Some(b), Some(d), Some(c)] => Some(self.rig([b, d, c])?),
            [b, d, c] => self.pick(&b, &d, &c).cloned(),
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
            let mut merged = self.fields(clips, &["tracks"]);
            let tracks = match self.list("tracks", "bone", clips, |tracks| self.object(tracks, &[]))
            {
                Ok((tracks, _)) => unnamed(tracks),
                Err(Conflict) => {
                    let [b, d, c] = clips.map(|clip| clip.get("tracks"));
                    self.pick(&b, &d, &c).cloned().ok_or(Conflict)?
                }
            };
            merged.insert("tracks".into(), tracks);
            Ok(Value::Object(merged))
        })?;
        let mut merged = self.fields(rigs, &["clips", "active"]);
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

#[cfg(test)]
#[path = "model3d_merge_tests.rs"]
mod tests;
