use super::*;

pub(super) const SEARCH_THRESHOLD: usize = 10;

pub(super) fn origin(state: &EditorState, panel: &Panel) -> Option<(String, usize)> {
    let Panel::Transfer(index) = panel else {
        return None;
    };
    let group = state.group_at_page(*index)?;
    let position = state
        .page_blocks()
        .iter()
        .position(|block| block.group.as_ref() == Some(&group.id))?;
    Some((group.id.clone(), position))
}

pub(super) fn selection(view: &View, dialog: &PageDialog) -> Option<Action> {
    let item = if dialog.confirm {
        &view.pinned.as_ref()?.1
    } else if view.total == 1 {
        view.items.first()?
    } else {
        view.items.get(dialog.cursor.checked_sub(view.top)?)?
    };
    Some(item.action.clone())
}

fn source_action(state: &EditorState, dialog: &PageDialog, index: usize) -> Item {
    if let Some((_, position)) = &dialog.transfer_origin {
        Item {
            label: tr(state, "pages.removeFromGroup").into(),
            action: Action::Set(Change::Move(Entry::Page(index), Slot::Root(position + 1))),
        }
    } else {
        Item {
            label: tr(state, "pages.newGroup").into(),
            action: Action::New(index),
        }
    }
}

pub(super) fn view(
    state: &EditorState,
    dialog: &PageDialog,
    index: usize,
    width: f32,
    height: f32,
) -> View {
    let indices = dialog.filtered.get_or_init(|| {
        let current = dialog.transfer_origin.as_ref().map(|(id, _)| id);
        let query = dialog.filter.text().trim().to_lowercase();
        state
            .page_groups
            .iter()
            .enumerate()
            .filter(|(_, group)| {
                Some(&group.id) != current
                    && (query.is_empty() || group.name.to_lowercase().contains(&query))
            })
            .map(|(at, _)| at)
            .collect()
    });
    let extra = usize::from(!dialog.filtering);
    let total = indices.len() + extra;
    let (rect, rows, start) = View::bounds(dialog, width, height, total);
    let top = dialog.top.min(total.saturating_sub(rows));
    let mut items = Vec::with_capacity(rows);
    let mut pinned = None;
    if dialog.filtering {
        let item = source_action(state, dialog, index);
        let buttons = Buttons::new(state, dialog, rect);
        let left = rect.origin.x + 12.;
        let width = (estimated_text_width(&item.label, FONT) + 40.)
            .min((buttons.cancel.origin.x - left - 8.).max(0.));
        pinned = Some((
            Rect::xywh(left, buttons.cancel.origin.y, width, buttons.cancel.size.y),
            item,
        ));
    } else if top == 0 {
        items.push(source_action(state, dialog, index));
    }
    for at in indices
        .iter()
        .skip(top.saturating_sub(extra))
        .take(rows - items.len())
    {
        let Some(group) = state.page_groups.get(*at) else {
            continue;
        };
        items.push(Item {
            label: format!("{}   ·   {}", group.name, group.page_ids.len()),
            action: Action::Set(Change::Move(
                Entry::Page(index),
                Slot::Inside(group.id.clone(), group.page_ids.len()),
            )),
        });
    }
    View {
        rect,
        rows,
        start,
        top,
        total,
        items,
        pinned,
        menu: false,
        valid: false,
    }
}
