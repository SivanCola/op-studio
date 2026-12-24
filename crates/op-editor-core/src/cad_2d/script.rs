//! Transactional millimetre commands shared by chat, MCP and local automation.
//! Run once for diagnostics, then against the live allocator on acceptance.
use super::{
    input, layers, modify, transaction::Change, Board, CadSession, CadTool, DimensionKind,
    DraftError, Drawing, Edit, Entity, LayerAction, Point, Shape,
};
use crate::{EditorCommand, EditorState, History, IdAllocator, NodeId, PenNodeExt};
use serde_json::{json, Value};

type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Debug, PartialEq)]
pub struct CadProgram {
    page: usize,
    revision: u64,
    board: NodeId,
    operations: String,
}

fn shape_data(shape: &Shape) -> Value {
    match shape {
        Shape::Chain { edges, closed } => {
            json!({"type":"polyline","segments":edges.iter().map(|&e|shape_data(&Shape::Curve(e))).collect::<Vec<_>>(),"closed":closed})
        }
        Shape::Curve(Entity::Line { start, end }) => {
            json!({"type":"line","start":start.to_array(),"end":end.to_array()})
        }
        Shape::Curve(Entity::Rectangle { a, b }) => {
            json!({"type":"rect","min":a.min(*b).to_array(),"max":a.max(*b).to_array()})
        }
        Shape::Curve(Entity::Circle { center, radius }) => {
            json!({"type":"circle","center":center.to_array(),"radius":radius})
        }
        Shape::Curve(Entity::Arc(a)) => {
            json!({"type":"arc","center":a.center.to_array(),"radius":a.radius,"startDeg":a.start.to_degrees(),"sweepDeg":a.sweep.to_degrees()})
        }
        Shape::Polyline { points, closed } => {
            json!({"type":"polyline","points":points.iter().map(|p|p.to_array()).collect::<Vec<_>>(),"closed":closed})
        }
    }
}

fn session(state: &EditorState, id: Option<&str>) -> Result<CadSession> {
    let mut cad = CadSession::new(state);
    if let Some(id) = id {
        cad.root = NodeId::new_opt(id).ok_or("invalid board id")?;
    } else if let Some(active) = state.cad.as_ref().and_then(|s| s.board(state)) {
        cad.root = active.id;
    }
    cad.board(state)
        .ok_or("CAD board unavailable on this page")?;
    Ok(cad)
}

impl EditorState {
    /// Coordinates always refer to the board origin. Never present canvas
    /// pixels, invisible geometry or a cached set of shape coordinates as CAD.
    pub fn cad_inspect(&self, id: Option<&str>, offset: usize) -> Result<Value> {
        let cad = session(self, id)?;
        let b = cad.board(self).ok_or("board unavailable")?;
        let mut objects = vec![];
        let mut count = 0usize;
        if let Some(root) = b.root(self) {
            b.walk(root, |frame, n, block, layer| {
                let Some(o) = frame.object(n) else { return };
                count += 1;
                if count <= offset || objects.len() >= 100 {
                    return;
                }
                let mut row = shape_data(&o.shape);
                row["id"] = json!(o.id.as_str());
                row["layer"] = json!(layer);
                row["locked"] = json!(o.locked || block.is_some());
                if let Some(group) = block {
                    row["block"] = json!(group.id_str())
                }
                objects.push(row);
            });
        }
        let dimensions = b
            .annotations(self)
            .into_iter()
            .take(100)
            .map(|a| json!({"id":a.id.as_str(),"text":a.text,"failed":a.failed}))
            .collect::<Vec<_>>();
        let layers = b
            .layers(self)
            .into_iter()
            .map(|l| json!({"name":l.name,"locked":l.locked,"visible":l.visible,"style":l.style}))
            .collect::<Vec<_>>();
        let boards = self
            .active_children()
            .iter()
            .filter_map(Board::read)
            .map(|b| b.id.as_str().to_owned())
            .collect::<Vec<_>>();
        let plate = match b.plate(self) {
            Ok(part) => part.map(|p| p.summary()),
            Err(e) => Some(json!({"error":reason(e)})),
        };
        Ok(
            json!({"boardId":b.id.is_real().then(||b.id.as_str()),"boards":boards,"revision":self.revision,"units":"mm","yAxis":"up","locked":b.locked,"layers":layers,"objects":objects,"count":count,"offset":offset,"dimensions":dimensions,"plate":plate}),
        )
    }

    pub fn cad_command(
        &self,
        board: Option<&str>,
        operations: &str,
    ) -> Result<(EditorCommand, Value)> {
        if operations.len() > 64 * 1024 {
            return Err("CAD batch exceeds 64 KiB".into());
        }
        let program = CadProgram {
            board: session(self, board)?.root,
            revision: self.revision,
            page: self.ui.active_page_index,
            operations: operations.to_owned(),
        };
        let mut draft = self.clone();
        let mut ids = draft.document_ids(1).map_err(|e| format!("{e:?}"))?;
        let id = program.run(&mut draft, &mut ids)?;
        let mut preview = draft.cad_inspect(Some(id.as_str()), 0)?;
        // The host can supply a different allocator. Inspect again after a
        // write for authoritative ids and revision.
        preview.as_object_mut().unwrap().remove("revision");
        Ok((EditorCommand::CadEdit(Box::new(program)), preview))
    }
}

impl CadProgram {
    pub(crate) fn apply(&self, state: &mut EditorState, ids: &mut dyn IdAllocator) -> bool {
        let mut draft = state.clone();
        let Ok(board) = self.run(&mut draft, ids) else {
            return false;
        };
        state.commit_history();
        state.doc = draft.doc;
        state.clear_selection();
        let view_change = self.operations.split([';', '\n']).rev().find_map(|s| {
            match s.split_whitespace().next()?.to_ascii_uppercase().as_str() {
                "PLATE" => Some(true),
                "UNLINK" => Some(false),
                _ => None,
            }
        });
        if let Some(c) = &mut state.cad {
            if !c.root.is_real() || c.root == board {
                c.cancel();
                c.root = board;
                if let Some(open) = view_change {
                    c.view.open = open;
                }
            }
        }
        true
    }

    fn run(&self, state: &mut EditorState, ids: &mut dyn IdAllocator) -> Result<NodeId> {
        if self.page != state.ui.active_page_index || self.revision != state.revision {
            return Err("document changed, inspect again".into());
        }
        let mut cad = session(state, self.board.is_real().then(|| self.board.as_str()))?;
        if cad.root != self.board {
            return Err("board changed".into());
        }
        let mut count = 0;
        for line in self
            .operations
            .lines()
            .flat_map(|line| line.split(';'))
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            count += 1;
            if count > 256 {
                return Err("at most 256 CAD commands per edit".into());
            }
            state.history = History::new();
            cad.operation(state, ids, line)
                .map_err(|e| format!("CAD command {count}: {e}"))?;
        }
        if state.revision == self.revision {
            return Err("no document changes".into());
        }
        Ok(cad.root)
    }
}

fn point(s: &str) -> Result<Point> {
    input::point(s, None).map_err(String::from)
}
fn number(s: &str) -> Result<f64> {
    s.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| "expected a finite number".into())
}
fn reason(e: DraftError) -> String {
    match e {
        DraftError::Invalid => "invalid geometry or input",
        DraftError::ReadOnly => "read-only drawing, layer or object",
        DraftError::BoardUnavailable => "board unavailable",
        DraftError::Rejected => "edit rejected",
        DraftError::Plate(issue) => issue.message(),
    }
    .into()
}

impl CadSession {
    fn operation(
        &mut self,
        state: &mut EditorState,
        ids: &mut dyn IdAllocator,
        line: &str,
    ) -> Result<()> {
        let b = self.board(state).ok_or("board unavailable")?;
        let mut words = line.split_whitespace();
        let cmd = words.next().unwrap().to_ascii_uppercase();
        let args: Vec<_> = words.collect();
        let a = args.as_slice();
        match cmd.as_str() {
            "PLATE" | "SIZE" | "HOLE" | "WINDOW" | "GRID" | "INSETS" | "UNLINK" => {
                use super::PlateEdit::*;
                let edit = match (cmd.as_str(), a) {
                    ("PLATE", [outer, t, cuts @ ..]) => Define {
                        outer: NodeId::new(*outer),
                        thickness: number(t)?,
                        cuts: cuts.iter().map(|s| NodeId::new(*s)).collect(),
                    },
                    ("SIZE", [w, h, t]) => Resize {
                        size: Point::new(number(w)?, number(h)?),
                        thickness: number(t)?,
                    },
                    ("HOLE", [xy, d]) => Hole {
                        center: point(xy)?,
                        diameter: number(d)?,
                    },
                    ("WINDOW", [xy, w, h]) => Window {
                        center: point(xy)?,
                        size: Point::new(number(w)?, number(h)?),
                    },
                    ("GRID", [cols, rows, margin, d]) => Grid {
                        columns: cols.parse().map_err(|_| "invalid columns")?,
                        rows: rows.parse().map_err(|_| "invalid rows")?,
                        inset: point(margin)?,
                        diameter: number(d)?,
                    },
                    ("INSETS", [margin, d]) => ChangeGrid {
                        inset: point(margin)?,
                        diameter: number(d)?,
                    },
                    ("UNLINK", []) => Unlink,
                    _ => return Err("invalid part arguments".into()),
                };
                b.edit_plate(state, Some(ids), edit, 0).map_err(reason)?;
            }
            "LINE" | "RECT" | "ARC" | "PLINE" | "CIRCLE" => {
                let drawing = Drawing::parse(line)?;
                let mut nodes = Vec::new();
                let style = b.layer_style(state, &self.layer).map_err(reason)?;
                for shape in drawing.entities() {
                    let mut node = shape.node("n2", &b.plane)?;
                    style.apply(&mut node, b.units_per_mm());
                    nodes.push(node);
                }
                self.root = b
                    .place(state, Some(ids), nodes, &self.layer, 0)
                    .map_err(reason)?;
            }
            "LAYER" if !a.is_empty() => {
                let name = a.join(" ");
                let action = if name == "0" {
                    LayerAction::Active(NodeId::NONE)
                } else if let Some(l) = b.layers(state).into_iter().find(|l| l.name == name) {
                    LayerAction::Active(l.id)
                } else {
                    LayerAction::New(name)
                };
                self.apply_layer(state, Some(ids), action, 0)
                    .map_err(reason)?;
            }
            "TEXT" if a.len() >= 3 => {
                let color = b.layer_style(state, &self.layer).map_err(reason)?.color;
                let node = b
                    .text_node(point(a[0])?, number(a[1])?, &a[2..].join(" "), &color)
                    .map_err(reason)?;
                self.root = b
                    .place(state, Some(ids), vec![node], &self.layer, 0)
                    .map_err(reason)?;
            }
            "DIMX" | "DIMY" | "DIMALIGNED" | "DIMR" | "DIMD" | "DIMANGLE" => {
                use DimensionKind::*;
                let kind = match cmd.as_str() {
                    "DIMX" => Horizontal,
                    "DIMY" => Vertical,
                    "DIMR" => Radius,
                    "DIMD" => Diameter,
                    "DIMANGLE" => Angular,
                    _ => Aligned,
                };
                let expected = if matches!(kind, Radius | Diameter) {
                    2
                } else {
                    3
                };
                if a.len() != expected {
                    return Err("expected picked points and label position".into());
                }
                self.set_tool(CadTool::Dimension(kind));
                for s in a {
                    point(s)?;
                    self.input = (*s).to_string();
                    self.confirm(state, Some(ids), None, 0).map_err(reason)?;
                }
            }
            "MOVE" | "COPY" | "ROTATE" | "MIRROR" | "RADIUS" | "DELETE" | "OFFSET" | "RESIZE" => {
                let id = a.first().ok_or("missing object id")?;
                let obj = b
                    .objects(state)
                    .into_iter()
                    .find(|o| o.id.as_str() == *id)
                    .ok_or("unknown or hidden object id")?;
                if obj.locked {
                    return Err(reason(DraftError::ReadOnly));
                }
                let source = obj.id.clone();
                let zero = Point::ZERO;
                let shape = match (cmd.as_str(), &a[1..]) {
                    ("DELETE", []) => {
                        if b.plate(state)
                            .map_err(reason)?
                            .is_some_and(|p| p.contains(&source))
                        {
                            return b
                                .edit_plate(state, Some(ids), super::PlateEdit::Remove(source), 0)
                                .map_err(reason);
                        }
                        return b
                            .commit(state, Some(ids), 0, |root, _, _| {
                                let children =
                                    root.children_mut().ok_or(DraftError::BoardUnavailable)?;
                                let (layer, i) =
                                    layers::owner(children, &source).ok_or(DraftError::Invalid)?;
                                layers::editable(children, layer)?.remove(i);
                                Ok(())
                            })
                            .map_err(reason);
                    }
                    ("MOVE" | "COPY", [delta]) => {
                        modify::transformed(&obj.shape, Edit::Move, zero, point(delta)?, 0.)
                    }
                    ("ROTATE", [pivot, degrees]) => modify::transformed(
                        &obj.shape,
                        Edit::Rotate,
                        point(pivot)?,
                        zero,
                        number(degrees)?,
                    ),
                    ("MIRROR", [p, q]) => {
                        modify::transformed(&obj.shape, Edit::Mirror, point(p)?, point(q)?, 0.)
                    }
                    ("OFFSET", [distance, side]) => {
                        let at = point(side)?;
                        let p = modify::Pick::nearest(vec![obj], at, f64::INFINITY)
                            .ok_or("offset needs a side point")?;
                        modify::offset(&p, number(distance)?, Some(at))
                    }
                    ("RADIUS", [r]) => {
                        let Shape::Curve(Entity::Circle { center, .. }) = obj.shape else {
                            return Err("expected circle id".into());
                        };
                        Ok(Shape::Curve(Entity::Circle {
                            center,
                            radius: number(r)?,
                        }))
                    }
                    ("RESIZE", [w, h]) => {
                        if b.plate(state)
                            .map_err(reason)?
                            .is_some_and(|p| p.outer.id == source)
                        {
                            return Err("use SIZE width height thickness for a plate".into());
                        }
                        let Shape::Curve(Entity::Rectangle { a, b }) = obj.shape else {
                            return Err("expected rectangle id".into());
                        };
                        let size = Point::new(number(w)?, number(h)?);
                        if size.min_element() <= 0. {
                            return Err("expected positive width and height".into());
                        }
                        Ok(Shape::Curve(Entity::Rectangle {
                            a: a.min(b),
                            b: a.min(b) + size,
                        }))
                    }
                    _ => return Err("invalid modification arguments".into()),
                }
                .map_err(reason)?;
                shape.bounds()?;
                b.apply_changes(
                    state,
                    Some(ids),
                    vec![Change {
                        source,
                        shape,
                        copy: matches!(cmd.as_str(), "COPY" | "OFFSET"),
                    }],
                    0,
                )
                .map_err(reason)?;
            }
            _ => return Err(format!("unknown or incomplete command {cmd}")),
        }
        Ok(())
    }
}
