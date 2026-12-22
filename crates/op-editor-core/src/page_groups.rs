#[cfg(test)]
mod tests;
use crate::{CollabEditSource, EditorCommand, EditorState};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasher;

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PageGroup {
    pub id: String,
    pub name: String,
    pub page_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub empty_slot: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Entry {
    Page(usize),
    Group(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    Root(usize),
    Inside(String, usize),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageLayout {
    revision: u64,
    pages: Vec<String>,
    groups: Vec<PageGroup>,
}

impl PageLayout {
    pub fn matches(&self, state: &EditorState) -> bool {
        self.revision == state.document_revision()
            && self.groups == state.page_groups
            && self.pages.iter().map(String::as_str).eq(state
                .doc
                .pages
                .iter()
                .flatten()
                .map(|page| page.id.as_str()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Create(String, Vec<usize>),
    Rename(String, String),
    Append(String, Vec<usize>),
    Move(Entry, Slot),
    MovePages(Vec<usize>, Slot),
    Dissolve(String),
    Delete(String),
    Add(Option<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub group: Option<String>,
    pub pages: Vec<usize>,
}

impl Block {
    fn single(index: usize) -> Self {
        Self {
            group: None,
            pages: vec![index],
        }
    }
}

pub fn normalize(groups: Vec<PageGroup>, ids: &[String]) -> Vec<PageGroup> {
    let positions: HashMap<_, _> = ids
        .iter()
        .enumerate()
        .map(|(index, id)| (id, index))
        .collect();
    let mut taken = HashSet::new();
    let mut used = HashSet::new();
    groups
        .into_iter()
        .filter_map(|mut group| {
            if group.id.trim().is_empty()
                || group.name.trim().is_empty()
                || !used.insert(group.id.clone())
            {
                return None;
            }
            group.page_ids.retain(|id| positions.contains_key(id));
            if group.page_ids.is_empty() {
                return Some(group);
            }
            group.page_ids.sort_by_key(|id| positions[id]);
            let first = positions[&group.page_ids[0]];
            if group
                .page_ids
                .iter()
                .enumerate()
                .any(|(offset, id)| positions[id] != first + offset || taken.contains(id))
            {
                return None;
            }
            group.empty_slot = None;
            taken.extend(group.page_ids.iter().cloned());
            Some(group)
        })
        .collect()
}

impl EditorState {
    pub(crate) fn page_index_for_group(&self, id: &str) -> Option<usize> {
        match self.doc.pages.as_deref() {
            None | Some([]) => (id == "0").then_some(0),
            Some(pages) => pages.iter().position(|page| page.id == id),
        }
    }
    pub fn page_layout(&self) -> PageLayout {
        PageLayout {
            revision: self.document_revision(),
            pages: self.page_ids(),
            groups: self.page_groups.clone(),
        }
    }
    pub fn navigation_open(&self) -> bool {
        self.find.is_some() || self.page_nav.dialog.is_some()
    }
    pub fn reveal_group_page(&mut self, index: usize) {
        if let Some(group) = self.group_at_page(index).map(|group| group.id.clone()) {
            self.page_nav.collapsed.remove(&group);
        }
        self.page_nav.reveal = Some(Entry::Page(index));
    }
    pub fn can_organize_pages(&self) -> bool {
        self.preserved_page_groups.is_none()
            && !self.editor_ui.preview.mode
            && self
                .editor_ui
                .collab
                .gate(
                    EditorCommand::DeletePage { index: 0 }.collab_gate_action(),
                    CollabEditSource::User,
                )
                .is_ok()
    }
    pub fn page_group(&self, id: &str) -> Option<&PageGroup> {
        self.page_groups.iter().find(|group| group.id == id)
    }
    pub fn group_at_page(&self, index: usize) -> Option<&PageGroup> {
        let page = self.doc.pages.as_ref()?.get(index)?;
        self.page_groups
            .iter()
            .find(|group| group.page_ids.contains(&page.id))
    }
    pub fn serialized_page_groups(&self) -> serde_json::Value {
        if let Some(raw) = &self.preserved_page_groups {
            return raw.clone();
        }
        if self.page_groups.is_empty() {
            return serde_json::Value::Null;
        }
        serde_json::json!(self.page_groups)
    }
    pub fn load_page_groups(&mut self, raw: serde_json::Value) {
        let groups: Vec<PageGroup> = raw
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|row| serde_json::from_value(row.clone()).ok())
            .collect();
        let valid = raw.is_null()
            || raw
                .as_array()
                .is_some_and(|rows| rows.len() == groups.len());
        let normalized = normalize(groups.clone(), &self.page_ids());
        let mut names = HashSet::new();
        let ambiguous = groups.iter().any(|group| {
            !names.insert(group.name.trim().to_lowercase())
                || group
                    .empty_slot
                    .is_some_and(|slot| slot > self.page_count())
        });
        self.preserved_page_groups = (!valid || groups != normalized || ambiguous).then_some(raw);
        self.page_groups = normalized;
        self.page_nav = Default::default();
        if self.preserved_page_groups.is_some() {
            self.page_nav.show_group_warning = true;
            eprintln!("Invalid or unsupported editorMeta.pageGroups: retaining original metadata, group editing disabled");
        }
    }
    pub fn install_page_groups(&mut self, groups: Vec<PageGroup>) {
        self.preserved_page_groups = None;
        self.page_groups = normalize(groups, &self.page_ids());
        self.page_nav = Default::default();
    }
    fn page_ids(&self) -> Vec<String> {
        self.doc
            .pages
            .iter()
            .flatten()
            .map(|page| page.id.clone())
            .collect()
    }
    pub fn page_blocks(&self) -> Vec<Block> {
        let mut empty: HashMap<usize, Vec<Block>> = HashMap::new();
        let mut starts = HashMap::new();
        let mut count = self.page_count();
        for group in &self.page_groups {
            if let Some(first) = group.page_ids.first() {
                starts.insert(first, group);
                count = count.saturating_sub(group.page_ids.len() - 1);
            }
        }
        for group in &self.page_groups {
            if group.page_ids.is_empty() {
                empty
                    .entry(group.empty_slot.unwrap_or(count).min(count))
                    .or_default()
                    .push(Block {
                        group: Some(group.id.clone()),
                        pages: vec![],
                    });
            }
        }
        let mut blocks = Vec::new();
        let mut index = 0;
        let mut slot = 0;
        let total = self.page_count();
        while index < total {
            blocks.extend(empty.remove(&slot).unwrap_or_default());
            let group = self
                .doc
                .pages
                .as_ref()
                .and_then(|pages| pages.get(index))
                .and_then(|page| starts.get(&page.id));
            if let Some(group) = group.filter(|group| {
                self.doc.pages.as_ref().is_some_and(|pages| {
                    group.page_ids.iter().enumerate().all(|(offset, id)| {
                        pages.get(index + offset).is_some_and(|page| page.id == *id)
                    })
                })
            }) {
                let end = index + group.page_ids.len();
                blocks.push(Block {
                    group: Some(group.id.clone()),
                    pages: (index..end).collect(),
                });
                index = end;
            } else {
                blocks.push(Block::single(index));
                index += 1;
            }
            slot += 1;
        }
        blocks.extend(empty.remove(&slot).unwrap_or_default());
        blocks
    }
    pub fn valid_group_name(&self, name: &str, except: Option<&str>) -> bool {
        let name = name.trim();
        !name.is_empty()
            && !name.contains(['\n', '\r'])
            && !self.page_groups.iter().any(|group| {
                Some(group.id.as_str()) != except
                    && group.name.to_lowercase() == name.to_lowercase()
            })
    }
    pub fn organize_pages(&mut self, change: Change) -> bool {
        if !self.can_organize_pages() {
            return false;
        }
        let snapshot = self.snapshot_for_history();
        if !self.apply_page_change(change) {
            return false;
        }
        self.history_push_past(snapshot);
        true
    }
    pub(crate) fn apply_page_change(&mut self, change: Change) -> bool {
        if !self.can_organize_pages() {
            return false;
        }
        let mut blocks = self.page_blocks();
        let original = blocks.clone();
        let mut groups = self.page_groups.clone();
        let mut reveal = None;
        match change {
            Change::Create(name, mut selected) => {
                if !self.valid_group_name(&name, None) {
                    return false;
                }
                selected.sort_unstable();
                selected.dedup();
                let first = selected.first().copied();
                let selected_set: HashSet<_> = selected.iter().copied().collect();
                let position = blocks
                    .iter()
                    .position(|block| block.pages.first().copied() == first && first.is_some())
                    .unwrap_or(blocks.len());
                blocks.retain(|block| {
                    block.group.is_some() || !selected_set.contains(&block.pages[0])
                });
                if blocks.len() + selected.len() != original.len() {
                    return false;
                }
                if !selected.is_empty() && !self.ensure_group_page_ids() {
                    return false;
                }
                let random = std::collections::hash_map::RandomState::new();
                let id = (0u64..)
                    .map(|salt| {
                        format!(
                            "pg-{:016x}",
                            random.hash_one((&name, salt, self.document_revision()))
                        )
                    })
                    .find(|id| self.page_group(id).is_none())
                    .unwrap();
                groups.push(PageGroup {
                    id: id.clone(),
                    name: name.trim().to_owned(),
                    ..Default::default()
                });
                reveal = Some(id.clone());
                blocks.insert(
                    position,
                    Block {
                        group: Some(id),
                        pages: selected,
                    },
                );
            }
            Change::Rename(id, name) => {
                if !self.valid_group_name(&name, Some(&id)) {
                    return false;
                }
                let Some(group) = self.page_groups.iter_mut().find(|group| group.id == id) else {
                    return false;
                };
                if group.name == name.trim() {
                    return false;
                }
                group.name = name.trim().to_owned();
                return true;
            }
            Change::Append(id, mut selected) => {
                if self.page_group(&id).is_none() || selected.is_empty() {
                    return false;
                }
                selected.sort_unstable();
                selected.dedup();
                let selected_set: HashSet<_> = selected.iter().copied().collect();
                blocks.retain(|block| {
                    block.group.is_some() || !selected_set.contains(&block.pages[0])
                });
                if blocks.len() + selected.len() != original.len() || !self.ensure_group_page_ids()
                {
                    return false;
                }
                let Some(target) = group_position(&blocks, &id) else {
                    return false;
                };
                blocks[target].pages.extend(selected);
            }
            Change::MovePages(mut selected, target) => {
                selected.sort_unstable();
                let set: HashSet<_> = selected.iter().copied().collect();
                if set.is_empty()
                    || set.len() != selected.len()
                    || selected
                        .last()
                        .is_some_and(|index| *index >= self.page_count())
                {
                    return false;
                }
                blocks.retain_mut(|block| {
                    block.pages.retain(|index| !set.contains(index));
                    block.group.is_some() || !block.pages.is_empty()
                });
                match target {
                    Slot::Root(at) if at <= blocks.len() => {
                        blocks.splice(at..at, selected.into_iter().map(Block::single));
                    }
                    Slot::Inside(id, at) => {
                        let Some(position) = group_position(&blocks, &id) else {
                            return false;
                        };
                        let pages = &mut blocks[position].pages;
                        if at > pages.len() || !self.ensure_group_page_ids() {
                            return false;
                        }
                        pages.splice(at..at, selected);
                    }
                    _ => return false,
                }
                if blocks == original {
                    return false;
                }
            }
            Change::Move(entry, target) => {
                if !move_entry(&mut blocks, entry, target) || blocks == original {
                    return false;
                }
                if blocks
                    .iter()
                    .any(|block| block.group.is_some() && !block.pages.is_empty())
                    && !self.ensure_group_page_ids()
                {
                    return false;
                }
            }
            Change::Dissolve(id) => {
                let Some(position) = group_position(&blocks, &id) else {
                    return false;
                };
                let block = blocks.remove(position);
                blocks.splice(
                    position..position,
                    block.pages.into_iter().map(Block::single),
                );
            }
            Change::Delete(id) => {
                let Some(position) = group_position(&blocks, &id) else {
                    return false;
                };
                let members = &blocks[position].pages;
                if members.len() >= self.page_count()
                    || members.len() != self.page_group(&id).unwrap().page_ids.len()
                    || members.iter().any(|index| !self.can_remove_page(*index))
                {
                    return false;
                }
                blocks.remove(position);
            }
            Change::Add(group) => {
                let position = group.as_ref().and_then(|id| group_position(&blocks, id));
                if group.is_some() && position.is_none() {
                    return false;
                }
                let Some(index) = self.add_page() else {
                    return false;
                };
                if let Some(position) = position {
                    blocks[position].pages.push(index);
                    reveal = group;
                } else {
                    blocks.push(Block::single(index));
                }
            }
        }
        self.commit_blocks(blocks, groups);
        if let Some(id) = reveal {
            self.page_nav.collapsed.remove(&id);
            self.page_nav.reveal = Some(Entry::Group(id));
        }
        true
    }
    fn commit_blocks(&mut self, blocks: Vec<Block>, groups: Vec<PageGroup>) {
        let mut groups: HashMap<_, _> = groups
            .into_iter()
            .map(|group| (group.id.clone(), group))
            .collect();
        let ids = self.page_ids();
        let mut order = Vec::new();
        let mut slot = 0;
        self.page_groups.clear();
        for block in blocks {
            if let Some(mut group) = block.group.and_then(|id| groups.remove(&id)) {
                group.empty_slot = block.pages.is_empty().then_some(slot);
                group.page_ids = block
                    .pages
                    .iter()
                    .map(|index| ids[*index].clone())
                    .collect();
                self.page_groups.push(group);
            }
            if !block.pages.is_empty() {
                slot += 1;
            }
            order.extend(block.pages);
        }
        let Some(pages) = self.doc.pages.as_mut().filter(|pages| !pages.is_empty()) else {
            return;
        };
        if order.iter().copied().eq(0..pages.len()) {
            return;
        }
        let active = self.ui.active_page_index;
        let next = order.iter().position(|index| *index == active);
        let mut previous: Vec<_> = std::mem::take(pages).into_iter().map(Some).collect();
        *pages = order
            .into_iter()
            .map(|index| previous[index].take().expect("unique page"))
            .collect();
        self.ui.active_page_index = next.unwrap_or_else(|| active.min(pages.len() - 1));
        if next.is_none() {
            self.ui.active_page_index = previous
                .iter()
                .take(active)
                .filter(|page| page.is_none())
                .count()
                .min(pages.len() - 1);
            self.clear_selection();
        }
    }
    pub(crate) fn reorder_grouped_page(&mut self, from: usize, to: usize) -> bool {
        let mut blocks = self.page_blocks();
        let Some(source) = blocks.iter().position(|block| block.pages.contains(&from)) else {
            return false;
        };
        let last = blocks[source].pages.len();
        let original_start = blocks[source].pages[0];
        let home = blocks[source].group.clone();
        remove_page(&mut blocks, source, from);
        let mut cursor = 0;
        let mut target = Slot::Root(blocks.len());
        for (index, block) in blocks.iter().enumerate() {
            let end = cursor + block.pages.len();
            if cursor == to {
                target = Slot::Root(index);
                break;
            }
            if to < end {
                target = Slot::Inside(block.group.clone().unwrap(), to - cursor);
                break;
            }
            cursor = end;
        }
        if let Some(id) = home.filter(|_| (original_start..original_start + last).contains(&to)) {
            target = Slot::Inside(id, to - original_start);
        }
        if !insert_page(&mut blocks, from, target) {
            return false;
        }
        self.commit_blocks(blocks, self.page_groups.clone());
        true
    }
    pub(crate) fn forget_group_member(&mut self, index: usize) {
        if self.page_groups.is_empty() {
            return;
        }
        let mut blocks = self.page_blocks();
        if let Some(at) = blocks.iter().position(|block| block.pages.contains(&index)) {
            remove_page(&mut blocks, at, index);
            self.commit_blocks(blocks, self.page_groups.clone());
        }
    }
}
fn group_position(blocks: &[Block], id: &str) -> Option<usize> {
    blocks
        .iter()
        .position(|block| block.group.as_deref() == Some(id))
}
fn remove_page(blocks: &mut Vec<Block>, at: usize, index: usize) -> bool {
    if blocks[at].group.is_none() {
        blocks.remove(at);
        true
    } else {
        blocks[at].pages.retain(|page| *page != index);
        false
    }
}
fn insert_page(blocks: &mut Vec<Block>, index: usize, slot: Slot) -> bool {
    match slot {
        Slot::Root(at) => blocks.insert(at.min(blocks.len()), Block::single(index)),
        Slot::Inside(id, at) => {
            let Some(position) = group_position(blocks, &id) else {
                return false;
            };
            let members = &mut blocks[position].pages;
            members.insert(at.min(members.len()), index);
        }
    }
    true
}
fn move_entry(blocks: &mut Vec<Block>, entry: Entry, mut target: Slot) -> bool {
    match entry {
        Entry::Group(id) => {
            let (Some(source), Slot::Root(at)) = (group_position(blocks, &id), target) else {
                return false;
            };
            let block = blocks.remove(source);
            blocks.insert(at.min(blocks.len() + 1) - usize::from(source < at), block);
            true
        }
        Entry::Page(index) => {
            let Some(source) = blocks.iter().position(|block| block.pages.contains(&index)) else {
                return false;
            };
            match &mut target {
                Slot::Root(at) if blocks[source].group.is_none() && source < *at => *at -= 1,
                Slot::Inside(id, at)
                    if blocks[source].group.as_ref() == Some(id)
                        && blocks[source]
                            .pages
                            .iter()
                            .position(|page| *page == index)
                            .is_some_and(|pos| pos < *at) =>
                {
                    *at -= 1
                }
                _ => {}
            }
            remove_page(blocks, source, index);
            insert_page(blocks, index, target)
        }
    }
}
