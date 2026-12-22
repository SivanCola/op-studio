use super::*;
use crate::widgets::text_input::{
    single_line_byte_offset_at, single_line_caret_rect, single_line_content_clip,
};

pub(super) fn field_rect(dialog: &PageDialog, rect: Rect, filtering: bool) -> Option<Rect> {
    if !filtering && dialog.inline.is_some() {
        return Some(rect);
    }
    let offset = match (&dialog.panel, filtering) {
        (
            Panel::Create | Panel::Rename(_) | Panel::RenameAudio(..) | Panel::ReplaceStyles,
            false,
        ) => 45.,
        (Panel::Create | Panel::ReplaceStyles, true) => 86.,
        (Panel::Transfer(_), true) if dialog.filtering => 48.,
        (Panel::Append(_), true) => 48.,
        _ => return None,
    };
    Some(Rect::xywh(
        rect.origin.x + 16.,
        rect.origin.y + offset,
        rect.size.x - 32.,
        32.,
    ))
}
pub(super) fn field_at(dialog: &PageDialog, rect: Rect, point: Point2D) -> Option<(bool, Rect)> {
    [false, true].into_iter().find_map(|filtering| {
        let area = field_rect(dialog, rect, filtering)?;
        area.contains(point).then_some((filtering, area))
    })
}

pub fn ime_anchor(
    dialog: &PageDialog,
    geometry: Option<&SingleLinePaintGeometry>,
    width: f32,
    height: f32,
) -> Option<Rect> {
    let input = dialog.active_field()?;
    let (rect, ..) = View::bounds(dialog, width, height, 0);
    let area = field_rect(dialog, rect, dialog.filtering)?;
    Some(
        geometry
            .filter(|snapshot| snapshot.rect() == area)
            .and_then(|snapshot| snapshot.caret_rect(input))
            .unwrap_or_else(|| single_line_caret_rect(input, area, FONT, PAD)),
    )
}

pub(super) fn byte_at(
    input: &TextInputState,
    area: Rect,
    point: Point2D,
    geometry: Option<&SingleLinePaintGeometry>,
) -> Option<usize> {
    if point.x <= area.origin.x {
        return Some(0);
    }
    if point.x >= area.origin.x + area.size.x {
        return Some(input.text().len());
    }
    let pos = Point2D::new(point.x, area.origin.y + area.size.y * 0.5);
    geometry
        .filter(|snapshot| snapshot.rect() == area)
        .and_then(|snapshot| snapshot.byte_offset_at(input, pos, true))
        .or_else(|| single_line_byte_offset_at(input, area, pos, FONT, PAD))
}

pub(super) fn paint_field(
    backend: &mut dyn RenderBackend,
    theme: &Theme,
    input: &TextInputState,
    area: Rect,
    now_ms: u64,
    placeholder: &str,
    active: bool,
) -> Option<SingleLinePaintGeometry> {
    backend.save();
    backend.clip_rect(single_line_content_clip(area, PAD));
    crate::widgets::property_panel_text_input::paint_text_input_view(
        &mut crate::widgets::PaintCx { backend },
        theme,
        input,
        area,
        FONT,
        PAD,
        area.origin.y + area.size.y * 0.5 + 5.,
        now_ms,
        placeholder,
        active,
    );
    let geometry =
        active.then(|| SingleLinePaintGeometry::measure(input, area, FONT, PAD, backend));
    if input.highlight_range().is_some() {
        if let Some(caret) = geometry
            .as_ref()
            .and_then(|snapshot| snapshot.caret_rect(input))
        {
            backend.fill_rect(caret, theme.foreground);
        }
    }
    backend.restore();
    geometry
}

pub fn hover(
    state: &mut EditorState,
    point: Point2D,
    geometry: Option<&SingleLinePaintGeometry>,
    width: f32,
    height: f32,
    now_ms: u64,
) -> bool {
    let Some(dialog) = state.page_nav.dialog.as_ref() else {
        return false;
    };
    let view = View::new(state, dialog, width, height);
    let dialog = state.page_nav.dialog.as_mut().unwrap();
    dialog.pointer = Some([point.x, point.y]);
    if dialog.selecting {
        if let Some(area) = field_rect(dialog, view.rect, dialog.filtering) {
            if let Some(byte) = byte_at(dialog.active_field().unwrap(), area, point, geometry) {
                dialog.field().drag_to(byte, now_ms);
            }
        }
    } else {
        dialog.cursor = view.row(point).unwrap_or(usize::MAX);
        if view.pinned.is_some() && dialog.cursor != usize::MAX {
            dialog.confirm = false;
        }
    }
    true
}
