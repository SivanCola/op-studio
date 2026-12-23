//! Renders the boards of one `.op` document to JPEG files.
//!
//! The document comes from a stranger, so it is checked against hard limits
//! before anything is painted, and it may only use the images it embeds.

mod audit;
mod fonts;
mod pixels;

use std::collections::BTreeSet;
use std::path::Path;

use op_editor_core::preview_slideshow::active_page_boards;
use op_editor_core::{EditorState, PenNodeExt};
use op_editor_ui::layout_scene::{SceneNode, ScenePage};
use op_editor_ui::Rect;
use op_render_export::{
    encode_rgba8, page_bounds, with_default_wgpu_rasterizer, ExportError, RasterFormat, Rgba8Frame,
};
use serde::Serialize;

pub use audit::{Audit, MAX_DOCUMENT_BYTES, MAX_IMAGE_MEGAPIXELS, MAX_NODES};
pub use fonts::{load_directory as load_fonts, FontReport, FontSubstitution};

/// Most boards one document may publish.
pub const MAX_BOARDS: usize = 40;
/// Width a rendered board aims for, in pixels.
const IMAGE_WIDTH: f32 = 1920.0;
/// Small boards, such as phone screens, are enlarged at most this much.
const MAX_SCALE: f32 = 2.0;
/// The manifest allows no image with a longer side.
const MAX_IMAGE_SIDE: u32 = 16_384;
const TILE_HEIGHT: u32 = 4096;
const THUMB_WIDTH: u32 = 640;
const OG_SIZE: (u32, u32) = (1200, 630);

/// Why a document produced no preview. The names are the failure codes of the
/// community's render contract.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("the document is larger than {MAX_DOCUMENT_BYTES} bytes")]
    FileTooLarge,
    #[error("the document cannot be read: {0}")]
    InvalidDocument(String),
    #[error("the document refers to a local file")]
    LocalPath,
    #[error("the document refers to an external image")]
    ExternalUrl,
    #[error("the document has more than {MAX_NODES} nodes")]
    TooManyNodes,
    #[error("the document has more than {MAX_BOARDS} boards")]
    TooManyBoards,
    #[error("an image has more than {MAX_IMAGE_MEGAPIXELS} megapixels")]
    ImageTooLarge,
    #[error("rendering failed: {0}")]
    Engine(String),
}

impl RenderError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::FileTooLarge => "FILE_TOO_LARGE",
            Self::InvalidDocument(_) => "INVALID_OP_SCHEMA",
            Self::LocalPath => "FORBIDDEN_LOCAL_PATH",
            Self::ExternalUrl => "FORBIDDEN_EXTERNAL_URL",
            Self::TooManyNodes => "LIMIT_NODES_EXCEEDED",
            Self::TooManyBoards => "LIMIT_BOARDS_EXCEEDED",
            Self::ImageTooLarge => "LIMIT_IMAGE_MP_EXCEEDED",
            Self::Engine(_) => "RENDER_ENGINE_ERROR",
        }
    }
}

impl From<ExportError> for RenderError {
    fn from(error: ExportError) -> Self {
        Self::Engine(error.to_string())
    }
}

/// One written image, named relative to the output directory.
#[derive(Debug, Serialize)]
pub struct Image {
    pub file: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Serialize)]
pub struct Board {
    pub id: String,
    pub name: String,
    pub width: f32,
    pub height: f32,
    pub background: String,
    pub image: Image,
    pub thumb: Image,
}

/// Everything the worker needs to describe the result.
#[derive(Debug, Serialize)]
pub struct Report {
    pub engine_version: &'static str,
    pub audit: Audit,
    pub boards: Vec<Board>,
    pub cover: String,
    pub og_image: Image,
    pub fonts: FontReport,
}

/// A board that is about to be painted.
struct Target {
    id: String,
    name: String,
    bounds: Rect,
    background: [u8; 3],
    nodes: Vec<SceneNode>,
}

/// Renders every board of `source` into `output`. `cover` names the board the
/// author chose for the social image; an unknown one falls back to the first.
pub fn render_document(
    source: &str,
    cover: Option<&str>,
    output: &Path,
) -> Result<Report, RenderError> {
    if source.len() > MAX_DOCUMENT_BYTES {
        return Err(RenderError::FileTooLarge);
    }
    let document = op_pen_loader::load_canonical(source)
        .map_err(|error| RenderError::InvalidDocument(error.to_string()))?
        .value;
    let audit = audit::audit(&document)?;
    let targets = collect_targets(EditorState::from_document(document))?;
    let fonts = fonts::report(targets.iter().flat_map(|target| &target.nodes));
    let cover = targets
        .iter()
        .position(|target| Some(target.id.as_str()) == cover)
        .unwrap_or(0);

    let mut boards = Vec::with_capacity(targets.len());
    let mut og_image = None;
    for (index, target) in targets.iter().enumerate() {
        let frame = paint(target)?;
        if index == cover {
            let social = pixels::contain(&frame, OG_SIZE, target.background);
            og_image = Some(write(output, "og.jpg".into(), &social)?);
        }
        let thumb = pixels::thumbnail(&frame, THUMB_WIDTH);
        boards.push(Board {
            id: target.id.clone(),
            name: target.name.chars().take(200).collect(),
            width: target.bounds.size.x,
            height: target.bounds.size.y,
            background: hex(target.background),
            image: write(output, format!("board-{index}.jpg"), &frame)?,
            thumb: write(output, format!("thumb-{index}.jpg"), &thumb)?,
        });
    }
    Ok(Report {
        engine_version: env!("CARGO_PKG_VERSION"),
        audit,
        cover: targets[cover].id.clone(),
        og_image: og_image.ok_or_else(|| RenderError::Engine("no cover".into()))?,
        boards,
        fonts,
    })
}

/// The top-level frames of every page, in document order. A page without any
/// frame counts as one board.
fn collect_targets(mut state: EditorState) -> Result<Vec<Target>, RenderError> {
    let mut targets = Vec::new();
    for page_index in 0..state.doc.pages.as_ref().map_or(1, Vec::len) {
        state.ui.active_page_index = page_index;
        let frames = active_page_boards(&state);
        let scene = op_pen_loader::editor_state_to_active_page_export_layout_scene(&state);
        let Some(page) = scene.active_page() else {
            continue;
        };
        let before = targets.len();
        targets.extend(
            frames
                .iter()
                .filter_map(|id| page.find(id))
                .filter(|node| !node.hidden)
                .filter_map(|node| frame_target(node, authored_name(&state, &node.id))),
        );
        if targets.len() == before {
            targets.extend(page_target(page));
        }
        // Later work refers to boards by id, so an id may stand for one only.
        let mut seen = BTreeSet::new();
        targets.retain(|target| {
            (1..=128).contains(&target.id.chars().count()) && seen.insert(target.id.clone())
        });
        if targets.len() > MAX_BOARDS {
            return Err(RenderError::TooManyBoards);
        }
    }
    if targets.is_empty() {
        return Err(RenderError::InvalidDocument(
            "it has no visible content".into(),
        ));
    }
    Ok(targets)
}

fn paintable(bounds: Rect) -> bool {
    [
        bounds.origin.x,
        bounds.origin.y,
        bounds.size.x,
        bounds.size.y,
    ]
    .iter()
    .all(|value| value.is_finite())
        && bounds.size.x >= 1.0
        && bounds.size.y >= 1.0
}

fn authored_name(state: &EditorState, id: &str) -> String {
    state
        .active_children()
        .iter()
        .find(|node| node.id_str() == id)
        .and_then(|node| node.base().name.clone())
        .unwrap_or_default()
}

fn frame_target(node: &SceneNode, name: String) -> Option<Target> {
    paintable(node.bounds).then(|| Target {
        id: node.id.clone(),
        name,
        bounds: node.bounds,
        background: background(node),
        nodes: vec![node.clone()],
    })
}

fn page_target(page: &ScenePage) -> Option<Target> {
    let bounds = page_bounds(page).filter(|bounds| paintable(*bounds))?;
    Some(Target {
        id: page.id.clone(),
        name: page.name.clone(),
        bounds,
        background: [255; 3],
        nodes: page.children.clone(),
    })
}

/// The board's own colour, or white when a visitor would see through it.
fn background(node: &SceneNode) -> [u8; 3] {
    match node.fill {
        Some(fill) if fill.a >= 0.999 => {
            [fill.r, fill.g, fill.b].map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8)
        }
        _ => [255; 3],
    }
}

fn hex([red, green, blue]: [u8; 3]) -> String {
    format!("#{red:02x}{green:02x}{blue:02x}")
}

/// The scale one board is painted at.
fn scale_for(bounds: Rect) -> f32 {
    (IMAGE_WIDTH / bounds.size.x)
        .min(MAX_IMAGE_SIDE as f32 / bounds.size.y)
        .min(MAX_SCALE)
}

/// Paints a board in horizontal tiles, because a long page can be taller than
/// the largest texture a GPU offers.
fn paint(target: &Target) -> Result<Rgba8Frame, RenderError> {
    let bounds = target.bounds;
    let scale = scale_for(bounds);
    let pixels_of = |length: f32| ((length * scale).round() as u32).clamp(1, MAX_IMAGE_SIDE);
    let (width, height) = (pixels_of(bounds.size.x), pixels_of(bounds.size.y));
    let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
    let mut top = 0;
    while top < height {
        let rows = (height - top).min(TILE_HEIGHT);
        let mut tile = bounds;
        tile.origin.y += top as f32 / scale;
        tile.size.x = width as f32 / scale;
        tile.size.y = rows as f32 / scale;
        // JPEG has no alpha, so transparent boards are painted on white.
        let frame = with_default_wgpu_rasterizer(|rasterizer| {
            rasterizer.render_nodes_rgba8_with_margin(&target.nodes, tile, scale, 0.0, false)
        })?;
        if (frame.width, frame.height) != (width, rows) {
            return Err(RenderError::Engine("a tile has the wrong size".into()));
        }
        pixels.extend(frame.pixels);
        top += rows;
    }
    Ok(Rgba8Frame {
        width,
        height,
        pixels,
    })
}

fn write(output: &Path, file: String, frame: &Rgba8Frame) -> Result<Image, RenderError> {
    let bytes = encode_rgba8(&frame.pixels, frame.width, frame.height, RasterFormat::Jpeg)
        .map_err(|error| RenderError::Engine(error.to_string()))?;
    std::fs::write(output.join(&file), bytes)
        .map_err(|error| RenderError::Engine(format!("write {file}: {error}")))?;
    Ok(Image {
        file,
        width: frame.width,
        height: frame.height,
    })
}
