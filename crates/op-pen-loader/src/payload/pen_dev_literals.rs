//! pen.dev variables in fields `.op` stores as plain numbers or booleans.
//!
//! pen.dev accepts a `$variable` nearly everywhere. `.op` keeps the link
//! where its schema has an expression arm (size, gap, padding, radius, font
//! size, node opacity, paint color) and otherwise holds a literal, where a
//! reference fails the whole document (issue #362). Those fields take the
//! variable's value under the document's default theme; one that does not
//! resolve is dropped, which is the pen.dev default for every field here.

use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// Node fields that hold a literal in every `.op` node kind.
const NODE_FIELDS: [&str; 12] = [
    "rotation",
    "flipX",
    "flipY",
    "clip",
    "clipContent",
    "letterSpacing",
    "lineHeight",
    "fontStyle",
    "underline",
    "strikethrough",
    "startAngle",
    "sweepAngle",
];

/// Bounds alias chains (`a` → `$b` → …), which may be cyclic.
const MAX_ALIAS_DEPTH: usize = 16;

pub(super) struct Variables(HashMap<String, Value>);

impl Variables {
    /// Read each variable's value under the default theme: the first value of
    /// every axis, with the last matching entry winning.
    pub(super) fn collect(root: &Value) -> Self {
        let themes = root.get("themes").and_then(Value::as_object);
        let is_default = |entry: &&Value| {
            let theme = entry.get("theme").and_then(Value::as_object);
            theme.into_iter().flatten().all(|(axis, value)| {
                let values = themes.and_then(|themes| themes.get(axis));
                values.and_then(|values| values.get(0)) == Some(value)
            })
        };
        let definitions = root.get("variables").and_then(Value::as_object);
        let values = definitions
            .into_iter()
            .flatten()
            .filter_map(|(name, definition)| {
                let value = match definition.get("value")? {
                    Value::Array(entries) => entries.iter().rev().find(is_default)?.get("value")?,
                    value => value,
                };
                Some((format!("${name}"), value.clone()))
            });
        Self(values.collect())
    }

    fn resolve(&self, reference: &str) -> Option<&Value> {
        let mut value = self.0.get(reference)?;
        for _ in 0..MAX_ALIAS_DEPTH {
            match value.as_str().filter(|text| text.starts_with('$')) {
                Some(next) => value = self.0.get(next)?,
                None => return Some(value),
            }
        }
        None
    }

    /// Replace `map[key]` when it is a reference, passing the resolved value
    /// through `convert`; drop it when either step yields nothing.
    fn inline_with(
        &self,
        map: &mut Map<String, Value>,
        key: &str,
        convert: impl Fn(&Value) -> Option<Value>,
    ) -> bool {
        let Some(reference) = map
            .get(key)
            .and_then(Value::as_str)
            .filter(|text| text.starts_with('$'))
        else {
            return false;
        };
        match self.resolve(reference).and_then(convert) {
            Some(value) => map.insert(key.to_string(), value),
            None => map.remove(key),
        };
        true
    }

    fn inline(&self, map: &mut Map<String, Value>, key: &str) -> bool {
        self.inline_with(map, key, |value| Some(value.clone()))
    }

    /// pen.dev reads a variable bound to an opacity or an inner radius as a
    /// percentage, unlike a literal in the same field.
    fn inline_percent(&self, map: &mut Map<String, Value>, key: &str) -> bool {
        self.inline_with(map, key, |value| Some(json!(value.as_f64()? / 100.0)))
    }

    /// Resolve every literal-only field of one node, before its stroke and
    /// effects are reshaped.
    pub(super) fn inline_node(&self, map: &mut Map<String, Value>) -> bool {
        let mut changed = false;
        for key in NODE_FIELDS {
            changed |= self.inline(map, key);
        }
        changed |= self.inline_percent(map, "innerRadius");
        if map.get("type").and_then(Value::as_str) == Some("polygon") {
            changed |= self.inline(map, "cornerRadius");
            changed |= self.inline_with(map, "polygonCount", |value| {
                Some(json!(value.as_f64()?.round().max(0.0) as u32))
            });
        }
        changed |= self.inline(map, "strokeWidth");
        if let Some(Value::Object(sides)) = map.get_mut("strokeWidth") {
            for side in ["top", "right", "bottom", "left"] {
                changed |= self.inline(sides, side);
            }
        }
        for key in ["fill", "stroke"] {
            for paint in entries_mut(map.get_mut(key)) {
                changed |= self.inline_paint(paint);
            }
        }
        for effect in entries_mut(map.get_mut("effect")) {
            for key in ["blur", "radius", "enabled"] {
                changed |= self.inline(effect, key);
            }
            if let Some(Value::Object(offset)) = effect.get_mut("offset") {
                changed |= self.inline(offset, "x") | self.inline(offset, "y");
            }
        }
        changed
    }

    fn inline_paint(&self, paint: &mut Map<String, Value>) -> bool {
        let mut changed = self.inline_percent(paint, "opacity");
        changed |= self.inline(paint, "rotation") | self.inline(paint, "enabled");
        if let Some(Value::Array(stops)) = paint.get_mut("colors") {
            for stop in stops.iter_mut().filter_map(Value::as_object_mut) {
                changed |= self.inline(stop, "position");
            }
        }
        changed
    }
}

/// The objects in a one-or-many pen.dev value.
fn entries_mut(value: Option<&mut Value>) -> impl Iterator<Item = &mut Map<String, Value>> {
    let slice = match value {
        Some(Value::Array(items)) => items.as_mut_slice(),
        Some(single) => std::slice::from_mut(single),
        None => &mut [],
    };
    slice.iter_mut().filter_map(Value::as_object_mut)
}

#[cfg(test)]
#[path = "pen_dev_literals_tests.rs"]
mod tests;
