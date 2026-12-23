//! Which font families a document asks for and which ones are missing here.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use jian_text::{concrete_family_candidates, FontSystem};
use op_editor_ui::layout_scene::{NodeKind, SceneNode};
use serde::Serialize;

const FALLBACK_FAMILY: &str = "Inter";
const DEFAULT_WEIGHT: u16 = 400;

#[derive(Debug, Default, Serialize)]
pub struct FontReport {
    pub used_families: Vec<String>,
    pub substitutions: Vec<FontSubstitution>,
}

/// Loads every font file of `directory` in name order, so a server without the
/// editor's fonts still lays text out the way the editor does.
pub fn load_directory(directory: &Path) -> std::io::Result<()> {
    let mut files: Vec<_> = std::fs::read_dir(directory)?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "ttf" || extension == "otf")
        })
        .collect();
    files.sort();
    let fonts = files.iter().map(std::fs::read).collect::<Result<_, _>>()?;
    op_pen_loader::register_bundled_fonts(fonts);
    Ok(())
}

/// A family this machine does not have. The author has to look at the preview
/// because another face changes widths and line breaks.
#[derive(Debug, PartialEq, Serialize)]
pub struct FontSubstitution {
    pub requested_family: String,
    pub requested_weight: u16,
    pub fallback_family: String,
    pub affected_node_count: usize,
}

pub fn report<'a>(roots: impl Iterator<Item = &'a SceneNode>) -> FontReport {
    let mut system = FontSystem::new();
    let mut used = BTreeSet::new();
    let mut missing: BTreeMap<(String, u16), (String, usize)> = BTreeMap::new();
    let mut pending: Vec<&SceneNode> = roots.collect();
    while let Some(node) = pending.pop() {
        pending.extend(node.children.iter().filter(|child| !child.hidden));
        // Icons name their glyph set where text names its font.
        if node.kind != NodeKind::Text || node.text.as_deref().is_none_or(str::is_empty) {
            continue;
        }
        let candidates = concrete_family_candidates(Some(&node.font_family));
        let Some(requested) = candidates.first() else {
            continue;
        };
        let available = candidates.iter().find(|family| system.has_family(family));
        used.insert(available.unwrap_or(requested).clone());
        if available == Some(requested) {
            continue;
        }
        let weight = match node.font_weight {
            0 => DEFAULT_WEIGHT,
            weight => weight.clamp(100, 900),
        };
        let fallback = available.map_or(FALLBACK_FAMILY, String::as_str);
        missing
            .entry((requested.clone(), weight))
            .or_insert_with(|| (fallback.to_owned(), 0))
            .1 += 1;
    }
    FontReport {
        used_families: used.into_iter().filter(|name| fits(name)).collect(),
        substitutions: missing
            .into_iter()
            .filter(|((family, _), _)| fits(family))
            .map(|((family, weight), (fallback, count))| FontSubstitution {
                requested_family: family,
                requested_weight: weight,
                fallback_family: fallback,
                affected_node_count: count,
            })
            .collect(),
    }
}

/// The contract allows names of 1 to 128 characters.
fn fits(name: &str) -> bool {
    (1..=128).contains(&name.chars().count())
}
