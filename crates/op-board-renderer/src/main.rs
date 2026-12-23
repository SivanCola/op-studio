//! `op-board-renderer --input FILE --output-dir DIR [--cover BOARD_ID]`
//!
//! Prints one JSON document: the report, or `failure_code` and `detail` with
//! exit status 3 when the document itself is at fault or cannot be painted.
//! Fonts come from the system and from a `fonts` directory beside the program.

use std::path::PathBuf;
use std::process::ExitCode;

use op_board_renderer::{load_fonts, render_document, RenderError, Report, MAX_DOCUMENT_BYTES};

const USAGE: &str = "usage: op-board-renderer --input FILE --output-dir DIR [--cover BOARD_ID]";

#[derive(Debug, Default)]
struct Arguments {
    input: PathBuf,
    output: PathBuf,
    cover: Option<String>,
}

fn parse(mut arguments: impl Iterator<Item = String>) -> Option<Arguments> {
    let mut parsed = Arguments::default();
    while let Some(name) = arguments.next() {
        let value = arguments.next()?;
        match name.as_str() {
            "--input" => parsed.input = value.into(),
            "--output-dir" => parsed.output = value.into(),
            "--cover" => parsed.cover = Some(value),
            _ => return None,
        }
    }
    (!parsed.input.as_os_str().is_empty() && !parsed.output.as_os_str().is_empty())
        .then_some(parsed)
}

fn load_bundled_fonts() -> std::io::Result<()> {
    let Some(directory) = std::env::current_exe()?
        .parent()
        .map(|parent| parent.join("fonts"))
        .filter(|directory| directory.is_dir())
    else {
        return Ok(());
    };
    load_fonts(&directory)
}

fn run(arguments: &Arguments) -> Result<Report, RenderError> {
    let unreadable = |error: std::io::Error| RenderError::InvalidDocument(error.to_string());
    let size = std::fs::metadata(&arguments.input)
        .map_err(unreadable)?
        .len();
    if size > MAX_DOCUMENT_BYTES as u64 {
        return Err(RenderError::FileTooLarge);
    }
    let source = std::fs::read_to_string(&arguments.input).map_err(unreadable)?;
    render_document(&source, arguments.cover.as_deref(), &arguments.output)
}

fn main() -> ExitCode {
    let Some(arguments) = parse(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    op_pen_loader::use_jian_text_measure_backend();
    if let Err(error) = load_bundled_fonts() {
        eprintln!("op-board-renderer: cannot load the bundled fonts: {error}");
        return ExitCode::FAILURE;
    }
    match run(&arguments) {
        Ok(report) => {
            println!(
                "{}",
                serde_json::to_string(&report).expect("the report has only string keys")
            );
            ExitCode::SUCCESS
        }
        Err(error) => {
            println!(
                "{}",
                serde_json::json!({ "failure_code": error.code(), "detail": error.to_string() })
            );
            ExitCode::from(3)
        }
    }
}
