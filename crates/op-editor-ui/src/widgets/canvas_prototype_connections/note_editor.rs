use super::*;
use crate::widgets::{
    button::tokens_from_theme,
    editor_state_ext::{theme_for, translate},
    host_canvas_geometry::canvas_rect,
    property_panel_text_input, text_input,
    text_input_backend::BaselineAdjustingBackend,
};
use jian_widgets::components::text_area::TextArea;
use op_editor_core::ui_draft::LayerRenameState;

struct Form {
    outer: Rect,
    title: Rect,
    body: Rect,
}
impl Form {
    fn new(canvas: Rect, point: Point2D) -> Self {
        let width = (canvas.size.x - 12.).clamp(80., 330.);
        let height = 146.;
        let left = (point.x - width * 0.5).clamp(
            canvas.origin.x + 6.,
            (canvas.origin.x + canvas.size.x - width - 6.).max(canvas.origin.x + 6.),
        );
        let top = (point.y - 23.).clamp(
            canvas.origin.y + 6.,
            (canvas.origin.y + canvas.size.y - height - 6.).max(canvas.origin.y + 6.),
        );
        Self {
            outer: Rect::xywh(left, top, width, height),
            title: Rect::xywh(left + 9., top + 9., width - 18., 32.),
            body: Rect::xywh(left + 9., top + 49., width - 18., 88.),
        }
    }
}

pub(super) fn paint(
    cx: &mut PaintCx<'_>,
    state: &EditorState,
    canvas: Rect,
    point: Point2D,
    draft: &LayerRenameState,
    now_ms: u64,
) {
    let Some(note) = &draft.note else {
        return;
    };
    let theme = theme_for(&state.editor_ui);
    let form = Form::new(canvas, point);
    cx.backend.fill_round_rect(
        form.outer,
        12.,
        Color {
            a: 1.,
            ..theme.popover
        },
    );
    cx.backend.stroke_round_rect(form.outer, 12., NOTE, 1.5);
    let (title, body) = if note.editing_description {
        (&note.other, &draft.input)
    } else {
        (&draft.input, &note.other)
    };
    for (rect, focused) in [
        (form.title, !note.editing_description),
        (form.body, note.editing_description),
    ] {
        cx.backend.fill_round_rect(rect, 6., theme.background);
        cx.backend.stroke_round_rect(
            rect,
            6.,
            if focused { theme.primary } else { theme.border },
            1.,
        );
    }
    cx.backend.save();
    cx.backend
        .clip_rect(text_input::single_line_content_clip(form.title, 8.));
    property_panel_text_input::paint_text_input_view(
        cx,
        &theme,
        title,
        form.title,
        13.,
        8.,
        form.title.origin.y + 20.5,
        now_ms,
        "",
        !note.editing_description,
    );
    cx.backend.restore();
    let area = TextArea {
        state: body,
        placeholder: translate(&state.editor_ui, "flow.description"),
        focused: note.editing_description,
        font_size: 13.,
        now_ms,
        pad_x: 8.,
        max_visible_lines: 4,
    };
    let mut backend = BaselineAdjustingBackend {
        inner: cx.backend,
        baseline_delta_y: 13.,
    };
    area.paint(&mut backend, form.body, &tokens_from_theme(&theme));
}

pub fn press_editor(
    state: &mut EditorState,
    scene: &LayoutScene,
    viewport: Point2D,
    point: Point2D,
    now_ms: u64,
) -> bool {
    let Some(form) = form_for_draft(state, scene, viewport) else {
        return false;
    };
    if !form.outer.contains(point) {
        return false;
    }
    let Some(draft) = state.ui.layer_rename.as_mut() else {
        return false;
    };
    let Some(note) = &mut draft.note else {
        return false;
    };
    let body = form.body.contains(point);
    if !body && !form.title.contains(point) {
        return true;
    }
    if body != note.editing_description {
        std::mem::swap(&mut draft.input, &mut note.other);
        note.editing_description = body;
    }
    let offset = if body {
        text_input::multiline_byte_offset_at(&draft.input, form.body, point, 13., 8., 4)
    } else {
        text_input::single_line_byte_offset_at(&draft.input, form.title, point, 13., 8.)
    };
    if let Some(index) = offset {
        draft.input.set_caret(index, now_ms);
    }
    true
}
fn form_for_draft(state: &EditorState, scene: &LayoutScene, viewport: Point2D) -> Option<Form> {
    let draft = state.ui.layer_rename.as_ref()?;
    draft.note.as_ref()?;
    if !enabled(state) {
        return None;
    }
    let canvas = canvas_rect(state, viewport.x, viewport.y);
    let links = state.prototype_links();
    let link=links.iter().find(|link|matches!(&link.kind,LinkKind::Annotation{id,..} if draft.target==LayerContextTarget::Layer(id.clone())))?;
    if !state.editor_ui.connection_visibility().shows(link) {
        return None;
    }
    let geometry = retained::geometry(
        state,
        &CanvasViewport::from_editor(state, scene),
        canvas,
        &links,
    );
    Some(Form::new(canvas, geometry.route(link)?.middle))
}

pub fn note_ime_anchor(
    state: &EditorState,
    scene: &LayoutScene,
    viewport: Point2D,
) -> Option<Rect> {
    let form = form_for_draft(state, scene, viewport)?;
    let draft = state.ui.layer_rename.as_ref()?;
    if draft.note.as_ref()?.editing_description {
        Some(form.body)
    } else {
        Some(text_input::single_line_caret_rect(
            &draft.input,
            form.title,
            13.,
            8.,
        ))
    }
}
