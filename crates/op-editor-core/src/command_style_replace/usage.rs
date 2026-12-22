//! The styles a part of the document uses, for the bulk-replace dialog.

use super::*;
use crate::fills::access::{node_fills, node_stroke};
use crate::pen_node_ext::PenNodeExt;
use op_util::hex_color::{parse_hex_rgba8, HexOptions};

/// One value of a style property and how many layers use it.
#[derive(Debug, Clone, PartialEq)]
pub struct StyleUse {
    pub property: &'static str,
    pub value: StylePropValue,
    pub count: usize,
}

/// Properties in the order the dialog lists them.
const PROPERTIES: [&str; 10] = [
    "fillColor",
    "textColor",
    "strokeColor",
    "fontFamily",
    "fontSize",
    "fontWeight",
    "strokeThickness",
    "cornerRadius",
    "gap",
    "padding",
];

impl EditorState {
    /// Every replaceable style in the selected layers, or on the page when
    /// nothing is selected: by property, the most used value first.
    pub fn style_uses(&self) -> Vec<StyleUse> {
        let mut uses = Vec::new();
        let roots = self.style_roots();
        for id in &roots {
            if let Some(node) = crate::walkers::find_node(self.active_children(), id) {
                collect(node, &mut uses);
            }
        }
        let rank = |property| PROPERTIES.iter().position(|name| *name == property);
        uses.sort_by(|a, b| {
            rank(a.property)
                .cmp(&rank(b.property))
                .then(b.count.cmp(&a.count))
        });
        uses
    }

    /// Replace each `(style, new value)` wherever [`Self::style_uses`]
    /// looks, as one undo step. Returns whether anything changed.
    pub fn replace_styles(&mut self, replacements: Vec<StylePropertyReplacement>) -> bool {
        let command = crate::EditorCommand::ReplaceAllMatchingProperties {
            page_id: None,
            parent_ids: self.style_roots(),
            replacements,
        };
        crate::host_press_transitions::with_doc_history(self, |state| state.apply(command))
    }

    /// The topmost selected layers, or the page's.
    fn style_roots(&self) -> Vec<NodeId> {
        let children = self.active_children();
        let selected: Vec<NodeId> = self
            .selection
            .set
            .iter()
            .filter(|id| crate::walkers::find_node(children, id).is_some())
            .cloned()
            .collect();
        if selected.is_empty() {
            return children
                .iter()
                .filter_map(|node| NodeId::new_opt(&node.base().id))
                .collect();
        }
        // A layer inside another selected one would count twice.
        selected
            .iter()
            .filter(|id| {
                !selected.iter().any(|other| {
                    other != *id
                        && crate::walkers::find_node(children, other)
                            .and_then(PenNode::children_ref)
                            .is_some_and(|inside| crate::walkers::find_node(inside, id).is_some())
                })
            })
            .cloned()
            .collect()
    }
}

fn collect(node: &PenNode, uses: &mut Vec<StyleUse>) {
    let mut found: Vec<(&'static str, StylePropValue)> = Vec::new();
    let mut add = |property, value| {
        let style = (property, value);
        if !found.contains(&style) {
            found.push(style);
        }
    };
    let text = matches!(node, PenNode::Text(_));
    for color in solid_colors(node_fills(node)) {
        add(if text { "textColor" } else { "fillColor" }, color);
    }
    if let Some(stroke) = node_stroke(node) {
        for color in solid_colors(stroke.fill.as_ref()) {
            add("strokeColor", color);
        }
        add("strokeThickness", stroke_thickness_value(&stroke.thickness));
    }
    if let PenNode::Text(text) = node {
        if let Some(family) = &text.font_family {
            add("fontFamily", StylePropValue::String(family.clone()));
        }
        if let Some(size) = text
            .font_size_px()
            .and_then(|size| finite_number_value(size).ok())
        {
            add("fontSize", size);
        }
        if let Some(weight) = &text.font_weight {
            add(
                "fontWeight",
                match weight {
                    FontWeight::Number(value) => StylePropValue::Number(f64::from(*value)),
                    FontWeight::Keyword(value) => StylePropValue::String(value.clone()),
                },
            );
        }
    }
    if let Some(container) = match node {
        PenNode::Frame(node) => Some(&node.container),
        PenNode::Group(node) => Some(&node.container),
        PenNode::Rectangle(node) => Some(&node.container),
        _ => None,
    } {
        // An expression cannot be a corner radius's replacement source.
        if let Some(radius) = container.corner_radius.as_ref().map(corner_radius_value) {
            if corner_radius_from_value(&radius).is_ok() {
                add("cornerRadius", radius);
            }
        }
        if let Some(gap) = &container.gap {
            add("gap", number_or_expression_value(gap));
        }
        if let Some(padding) = &container.padding {
            add("padding", padding_value(padding));
        }
    }
    for (property, value) in found {
        match uses
            .iter_mut()
            .find(|entry| entry.property == property && entry.value == value)
        {
            Some(entry) => entry.count += 1,
            None => uses.push(StyleUse {
                property,
                value,
                count: 1,
            }),
        }
    }
    for child in node.children_ref().into_iter().flatten() {
        collect(child, uses);
    }
}

fn solid_colors(fills: Option<&Vec<PenFill>>) -> impl Iterator<Item = StylePropValue> + '_ {
    fills.into_iter().flatten().filter_map(|fill| match fill {
        PenFill::Solid(body) => Some(StylePropValue::String(body.color.clone())),
        _ => None,
    })
}

/// A style value as the dialog shows and edits it.
pub fn style_value_text(value: &StylePropValue) -> String {
    match value {
        StylePropValue::String(value) => value.clone(),
        StylePropValue::Number(value) => value.to_string(),
        StylePropValue::NumberArray(values) => values
            .iter()
            .map(f64::to_string)
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// What the person typed as a new value of `property`, when it is one.
pub fn parse_style_value(property: &str, text: &str) -> Option<StylePropValue> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let value = match property {
        "fillColor" | "textColor" | "strokeColor" => {
            if !text.starts_with('$') && parse_hex_rgba8(text, HexOptions::default()).is_none() {
                return None;
            }
            StylePropValue::String(text.to_owned())
        }
        "fontFamily" => StylePropValue::String(text.to_owned()),
        "gap" | "padding" if text.starts_with('$') => StylePropValue::String(text.to_owned()),
        _ => {
            let numbers: Vec<f64> = text
                .split([',', ' ', '，'])
                .filter(|part| !part.is_empty())
                .map(|part| part.parse().ok().filter(|value: &f64| value.is_finite()))
                .collect::<Option<_>>()?;
            match numbers[..] {
                [] => return None,
                [value] => StylePropValue::Number(value),
                _ => StylePropValue::NumberArray(numbers),
            }
        }
    };
    let negative = match &value {
        StylePropValue::Number(value) => *value < 0.0,
        StylePropValue::NumberArray(values) => values.iter().any(|value| *value < 0.0),
        StylePropValue::String(_) => false,
    };
    let zero_size = property == "fontSize" && value == StylePropValue::Number(0.0);
    let valid = !negative
        && !zero_size
        && validate_replacements(&[StylePropertyReplacement {
            property: property.to_owned(),
            from: value.clone(),
            to: value.clone(),
        }])
        .is_ok();
    valid.then_some(value)
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
