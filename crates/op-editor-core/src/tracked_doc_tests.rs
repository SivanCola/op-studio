use super::{TrackedDoc, MAX_EDITS};
use crate::PenNodeExt;

fn doc() -> TrackedDoc {
    jian_ops_schema::load_str(
        r#"{"version":"1.1","children":[
        {"type":"rectangle","id":"a"},{"type":"rectangle","id":"b"}]}"#,
    )
    .unwrap()
    .value
    .into()
}

#[test]
fn root_edits_are_listed_and_any_other_access_forgets_them() {
    let mut doc = doc();
    let start = doc.epoch();
    assert_eq!(doc.roots_edited_since(start), Some(vec![]));
    for index in [1, 0, 1] {
        doc.root_mut((None, index)).unwrap().base_mut().x = Some(3.0);
    }
    assert_eq!(
        doc.roots_edited_since(start),
        Some(vec![(None, 0), (None, 1)])
    );
    let before_whole = doc.epoch();
    assert!(doc.root_mut((Some(0), 0)).is_none());
    assert_eq!(doc.epoch(), before_whole);
    doc.children.pop();
    assert_eq!(doc.roots_edited_since(start), None);
    assert_eq!(doc.roots_edited_since(before_whole), None);
}

#[test]
fn reading_keeps_the_epoch_and_diverging_clones_never_share_one() {
    let mut left = doc();
    let mut right = left.clone();
    let start = left.epoch();
    assert_eq!(left.children.len(), right.children.len());
    assert_eq!(left.epoch(), right.epoch());
    left.root_mut((None, 0)).unwrap().base_mut().x = Some(1.0);
    right.root_mut((None, 1)).unwrap().base_mut().x = Some(1.0);
    assert_ne!(left.epoch(), right.epoch());
    assert_eq!(left.roots_edited_since(right.epoch()), None);
    assert_eq!(left.roots_edited_since(start), Some(vec![(None, 0)]));
}

#[test]
fn a_long_run_of_edits_forgets_the_oldest() {
    let mut doc = doc();
    let start = doc.epoch();
    for _ in 0..MAX_EDITS {
        doc.root_mut((None, 0));
    }
    assert!(doc.roots_edited_since(start).is_some());
    doc.root_mut((None, 0));
    assert_eq!(doc.roots_edited_since(start), None);
}
