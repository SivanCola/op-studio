//! The limits a document must respect before it is painted.

use base64::Engine as _;
use jian_ops_schema::PenDocument;
use serde::Serialize;
use serde_json::Value;

use crate::RenderError;

pub const MAX_DOCUMENT_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_NODES: usize = 20_000;
pub const MAX_IMAGE_MEGAPIXELS: f64 = 16.0;

#[derive(Debug, Default, PartialEq, Serialize)]
pub struct Audit {
    pub node_count: usize,
    pub max_image_megapixels: f64,
}

/// Counts nodes and checks every image source in `document`.
pub fn audit(document: &PenDocument) -> Result<Audit, RenderError> {
    let value = serde_json::to_value(document)
        .map_err(|error| RenderError::InvalidDocument(error.to_string()))?;
    let mut audit = Audit::default();
    // An explicit stack: nesting is chosen by whoever wrote the document.
    let mut pending = vec![&value];
    while let Some(value) = pending.pop() {
        match value {
            Value::Array(items) => pending.extend(items),
            Value::Object(members) => {
                let kind = members.get("type").and_then(Value::as_str);
                if kind.is_some() && members.get("id").is_some_and(Value::is_string) {
                    audit.node_count += 1;
                    if audit.node_count > MAX_NODES {
                        return Err(RenderError::TooManyNodes);
                    }
                }
                if matches!(kind, Some("image" | "video")) {
                    for key in ["src", "url", "poster"] {
                        if let Some(source) = members.get(key).and_then(Value::as_str) {
                            let megapixels = check_source(source)?;
                            audit.max_image_megapixels = audit.max_image_megapixels.max(megapixels);
                        }
                    }
                }
                pending.extend(members.values());
            }
            _ => {}
        }
    }
    Ok(audit)
}

/// Accepts an embedded or empty source and returns its megapixels.
fn check_source(source: &str) -> Result<f64, RenderError> {
    let source = source.trim();
    if source.is_empty() {
        return Ok(0.0);
    }
    let lower: String = source.chars().take(16).collect::<String>().to_lowercase();
    if lower.starts_with("data:") {
        return embedded_megapixels(source);
    }
    if lower.starts_with("//") || lower.contains("://") && !lower.starts_with("file:") {
        return Err(RenderError::ExternalUrl);
    }
    Err(RenderError::LocalPath)
}

fn embedded_megapixels(source: &str) -> Result<f64, RenderError> {
    let Some((header, body)) = source.split_once(',') else {
        return Ok(0.0);
    };
    // Vector images have no pixels of their own.
    if !header.to_lowercase().ends_with(";base64") {
        return Ok(0.0);
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(body.trim())
        .map_err(|_| RenderError::InvalidDocument("an embedded image is damaged".into()))?;
    let megapixels = op_util::encoded_image_dimensions(&bytes).map_or(0.0, |(width, height)| {
        f64::from(width) * f64::from(height) / 1e6
    });
    if megapixels > MAX_IMAGE_MEGAPIXELS {
        return Err(RenderError::ImageTooLarge);
    }
    Ok(megapixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document(children: &str) -> PenDocument {
        op_pen_loader::load_canonical(&format!(r#"{{"version":"1.0.0","children":[{children}]}}"#))
            .expect("fixture parses")
            .value
    }

    fn image(source: &str) -> PenDocument {
        document(&format!(
            r#"{{"type":"image","id":"i1","src":"{source}","width":10,"height":10}}"#
        ))
    }

    #[test]
    fn external_and_local_images_are_refused() {
        for source in ["https://example.test/a.png", "//example.test/a.png"] {
            assert!(matches!(
                audit(&image(source)),
                Err(RenderError::ExternalUrl)
            ));
        }
        for source in ["/etc/passwd", "file:///etc/passwd", "../a.png", "a.png"] {
            assert!(matches!(audit(&image(source)), Err(RenderError::LocalPath)));
        }
    }

    #[test]
    fn a_fill_image_is_checked_like_an_image_node() {
        let fill = document(
            r#"{"type":"frame","id":"f1","width":10,"height":10,
                "fill":[{"type":"image","url":"https://example.test/a.png"}]}"#,
        );
        assert!(matches!(audit(&fill), Err(RenderError::ExternalUrl)));
    }

    #[test]
    fn oversized_images_are_refused_by_their_header() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend(8000u32.to_be_bytes());
        png.extend(8000u32.to_be_bytes());
        png.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        let encoded = base64::engine::general_purpose::STANDARD.encode(png);
        assert!(matches!(
            audit(&image(&format!("data:image/png;base64,{encoded}"))),
            Err(RenderError::ImageTooLarge)
        ));
    }

    #[test]
    fn nodes_are_counted_at_every_depth() {
        let nested = document(
            r#"{"type":"frame","id":"f1","width":10,"height":10,"children":[
                {"type":"rectangle","id":"r1","width":1,"height":1},
                {"type":"rectangle","id":"r2","width":1,"height":1}]}"#,
        );
        assert_eq!(audit(&nested).expect("within limits").node_count, 3);
        let many: Vec<String> = (0..=MAX_NODES)
            .map(|index| format!(r#"{{"type":"rectangle","id":"r{index}","width":1,"height":1}}"#))
            .collect();
        assert!(matches!(
            audit(&document(&many.join(","))),
            Err(RenderError::TooManyNodes)
        ));
    }
}
