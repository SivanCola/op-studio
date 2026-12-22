//! Read-only document search. All navigation is session state and never
//! changes the serialized design or appends to its undo history.
use crate::{EditorState, NodeId, PenNodeExt, SelectionState, Viewport};
use jian_core::text_input::TextInputState;
use jian_ops_schema::node::{text::TextContent, PenNode};
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct Hit {
    pub page: usize,
    pub page_name: Arc<str>,
    pub node: Option<NodeId>,
    pub trail: Arc<str>,
    pub excerpt: String,
}

#[derive(Debug, Clone)]
struct Entry {
    page: usize,
    page_name: Arc<str>,
    node: Option<NodeId>,
    trail: Arc<str>,
    text: String,
    folded: String,
}

#[derive(Debug, Clone)]
pub struct DocumentFind {
    pub input: TextInputState,
    before_preedit: Option<TextInputState>,
    pub hits: Vec<Hit>,
    pub current: usize,
    pub top: usize,
    pub visited: bool,
    pub selecting: bool,

    index: Arc<[Entry]>,
    origin: (Option<String>, SelectionState, Viewport),
    revision: u64,
    collapsed: std::collections::HashSet<String>,
    page_scroll: jian_core::scroll::ScrollState,
}

fn entry(
    out: &mut Vec<Entry>,
    page: usize,
    name: &Arc<str>,
    id: Option<NodeId>,
    trail: &Arc<str>,
    text: &str,
) {
    if text.trim().is_empty() {
        return;
    }
    out.push(Entry {
        page,
        page_name: name.clone(),
        node: id,
        trail: trail.clone(),
        text: text.to_owned(),
        folded: text.to_lowercase(),
    });
}

fn walk(out: &mut Vec<Entry>, page: usize, name: &Arc<str>, nodes: &[PenNode], parent: &Arc<str>) {
    for node in nodes {
        let title = node.base().name.as_deref().unwrap_or_default().trim();
        let label = if title.is_empty() {
            node.id_str()
        } else {
            title
        };
        let trail: Arc<str> = if parent.is_empty() {
            label.into()
        } else {
            format!("{parent} › {label}").into()
        };
        let id = NodeId::new_opt(node.id_str());
        if let PenNode::Text(t) = node {
            let text = match &t.content {
                TextContent::Plain(s) => s.clone(),
                TextContent::Styled(runs) => runs.iter().map(|s| s.text.as_str()).collect(),
            };
            entry(out, page, name, id.clone(), &trail, &text);
        }
        entry(out, page, name, id, &trail, title);
        if let Some(children) = node.children() {
            walk(out, page, name, children, &trail);
        }
    }
}

fn index(state: &EditorState) -> Arc<[Entry]> {
    let mut out = Vec::new();
    let mut page = |i: usize, title: &str, nodes: &[PenNode]| {
        let name: Arc<str> = title.into();
        entry(&mut out, i, &name, None, &Arc::from(""), title);
        walk(&mut out, i, &name, nodes, &Arc::from(""));
    };
    if let Some(pages) = state.doc.pages.as_ref().filter(|p| !p.is_empty()) {
        for (i, p) in pages.iter().enumerate() {
            page(i, &p.name, &p.children);
        }
    } else {
        page(
            0,
            state.doc.name.as_deref().unwrap_or("Page 1"),
            &state.doc.children,
        );
    }
    out.into()
}

impl DocumentFind {
    pub fn set_preedit(&mut self, text: &str, cursor: Option<(usize, usize)>, now_ms: u64) {
        if text.is_empty() {
            self.cancel_preedit(now_ms);
            return;
        }
        // Starting composition consumes the selection. Restore the original
        // query on cancel or before applying the final candidate exactly once.
        self.before_preedit
            .get_or_insert_with(|| self.input.clone());
        let (start, end) = cursor.unwrap_or((text.len(), text.len()));
        self.input.set_composing_text(text, start, end, now_ms);
    }

    pub fn cancel_preedit(&mut self, now_ms: u64) {
        if let Some(previous) = self.before_preedit.take() {
            self.input = previous;
            self.input.touch(now_ms);
        }
    }

    fn rebuild(&mut self) {
        self.hits.clear();
        self.current = 0;
        self.top = 0;
        let query = self.before_preedit.as_ref().unwrap_or(&self.input);
        let needle = query.text().trim().to_lowercase();
        if needle.is_empty() {
            return;
        }
        // A text layer can also have a matching name. Keep the text hit.
        for e in self.index.iter() {
            let Some(pos) = e.folded.find(&needle) else {
                continue;
            };
            if self
                .hits
                .last()
                .is_some_and(|h| h.page == e.page && h.node == e.node)
            {
                continue;
            }
            let skip = e.folded[..pos].chars().count().saturating_sub(10);
            let mut excerpt = if skip == 0 {
                String::new()
            } else {
                "…".to_owned()
            };
            excerpt.extend(e.text.chars().skip(skip).take(64).map(|c| {
                if c.is_control() {
                    ' '
                } else {
                    c
                }
            }));
            self.hits.push(Hit {
                page: e.page,
                page_name: e.page_name.clone(),
                node: e.node.clone(),
                trail: e.trail.clone(),
                excerpt,
            });
        }
    }
    pub fn insert(&mut self, text: &str) {
        self.cancel_preedit(0);
        if text.is_empty() {
            return;
        }
        self.input.insert_str(text, 0);
        self.rebuild();
    }
    pub fn erase(&mut self, forward: bool) {
        if self.input.composition().is_some() {
            return;
        }
        if forward {
            self.input.delete_forward(0)
        } else {
            self.input.backspace(0)
        }
        self.rebuild();
    }
    pub fn move_cursor(&mut self, delta: isize, rows: usize) {
        self.current = self
            .current
            .saturating_add_signed(delta)
            .min(self.hits.len().saturating_sub(1));
        self.top = self
            .top
            .min(self.current)
            .max((self.current + 1).saturating_sub(rows.max(1)));
    }
}

impl EditorState {
    pub fn open_document_find(&mut self) {
        if let Some(f) = self.find.as_mut() {
            f.cancel_preedit(0);
            f.input.select_all();
            return;
        }
        let page = self
            .doc
            .pages
            .as_ref()
            .and_then(|p| p.get(self.ui.active_page_index))
            .map(|p| p.id.clone());
        self.find = Some(DocumentFind {
            input: TextInputState::default(),
            before_preedit: None,
            hits: vec![],
            current: 0,
            top: 0,
            visited: false,
            selecting: false,
            index: index(self),
            origin: (page, self.selection.clone(), self.viewport),
            revision: self.document_revision(),
            collapsed: self.page_nav.collapsed.clone(),
            page_scroll: self.editor_ui.layer_pages_scroll,
        });
    }
    pub fn refresh_document_find(&mut self) {
        if self
            .find
            .as_ref()
            .is_some_and(|f| f.revision != self.document_revision())
        {
            let entries = index(self);
            let rev = self.document_revision();
            if let Some(f) = self.find.as_mut() {
                f.index = entries;
                f.revision = rev;
                f.rebuild();
            }
        }
    }
    pub fn visit_find_hit(&mut self, row: usize) -> Option<Hit> {
        let f = self.find.as_ref()?;
        if self.document_revision() != f.revision {
            self.refresh_document_find();
            return None;
        }
        let hit = f.hits.get(row)?.clone();
        if !self.set_active_page(hit.page) {
            return None;
        }
        self.reveal_group_page(hit.page);
        if let Some(id) = hit.node.as_ref() {
            self.set_single_selection(id.clone());
        } else {
            self.clear_selection();
        }
        if let Some(f) = self.find.as_mut() {
            f.current = row;
            f.visited = true;
        }
        Some(hit)
    }
    pub fn close_document_find(&mut self, restore: bool) {
        let Some(f) = self.find.take() else { return };
        if !restore {
            return;
        }
        let (page, mut selection, viewport) = f.origin;
        let idx = match page {
            Some(id) => self
                .doc
                .pages
                .as_ref()
                .and_then(|pages| pages.iter().position(|p| p.id == id)),
            None => Some(0),
        };
        let Some(idx) = idx else { return };
        if self.set_active_page(idx) {
            selection
                .set
                .retain(|id| crate::walkers::find_node(self.active_children(), id).is_some());
            if !selection.set.contains(&selection.anchor) {
                selection.anchor = selection.set.last().cloned().unwrap_or(NodeId::NONE);
            }
            self.selection = selection;
            self.viewport = viewport;
            self.page_nav.collapsed = self
                .page_groups
                .iter()
                .filter(|group| f.collapsed.contains(&group.id))
                .map(|group| group.id.clone())
                .collect();
            self.page_nav.reveal = None;
            self.editor_ui.layer_pages_scroll = f.page_scroll;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> EditorState {
        EditorState::from_document(serde_json::from_value(serde_json::json!({
            "version":"1.0","pages":[{"id":"p1","name":"订单","children":[{"type":"frame","id":"hotel","name":"Hotel","children":[{"type":"text","id":"a","name":"退款说明","content":"退款需 3 个工作日"}]}]},
            {"id":"p2","name":"订单","children":[{"type":"frame","id":"flight","name":"Flights","children":[{"type":"text","id":"b","content":[{"text":"退"},{"text":"款需 5 个工作日"}]}]}]}]
        })).unwrap())
    }
    #[test]
    fn find_writes_no_history_and_restores_original_location_after_multiple_visits() {
        let mut s = sample();
        s.set_single_selection(NodeId::new("hotel"));
        s.viewport.pan_y = 28.;
        let original = s.viewport;
        let doc = s.doc.clone();
        s.open_document_find();
        let f = s.find.as_mut().unwrap();
        f.insert("退");
        f.insert("款");
        assert_eq!(f.hits.len(), 2);
        assert!(f.hits[1].excerpt.contains("5 个"));
        assert!(f.hits[1].trail.contains("Flights"));
        assert_eq!(s.ui.active_page_index, 0);
        assert_eq!(s.viewport, original);
        s.visit_find_hit(0).unwrap();
        s.visit_find_hit(1).unwrap();
        assert_eq!(s.selection.anchor.as_str(), "b");
        s.viewport.pan_y = 0.;
        s.close_document_find(true);
        assert_eq!(s.ui.active_page_index, 0);
        assert_eq!(s.selection.anchor.as_str(), "hotel");
        assert_eq!(s.viewport, original);
        assert_eq!(s.doc, doc);
        assert!(s.history.past.is_empty());
    }
    #[test]
    fn find_matches_names_and_escape_keeps_destination() {
        let mut s = sample();
        s.open_document_find();
        let f = s.find.as_mut().unwrap();
        f.insert("订单");
        assert_eq!(f.hits.len(), 2);
        f.input.select_all();
        f.insert("FLIGHTS");
        s.visit_find_hit(0).unwrap();
        s.close_document_find(false);
        assert_eq!(s.ui.active_page_index, 1);
        assert_eq!(s.selection.anchor.as_str(), "flight");
        s.open_document_find();
        s.replace_document(s.doc.clone().into_inner());
        assert!(s.find.is_none());
    }
}
