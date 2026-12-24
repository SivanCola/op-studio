//! Engineering plots use physical points, independent of canvas zoom.
//! Vector geometry is rebased near the sheet before conversion to f32.
use super::{Entity, Label, Plot, Point, Shape};
use pdf_writer::{Content, Finish, Name, Pdf, Rect, Ref, Str};
use ttf_parser::{Face, OutlineBuilder};

const PT: f64 = 72. / 25.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Page {
    pub paper_mm: [f64; 2],
    pub margin_mm: f64,
    pub scale: f64,
    /// Explicit windows intentionally crop, in contrast to full drawing plots.
    pub window: Option<[Point; 2]>,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            paper_mm: [297., 210.],
            margin_mm: 10.,
            scale: 1.,
            window: None,
        }
    }
}

struct Projection {
    origin: Point,
    center: Point,
    factor: f64,
}
impl Projection {
    fn project(&self, p: Point) -> [f32; 2] {
        ((p - self.origin) * self.factor + self.center)
            .as_vec2()
            .to_array()
    }
    fn curve(&self, out: &mut Content, e: Entity, first: bool) {
        let arc = match e {
            Entity::Line { start, end } => {
                let [x, y] = self.project(start);
                if first {
                    out.move_to(x, y);
                }
                let [x, y] = self.project(end);
                out.line_to(x, y);
                return;
            }
            Entity::Arc(a) => a,
            Entity::Circle { center, radius } => crate::cad_2d::Arc {
                center,
                radius,
                start: 0.,
                sweep: std::f64::consts::TAU,
            },
            Entity::Rectangle { .. } => unreachable!(),
        };
        let [x, y] = self.project(arc.at(0.));
        if first {
            out.move_to(x, y);
        }
        let count = (arc.sweep.abs() / std::f64::consts::FRAC_PI_8)
            .ceil()
            .max(1.) as usize;
        let k = 4. / 3. * (arc.sweep / count as f64 / 4.).tan();
        for i in 0..count {
            let a = arc.at(i as f64 / count as f64);
            let b = arc.at((i + 1) as f64 / count as f64);
            let [x1, y1] = self.project(a + (a - arc.center).perp() * k);
            let [x2, y2] = self.project(b - (b - arc.center).perp() * k);
            let [x3, y3] = self.project(b);
            out.cubic_to(x1, y1, x2, y2, x3, y3);
        }
        if matches!(e, Entity::Circle { .. }) {
            out.close_path();
        }
    }
    fn shape(&self, out: &mut Content, shape: &Shape) {
        match shape {
            Shape::Curve(Entity::Rectangle { a, b }) => {
                let [x, y] = self.project(a.min(*b));
                let [u, v] = self.project(a.max(*b));
                out.rect(x, y, u - x, v - y);
            }
            Shape::Curve(e) => self.curve(out, *e, true),
            Shape::Chain { edges, closed } => {
                for (i, &edge) in edges.iter().enumerate() {
                    self.curve(out, edge, i == 0);
                }
                if *closed {
                    out.close_path();
                }
            }
            Shape::Polyline { points, closed } => {
                for (i, p) in points.iter().enumerate() {
                    let [x, y] = self.project(*p);
                    if i == 0 {
                        out.move_to(x, y);
                    } else {
                        out.line_to(x, y);
                    }
                }
                if *closed {
                    out.close_path();
                }
            }
        }
    }

    fn label(
        &self,
        out: &mut Content,
        label: &Label,
        face: Option<&Face<'_>>,
    ) -> Result<(), String> {
        if label.text.contains('\n') {
            let mut line = label.clone();
            for text in label.text.split('\n') {
                line.text = text.to_owned();
                self.label(out, &line, face)?;
                line.at -=
                    Point::from_angle(label.rotation.to_radians()).perp() * (label.height * 1.2);
            }
            return Ok(());
        }
        let [x, y] = self.project(label.at);
        let size = (label.height * self.factor) as f32;
        let [c, s] = Point::from_angle(label.rotation.to_radians())
            .as_vec2()
            .to_array();
        let [r, g, b] = rgb(&label.color);
        out.save_state().set_fill_rgb(r, g, b);
        if label
            .text
            .chars()
            .all(|c| (' '..='~').contains(&c) || (' '..='ÿ').contains(&c))
        {
            let bytes: Vec<_> = label.text.chars().map(|c| c as u8).collect();
            out.begin_text()
                .set_font(Name(b"F"), size)
                .set_text_matrix([c, s, -s, c, x, y])
                .show(Str(&bytes))
                .end_text();
        } else {
            // Use real glyph outlines for CJK. No viewer-side font mapping.
            let face = face.ok_or("Unicode drawing font unavailable")?;
            let k = size / face.units_per_em() as f32;
            out.transform([c * k, s * k, -s * k, c * k, x, y]);
            let mut glyph = Glyph {
                out,
                last: Point::ZERO,
                advance: 0.,
            };
            for ch in label.text.chars() {
                let id = face
                    .glyph_index(ch)
                    .ok_or_else(|| format!("font does not cover {ch:?}"))?;
                if face.outline_glyph(id, &mut glyph).is_some() {
                    glyph.out.fill_nonzero();
                }
                glyph.advance += face.glyph_hor_advance(id).unwrap_or_default() as f32;
            }
        }
        out.restore_state();
        Ok(())
    }
}

struct Glyph<'a> {
    out: &'a mut Content,
    last: Point,
    advance: f32,
}
impl OutlineBuilder for Glyph<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.last = Point::new(x as f64, y as f64);
        self.out.move_to(self.advance + x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.last = Point::new(x as f64, y as f64);
        self.out.line_to(self.advance + x, y);
    }
    fn quad_to(&mut self, x: f32, y: f32, u: f32, v: f32) {
        let ctrl = Point::new(x as f64, y as f64);
        let a = self.last.lerp(ctrl, 2. / 3.);
        let b = Point::new(u as f64, v as f64).lerp(ctrl, 2. / 3.);
        self.curve_to(a.x as f32, a.y as f32, b.x as f32, b.y as f32, u, v);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.out.cubic_to(
            self.advance + a,
            b,
            self.advance + c,
            d,
            self.advance + x,
            y,
        );
        self.last = Point::new(x as f64, y as f64);
    }
    fn close(&mut self) {
        self.out.close_path();
    }
}

fn rgb(hex: &str) -> [f32; 3] {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or_default();
    [16, 8, 0].map(|s| ((n >> s) & 0xff) as f32 / 255.)
}

impl Plot {
    pub fn needs_font(&self) -> bool {
        self.labels.iter().any(|label| !label.text.is_ascii())
    }
    pub fn pdf(&self, settings: Page, unicode_font: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let bounds = self.bounds()?;
        let (a, b) = settings
            .window
            .map_or(bounds, |[p, q]| (p.min(q), p.max(q)));
        let paper = Point::from_array(settings.paper_mm);
        let margin = settings.margin_mm;
        let factor = settings.scale * PT;
        let size = (b - a) * settings.scale;
        if !paper.is_finite()
            || paper.min_element() < 1.
            || paper.max_element() > 5000.
            || !margin.is_finite()
            || margin < 0.
            || !size.is_finite()
            || !(1e-6..=1e5).contains(&settings.scale)
            || settings.window.is_some() && size.min_element() <= 0.
        {
            return Err("invalid paper, window or plot scale".into());
        }
        if (size + Point::splat(2. * margin) - paper).max_element() > 1e-8 {
            return Err("drawing exceeds printable area at requested scale".into());
        }
        let projection = Projection {
            origin: (a + b) * 0.5,
            center: paper * (PT * 0.5),
            factor,
        };
        let [w, h] = (paper * PT).as_vec2().to_array();
        let mut pdf = Pdf::new();
        let [catalog, tree, sheet, font, data] = [1, 2, 3, 4, 5].map(Ref::new);
        pdf.catalog(catalog).pages(tree);
        pdf.pages(tree).kids([sheet]).count(1);
        let mut page = pdf.page(sheet);
        page.media_box(Rect::new(0., 0., w, h))
            .parent(tree)
            .contents(data);
        page.resources().fonts().pair(Name(b"F"), font);
        page.finish();
        pdf.type1_font(font)
            .base_font(Name(b"Helvetica"))
            .encoding_predefined(Name(b"WinAnsiEncoding"));
        let mut out = Content::new();
        if settings.window.is_some() {
            let [x, y] = projection.project(a);
            let [u, v] = projection.project(b);
            out.rect(x, y, u - x, v - y).clip_nonzero().end_path();
        }
        // OP nodes are front-to-back, PDF paints over the previous path.
        // Keep dimension strokes above every fill just like the editor.
        let (strokes, _) = self.dimension_items();
        let geometry = (0..self.graphics.len())
            .rev()
            .filter(|i| !strokes.contains(i));
        for i in geometry.chain(strokes.iter().copied()) {
            let g = &self.graphics[i];
            let [r, gc, b] = rgb(&g.style.color);
            out.set_stroke_rgb(r, gc, b)
                .set_line_width((g.style.width * PT) as f32);
            out.set_dash_pattern(g.style.pattern().iter().map(|d| (d * factor) as f32), 0.);
            projection.shape(&mut out, &g.shape);
            if let Some(color) = &g.fill {
                let [r, g, b] = rgb(color).map(|v| 0.76 + v * 0.24);
                out.set_fill_rgb(r, g, b).fill_nonzero_and_stroke();
            } else {
                out.stroke();
            }
        }
        let mut face = unicode_font.and_then(|data| Face::parse(data, 0).ok());
        if let Some(f) = &mut face {
            f.set_variation(ttf_parser::Tag::from_bytes(b"wght"), 400.);
        }
        for label in &self.labels {
            projection.label(&mut out, label, face.as_ref())?
        }
        pdf.stream(data, &out.finish());
        Ok(pdf.finish())
    }
}
