//! Skip the layout-scene rebuild when its inputs are unchanged.
//!
//! [`editor_state_to_active_page_layout_scene`](crate::editor_state_to_active_page_layout_scene)
//! is a pure function of just the document, the authored-geometry latch, the
//! active page index, normal table reading posture, and the resolved variable table (which folds the active
//! theme and the transient fill / stroke ref caches). It drops every other piece
//! of editor state — selection, hover, chat, viewport, history. Yet the host
//! marks the scene dirty on nearly every interaction: hover (each mouse-move),
//! scroll / zoom, selection / marquee, caret + uncommitted-text drafts (each
//! keystroke), UI toggles, and streamed chat / codegen deltas.
//!
//! This cache holds compact identities for those inputs and skips the rebuild
//! when they still match. Document identity is the editor's
//! `(document_generation, document_revision)` pair, so a UI-only refresh is
//! `O(variables)` rather than cloning and comparing the entire node tree.

use jian_scene::layout_scene::LayoutScene;
use op_editor_core::scene_vars::VariableTable;

/// The inputs of the last layout-scene build, retained so an unchanged refresh
/// can skip the (taffy + reshape) rebuild.
#[derive(Default)]
pub struct SceneBuildCache {
    last: Option<BuiltInputs>,
    // The host has patched the live geometry of these nodes in place.
    // Reconcile the boards holding them from the canonical document on the
    // next dirty refresh.
    translation: Option<(Vec<String>, u64)>,
    /// Document roots behind the current scene, once an edit needed them.
    retained: Option<crate::scene_reconcile::RetainedRoots>,
    /// The last edit had nothing to compare against; keep the next build's
    /// roots so a run of edits without undo entries does not stay slow.
    retain_next: bool,
}

/// Every value `editor_state_to_active_page_layout_scene` reads off the
/// `EditorState`:
/// the document, the authored-geometry latch (preview toggles it, changing the
/// layout mode), the active page index, normal table posture, and the resolved variable table — which
/// folds the active theme plus the transient fill / stroke ref caches, i.e. all
/// the non-doc resolution inputs. Everything else on the state (selection /
/// chat / hover / viewport) is dropped by the builder.
#[derive(PartialEq)]
struct BuiltInputs {
    document_generation: u64,
    document_revision: u64,
    preserve_authored_geometry: bool,
    normal_table_view: bool,
    normal_presentation: bool,
    active_page_index: usize,
    var_table: VariableTable,
    /// Font-registry generation the scene was laid out against. A runtime
    /// font import/removal advances it without touching the document, so it
    /// must gate the rebuild — otherwise an already-open document keeps its
    /// stale (fallback-font) layout after an import.
    font_generation: u64,
}

impl BuiltInputs {
    fn new(state: &op_editor_core::EditorState) -> Self {
        Self {
            document_generation: state.document_generation(),
            document_revision: state.document_revision(),
            preserve_authored_geometry: state.editor_ui.preserve_authored_geometry,
            active_page_index: state.ui.active_page_index,
            normal_table_view: state.editor_ui.workspace.visible,
            normal_presentation: crate::editor_scene::normal_presentation(state),
            var_table: crate::editor_state_var_table(state),
            font_generation: crate::current_font_generation(),
        }
    }
}

impl SceneBuildCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Build a fresh [`LayoutScene`] only if the scene-relevant inputs (doc,
    /// active theme, active page) changed since the last build.
    ///
    /// Returns `Some(scene)` when a rebuild happened (the caller installs it),
    /// or `None` when the inputs are identical (the caller keeps its current
    /// scene).
    pub fn maybe_rebuild(&mut self, state: &op_editor_core::EditorState) -> Option<LayoutScene> {
        let inputs = BuiltInputs::new(state);
        if self.translation.take().is_none() && self.last.as_ref() == Some(&inputs) {
            return None;
        }
        let mut scene = crate::editor_state_to_active_page_layout_scene(state);
        scene.track_hit_reach();
        self.last = Some(inputs);
        self.retained = std::mem::take(&mut self.retain_next)
            .then(|| crate::scene_reconcile::RetainedRoots::capture(state));
        Some(scene)
    }

    /// Bring `scene` up to date with a document edit by laying out only the
    /// page roots it touched. Every root has its own layout engine, so the
    /// result equals a full build. Returns `None`, leaving `scene` alone, when
    /// that cannot be guaranteed; the caller then runs
    /// [`maybe_rebuild`](Self::maybe_rebuild).
    pub fn reconcile_edit(
        &mut self,
        state: &op_editor_core::EditorState,
        scene: &mut LayoutScene,
    ) -> Option<crate::SceneEdit> {
        let last = self.last.as_ref()?;
        let mut inputs = BuiltInputs::new(state);
        let revision = std::mem::replace(&mut inputs.document_revision, last.document_revision);
        if &inputs != last
            || (revision == last.document_revision && self.translation.is_none())
            || state.editor_ui.workspace.visible
        {
            return None;
        }
        let base = match self.retained.take() {
            Some(retained) => Some(retained),
            None => {
                crate::scene_reconcile::RetainedRoots::from_history(state, last.document_revision)
            }
        };
        let Some(base) = base else {
            self.retain_next = true;
            return None;
        };
        let moved = self.translation.as_ref().map(|(ids, _)| ids.as_slice());
        let (edit, retained) = crate::scene_reconcile::reconcile(
            state,
            scene,
            base,
            moved.unwrap_or_default(),
            &inputs.var_table,
        )?;
        scene.track_hit_reach();
        inputs.document_revision = revision;
        self.last = Some(inputs);
        self.translation = None;
        self.retained = Some(retained);
        Some(edit)
    }

    /// A 3D pose is stored solely in the model widget's string. Updating
    /// it cannot affect the rectangle's 2D layout. Decline if another edit
    /// intervened, the scene inputs changed, or a component could mirror it.
    pub fn reconcile_model_pose(
        &mut self,
        state: &op_editor_core::EditorState,
        scene: &mut LayoutScene,
    ) -> bool {
        use jian_scene::layout_scene::SceneNode;
        fn find_mut<'a>(nodes: &'a mut [SceneNode], id: &str) -> Option<&'a mut SceneNode> {
            for node in nodes {
                if node.id == id {
                    return Some(node);
                }
                if let Some(found) = find_mut(&mut node.children, id) {
                    return Some(found);
                }
            }
            None
        }
        let Some(last) = &self.last else { return false };
        let Some((id, raw)) = state.model_pose_since(last.document_revision) else {
            return false;
        };
        if self.translation.is_some()
            || state.editor_ui.workspace.visible
            || scene.active_page_index != state.ui.active_page_index
            || op_editor_core::ref_resolve::roots_have_refs(state.active_children())
        {
            return false;
        }
        let mut inputs = BuiltInputs::new(state);
        inputs.document_revision = last.document_revision;
        if &inputs != last {
            return false;
        }
        let Some(value) = scene
            .pages
            .get_mut(scene.active_page_index)
            .and_then(|page| find_mut(&mut page.children, id))
            .and_then(|node| node.widget.as_mut())
            .filter(|widget| widget.kind == "model3d")
            .and_then(|widget| widget.value_str.as_mut())
        else {
            return false;
        };
        raw.clone_into(value);
        self.retained = None;
        inputs.document_revision = state.document_revision();
        self.last = Some(inputs);
        true
    }

    /// Record an uninterrupted sequence of translations of the same nodes,
    /// already applied to the scene in place. Anything else forgets the build.
    pub fn note_translation(
        &mut self,
        state: &op_editor_core::EditorState,
        previous: u64,
        ids: &[String],
    ) {
        let Some(last) = &self.last else { return };
        let matches = match &self.translation {
            Some((moved, revision)) => moved == ids && *revision == previous,
            None => last.document_revision == previous,
        };
        if !matches
            || state.document_generation() != last.document_generation
            || state.ui.active_page_index != last.active_page_index
        {
            self.invalidate();
            return;
        }
        match &mut self.translation {
            Some((_, revision)) => *revision = state.document_revision(),
            None => self.translation = Some((ids.to_vec(), state.document_revision())),
        }
    }

    /// Each page root has its own layout engine. Rebuild just that root
    /// for ordinary boards, preserving exact layout rounding at release.
    /// Cross-board references, presentation snapshots and changes to other
    /// build inputs fall through to the regular full-scene path.
    pub fn reconcile_translation(
        &mut self,
        state: &op_editor_core::EditorState,
        scene: &mut LayoutScene,
    ) -> Option<usize> {
        use op_editor_core::PenNodeExt;
        let (ids, revision) = self.translation.as_ref()?;
        let [id] = ids.as_slice() else { return None };
        if *revision != state.document_revision() || state.editor_ui.workspace.visible {
            return None;
        }
        let last = self.last.as_ref()?;
        let mut inputs = BuiltInputs::new(state);
        inputs.document_revision = last.document_revision;
        if &inputs != last {
            return None;
        }
        let page = scene.pages.get_mut(scene.active_page_index)?;
        let roots = state.active_children();
        if roots.len() != page.children.len()
            || roots.len() < 2
            || op_editor_core::ref_resolve::roots_have_refs(roots)
        {
            return None;
        }
        let index = page
            .children
            .iter()
            .position(|root| root.find(id).is_some())?;
        let root = &roots[index];
        if root.id_str() != page.children[index].id {
            return None;
        }
        let one = std::slice::from_ref(root);
        if op_editor_core::variables_resolve::roots_have_tokens(one)
            || crate::table_default_snapshot::roots(one, &state.doc, false).is_some()
        {
            return None;
        }
        let payload = crate::adapter::pen_roots_to_page_payload(
            &page.id,
            &page.name,
            one,
            scene.active_page_index,
            inputs.preserve_authored_geometry,
        );
        page.children[index] = crate::layout_scene::node_payload_to_scene(
            payload.children.first()?,
            &inputs.var_table,
            1.0,
        );
        scene.track_hit_reach();
        inputs.document_revision = *revision;
        self.translation = None;
        if let Some(retained) = &mut self.retained {
            retained.replace(index, root);
        }
        self.last = Some(inputs);
        Some(index)
    }

    /// Forget the cached inputs so the next [`maybe_rebuild`](Self::maybe_rebuild)
    /// always rebuilds. Call when the host installs a scene through a path that
    /// bypasses this cache. Whole-state replacement paths must also call this:
    /// a fresh state may restart at the same generation/revision pair as the
    /// document it replaced even though its contents differ.
    pub fn invalidate(&mut self) {
        self.last = None;
        self.translation = None;
        self.retained = None;
        self.retain_next = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use op_editor_core::EditorState;

    fn state_with_rect(x: f64) -> EditorState {
        let doc = jian_ops_schema::load_str(&format!(
            r#"{{"version":"1.0.0","children":[
              {{"type":"rectangle","id":"r","name":"r","x":{x},"y":0,"width":40,"height":20}}
            ]}}"#
        ))
        .expect("fixture parses")
        .value;
        EditorState::from_document(doc)
    }

    #[test]
    fn first_build_returns_a_scene_then_unchanged_refreshes_are_skipped() {
        let mut cache = SceneBuildCache::new();
        let state = state_with_rect(0.0);

        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "first build must produce a scene"
        );
        assert!(
            cache.maybe_rebuild(&state).is_none(),
            "an identical refresh must skip the rebuild"
        );
        assert!(
            cache.maybe_rebuild(&state).is_none(),
            "still skipped on repeat"
        );
    }

    #[test]
    fn a_document_change_forces_a_rebuild() {
        let mut cache = SceneBuildCache::new();
        let a = state_with_rect(0.0);
        let mut b = state_with_rect(100.0); // node moved → different doc
        b.mark_document_changed();

        assert!(cache.maybe_rebuild(&a).is_some());
        assert!(cache.maybe_rebuild(&a).is_none());
        assert!(
            cache.maybe_rebuild(&b).is_some(),
            "a moved node must rebuild the scene"
        );
        assert!(cache.maybe_rebuild(&b).is_none());
    }

    #[test]
    fn active_page_and_theme_changes_force_a_rebuild() {
        let mut cache = SceneBuildCache::new();
        let mut state = state_with_rect(0.0);
        assert!(cache.maybe_rebuild(&state).is_some());
        assert!(cache.maybe_rebuild(&state).is_none());

        state.ui.active_page_index = state.ui.active_page_index.wrapping_add(1);
        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "an active-page switch must rebuild"
        );

        state.ui.active_page_index = state.ui.active_page_index.wrapping_sub(1);
        let _ = cache.maybe_rebuild(&state);
        state
            .ui
            .variables
            .active_theme
            .insert("mode".to_string(), "dark".to_string());
        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "an active-theme change must rebuild (it re-resolves token fills)"
        );
    }

    #[test]
    fn toggling_preserve_authored_geometry_forces_a_rebuild() {
        // Preview mode flips `preserve_authored_geometry`, which switches the
        // layout-resolution path — so it must rebuild even though the document,
        // theme, and page are unchanged.
        let mut cache = SceneBuildCache::new();
        let mut state = state_with_rect(0.0);
        assert!(cache.maybe_rebuild(&state).is_some());
        assert!(cache.maybe_rebuild(&state).is_none());

        state.editor_ui.preserve_authored_geometry = !state.editor_ui.preserve_authored_geometry;
        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "toggling preserve_authored_geometry must rebuild the scene"
        );
    }

    #[test]
    fn single_board_reconciliation_matches_full_layout_and_rejects_stale_inputs() {
        let doc = jian_ops_schema::load_str(
            r#"{"version":"1.1","children":[
            {"type":"frame","id":"board","width":360,"height":120,"layout":"none",
            "children":[{"type":"rectangle","id":"box","width":16,"height":20,"x":2,"y":4}]},
            {"type":"rectangle","id":"other","width":50,"height":30,"x":460}
        ]}"#,
        )
        .unwrap()
        .value;
        let mut state = EditorState::from_document(doc);
        state.set_single_selection(op_editor_core::NodeId::new("box"));
        let mut cache = SceneBuildCache::new();
        let mut scene = cache.maybe_rebuild(&state).unwrap();
        let translate = |cache: &mut SceneBuildCache, state: &mut EditorState| {
            let previous = state.document_revision();
            assert!(state.translate_selected(1.5, -2.25));
            let ids = [state.selection.anchor.as_str().to_string()];
            cache.note_translation(state, previous, &ids);
        };
        translate(&mut cache, &mut state);
        translate(&mut cache, &mut state);
        let untouched = scene.pages[0].children[1].id.as_ptr();
        assert_eq!(cache.reconcile_translation(&state, &mut scene), Some(0));
        assert_eq!(scene.pages[0].children[1].id.as_ptr(), untouched);
        assert_eq!(
            scene.pages[0].children,
            crate::editor_state_to_active_page_layout_scene(&state).pages[0].children
        );
        assert!(cache.maybe_rebuild(&state).is_none());
        translate(&mut cache, &mut state);
        state.mark_document_changed();
        assert_eq!(cache.reconcile_translation(&state, &mut scene), None);
        assert!(cache.maybe_rebuild(&state).is_some());
        translate(&mut cache, &mut state);
        state.editor_ui.preserve_authored_geometry = !state.editor_ui.preserve_authored_geometry;
        assert_eq!(cache.reconcile_translation(&state, &mut scene), None);
        assert!(cache.maybe_rebuild(&state).is_some());
    }

    #[test]
    fn a_pose_patch_matches_a_full_build_and_preserves_other_boards() {
        let mut state = state_with_rect(123.);
        let id = state
            .create_model_3d(op_editor_core::model3d::Model3d::default(), (400., 300.))
            .unwrap();
        let mut cache = SceneBuildCache::new();
        let mut scene = cache.maybe_rebuild(&state).unwrap();
        let untouched = scene.pages[0].children[1].id.as_ptr();
        let move_view = |state: &mut EditorState| {
            assert!(state.begin_model_orbit(id.clone(), [0., 0.], None, 0.));
            assert!(state.preview_model_orbit(20., 8.));
            assert!(state.finish_model_orbit());
        };
        move_view(&mut state);
        assert!(cache.reconcile_model_pose(&state, &mut scene));
        assert_eq!(untouched, scene.pages[0].children[1].id.as_ptr());
        assert_eq!(
            scene.pages,
            crate::editor_state_to_active_page_layout_scene(&state).pages
        );
        assert!(cache.maybe_rebuild(&state).is_none());
        move_view(&mut state);
        state.editor_ui.preserve_authored_geometry = !state.editor_ui.preserve_authored_geometry;
        assert!(!cache.reconcile_model_pose(&state, &mut scene));
        scene = cache.maybe_rebuild(&state).unwrap();
        move_view(&mut state);
        move_view(&mut state);
        assert!(!cache.reconcile_model_pose(&state, &mut scene));
        assert!(cache.maybe_rebuild(&state).is_some());
    }

    #[test]
    fn invalidate_forces_the_next_build() {
        let mut cache = SceneBuildCache::new();
        let state = state_with_rect(0.0);
        assert!(cache.maybe_rebuild(&state).is_some());
        assert!(cache.maybe_rebuild(&state).is_none());
        cache.invalidate();
        assert!(
            cache.maybe_rebuild(&state).is_some(),
            "invalidate must force the next rebuild"
        );
    }
}
