//! A common millimetre snapshot for DXF, plotted PDF and manufacturing output.
//! Model space remains Y-up until the last step of the target writer.
use super::dimension::linear::{Landmarks, Linear};
use super::{
    board::position, layers, Board, Drawing, Entity, Layer, LineType, Point, Shape, Style,
};
use crate::{fills, pen_node_ext::PenNodeExt, EditorState, NodeId};
use jian_ops_schema::{
    node::{PenNode, TextContent},
    PenDocument,
};
use std::collections::{BTreeMap, BTreeSet};

mod dxf;
mod pdf;
mod read;
pub use pdf::Page;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone)]
pub struct Graphic {
    pub hidden: bool,
    pub locked: bool,
    pub shape: Shape,
    pub style: Style,
    pub layer: String,
    pub fill: Option<String>,
}
#[derive(Debug, Clone)]
pub struct Label {
    pub hidden: bool,
    pub locked: bool,
    pub mtext: bool,
    pub at: Point,
    pub height: f64,
    pub text: String,
    pub layer: String,
    pub color: String,
    pub rotation: f64,
}
impl Label {
    pub(super) fn width(&self) -> f64 {
        self.height
            * self
                .text
                .lines()
                .map(|line| {
                    line.chars()
                        .map(|c| if c.is_ascii() { 0.59 } else { 1. })
                        .sum::<f64>()
                })
                .fold(0., f64::max)
    }
    pub(super) fn extent(&self) -> f64 {
        self.height * (1. + 1.2 * self.text.lines().count().saturating_sub(1) as f64)
    }
    pub(super) fn corners(&self) -> [Point; 4] {
        let x = Point::from_angle(self.rotation.to_radians());
        let y = x.perp() * self.height;
        let dx = x * self.width();
        let bottom = self.at + y - x.perp() * self.extent();
        [bottom, bottom + dx, self.at + dx + y, self.at + y]
    }
}

#[derive(Default, Clone, Debug)]
pub struct Plot {
    pub graphics: Vec<Graphic>,
    pub labels: Vec<Label>,
    pub layers: BTreeMap<String, Layer>,
    pub warnings: Vec<String>,
    dimensions: Vec<Dimension>,
    pub skipped: usize,
    pub source_unit_mm: Option<f64>,
}

#[derive(Clone, Debug)]
struct Dimension {
    spec: Linear,
    strokes: std::ops::Range<usize>,
    label: usize,
    hidden: bool,
    locked: bool,
}

fn shape_style(board: &Board, node: &PenNode) -> Style {
    let mut style = Style::default();
    if let Some(color) = fills::first_solid_stroke_hex(node) {
        style.color = color.into()
    }
    if let Some(width) = fills::node_stroke_width(node) {
        style.width = width / board.units_per_mm()
    }
    if let Some(dash) = fills::node_stroke(node).and_then(|s| s.dash_pattern.as_ref()) {
        style.line_type = match dash.as_slice() {
            [d, _] if (*d as f64) < board.units_per_mm() => LineType::Dotted,
            [_, _] => LineType::Dashed,
            [_, _, _, _] => LineType::Center,
            _ => LineType::Continuous,
        }
    }
    if style.valid() {
        style
    } else {
        Style::default()
    }
}

impl Board {
    pub fn plot(&self, state: &EditorState) -> Result<Plot, String> {
        let root = self.root(state).ok_or("select a CAD board")?;
        let mut plot = Plot::default();
        for l in self.layers(state) {
            if plot.layers.insert(l.name.clone(), l).is_some() {
                return Err("duplicate layer name".into());
            }
        }
        let mut skipped = 0;
        self.walk(root, |b, n, _, layer| {
            if let Some(o) = b.object(n) {
                plot.graphics.push(Graphic {
                    hidden: false,
                    locked: false,
                    shape: o.shape,
                    style: shape_style(b, n),
                    layer: layer.into(),
                    fill: fills::first_solid_fill_hex(n).map(str::to_owned),
                });
            } else if let PenNode::Text(t) = n {
                let Some(height) = t
                    .font_size
                    .as_ref()
                    .and_then(|v| v.as_number())
                    .map(|v| v / b.units_per_mm())
                else {
                    skipped += 1;
                    return;
                };
                let TextContent::Plain(text) = &t.content else {
                    skipped += 1;
                    return;
                };
                let rotation = -n.base().rotation.unwrap_or_default();
                plot.labels.push(Label {
                    hidden: false,
                    locked: false,
                    mtext: n.base().explain.as_deref() == Some("op:cad-mtext 1")
                        || text.contains('\n'),
                    at: b.plane.to_mm(position(n))
                        - Point::from_angle(rotation.to_radians()).perp() * height,
                    height,
                    text: text.clone(),
                    layer: layer.into(),
                    color: fills::first_solid_fill_hex(n).unwrap_or("#172F49").into(),
                    rotation,
                });
            } else if !n
                .base()
                .explain
                .as_deref()
                .is_some_and(|s| s.starts_with("op:cad-dim "))
            {
                skipped += 1;
            }
        });
        plot.skipped = skipped;
        if skipped > 0 {
            plot.warnings
                .push(format!("Skipped {skipped} unsupported design nodes"))
        }
        for a in self.annotations(state) {
            if a.failed {
                plot.warnings
                    .push(format!("Unresolved dimension {}", a.id.as_str()));
                plot.skipped += 1;
                continue;
            }
            plot.annotation(a, false, false);
        }
        Ok(plot)
    }
}

impl Plot {
    /// Geometry, text and linear dimensions, excluding their display primitives.
    pub fn object_counts(&self) -> [usize; 3] {
        let n = self.dimensions.len();
        let strokes = self
            .dimensions
            .iter()
            .map(|d| d.strokes.len())
            .sum::<usize>();
        [self.graphics.len() - strokes, self.labels.len() - n, n]
    }
    fn annotation(&mut self, a: super::Annotation, hidden: bool, locked: bool) {
        let start = self.graphics.len();
        let style = Style {
            color: "#0B6B72".into(),
            width: 0.2,
            ..Style::default()
        };
        let layer = if a.layer.is_empty() {
            "DIMENSIONS".to_owned()
        } else {
            a.layer
        };
        self.layers.entry(layer.clone()).or_insert_with(|| Layer {
            id: NodeId::NONE,
            name: layer.clone(),
            style: style.clone(),
            visible: true,
            locked: false,
        });
        for [start, end] in a.lines {
            if start.distance(end) > 1e-8 {
                self.graphics.push(Graphic {
                    hidden: false,
                    locked: false,
                    shape: Shape::Curve(Entity::Line { start, end }),
                    style: style.clone(),
                    layer: layer.clone(),
                    fill: None,
                });
            }
        }
        let mut label = Label {
            hidden: false,
            locked: false,
            mtext: false,
            at: a.label,
            height: 3.5,
            text: a.text,
            layer,
            color: style.color,
            rotation: 0.,
        };
        label.at -= Point::new(label.width() / 2., label.height * 0.38);
        if let Some(spec) = a.spec {
            self.dimensions.push(Dimension {
                spec,
                strokes: start..self.graphics.len(),
                label: self.labels.len(),
                hidden,
                locked,
            });
        }
        self.labels.push(label)
    }

    fn dimension_items(&self) -> (BTreeSet<usize>, BTreeSet<usize>) {
        (
            self.dimensions
                .iter()
                .flat_map(|d| d.strokes.clone())
                .collect(),
            self.dimensions.iter().map(|d| d.label).collect(),
        )
    }

    pub fn bounds(&self) -> Result<(Point, Point), String> {
        let mut lo = Point::splat(f64::INFINITY);
        let mut hi = Point::splat(f64::NEG_INFINITY);
        for g in &self.graphics {
            let (a, b) = g.shape.bounds()?;
            lo = lo.min(a);
            hi = hi.max(b)
        }
        for text in &self.labels {
            for p in text.corners() {
                if !p.is_finite() {
                    return Err("invalid text bounds".into());
                }
                lo = lo.min(p);
                hi = hi.max(p)
            }
        }
        if !lo.is_finite() || !hi.is_finite() {
            return Err("no finite CAD geometry".into());
        }
        Ok((lo, hi))
    }

    pub fn document(&self, scale: f64) -> Result<PenDocument, String> {
        let (mut root, plane) = Drawing {
            bounds: Some(self.bounds()?),
            ..Drawing::default()
        }
        .frame(scale)?;
        let board = Board::read(&root).ok_or("invalid board")?;
        let mut groups: BTreeMap<String, PenNode> = BTreeMap::new();
        let mut next = 1;
        let mut allocate = || {
            next += 1;
            format!("n{next}")
        };
        for (name, layer) in &self.layers {
            if name == "0" && layer.visible && !layer.locked {
                continue;
            }
            let mut node = layers::group(name, board.size);
            node.base_mut().id = allocate();
            node.base_mut().visible = Some(layer.visible);
            node.base_mut().locked = Some(layer.locked);
            layer.style.store(&mut node);
            groups.insert(name.clone(), node);
        }
        let children = root.children_mut().ok_or("missing frame")?;
        let mut add = |layer: &str, mut n: PenNode| {
            n.base_mut().id = allocate();
            let id = n.base().id.clone();
            if let Some(dst) = groups.get_mut(layer).and_then(|g| g.children_mut()) {
                dst.push(n)
            } else {
                children.push(n)
            }
            id
        };
        let (strokes, notes) = self.dimension_items();
        let mut bindings = Landmarks::default();
        for (i, g) in self.graphics.iter().enumerate() {
            if strokes.contains(&i) {
                continue;
            }
            let mut node = g.shape.node("n2", &plane)?;
            g.style.apply(&mut node, scale);
            if g.hidden {
                node.base_mut().visible = Some(false);
            }
            if g.locked {
                node.base_mut().locked = Some(true);
            }
            if let Some(color) = &g.fill {
                fills::set_primary_fill_hex(&mut node, color);
                fills::set_primary_fill_opacity(&mut node, 0.24);
            }
            let id = add(&g.layer, node);
            if !self.dimensions.is_empty()
                && !g.hidden
                && self.layers.get(&g.layer).is_none_or(|l| l.visible)
            {
                bindings.record(&id, &g.shape);
            }
        }
        for (i, t) in self.labels.iter().enumerate() {
            if notes.contains(&i) {
                continue;
            }
            let at = t.at + Point::from_angle(t.rotation.to_radians()).perp() * t.height;
            let mut node = board
                .text_node(at, t.height, &t.text, &t.color)
                .map_err(|_| "invalid text")?;
            node.base_mut().rotation = Some(-t.rotation);
            if t.mtext {
                node.base_mut().explain = Some("op:cad-mtext 1".into());
            }
            if t.hidden {
                node.base_mut().visible = Some(false);
            }
            if t.locked {
                node.base_mut().locked = Some(true);
            }
            add(&t.layer, node);
        }
        for d in &self.dimensions {
            let mut node = bindings
                .node(&d.spec, &board)
                .map_err(|_| "invalid linear dimension")?;
            if d.hidden {
                node.base_mut().visible = Some(false);
            }
            if d.locked {
                node.base_mut().locked = Some(true);
            }
            add(&self.labels[d.label].layer, node);
        }
        children.extend(groups.into_values());
        let mut doc = crate::state::empty_document();
        doc.children.push(root);
        Ok(doc)
    }
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub enum FileAction {
    Import,
    Dxf,
    Pdf(Page),
    Cut,
    Stl,
}

pub struct PartFile {
    pub bytes: Vec<u8>,
    pub name: &'static str,
    pub mime: &'static str,
    pub extension: &'static str,
}

impl super::Plate {
    pub fn cut_plot(&self) -> Plot {
        let mut plot = Plot::default();
        for obj in self.cuts.iter().chain(std::iter::once(&self.outer)) {
            plot.graphics.push(Graphic {
                hidden: false,
                locked: false,
                layer: if obj.id == self.outer.id {
                    "CUT_OUTER"
                } else {
                    "CUT_INNER"
                }
                .into(),
                shape: obj.shape.clone(),
                style: Style::default(),
                fill: None,
            });
        }
        plot
    }
}

impl EditorState {
    pub fn cad_part_file(&self, action: FileAction) -> Result<PartFile, String> {
        let b = match &self.cad {
            Some(c) => c.board(self).ok_or("no active drawing")?,
            None => Board::initial(self),
        };
        let part = b
            .plate(self)
            .map_err(|e| format!("Invalid part: {e:?}"))?
            .ok_or("Define a flat part first (F4)")?;
        match action {
            FileAction::Cut => Ok(PartFile {
                bytes: part.cut_plot().dxf()?.into_bytes(),
                name: "contours.dxf",
                mime: "image/vnd.dxf",
                extension: "dxf",
            }),
            FileAction::Stl => Ok(PartFile {
                bytes: part.mesh()?.stl(),
                name: "part.stl",
                mime: "model/stl",
                extension: "stl",
            }),
            _ => Err("Expected a part export".into()),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ImportReport {
    pub objects: Option<[usize; 3]>,
    pub source_unit_mm: Option<f64>,
    pub skipped: usize,
    pub details: Vec<ImportDetail>,
}

#[derive(Clone, Debug)]
pub struct ImportDetail {
    pub text: String,
    pub loss: bool,
}

#[derive(Clone, Debug, Default)]
pub struct OutputOptions {
    pub open: bool,
    pub page: Page,
    pub request: Option<FileAction>,
    pub notice: Option<String>,
    pub report: Option<ImportReport>,
    pub report_page: Option<usize>,
}

impl EditorState {
    pub fn cad_plot(&self) -> Result<Plot, String> {
        let board = self
            .cad
            .as_ref()
            .and_then(|s| s.board(self))
            .ok_or("no active drawing")?;
        board.plot(self)
    }
    pub fn cad_file_action(&mut self) -> Option<FileAction> {
        self.cad.as_mut()?.output.request.take()
    }
    pub fn cad_file_notice(&mut self, notice: Option<String>) {
        if let Some(cad) = &mut self.cad {
            cad.output.notice = notice;
        }
    }
    fn cad_report(&mut self, report: ImportReport) {
        if let Some(cad) = &mut self.cad {
            cad.cancel();
            cad.output.report = Some(report);
            cad.output.open = true;
            cad.output.report_page = Some(0);
        }
    }

    pub fn cad_import_error(&mut self, message: String) {
        self.cad_report(ImportReport {
            details: message
                .split(", ")
                .map(|s| ImportDetail {
                    text: s.to_owned(),
                    loss: true,
                })
                .collect(),
            ..Default::default()
        });
    }

    /// Always import into a fresh frame so the existing drawing keeps its
    /// origin, scale, layers and selection history.
    pub fn import_dxf(
        &mut self,
        ids: Option<&mut crate::DocumentIdAllocator>,
        src: &str,
        now: u64,
    ) -> Result<Vec<String>, String> {
        let plot = Plot::read_dxf(src)?;
        let (lo, hi) = plot.bounds()?;
        let scale = (1100. / (hi - lo).max_element()).clamp(0.0001, 1000.);
        let mut frame = plot.document(scale)?.children.remove(0);
        let mut board = Board::read(&frame).ok_or("invalid drawing frame")?;
        board.id = NodeId::NONE;
        if !crate::blank_starter::active_page_is_blank_starter(self)
            && !self.active_children().is_empty()
        {
            board.at.x = self
                .active_children()
                .iter()
                .map(|r| position(r).x + r.width_px().unwrap_or(0.))
                .fold(0., f64::max)
                + 80.;
        }
        let nodes = std::mem::take(frame.children_mut().ok_or("empty DXF")?);
        let root = board
            .place(
                self,
                ids.map(|a| a as &mut dyn crate::IdAllocator),
                nodes,
                &NodeId::NONE,
                now,
            )
            .map_err(|e| format!("DXF import: {e:?}"))?;
        self.set_single_selection(root);
        self.cad_start();
        self.cad_report(ImportReport {
            objects: Some(plot.object_counts()),
            source_unit_mm: plot.source_unit_mm,
            skipped: plot.skipped,
            details: plot
                .warnings
                .iter()
                .map(|s| ImportDetail {
                    text: s.clone(),
                    loss: s.contains(" × Skipped ") || s.contains("Other unsupported"),
                })
                .collect(),
        });
        Ok(plot.warnings)
    }
}
