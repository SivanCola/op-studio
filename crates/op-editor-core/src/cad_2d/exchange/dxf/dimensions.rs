//! A DIMENSION references a named anonymous block. Include the line work
//! for readers that do not regenerate these blocks from definition points.
use super::{Plot, Style, Writer};
use crate::cad_2d::{exchange::Dimension, Point};

impl Writer {
    pub(super) fn dimension_records(&mut self, p: &Plot) {
        if p.dimensions.is_empty() {
            return;
        }
        self.table("BLOCK_RECORD", p.dimensions.len());
        for i in 0..p.dimensions.len() {
            self.record("BLOCK_RECORD");
            self.put(100, "AcDbSymbolTableRecord");
            self.put(100, "AcDbBlockTableRecord");
            self.put(2, format!("*D{}", i + 1));
            self.put(70, 0);
        }
        self.put(0, "ENDTAB");
    }
    pub(super) fn dimension_blocks(&mut self, p: &Plot) {
        if p.dimensions.is_empty() {
            return;
        }
        let first = self.handle + 1 - p.dimensions.len() as u32;
        self.start("BLOCKS");
        for (i, d) in p.dimensions.iter().enumerate() {
            self.owner = Some(first + i as u32);
            self.record("BLOCK");
            self.put(100, "AcDbEntity");
            self.put(8, "0");
            self.put(100, "AcDbBlockBegin");
            let name = format!("*D{}", i + 1);
            self.put(2, &name);
            self.put(70, 1);
            self.point(10, Point::ZERO);
            self.put(30, 0);
            self.put(3, name);
            self.put(1, "");
            for g in &p.graphics[d.strokes.clone()] {
                self.shape(&g.shape, "0", &g.style)
            }
            let mut label = p.labels[d.label].clone();
            label.layer = "0".into();
            if !label.text.trim().is_empty() {
                self.text(&label);
            }
            self.record("ENDBLK");
            self.put(100, "AcDbEntity");
            self.put(8, "0");
            self.put(100, "AcDbBlockEnd");
            self.owner = None;
        }
        self.put(0, "ENDSEC");
    }

    pub(super) fn dimension(&mut self, p: &Plot, i: usize, d: &Dimension) -> Result<(), String> {
        let t = &p.labels[d.label];
        let l = &d.spec;
        let axis = l.axis().ok_or("invalid linear dimension")?;
        self.header(
            "DIMENSION",
            &t.layer,
            &Style {
                color: t.color.clone(),
                ..Style::default()
            },
        );
        self.put(100, "AcDbDimension");
        self.put(2, format!("*D{}", i + 1));
        self.put(3, "Standard");
        self.point(10, l.placement + axis * (l.b - l.placement).dot(axis));
        self.put(30, 0);
        self.point(11, t.at + Point::new(t.width() * 0.5, t.height * 0.38));
        self.put(31, 0);
        self.put(70, if l.angle.is_some() { 32 } else { 33 });
        self.put(71, 5);
        self.put(
            1,
            l.template
                .as_deref()
                .unwrap_or("<>")
                .replace(char::is_control, " "),
        );
        self.put(100, "AcDbAlignedDimension");
        self.point(13, l.a);
        self.put(33, 0);
        self.point(14, l.b);
        self.put(34, 0);
        if let Some(angle) = l.angle {
            self.number(50, angle.to_degrees().rem_euclid(360.));
            self.put(100, "AcDbRotatedDimension");
        }
        Ok(())
    }
}
