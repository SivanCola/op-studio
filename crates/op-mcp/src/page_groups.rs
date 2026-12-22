use crate::{EditorCommand, McpTool, ToolErrorCode, ToolOutcome};
use op_editor_core::{
    page_groups::{Change, Entry, PageLayout, Slot},
    EditorState,
};
use std::collections::{BTreeMap, HashMap, HashSet};
#[cfg(test)]
mod tests;

pub const NAMES: [&str; 5] = [
    "create_page_group",
    "rename_page_group",
    "move_pages",
    "reorder_page_group",
    "delete_page_group",
];
type Args = BTreeMap<String, String>;

pub struct GroupTool {
    name: &'static str,
    layout: PageLayout,
    ids: HashMap<String, usize>,
    groups: HashMap<String, (usize, Vec<String>)>,
    root_count: usize,
    writable: bool,
}

pub fn snapshot(state: &EditorState, name: &'static str) -> GroupTool {
    let mut ids: HashMap<_, _> = state
        .doc
        .pages
        .iter()
        .flatten()
        .enumerate()
        .map(|(index, page)| (page.id.clone(), index))
        .collect();
    if ids.is_empty() {
        ids.insert("0".to_owned(), 0);
    }
    let roots = state.page_blocks();
    let positions: HashMap<_, _> = roots
        .iter()
        .enumerate()
        .filter_map(|(index, block)| Some((block.group.as_ref()?, index)))
        .collect();
    let groups = state
        .page_groups
        .iter()
        .filter_map(|group| {
            Some((
                group.id.clone(),
                (*positions.get(&group.id)?, group.page_ids.clone()),
            ))
        })
        .collect();
    GroupTool {
        name,
        layout: state.page_layout(),
        groups,
        root_count: roots.len(),
        writable: state.can_organize_pages() && ids.len() == state.page_count(),
        ids,
    }
}

fn page_ids(args: &Args, key: &str) -> Result<Vec<String>, String> {
    let raw = args.get(key).ok_or_else(|| format!("Missing {key}"))?;
    let ids: Vec<String> =
        serde_json::from_str(raw).map_err(|_| format!("{key} must be an array of page IDs"))?;
    if ids.iter().collect::<HashSet<_>>().len() != ids.len() {
        return Err("Duplicate page IDs".into());
    }
    Ok(ids)
}

impl GroupTool {
    fn change(&self, args: &Args) -> Result<Change, String> {
        let group = || {
            args.get("groupId")
                .filter(|id| self.groups.contains_key(*id))
                .cloned()
                .ok_or_else(|| "Unknown groupId; read list_pages".to_string())
        };
        let name = || {
            args.get("name")
                .filter(|name| !name.trim().is_empty())
                .cloned()
                .ok_or_else(|| "Missing name".to_owned())
        };
        let index = |max: usize| match args.get("index") {
            None => Ok(max),
            Some(value) => value
                .parse::<usize>()
                .ok()
                .filter(|at| *at <= max)
                .ok_or_else(|| format!("Expected index in 0..={max}")),
        };
        let selected = || {
            page_ids(args, "pageIds")?
                .iter()
                .map(|id| {
                    self.ids
                        .get(id)
                        .copied()
                        .ok_or_else(|| format!("Unknown pageId {id}"))
                })
                .collect::<Result<Vec<_>, String>>()
        };
        match self.name {
            "create_page_group" => Ok(Change::Create(
                name()?,
                if args.contains_key("pageIds") {
                    selected()?
                } else {
                    Vec::new()
                },
            )),
            "rename_page_group" => Ok(Change::Rename(group()?, name()?)),
            "move_pages" => {
                let pages = selected()?;
                if pages.is_empty() {
                    return Err("Select at least one page".into());
                }
                let picked: HashSet<_> = pages.iter().copied().collect();
                let remaining =
                    |id: &String| self.ids.get(id).is_none_or(|index| !picked.contains(index));
                let slot = if args.contains_key("groupId") {
                    let id = group()?;
                    let count = self.groups[&id]
                        .1
                        .iter()
                        .filter(|page| remaining(page))
                        .count();
                    Slot::Inside(id, index(count)?)
                } else {
                    let grouped = self
                        .groups
                        .values()
                        .flat_map(|(_, ids)| ids)
                        .filter(|page| !remaining(page))
                        .count();
                    Slot::Root(index(self.root_count + grouped - pages.len())?)
                };
                Ok(Change::MovePages(pages, slot))
            }
            "reorder_page_group" => {
                let id = group()?;
                let at = index(self.root_count - 1)?;
                Ok(Change::Move(
                    Entry::Group(id.clone()),
                    Slot::Root(at + usize::from(self.groups[&id].0 < at)),
                ))
            }
            "delete_page_group" => {
                let id = group()?;
                match args.get("deletePages").map(String::as_str) {
                    None | Some("false") => Ok(Change::Dissolve(id)),
                    Some("true") => {
                        let members = page_ids(args, "confirmPageIds")?;
                        if members != self.groups[&id].1 || members.len() >= self.ids.len() {
                            return Err(
                                "Confirm current member IDs in order and leave at least one page"
                                    .into(),
                            );
                        }
                        Ok(Change::Delete(id))
                    }
                    _ => Err("deletePages must be boolean".into()),
                }
            }
            _ => Err("Unknown page group tool".into()),
        }
    }
}
impl McpTool for GroupTool {
    fn name(&self) -> &str {
        self.name
    }
    fn call(&self, args: &Args) -> ToolOutcome {
        if !self.writable {
            return ToolOutcome::Err(
                ToolErrorCode::InvalidArgument,
                "Page structure is not editable".into(),
            );
        }
        match self.change(args) {
            Ok(change) => ToolOutcome::OkWithCommand(
                BTreeMap::from([("wrote".into(), "true".into())]),
                EditorCommand::OrganizePages {
                    layout: Box::new(self.layout.clone()),
                    change,
                },
            ),
            Err(message) => ToolOutcome::Err(ToolErrorCode::InvalidArgument, message),
        }
    }
}
