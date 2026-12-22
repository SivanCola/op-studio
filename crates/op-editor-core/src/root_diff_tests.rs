use super::unchanged_roots;
use jian_ops_schema::node::PenNode;
use std::sync::Arc;

fn board(id: usize, width: usize, children: usize) -> PenNode {
    let children: Vec<_> = (0..children)
        .map(|c| serde_json::json!({"type":"rectangle","id":format!("{id}-{c}"),"width":4,"height":4}))
        .collect();
    serde_json::from_value(serde_json::json!({
        "type":"frame","id":format!("b{id}"),"width":width,"height":10,"children":children
    }))
    .unwrap()
}

#[test]
fn edits_moves_and_insertions_are_told_apart() {
    let old: Vec<_> = (0..4).map(|i| Arc::new(board(i, 10, 2))).collect();
    let current = [
        board(0, 10, 2),
        board(9, 10, 2),
        board(1, 11, 2),
        board(3, 10, 2),
        board(2, 10, 2),
    ];
    assert_eq!(
        unchanged_roots(&current, &old),
        [Some(0), None, None, Some(3), Some(2)]
    );
    assert_eq!(unchanged_roots(&current[..1], &[]), [None]);
}

#[test]
fn a_page_large_enough_for_threads_keeps_its_order() {
    let old: Vec<_> = (0..23).map(|i| Arc::new(board(i, 10, 1000))).collect();
    let mut current: Vec<_> = old.iter().map(|node| node.as_ref().clone()).collect();
    current[17] = board(17, 99, 1000);
    let expected: Vec<_> = (0..23).map(|i| (i != 17).then_some(i)).collect();
    assert_eq!(unchanged_roots(&current, &old), expected);
}
