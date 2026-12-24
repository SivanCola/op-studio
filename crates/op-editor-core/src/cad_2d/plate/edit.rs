use super::*;
use std::collections::HashSet;

fn center(shape: &Shape) -> Result<Point> {
    let (a, b) = shape.bounds().map_err(|_| Issue::Size)?;
    Ok(a + (b - a) * 0.5)
}
fn check_size(size: Point) -> Result<()> {
    if !size.is_finite() || size.min_element() <= 0. || size.max_element() > 1e7 {
        return Err(Issue::Size.into());
    }
    Ok(())
}
fn hole(center: Point, diameter: f64) -> Result<Shape> {
    check_size(Point::splat(diameter))?;
    Ok(Shape::Curve(Entity::Circle {
        center,
        radius: diameter / 2.,
    }))
}

impl Pin {
    fn nearest(fraction: f64) -> Self {
        if (fraction - 0.5).abs() < 1e-7 {
            Self::Proportional
        } else if fraction < 0.5 {
            Self::Low
        } else {
            Self::High
        }
    }

    fn place(self, p: f64, old: f64, new: f64) -> f64 {
        match self {
            Self::Low => p,
            Self::High => new - (old - p),
            Self::Proportional => p * new / old,
            Self::Span { fraction, margin } => margin + fraction * (new - 2. * margin),
        }
    }

    fn resize(&mut self, p: f64, old: f64, new: f64) -> Result<f64> {
        if let Self::Span { fraction, margin } = *self {
            if !(0.0..=1.).contains(&fraction)
                || margin < 0.
                || (new <= 2. * margin && fraction != 0.5)
            {
                return Err(Issue::Size.into());
            }
            // A manual move is authoritative. Detach the moved axis from its
            // old pattern so the next resize never snaps it back.
            if (self.place(p, old, old) - p).abs() > contour::EPS {
                *self = Self::nearest(p / old)
            }
        }
        Ok(self.place(p, old, new))
    }
}

fn anchored(shape: &Shape, low: Point, size: Point) -> Result<[Pin; 2]> {
    let rel = (center(shape)? - low) / size;
    Ok(rel.to_array().map(Pin::nearest))
}

fn fraction(i: usize, n: usize) -> f64 {
    if n == 1 {
        0.5
    } else {
        i as f64 / (n - 1) as f64
    }
}

impl Board {
    fn replace_member(&self, root: &mut PenNode, obj: &Object, shape: &Shape) -> Result<()> {
        if obj.shape == *shape {
            return Ok(());
        }
        if obj.locked {
            return Err(DraftError::ReadOnly);
        }
        let children = root.children_mut().ok_or(Issue::Missing)?;
        let (layer, i) = layers::owner(children, &obj.id).ok_or(Issue::Missing)?;
        let nodes = layers::editable(children, layer)?;
        nodes[i] = self.styled(&nodes[i], shape)?;
        Ok(())
    }

    fn size_part(
        &self,
        root: &mut PenNode,
        def: &mut Definition,
        part: &Plate,
        size: Point,
        thickness: f64,
    ) -> Result<()> {
        check_size(size)?;
        if !thickness.is_finite() || thickness <= 0. {
            return Err(Issue::Size.into());
        }
        def.thickness = thickness;
        if size == part.size() {
            return Ok(());
        }
        let old = part.size();
        let low = part.low;
        let next = match part.outer.shape {
            Shape::Curve(Entity::Circle { .. }) if (size.x - size.y).abs() < contour::EPS => {
                hole(low + size * 0.5, size.x)?
            }
            Shape::Curve(Entity::Circle { .. }) => return Err(Issue::Size.into()),
            _ => part
                .outer
                .shape
                .map(|p| low + (p - low) * size / old, false),
        };
        self.replace_member(root, &part.outer, &next)?;
        for (cut, link) in part.cuts.iter().zip(&mut def.cuts) {
            let pos = center(&cut.shape)? - low;
            let dest = Point::new(
                link.axes[0].resize(pos.x, old.x, size.x)?,
                link.axes[1].resize(pos.y, old.y, size.y)?,
            );
            let shift = dest - pos;
            if shift.abs().max_element() > contour::EPS {
                self.replace_member(root, cut, &cut.shape.map(|p| p + shift, false))?;
            }
        }
        Ok(())
    }

    pub(super) fn change_plate(
        &self,
        root: &mut PenNode,
        ids: &mut dyn IdAllocator,
        taken: &mut HashSet<NodeId>,
        edit: PlateEdit,
    ) -> Result<()> {
        if matches!(edit, PlateEdit::Unlink) {
            return Definition::write(root, None);
        }
        let prev = Definition::read(root)?;
        if let PlateEdit::Define {
            outer,
            cuts,
            thickness,
        } = edit
        {
            if prev.is_some() {
                return Err(Issue::Linked.into());
            }
            if cuts.len() > 256 || !thickness.is_finite() {
                return Err(Issue::Limit.into());
            }
            let mut def = Definition {
                version: 1,
                thickness,
                outer: outer.as_str().to_owned(),
                cuts: cuts
                    .into_iter()
                    .map(|id| Member {
                        id: id.as_str().to_owned(),
                        axes: [Pin::Low; 2],
                    })
                    .collect(),
            };
            let part = def.resolve(self, root)?;
            if part.outer.locked || part.cuts.iter().any(|o| o.locked) {
                return Err(DraftError::ReadOnly);
            }
            for (c, r) in part.cuts.iter().zip(&mut def.cuts) {
                r.axes = anchored(&c.shape, part.low, part.size())?;
            }
            return Definition::write(root, Some(&def));
        }
        let mut def = prev.ok_or(Issue::Missing)?;
        let part = def.resolve(self, root)?;
        let mut insert = |shape: Shape, pins: Option<[Pin; 2]>| -> Result<()> {
            let axes = pins.unwrap_or(anchored(&shape, part.low, part.size())?);
            let id = ids.allocate(taken).map_err(|_| DraftError::Rejected)?;
            let mut node = shape
                .node(id.as_str(), &self.plane)
                .map_err(|_| Issue::Size)?;
            super::super::Style::default().apply(&mut node, self.units_per_mm());
            // Earlier siblings are in front. A cut added to a shaded part
            // must stay visible above the filled outline.
            root.children_mut().ok_or(Issue::Missing)?.insert(0, node);
            def.cuts.push(Member {
                id: id.as_str().to_owned(),
                axes,
            });
            Ok(())
        };
        match edit {
            PlateEdit::Resize { size, thickness } => {
                self.size_part(root, &mut def, &part, size, thickness)?
            }
            PlateEdit::Hole { center, diameter } => insert(hole(center, diameter)?, None)?,
            PlateEdit::Window { center, size } => {
                check_size(size)?;
                insert(
                    Shape::Curve(Entity::Rectangle {
                        a: center - size * 0.5,
                        b: center + size * 0.5,
                    }),
                    None,
                )?;
            }
            PlateEdit::Grid {
                columns,
                rows,
                inset,
                diameter,
            } => {
                if columns == 0 || rows == 0 || columns.saturating_mul(rows) > 256 - part.cuts.len()
                {
                    return Err(Issue::Limit.into());
                }
                let span = part.size() - inset * 2.;
                if !inset.is_finite()
                    || inset.min_element() < 0.
                    || (columns > 1 && span.x <= 0.)
                    || (rows > 1 && span.y <= 0.)
                {
                    return Err(Issue::Size.into());
                }
                for row in 0..rows {
                    for col in 0..columns {
                        let ratio = Point::new(fraction(col, columns), fraction(row, rows));
                        let at = part.low + inset + span * ratio;
                        let axes = [0, 1].map(|i| Pin::Span {
                            margin: inset[i],
                            fraction: ratio[i],
                        });
                        insert(hole(at, diameter)?, Some(axes))?
                    }
                }
            }
            PlateEdit::ChangeGrid { inset, diameter } => {
                check_size(inset)?;
                let span = part.size() - inset * 2.;
                if span.min_element() <= 0. {
                    return Err(Issue::Size.into());
                }
                let mut changed = false;
                for (cut, r) in part.cuts.iter().zip(&mut def.cuts) {
                    if !matches!(cut.shape, Shape::Curve(Entity::Circle { .. })) {
                        continue;
                    }
                    let mut ratio = Point::ZERO;
                    for i in 0..2 {
                        ratio[i] = match r.axes[i] {
                            Pin::Low => 0.,
                            Pin::High => 1.,
                            Pin::Proportional => 0.5,
                            Pin::Span { fraction, .. } => fraction,
                        };
                        r.axes[i] = Pin::Span {
                            fraction: ratio[i],
                            margin: inset[i],
                        };
                    }
                    self.replace_member(
                        root,
                        cut,
                        &hole(part.low + inset + span * ratio, diameter)?,
                    )?;
                    changed = true;
                }
                if !changed {
                    return Err(Issue::Missing.into());
                }
            }
            PlateEdit::Remove(id) => {
                if id == part.outer.id {
                    return Err(Issue::Linked.into());
                }
                let i = part
                    .cuts
                    .iter()
                    .position(|o| o.id == id)
                    .ok_or(Issue::Missing)?;
                if part.cuts[i].locked {
                    return Err(DraftError::ReadOnly);
                }
                let nodes = root.children_mut().ok_or(Issue::Missing)?;
                let (layer, index) = layers::owner(nodes, &id).ok_or(Issue::Missing)?;
                layers::editable(nodes, layer)?.remove(index);
                def.cuts.remove(i);
            }
            PlateEdit::Define { .. } | PlateEdit::Unlink => unreachable!(),
        }
        Definition::write(root, Some(&def))
    }
}
