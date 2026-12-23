//! pen.dev 2.2x node kinds and enumerations without a `.op` counterpart.
//!
//! The canonical schema rejects a whole document over one unknown tag, so
//! each of these degrades to the closest thing `.op` can hold (issue #362):
//!
//! - `variants` (a component set) → `frame`. Its `reusable` axis table and
//!   the variant object on each member collapse to a plain `reusable: true`,
//!   and a `ref` to the set is pointed at the member its `variant` selects.
//! - `browser` and `script` → an empty `frame` of the same box. Their content
//!   is a live page or generated at run time, so there is nothing to import.
//! - Optional fields `.op` requires (`content`, `icon`, `polygonCount`, image
//!   `url`) get their pen.dev default; `slot: false` is `.op`'s absent slot.
//! - Mesh gradients and camelCase blend modes are respelled.

use serde_json::{json, Map, Value};
use std::collections::HashMap;

/// One component set: its axes (first value = default) and its members.
struct VariantSet {
    axes: Map<String, Value>,
    members: Vec<(String, Map<String, Value>)>,
}

/// Point every `ref` to a component set at the member it selects. Runs over
/// the whole document before node conversion erases the axis tables.
pub(super) fn resolve_variant_refs(root: &mut Value) -> bool {
    let mut sets = HashMap::new();
    let mut stack = vec![&*root];
    while let Some(value) = stack.pop() {
        match value {
            Value::Object(map) => {
                if kind_of(map) == Some("variants") {
                    if let (Some(id), Some(set)) = (string(map, "id"), variant_set(map)) {
                        sets.insert(id, set);
                    }
                }
                stack.extend(map.values());
            }
            Value::Array(items) => stack.extend(items),
            _ => {}
        }
    }
    if sets.is_empty() {
        return false;
    }

    let mut changed = false;
    let mut stack = vec![root];
    while let Some(value) = stack.pop() {
        match value {
            Value::Object(map) => {
                if kind_of(map) == Some("ref") {
                    if let Some(set) = string(map, "ref").and_then(|id| sets.get(&id)) {
                        let wanted = map.remove("variant");
                        let wanted = wanted.as_ref().and_then(Value::as_object);
                        if let Some(member) = set.select(wanted) {
                            map.insert("ref".to_string(), json!(member));
                        }
                        changed = true;
                    }
                }
                stack.extend(map.values_mut());
            }
            Value::Array(items) => stack.extend(items.iter_mut()),
            _ => {}
        }
    }
    changed
}

/// Collect a set's members in document order: the outermost reusable
/// descendants. `None` when it has none to select.
fn variant_set(map: &Map<String, Value>) -> Option<VariantSet> {
    let mut members = Vec::new();
    let mut stack: Vec<&Value> = child_nodes(map).rev().collect();
    while let Some(node) = stack.pop() {
        let Some(node) = node.as_object() else {
            continue;
        };
        let variant = match node.get("reusable") {
            Some(Value::Object(variant)) => Some(variant.clone()),
            Some(Value::Bool(true)) => Some(Map::new()),
            _ => None,
        };
        match (variant, string(node, "id")) {
            (Some(variant), Some(id)) => members.push((id, variant)),
            _ => stack.extend(child_nodes(node).rev()),
        }
    }
    let axes = map.get("reusable").and_then(Value::as_object).cloned();
    (!members.is_empty()).then(|| VariantSet {
        axes: axes.unwrap_or_default(),
        members,
    })
}

fn child_nodes(map: &Map<String, Value>) -> std::slice::Iter<'_, Value> {
    map.get("children")
        .and_then(Value::as_array)
        .map_or([].iter(), |children| children.iter())
}

impl VariantSet {
    /// The first member matching `wanted`, where an axis `wanted` leaves out
    /// takes its first value and an axis the member leaves out matches any.
    /// A request nothing matches still shows the first member.
    fn select(&self, wanted: Option<&Map<String, Value>>) -> Option<&str> {
        let value_of = |axis: &str| {
            wanted.and_then(|wanted| wanted.get(axis)).or_else(|| {
                let values = self.axes.get(axis)?.as_array()?;
                values.first()
            })
        };
        self.members
            .iter()
            .find(|(_, variant)| {
                variant
                    .iter()
                    .all(|(axis, value)| value_of(axis) == Some(value))
            })
            .or_else(|| self.members.first())
            .map(|(id, _)| id.as_str())
    }
}

fn kind_of(map: &Map<String, Value>) -> Option<&str> {
    map.get("type").and_then(Value::as_str)
}

fn string(map: &Map<String, Value>, key: &str) -> Option<String> {
    map.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// Rewrite one node's kind and required fields. Returns whether it changed.
pub(super) fn convert_kind(map: &mut Map<String, Value>) -> bool {
    let mut changed = false;
    let default = |map: &mut Map<String, Value>, key: &str, value: Value| {
        let missing = !map.contains_key(key);
        if missing {
            map.insert(key.to_string(), value);
        }
        missing
    };
    match kind_of(map) {
        Some("variants") => {
            map.remove("reusable");
            map.insert("type".to_string(), json!("frame"));
            changed = true;
        }
        Some("script") => {
            map.insert("type".to_string(), json!("frame"));
            changed = true;
        }
        Some("browser") => {
            // An unloaded page is a blank white sheet with the address as
            // its only identity.
            if let Some(url) = map.remove("url") {
                map.entry("name").or_insert(url);
            }
            default(map, "fill", json!("#FFFFFF"));
            default(map, "cornerRadius", json!(16));
            map.insert("type".to_string(), json!("frame"));
            changed = true;
        }
        Some("text" | "note") => changed |= default(map, "content", json!("")),
        Some("icon") => changed |= default(map, "icon", json!("")),
        // Nothing is drawn without a count; `.op` needs one, so the shape is
        // hidden instead.
        Some("polygon") => {
            if default(map, "polygonCount", json!(3)) {
                map.insert("visible".to_string(), json!(false));
                changed = true;
            }
        }
        _ => {}
    }
    if map.get("reusable").is_some_and(Value::is_object) {
        map.insert("reusable".to_string(), json!(true));
        changed = true;
    }
    if map.get("slot").is_some_and(Value::is_boolean) {
        map.remove("slot");
        changed = true;
    }
    changed
}

/// Respell a paint `.op` names differently. Returns whether it changed.
pub(super) fn convert_paint_kind(paint: &mut Map<String, Value>) -> bool {
    let mut changed = false;
    if let Some(mode) = string(paint, "blendMode") {
        match op_blend_mode(&mode) {
            Some(op_mode) if op_mode == mode => {}
            Some(op_mode) => {
                paint.insert("blendMode".to_string(), json!(op_mode));
                changed = true;
            }
            None => {
                paint.remove("blendMode");
                changed = true;
            }
        }
    }
    match kind_of(paint) {
        Some("image") if !paint.contains_key("url") => {
            paint.insert("url".to_string(), json!(""));
            changed = true;
        }
        Some("mesh_gradient") if !paint.contains_key("stops") => {
            convert_mesh(paint);
            changed = true;
        }
        _ => {}
    }
    changed
}

/// `.op` has no linear burn / dodge; the color variants are the nearest.
fn op_blend_mode(mode: &str) -> Option<&str> {
    Some(match mode {
        "light" => "lighten",
        "linearBurn" | "colorBurn" => "color_burn",
        "linearDodge" | "colorDodge" => "color_dodge",
        "softLight" => "soft_light",
        "hardLight" => "hard_light",
        "normal" | "darken" | "multiply" | "screen" | "overlay" | "lighten" | "difference"
        | "exclusion" | "hue" | "saturation" | "color" | "luminosity" | "soft_light"
        | "hard_light" | "color_burn" | "color_dodge" => mode,
        _ => return None,
    })
}

/// pen.dev's row-major color list → `.op`'s addressed vertices. `.op`
/// lattices are uniform, so displaced points fall back to the even grid.
fn convert_mesh(paint: &mut Map<String, Value>) {
    let size = |key: &str| paint.get(key).and_then(Value::as_u64).unwrap_or(0);
    let (rows, cols) = (size("rows"), size("columns"));
    let colors = match paint.remove("colors") {
        Some(Value::Array(colors)) => colors,
        _ => Vec::new(),
    };
    paint.remove("columns");
    paint.remove("points");
    let complete = rows >= 2 && cols >= 2 && rows.checked_mul(cols) == Some(colors.len() as u64);
    let stops: Vec<Value> = colors
        .into_iter()
        .zip(0u64..)
        .filter(|_| complete)
        .map(|(color, index)| json!({ "row": index / cols, "col": index % cols, "color": color }))
        .collect();
    if !complete {
        // An incomplete grid draws nothing; the general pass drops disabled
        // paints.
        paint.insert("enabled".to_string(), json!(false));
    }
    paint.insert("rows".to_string(), json!(rows));
    paint.insert("cols".to_string(), json!(cols));
    paint.insert("stops".to_string(), Value::Array(stops));
}

#[cfg(test)]
#[path = "pen_dev_nodes_tests.rs"]
mod tests;
