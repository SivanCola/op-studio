use super::{find_nodes, remove_nodes};
use crate::pen_node_ext::PenNodeExt;
use crate::walkers::{find_node, is_flow_child_of_flex};
use crate::{EditorState, NodeId};

fn state() -> EditorState {
    EditorState::from_document(
        jian_ops_schema::load_str(
            r#"{"version":"1.1","children":[
            {"type":"frame","id":"a","width":90,"height":90,"layout":"vertical","children":[
              {"type":"rectangle","id":"a1","width":2,"height":2},
              {"type":"frame","id":"a2","width":2,"height":2,"locked":true,"children":[
                {"type":"rectangle","id":"a3","x":1,"width":2,"height":2}]}]},
            {"type":"rectangle","id":"b","width":10,"height":10,"visible":false},
            {"type":"rectangle","id":"c","width":10,"height":10}]}"#,
        )
        .unwrap()
        .value,
    )
}

fn ids(names: &[&str]) -> Vec<NodeId> {
    names.iter().map(|name| NodeId::new(*name)).collect()
}

#[test]
fn a_batch_agrees_with_looking_each_id_up() {
    let state = state();
    let children = state.active_children();
    let all = ids(&["c", "a3", "nope", "a", "a1", "b", "a3", "a2"]);
    for wanted in [&all[..], &all[..3], &[]] {
        for (id, found) in wanted.iter().zip(find_nodes(children, wanted)) {
            let single = find_node(children, id);
            assert_eq!(found.map(|f| f.node.id_str()), single.map(|n| n.id_str()));
            assert_eq!(
                found.is_some_and(|f| f.flow_child),
                is_flow_child_of_flex(children, id)
            );
        }
        let one_by_one: Vec<_> = wanted
            .iter()
            .filter(|id| state.is_editable(id))
            .cloned()
            .collect();
        assert_eq!(state.editable_ids(wanted), one_by_one);
    }
    assert_eq!(state.freely_movable_ids(&all), ids(&["c", "a3", "a", "a3"]));
}

#[test]
fn removal_drops_roots_and_nested_nodes() {
    let mut children = state().active_children().to_vec();
    assert!(remove_nodes(&mut children, &["a3", "c"].into()));
    assert!(!remove_nodes(&mut children, &["a3", "c"].into()));
    assert_eq!(children.len(), 2);
    assert!(find_node(&children, &NodeId::new("a2")).is_some());
}
