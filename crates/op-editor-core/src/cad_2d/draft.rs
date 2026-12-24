//! Local gesture state for drawing on a calibrated board. Pointer and
//! numeric entry resolve through one preview, including on confirmation.
use super::{geometry, input, Arc, Board, Entity, Point, Shape, Snap};
use crate::tracked_doc::DocEpoch;
use crate::{EditorState, IdAllocator, NodeId, Tool};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CadTool {
    Select,
    Modify(super::Edit),
    Dimension(super::DimensionKind),
    Line,
    Rectangle,
    Circle,
    Arc,
    Polyline,
    Text,
    Fill,
    Block,
    InsertBlock,
    Explode,
    Window,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DraftError {
    Plate(super::PlateIssue),
    Invalid,
    ReadOnly,
    Rejected,
    BoardUnavailable,
}

#[derive(Debug, Clone, Copy)]
pub struct DraftPreview {
    pub point: Point,
    pub snap: Option<Snap>,
    pub entity: Option<Entity>,
}

#[derive(Debug, Clone)]
pub struct PartView {
    pub open: bool,
    pub yaw: f32,
    pub pitch: f32,
    pub measure: bool,
    pub anchor: NodeId,
}

impl Default for PartView {
    fn default() -> Self {
        Self {
            open: false,
            yaw: -25.,
            pitch: 36.,
            measure: false,
            anchor: NodeId::NONE,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CadSession {
    seed: Board,
    before_first: DocEpoch,
    page: usize,
    pub(super) root: NodeId,
    pub layer: NodeId,
    pub(super) block: NodeId,
    pub layer_page: Option<usize>,
    pub tool: CadTool,
    pub ortho: bool,
    pub chain: bool,
    pub snapping: bool,
    pub anchor: Option<Point>,
    pub vertices: Vec<Point>,
    pub(super) picks: Vec<super::modify::Pick>,
    pub menu: bool,
    pub examples: bool,
    pub output: super::exchange::OutputOptions,
    pub part: super::PartPanel,
    pub view: PartView,
    pub grid: bool,
    pub(super) survey: super::dimension::Survey,
    pub pointer: Option<[f32; 2]>,
    pub input: String,
    pub error: Option<DraftError>,
}

impl CadSession {
    pub fn new(state: &EditorState) -> Self {
        let seed = Board::initial(state);
        Self {
            layer: NodeId::NONE,
            block: NodeId::NONE,
            layer_page: None,
            root: seed.id.clone(),
            seed,
            before_first: state.doc.epoch(),
            page: state.ui.active_page_index,
            tool: CadTool::Line,
            ortho: false,
            chain: false,
            snapping: true,
            anchor: None,
            vertices: Vec::new(),
            picks: vec![],
            menu: false,
            examples: false,
            output: Default::default(),
            part: Default::default(),
            view: Default::default(),
            grid: false,
            survey: Default::default(),
            pointer: None,
            input: String::new(),
            error: None,
        }
    }

    pub fn board(&self, state: &EditorState) -> Option<Board> {
        if state.ui.active_page_index != self.page {
            return None;
        }
        if !self.root.is_real()
            || (!self.seed.id.is_real() && self.before_first == state.doc.epoch())
        {
            return Some(self.seed.clone());
        }
        state
            .active_children()
            .iter()
            .find(|n| {
                use crate::pen_node_ext::PenNodeExt;
                n.id_str() == self.root.as_str()
            })
            .and_then(Board::read)
    }

    pub fn cancel(&mut self) {
        self.view.anchor = NodeId::NONE;
        self.part = Default::default();
        self.anchor = None;
        self.survey = Default::default();
        self.vertices.clear();
        self.picks.clear();
        self.menu = false;
        self.examples = false;
        self.output.open = false;
        self.output.report_page = None;
        self.output.notice = None;
        self.layer_page = None;
        self.block = NodeId::NONE;
        self.input.clear();
        self.error = None;
    }

    pub fn set_tool(&mut self, tool: CadTool) {
        self.cancel();
        self.tool = tool;
    }

    pub fn type_char(&mut self, c: char) -> bool {
        if self.tool == CadTool::Select
            || !matches!(c, '0'..='9' | '.' | ',' | '-' | '+' | '@' | '<')
        {
            return false;
        }
        self.error = None;
        if self.input.len() < 72 {
            self.input.push(c);
        }
        true
    }

    /// Length follows the cursor. With no pointer a positive length is +X.
    /// Full coordinates always take precedence over ortho and object snaps.
    fn numeric(&self, pointer: Option<Point>) -> Result<Point, DraftError> {
        let text = self.input.as_str();
        if text.contains(',') {
            return input::point(text, self.anchor).map_err(|_| DraftError::Invalid);
        }
        let start = self.anchor.ok_or(DraftError::Invalid)?;
        if self.tool == CadTool::Rectangle {
            return Err(DraftError::Invalid);
        }
        let parse = |s: &str| {
            s.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or(DraftError::Invalid)
        };
        let (length, angle) = match text.split_once('<') {
            Some((len, a)) if matches!(self.tool, CadTool::Line | CadTool::Polyline) => {
                (parse(len)?, Some(parse(a)?))
            }
            _ => (parse(text)?, None),
        };
        if length <= 0. {
            return Err(DraftError::Invalid);
        }
        let direction = if let Some(a) = angle {
            let a = a.rem_euclid(360.);
            match a {
                0. => Point::X,
                90. => Point::Y,
                180. => -Point::X,
                270. => -Point::Y,
                _ => Point::from_angle(a.to_radians()),
            }
        } else {
            let dir = self.constrain(pointer.unwrap_or(start)) - start;
            dir.try_normalize().unwrap_or(Point::X)
        };
        Ok(start + direction * length)
    }

    fn constrain(&self, p: Point) -> Point {
        if let Some(a) = self
            .anchor
            .filter(|_| self.ortho && matches!(self.tool, CadTool::Line | CadTool::Polyline))
        {
            let v = (p - a).abs();
            if v.x >= v.y {
                return Point::new(p.x, a.y);
            }
            return Point::new(a.x, p.y);
        }
        p
    }

    pub fn preview(
        &self,
        state: &EditorState,
        board: &Board,
        pointer_doc: Option<Point>,
    ) -> Result<DraftPreview, DraftError> {
        let pointer = pointer_doc.map(|p| board.to_mm(p));
        let mut snap = None;
        let target = if !self.input.is_empty() {
            self.numeric(pointer)?
        } else {
            let p = pointer.ok_or(DraftError::Invalid)?;
            if self.snapping
                && !matches!(self.tool, CadTool::Fill | CadTool::Explode)
                && (self.tool != CadTool::InsertBlock || self.block.is_real())
            {
                let tol = 9. / (state.viewport.zoom as f64 * board.units_per_mm());
                snap = geometry::snap_at(
                    &board.features(state),
                    p,
                    tol,
                    self.anchor
                        .filter(|_| matches!(self.tool, CadTool::Line | CadTool::Polyline)),
                );
                if self.tool == CadTool::Polyline && self.vertices.len() >= 3 {
                    let start = self.vertices[0];
                    if start.distance(p) <= tol
                        && snap.is_none_or(|s| start.distance(p) <= s.at.distance(p))
                    {
                        snap = Some(Snap {
                            at: start,
                            kind: super::SnapKind::Endpoint,
                        })
                    }
                }
            }
            snap.map_or_else(|| self.constrain(p), |s| s.at)
        };
        if !target.is_finite() || !board.to_document(target).as_vec2().is_finite() {
            return Err(DraftError::Invalid);
        }
        let entity = match (self.tool, self.anchor) {
            (CadTool::Arc, Some(via)) if self.vertices.len() == 2 => Some(Entity::Arc(
                Arc::through(self.vertices[0], via, target).map_err(|_| DraftError::Invalid)?,
            )),
            (CadTool::Line | CadTool::Polyline | CadTool::Arc, Some(start)) => {
                Some(Entity::Line { start, end: target })
            }
            (CadTool::Circle, Some(center)) => Some(Entity::Circle {
                center,
                radius: center.distance(target),
            }),
            (CadTool::Rectangle | CadTool::Block | CadTool::Window, Some(a)) => {
                Some(Entity::Rectangle { a, b: target })
            }
            _ => None,
        };
        if let Some(e) = entity {
            e.bounds().map_err(|_| DraftError::Invalid)?;
        }
        Ok(DraftPreview {
            point: target,
            snap,
            entity,
        })
    }

    fn finish_polyline(
        &mut self,
        board: &Board,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        closed: bool,
        now_ms: u64,
    ) -> Result<(), DraftError> {
        self.root = board.insert(
            state,
            ids,
            Shape::Polyline {
                points: self.vertices.clone(),
                closed,
            },
            &self.layer,
            now_ms,
        )?;
        self.cancel();
        Ok(())
    }

    pub(super) fn confirm(
        &mut self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        pointer_doc: Option<Point>,
        now_ms: u64,
    ) -> Result<(), DraftError> {
        let board = self.board(state).ok_or(DraftError::BoardUnavailable)?;
        if matches!(
            self.tool,
            CadTool::Text
                | CadTool::Fill
                | CadTool::Block
                | CadTool::InsertBlock
                | CadTool::Explode
        ) {
            return self.organize(state, &board, ids, pointer_doc, now_ms);
        }
        if let CadTool::Dimension(kind) = self.tool {
            return self.dimension_confirm(state, &board, ids, pointer_doc, now_ms, kind);
        }
        if let CadTool::Modify(kind) = self.tool {
            return self.edit_confirm(state, &board, ids, pointer_doc, now_ms, kind);
        }
        if self.tool == CadTool::Select {
            let Some(doc) = pointer_doc else {
                return Ok(());
            };
            let tol = 7. / (state.viewport.zoom as f64 * board.units_per_mm());
            let point = board.to_mm(doc);
            let label = board
                .annotations(state)
                .into_iter()
                .filter(|a| !a.locked)
                .find(|a| a.label.distance(point) <= tol * 1.5);
            let hit = label
                .map(|a| a.id)
                .or_else(|| geometry::pick(&board.features(state), point, tol))
                .or_else(|| {
                    board
                        .annotations(state)
                        .into_iter()
                        .find(|a| !a.locked && a.pick_distance(point) < tol)
                        .map(|a| a.id)
                });
            if let Some(id) = hit {
                state.set_single_selection(id);
            } else {
                state.clear_selection();
            }
            return Ok(());
        }
        if self.tool == CadTool::Polyline
            && self.vertices.len() >= 2
            && self.input.is_empty()
            && pointer_doc.is_none()
        {
            return self.finish_polyline(&board, state, ids, false, now_ms);
        }
        let result = self.preview(state, &board, pointer_doc)?;
        if self.tool == CadTool::Window {
            if let Some(first) = self.anchor {
                self.output.page.window = Some([first, result.point]);
                self.set_tool(CadTool::Select);
                self.output.open = true;
            } else {
                self.anchor = Some(result.point);
                self.input.clear();
            }
            return Ok(());
        }
        if self.tool == CadTool::Polyline || (self.tool == CadTool::Arc && self.vertices.len() < 2)
        {
            if self.tool == CadTool::Polyline
                && self.vertices.len() >= 3
                && result.point.distance(self.vertices[0]) < 1e-8
            {
                return self.finish_polyline(&board, state, ids, true, now_ms);
            }
            self.vertices.push(result.point);
            self.anchor = Some(result.point);
            self.input.clear();
            return Ok(());
        }
        if let Some(entity) = result.entity {
            self.root = board.insert(state, ids, Shape::Curve(entity), &self.layer, now_ms)?;
            self.vertices.clear();
            self.anchor = (self.chain && self.tool == CadTool::Line).then_some(result.point);
        } else {
            self.anchor = Some(result.point);
        }
        self.error = None;
        self.input.clear();
        Ok(())
    }
}

impl EditorState {
    /// A live MCP pull can replace the forest while a gesture is in
    /// progress. Discard every pending pick but keep the mode on that board.
    pub fn cad_resume_after_sync(&mut self, mut cad: CadSession) {
        if cad.page != self.ui.active_page_index {
            return;
        }
        if cad.root.is_real() && cad.board(self).is_none() {
            return;
        }
        if !cad.root.is_real() {
            cad.seed = Board::initial(self);
            cad.root = cad.seed.id.clone();
        }
        cad.cancel();
        cad.restore_layer(self);
        self.cad = Some(cad);
    }

    /// Only a standalone part gets an inspector on open. Mixed canvases,
    /// ordinary drawings and pages with multiple boards retain their tools.
    pub fn cad_open_part(&mut self) {
        let [root] = self.active_children() else {
            return;
        };
        if Board::read(root).is_some_and(|b| matches!(b.plate(self), Ok(Some(_)))) {
            self.cad_start();
            self.cad_inspect_linked();
        }
    }

    pub fn cad_inspect_linked(&mut self) {
        if self
            .cad
            .as_ref()
            .is_some_and(|s| s.view.open && !s.part.open)
        {
            self.chat.focused = false;
            self.cad_part_input(None, super::PartInput::Open, 0);
        }
    }

    pub fn cad_start(&mut self) {
        let mut session = CadSession::new(self);
        session.view.open = !matches!(session.seed.plate(self), Ok(None));
        self.clear_selection();
        self.tool = Tool::Select;
        self.cad = Some(session);
    }

    pub fn cad_confirm(
        &mut self,
        ids: Option<&mut crate::DocumentIdAllocator>,
        pointer_doc: Option<Point>,
        now_ms: u64,
    ) -> bool {
        let Some(mut session) = self.cad.take() else {
            return false;
        };
        let result = session.confirm(
            self,
            ids.map(|a| a as &mut dyn IdAllocator),
            pointer_doc,
            now_ms,
        );
        session.error = result.err();
        self.cad = Some(session);
        result.is_ok()
    }
}
