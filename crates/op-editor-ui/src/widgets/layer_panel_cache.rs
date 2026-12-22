//! Owner-scoped layer-row model cache shared by paint and host hit tests.
//!
//! `LayerPanel::from_editor` re-walks the whole active-page `PenNode`
//! tree and allocates ~4 `String`s per node EVERY frame, then
//! `layers_content_width` measures every label. Paint was already
//! virtualized (`visible_row_range`), but the DATA build was not — so
//! caret-blink / chat-streaming / cursor-coalescing repaints, which do
//! not touch the layer tree, still paid the full walk + measure.
//!
//! This caches the built row model (`pages` + `items` + both content
//! widths) in a thread-local single slot, keyed on the CHEAP inputs
//! that actually change the row set / labels:
//!
//! * `document_revision` — the monotonic content-revision counter on
//!   `EditorState`; ANY node id / name / kind / visibility / lock /
//!   children edit bumps it, so it stands in for a value-hash of the
//!   whole tree (page names live on the doc too, so they ride it).
//! * `active_page_index` — selects which page's children walk and which
//!   page row reads `active`.
//! * a fingerprint of the collapsed-layer set — collapse is stored on
//!   `editor_ui` (NOT the doc, so it never bumps the revision) and it
//!   changes BOTH the `collapsed` flag AND the flattened row set (a
//!   collapsed container hides its subtree).
//! * a fingerprint of the inline-rename draft — it rewrites the target
//!   row's label + `renaming` flag.
//!
//! ## Why selection / hover are DELIBERATELY absent from the key
//!
//! Selection and hover (`selection`, `hovered_layer_id`,
//! `hovered_page_index`) only tint / reveal affordances — they change no
//! label, depth, order, or content width. They are therefore stripped
//! from the cached `LayerItem` / `PageItem` entirely and applied by the
//! panel as a LIVE OVERLAY at paint / hit-test time (see
//! `LayerPanel::is_row_selected` / `is_row_hovered` / `is_page_hovered`).
//! Keeping them out of the key is what lets a selection-only or
//! hover-only change still hit the cache — the common case while the
//! user clicks around or sweeps the mouse over rows.
//!
//! ## Owner scoping (why, and how it differs from the transcript cache)
//!
//! The key uses a PER-DOCUMENT revision counter, not a global value
//! hash: two independent `EditorState`s each start at revision 0, so
//! host A (revision 3) and host B (revision 3) can carry DIFFERENT trees
//! under an IDENTICAL key. A single process-wide thread-local slot must
//! therefore never serve host B's rows to host A. Every persistent host
//! pulls ONE opaque `owner` id ([`next_owner`]) and passes it to the hot
//! (paint) resolve; the slot is served ONLY when `slot_owner == owner`
//! AND the key matches. Unlike the transcript cache — whose full
//! value-hash key lets it serve on key-match regardless of owner — this
//! cache makes owner part of the READ predicate.
//!
//! Owner ROTATION: page switches do NOT rotate — `active_page_index` is in
//! the key, so a switch invalidates via the key itself. WHOLE-DOCUMENT
//! replacements MUST rotate (hosts call `force_rotate_layer_panel_owner()`
//! at every open / new / import / live-sync / MCP-replace seam): a fresh
//! document restarts the revision counter at 0, so without rotation the
//! (revision, page) key can alias the previous document's rows. Beyond
//! that, the owner keeps two different panels (two hosts, or a host and a
//! unit test) that share a worker thread from cross-serving on a
//! coincidental revision-counter collision.
//!
//! [`UNOWNED`] (`0`) is the cache-BYPASS sentinel: `from_editor`
//! (primarily unit tests and one-off callers without a persistent host)
//! resolves under it and ALWAYS gets a fresh build that never reads or
//! writes the shared slot. Persistent hosts use one owned resolve for paint,
//! click, scroll, geometry, and accessibility so all hot paths share rows.
//!
//! Precedent: `ai_chat_transcript_cache.rs` (the owner-scoped
//! thread-local slot pattern) and `op-pen-loader/src/measure_cache.rs`.

use std::cell::{Cell, RefCell};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use op_editor_core::tracked_doc::DocEpoch;
use op_editor_core::ui_draft::LayerContextTarget;
use op_editor_core::EditorState;

use super::layer_panel::{LayerItem, PageItem};

/// Process-global allocator of opaque per-panel-instance owner ids. Each
/// persistent host pulls ONE id at construction and passes it to the hot
/// paint resolve, so the single thread-local slot is scoped to whichever
/// panel last owned it. `0` is the [`UNOWNED`] bypass sentinel, so the
/// counter starts at `1` and never hands it out.
static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

/// Cache-bypass sentinel. A resolve under this owner ALWAYS builds fresh
/// and never touches the shared slot — used by `from_editor` (primarily unit
/// tests and one-off callers without a persistent owner).
pub(crate) const UNOWNED: u64 = 0;

/// Allocate a fresh, process-unique panel-owner id. Hosts allocate one at
/// construction and REALLOCATE after every whole-document replacement
/// (`force_rotate_layer_panel_owner`); an id is stable only between
/// replacements.
pub(crate) fn next_owner() -> u64 {
    NEXT_OWNER.fetch_add(1, Ordering::Relaxed)
}

/// The cached, styling-neutral row model. `pages` / `items` are held
/// behind `Rc` so a cache hit clones them with two refcount bumps and
/// zero per-row `String` allocation. Selection / hover are NOT baked in
/// (see the module docs) — the panel overlays them live.
pub(crate) struct CachedLayerRows {
    pub pages: Rc<Vec<PageItem>>,
    pub items: Rc<Vec<LayerItem>>,
    pub pages_content_width: f32,
    pub layers_content_width: f32,
    /// Row of each page root in `items`.
    pub root_rows: Vec<usize>,
}

/// Identity of a cached build. Selection / hover are intentionally
/// absent (they are a live paint-time overlay, never a rebuild trigger).
#[derive(Clone, Copy, PartialEq)]
struct LayerRowKey {
    revision: u64,
    active_page_index: usize,
    collapsed_fp: u64,
    group_fp: u64,
    rename_fp: u64,
    touch_density: bool,
}

impl LayerRowKey {
    fn new(state: &EditorState) -> Self {
        Self {
            revision: state.document_revision(),
            active_page_index: state.ui.active_page_index,
            collapsed_fp: collapsed_fingerprint(state),
            group_fp: state.page_nav.collapsed.iter().fold(0u64, |acc, id| {
                let mut hash = DefaultHasher::new();
                id.hash(&mut hash);
                acc.wrapping_add(hash.finish())
            }),
            rename_fp: rename_fingerprint(state),
            touch_density: state.editor_ui.touch_chrome(),
        }
    }
}

/// Order-independent fingerprint of the collapsed-layer set. `HashSet`
/// iteration order is unspecified, so the per-element hashes are combined
/// commutatively (wrapping add) and mixed with the set length; distinct
/// ids produce distinct 64-bit hashes, so this identifies the set.
fn collapsed_fingerprint(state: &EditorState) -> u64 {
    let collapsed = &state.editor_ui.collapsed_layers;
    let mut acc: u64 = 0;
    for id in collapsed {
        let mut h = DefaultHasher::new();
        id.hash(&mut h);
        acc = acc.wrapping_add(h.finish());
    }
    let mut h = DefaultHasher::new();
    collapsed.len().hash(&mut h);
    acc.hash(&mut h);
    h.finish()
}

/// Fingerprint of the inline-rename draft — its target plus the current
/// draft text (which becomes the target row's label). The caret /
/// selection inside the input are NOT hashed: they never change the row
/// model (the panel clones the live `TextInputState` for the rename
/// caret every frame, outside the cache).
fn rename_fingerprint(state: &EditorState) -> u64 {
    let mut h = DefaultHasher::new();
    match state.ui.layer_rename.as_ref() {
        None => 0u8.hash(&mut h),
        Some(rename) => {
            1u8.hash(&mut h);
            match &rename.target {
                LayerContextTarget::Layer(id) => {
                    0u8.hash(&mut h);
                    id.hash(&mut h);
                }
                LayerContextTarget::Page(i) => {
                    1u8.hash(&mut h);
                    i.hash(&mut h);
                }
            }
            rename.input.text().hash(&mut h);
        }
    }
    h.finish()
}

/// Owner, key, the document content the rows were last checked against, rows.
type CacheSlot = (u64, LayerRowKey, DocEpoch, Rc<CachedLayerRows>);

thread_local! {
    /// The single row-model slot, tagged with the `owner` of whichever
    /// panel last resolved it. Served only to that same owner on a key
    /// match; every other resolve rebuilds (and re-stamps the slot).
    static CACHE: RefCell<Option<CacheSlot>> =
        const { RefCell::new(None) };
    /// Observable rebuild counter — increments only when a fresh build
    /// runs. Lets tests prove a cache hit does not recompute.
    static BUILD_COUNT: Cell<u64> = const { Cell::new(0) };
}

impl super::layer_panel::LayerPanel {
    /// A pure translation leaves labels, order and indentation intact.
    /// Only advance the exact cache entry that preceded this edit. All
    /// non-revision inputs are still checked on the next resolve.
    pub fn note_translation(owner: u64, previous: u64, current: u64) {
        CACHE.with(|slot| {
            if let Some((cached_owner, key, ..)) = slot.borrow_mut().as_mut() {
                if *cached_owner == owner && key.revision == previous {
                    key.revision = current;
                }
            }
        });
    }
}

/// Whether the document still produces `rows`, built from its content at
/// `epoch`. Only the roots edited since need looking at, when they are known.
fn rows_unchanged(state: &EditorState, epoch: DocEpoch, rows: &CachedLayerRows) -> bool {
    use super::layer_panel_walkers::{pages_from_state, rows_unchanged, RenameView, WalkCx};
    if pages_from_state(state, &RenameView::default()) != *rows.pages {
        return false;
    }
    let roots = state.active_children();
    let cx = WalkCx::from_state(state);
    match state.page_roots_edited_since(epoch) {
        Some(edited) if roots.len() == rows.root_rows.len() => edited.into_iter().all(|index| {
            let end = rows.root_rows.get(index + 1).copied();
            let row_range = rows.root_rows[index]..end.unwrap_or(rows.items.len());
            rows_unchanged(&roots[index..=index], &cx, &rows.items[row_range])
        }),
        _ => rows_unchanged(roots, &cx, &rows.items),
    }
}

/// Owner-scoped resolve. When `owner` is [`UNOWNED`] the shared slot is
/// bypassed entirely (always a fresh build, no read, no write). For a
/// real owner the slot is served ONLY when both the owner AND the key
/// match; otherwise `build` runs and its result is stored under `owner`.
/// `build` runs while no cache borrow is held.
pub(crate) fn resolve_owned(
    owner: u64,
    state: &EditorState,
    build: impl FnOnce(Option<Rc<CachedLayerRows>>) -> CachedLayerRows,
) -> Rc<CachedLayerRows> {
    if owner == UNOWNED {
        // Bypass: a fresh build that never reads or writes the shared
        // slot, so it can never cross-pair with an owned panel's rows.
        return Rc::new(build(None));
    }
    let key = LayerRowKey::new(state);
    // Fast path: same owner AND same key → clone the Rc out (the borrow
    // is dropped before `build` could ever run).
    let hit = CACHE.with(|cell| {
        let mut slot = cell.borrow_mut();
        let (slot_owner, slot_key, slot_epoch, rows) = slot.as_mut()?;
        if *slot_owner != owner {
            return None;
        }
        // A committed pose does not rename, reorder, hide or lock parts.
        // Keep all the other row inputs in the equality check below.
        if slot_key.revision != key.revision && state.model_pose_since(slot_key.revision).is_some()
        {
            slot_key.revision = key.revision;
        }
        // Nudging, recolouring or resizing leaves every row as it was, and
        // checking that is far cheaper than building the rows again.
        if slot_key.revision != key.revision
            && state.ui.layer_rename.is_none()
            && *slot_key
                == (LayerRowKey {
                    revision: slot_key.revision,
                    ..key
                })
            && rows_unchanged(state, *slot_epoch, rows)
        {
            slot_key.revision = key.revision;
            *slot_epoch = state.doc.epoch();
        }
        (*slot_key == key).then(|| rows.clone())
    });
    if let Some(rows) = hit {
        return rows;
    }
    let reusable = CACHE.with(|cell| {
        let cache = cell.borrow();
        let (previous_owner, previous_key, _, rows) = cache.as_ref()?;
        let candidate = LayerRowKey {
            group_fp: key.group_fp,
            ..*previous_key
        };
        (*previous_owner == owner && candidate == key).then(|| rows.clone())
    });
    let built = Rc::new(build(reusable));
    BUILD_COUNT.with(|c| c.set(c.get() + 1));
    CACHE.with(|cell| {
        *cell.borrow_mut() = Some((owner, key, state.doc.epoch(), built.clone()));
    });
    built
}

/// Number of fresh row-model builds performed so far on this thread — a
/// monotonic counter used by tests to assert cache hits do not recompute.
#[cfg(test)]
pub(crate) fn layer_row_build_count() -> u64 {
    BUILD_COUNT.with(Cell::get)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::LayerPanel;
    use op_editor_core::model3d::Model3d;

    #[test]
    fn rows_survive_edits_they_do_not_show_and_follow_the_ones_they_do() {
        use op_editor_core::{NodeId, PenNodeExt};
        let doc = jian_ops_schema::load_str(
            r#"{"version":"1.1","children":[
            {"type":"frame","id":"a","name":"A","width":90,"height":90,"children":[
              {"type":"rectangle","id":"a1","width":2,"height":2},
              {"type":"text","id":"a2","name":"T","content":"x"}]},
            {"type":"rectangle","id":"b","width":10,"height":10}]}"#,
        )
        .unwrap()
        .value;
        let mut state = EditorState::from_document(doc);
        let owner = next_owner();
        let mut rows = LayerPanel::from_editor_owned(&state, owner).items;
        state.set_single_selection(NodeId::new("a1"));
        let mut check = |state: &EditorState, reused: bool| {
            let next = LayerPanel::from_editor_owned(state, owner).items;
            assert_eq!(Rc::ptr_eq(&rows, &next), reused);
            let fresh = LayerPanel::from_editor(state).items;
            assert_eq!(format!("{next:?}"), format!("{fresh:?}"));
            rows = next;
        };
        state.commit_history();
        assert!(state.translate_selected(4.0, 0.0));
        check(&state, true);
        assert!(state.set_selected_color(true, "#ff0000"));
        state.mark_document_changed();
        check(&state, true);
        type Edit = fn(&mut EditorState);
        let edits: [Edit; 5] = [
            |state| state.active_children_mut()[1].base_mut().name = Some("B".into()),
            |state| state.active_children_mut()[0].base_mut().locked = Some(true),
            |state| state.active_children_mut().swap(0, 1),
            |state| state.active_children_mut().truncate(1),
            |state| {
                state.editor_ui.collapsed_layers.insert(NodeId::new("b"));
            },
        ];
        for edit in edits {
            edit(&mut state);
            state.mark_document_changed();
            check(&state, false);
        }
        assert!(state.undo());
        check(&state, false);
    }

    #[test]
    fn only_pose_changes_can_reuse_the_previous_3d_layer_rows() {
        let mut state = EditorState::starter();
        let id = state
            .create_model_3d(Model3d::default(), (200., 200.))
            .unwrap();
        let owner = next_owner();
        let before = LayerPanel::from_editor_owned(&state, owner);
        assert!(state.begin_model_orbit(id, [0., 0.], None, 0.));
        assert!(state.preview_model_orbit(30., 20.));
        assert!(state.finish_model_orbit());
        let after = LayerPanel::from_editor_owned(&state, owner);
        assert!(Rc::ptr_eq(&before.items, &after.items));
        state.mark_document_changed();
        let edited = LayerPanel::from_editor_owned(&state, owner);
        assert!(!Rc::ptr_eq(&edited.items, &after.items));
    }
}
