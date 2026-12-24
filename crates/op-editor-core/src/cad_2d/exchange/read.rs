//! Model-space, planar text DXF. Unknown records are counted rather than
//! accidentally interpreting their coordinates as a supported entity.
mod blocks;
mod text;
use super::{
    dxf::valid_name, Entity, Graphic, Label, Layer, LineType, NodeId, Plot, Point, Shape, Style,
};
use crate::cad_2d::Arc;
use blocks::{Block, Frame};
use std::{collections::BTreeMap, f64::consts::TAU};

type Result<T> = std::result::Result<T, String>;
type Fields<'a> = &'a [(i16, &'a str)];

fn get<'a>(tags: Fields<'a>, code: i16) -> Option<&'a str> {
    tags.iter().find(|(k, _)| *k == code).map(|(_, v)| *v)
}
fn number(raw: &str) -> Result<f64> {
    raw.trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| {
            format!(
                "invalid DXF number {:?}",
                raw.chars().take(64).collect::<String>()
            )
        })
}
fn val(tags: Fields<'_>, code: i16) -> Result<f64> {
    number(get(tags, code).ok_or_else(|| format!("missing DXF group {code}"))?)
}
fn opt(tags: Fields<'_>, code: i16, default: f64) -> Result<f64> {
    get(tags, code).map(number).unwrap_or(Ok(default))
}
fn integer(tags: Fields<'_>, code: i16, default: i32) -> Result<i32> {
    get(tags, code).map_or(Ok(default), |v| {
        v.trim()
            .parse()
            .map_err(|_| format!("invalid DXF integer for group {code}"))
    })
}
fn point(tags: Fields<'_>, code: i16, scale: f64) -> Result<Point> {
    Ok(Point::new(val(tags, code)?, val(tags, code + 10)?) * scale)
}

fn style(tags: Fields<'_>, mut s: Style) -> Result<Style> {
    let rgb = integer(tags, 420, -1)?;
    let palette = [
        "", "#FF0000", "#FFFF00", "#00FF00", "#00FFFF", "#0000FF", "#FF00FF", "#172F49", "#808080",
        "#BFBFBF",
    ];
    if (0..=0xffffff).contains(&rgb) {
        s.color = format!("#{rgb:06X}")
    } else if let Some(color) = palette
        .get(integer(tags, 62, 256)?.unsigned_abs() as usize)
        .filter(|s| !s.is_empty())
    {
        s.color = (*color).into()
    }
    let width = integer(tags, 370, -1)?;
    if (1..=211).contains(&width) {
        s.width = width as f64 / 100.
    }
    if let Some(name) = get(tags, 6) {
        let name = name.to_ascii_uppercase();
        if name.starts_with("CENTER") {
            s.line_type = LineType::Center
        } else if name.starts_with("DASH") || name.starts_with("HIDDEN") {
            s.line_type = LineType::Dashed
        } else if name.starts_with("DOT") {
            s.line_type = LineType::Dotted
        } else if name == "CONTINUOUS" {
            s.line_type = LineType::Continuous
        }
    }
    Ok(s)
}

fn polyline(mut vertices: Vec<(Point, f64)>, closed: bool) -> Result<Vec<Shape>> {
    if closed && vertices.len() > 1 && vertices.first().map(|p| p.0) == vertices.last().map(|p| p.0)
    {
        vertices.pop();
    }
    if vertices.len() < 2 {
        return Err("not enough polyline vertices".into());
    }
    if vertices.iter().all(|v| v.1 == 0.) {
        return Ok(vec![Shape::Polyline {
            points: vertices.into_iter().map(|v| v.0).collect(),
            closed,
        }]);
    }
    let mut shapes = vec![];
    for i in 0..vertices.len() - usize::from(!closed) {
        let (start, bulge) = vertices[i];
        let end = vertices[(i + 1) % vertices.len()].0;
        let entity = if bulge.abs() < 1e-12 {
            Entity::Line { start, end }
        } else {
            let v = end - start;
            let center = start + 0.5 * v + v.perp() * ((1. - bulge * bulge) / (4. * bulge));
            Entity::Arc(Arc {
                center,
                radius: center.distance(start),
                start: (start - center).to_angle(),
                sweep: 4. * bulge.atan(),
            })
        };
        shapes.push(entity);
    }
    Ok(vec![if shapes.len() == 1 {
        Shape::Curve(shapes[0])
    } else {
        Shape::Chain {
            edges: shapes,
            closed,
        }
    }])
}

fn until_zero(tags: Fields<'_>, start: usize) -> usize {
    start
        + tags[start..]
            .iter()
            .position(|t| t.0 == 0)
            .unwrap_or(tags.len() - start)
}

fn length_factor(unit: i32, plot: &mut Plot) -> Result<f64> {
    Ok(match unit {
        0 => {
            plot.warnings
                .push("No drawing units. Assumed millimeters".into());
            1.
        }
        1 => 25.4,
        2 => 304.8,
        3 => 1_609_344.,
        4 => 1.,
        5 => 10.,
        6 => 1000.,
        7 => 1_000_000.,
        8 => 0.0000254,
        9 => 0.0254,
        10 => 914.4,
        11 => 1e-7,
        12 => 1e-6,
        13 => 0.001,
        14 => 100.,
        15 => 10000.,
        16 => 100000.,
        _ => return Err(format!("unsupported DXF units {unit}")),
    })
}

fn planar(tags: Fields<'_>) -> Result<bool> {
    for &(code, s) in tags {
        let z = match code {
            30..=36 | 38 | 210 | 220 => 0.,
            230 => 1.,
            _ => continue,
        };
        if number(s)?.abs() != z {
            return Ok(false);
        }
    }
    Ok(true)
}

impl Plot {
    pub const DXF_LIMIT: usize = 32 * 1024 * 1024;
    pub fn read_dxf(text: &str) -> Result<Self> {
        if text.len() > Self::DXF_LIMIT || text.contains('\0') {
            return Err("expected text DXF up to 32 MiB".into());
        }
        let mut lines = text.trim_start_matches('\u{feff}').trim_end().lines();
        let mut tags = vec![];
        while let Some(group) = lines.next() {
            if tags.len() >= 1_500_000 {
                return Err("too many DXF groups".into());
            }
            let code = group
                .trim()
                .parse::<i16>()
                .map_err(|_| format!("expected DXF group code at line {}", tags.len() * 2 + 1))?;
            let value = lines.next().ok_or("unpaired DXF group code")?;
            if value.len() > 16384 {
                return Err("oversized DXF value".into());
            }
            if code != 999 {
                tags.push((
                    code,
                    if matches!(code, 1 | 3) {
                        value
                    } else {
                        value.trim()
                    },
                ))
            }
        }
        if tags.last() != Some(&(0, "EOF")) {
            return Err("incomplete DXF".into());
        }
        let mut plot = Plot::default();
        let mut unit = 0;
        let mut stray_ends = 0;
        let mut names = BTreeMap::new();
        let mut entities = None;
        let mut blocks = None;
        let mut section = "";
        let mut i = 0;
        while i < tags.len() {
            let (code, kind) = tags[i];
            i += 1;
            if code == 9 && kind == "$INSUNITS" && section == "HEADER" {
                unit = tags
                    .get(i)
                    .filter(|t| t.0 == 70)
                    .ok_or("missing DXF units")?
                    .1
                    .parse()
                    .map_err(|_| "invalid DXF units")?;
            }
            if code != 0 {
                continue;
            }
            match kind {
                "SECTION" => {
                    if !section.is_empty() {
                        return Err("nested DXF section".into());
                    }
                    section = tags
                        .get(i)
                        .filter(|t| t.0 == 2)
                        .ok_or("missing DXF section name")?
                        .1;
                    if section == "ENTITIES" {
                        if entities.replace((i + 1, 0)).is_some() {
                            return Err("duplicate ENTITIES section".into());
                        }
                    } else if section == "BLOCKS" && blocks.replace((i + 1, 0)).is_some() {
                        return Err("duplicate BLOCKS section".into());
                    }
                }
                "EOF" if i != tags.len() => return Err("premature DXF end of file".into()),
                "ENDSEC" => {
                    if section.is_empty() {
                        stray_ends += 1;
                    }
                    if let Some((_, end)) = entities.as_mut().filter(|_| section == "ENTITIES") {
                        *end = i - 1
                    }
                    if let Some((_, end)) = blocks.as_mut().filter(|_| section == "BLOCKS") {
                        *end = i - 1;
                    }
                    section = "";
                }
                "LAYER" if section == "TABLES" => {
                    let t = &tags[i..until_zero(&tags, i)];
                    let name = get(t, 2).ok_or("missing DXF layer name")?;
                    if !valid_name(name) {
                        return Err("invalid DXF layer name".into());
                    }
                    let flags = integer(t, 70, 0)?;
                    let layer = Layer {
                        id: NodeId::NONE,
                        name: name.into(),
                        locked: flags & 4 != 0,
                        visible: flags & 1 == 0 && integer(t, 62, 7)? >= 0,
                        style: style(t, Style::default())?,
                    };
                    if names.insert(name.to_ascii_uppercase(), name).is_some() {
                        return Err("duplicate DXF layer".into());
                    }
                    plot.layers.insert(name.into(), layer);
                }
                _ => {}
            }
        }
        if stray_ends > 0 {
            plot.warnings
                .push(format!("{stray_ends} × Ignored unmatched ENDSEC"));
        }
        let scale = length_factor(unit, &mut plot)?;
        plot.source_unit_mm = (unit != 0).then_some(scale);
        let (start, end) = entities
            .filter(|(a, b)| a < b)
            .ok_or("missing or empty ENTITIES section")?;
        if !section.is_empty() {
            return Err("incomplete DXF section".into());
        }
        let defs = if let Some((a, b)) = blocks {
            blocks::index(tags.get(a..b).ok_or("invalid BLOCKS range")?)?
        } else {
            BTreeMap::new()
        };
        let mut decoder = Reader {
            plot: &mut plot,
            blocks: defs,
            names,
            scale,
            remaining: 1_500_000,
            bytes: Self::DXF_LIMIT,
            stack: vec![],
            notes: BTreeMap::new(),
        };
        decoder.entities(&tags[start..end], &Frame::default())?;
        for (reason, n) in decoder.notes {
            plot.warnings.push(format!("{n} × {reason}"));
        }
        if let Err(e) = plot.bounds() {
            return Err(if plot.warnings.is_empty() {
                e
            } else {
                format!("{e}. {}", plot.warnings.join(", "))
            });
        }
        Ok(plot)
    }
}

// A small file can expand to a large drawing. Charge every visit, including
// repeated vertices, empty array entries and long strings inside blocks.
struct Reader<'a> {
    plot: &'a mut Plot,
    blocks: BTreeMap<String, Block<'a>>,
    scale: f64,
    remaining: usize,
    bytes: usize,
    stack: Vec<String>,
    names: BTreeMap<String, &'a str>,
    notes: BTreeMap<String, usize>,
}

impl<'a> Reader<'a> {
    fn charge(&mut self, n: usize) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(n)
            .ok_or("DXF expansion limit exceeded")?;
        Ok(())
    }
    fn note(&mut self, reason: &str) {
        if reason.starts_with("Skipped ") {
            self.plot.skipped += 1;
        }
        let key = if self.notes.len() < 128 || self.notes.contains_key(reason) {
            reason
        } else {
            "Other unsupported records"
        };
        *self.notes.entry(key.to_owned()).or_default() += 1;
    }

    fn frame(&mut self, kind: &str, t: Fields<'a>, parent: &Frame<'a>) -> Result<Frame<'a>> {
        let mut name = get(t, 8).unwrap_or("0");
        if name == "0" {
            name = parent.layer;
        }
        if !valid_name(name) {
            return Err("invalid DXF layer".into());
        }
        // DXF layer references are case insensitive. Reuse the declared
        // spelling so a different case cannot bypass visibility or a lock.
        name = *self.names.entry(name.to_ascii_uppercase()).or_insert(name);
        if get(t, 420).is_none() && matches!(integer(t, 62, 256)?.unsigned_abs(), 10..=255) {
            self.note("Indexed color approximated");
        }
        let layer = self
            .plot
            .layers
            .entry(name.into())
            .or_insert_with(|| Layer {
                id: NodeId::NONE,
                name: name.into(),
                style: Style::default(),
                visible: true,
                locked: false,
            });
        let mut pen = style(t, layer.style.clone())?;
        if get(t, 420).is_none() && integer(t, 62, 256)? == 0 {
            pen.color.clone_from(&parent.style.color);
        }
        if integer(t, 370, -1)? == -2 {
            pen.width = parent.style.width;
        }
        if get(t, 6).is_some_and(|v| v.eq_ignore_ascii_case("BYBLOCK")) {
            pen.line_type = parent.style.line_type;
        }
        let mut matrix = parent.matrix;
        if opt(t, 230, 1.)? < 0.
            && matches!(
                kind,
                "INSERT"
                    | "LWPOLYLINE"
                    | "POLYLINE"
                    | "CIRCLE"
                    | "ARC"
                    | "TEXT"
                    | "ATTRIB"
                    | "ATTDEF"
                    | "SOLID"
            )
        {
            matrix *= glam::DAffine2::from_scale(Point::new(-1., 1.));
        }
        Ok(Frame {
            matrix,
            layer: name,
            style: pen,
            locked: parent.locked || (kind == "INSERT" && layer.locked),
            invisible: parent.invisible
                || (kind == "INSERT" && !layer.visible)
                || integer(t, 60, 0)? != 0,
            annotation: parent.annotation,
        })
    }

    fn group_end(&mut self, tags: Fields<'a>, mut i: usize, kind: &str) -> Result<(usize, usize)> {
        while tags.get(i) == Some(&(0, kind)) {
            let next = until_zero(tags, i + 1);
            self.charge(next - i)?;
            i = next;
        }
        if tags.get(i) != Some(&(0, "SEQEND")) {
            return Err(format!("unterminated {kind} sequence"));
        }
        Ok((i, until_zero(tags, i + 1)))
    }

    fn entities(&mut self, tags: Fields<'a>, parent: &Frame<'a>) -> Result<()> {
        let mut i = 0;
        let scale = self.scale;
        while i < tags.len() {
            let (0, kind) = tags[i] else {
                return Err("expected a DXF entity".into());
            };
            let end = until_zero(tags, i + 1);
            self.charge(end - i + 6)?;
            let t = &tags[i + 1..end];
            i = end;
            let mut nested = &tags[0..0];
            if kind == "POLYLINE"
                || kind == "INSERT"
                    && (integer(t, 66, 0)? != 0 || tags.get(i) == Some(&(0, "ATTRIB")))
            {
                let (stop, next) = self.group_end(
                    tags,
                    i,
                    if kind == "POLYLINE" {
                        "VERTEX"
                    } else {
                        "ATTRIB"
                    },
                )?;
                nested = &tags[i..stop];
                i = next;
            }
            if kind.len() > 64 || !kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                self.note("Skipped unrecognized entity");
                continue;
            }
            if integer(t, 67, 0)? != 0 {
                self.note(&format!("Skipped {kind} (paper space)"));
                continue;
            }
            if !matches!(
                kind,
                "LINE"
                    | "CIRCLE"
                    | "ARC"
                    | "LWPOLYLINE"
                    | "POLYLINE"
                    | "TEXT"
                    | "MTEXT"
                    | "INSERT"
                    | "ATTRIB"
                    | "ATTDEF"
                    | "DIMENSION"
                    | "SOLID"
                    | "TRACE"
                    | "3DFACE"
            ) {
                if !parent.annotation || kind != "POINT" {
                    self.note(&format!("Skipped {kind}"));
                }
                continue;
            }
            if !planar(t)? {
                self.note(&format!("Skipped {kind} (non-planar)"));
                continue;
            }
            if kind == "ATTDEF" && integer(t, 70, 0)? & 2 == 0 {
                if self.stack.is_empty() {
                    self.note("Skipped standalone ATTDEF template")
                }
                continue;
            }
            if matches!(kind, "ATTDEF" | "ATTRIB") && integer(t, 70, 0)? & 1 != 0 {
                self.note("Skipped invisible attribute");
                continue;
            }
            let frame = self.frame(kind, t, parent)?;
            let name = frame.layer;
            if frame.invisible || self.plot.layers.get(name).is_some_and(|l| !l.visible) {
                self.note("Hidden content excluded from visible exports");
            }
            if opt(t, 39, 0.)? != 0. {
                self.note("Thickness projected onto XY");
            }
            if matches!(kind, "LWPOLYLINE" | "POLYLINE")
                && t.iter()
                    .any(|&(code, v)| matches!(code, 40 | 41 | 43) && number(v) != Ok(0.))
            {
                self.note("Polyline width reduced to stroke");
            }
            self.bytes = self
                .bytes
                .checked_sub(name.len())
                .ok_or("expanded DXF too large")?;
            let mut solid = false;
            let shapes = match kind {
                "INSERT" => {
                    self.insert(t, nested, &frame)?;
                    continue;
                }
                "DIMENSION" => {
                    if !self.dimension(t, &frame)? {
                        self.picture(t, &frame)?;
                    }
                    continue;
                }
                "TEXT" | "MTEXT" | "ATTRIB" | "ATTDEF" => {
                    self.text(t, kind, &frame)?;
                    continue;
                }
                "SOLID" | "TRACE" | "3DFACE" => {
                    solid = kind != "3DFACE";
                    self.note("Face converted to closed outline");
                    let mut p = vec![
                        point(t, 10, scale)?,
                        point(t, 11, scale)?,
                        point(t, 12, scale)?,
                    ];
                    if get(t, 13).is_some() {
                        let q = point(t, 13, scale)?;
                        if q != p[2] {
                            p.insert(if solid { 2 } else { 3 }, q);
                        }
                    }
                    p.dedup();
                    if p.len() < 3 {
                        self.note("Skipped degenerate face");
                        continue;
                    }
                    vec![Shape::Polyline {
                        points: p,
                        closed: true,
                    }]
                }
                "POLYLINE" => {
                    let mut vertices = vec![];
                    let flags = integer(t, 70, 0)?;
                    let mut supported = flags & 0b01111110 == 0;
                    let mut pos = 0;
                    while pos < nested.len() {
                        let next = until_zero(nested, pos + 1);
                        let v = &nested[pos + 1..next];
                        supported &= planar(v)? && integer(v, 70, 0)? & 224 == 0;
                        if supported {
                            vertices.push((point(v, 10, scale)?, opt(v, 42, 0.)?));
                        }
                        pos = next;
                    }
                    if !supported {
                        self.note("Skipped POLYLINE (3D or fitted)");
                        continue;
                    }
                    polyline(vertices, flags & 1 != 0)?
                }
                "LINE" => vec![Shape::Curve(Entity::Line {
                    start: point(t, 10, scale)?,
                    end: point(t, 11, scale)?,
                })],
                "CIRCLE" | "ARC" => {
                    let center = point(t, 10, scale)?;
                    let radius = val(t, 40)? * scale;
                    let entity = if kind == "CIRCLE" {
                        Entity::Circle { center, radius }
                    } else {
                        let start = val(t, 50)?.to_radians();
                        let sweep = (val(t, 51)?.to_radians() - start).rem_euclid(TAU);
                        Entity::Arc(Arc {
                            center,
                            radius,
                            start: start.rem_euclid(TAU),
                            sweep,
                        })
                    };
                    vec![Shape::Curve(entity)]
                }
                "LWPOLYLINE" => {
                    let mut vertices = vec![];
                    let mut fields = t;
                    while let Some(start) = fields.iter().position(|tag| tag.0 == 10) {
                        let rest = &fields[start..];
                        let len = 1 + rest[1..]
                            .iter()
                            .position(|tag| tag.0 == 10)
                            .unwrap_or(rest.len() - 1);
                        vertices
                            .push((point(&rest[..len], 10, scale)?, opt(&rest[..len], 42, 0.)?));
                        fields = &rest[len..];
                    }
                    if integer(t, 90, -1)? != vertices.len() as i32 {
                        return Err("polyline vertex count mismatch".into());
                    }
                    polyline(vertices, integer(t, 70, 0)? & 1 != 0)?
                }
                _ => unreachable!(),
            };
            for shape in shapes {
                let Some(shape) = frame.geometry(shape) else {
                    self.note(&format!("Skipped {kind} (nonuniform curve scale)"));
                    continue;
                };
                shape.bounds()?;
                self.plot.graphics.push(Graphic {
                    layer: name.into(),
                    shape,
                    style: frame.style.clone(),
                    fill: solid.then(|| frame.style.color.clone()),
                    hidden: frame.invisible,
                    locked: frame.locked,
                });
            }
        }
        Ok(())
    }
}
