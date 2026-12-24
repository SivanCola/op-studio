//! Native layer groups keep ordinary layout tools, design labels, locks and
//! visibility in sync. Stroke settings are stored in millimetres on the group.
use super::{
    board::{position, visible},
    Board, CadSession, DraftError, Point,
};
use crate::{
    command_node::build_leaf_node, fills, pen_node_ext::PenNodeExt, EditorState, IdAllocator,
    NodeId,
};
use jian_ops_schema::{
    node::{container::LayoutMode, PenNode},
    style::StrokeThickness,
};
use serde::{Deserialize, Serialize};

type Result<T> = std::result::Result<T, DraftError>;
const MISSING: DraftError = DraftError::BoardUnavailable;
const INVALID: DraftError = DraftError::Invalid;
const LAYER: &str = "op:cad-layer ";
pub(super) const BLOCK: &str = "op:cad-block 1";
pub const COLORS: [&str; 7] = [
    "#172F49", "#1369C9", "#BE4331", "#0A816B", "#8B51B7", "#B2770F", "#64748B",
];
pub const WEIGHTS: [f64; 6] = [0.13, 0.18, 0.25, 0.35, 0.5, 0.7];

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum LineType {
    #[default]
    Continuous,
    Dashed,
    Center,
    Dotted,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Style {
    pub color: String,
    pub width: f64,
    pub line_type: LineType,
}
impl Default for Style {
    fn default() -> Self {
        Self {
            color: COLORS[0].into(),
            width: 0.25,
            line_type: LineType::Continuous,
        }
    }
}
impl Style {
    pub fn valid(&self) -> bool {
        self.color.len() == 7
            && self.color.starts_with('#')
            && self.color[1..].bytes().all(|b| b.is_ascii_hexdigit())
            && (0.01..=100.).contains(&self.width)
    }
    pub fn pattern(&self) -> &'static [f64] {
        match self.line_type {
            LineType::Continuous => &[],
            LineType::Dashed => &[4., 2.],
            LineType::Center => &[8., 1.5, 1., 1.5],
            LineType::Dotted => &[0.5, 1.5],
        }
    }
    pub(super) fn apply(&self, node: &mut PenNode, scale: f64) {
        if matches!(node, PenNode::Text(_)) {
            fills::set_primary_fill_hex(node, &self.color);
        } else if is_block(node) {
            if let Some(children) = node.children_mut() {
                for child in children {
                    self.apply(child, scale);
                }
            }
        } else if fills::node_stroke(node).is_some() {
            fills::set_primary_stroke_hex(node, &self.color);
            if let Some(Some(stroke)) = fills::node_stroke_mut(node) {
                stroke.thickness = StrokeThickness::Uniform((scale * self.width) as f32);
                let pattern = self.pattern();
                stroke.dash_pattern = (!pattern.is_empty())
                    .then(|| pattern.iter().map(|n| (n * scale) as f32).collect());
            }
        }
    }
    pub(super) fn store(&self, node: &mut PenNode) {
        node.base_mut().explain = Some(format!(
            "{LAYER}{}",
            serde_json::to_string(self).expect("valid style")
        ));
    }
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub id: NodeId,
    pub name: String,
    pub style: Style,
    pub locked: bool,
    pub visible: bool,
}

pub(super) fn is_block(node: &PenNode) -> bool {
    matches!(node, PenNode::Group(_)) && node.base().explain.as_deref() == Some(BLOCK)
}

pub(super) fn is_layer(node: &PenNode) -> bool {
    matches!(node, PenNode::Group(_))
        && node
            .base()
            .explain
            .as_deref()
            .is_some_and(|s| s.starts_with(LAYER))
}
pub(super) fn aligned(node: &PenNode) -> bool {
    let base = node.base();
    base.rotation.unwrap_or_default() == 0.
        && base.flip_x != Some(true)
        && base.flip_y != Some(true)
}

impl Layer {
    pub fn read(node: &PenNode) -> Option<Self> {
        if !is_layer(node) {
            return None;
        }
        let base = node.base();
        let style: Style =
            serde_json::from_str(base.explain.as_deref()?.strip_prefix(LAYER)?).ok()?;
        style.valid().then(|| Self {
            id: NodeId::new(node.id_str()),
            name: base.name.clone().unwrap_or_default(),
            style,
            locked: base.locked == Some(true) || position(node) != Point::ZERO || !aligned(node),
            visible: visible(node),
        })
    }
}

#[derive(Clone, Debug)]
pub enum LayerAction {
    New(String),
    Active(NodeId),
    Visible(NodeId),
    Lock(NodeId),
    Style(NodeId, Style),
    Assign(NodeId),
}

pub(super) fn group(name: &str, size: Point) -> PenNode {
    let mut group = build_leaf_node("group", "n2", name, 0, 0, 1, 1).expect("group");
    group.set_width_px(size.x);
    group.set_height_px(size.y);
    if let PenNode::Group(g) = &mut group {
        g.container.layout = Some(LayoutMode::None)
    }
    group
}

pub(super) fn owner(nodes: &[PenNode], id: &NodeId) -> Option<(Option<usize>, usize)> {
    for (i, n) in nodes.iter().enumerate() {
        if n.id_str() == id.as_str() {
            return Some((None, i));
        }
        if is_layer(n) {
            if let Some(j) = n.children()?.iter().position(|c| c.id_str() == id.as_str()) {
                return Some((Some(i), j));
            }
        }
    }
    None
}

pub(super) fn editable(
    nodes: &mut Vec<PenNode>,
    layer: Option<usize>,
) -> Result<&mut Vec<PenNode>> {
    let Some(i) = layer else { return Ok(nodes) };
    let parent = nodes.get_mut(i).ok_or(MISSING)?;
    let layer = Layer::read(parent).ok_or(MISSING)?;
    if !layer.visible || layer.locked {
        return Err(DraftError::ReadOnly);
    }
    parent.children_mut().ok_or(MISSING)
}

impl Board {
    pub fn layers(&self, state: &EditorState) -> Vec<Layer> {
        self.root(state)
            .and_then(|n| n.children())
            .into_iter()
            .flatten()
            .filter_map(Layer::read)
            .collect()
    }
    pub(super) fn layer_style(&self, state: &EditorState, id: &NodeId) -> Result<Style> {
        if !id.is_real() {
            return Ok(Style::default());
        }
        let layer = self
            .layers(state)
            .into_iter()
            .find(|l| &l.id == id)
            .ok_or(MISSING)?;
        if !layer.visible || layer.locked {
            return Err(DraftError::ReadOnly);
        }
        Ok(layer.style)
    }

    pub(super) fn walk<'a>(
        &self,
        root: &'a PenNode,
        mut f: impl FnMut(&Board, &'a PenNode, Option<&'a PenNode>, &str),
    ) {
        let Some(nodes) = root.children() else { return };
        let mut visit = |board: &Board, node: &'a PenNode, layer: &str| {
            if !visible(node) {
                return;
            }
            if is_block(node) && aligned(node) {
                let nested = board.offset_in(node);
                if let Some(parts) = node.children() {
                    for child in parts {
                        f(&nested, child, Some(node), layer)
                    }
                }
            } else {
                f(board, node, None, layer)
            }
        };
        for node in nodes {
            if is_layer(node) {
                if !visible(node) || !aligned(node) {
                    continue;
                }
                let inner = self.offset_in(node);
                if let Some(children) = node.children() {
                    for child in children {
                        visit(&inner, child, node.base().name.as_deref().unwrap_or("0"))
                    }
                }
            } else {
                visit(self, node, "0")
            }
        }
    }
    fn offset_in(&self, node: &PenNode) -> Self {
        let mut b = self.clone();
        b.plane.top_left_mm = self.plane.to_mm(position(node)).to_array();
        b.locked |=
            node.base().locked == Some(true) || (is_layer(node) && position(node) != Point::ZERO);
        b
    }
}

impl CadSession {
    pub(crate) fn restore_layer(&mut self, state: &EditorState) {
        if self.layer.is_real()
            && self
                .board(state)
                .is_none_or(|b| b.layer_style(state, &self.layer).is_err())
        {
            self.layer = NodeId::NONE;
        }
    }
    pub(super) fn apply_layer(
        &mut self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        action: LayerAction,
        now: u64,
    ) -> Result<()> {
        let board = self.board(state).ok_or(MISSING)?;
        match action {
            LayerAction::New(name) => {
                let name = name.trim();
                if name.is_empty()
                    || name.len() > 200
                    || board.layers(state).iter().any(|l| l.name == name)
                {
                    return Err(INVALID);
                }
                let mut node = group(name, board.size);
                let style = Style {
                    color: COLORS[board.layers(state).len() % COLORS.len()].into(),
                    ..Style::default()
                };
                style.store(&mut node);
                self.root = board.place(state, ids, vec![node], &NodeId::NONE, now)?;
                self.layer = self
                    .board(state)
                    .ok_or(MISSING)?
                    .layers(state)
                    .last()
                    .ok_or(MISSING)?
                    .id
                    .clone();
            }
            LayerAction::Active(id) => {
                board.layer_style(state, &id)?;
                self.layer = id;
            }
            LayerAction::Assign(id) => {
                let style = board.layer_style(state, &id)?;
                let selected = state.selection.anchor.clone();
                board.commit(state, ids, now, |root, _, _| {
                    let nodes = root.children_mut().ok_or(MISSING)?;
                    let (parent, index) = owner(nodes, &selected).ok_or(INVALID)?;
                    let children = editable(nodes, parent)?;
                    if children[index].base().locked == Some(true) || is_layer(&children[index]) {
                        return Err(INVALID);
                    }
                    let mut node = children.remove(index);
                    style.apply(&mut node, board.units_per_mm());
                    let dest = if id.is_real() {
                        Some(
                            nodes
                                .iter()
                                .position(|n| n.id_str() == id.as_str())
                                .ok_or(MISSING)?,
                        )
                    } else {
                        None
                    };
                    editable(nodes, dest)?.push(node);
                    Ok(())
                })?;
            }
            LayerAction::Visible(ref id)
            | LayerAction::Lock(ref id)
            | LayerAction::Style(ref id, _) => {
                board.commit(state, ids, now, |root, _, _| {
                    let node = root
                        .children_mut()
                        .ok_or(MISSING)?
                        .iter_mut()
                        .find(|n| n.id_str() == id.as_str())
                        .ok_or(MISSING)?;
                    let layer = Layer::read(node).ok_or(MISSING)?;
                    match action {
                        LayerAction::Visible(_) => node.base_mut().visible = Some(!layer.visible),
                        LayerAction::Lock(_) => node.base_mut().locked = Some(!layer.locked),
                        LayerAction::Style(_, ref style) => {
                            if !style.valid() {
                                return Err(INVALID);
                            }
                            if layer.locked {
                                return Err(DraftError::ReadOnly);
                            }
                            for child in node.children_mut().ok_or(MISSING)? {
                                if child.base().locked != Some(true) {
                                    style.apply(child, board.units_per_mm())
                                }
                            }
                            style.store(node);
                        }
                        _ => unreachable!(),
                    }
                    Ok(())
                })?;
                if &self.layer == id && board.layer_style(state, id).is_err() {
                    self.layer = NodeId::NONE
                }
            }
        }
        self.anchor = None;
        self.picks.clear();
        self.vertices.clear();
        self.input.clear();
        Ok(())
    }
}

impl EditorState {
    pub fn cad_layer(
        &mut self,
        ids: Option<&mut crate::DocumentIdAllocator>,
        action: LayerAction,
        now: u64,
    ) -> bool {
        let Some(mut cad) = self.cad.take() else {
            return false;
        };
        let result = cad.apply_layer(self, ids.map(|a| a as &mut dyn IdAllocator), action, now);
        cad.error = result.err();
        self.cad = Some(cad);
        result.is_ok()
    }
}

/// Scene strokes retain width and color. Preserve CAD dash lengths during
/// projection without altering the shared scene schema or touching other pages.
pub fn dash_patterns(state: &EditorState) -> std::collections::HashMap<String, Vec<f32>> {
    let mut patterns = std::collections::HashMap::new();
    for root in state.active_children() {
        if let Some(board) = Board::read(root) {
            board.walk(root, |_, node, _, _| {
                if let Some(pattern) =
                    fills::node_stroke(node).and_then(|s| s.dash_pattern.as_ref())
                {
                    if pattern.len() >= 2
                        && pattern.len() <= 16
                        && pattern.iter().all(|p| p.is_finite() && *p > 0.)
                    {
                        patterns.insert(node.id_str().to_owned(), pattern.clone());
                    }
                }
            });
        }
    }
    patterns
}
