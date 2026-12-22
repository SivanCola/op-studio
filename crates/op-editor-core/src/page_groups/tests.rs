use super::*;
use crate::test_support::state_with;
fn sample() -> EditorState {
    let mut state = state_with(vec![]);
    for _ in 0..4 {
        state.add_page().unwrap();
    }
    state
}
#[test]
fn temporary_navigation_does_not_write_preferences_or_reuse_removed_ids() {
    let mut state = sample();
    state.organize_pages(Change::Create("Search".into(), vec![0, 1]));
    let id = state.page_groups[0].id.clone();
    state.page_nav.collapsed.insert(id.clone());
    state.page_nav.remember();
    state.set_active_page(0);
    assert!(!state.page_nav.collapsed.contains(&id));
    let mut saved = String::new();
    state.sync_group_preferences(1, || None, |value| saved = value.into());
    assert!(saved.contains(&id));
    state.page_nav.collapsed.insert(id.clone());
    state.open_document_find();
    state.organize_pages(Change::Dissolve(id.clone()));
    state.close_document_find(true);
    assert!(!state.page_nav.collapsed.contains(&id));
}
#[test]
fn group_member_identity_is_checked_even_if_revision_has_not_changed() {
    let mut state = sample();
    state.organize_pages(Change::Create("Protected".into(), vec![0, 1]));
    let layout = Box::new(state.page_layout());
    let group = state.page_groups[0].id.clone();
    state.doc.pages.as_mut().unwrap().swap(1, 2);
    assert!(!state.apply(EditorCommand::OrganizePages {
        layout,
        change: Change::Delete(group)
    }));
    assert_eq!(state.page_count(), 5);
}
#[test]
fn empty_groups_reorder_without_creating_pages() {
    let mut state = state_with(vec![]);
    for name in ["one", "two"] {
        assert!(state.organize_pages(Change::Create(name.into(), vec![])));
    }
    assert!(state.doc.pages.is_none());
    let id = state.page_groups[1].id.clone();
    assert!(state.organize_pages(Change::Move(Entry::Group(id.clone()), Slot::Root(0))));
    assert_eq!(state.page_groups[0].empty_slot, Some(0));
    assert!(state.organize_pages(Change::Move(Entry::Page(0), Slot::Inside(id.clone(), 0))));
    assert_eq!(state.page_groups[0].page_ids, state.page_ids());
    assert!(!state.organize_pages(Change::Delete(id)));
    assert!(state.undo());
    assert!(state.doc.pages.is_none());
}
#[test]
fn group_pages_keep_identity_through_sort_delete_and_undo() {
    let mut state = sample();
    let ids = state.page_ids();
    state.set_active_page(3);
    assert!(state.organize_pages(Change::Create("A".into(), vec![3, 1])));
    let id = state.page_groups[0].id.clone();
    assert_eq!(state.page_ids()[2], ids[3]);
    assert_eq!(state.ui.active_page_index, 2);
    assert!(state.organize_pages(Change::Move(Entry::Group(id.clone()), Slot::Root(0))));
    assert_eq!(state.ui.active_page_index, 1);
    assert!(state.organize_pages(Change::Delete(id)));
    assert_eq!(state.page_count(), 3);
    assert_eq!(state.ui.active_page_index, 0);
    assert!(state.undo());
    assert_eq!(state.ui.active_page_index, 1);
    assert_eq!(
        state.page_groups[0].page_ids,
        [ids[1].clone(), ids[3].clone()]
    );
    assert!(state.redo());
    assert_eq!(state.page_count(), 3);
}
#[test]
fn move_duplicate_and_remove_do_not_discard_empty_groups() {
    let mut state = sample();
    assert!(state.organize_pages(Change::Create("A".into(), vec![0, 1])));
    assert!(state.duplicate_page(0).is_some());
    assert_eq!(state.page_groups[0].page_ids.len(), 3);
    assert!(state.reorder_page(4, 1));
    assert_eq!(state.page_groups[0].page_ids.len(), 4);
    for _ in 0..4 {
        assert!(state.remove_page(0));
    }
    assert_eq!(state.page_groups[0].empty_slot, Some(0));
    let id = state.page_groups[0].id.clone();
    assert!(state.organize_pages(Change::Add(Some(id.clone()))));
    assert_eq!(state.ui.active_page_index, 0);
    assert!(state.organize_pages(Change::Dissolve(id)));
    assert!(state.page_groups.is_empty());
    assert_eq!(state.page_count(), 3);
}
#[test]
fn page_group_prefs_are_local_and_scoped() {
    let mut state = sample();
    state.organize_pages(Change::Create("A".into(), vec![0, 1]));
    let id = state.page_groups[0].id.clone();
    state.page_nav.collapsed.insert(id.clone());
    state.page_nav.remember();
    let revision = state.document_revision();
    let mut saved = String::new();
    state.sync_group_preferences(11, || None, |json| saved = json.into());
    state.install_page_groups(state.page_groups.clone());
    state.sync_group_preferences(11, || Some(saved), |_| panic!());
    assert!(state.page_nav.collapsed.contains(&id));
    assert_eq!(revision, state.document_revision());
    state.replace_document((*state.doc).clone());
    assert!(state.page_nav.collapsed.is_empty());
    assert!(state.page_groups.is_empty());
}
#[test]
fn page_group_membership_preserves_ids_at_scale() {
    for total in [20, 100, 500] {
        let mut state = state_with(vec![]);
        state.add_page();
        let pages = state.doc.pages.as_mut().unwrap();
        let template = pages[0].clone();
        *pages = (0..total)
            .map(|index| {
                let mut page = template.clone();
                page.id = format!("page-{index}");
                page
            })
            .collect();
        state.ui.active_page_index = total - 1;
        let ids = state.page_ids();
        assert!(state.organize_pages(Change::Create(
            "Flights".into(),
            (0..total).rev().step_by(2).collect()
        )));
        assert!(!state.organize_pages(Change::Create(" flights ".into(), vec![])));
        let blocks = state.page_blocks();
        assert_eq!(blocks.len(), total / 2 + 1);
        assert_eq!(state.page_groups[0].page_ids.len(), total / 2);
        assert_eq!(state.page_ids()[state.ui.active_page_index], ids[total - 1]);
        assert!(state.undo());
        assert_eq!(state.page_ids(), ids);
    }
}
#[test]
fn invalid_and_noop_moves_create_no_history() {
    let mut state = sample();
    let revision = state.document_revision();
    assert!(!state.organize_pages(Change::Create(" ".into(), vec![0])));
    assert!(!state.organize_pages(Change::Move(Entry::Page(1), Slot::Root(2))));
    assert!(!state.organize_pages(Change::Move(Entry::Page(0), Slot::Inside("gone".into(), 0))));
    assert_eq!(state.document_revision(), revision);
}
