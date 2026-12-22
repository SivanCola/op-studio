//! Which top-level nodes of a page an edit left alone.
//!
//! Undo capture and the scene builder both ask this after every edit, over
//! the whole page, so large pages spread the comparison across cores.

use crate::pen_node_ext::PenNodeExt;
use jian_ops_schema::node::PenNode;
use std::collections::HashMap;
use std::sync::Arc;

/// For each of `current`, the index of the entry of `previous` it equals.
///
/// The same slot is tried first, then the same id elsewhere. Equality is
/// always deep, so a match is interchangeable with the current node.
///
/// `edited`, when known, lists the only slots that can differ (see
/// [`crate::tracked_doc::TrackedDoc::roots_edited_since`]).
pub fn unchanged_roots(
    current: &[PenNode],
    previous: &[Arc<PenNode>],
    edited: Option<&[usize]>,
) -> Vec<Option<usize>> {
    let same = |index: usize, node: &PenNode| {
        previous
            .get(index)
            .is_some_and(|old| old.id_str() == node.id_str() && old.as_ref() == node)
    };
    let in_place = match edited.filter(|_| current.len() == previous.len()) {
        Some(edited) => {
            let mut in_place = vec![true; current.len()];
            for &index in edited {
                if let Some(node) = current.get(index) {
                    in_place[index] = same(index, node);
                }
            }
            in_place
        }
        None => map_roots(current, &same),
    };
    let mut by_id: Option<HashMap<&str, usize>> = None;
    current
        .iter()
        .zip(in_place)
        .enumerate()
        .map(|(index, (node, same))| {
            if same {
                return Some(index);
            }
            let by_id = by_id.get_or_insert_with(|| {
                previous
                    .iter()
                    .enumerate()
                    .map(|(index, old)| (old.id_str(), index))
                    .collect()
            });
            by_id
                .get(node.id_str())
                .copied()
                .filter(|&old| old != index && previous[old].as_ref() == node)
        })
        .collect()
}

type Test<'a> = &'a (dyn Fn(usize, &PenNode) -> bool + Sync);

#[cfg(target_arch = "wasm32")]
fn map_roots(roots: &[PenNode], test: Test<'_>) -> Vec<bool> {
    serial(0, roots, test)
}

#[cfg(not(target_arch = "wasm32"))]
fn map_roots(roots: &[PenNode], test: Test<'_>) -> Vec<bool> {
    /// Starting threads costs more than comparing a page smaller than this.
    const PARALLEL_NODES: usize = 20_000;
    const MAX_THREADS: usize = 6;

    let mut budget = PARALLEL_NODES;
    let threads = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(MAX_THREADS)
        .min(roots.len());
    if threads < 2 || !exceeds(roots, &mut budget) {
        return serial(0, roots, test);
    }
    let size = roots.len().div_ceil(threads);
    std::thread::scope(|scope| {
        let workers: Vec<_> = roots
            .chunks(size)
            .enumerate()
            .map(|(chunk, roots)| scope.spawn(move || serial(chunk * size, roots, test)))
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| match worker.join() {
                Ok(results) => results,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    })
}

fn serial(first: usize, roots: &[PenNode], test: Test<'_>) -> Vec<bool> {
    roots
        .iter()
        .enumerate()
        .map(|(index, node)| test(first + index, node))
        .collect()
}

/// Whether the tree holds more nodes than `budget`, stopping once it does.
#[cfg(not(target_arch = "wasm32"))]
fn exceeds(nodes: &[PenNode], budget: &mut usize) -> bool {
    if nodes.len() > *budget {
        return true;
    }
    *budget -= nodes.len();
    nodes
        .iter()
        .filter_map(|node| node.children())
        .any(|children| exceeds(children, budget))
}

#[cfg(test)]
#[path = "root_diff_tests.rs"]
mod tests;
