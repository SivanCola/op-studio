//! Pathological benchmarks for the structurally-shared undo history.
//!
//! No `criterion` dependency — each test measures wall time with
//! `Instant` and asserts a *relation* that holds with a comfortable
//! margin, plus a deterministic structural check (Arc-sharing counts)
//! that proves the memory behaviour independent of timing noise. The
//! four cases mirror the design's cost analysis:
//!
//!   1. many top-level nodes, one changed — sharing must reuse all but
//!      the changed subtree, and a re-capture of an UNCHANGED doc must
//!      beat a fresh (all-clone) capture;
//!   2. one huge top-level frame with a deep leaf changed early vs late
//!      — the frame is fresh, but shares every child list off the path;
//!   3. large reordered sibling lists — the id-map fallback must still
//!      recover full sharing despite the index fast path missing;
//!   4. a large component prototype changed — one fresh prototype, the
//!      rest shared.

#![cfg(test)]

use crate::components::{Component, ComponentLibrary};
use crate::history_snapshot::{SharedComponents, SharedDoc};
use crate::node_id::NodeId;
use crate::pen_node_ext::PenNodeExt;
use crate::test_support::{frame, rect, text};
use jian_ops_schema::node::PenNode;
use jian_ops_schema::PenDocument;
use std::sync::Arc;
use std::time::Instant;

fn empty_doc() -> PenDocument {
    PenDocument {
        version: "1.0.0".into(),
        name: None,
        themes: None,
        variables: None,
        pages: None,
        children: Vec::new(),
        format_version: None,
        id: None,
        app: None,
        routes: None,
        state: None,
        lifecycle: None,
        logic_modules: None,
        design_md: None,
        conversion: None,
        motion: None,
        comments: None,
        responsive: None,
    }
}

fn small_frame(i: usize) -> PenNode {
    frame(
        &format!("f{i}"),
        "F",
        0.0,
        0.0,
        100.0,
        80.0,
        vec![
            rect(&format!("f{i}_r"), "R", 0.0, 0.0, 10.0, 10.0),
            text(&format!("f{i}_t"), "T", 0.0, 20.0, 40.0, 12.0, "hi"),
        ],
    )
}

#[test]
fn bench_many_top_level_one_changed() {
    const N: usize = 1500;
    let mut doc = empty_doc();
    doc.children = (0..N).map(small_frame).collect();

    // Fresh capture (all Arcs allocated + all subtrees cloned).
    // Best of several runs each: two ~3 ms wall-clock timings on a shared CI
    // runner flip on scheduler noise (measured: reshare 3.1 ms vs fresh
    // 2.8 ms on macOS CI); the minimum is the stable estimate of the cost.
    const RUNS: usize = 5;
    let mut fresh = std::time::Duration::MAX;
    let mut snap1 = SharedDoc::capture(&doc, None);
    for _ in 0..RUNS {
        let t0 = Instant::now();
        snap1 = SharedDoc::capture(&doc, None);
        fresh = fresh.min(t0.elapsed());
    }

    // Re-capture with ZERO changes: only equality walks + Arc bumps, no
    // deep clones. Must reuse every Arc and beat the fresh capture.
    let mut reshare = std::time::Duration::MAX;
    let mut snap_same = SharedDoc::capture(&doc, Some(&snap1));
    for _ in 0..RUNS {
        let t1 = Instant::now();
        snap_same = SharedDoc::capture(&doc, Some(&snap1));
        reshare = reshare.min(t1.elapsed());
    }
    let shared_all = (0..N)
        .filter(|&i| Arc::ptr_eq(&snap1.root_children()[i], &snap_same.root_children()[i]))
        .count();
    assert_eq!(shared_all, N, "an unchanged re-capture shares every Arc");

    // Change one deep leaf, re-capture: exactly one fresh Arc.
    doc.children[N / 2].children_mut().unwrap()[0]
        .base_mut()
        .name = Some("changed".into());
    let snap2 = SharedDoc::capture(&doc, Some(&snap1));
    let shared = (0..N)
        .filter(|&i| Arc::ptr_eq(&snap1.root_children()[i], &snap2.root_children()[i]))
        .count();
    assert_eq!(shared, N - 1, "only the changed top-level subtree is fresh");

    eprintln!("bench_many_top_level: fresh={fresh:?} reshare(unchanged)={reshare:?}");
    assert!(
        reshare < fresh,
        "re-capturing an unchanged {N}-node doc (equality walk + Arc bumps) must beat a fresh all-clone capture: reshare={reshare:?} fresh={fresh:?}"
    );
}

#[test]
fn a_change_deep_in_one_huge_frame_keeps_the_rest_of_it_shared() {
    const N: usize = 4000;
    let mut doc = empty_doc();
    let sections = (0..N).map(small_frame).collect();
    doc.children = vec![frame("huge", "H", 0.0, 0.0, 1000.0, 1000.0, sections)];
    let before = SharedDoc::capture(&doc, None);
    let sections_of =
        |snapshot: &SharedDoc| snapshot.root_children()[0].children().unwrap().clone();

    for section in [0, N - 1] {
        let mut edited = doc.clone();
        let section = &mut edited.children[0].children_mut().unwrap()[section];
        section.children_mut().unwrap()[0].base_mut().name = Some("renamed".into());
        let after = SharedDoc::capture(&edited, Some(&before));
        assert!(!Arc::ptr_eq(
            &before.root_children()[0],
            &after.root_children()[0]
        ));
        let copied = sections_of(&before)
            .iter()
            .zip(&sections_of(&after))
            .filter(|(old, new)| match (old.children(), new.children()) {
                (Some(old), Some(new)) => !std::ptr::eq(old, new),
                _ => false,
            })
            .count();
        assert_eq!(copied, 1, "only the section above the leaf is copied");
        // Materialization is still lossless.
        assert_eq!(after.materialize(), edited);
    }
}

#[test]
fn bench_large_reordered_sibling_list() {
    const N: usize = 1200;
    let mut doc = empty_doc();
    doc.children = (0..N).map(small_frame).collect();
    let snap1 = SharedDoc::capture(&doc, None);

    // Reverse the sibling order: the index fast path misses on (almost)
    // every entry, so the id-map fallback must recover full sharing.
    doc.children.reverse();
    let t0 = Instant::now();
    let snap2 = SharedDoc::capture(&doc, Some(&snap1));
    let reorder = t0.elapsed();

    // Every entry is content-equal to some anchor entry (by id), so all
    // are shared despite the reorder.
    let mut shared = 0usize;
    for (i, node) in doc.children.iter().enumerate() {
        // snap2[i] corresponds to reversed node == snap1[N-1-i].
        let orig = &snap1.root_children()[N - 1 - i];
        if Arc::ptr_eq(orig, &snap2.root_children()[i]) {
            shared += 1;
        }
        assert_eq!(snap2.root_children()[i].id_str(), node.id_str());
    }
    eprintln!("bench_reorder: {N} nodes reordered, shared={shared}, t={reorder:?}");
    assert_eq!(
        shared, N,
        "the id-map fallback recovers full sharing under reorder"
    );
}

#[test]
fn bench_large_component_prototype_changed() {
    const N: usize = 400;
    let mut lib = ComponentLibrary::default();
    for i in 0..N {
        // Each prototype carries a chunky subtree.
        let root = frame(
            &format!("c{i}"),
            "Proto",
            0.0,
            0.0,
            200.0,
            200.0,
            (0..20)
                .map(|j| rect(&format!("c{i}_{j}"), "R", j as f64, 0.0, 5.0, 5.0))
                .collect(),
        );
        lib.insert(Component {
            id: NodeId::new(format!("c{i}")),
            name: format!("Proto{i}"),
            root,
        });
    }
    let snap1 = SharedComponents::capture(&lib, None);

    // Change one large prototype.
    lib.rename(&NodeId::new("c200"), "Renamed");
    let t0 = Instant::now();
    let snap2 = SharedComponents::capture(&lib, Some(&snap1));
    let dt = t0.elapsed();

    let shared = (0..N)
        .filter(|&i| Arc::ptr_eq(&snap1.components()[i], &snap2.components()[i]))
        .count();
    eprintln!("bench_component_proto: {N} protos, shared={shared}, t={dt:?}");
    assert_eq!(shared, N - 1, "only the changed prototype is re-allocated");
}
