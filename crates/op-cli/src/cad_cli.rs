//! Offline millimeter drawing. Never overwrite a possibly hand-edited file.
use crate::{command_mappers::resolve_arg, flag_value, CliError, Command, Flags};
use op_editor_core::cad_2d::Drawing;
use std::io::Write;
use std::path::Path;

const USAGE: &str = "Usage: op cad draw <text|@file|-> --out NEW.op [--scale CANVAS_UNITS_PER_MM]";

pub(super) fn map(args: &[String], flags: &Flags) -> Result<Command, CliError> {
    let [action, input] = args else {
        return Err(CliError::usage(USAGE));
    };
    if matches!(action.as_str(), "import" | "dxf" | "pdf" | "cut" | "stl") {
        let format = match action.as_str() {
            "import" => "op",
            "dxf" | "cut" => "dxf",
            "stl" => "stl",
            _ => "pdf",
        };
        let output = flag_value(flags, "out")
            .filter(|s| {
                Path::new(s)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(format))
            })
            .ok_or_else(|| {
                CliError::usage(
                    "cad import|dxf|pdf|cut|stl INPUT --out NEW.op|NEW.dxf|NEW.pdf|NEW.stl",
                )
            })?;
        if flags.iter().any(|(k, v)| {
            v.is_none()
                || !match k.as_str() {
                    "out" => true,
                    "scale" => matches!(action.as_str(), "import" | "pdf"),
                    "paper" | "window" => action == "pdf",
                    _ => false,
                }
        }) {
            return Err(CliError::usage("invalid CAD export option"));
        }
        return Ok(Command::CadFile {
            action: action.clone(),
            input: input.clone(),
            output,
            flags: flags.clone(),
        });
    }
    if action != "draw"
        || flags
            .iter()
            .any(|(name, v)| !matches!(name.as_str(), "scale" | "out") || v.is_none())
    {
        return Err(CliError::usage(USAGE));
    }
    let output = flag_value(flags, "out")
        .filter(|path| {
            Path::new(path)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("op"))
        })
        .ok_or_else(|| CliError::usage(USAGE))?;
    Ok(Command::CadDraw {
        input: input.clone(),
        output,
        scale: flag_value(flags, "scale").unwrap_or_else(|| "1".to_owned()),
    })
}

pub(super) fn draw(input: &str, output: &str, scale: &str) -> Result<String, CliError> {
    let scale = scale
        .parse::<f64>()
        .ok()
        .filter(|s| s.is_finite() && *s > 0.)
        .ok_or_else(|| CliError::usage("--scale needs a positive number of canvas units per mm"))?;
    let drawing = Drawing::parse(&resolve_arg(Some(input))?).map_err(CliError::Document)?;
    let doc = drawing.document(scale).map_err(CliError::Document)?;
    let bytes = serde_json::to_vec_pretty(&doc).map_err(|e| CliError::Payload(e.to_string()))?;
    let mut out = std::fs::File::create_new(output)
        .map_err(|e| CliError::Io(format!("create {output:?}: {e}")))?;
    out.write_all(&bytes)
        .map_err(|e| CliError::Io(format!("write {output:?}: {e}")))?;
    Ok(serde_json::json!({"file":output,"entities":drawing.entities().len(),"units":"mm","unitsPerMm":scale}).to_string())
}

pub(super) fn convert(
    action: &str,
    input: &str,
    output: &str,
    flags: &Flags,
) -> Result<String, CliError> {
    use op_editor_core::{
        cad_2d::{
            exchange::{Page, Plot},
            Board, Point,
        },
        EditorState,
    };
    let src = std::fs::read_to_string(input).map_err(|e| CliError::Io(e.to_string()))?;
    let parse = |s: &str| {
        s.parse::<f64>()
            .ok()
            .filter(|x| x.is_finite())
            .ok_or_else(|| CliError::usage("expected a finite number"))
    };
    let scale = flag_value(flags, "scale").unwrap_or_else(|| "1".into());
    let plot = if action == "import" {
        Plot::read_dxf(&src).map_err(CliError::Document)?
    } else {
        let doc = jian_ops_schema::load_str(&src)
            .map_err(|e| CliError::Document(e.to_string()))?
            .value;
        let state = EditorState::from_document(doc);
        if matches!(action, "cut" | "stl") {
            use op_editor_core::cad_2d::exchange::FileAction;
            let request = if action == "cut" {
                FileAction::Cut
            } else {
                FileAction::Stl
            };
            let part = state.cad_part_file(request).map_err(CliError::Document)?;
            save(output, &part.bytes)?;
            return Ok(
                serde_json::json!({"file":output,"units":"mm","format":part.extension}).to_string(),
            );
        }
        Board::initial(&state)
            .plot(&state)
            .map_err(CliError::Document)?
    };
    let bytes = match action {
        "import" => {
            serde_json::to_vec_pretty(&plot.document(parse(&scale)?).map_err(CliError::Document)?)
                .map_err(|e| CliError::Payload(e.to_string()))?
        }
        "dxf" => plot.dxf().map_err(CliError::Document)?.into_bytes(),
        _ => {
            let paper_mm = match flag_value(flags, "paper")
                .as_deref()
                .unwrap_or("a4")
                .to_ascii_lowercase()
                .as_str()
            {
                "a4" => [297., 210.],
                "a3" => [420., 297.],
                "a4-portrait" => [210., 297.],
                "a3-portrait" => [297., 420.],
                _ => return Err(CliError::usage("--paper a4|a3|a4-portrait|a3-portrait")),
            };
            let scale = match scale.split_once(':') {
                Some((a, b)) => parse(a)? / parse(b)?,
                None => parse(&scale)?,
            };
            let window = match flag_value(flags, "window") {
                Some(s) => {
                    let args = s.split(',').map(parse).collect::<Result<Vec<_>, _>>()?;
                    let [x, y, u, v] = args[..] else {
                        return Err(CliError::usage("--window x0,y0,x1,y1"));
                    };
                    Some([Point::new(x, y), Point::new(u, v)])
                }
                None => None,
            };
            let page = Page {
                paper_mm,
                scale,
                window,
                ..Page::default()
            };
            plot.pdf(
                page,
                Some(include_bytes!(
                    "../../../packaging/shared/fonts/NotoSansSC-VF.ttf"
                )),
            )
            .map_err(CliError::Document)?
        }
    };
    save(output, &bytes)?;
    let [geometry, text, dimensions] = plot.object_counts();
    Ok(
        serde_json::json!({"file":output,"geometry":geometry,"text":text,"dimensions":dimensions,
        "skipped":plot.skipped,"sourceUnitMm":plot.source_unit_mm,"warnings":plot.warnings})
        .to_string(),
    )
}

fn save(output: &str, bytes: &[u8]) -> Result<(), CliError> {
    let mut file = std::fs::File::create_new(output).map_err(|e| CliError::Io(e.to_string()))?;
    file.write_all(bytes)
        .map_err(|e| CliError::Io(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn parse(args: &[&str]) -> Result<Command, CliError> {
        crate::parse_args(&args.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            .map(|p| p.command)
    }

    #[test]
    fn cad_draw_is_offline_and_rejects_ambiguous_targets() {
        let command = parse(&["cad", "draw", "-", "--out", "panel.op"]).unwrap();
        assert!(!crate::command_needs_server(&command));
        for args in [
            vec!["cad", "draw", "text"],
            vec!["cad", "draw", "input", "--out", "old.dwg"],
            vec!["cad", "draw", "input", "--out", "old.op", "--overwrite"],
            vec!["cad", "draw", "input", "extra", "--out", "old.op"],
            vec!["cad", "draw", "input", "--out", "old.op", "--scale"],
        ] {
            assert!(parse(&args).is_err());
        }
    }

    #[test]
    fn cad_draw_keeps_existing_files_intact_and_validates_before_writing() {
        let temp = std::env::temp_dir().join(format!(
            "op-cad-{}-{}.op",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let out = temp.to_str().unwrap();
        let circle = "CIRCLE 0,0 3.5";
        assert!(draw("RECT 1,1 0,0; CIRCLE 0,0 -1", out, "1").is_err());
        assert!(draw(circle, out, "NaN").is_err());
        assert!(!temp.exists());
        draw(circle, out, "2").unwrap();
        let first = std::fs::read_to_string(&temp).unwrap();
        assert!(jian_ops_schema::load_str(&first).is_ok());
        assert!(draw("RECT 0,0 3,4", out, "1").is_err());
        assert_eq!(std::fs::read_to_string(&temp).unwrap(), first);
        std::fs::remove_file(temp).unwrap();
    }
}
