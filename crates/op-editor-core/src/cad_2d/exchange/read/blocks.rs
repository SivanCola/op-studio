//! Expand reference geometry in its own coordinate system. Never reinterpret
//! a block definition as a top-level entity or follow external references.
use super::*;
use glam::{DAffine2, DMat2};

#[derive(Clone, Copy)]
pub(super) struct Block<'a> {
    header: Fields<'a>,
    body: Fields<'a>,
}

pub(super) fn index(tags: Fields<'_>) -> Result<BTreeMap<String, Block<'_>>> {
    let mut index = BTreeMap::new();
    let mut i = 0;
    while i < tags.len() {
        if tags[i] != (0, "BLOCK") {
            return Err("invalid BLOCKS section".into());
        }
        let start = until_zero(tags, i + 1);
        let header = &tags[i + 1..start];
        let name = get(header, 2)
            .or_else(|| get(header, 3))
            .ok_or("unnamed DXF block")?;
        if name.is_empty() || name.len() > 255 {
            return Err("invalid DXF block name".into());
        }
        i = start;
        while i < tags.len() && tags[i] != (0, "ENDBLK") {
            if tags[i] == (0, "BLOCK") {
                return Err("nested BLOCK definition".into());
            }
            i = until_zero(tags, i + 1);
        }
        if i == tags.len() {
            return Err("unterminated BLOCK".into());
        }
        let block = Block {
            header,
            body: &tags[start..i],
        };
        if index.insert(name.to_ascii_uppercase(), block).is_some() {
            return Err("duplicate DXF block name".into());
        }
        i = until_zero(tags, i + 1);
    }
    Ok(index)
}

#[derive(Clone)]
pub(super) struct Frame<'a> {
    pub matrix: DAffine2,
    pub layer: &'a str,
    pub style: Style,
    pub invisible: bool,
    pub locked: bool,
    pub annotation: bool,
}
impl Default for Frame<'_> {
    fn default() -> Self {
        Self {
            matrix: DAffine2::IDENTITY,
            layer: "0",
            style: Style::default(),
            invisible: false,
            locked: false,
            annotation: false,
        }
    }
}

impl Frame<'_> {
    pub fn point(&self, local: Point) -> Point {
        self.matrix.transform_point2(local)
    }
    pub fn direction(&self, v: Point) -> Point {
        self.matrix.transform_vector2(v)
    }
    pub fn reflected(&self) -> bool {
        self.matrix.matrix2.determinant() < 0.
    }
    pub fn uniform(&self) -> bool {
        let x = self.direction(Point::X);
        let y = self.direction(Point::Y);
        let tol = 1e-10 * x.length_squared();
        x.dot(y).abs() <= tol && (x.length_squared() - y.length_squared()).abs() <= tol
    }
    pub fn geometry(&self, s: Shape) -> Option<Shape> {
        if self.matrix == DAffine2::IDENTITY {
            return Some(s);
        }
        if !self.uniform()
            && matches!(
                s,
                Shape::Chain { .. } | Shape::Curve(Entity::Arc(_) | Entity::Circle { .. })
            )
        {
            return None;
        }
        Some(s.mapped(
            &|p| self.point(p),
            self.reflected(),
            self.direction(Point::X).length(),
        ))
    }
}

impl<'a> Reader<'a> {
    pub(super) fn insert(
        &mut self,
        fields: Fields<'a>,
        attrs: Fields<'a>,
        parent: &Frame<'a>,
    ) -> Result<()> {
        let name = get(fields, 2).ok_or("missing INSERT name")?;
        if name.len() > 255 {
            return Err("invalid INSERT name".into());
        }
        let key = name.to_ascii_uppercase();
        let Some(block) = self.blocks.get(&key).copied() else {
            self.note("Skipped INSERT (missing block)");
            return Ok(());
        };
        self.charge(block.header.len())?;
        if integer(block.header, 70, 0)? & 12 != 0 {
            self.note("Skipped INSERT (external reference)");
            return Ok(());
        }
        if !planar(block.header)? {
            self.note("Skipped INSERT (non-planar block)");
            return Ok(());
        }
        self.enter(key)?;
        let base = Point::new(opt(block.header, 10, 0.)?, opt(block.header, 20, 0.)?) * self.scale;
        let insertion = point(fields, 10, self.scale)?;
        let factors = Point::new(opt(fields, 41, 1.)?, opt(fields, 42, 1.)?);
        if factors.min_element().is_nan() || factors.x == 0. || factors.y == 0. {
            return Err("singular INSERT scale".into());
        }
        let rotation = DMat2::from_angle(opt(fields, 50, 0.)?.to_radians());
        let matrix = rotation * DMat2::from_diagonal(factors);
        let (cols, rows) = (integer(fields, 70, 1)?, integer(fields, 71, 1)?);
        if cols < 1 || rows < 1 || i64::from(cols) * i64::from(rows) > self.remaining as i64 {
            return Err("invalid or oversized INSERT array".into());
        }
        let pitch = Point::new(opt(fields, 44, 0.)?, opt(fields, 45, 0.)?) * self.scale;
        if get(fields, 360).is_some() {
            self.note("INSERT extension data ignored");
        }
        self.note("Expanded INSERT into editable objects");
        for row in 0..rows {
            for col in 0..cols {
                self.charge(1)?;
                // Spacing rotates with the grid and is independent of scale.
                let delta = rotation * (pitch * Point::new(col.into(), row.into()));
                let mut child = parent.clone();
                child.matrix *=
                    DAffine2::from_mat2_translation(matrix, insertion + delta - matrix * base);
                if !child.matrix.is_finite() || child.matrix.matrix2.determinant() == 0. {
                    return Err("invalid nested INSERT transform".into());
                }
                self.entities(block.body, &child)?;
                // Attribute positions are already in the parent coordinate system.
                if !attrs.is_empty() {
                    let mut attr_frame = parent.clone();
                    attr_frame.matrix *= DAffine2::from_translation(delta);
                    self.entities(attrs, &attr_frame)?;
                }
            }
        }
        self.stack.pop();
        Ok(())
    }

    pub(super) fn picture(&mut self, fields: Fields<'a>, frame: &Frame<'a>) -> Result<()> {
        let key = get(fields, 2)
            .filter(|s| s.len() <= 255)
            .unwrap_or_default()
            .to_ascii_uppercase();
        let Some(block) = self.blocks.get(&key).copied() else {
            self.note("Skipped DIMENSION (no graphic representation)");
            return Ok(());
        };
        self.charge(block.header.len())?;
        if integer(block.header, 70, 0)? & 12 != 0
            || !planar(block.header)?
            || block.body.is_empty()
        {
            self.note("Skipped DIMENSION (invalid display block)");
            return Ok(());
        }
        self.enter(key)?;
        let mut picture = frame.clone();
        picture.annotation = true;
        if get(fields, 12).is_some() {
            picture.matrix *= DAffine2::from_translation(point(fields, 12, self.scale)?);
        }
        self.note("DIMENSION imported as static graphics");
        self.entities(block.body, &picture)?;
        self.stack.pop();
        Ok(())
    }

    fn enter(&mut self, key: String) -> Result<()> {
        if self.stack.len() >= 24 || self.stack.contains(&key) {
            return Err("recursive or excessively nested DXF block".into());
        }
        self.stack.push(key);
        Ok(())
    }
}

// Map the world-space definition points of a linear or aligned measurement.
// Other kinds use the file's anonymous display block, if supplied.
impl Reader<'_> {
    pub(super) fn dimension(&mut self, fields: Fields<'_>, frame: &Frame<'_>) -> Result<bool> {
        let kind = integer(fields, 70, -1)? & 15;
        if !matches!(kind, 0 | 1)
            || !frame.uniform()
            || get(fields, 13).is_none()
            || get(fields, 14).is_none()
        {
            return Ok(false);
        }
        let angle = if kind == 0 {
            let dir = Point::from_angle(opt(fields, 50, 0.)?.to_radians());
            Some(frame.direction(dir).to_angle())
        } else {
            None
        };
        let template = get(fields, 1).filter(|s| !s.is_empty() && *s != "<>");
        if let Some(raw) = template {
            self.bytes = self
                .bytes
                .checked_sub(raw.len())
                .ok_or("expanded dimension text too large")?;
            self.note("DIMENSION has a text override");
        }
        let spec = super::super::Linear {
            a: frame.point(point(fields, 13, self.scale)?),
            b: frame.point(point(fields, 14, self.scale)?),
            placement: frame.point(point(fields, 10, self.scale)?),
            angle,
            template: template.map(|s| text::plain(s, true).0),
        };
        let Some(mut drawing) = spec.draw() else {
            return Ok(false);
        };
        if !drawing.value.is_finite() || drawing.value < 1e-9 {
            return Ok(false);
        }
        self.charge(drawing.lines.len() * 10)?;
        drawing.spec = Some(spec);
        drawing.layer = frame.layer.into();
        self.plot.annotation(drawing, frame.invisible, frame.locked);
        self.note("DIMENSION restyled in mm");
        Ok(true)
    }
}
