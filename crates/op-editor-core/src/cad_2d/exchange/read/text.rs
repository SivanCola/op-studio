//! DXF text to editable Unicode. Preserve explicit lines and escaped literals.
//! Report rich formatting lost when reducing MTEXT to plain text.
use super::*;

pub(super) fn plain(s: &str, rich: bool) -> (String, bool) {
    let mut out = String::new();
    let mut rest = s;
    let mut reduced = false;
    while let Some(ch) = rest.chars().next() {
        rest = &rest[ch.len_utf8()..];
        if ch == '%' && rest.starts_with('%') {
            match rest.as_bytes().get(1).map(|b| b.to_ascii_lowercase()) {
                Some(b'c') => out.push('Ø'),
                Some(b'd') => out.push('°'),
                Some(b'p') => out.push('±'),
                _ => {
                    out.push('%');
                    continue;
                }
            }
            rest = &rest[2..];
            continue;
        }
        if ch == '\\' {
            if let Some(code) = rest
                .strip_prefix("U+")
                .and_then(|s| s.get(..4))
                .and_then(|s| u32::from_str_radix(s, 16).ok())
                .and_then(char::from_u32)
            {
                out.push(code);
                rest = &rest[6..];
                continue;
            }
            if rich {
                let Some(token) = rest.chars().next() else {
                    out.push(ch);
                    break;
                };
                rest = &rest[token.len_utf8()..];
                match token {
                    'P' | 'X' | 'N' => out.push('\n'),
                    '\\' | '{' | '}' => out.push(token),
                    '~' => out.push(' '),
                    'L' | 'l' | 'O' | 'o' | 'K' | 'k' => reduced = true,
                    'C' | 'c' | 'F' | 'f' | 'H' | 'Q' | 'T' | 'A' | 'W' | 'p' | 'S' => {
                        reduced = true;
                        if let Some((value, tail)) = rest.split_once(';') {
                            if token == 'S' {
                                out.push_str(&value.replace(['^', '#'], "/"));
                            }
                            rest = tail;
                        } else {
                            out.push(ch);
                            out.push(token);
                            out.push_str(rest);
                            break;
                        }
                    }
                    _ => {
                        reduced = true;
                        out.push(ch);
                        out.push(token);
                    }
                }
                continue;
            }
        }
        if rich && matches!(ch, '{' | '}') {
            reduced = true;
        } else {
            out.push(ch);
        }
    }
    (out, reduced)
}

impl Reader<'_> {
    pub(super) fn text(&mut self, t: Fields<'_>, kind: &str, frame: &Frame<'_>) -> Result<()> {
        let rich = kind == "MTEXT";
        let mut raw = String::new();
        for &(k, v) in t {
            if k == 1 || rich && k == 3 {
                self.bytes = self
                    .bytes
                    .checked_sub(v.len())
                    .ok_or("expanded DXF text too large")?;
                raw.push_str(v);
            }
        }
        let (text, reduced) = plain(&raw, rich);
        if reduced {
            self.note("MTEXT inline styling flattened");
        }
        if text.trim().is_empty() {
            self.note("Skipped empty text");
            return Ok(());
        }
        let mut dir = Point::from_angle(opt(t, 50, 0.)?.to_radians());
        if rich && get(t, 11).is_some() {
            dir = point(t, 11, 1.)?
                .try_normalize()
                .ok_or("invalid MTEXT direction")?;
        }
        if !frame.uniform()
            || frame.reflected()
            || get(t, 7).is_some_and(|s| !s.eq_ignore_ascii_case("standard"))
        {
            self.note("Text font or transform approximated");
        }
        let rotation = frame.direction(dir).to_angle().to_degrees();
        let height = val(t, 40)? * self.scale * frame.direction(dir.perp()).length();
        if height <= 0. || !height.is_finite() {
            return Err("invalid DXF text height".into());
        }
        let mut label = Label {
            at: frame.point(point(t, 10, self.scale)?),
            rotation,
            height,
            text,
            color: frame.style.color.clone(),
            layer: frame.layer.into(),
            mtext: rich,
            hidden: frame.invisible,
            locked: frame.locked,
        };
        let x = Point::from_angle(rotation.to_radians());
        if rich {
            let anchor = integer(t, 71, 1)?;
            if !(1..=9).contains(&anchor) {
                return Err("invalid MTEXT attachment".into());
            }
            label.at -= x * (label.width() * f64::from((anchor - 1) % 3) * 0.5);
            label.at += x.perp() * (label.extent() * f64::from((anchor - 1) / 3) * 0.5 - height);
            if opt(t, 41, 0.)? != 0. || get(t, 75).is_some() || opt(t, 44, 1.)? != 1. || anchor != 1
            {
                self.note("MTEXT layout approximated");
            }
        } else {
            let (h, v) = (
                integer(t, 72, 0)?,
                integer(t, if kind == "TEXT" { 73 } else { 74 }, 0)?,
            );
            if (h != 0 || v != 0) && get(t, 11).is_some() {
                self.note("Text alignment approximated");
                label.at = frame.point(point(t, 11, self.scale)?);
                label.at -= x
                    * label.width()
                    * match h {
                        1 | 4 => 0.5,
                        2 => 1.,
                        _ => 0.,
                    };
                label.at -= x.perp()
                    * height
                    * match v {
                        2 => 0.5,
                        3 => 1.,
                        _ => 0.,
                    };
            }
        }
        self.plot.labels.push(label);
        Ok(())
    }
}
