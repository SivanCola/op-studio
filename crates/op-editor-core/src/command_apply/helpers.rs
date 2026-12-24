//! Free helpers behind [`EditorState::apply`]: enum-string parsers,
//! the dirty-marking classifier, page-index resolution and the two
//! active-page insert shims.

use super::*;
use jian_ops_schema::node::PenNode;

/// Resolve an `align` action string into an [`AlignAction`].
pub(super) fn parse_align_action(s: &str) -> Option<AlignAction> {
    match s {
        "left" => Some(AlignAction::Left),
        "center_h" => Some(AlignAction::CenterH),
        "right" => Some(AlignAction::Right),
        "top" => Some(AlignAction::Top),
        "center_v" => Some(AlignAction::CenterV),
        "bottom" => Some(AlignAction::Bottom),
        "distribute_h" => Some(AlignAction::DistributeH),
        "distribute_v" => Some(AlignAction::DistributeV),
        _ => None,
    }
}

/// Resolve a `tool` string into a [`Tool`]. Accepts each tool's
/// stable [`Tool::ident`] token, so the form-widget tools select via
/// their `snake_case` kind string (`text_input`, `slider`, …; the
/// dropdown select widget uses `select_widget` to disambiguate from
/// the `select` pointer tool).
pub(super) fn parse_tool(s: &str) -> Option<Tool> {
    match s {
        "select" => Some(Tool::Select),
        "rect" => Some(Tool::Rect),
        "ellipse" => Some(Tool::Ellipse),
        "polygon" => Some(Tool::Polygon),
        "line" => Some(Tool::Line),
        "pen" => Some(Tool::Pen),
        "text" => Some(Tool::Text),
        "frame" => Some(Tool::Frame),
        "hand" => Some(Tool::Hand),
        "text_input" => Some(Tool::TextInput),
        "text_area" => Some(Tool::TextArea),
        "number_input" => Some(Tool::NumberInput),
        "select_widget" => Some(Tool::Select_),
        "radio_group" => Some(Tool::RadioGroup),
        "switch" => Some(Tool::Switch),
        "checkbox" => Some(Tool::Checkbox),
        "slider" => Some(Tool::Slider),
        "progress" => Some(Tool::Progress),
        "tabs" => Some(Tool::Tabs),
        _ => None,
    }
}

/// Resolve a variable `kind` string into a [`VariableKind`].
pub(super) fn parse_variable_kind(s: &str) -> Option<VariableKind> {
    match s {
        "color" => Some(VariableKind::Color),
        "number" => Some(VariableKind::Number),
        "boolean" => Some(VariableKind::Boolean),
        "string" => Some(VariableKind::String),
        _ => None,
    }
}

pub(super) fn command_page_index(state: &EditorState, page_id: Option<&str>) -> Option<usize> {
    let Some(raw) = page_id.map(str::trim).filter(|s| !s.is_empty()) else {
        return Some(
            state
                .ui
                .active_page_index
                .min(state.page_count().saturating_sub(1)),
        );
    };
    match state.doc.pages.as_ref() {
        Some(pages) if !pages.is_empty() => pages
            .iter()
            .position(|page| page.id == raw)
            .or_else(|| raw.parse::<usize>().ok().filter(|idx| *idx < pages.len())),
        _ => raw.parse::<usize>().ok().filter(|idx| *idx == 0),
    }
}

pub(super) fn apply_authored_subtree_on_page(
    state: &mut EditorState,
    nodes: Vec<PenNode>,
    parent_id: &NodeId,
    page_id: Option<&str>,
    preserve_roots: bool,
) -> bool {
    let Some(target_page_index) = command_page_index(state, page_id) else {
        return false;
    };
    let original_page_index = state.ui.active_page_index;
    if page_id.is_some() {
        state.ui.active_page_index = target_page_index;
    }
    let snap = state.snapshot_for_history();
    let changed = if preserve_roots {
        state.cmd_insert_authored_subtree_preserving_roots(nodes, parent_id)
    } else {
        state.cmd_insert_authored_subtree(nodes, parent_id)
    };
    if changed {
        state.history_push_past(snap);
    }
    if page_id.is_some() && target_page_index != original_page_index {
        state.ui.active_page_index = original_page_index;
    }
    changed
}

pub(crate) fn command_marks_document_dirty(cmd: &EditorCommand) -> bool {
    use EditorCommand as C;
    if let C::Batch { commands } = cmd {
        return commands.iter().any(command_marks_document_dirty);
    }
    !matches!(
        cmd,
        C::SetActiveTool { .. }
            | C::SetViewport { .. }
            | C::Undo
            | C::Redo
            | C::UndoDiscardingRedo { .. }
            | C::CopySelected
            | C::ClearSelection
            | C::SetSelection { .. }
            | C::SetSelectionSet { .. }
            | C::ToggleNodeSelection { .. }
            | C::SetActivePage { .. }
            | C::SetActivePageById(_)
            | C::SetActiveAxisValue { .. }
            | C::CycleActiveAxisValue { .. }
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_insert_node_on_active_page(
    state: &mut EditorState,
    kind: &str,
    name: &str,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    fill_hex: &Option<String>,
    target_parent: &NodeId,
    allocator: &mut dyn crate::IdAllocator,
) -> Result<bool, crate::IdAllocError> {
    state.cmd_insert_node_with_allocator(
        kind,
        name,
        x,
        y,
        width,
        height,
        fill_hex,
        target_parent,
        allocator,
    )
}

pub(super) fn apply_import_svg_on_active_page(
    state: &mut EditorState,
    svg: &str,
    x: i32,
    y: i32,
    target_parent: &NodeId,
    allocator: &mut dyn crate::IdAllocator,
) -> Result<bool, crate::IdAllocError> {
    if target_parent.is_real() {
        match find_node(state.active_children(), target_parent) {
            Some(parent) if parent.is_container() => {}
            _ => return Ok(false),
        }
    }
    // `import_svg` pushes its own history snapshot when it inserts ≥ 1
    // node.
    let count = state.import_svg_with_allocator(allocator, svg, (x as f64, y as f64))?;
    if count == 0 {
        return Ok(false);
    }
    if target_parent.is_real() {
        let Some(imported_root) = state
            .active_children()
            .last()
            .map(|node| NodeId::new(node.id_str()))
        else {
            return Ok(false);
        };
        Ok(imported_root.is_real() && state.cmd_move_node(&imported_root, target_parent, None))
    } else {
        Ok(true)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_kit_component_on_page(
    state: &mut EditorState,
    kit_id: &str,
    component_id: &str,
    target_parent: &NodeId,
    doc_x: f64,
    doc_y: f64,
    overrides_json: Option<&str>,
    page_id: Option<&str>,
    allocator: &mut dyn crate::IdAllocator,
) -> Result<bool, crate::IdAllocError> {
    let Some(target_page_index) = command_page_index(state, page_id) else {
        return Ok(false);
    };
    let original_page_index = state.ui.active_page_index;
    let original_selection = state.selection.clone();
    let cross_page = page_id.is_some() && target_page_index != original_page_index;
    if page_id.is_some() {
        state.ui.active_page_index = target_page_index;
    }
    let changed = state
        .instantiate_kit_component_under_parent_with_allocator(
            kit_id,
            component_id,
            target_parent,
            doc_x,
            doc_y,
            overrides_json,
            allocator,
        )
        .map(|id| id.is_some());
    if cross_page {
        state.ui.active_page_index = original_page_index;
        state.selection = original_selection.clone();
        if matches!(&changed, Ok(true)) {
            if let Some(snapshot) = state.history.past.back_mut() {
                snapshot.active_page_index = original_page_index;
                snapshot.selection = original_selection;
            }
        }
    }
    changed
}

impl EditorState {
    pub(super) fn apply_page_command(
        &mut self,
        cmd: EditorCommand,
        allocator: &mut dyn IdAllocator,
    ) -> Result<bool, IdAllocError> {
        Ok(match cmd {
            EditorCommand::SetActivePageById(id) => self
                .page_index_for_group(&id)
                .is_some_and(|index| self.set_active_page(index)),
            EditorCommand::OrganizePages { layout, change } => {
                layout.matches(self) && self.apply_page_change(change)
            }
            EditorCommand::InsertGroupedPage {
                group_id,
                duplicate_id,
                name,
                children,
            } => {
                if !self.can_organize_pages() || self.page_group(&group_id).is_none() {
                    return Ok(false);
                }
                let index = if let Some(source) = duplicate_id {
                    let Some(index) = self.page_index_for_group(&source) else {
                        return Ok(false);
                    };
                    self.duplicate_page_with_allocator(index, name, allocator)?
                } else {
                    self.add_page_with_allocator(name, children, allocator)?
                };
                let Some(index) = index else { return Ok(false) };
                self.apply_page_change(crate::page_groups::Change::Move(
                    crate::page_groups::Entry::Page(index),
                    crate::page_groups::Slot::Inside(group_id, usize::MAX),
                ));
                self.reveal_group_page(self.ui.active_page_index);
                true
            }
            EditorCommand::SetActivePage { index } => self.set_active_page(index as usize),
            EditorCommand::AddPage { name, children } => self
                .add_page_with_allocator(name, children, allocator)?
                .is_some(),
            EditorCommand::RenamePage { index, name } => self.rename_page(index as usize, name),
            EditorCommand::DeletePage { index } => self.remove_page(index as usize),
            EditorCommand::DuplicatePage { index, name } => self
                .duplicate_page_with_allocator(index as usize, name, allocator)?
                .is_some(),
            EditorCommand::ReorderPage { from, to } => {
                self.reorder_page(from as usize, to as usize)
            }
            _ => unreachable!(),
        })
    }
}
