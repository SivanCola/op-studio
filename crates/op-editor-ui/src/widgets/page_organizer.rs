use super::host_surface_bridge::EditorHostSurface;
use super::press_flow::{apply_layer_panel_click, LayerPanelClick};
use super::{LayerPanel, LayerPanelHit};
use crate::{Point2D, Rect};
use op_editor_core::{
    page_groups::{Change, Entry, Slot},
    page_navigation::{PageDrag, Panel},
    EditorState,
};
mod dialog;
#[cfg(test)]
mod tests;
pub use dialog::{cursor_hint, hover, ime_anchor, input, key, paint, press, wheel};

pub(super) fn group_menu(state: &mut EditorState, id: String, anchor: [f32; 2]) {
    dialog::open(state, Panel::Menu(Some(Entry::Group(id))), anchor);
}
/// Open one of the dialogs over the editor.
pub(super) fn open_dialog(state: &mut EditorState, panel: Panel, anchor: [f32; 2]) {
    dialog::open(state, panel, anchor);
}
pub(super) fn page_menu(state: &mut EditorState, index: usize) {
    dialog::open(state, Panel::Transfer(index), [0., 0.]);
}
pub fn click(state: &mut EditorState, hit: LayerPanelHit) -> LayerPanelClick {
    match hit {
        LayerPanelHit::Organize => dialog::open(state, Panel::Menu(None), [28., 98.]),
        LayerPanelHit::NewGroup => dialog::open(state, Panel::Create, [0., 0.]),
        LayerPanelHit::Group(id) => {
            state.page_nav.focused_group = Some(id.clone());
            if !state.page_nav.collapsed.remove(&id) {
                state.page_nav.collapsed.insert(id);
            }
            state.page_nav.remember();
        }
        LayerPanelHit::GroupMenu(id) => group_menu(state, id, [120., 114.]),
        LayerPanelHit::GroupAdd(id) => {
            if state.organize_pages(Change::Add(Some(id))) {
                state.reveal_group_page(state.ui.active_page_index);
                return LayerPanelClick::Refit;
            }
        }
        _ => return LayerPanelClick::Consumed,
    }
    LayerPanelClick::Dirty
}

pub fn step(state: &mut EditorState, entry: Entry, down: bool) -> bool {
    let blocks = state.page_blocks();
    let Some((root, block)) = blocks.iter().enumerate().find(|(_, block)| match &entry {
        Entry::Group(id) => block.group.as_ref() == Some(id),
        Entry::Page(index) => block.pages.contains(index),
    }) else {
        return false;
    };
    let slot = if let (Some(id), Entry::Page(index)) = (&block.group, &entry) {
        let at = block
            .pages
            .iter()
            .position(|member| member == index)
            .unwrap();
        Slot::Inside(
            id.clone(),
            if down {
                (at + 2).min(block.pages.len())
            } else {
                at.saturating_sub(1)
            },
        )
    } else {
        Slot::Root(if down {
            (root + 2).min(blocks.len())
        } else {
            root.saturating_sub(1)
        })
    };
    state.organize_pages(Change::Move(entry, slot))
}

pub fn begin_drag(panel: &LayerPanel, rect: Rect, point: Point2D, state: &mut EditorState) -> bool {
    if (panel.metrics.touch && point.x > rect.origin.x + 28.)
        || state.ui.layer_rename.is_some()
        || !state.can_organize_pages()
    {
        return false;
    }
    let entry = match panel.hit_test(rect, point) {
        Some(LayerPanelHit::Page(index)) => Entry::Page(index),
        Some(LayerPanelHit::Group(id)) if panel.metrics.touch || point.x > rect.origin.x + 28. => {
            Entry::Group(id)
        }
        Some(LayerPanelHit::GroupMenu(id)) => {
            group_menu(state, id, [point.x, point.y]);
            return true;
        }
        _ => return false,
    };
    super::hover_clear_flow::clear_layer_panel_hover(state);
    state.page_nav.drag = Some(PageDrag {
        entry,
        layout: state.page_layout(),
        start: [point.x, point.y],
        current: [point.x, point.y],
        active: false,
        dest: None,
        viewport: [0.; 3],
        scroll_delta: 0.,
    });
    true
}

fn destination(panel: &LayerPanel, rect: Rect, drag: &PageDrag) -> Option<(Slot, f32, bool)> {
    let [left, top] = drag.current;
    let regions = panel.regions(rect);
    let start = regions.pages_rows_top;
    let height = panel.metrics.page_row_height;
    if !rect.contains(Point2D::new(left, top)) || top < start || top >= start + regions.pages_view_h
    {
        return None;
    }
    let offset = top - start + regions.pages.offset;
    let index = (offset / height).floor() as usize;
    let Some(row) = panel.pages.get(index) else {
        return Some((
            Slot::Root(panel.pages.last()?.root + 1),
            start - regions.pages.offset + panel.pages.len() as f32 * height,
            false,
        ));
    };
    let fraction = offset / height - index as f32;
    let row_y = start - regions.pages.offset + index as f32 * height;
    let before = |root| (Slot::Root(root), row_y, false);
    let after = |root| (Slot::Root(root + 1), row_y + height, false);
    if matches!(drag.entry, Entry::Group(_)) {
        let first = panel.pages.partition_point(|entry| entry.root < row.root);
        let end = panel.pages.partition_point(|entry| entry.root <= row.root);
        let base = start - regions.pages.offset;
        return if top < base + (first + end) as f32 * height * 0.5 {
            Some((Slot::Root(row.root), base + first as f32 * height, false))
        } else {
            Some((Slot::Root(row.root + 1), base + end as f32 * height, false))
        };
    }
    if let Some((id, _, 0)) = &row.member {
        return Some((Slot::Inside(id.clone(), 0), row_y, true));
    }
    if let Some((id, closed, count)) = &row.header {
        if fraction < 0.25 {
            return Some(before(row.root));
        }
        if fraction >= 0.75 {
            if *closed {
                return Some(after(row.root));
            }
            return Some((Slot::Inside(id.clone(), 0), row_y + height, false));
        }
        return Some((Slot::Inside(id.clone(), *count), row_y, true));
    }
    if let Some((id, at, total)) = &row.member {
        let below = fraction >= 0.5;
        if below && at + 1 == *total && left < rect.origin.x + 34. {
            return Some(after(row.root));
        }
        return Some((
            Slot::Inside(id.clone(), at + usize::from(below)),
            if below { row_y + height } else { row_y },
            false,
        ));
    }
    Some(if fraction < 0.5 {
        before(row.root)
    } else {
        after(row.root)
    })
}

pub fn pointer(state: &mut EditorState, panel: &LayerPanel, rect: Rect, point: Point2D) {
    let Some(drag) = state.page_nav.drag.as_mut() else {
        return;
    };
    drag.current = [point.x, point.y];
    drag.active |= (drag.start[0] - point.x).hypot(drag.start[1] - point.y) > 5.;
    if !drag.active {
        return;
    }
    drag.dest = destination(panel, rect, drag);
    let regions = panel.regions(rect);
    drag.viewport = [
        regions.pages_rows_top,
        regions.pages_view_h,
        panel.metrics.page_row_height,
    ];
    let local = point.y - regions.pages_rows_top;
    let delta = if drag.dest.is_none() {
        0.
    } else if local < 16. {
        (local - 16.) * 0.6
    } else if local > regions.pages_view_h - 16. {
        (local - regions.pages_view_h + 16.) * 0.6
    } else {
        0.
    };
    drag.scroll_delta =
        (regions.pages.offset + delta).clamp(0., regions.pages.max_offset) - regions.pages.offset;
}
pub fn scroll_drag(state: &mut EditorState, mut panel: LayerPanel, rect: Rect) {
    let Some(drag) = state.page_nav.drag.as_ref() else {
        return;
    };
    let [left, top] = drag.current;
    let regions = panel.regions(rect);
    let offset = (regions.pages.offset + drag.scroll_delta).clamp(0., regions.pages.max_offset);
    state.editor_ui.layer_pages_scroll.offset = offset;
    panel.pages_scroll.vertical.offset = offset;
    pointer(state, &panel, rect, Point2D::new(left, top));
}

pub fn release(state: &mut EditorState, now: u64) -> Option<LayerPanelClick> {
    if let Some(dialog) = state.page_nav.dialog.as_mut() {
        dialog.selecting = false;
        return Some(LayerPanelClick::Dirty);
    }
    let drag = state.page_nav.drag.take()?;
    if !drag.layout.matches(state) {
        return Some(LayerPanelClick::Dirty);
    }
    if drag.active {
        state.editor_ui.last_layer_click = None;
        if let Some((slot, _, _)) = drag.dest {
            let target = match &slot {
                Slot::Inside(id, _) if state.page_nav.collapsed.contains(id) => Some(id.clone()),
                _ => None,
            };
            if state.organize_pages(Change::Move(drag.entry, slot)) {
                state.page_nav.emphasis = target.map(|id| (id, now.saturating_add(550)));
            }
        }
        return Some(LayerPanelClick::Dirty);
    }
    let hit = match drag.entry {
        Entry::Page(index) => LayerPanelHit::Page(index),
        Entry::Group(id) => LayerPanelHit::Group(id),
    };
    Some(apply_layer_panel_click(state, hit, now, false))
}

pub fn reveal(state: &mut EditorState, panel: &LayerPanel, rect: Rect) {
    let regions = panel.regions(rect);
    let mut offset = regions.pages.offset;
    if let Some(target) = state.page_nav.reveal.take() {
        if let Some(position) = panel.pages.iter().position(|row| match &target {
            Entry::Page(index) => row.header.is_none() && row.page_index == *index,
            Entry::Group(id) => row.header.as_ref().is_some_and(|header| header.0 == *id),
        }) {
            let height = panel.metrics.page_row_height;
            let top = position as f32 * height;
            offset = offset.min(top).max(top + height - regions.pages_view_h);
        }
    }
    state.editor_ui.layer_pages_scroll.offset = offset.clamp(0., regions.pages.max_offset);
}

pub(super) fn finish(host: &mut impl EditorHostSurface, change: Change) {
    let state = host.host_editor_state_mut();
    let old = state.ui.active_page_index;
    let refit = matches!(change, Change::Add(_))
        || matches!(&change,Change::Delete(id) if state.group_at_page(old).is_some_and(|group|group.id==*id));
    if state.organize_pages(change) {
        if refit {
            state.reveal_group_page(state.ui.active_page_index);
        }
        host.host_invalidate_scene_cache();
        host.host_refresh_layout_scene();
        if refit {
            host.host_refit_page();
        }
    }
}
