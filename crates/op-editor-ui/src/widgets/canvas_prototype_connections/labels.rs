use super::*;
use op_editor_core::prototype::AnnotationDetails;

const PAPER: Color = Color {
    r: 1.,
    g: 0.978,
    b: 0.935,
    a: 1.,
};
const BODY: Color = Color {
    r: 0.36,
    g: 0.26,
    b: 0.17,
    a: 1.,
};
const ROW: f32 = 19.;

fn wrap(text: &str, width: f32, limit: usize) -> (Vec<String>, f32) {
    let mut lines = Vec::new();
    let mut current = String::new();
    let mut widest = 0f32;
    let mut used = 0.;
    for ch in text.chars().filter(|ch| *ch != '\r') {
        let advance = match ch {
            ' ' | 'i' | 'l' | '.' | ',' | ':' => 4.5,
            'W' | 'M' | 'm' | 'w' | '@' => 13.,
            _ if ch.is_ascii_uppercase() => 10.,
            _ if ch.is_ascii() => 8.5,
            _ => 13.5,
        };
        if ch == '\n' || used + advance > width {
            if lines.len() + 1 >= limit {
                current.pop();
                current.push('…');
                break;
            }
            widest = widest.max(used);
            lines.push(std::mem::take(&mut current));
            used = 0.;
            if ch == '\n' || ch == ' ' {
                continue;
            }
        }
        current.push(ch);
        used += advance;
    }
    lines.push(current);
    (lines, widest.max(used))
}

fn compact(link: &Link, point: Point2D, scale: f32) -> (Rect, Vec<String>) {
    let LinkKind::Annotation { label, details, .. } = &link.kind else {
        return (square(point, 0.), Vec::new());
    };
    if details.element {
        return (square(point, 12. * scale), Vec::new());
    }
    let extra = if details.description.is_empty() {
        22.
    } else {
        40.
    };
    let limit = details.max_width.unwrap_or(260.).clamp(120., 480.);
    let (lines, widest) = wrap(label, limit - extra, 3);
    let width = (widest + extra).min(limit) * scale;
    let height = (24. + (lines.len() - 1) as f32 * ROW) * scale;
    (
        Rect::xywh(point.x - width * 0.5, point.y - height * 0.5, width, height),
        lines,
    )
}

pub(super) fn compact_rect(link: &Link, point: Point2D, scale: f32) -> Rect {
    compact(link, point, scale).0
}

fn line(cx: &mut PaintCx<'_>, text: &str, position: Point2D, color: Color) {
    let run = TextLayout::single_run(text, "system-ui", 13., color.to_jian(), Point2D::ZERO);
    cx.backend.draw_text(&run, position);
}

pub(super) fn paint(cx: &mut PaintCx<'_>, point: Point2D, link: &Link, selected: bool) {
    let LinkKind::Annotation { details, .. } = &link.kind else {
        return;
    };
    let (rect, lines) = compact(link, point, 1.);
    let radius = if details.element {
        7.
    } else if lines.len() == 1 {
        13.
    } else {
        10.
    };
    cx.backend.fill_round_rect(rect, radius, NOTE);
    if selected || details.element {
        cx.backend
            .stroke_round_rect(rect, radius, Color::WHITE, 1.5);
    }
    if details.element {
        draw_icon(
            cx.backend,
            Icon::FileText,
            square(point, 7.).origin,
            14.,
            LABEL_INK,
            1.65,
        );
        return;
    }
    let mut left = rect.origin.x + 11.;
    if !details.description.is_empty() {
        draw_icon(
            cx.backend,
            Icon::FileText,
            Point2D::new(left - 1., point.y - 6.5),
            13.,
            LABEL_INK,
            1.4,
        );
        left += 18.;
    }
    for (index, text) in lines.iter().enumerate() {
        let offset = if lines.len() == 1 {
            (rect.origin.x + rect.size.x
                - 11.
                - left
                - text_metrics::measure_chrome(cx.backend, text, 13.))
                * 0.5
        } else {
            0.
        };
        line(
            cx,
            text,
            Point2D::new(left + offset, rect.origin.y + 16.5 + index as f32 * ROW),
            LABEL_INK,
        );
    }
    if selected {
        cx.backend.fill_round_rect(
            Rect::xywh(rect.origin.x + rect.size.x - 6., point.y - 5., 2., 10.),
            1.,
            LABEL_INK,
        );
    }
}

pub(super) struct Card {
    pub rect: Rect,
    lines: Vec<String>,
    title: usize,
    visible: usize,
}

impl Card {
    pub fn new(link: &Link, point: Point2D, scale: f32, canvas: Option<Rect>) -> Self {
        let LinkKind::Annotation { label, details, .. } = &link.kind else {
            unreachable!()
        };
        let anchor = compact_rect(link, point, scale);
        let width = details
            .max_width
            .unwrap_or(290.)
            .clamp(120., 480.)
            .min(canvas.map_or(480., |area| (area.size.x - 12.).max(60.)));
        let (mut lines, _) = wrap(label, width - 28., usize::MAX);
        if !details.element
            && !details.description.is_empty()
            && !compact(link, point, scale)
                .1
                .last()
                .is_some_and(|text| text.ends_with('…'))
        {
            lines.clear();
        }
        let title = lines.len();
        if !details.description.is_empty() {
            lines.extend(wrap(&details.description, width - 28., usize::MAX).0);
        }
        let mut left = point.x - width * 0.5;
        let mut top = point.y + anchor.size.y * 0.5 + 6.;
        let mut visible = lines.len();
        if let Some(area) = canvas {
            let bottom = area.origin.y + area.size.y - 6.;
            left = left.clamp(
                area.origin.x + 6.,
                (area.origin.x + area.size.x - width - 6.).max(area.origin.x + 6.),
            );
            let above = anchor.origin.y - area.origin.y - 12.;
            if above < 22. {
                top += 32.;
            }
            let below = bottom - top;
            let rows = (((above - 32.).max(below) - 18.) / ROW).clamp(1., 12.) as usize;
            visible = visible.min(rows);
            let height = visible as f32 * ROW + 18.;
            if below < height && above - 32. > below {
                top = anchor.origin.y - 38. - height;
            }
            top = top.clamp(area.origin.y, (bottom - height).max(area.origin.y));
        }
        Self {
            rect: Rect::xywh(left, top, width, visible as f32 * ROW + 18.),
            lines,
            title,
            visible,
        }
    }
    pub fn max_scroll(&self) -> usize {
        self.lines.len() - self.visible
    }
    pub fn paint(&self, cx: &mut PaintCx<'_>, scroll: usize) {
        let rect = self.rect;
        let first = scroll.min(self.max_scroll());
        cx.backend.fill_round_rect(rect, 10., PAPER);
        cx.backend.stroke_round_rect(rect, 10., NOTE, 1.25);
        cx.backend.save();
        cx.backend.clip_rect(rect);
        for (index, text) in self.lines.iter().skip(first).take(self.visible).enumerate() {
            let top = rect.origin.y
                + index as f32 * ROW
                + if first + index >= self.title && first < self.title {
                    3.
                } else {
                    0.
                };
            if first + index == self.title && index > 0 && self.title > 0 {
                cx.backend.fill_rect(
                    Rect::xywh(rect.origin.x + 12., top + 7., rect.size.x - 24., 1.),
                    Color { a: 0.35, ..NOTE },
                );
            }
            line(
                cx,
                text,
                Point2D::new(rect.origin.x + 12., top + 23.),
                if index + first < self.title {
                    LABEL_INK
                } else {
                    BODY
                },
            );
        }
        if self.max_scroll() > 0 {
            let track = rect.size.y - 16.;
            let thumb = (track * self.visible as f32 / self.lines.len() as f32).max(8.);
            let offset = (track - thumb) * first as f32 / self.max_scroll() as f32;
            cx.backend.fill_round_rect(
                Rect::xywh(
                    rect.origin.x + rect.size.x - 6.,
                    rect.origin.y + 8. + offset,
                    3.,
                    thumb,
                ),
                1.5,
                NOTE,
            );
        }
        cx.backend.restore();
    }
}

pub(super) fn resize(drag: &LinkDrag) -> Option<f32> {
    let (Adjustment::Resize, width, scale) = drag.adjustment? else {
        return None;
    };
    Some(
        (width + 2. * (drag.cursor.0 - drag.pressed_at.0) / scale)
            .clamp(AnnotationDetails::MIN_WIDTH, AnnotationDetails::MAX_WIDTH),
    )
}

pub(super) fn expanded(state: &EditorState, link: &Link) -> bool {
    matches!(&link.kind,LinkKind::Annotation{id,..} if state.editor_ui.prototype.expanded_note.as_ref()==Some(id))
}
pub(super) fn edge(rect: Rect, point: Point2D) -> bool {
    (rect.origin.x + rect.size.x - 3. - point.x).abs() <= 5.
        && (center(rect).y - point.y).abs() <= rect.size.y * 0.5
}

pub(super) fn card_visible(state: &EditorState, link: &Link, point: Point2D, now: u64) -> bool {
    let ui = &state.editor_ui;
    if ui.prototype.drag.is_some() || state.ui.layer_rename.is_some() {
        return false;
    }
    expanded(state, link)
        || (ui
            .prototype
            .hover
            .is_some_and(|hover| hover.label == "flow.peek" && hover.center == (point.x, point.y))
            && tooltip::deadline(ui).is_some_and(|deadline| now >= deadline))
}

pub(super) fn peek(
    state: &EditorState,
    scene: &LayoutScene,
    canvas: Rect,
    point: Point2D,
    now: u64,
) -> Option<(Point2D, &'static str)> {
    let ui = &state.editor_ui;
    if !tooltip::eligible(ui)
        || !ui.connection_visibility().annotations()
        || !ui.prototype_connections_visible()
        || !canvas.contains(point)
        || state.ui.layer_rename.is_some()
        || state.tool != Tool::Select
    {
        return None;
    }
    let links = state.prototype_links();
    if !links.iter().any(Link::annotation) {
        return None;
    }
    let view = CanvasViewport::from_editor(state, scene);
    if view.node_drag_overlay.is_some() {
        return None;
    }
    let geometry = retained::geometry(state, &view, canvas, &links);
    let scale = label_scale(state, geometry.zoom);
    for (link, path) in retained::paths(&geometry, &links, state, canvas)
        .into_iter()
        .rev()
    {
        let LinkKind::Annotation { label, details, .. } = &link.kind else {
            continue;
        };
        if expanded(state, link) {
            continue;
        }
        if card_visible(state, link, path.middle, now) {
            let card = Card::new(link, path.middle, scale, Some(canvas));
            let rect = card.rect;
            if Rect::xywh(
                rect.origin.x,
                rect.origin.y - 7.,
                rect.size.x,
                rect.size.y + 14.,
            )
            .contains(point)
            {
                return Some((path.middle, "flow.peek"));
            }
        }
        if compact_rect(link, path.middle, scale).contains(point)
            && (details.element || !details.description.is_empty() || label.chars().count() > 8)
        {
            return Some((path.middle, "flow.peek"));
        }
    }
    None
}

pub fn wheel(
    state: &mut EditorState,
    scene: &LayoutScene,
    viewport: Point2D,
    point: Point2D,
    delta: f32,
    now: u64,
) -> bool {
    let ui = &state.editor_ui;
    if !tooltip::eligible(ui)
        || !ui.prototype_connections_visible()
        || !ui.connection_visibility().annotations()
        || (ui.prototype.expanded_note.is_none()
            && ui
                .prototype
                .hover
                .is_none_or(|hit| hit.label != "flow.peek"))
    {
        return false;
    }
    let canvas = crate::widgets::host_canvas_geometry::canvas_rect(state, viewport.x, viewport.y);
    let links = state.prototype_links();
    let geometry = retained::geometry(
        state,
        &CanvasViewport::from_editor(state, scene),
        canvas,
        &links,
    );
    for (link, path) in retained::paths(&geometry, &links, state, canvas) {
        if !link.annotation() || !card_visible(state, link, path.middle, now) {
            continue;
        }
        let card = Card::new(
            link,
            path.middle,
            label_scale(state, geometry.zoom),
            Some(canvas),
        );
        if card.rect.contains(point) {
            let scroll = &mut state.editor_ui.prototype.note_scroll;
            *scroll = if delta > 0. {
                scroll.saturating_sub(2)
            } else {
                (*scroll + 2).min(card.max_scroll())
            };
            return true;
        }
    }
    false
}
