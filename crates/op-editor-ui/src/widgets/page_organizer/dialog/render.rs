use super::*;
use crate::widgets::{
    button::paint_ghost_button_feedback,
    icons::{draw_icon, Icon},
};
use crate::{
    widgets::{host_canvas_geometry::layer_panel_rect, slides_panel_flow::layers_content_rect},
    Color,
};
fn text(
    backend: &mut dyn RenderBackend,
    label: &str,
    left: f32,
    top: f32,
    size: f32,
    color: Color,
) {
    let layout = TextLayout::single_run(label, "system-ui", size, color.to_jian(), Point2D::ZERO);
    backend.draw_text(&layout, Point2D::new(left, top));
}
fn button_label(backend: &mut dyn RenderBackend, label: &str, area: Rect, color: Color) {
    let mut measure = |value: &str| backend.measure_text_family(value, FONT, "system-ui");
    let value = crate::widgets::file_menu::truncate_to_width_measured(
        label,
        area.size.x - 12.,
        &mut measure,
    );
    let left = area.origin.x + (area.size.x - measure(&value)) * 0.5;
    text(
        backend,
        &value,
        left,
        area.origin.y + area.size.y * 0.5 + 4.5,
        FONT,
        color,
    );
}
fn drag_hint(state: &EditorState, theme: &Theme, backend: &mut dyn RenderBackend, height: f32) {
    let Some(drag) = state.page_nav.drag.as_ref().filter(|drag| drag.active) else {
        return;
    };
    let rect = layers_content_rect(state, layer_panel_rect(state, height));
    let [rows_top, view_height, row_height] = drag.viewport;
    if let Some((slot, top, into)) = &drag.dest {
        let inset = if !into && matches!(slot, Slot::Inside(..)) {
            34.
        } else {
            8.
        };
        let width = rect.size.x - inset - 8.;

        backend.save();
        backend.clip_rect(Rect::xywh(
            rect.origin.x,
            rows_top - 1.,
            rect.size.x,
            view_height + 2.,
        ));
        if *into {
            paint_kit_surface(
                backend,
                theme,
                Rect::xywh(rect.origin.x + inset, *top + 2., width, row_height - 4.),
                6.,
                None,
                Some((theme.primary, 2.)),
            );
        } else {
            backend.fill_round_rect(
                Rect::xywh(rect.origin.x + inset, *top - 1., width, 2.),
                1.,
                theme.primary,
            );
        }
        backend.restore();
    }
    let label = match &drag.entry {
        Entry::Page(index) => state
            .doc
            .pages
            .as_ref()
            .and_then(|pages| pages.get(*index))
            .map(|page| page.name.as_str()),
        Entry::Group(id) => state.page_group(id).map(|group| group.name.as_str()),
    };
    let destination = match &drag.dest {
        Some((Slot::Inside(id, _), _, true)) => state
            .page_group(id)
            .map(|group| tr(state, "pages.dropInto").replace("{{name}}", &group.name)),
        _ => None,
    };
    if let Some(label) = destination.as_deref().or(label) {
        let [left, top] = drag.current;
        let badge = Rect::xywh(
            left + 14.,
            top + 12.,
            (estimated_text_width(label, 12.) + 24.).clamp(96., 340.),
            28.,
        );
        backend.fill_round_rect(badge, 7., theme.primary);
        backend.save();
        backend.clip_rect(badge);
        text(
            backend,
            label,
            left + 24.,
            top + 31.,
            12.,
            theme.primary_foreground,
        );
        backend.restore();
    }
}
pub fn paint(
    state: &EditorState,
    theme: &Theme,
    backend: &mut dyn RenderBackend,
    width: f32,
    height: f32,
    now_ms: u64,
) -> Option<SingleLinePaintGeometry> {
    drag_hint(state, theme, backend, height);
    let dialog = state.page_nav.dialog.as_ref()?;
    let mut geometry = None;
    let view = View::new(state, dialog, width, height);
    let rect = view.rect;
    let left = rect.origin.x;
    let top = rect.origin.y;
    let wide = rect.size.x;
    let bottom = top + rect.size.y;
    let hovered = |area: Rect| {
        !dialog.selecting
            && dialog
                .pointer
                .is_some_and(|[left, top]| area.contains(Point2D::new(left, top)))
    };
    let fg = theme.popover_foreground;
    let muted = theme.muted_foreground;
    let label = |key| tr(state, key);
    if dialog.inline.is_some() {
        paint_kit_surface(
            backend,
            theme,
            rect,
            5.,
            Some(theme.background),
            Some((
                if view.valid {
                    theme.primary
                } else {
                    theme.destructive
                },
                1.5,
            )),
        );
        return fields::paint_field(
            backend,
            theme,
            &dialog.input,
            rect,
            now_ms,
            label("pages.group"),
            true,
        );
    }
    if !view.menu {
        backend.fill_round_rect(
            Rect::xywh(0., 0., width, height),
            0.,
            Color::rgba_u8(0, 0, 0, 0.28),
        );
    }
    paint_kit_surface(
        backend,
        theme,
        rect,
        12.,
        Some(theme.popover),
        Some((theme.border, 1.)),
    );
    backend.save();
    backend.clip_rect(rect);
    if !view.menu {
        let mut heading = label(title(&dialog.panel)).to_owned();
        if let Panel::Append(id) | Panel::Delete(id) = &dialog.panel {
            if let Some(group) = state.page_group(id) {
                if matches!(dialog.panel, Panel::Delete(_)) && group.page_ids.is_empty() {
                    heading = label("pages.deleteEmpty").to_owned();
                }
                heading.push_str("   ·   ");
                heading.push_str(&group.name);
            }
        }
        backend.save();
        backend.clip_rect(Rect::xywh(left, top, wide - 42., 40.));
        text(backend, &heading, left + 18., top + 28., 15., fg);
        backend.restore();
        let close = close_rect(rect);
        let color = paint_ghost_button_feedback(backend, theme, close, hovered(close), false);
        draw_icon(
            backend,
            Icon::Close,
            close.origin + Point2D::new(6., 6.),
            16.,
            color,
            1.6,
        );
    }
    let replacing = matches!(dialog.panel, Panel::ReplaceStyles);
    let name_label = match dialog.panel {
        Panel::ReplaceStyles => "styles.newValue",
        Panel::RenameAudio(..) => "common.rename",
        _ => "pages.group",
    };
    for (filtering, input, placeholder) in [
        (false, &dialog.input, label(name_label)),
        (
            true,
            &dialog.filter,
            label(if replacing {
                "styles.filter"
            } else if view.pinned.is_some() {
                "pages.filterGroups"
            } else {
                "pages.filter"
            }),
        ),
    ] {
        let Some(area) = field_rect(dialog, rect, filtering) else {
            continue;
        };
        let active = dialog.filtering == filtering;
        let border = if active {
            (theme.primary, 1.5)
        } else {
            (theme.border, 1.)
        };
        paint_kit_surface(
            backend,
            theme,
            area,
            6.,
            Some(theme.background),
            Some(border),
        );
        let inactive;
        let input = if active {
            input
        } else {
            inactive = TextInputState::with_text(input.text());
            &inactive
        };
        if let Some(snapshot) =
            fields::paint_field(backend, theme, input, area, now_ms, placeholder, active)
        {
            geometry = Some(snapshot);
        }
    }
    if view.items.is_empty() && view.rows > 0 {
        text(
            backend,
            label(if replacing {
                "styles.none"
            } else if view.pinned.is_some() {
                "pages.noGroups"
            } else {
                "pages.noPages"
            }),
            left + 24.,
            top + view.start + 24.,
            13.,
            muted,
        );
    }
    for (offset, item) in view.items.iter().enumerate() {
        let index = view.top + offset;
        let row_top = top + view.start + (index - view.top) as f32 * ROW;
        let row = Rect::xywh(left + 7., row_top, wide - 14., ROW - 1.);
        if matches!(item.action, Action::Open(Panel::Delete(_))) {
            backend.fill_rect(
                Rect::xywh(row.origin.x, row_top - 1., row.size.x, 1.),
                theme.border,
            );
        }
        let checked = matches!(item.action,Action::Check(page) | Action::Style(page) if dialog.checked.contains(&page));
        let enabled = item.action.enabled(state);
        if checked || (enabled && index == dialog.cursor) {
            backend.fill_round_rect(
                row,
                6.,
                if checked {
                    theme.row_selected
                } else {
                    theme.button_hover
                },
            );
        }
        if checked && enabled && index == dialog.cursor {
            backend.fill_round_rect(row, 6., theme.button_hover);
        }
        let mut indent = 18.;
        if matches!(item.action, Action::Check(_)) {
            let check = Rect::xywh(left + 20., row_top + 8., 16., 16.);
            paint_kit_surface(
                backend,
                theme,
                check,
                4.,
                Some(if checked {
                    theme.primary
                } else {
                    theme.background
                }),
                Some((if checked { theme.primary } else { theme.border }, 1.)),
            );
            if checked {
                draw_icon(
                    backend,
                    Icon::Check,
                    check.origin + Point2D::new(2., 2.),
                    12.,
                    theme.primary_foreground,
                    1.8,
                );
            }
            indent = 47.;
        }
        if let Action::Style(style) = item.action {
            if let Some(color) = styles::swatch(dialog, style) {
                let swatch = Rect::xywh(left + 20., row_top + 8., 16., 16.);
                paint_kit_surface(
                    backend,
                    theme,
                    swatch,
                    4.,
                    Some(color),
                    Some((theme.border, 1.)),
                );
            }
            indent = 47.;
        }
        let color = if !enabled {
            muted.with_alpha(0.55)
        } else if matches!(item.action, Action::Open(Panel::Delete(_))) {
            theme.destructive
        } else {
            fg
        };
        backend.save();
        backend.clip_rect(row);
        text(
            backend,
            &item.label,
            left + indent,
            row_top + 21.,
            13.,
            color,
        );
        backend.restore();
    }
    if view.total > view.rows {
        let unit = ROW * view.rows as f32 / view.total as f32;
        let thumb = (unit * view.rows as f32).max(12.);
        let position =
            (ROW * view.rows as f32 - thumb) * view.top as f32 / (view.total - view.rows) as f32;
        backend.fill_round_rect(
            Rect::xywh(left + wide - 7., top + view.start + position, 3., thumb),
            1.5,
            muted,
        );
    }
    if !view.menu {
        let count = dialog.checked.len();
        let danger = matches!(dialog.panel, Panel::Delete(_));
        let invalid_name =
            !view.valid && dialog.before_preedit.is_none() && matches!(dialog.panel, Panel::Create);
        let mut hint = String::new();
        let mut bad_value = false;
        match &dialog.panel {
            Panel::ReplaceStyles => (hint, bad_value) = styles::hint(state, dialog),
            Panel::Create | Panel::Append(_) => {
                let creating = matches!(dialog.panel, Panel::Create);
                let first = dialog.checked.iter().min().map_or(0, |index| index + 1);
                hint = label(if invalid_name {
                    "pages.invalidName"
                } else if creating && count == 0 {
                    "pages.emptyHint"
                } else if creating {
                    "pages.selection"
                } else {
                    "pages.selected"
                })
                .replace("{{count}}", &count.to_string())
                .replace("{{first}}", &first.to_string());
            }
            Panel::Delete(id) => {
                let total = state.page_group(id).map_or(0, |group| group.page_ids.len());
                hint = label(if !view.valid {
                    "pages.keepOne"
                } else if total == 0 {
                    "pages.confirmEmpty"
                } else {
                    "pages.confirmDelete"
                })
                .replace("{{count}}", &total.to_string());
            }
            _ => {}
        };
        if !hint.is_empty() {
            text(
                backend,
                &hint,
                left + 18.,
                bottom - 62.,
                12.,
                if danger || invalid_name || bad_value {
                    theme.destructive
                } else {
                    muted
                },
            );
        }
        let buttons = Buttons::new(state, dialog, rect);
        if let Some((area, item)) = &view.pinned {
            backend.fill_rect(
                Rect::xywh(left + 16., bottom - 61., wide - 32., 1.),
                theme.border,
            );
            let enabled = item.action.enabled(state);
            let color = paint_ghost_button_feedback(
                backend,
                theme,
                *area,
                enabled && (dialog.confirm || hovered(*area)),
                false,
            );
            let color = if enabled { color } else { muted };
            let icon = if matches!(item.action, Action::New(_)) {
                Icon::Plus
            } else {
                Icon::ArrowUpRight
            };
            if area.size.x > 36. {
                draw_icon(
                    backend,
                    icon,
                    area.origin + Point2D::new(6., 9.),
                    14.,
                    color,
                    1.5,
                );
                let label_area = Rect::xywh(
                    area.origin.x + 20.,
                    area.origin.y,
                    area.size.x - 20.,
                    area.size.y,
                );
                button_label(backend, &item.label, label_area, color);
            }
        }
        let cancel = buttons.cancel;
        paint_kit_surface(
            backend,
            theme,
            cancel,
            7.,
            Some(theme.background),
            Some((
                if danger && !dialog.confirm {
                    theme.primary
                } else {
                    theme.border
                },
                1.,
            )),
        );
        paint_ghost_button_feedback(backend, theme, cancel, hovered(cancel), false);
        button_label(backend, label("common.cancel"), cancel, fg);
        if let Some((submit, action)) = buttons.submit {
            let color = if !view.valid {
                theme.muted
            } else if danger {
                theme.destructive
            } else {
                theme.primary
            };
            backend.fill_round_rect(submit, 7., color);
            if view.valid && hovered(submit) {
                backend.fill_round_rect(submit, 7., Color::rgba_u8(0, 0, 0, 0.12));
            }
            button_label(
                backend,
                action,
                submit,
                if !view.valid {
                    muted
                } else if danger {
                    theme.destructive_foreground
                } else {
                    theme.primary_foreground
                },
            );
        }
    }
    backend.restore();
    geometry
}
