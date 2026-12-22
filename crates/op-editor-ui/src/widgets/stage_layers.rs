//! UI-only row ids project the part tree without adding fake 2D design nodes.
//! Only the real containing node is ever written to the document selection.
use super::{icons::Icon, layer_panel::LayerItem, LayerPanelHit};
use op_editor_core::{
    editor_ui_state::EditorUiState, model3d::Model3d, walkers, EditorState, NodeId, SelectionState,
};

fn key(root: &NodeId, group: bool, name: &str) -> NodeId {
    NodeId::new(format!(
        "\u{1f}3d{}{}\u{1f}{}",
        if group { 'g' } else { 'p' },
        root.as_str(),
        name
    ))
}
fn parse(id: &NodeId) -> Option<(NodeId, bool, &str)> {
    let raw = id.as_str().strip_prefix("\u{1f}3d")?;
    let (root, name) = raw.get(1..)?.split_once('\u{1f}')?;
    Some((NodeId::new_opt(root)?, raw.starts_with('g'), name))
}
pub(super) fn virtual_row(id: &NodeId) -> bool {
    parse(id).is_some()
}

pub(super) fn selection(state: &EditorState) -> SelectionState {
    let mut selected = state.selection.clone();
    if selected.len() == 1 {
        if let Some(m) = state
            .stage_pose()
            .map(std::borrow::Cow::Borrowed)
            .or_else(|| {
                state
                    .selected_node()
                    .and_then(|node| state.read_model_3d(node))
                    .map(std::borrow::Cow::Owned)
            })
        {
            let part = &m.parts[m.active];
            let group = key(&selected.anchor, true, &part.group);
            let row = if state.is_node_collapsed(&group) {
                group
            } else {
                key(&selected.anchor, false, &part.id)
            };
            selected.set.insert(0, row);
        }
    }
    selected
}
pub(super) fn append(
    parent: &LayerItem,
    model: &Model3d,
    ui: &EditorUiState,
    out: &mut Vec<LayerItem>,
) {
    let mut groups = std::collections::HashSet::new();
    let mut order = Vec::with_capacity(model.parts.len());
    for part in &model.parts {
        if part.group.is_empty() {
            order.push(part);
        } else if groups.insert(&part.group) {
            order.extend(model.parts.iter().filter(|p| p.group == part.group));
        }
    }
    groups.clear();
    for p in order {
        let grouped = !p.group.is_empty();
        let group = key(&parent.node_id, true, &p.group);
        let collapsed = ui.collapsed_layers.contains(&group);
        if grouped && groups.insert(&p.group) {
            let members = || model.parts.iter().filter(|m| m.group == p.group);
            out.push(LayerItem {
                node_id: group,
                label: p.group.clone(),
                kind_label: "3D Group".into(),
                icon: Icon::FolderOpen,
                depth: parent.depth + 1,
                has_children: true,
                collapsed,
                is_container: false,
                hidden: members().all(|m| m.hidden),
                locked: members().all(|m| m.locked),
                renaming: false,
                is_reusable: false,
                is_instance: false,
                animated: false,
            });
        }
        if grouped && collapsed {
            continue;
        }
        out.push(LayerItem {
            node_id: key(&parent.node_id, false, &p.id),
            label: p.id.clone(),
            kind_label: "3D Part".into(),
            icon: Icon::Package,
            depth: parent.depth + 1 + usize::from(grouped),
            has_children: false,
            collapsed: false,
            is_container: false,
            hidden: p.hidden,
            locked: p.locked,
            renaming: false,
            is_reusable: false,
            is_instance: false,
            animated: false,
        });
    }
}

pub(super) fn click(state: &mut EditorState, hit: &LayerPanelHit) -> bool {
    use LayerPanelHit::*;
    let id = match hit {
        Layer(id) | ToggleHidden(id) | ToggleLocked(id) => id,
        _ => return false,
    };
    let Some((root, is_group, name)) = parse(id) else {
        return false;
    };
    if walkers::find_node(state.active_children(), id).is_some() {
        return false;
    }
    let Some(mut model) =
        walkers::find_node(state.active_children(), &root).and_then(Model3d::read)
    else {
        return true;
    };
    let indices: Vec<_> = model
        .parts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            (if is_group {
                p.group == name
            } else {
                p.id == name
            })
            .then_some(i)
        })
        .collect();
    let Some(&i) = indices.first() else {
        return true;
    };
    if is_group && matches!(hit, Layer(_)) {
        state.toggle_node_collapsed(id);
        return true;
    }
    state.set_single_selection(root.clone());
    state.editor_ui.stage.layout_for = NodeId::NONE;
    state.editor_ui.stage.expanded_shapes = false;
    state.tool = op_editor_core::Tool::Select;
    if !state.model_editable(&root) {
        return true;
    }
    match hit {
        Layer(_) => {
            model.active = i;
            state
                .editor_ui
                .set_property_tab(op_editor_core::PropertyTab::Design);
        }
        ToggleLocked(_) => {
            let next = !indices.iter().all(|&i| model.parts[i].locked);
            for i in indices {
                model.parts[i].locked = next;
            }
        }
        ToggleHidden(_) => {
            let next = !indices.iter().all(|&i| model.parts[i].hidden);
            for i in indices {
                model.parts[i].hidden = next;
            }
        }
        _ => return true,
    }
    op_editor_core::host_press_transitions::with_doc_history(state, |s| {
        s.set_model_3d(&root, &model)
    });
    true
}
