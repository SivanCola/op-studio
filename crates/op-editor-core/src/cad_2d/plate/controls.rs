//! Shared keyboard and pointer state. Coordinates and all dimensions are mm.
use super::*;
use crate::{
    cad_2d::{modify::Pick, CadSession, CadTool},
    DocumentIdAllocator,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PartMode {
    #[default]
    Define,
    Size,
    Hole,
    Window,
    Grid,
    Pattern,
    Unlink,
}

#[derive(Clone, Debug, Default)]
pub struct PartPanel {
    pub open: bool,
    pub mode: PartMode,
    pub picks: Vec<NodeId>,
    pub input: String,
    pub selected: NodeId,
    /// None keeps the original comma-separated keyboard command active.
    pub focus: Option<usize>,
    pub select_all: bool,
}

#[derive(Debug, Clone)]
pub enum PartInput {
    Open,
    Mode(PartMode),
    Focus(usize),
    Step(usize, i8),
    Example,
    Pick(Point),
    All,
    Remove,
    Apply,
    Clear,
}

impl PartPanel {
    fn edit(&self) -> Result<PlateEdit> {
        let v: Vec<f64> = self
            .input
            .split(',')
            .map(|s| {
                s.trim()
                    .parse()
                    .ok()
                    .filter(|n: &f64| n.is_finite())
                    .ok_or(DraftError::Invalid)
            })
            .collect::<Result<_>>()
            .unwrap_or_default();
        if self.mode == PartMode::Unlink && self.input.is_empty() {
            return Ok(PlateEdit::Unlink);
        }
        match (self.mode, v.as_slice()) {
            (PartMode::Define, &[thickness]) => Ok(PlateEdit::Define {
                outer: self.picks.first().ok_or(Issue::Open)?.clone(),
                cuts: self.picks[1..].to_vec(),
                thickness,
            }),
            (PartMode::Size, &[w, h, thickness]) => Ok(PlateEdit::Resize {
                size: Point::new(w, h),
                thickness,
            }),
            (PartMode::Hole, &[x, y, diameter]) => Ok(PlateEdit::Hole {
                center: Point::new(x, y),
                diameter,
            }),
            (PartMode::Window, &[x, y, w, h]) => Ok(PlateEdit::Window {
                center: Point::new(x, y),
                size: Point::new(w, h),
            }),
            (PartMode::Grid, &[cols, rows, x, y, diameter])
                if cols.fract() == 0. && rows.fract() == 0. =>
            {
                Ok(PlateEdit::Grid {
                    columns: cols as usize,
                    rows: rows as usize,
                    inset: Point::new(x, y),
                    diameter,
                })
            }
            (PartMode::Pattern, &[x, y, diameter]) => Ok(PlateEdit::ChangeGrid {
                inset: Point::new(x, y),
                diameter,
            }),
            _ => Err(DraftError::Invalid),
        }
    }
    pub fn fields(&self) -> &'static str {
        match self.mode {
            PartMode::Define => "T",
            PartMode::Size => "W,H,T",
            PartMode::Hole => "Cx,Cy,Ø",
            PartMode::Window => "Cx,Cy,W,H",
            PartMode::Grid => "Nx,Ny,ΔX,ΔY,Ø",
            PartMode::Pattern => "ΔX,ΔY,Ø",
            PartMode::Unlink => "",
        }
    }
    pub fn example(&self) -> &'static str {
        match self.mode {
            PartMode::Define => "3",
            PartMode::Size => ",,",
            PartMode::Hole => "20,20,4",
            PartMode::Window => "40,25,24,12",
            PartMode::Grid => "2,2,6,6,3.2",
            PartMode::Pattern => "6,6,3.2",
            PartMode::Unlink => "",
        }
    }

    fn reset_fields(&mut self) {
        self.input.clear();
        self.focus = None;
        self.select_all = false;
    }

    pub fn next_field(&self) -> usize {
        let count = self.fields().split(',').count();
        match self.focus {
            Some(i) => (i + 1) % count,
            None if self.input.is_empty() => 0,
            None => self.input.split(',').count() % count,
        }
    }

    fn focus_field(&mut self, i: usize) {
        let count = self.fields().split(',').count();
        if self.mode == PartMode::Unlink || i >= count {
            return;
        }
        // Empty fields remain empty. Placeholder examples are never submitted.
        while self.input.split(',').count() < count {
            self.input.push(',');
        }
        self.focus = Some(i);
        self.select_all = true;
    }

    fn change_field(&mut self, ch: Option<char>) {
        let Some(i) = self.focus else { return };
        let count = self.fields().split(',').count();
        let mut fields: Vec<_> = self.input.splitn(count, ',').collect();
        if i >= fields.len() {
            return;
        }
        let mut value = if self.select_all {
            String::new()
        } else {
            fields[i].to_owned()
        };
        if let Some(c) = ch {
            value.push(c);
        } else {
            value.pop();
        }
        fields[i] = &value;
        self.input = fields.join(",");
        self.select_all = false;
    }

    pub fn backspace(&mut self) {
        if self.focus.is_some() {
            self.change_field(None);
        } else {
            self.input.pop();
        }
    }

    pub fn enter_char(&mut self, c: char) -> bool {
        if self.mode == PartMode::Unlink || !matches!(c, '0'..='9' | '-' | '.' | ',' | '+') {
            return false;
        }
        if self.focus.is_some() && c == ',' {
            self.focus_field(self.next_field());
        } else if self.input.len() >= 100 && !self.select_all {
            return false;
        } else if self.focus.is_some() {
            self.change_field(Some(c));
        } else {
            self.input.push(c);
        }
        true
    }
}

impl CadSession {
    fn part_input(
        &mut self,
        state: &mut EditorState,
        ids: Option<&mut dyn IdAllocator>,
        event: PartInput,
        now: u64,
    ) -> Result<()> {
        let b = self.board(state).ok_or(DraftError::BoardUnavailable)?;
        if matches!(event, PartInput::Open) {
            let was = self.part.open;
            self.set_tool(CadTool::Select);
            if !was {
                self.part.open = true;
                self.part.mode = match b.plate(state) {
                    Ok(None) => PartMode::Define,
                    Ok(Some(_)) => {
                        self.view.open = true;
                        PartMode::Size
                    }
                    Err(_) => PartMode::Unlink,
                };
            }
            return Ok(());
        }
        let panel = &mut self.part;
        let edit = match event {
            PartInput::Example if !matches!(panel.mode, PartMode::Size | PartMode::Unlink) => {
                panel.reset_fields();
                panel.input = panel.example().to_owned();
                return Ok(());
            }
            PartInput::Focus(i) | PartInput::Step(i, _) => {
                if panel.mode == PartMode::Size && panel.input.is_empty() {
                    if let Some(plate) = b.plate(state)? {
                        // Preserve full precision for dimensions the user did not edit.
                        let size = plate.size();
                        panel.input = format!("{},{},{}", size.x, size.y, plate.thickness);
                    }
                }
                panel.focus_field(i);
                if let PartInput::Step(_, by) = event {
                    let mut values: Vec<_> = panel.input.split(',').map(str::to_owned).collect();
                    let field = values.get_mut(i).ok_or(DraftError::Invalid)?;
                    let v = field.parse::<f64>().map_err(|_| DraftError::Invalid)? + f64::from(by);
                    if v <= 0. || !v.is_finite() {
                        return Err(Issue::Size.into());
                    }
                    *field = v.to_string();
                    panel.input = values.join(",");
                }
                return Ok(());
            }
            PartInput::Mode(mode) => {
                panel.reset_fields();
                panel.mode = mode;
                return Ok(());
            }
            PartInput::Clear => {
                panel.picks.clear();
                panel.selected = NodeId::NONE;
                panel.reset_fields();
                state.clear_selection();
                return Ok(());
            }
            PartInput::Pick(p) => {
                let tolerance = 8. / (b.units_per_mm() * state.viewport.zoom as f64);
                let id = Pick::nearest(b.objects(state), p, tolerance)
                    .ok_or(DraftError::Invalid)?
                    .object
                    .id;
                if panel.mode == PartMode::Define {
                    if let Some(i) = panel.picks.iter().position(|v| v == &id) {
                        if i == 0 {
                            panel.picks.clear()
                        } else {
                            panel.picks.remove(i);
                        }
                    } else {
                        panel.picks.push(id.clone());
                    }
                } else if !b.plate(state)?.is_some_and(|v| v.contains(&id)) {
                    return Err(Issue::Missing.into());
                }
                panel.selected = id.clone();
                state.set_single_selection(id);
                return Ok(());
            }
            PartInput::All if panel.mode == PartMode::Define => {
                let mut closed = b
                    .objects(state)
                    .into_iter()
                    .filter(|obj| {
                        !obj.locked
                            && matches!(
                                obj.shape,
                                Shape::Curve(Entity::Rectangle { .. } | Entity::Circle { .. })
                                    | Shape::Polyline { closed: true, .. }
                                    | Shape::Chain { closed: true, .. }
                            )
                    })
                    .collect::<Vec<_>>();
                // A containing outline has the largest bounding box. Honour
                // an explicit first pick and leave final validation to Apply.
                let outer = if let Some(first) = panel.picks.first() {
                    closed.iter().position(|o| o.id == *first)
                } else {
                    let area = |o: &Object| {
                        o.shape
                            .bounds()
                            .map_or(0., |(lo, hi)| (hi.x - lo.x) * (hi.y - lo.y))
                    };
                    closed
                        .iter()
                        .enumerate()
                        .max_by(|a, b| area(a.1).total_cmp(&area(b.1)))
                        .map(|(i, _)| i)
                }
                .ok_or(Issue::Open)?;
                let first = closed.remove(outer);
                panel.picks = std::iter::once(first.id)
                    .chain(closed.into_iter().map(|o| o.id))
                    .collect();
                return Ok(());
            }
            PartInput::Remove => PlateEdit::Remove(panel.selected.clone()),
            PartInput::Apply => panel.edit()?,
            _ => return Err(DraftError::Invalid),
        };
        b.edit_plate(state, ids, edit, now)?;
        if panel.mode == PartMode::Define || panel.mode == PartMode::Unlink {
            self.view.open = panel.mode == PartMode::Define;
        }
        panel.selected = NodeId::NONE;
        panel.reset_fields();
        panel.picks.clear();
        if matches!(
            panel.mode,
            PartMode::Define | PartMode::Unlink | PartMode::Grid | PartMode::Pattern
        ) {
            panel.mode = if b.plate(state)?.is_some() {
                PartMode::Size
            } else {
                PartMode::Define
            }
        }
        Ok(())
    }
}

impl EditorState {
    pub fn cad_inspecting_part(&self) -> bool {
        self.cad
            .as_ref()
            .is_some_and(|c| c.part.open || c.view.open)
    }

    pub fn cad_part_input(
        &mut self,
        ids: Option<&mut DocumentIdAllocator>,
        event: PartInput,
        now: u64,
    ) -> bool {
        let Some(mut cad) = self.cad.take() else {
            return false;
        };
        let result = cad.part_input(self, ids.map(|a| a as &mut dyn IdAllocator), event, now);
        cad.error = result.err();
        self.cad = Some(cad);
        result.is_ok()
    }
}
