//! Block instances are editable native groups. Copies have independent ids.
//! Exploding restores the geometry to the parent in its current position.
use super::{
    board::{position, visible},
    geometry,
    layers::{aligned, editable, group, is_block, owner, BLOCK},
    Board, CadSession, CadTool, DraftError, Entity, Point, Shape,
};
use crate::{
    command_node::build_leaf_node, fills, pen_node_ext::PenNodeExt, walkers, EditorState,
    IdAllocator, NodeId,
};
use jian_ops_schema::node::{PenNode, TextContent, TextGrowth};
type Result<T> = std::result::Result<T, DraftError>;
const INVALID: DraftError = DraftError::Invalid;

pub(super) fn put_at(node: &mut PenNode, p: Point) {
    node.base_mut().x = Some(p.x);
    node.base_mut().y = Some(p.y);
}

impl Board {
    pub(super) fn text_node(
        &self,
        at: Point,
        height: f64,
        text: &str,
        color: &str,
    ) -> Result<PenNode> {
        let pixels = height * self.units_per_mm();
        if !pixels.is_finite() || !(0.01..=1e6).contains(&pixels) || !at.is_finite() {
            return Err(INVALID);
        }
        let mut node = build_leaf_node("text", "n2", "Text", 0, 0, 1, 1).ok_or(INVALID)?;

        put_at(&mut node, self.plane.to_canvas(at));
        fills::set_primary_fill_hex(&mut node, color);
        let PenNode::Text(t) = &mut node else {
            return Err(INVALID);
        };
        t.content = TextContent::Plain(text.into());
        t.font_size = Some(pixels.into());
        t.text_growth = Some(TextGrowth::Auto);
        t.width = None;
        t.height = None;
        Ok(node)
    }

    fn pick_id(&self, state: &EditorState, p: Point) -> Result<NodeId> {
        let tol = 8. / (state.viewport.zoom as f64 * self.units_per_mm());
        geometry::pick(&self.features(state), p, tol).ok_or(INVALID)
    }

    fn toggle_fill(
        &self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        p: Point,
        now: u64,
    ) -> Result<()> {
        let id = self.pick_id(state, p)?;
        self.commit(state, ids, now, |root, _, _| {
            let nodes = root.children_mut().ok_or(INVALID)?;
            let (layer, i) = owner(nodes, &id).ok_or(INVALID)?;
            let node = &mut editable(nodes, layer)?[i];
            let object = self.object(node).ok_or(INVALID)?;
            if object.locked {
                return Err(DraftError::ReadOnly);
            }
            if !matches!(
                object.shape,
                Shape::Curve(Entity::Circle { .. } | Entity::Rectangle { .. })
                    | Shape::Polyline { closed: true, .. }
                    | Shape::Chain { closed: true, .. }
            ) {
                return Err(INVALID);
            }
            if fills::node_fills(node).is_some_and(|f| !f.is_empty()) {
                fills::node_fills_mut(node).ok_or(INVALID)?.clear();
            } else {
                let color = fills::first_solid_stroke_hex(node)
                    .unwrap_or("#172F49")
                    .to_owned();
                fills::set_primary_fill_hex(node, &color);
                fills::set_primary_fill_opacity(node, 0.24);
            }
            Ok(())
        })
    }

    fn explode(
        &self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        p: Point,
        now: u64,
    ) -> Result<()> {
        let id = self.pick_id(state, p)?;
        self.commit(state, ids, now, |root, _, _| {
            let nodes = root.children_mut().ok_or(INVALID)?;
            let (layer, i) = owner(nodes, &id).ok_or(INVALID)?;
            let children = editable(nodes, layer)?;
            let mut block = children.remove(i);
            if !is_block(&block) || !aligned(&block) || block.base().locked == Some(true) {
                return Err(INVALID);
            }
            let at = position(&block);
            let parts = block.children_mut().ok_or(INVALID)?;
            for child in &mut *parts {
                put_at(child, position(child) + at)
            }
            children.splice(i..i, std::mem::take(parts));
            Ok(())
        })
    }
}

impl CadSession {
    fn make_block(
        &self,
        board: &Board,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        end: Point,
        now: u64,
    ) -> Result<()> {
        let start = self.anchor.ok_or(INVALID)?;
        let (lo, hi) = (start.min(end), start.max(end));
        if (hi - lo).min_element() <= 0. {
            return Err(INVALID);
        }
        board.commit(state, ids, now, |root, allocator, taken| {
            let nodes = root.children_mut().ok_or(INVALID)?;
            let parent = if self.layer.is_real() {
                Some(
                    nodes
                        .iter()
                        .position(|n| n.id_str() == self.layer.as_str())
                        .ok_or(INVALID)?,
                )
            } else {
                None
            };
            let children = editable(nodes, parent)?;
            let mut low = Point::splat(f64::INFINITY);
            let mut high = Point::splat(f64::NEG_INFINITY);
            let mut indices = vec![];
            for (i, node) in children.iter().enumerate() {
                if node.base().locked == Some(true) || !visible(node) {
                    continue;
                }
                let bounds = if let Some(o) = board.object(node) {
                    o.shape.bounds().ok()
                } else if matches!(node, PenNode::Text(_)) {
                    let a = board.plane.to_mm(position(node));
                    let b = board.plane.to_mm(
                        position(node)
                            + Point::new(
                                node.width_px().unwrap_or(0.),
                                node.height_px().unwrap_or(0.),
                            ),
                    );
                    Some((a.min(b), a.max(b)))
                } else {
                    None
                };
                let Some((a, b)) = bounds else { continue };
                if (a - lo).min_element() >= -1e-8 && (hi - b).min_element() >= -1e-8 {
                    low = low.min(a);
                    high = high.max(b);
                    indices.push(i)
                }
            }
            let Some(&first) = indices.first() else {
                return Err(INVALID);
            };
            let id = allocator
                .allocate(taken)
                .map_err(|_| DraftError::Rejected)?;
            let at = board.plane.to_canvas(Point::new(low.x, high.y));
            let mut block = group(
                &format!("Block {}", id.as_str()),
                (high - low) * board.units_per_mm(),
            );
            put_at(&mut block, at);
            block.base_mut().id = id.as_str().into();
            block.base_mut().explain = Some(BLOCK.into());
            let parts = block.children_mut().ok_or(INVALID)?;
            for i in indices.into_iter().rev() {
                let mut node = children.remove(i);
                let pos = position(&node);
                put_at(&mut node, pos - at);
                parts.push(node)
            }
            parts.reverse();
            children.insert(first, block);
            Ok(())
        })
    }

    pub(super) fn organize(
        &mut self,
        state: &mut EditorState,
        board: &Board,
        ids: Option<&mut dyn IdAllocator>,
        doc: Option<Point>,
        now: u64,
    ) -> Result<()> {
        if self.tool == CadTool::Text && self.anchor.is_some() {
            let height = if self.input.is_empty() {
                5.
            } else {
                self.input.parse().map_err(|_| INVALID)?
            };
            let style = board.layer_style(state, &self.layer)?;
            let node = board.text_node(self.anchor.ok_or(INVALID)?, height, "", &style.color)?;
            self.root = board.place(state, ids, vec![node], &self.layer, now)?;
            let root = self
                .board(state)
                .and_then(|b| b.root(state))
                .ok_or(INVALID)?;
            let parent = if self.layer.is_real() {
                walkers::find_node(root.children().ok_or(INVALID)?, &self.layer).ok_or(INVALID)?
            } else {
                root
            };
            let id = NodeId::new(
                parent
                    .children()
                    .and_then(|c| c.last())
                    .ok_or(INVALID)?
                    .id_str(),
            );
            self.cancel();
            state.set_single_selection(id.clone());
            state.start_text_edit(id);
            return Ok(());
        }
        let p = self.preview(state, board, doc)?.point;
        match self.tool {
            CadTool::Fill => board.toggle_fill(state, ids, p, now)?,
            CadTool::Explode => board.explode(state, ids, p, now)?,
            CadTool::InsertBlock if !self.block.is_real() => {
                let id = board.pick_id(state, p)?;
                let node = walkers::find_node(state.active_children(), &id)
                    .filter(|n| is_block(n) && aligned(n))
                    .ok_or(INVALID)?;
                self.block = id;
                self.anchor = Some(board.plane.to_mm(position(node)));
                self.input.clear();
                return Ok(());
            }
            CadTool::InsertBlock => {
                let mut node = walkers::find_node(state.active_children(), &self.block)
                    .filter(|n| is_block(n) && aligned(n))
                    .ok_or(INVALID)?
                    .clone();
                if !board
                    .features(state)
                    .iter()
                    .any(|f| f.id == self.block && !f.locked)
                {
                    return Err(INVALID);
                }
                put_at(&mut node, board.plane.to_canvas(p));
                board.place(state, ids, vec![node], &self.layer, now)?;
                self.anchor = Some(p);
                self.input.clear();
                return Ok(());
            }
            CadTool::Block if self.anchor.is_some() => {
                self.make_block(board, state, ids, p, now)?
            }
            CadTool::Text | CadTool::Block => {
                self.anchor = Some(p);
                self.input.clear();
                return Ok(());
            }
            _ => return Err(INVALID),
        }
        self.cancel();
        Ok(())
    }
}
