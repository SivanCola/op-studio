use super::modify::{self, Edit, Pick};
use super::transaction::Change;
use super::{Board, CadSession, DraftError, Entity, Point, Shape};

use crate::{EditorState, IdAllocator};

type Result<T> = std::result::Result<T, DraftError>;
const INVALID: DraftError = DraftError::Invalid;

enum Step {
    Pick(Pick),
    Base(Point),
    Apply(Vec<Change>),
}

fn replace(p: &Pick, shape: Shape, copy: bool) -> Change {
    Change {
        source: p.object.id.clone(),
        shape,
        copy,
    }
}

fn corner_changes(a: &Pick, b: &Pick, size: f64, round: bool) -> Result<Vec<Change>> {
    if [a, b]
        .iter()
        .any(|p| matches!(p.object.shape, Shape::Chain { .. }))
    {
        return Err(INVALID);
    }
    let corner = modify::corner(a, b, size, round)?;
    let mut changes = vec![];
    let mut add = |pick: &Pick, other: Option<&Pick>, e: Entity| -> Result<()> {
        let mut edges = pick.object.shape.edges();
        edges[pick.edge] = e;
        if let Some(other) = other {
            let n = edges.len();
            let adjacent = pick.edge.abs_diff(other.edge) == 1
                || (pick.edge.abs_diff(other.edge) + 1 == n
                    && matches!(
                        pick.object.shape,
                        Shape::Curve(Entity::Rectangle { .. })
                            | Shape::Polyline { closed: true, .. }
                    ));
            if !adjacent {
                return Err(INVALID);
            }
            edges[other.edge] = corner.b;
        }
        for (i, edge) in edges.into_iter().enumerate() {
            changes.push(replace(pick, Shape::Curve(edge), i != 0))
        }
        Ok(())
    };
    if a.object.id == b.object.id {
        add(a, Some(b), corner.a)?
    } else {
        add(a, None, corner.a)?;
        add(b, None, corner.b)?;
    }
    if let Some(e) = corner.join {
        changes.push(replace(a, Shape::Curve(e), true))
    }
    Ok(changes)
}

impl CadSession {
    pub fn edit_count(&self) -> usize {
        self.picks.len()
    }

    pub fn edit_curves(
        &self,
        state: &EditorState,
        board: &Board,
        doc: Option<Point>,
        kind: Edit,
    ) -> Vec<Entity> {
        let mut curves = vec![];
        match self.edit_step(state, board, doc, kind) {
            Ok(Step::Apply(changes)) => {
                for change in changes {
                    curves.extend(change.shape.edges())
                }
            }
            other => {
                for pick in &self.picks {
                    curves.push(pick.object.shape.edges()[pick.edge])
                }
                if let Ok(Step::Pick(pick)) = other {
                    curves.push(pick.object.shape.edges()[pick.edge])
                }
            }
        }
        curves
    }

    fn edit_step(
        &self,
        state: &EditorState,
        board: &Board,
        doc: Option<Point>,
        kind: Edit,
    ) -> Result<Step> {
        let select = || -> Result<Pick> {
            let tol = 8. / (state.viewport.zoom as f64 * board.units_per_mm());
            let p = if self.input.is_empty() {
                board.to_mm(doc.ok_or(INVALID)?)
            } else {
                super::input::point(&self.input, None).map_err(|_| INVALID)?
            };
            let hit = Pick::nearest(board.objects(state), p, tol).ok_or(INVALID)?;
            Ok(hit)
        };
        let Some(first) = self.picks.first() else {
            let pick = select()?;
            if pick.object.locked && !matches!(kind, Edit::Trim | Edit::Extend) {
                return Err(DraftError::ReadOnly);
            }
            return Ok(Step::Pick(pick));
        };
        let objects = board.objects(state);
        for p in &self.picks {
            let current = objects.iter().find(|o| o.id == p.object.id);
            if current.is_none_or(|o| o.shape != p.object.shape || o.locked != p.object.locked) {
                return Err(DraftError::Rejected);
            }
        }
        let value = || {
            self.input
                .parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or(INVALID)
        };
        let changes = match kind {
            Edit::Trim | Edit::Extend => {
                let target = select()?;
                if target.object.locked {
                    return Err(DraftError::ReadOnly);
                }
                let pieces = if kind == Edit::Trim {
                    modify::trim(first, &target)?
                } else {
                    vec![modify::extend(first, &target)?]
                };
                pieces
                    .into_iter()
                    .enumerate()
                    .map(|(i, shape)| replace(&target, shape, i != 0))
                    .collect()
            }
            Edit::Fillet | Edit::Chamfer => {
                let Some(second) = self.picks.get(1) else {
                    let second = select()?;
                    if second.object.locked {
                        return Err(DraftError::ReadOnly);
                    }
                    corner_changes(first, &second, 0., kind == Edit::Fillet)?;
                    return Ok(Step::Pick(second));
                };
                corner_changes(first, second, value()?, kind == Edit::Fillet)?
            }
            Edit::Offset => {
                let side = doc.map(|p| board.to_mm(p));
                let shape = modify::offset(first, value()?, side)?;
                vec![replace(first, shape, true)]
            }
            Edit::Move | Edit::Copy | Edit::Rotate | Edit::Mirror => {
                let point = || self.preview(state, board, doc).map(|p| p.point);
                let Some(base) = self.anchor else {
                    return Ok(Step::Base(point()?));
                };
                let (end, angle) = if kind == Edit::Rotate {
                    (
                        base,
                        if self.input.is_empty() {
                            (point()? - base).to_angle().to_degrees()
                        } else {
                            value()?
                        },
                    )
                } else {
                    (point()?, 0.)
                };
                let result = modify::transformed(&first.object.shape, kind, base, end, angle)?;
                vec![replace(first, result, kind == Edit::Copy)]
            }
        };
        Ok(Step::Apply(changes))
    }

    pub(super) fn edit_confirm(
        &mut self,
        state: &mut EditorState,
        board: &Board,
        ids: Option<&mut dyn IdAllocator>,
        doc: Option<Point>,
        now: u64,
        kind: Edit,
    ) -> Result<()> {
        match self.edit_step(state, board, doc, kind)? {
            Step::Pick(pick) => {
                self.picks.push(pick);
            }
            Step::Base(p) => self.anchor = Some(p),
            Step::Apply(changes) => {
                board.apply_changes(state, ids, changes, now)?;
                self.cancel();
            }
        }
        self.input.clear();
        Ok(())
    }
}
