use super::*;
use crate::SceneBuildCache;
use op_editor_core::{EditorState, NodeId};
use serde_json::{json, Value};

/// A clipped board of positioned cards, some of them flowing their content.
fn board() -> Value {
    let card = |id: &str, x: i32, extra: Value| {
        let mut card = json!({"type":"frame","id":id,"name":"Card","x":x,"y":10,"width":100,
        "height":80,"clipContent":true,"layout":"none","opacity":0.5,"children":[
            {"type":"rectangle","id":format!("{id}-a"),"x":4.4,"y":5.3,"width":20,"height":10},
            {"type":"text","id":format!("{id}-b"),"x":8,"y":30,"content":"Label","fontSize":12},
            {"type":"ellipse","id":format!("{id}-c"),"x":60,"y":60,"width":90,"height":12}]});
        card.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        card
    };
    json!({"type":"frame","id":"board","x":33.3,"y":7,"width":400,"height":300,"layout":"none",
    "children":[
        card("plain", 0, json!({})),
        card("bare", 110, json!({"layout":null})),
        card("open", 220, json!({"clipContent":false})),
        {"type":"frame","id":"flow","x":0,"y":120,"width":300,"height":150,"clipContent":true,
         "layout":"vertical","gap":6,"alignItems":"center","children":[
            {"type":"text","id":"title","content":"Heading"},
            card("inner", 0, json!({"x":null,"y":null})),
            {"type":"rectangle","id":"bar","width":"fill_container","height":9}]}]})
}

struct Fixture {
    state: EditorState,
    cache: SceneBuildCache,
    scene: jian_scene::layout_scene::LayoutScene,
}

impl Fixture {
    fn new(root: Value) -> Self {
        let doc = json!({"version":"1.1","children":[root]}).to_string();
        let state = EditorState::from_document(jian_ops_schema::load_str(&doc).unwrap().value);
        let mut cache = SceneBuildCache::new();
        let scene = cache.maybe_rebuild(&state).unwrap();
        Self {
            state,
            cache,
            scene,
        }
    }

    /// Apply an edit, refresh, and compare with a full build. Returns the ids
    /// the plan would lay out again, `None` for the whole root.
    fn edit(&mut self, edit: impl FnOnce(&mut EditorState)) -> Option<Vec<String>> {
        let before = self.state.active_children()[0].clone();
        self.state.commit_history();
        edit(&mut self.state);
        self.state.mark_document_changed();
        let after = &self.state.active_children()[0];
        let authored = self.state.editor_ui.preserve_authored_geometry;
        let plan = SubtreePatch::plan(&before, after, &[], authored);
        let edit = self.cache.reconcile_edit(&self.state, &mut self.scene);
        assert_eq!(edit.map(|edit| edit.rebuilt), Some(vec![0]));
        let full = crate::editor_state_to_active_page_layout_scene(&self.state);
        assert_eq!(self.scene.pages, full.pages);
        let plan = plan?;
        let mut container = &plan.reduced;
        for &index in &plan.reduced_path {
            container = &container.children().unwrap()[index];
        }
        let nodes = container.children().unwrap().iter();
        Some(nodes.map(|node| node.id_str().to_string()).collect())
    }

    fn move_by(&mut self, ids: &[&str], dx: f64) -> Option<Vec<String>> {
        let ids: Vec<_> = ids.iter().map(|id| NodeId::new(*id)).collect();
        self.edit(|state| {
            for id in &ids {
                let base = state.node_mut(id).unwrap().base_mut();
                base.x = Some(base.x.unwrap_or(0.0) + dx);
            }
        })
    }
}

fn names(ids: &[&str]) -> Option<Vec<String>> {
    Some(ids.iter().map(|id| id.to_string()).collect())
}

#[test]
fn only_the_moved_nodes_of_a_fixed_board_are_laid_out() {
    let mut f = Fixture::new(board());
    assert_eq!(f.move_by(&["plain-a"], 1.25), names(&["plain-a"]));
    assert_eq!(
        f.move_by(&["plain-b", "plain-c"], -7.0),
        names(&["plain-b", "plain-c"])
    );
    assert_eq!(f.move_by(&["bare-b"], 3.0), names(&["bare-b"]));
    assert_eq!(f.move_by(&["open"], 3.0), names(&["open"]));
    assert_eq!(
        f.move_by(&["plain", "open"], 3.0),
        names(&["plain", "open"])
    );
    // Nested in a flowing parent: its position still comes from its siblings.
    assert_eq!(f.move_by(&["inner-c"], 2.5), names(&["inner-c"]));
    assert!(f.state.undo());
}

#[test]
fn edits_that_reach_further_lay_out_the_container_they_reach() {
    let mut f = Fixture::new(board());
    // An open container grows with its content.
    assert_eq!(f.move_by(&["open-c"], 40.0), names(&["open"]));
    // Two unrelated cards share only the board.
    assert_eq!(
        f.move_by(&["plain-a", "open-a"], 2.0),
        names(&["plain", "open"])
    );
    // A flowing child takes its siblings with it.
    let taller = f.edit(|state| {
        let title = state.node_mut(&NodeId::new("title")).unwrap();
        if let PenNode::Text(text) = title {
            text.font_size = Some(40.0.into());
        }
    });
    assert_eq!(taller, names(&["flow"]));
    // Leaving the flow changes where the siblings go.
    assert_eq!(f.move_by(&["inner"], 5.0), names(&["flow"]));
    // The board itself.
    assert_eq!(f.move_by(&["board"], 5.0), None);
    let grown = f.edit(|state| {
        let bare = state.node_mut(&NodeId::new("bare")).unwrap();
        bare.children_mut().unwrap().pop();
    });
    assert_eq!(grown, names(&["bare"]));
}

#[test]
fn a_repeated_id_or_a_renamed_child_gives_up_the_shortcut() {
    let mut root = board();
    root["children"][2]["children"][0]["id"] = json!("plain-a");
    let mut f = Fixture::new(root);
    assert_eq!(f.move_by(&["plain-a"], 6.0), None);

    let mut f = Fixture::new(board());
    let renamed = f.edit(|state| {
        let node = state.node_mut(&NodeId::new("plain-a")).unwrap();
        node.base_mut().name = Some("Border".into());
    });
    assert_eq!(renamed, names(&["plain"]));
}

#[test]
fn authored_geometry_needs_no_fixed_container() {
    let mut f = Fixture::new(board());
    f.state.editor_ui.preserve_authored_geometry = true;
    f.scene = f.cache.maybe_rebuild(&f.state).unwrap();
    assert_eq!(f.move_by(&["open-c"], 40.0), names(&["open-c"]));
    assert_eq!(f.move_by(&["title"], 4.0), names(&["title"]));
}

#[test]
fn nodes_the_host_already_moved_must_be_among_the_laid_out_ones() {
    let old: PenNode = serde_json::from_value(board()).unwrap();
    let mut new = old.clone();
    let card = &mut new.children_mut().unwrap()[0];
    card.children_mut().unwrap()[0].base_mut().x = Some(50.0);
    let plan = |moved: &str| SubtreePatch::plan(&old, &new, &[moved.to_string()], false);
    assert!(plan("plain-a").is_some());
    assert!(plan("elsewhere").is_some());
    assert!(plan("plain-b").is_none());
}

/// Every single-node edit of a varied board must equal a full layout.
#[test]
fn any_edit_of_any_node_matches_a_full_layout() {
    fn ids(node: &PenNode, out: &mut Vec<NodeId>) {
        out.push(NodeId::new(node.id_str()));
        for child in node.children().into_iter().flatten() {
            ids(child, out);
        }
    }
    let layouts = [
        json!("none"),
        json!(null),
        json!("vertical"),
        json!("horizontal"),
    ];
    for (layout, clip) in layouts
        .iter()
        .flat_map(|l| [(l, json!(true)), (l, json!(null))])
    {
        let mut root = board();
        root["layout"] = layout.clone();
        for card in root["children"].as_array_mut().unwrap() {
            card["layout"] = layout.clone();
            card["clipContent"] = clip.clone();
        }
        let mut f = Fixture::new(root);
        let mut all = Vec::new();
        ids(&f.state.active_children()[0], &mut all);
        for (step, id) in all.iter().enumerate() {
            f.edit(|state| {
                let node = state.node_mut(id).unwrap();
                match step % 4 {
                    0 => node.base_mut().x = Some(step as f64 * 3.7),
                    1 => node.base_mut().y = None,
                    2 => node.base_mut().rotation = Some(30.0),
                    _ => node.base_mut().opacity = Some(0.25.into()),
                }
            });
        }
    }
}
