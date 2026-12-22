use crate::SceneBuildCache;
use op_editor_core::{EditorState, NodeId, PenNodeExt};

fn state(children: serde_json::Value) -> EditorState {
    let doc = serde_json::json!({
        "version": "1.1",
        "variables": {"ink": {"type": "color", "value": "#102030"}},
        "children": children,
    });
    EditorState::from_document(jian_ops_schema::load_str(&doc.to_string()).unwrap().value)
}

fn boards() -> serde_json::Value {
    let board = |id: &str, x: i32| {
        serde_json::json!({"type":"frame","id":id,"name":id,"x":x,"width":200,"height":120,
        "layout":"vertical","gap":4,"children":[
          {"type":"text","id":format!("{id}-t"),"content":"Title","fontSize":14,
           "fill":[{"type":"solid","color":"$ink"}]},
          {"type":"rectangle","id":format!("{id}-r"),"width":"fill_container","height":20}]})
    };
    serde_json::json!([board("a", 0), board("b", 300), board("c", 600)])
}

struct Fixture {
    state: EditorState,
    cache: SceneBuildCache,
    scene: jian_scene::layout_scene::LayoutScene,
}

impl Fixture {
    fn new(children: serde_json::Value) -> Self {
        let state = state(children);
        let mut cache = SceneBuildCache::new();
        let scene = cache.maybe_rebuild(&state).unwrap();
        Self {
            state,
            cache,
            scene,
        }
    }

    /// Refresh the way a host does. Returns the rebuilt roots, or `None` for
    /// a full build, and always checks the result against one.
    fn refresh(&mut self) -> Option<Vec<usize>> {
        let edit = self.cache.reconcile_edit(&self.state, &mut self.scene);
        if edit.is_none() {
            if let Some(scene) = self.cache.maybe_rebuild(&self.state) {
                self.scene = scene;
            }
        }
        let full = crate::editor_state_to_active_page_layout_scene(&self.state);
        assert_eq!(self.scene.pages, full.pages);
        assert!(self.cache.maybe_rebuild(&self.state).is_none());
        edit.map(|edit| edit.rebuilt)
    }

    fn select(&mut self, id: &str) {
        self.state.set_single_selection(NodeId::new(id));
    }
}

#[test]
fn edits_undo_and_restructuring_rebuild_only_their_roots() {
    let mut f = Fixture::new(boards());
    f.select("b-r");
    f.state.commit_history();
    assert!(f.state.set_selected_color(true, "#ff0000"));
    f.state.mark_document_changed();
    let untouched = f.scene.pages[0].children[2].id.as_ptr();
    assert_eq!(f.refresh(), Some(vec![1]));
    assert_eq!(f.scene.pages[0].children[2].id.as_ptr(), untouched);

    // A second edit without an undo entry of its own still has a base.
    assert!(f.state.set_selected_color(true, "#00ff00"));
    f.state.mark_document_changed();
    assert_eq!(f.refresh(), Some(vec![1]));

    assert!(f.state.undo());
    assert_eq!(f.refresh(), Some(vec![1]));
    assert!(f.state.redo());
    assert_eq!(f.refresh(), Some(vec![1]));

    f.state.commit_history();
    f.state.active_children_mut().swap(0, 2);
    f.state.mark_document_changed();
    assert_eq!(f.refresh(), Some(vec![]));
    f.state.commit_history();
    f.state.active_children_mut().remove(1);
    f.state.mark_document_changed();
    assert_eq!(f.refresh(), Some(vec![]));
    assert_eq!(f.scene.pages[0].children.len(), 2);
    assert!(f.state.undo());
    assert_eq!(f.refresh(), Some(vec![1]));
}

#[test]
fn a_run_of_edits_without_undo_entries_pays_for_one_full_build() {
    let mut f = Fixture::new(boards());
    f.select("c");
    for (step, expected) in [None, Some(vec![2]), Some(vec![2])].into_iter().enumerate() {
        assert!(f.state.translate_selected(1.0 + step as f64, 0.0));
        assert_eq!(f.refresh(), expected);
    }
}

#[test]
fn a_scene_the_host_already_shifted_is_relaid_even_when_the_document_returned() {
    let mut f = Fixture::new(boards());
    f.select("b");
    f.state.commit_history();
    f.state.mark_document_changed();
    f.refresh();
    let ids = ["b".to_string(), "c-r".to_string()];
    for dx in [40.0, -40.0] {
        let previous = f.state.document_revision();
        assert!(f.state.translate_selected(dx, 0.0));
        f.cache.note_translation(&f.state, previous, &ids);
    }
    // Only the first step reached the scene.
    f.scene.translate_nodes(&ids, 40.0, 0.0);
    assert_eq!(f.refresh(), Some(vec![1, 2]));
}

#[test]
fn reuse_instances_until_a_nested_or_missing_target_changes() {
    let mut children = boards();
    children[1]["children"] = serde_json::json!([
        {"type":"ref", "id":"inner", "ref":"a"},
        {"type":"ref", "id":"missing", "ref":"later"}
    ]);
    children.as_array_mut().unwrap().push(serde_json::json!({
        "type":"frame", "id":"wrapper", "width":200, "height":120,
        "children":[{"type":"ref", "id":"outer", "ref":"b"}]
    }));
    let mut fixture = Fixture::new(children);
    fixture.state.commit_history();
    fixture.state.active_children_mut()[2].base_mut().x = Some(202.);
    fixture.state.mark_document_changed();
    assert_eq!(fixture.refresh(), Some(vec![1, 2, 3]));
    fixture.state.active_children_mut()[2].base_mut().x = Some(204.);
    fixture.state.mark_document_changed();
    assert_eq!(fixture.refresh(), Some(vec![2]));
    fixture.state.active_children_mut()[0].base_mut().name = Some("changed".into());
    fixture.state.mark_document_changed();
    assert_eq!(fixture.refresh(), Some(vec![0, 1, 3]));
    fixture.state.active_children_mut()[2].base_mut().id = "later".into();
    fixture.state.mark_document_changed();
    assert_eq!(fixture.refresh(), Some(vec![1, 2, 3]));
    fixture.state.active_children_mut()[2].base_mut().id = "c".into();
    fixture.state.mark_document_changed();
    assert_eq!(fixture.refresh(), Some(vec![1, 2, 3]));
    fixture.cache.invalidate();
    assert_eq!(fixture.refresh(), None);
}

#[test]
fn variables_and_component_instances_reach_every_dependent_root() {
    let mut children = boards();
    children[0]["reusable"] = true.into();
    children
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!({"type":"ref","id":"use","ref":"a","x":900,"y":0}));
    let mut f = Fixture::new(children);
    f.select("a-r");
    f.state.commit_history();
    assert!(f.state.set_selected_color(true, "#ff0000"));
    f.state.mark_document_changed();
    // The instance follows its component although it did not change itself.
    assert_eq!(f.refresh(), Some(vec![0, 3]));

    f.state.commit_history();
    f.state.doc.variables = None;
    f.state.mark_document_changed();
    assert_eq!(f.refresh(), None);

    // An instance that lost its component leaves no scene node behind.
    f.state.commit_history();
    f.state.active_children_mut().remove(0);
    f.state.mark_document_changed();
    f.refresh();
    f.select("b");
    f.state.commit_history();
    f.state.active_children_mut()[0].base_mut().x = Some(44.0);
    f.state.mark_document_changed();
    f.refresh();
}

#[test]
fn an_edit_beside_an_instance_still_picks_up_its_changed_component() {
    let mut f = Fixture::new(serde_json::json!([
        {"type":"frame","id":"button","reusable":true,"width":80,"height":30,"layout":"none",
         "fill":[{"type":"solid","color":"#111111"}]},
        {"type":"frame","id":"page","x":200,"width":300,"height":200,"layout":"none",
         "clipContent":true,"children":[
            {"type":"ref","id":"use","ref":"button","x":10,"y":10},
            {"type":"rectangle","id":"mark","x":5,"y":90,"width":9,"height":9}]}
    ]));
    f.state.commit_history();
    f.select("button");
    assert!(f.state.set_selected_color(true, "#ff0000"));
    f.select("mark");
    assert!(f.state.translate_selected(3.0, 0.0));
    f.state.mark_document_changed();
    f.refresh();
}
