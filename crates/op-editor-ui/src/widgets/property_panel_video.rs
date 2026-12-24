//! Video metadata section for an image-node property panel.
//!
//! The image's own `src` remains the poster and is intentionally read-only in
//! this section. Only the video URL and playback policy are editable.

use crate::theme::Theme;
use crate::widgets::icons::{draw_icon, Icon};
use crate::widgets::property_panel::{NodeSnapshot, PropertyPanelAction};
use crate::widgets::property_panel_inputs::{
    paint_input_with_prefix_focused_state, paint_section_divider, paint_section_label,
    INPUT_HEIGHT, INPUT_RADIUS, PAD_X, SECTION_GAP, SECTION_HEADER_HEIGHT,
};
use crate::widgets::property_panel_sections::EditContext;
use crate::widgets::{text_metrics, PaintCx};
use crate::{Point2D, Rect, TextLayout};
use op_editor_core::{PropertyFocus, VideoPlaybackField};

const NOTE_HEIGHT: f32 = 28.0;
const TOGGLE_ROW_HEIGHT: f32 = 24.0;
const TOGGLE_ROW_GAP: f32 = 4.0;

/// What the panel says about an image's video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoSection {
    /// A referenced video: its URL and playback policy.
    Playback,
    /// One edited on the motion timeline: a button that shows it there.
    Timeline,
    /// The same where there is no timeline: a note that says so.
    PosterOnly,
}

const EDIT_BUTTON_HEIGHT: f32 = 30.0;
const POSTER_NOTE_HEIGHT: f32 = 54.0;
const NOTE_LINE: f32 = 15.0;
/// The gap, divider and gap after the section.
const SECTION_END: f32 = 12.0 + 1.0 + SECTION_GAP;

impl VideoSection {
    pub fn of(snapshot: &NodeSnapshot, touch: bool) -> Option<Self> {
        snapshot
            .video
            .as_ref()
            .map(|video| match (video.on_timeline, touch) {
                (true, false) => Self::Timeline,
                (true, true) => Self::PosterOnly,
                (false, _) => Self::Playback,
            })
    }

    pub fn height(self) -> f32 {
        match self {
            Self::Playback => video_section_height(),
            Self::Timeline => SECTION_HEADER_HEIGHT + EDIT_BUTTON_HEIGHT + SECTION_END,
            Self::PosterOnly => SECTION_HEADER_HEIGHT + POSTER_NOTE_HEIGHT + SECTION_END,
        }
    }

    pub fn push_input_rects(
        self,
        inputs: &mut Vec<(PropertyFocus, Rect)>,
        x: f32,
        y: f32,
        width: f32,
    ) {
        if self == Self::Playback {
            push_video_input_rects(inputs, x, y, width);
        }
    }

    pub fn push_action_rects(
        self,
        actions: &mut Vec<(PropertyPanelAction, Rect)>,
        x: f32,
        y: f32,
        width: f32,
    ) {
        match self {
            Self::Playback => push_video_action_rects(actions, x, y, width),
            Self::Timeline => actions.push((
                PropertyPanelAction::EditVideo,
                edit_button(x, y + SECTION_HEADER_HEIGHT, width),
            )),
            Self::PosterOnly => {}
        }
    }
}

fn edit_button(x: f32, y: f32, width: f32) -> Rect {
    Rect::xywh(x + PAD_X, y, width - PAD_X * 2.0, EDIT_BUTTON_HEIGHT)
}

/// The way to a timeline video's edits.
pub fn paint_timeline_section(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    locale: op_editor_core::Locale,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let title = op_i18n::translate(locale, "video.title");
    let y = paint_section_label(cx, theme, title, x, y, width);
    let button = edit_button(x, y, width);
    cx.backend
        .fill_round_rect(button, INPUT_RADIUS, theme.primary);
    let label = op_i18n::translate(locale, "video.onTimeline");
    let label = text_metrics::fit_chrome(cx.backend, label, button.size.x - 40.0, 12.0);
    let label_w = text_metrics::measure_chrome(cx.backend, &label, 12.0);
    let left = button.origin.x + (button.size.x - label_w - 20.0) / 2.0;
    let color = theme.primary_foreground;
    let icon_y = button.origin.y + (EDIT_BUTTON_HEIGHT - 14.0) / 2.0;
    draw_icon(
        cx.backend,
        Icon::Scissors,
        Point2D::new(left, icon_y),
        14.0,
        color,
        1.5,
    );
    crate::widgets::motion_timeline_paint::text(cx, &label, left + 20.0, button, 12.0, color);
    let y = y + EDIT_BUTTON_HEIGHT + 12.0;
    paint_section_divider(cx, theme, x, y, width);
    y + 1.0 + SECTION_GAP
}

/// Say that this device shows only the poster of a timeline video.
pub fn paint_poster_note(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    locale: op_editor_core::Locale,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let title = op_i18n::translate(locale, "video.title");
    let y = paint_section_label(cx, theme, title, x, y, width);
    let note = Rect::xywh(x + PAD_X, y, width - PAD_X * 2.0, POSTER_NOTE_HEIGHT);
    cx.backend.fill_round_rect(note, INPUT_RADIUS, theme.muted);
    let lines = wrap(
        cx,
        op_i18n::translate(locale, "video.mobile"),
        (note.size.x - 16.0).max(1.0),
    );
    let top = note.origin.y + (note.size.y - lines.len() as f32 * NOTE_LINE) / 2.0;
    for (index, line) in lines.iter().enumerate() {
        let layout = TextLayout::single_run(
            line,
            "system-ui",
            11.0,
            (theme.muted_foreground).to_jian(),
            Point2D::new(0.0, 0.0),
        );
        let baseline = top + index as f32 * NOTE_LINE + 11.0;
        cx.backend
            .draw_text(&layout, Point2D::new(note.origin.x + 8.0, baseline));
    }
    let y = y + POSTER_NOTE_HEIGHT + 12.0;
    paint_section_divider(cx, theme, x, y, width);
    y + 1.0 + SECTION_GAP
}

/// Up to three lines, broken at spaces where the text has any.
fn wrap(cx: &mut PaintCx<'_>, text: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() && lines.len() < 2 {
        let mut end = rest.len();
        while text_metrics::measure_chrome(cx.backend, &rest[..end], 11.0) > width {
            let shorter = rest[..end].char_indices().next_back();
            match shorter {
                Some((at, _)) if at > 0 => end = at,
                _ => break,
            }
        }
        if end < rest.len() {
            end = rest[..end].rfind(' ').filter(|at| *at > 0).unwrap_or(end);
        }
        lines.push(rest[..end].to_owned());
        rest = rest[end..].trim_start();
    }
    if !rest.is_empty() {
        lines.push(text_metrics::fit_chrome(cx.backend, rest, width, 11.0));
    }
    lines
}

/// Height consumed by the Video section, including its divider and trailing
/// walker gap.
fn video_section_height() -> f32 {
    SECTION_HEADER_HEIGHT
        + INPUT_HEIGHT
        + 6.0
        + NOTE_HEIGHT
        + 6.0
        + TOGGLE_ROW_HEIGHT * 3.0
        + TOGGLE_ROW_GAP * 2.0
        + 12.0
        + 1.0
        + SECTION_GAP
}

/// Push the URL input and five playback-toggle hit rectangles.
fn push_video_input_rects(inputs: &mut Vec<(PropertyFocus, Rect)>, x: f32, y: f32, width: f32) {
    let usable_w = width - PAD_X * 2.0;
    let y = y + SECTION_HEADER_HEIGHT;
    let url = Rect {
        origin: Point2D::new(x + PAD_X, y),
        size: Point2D::new(usable_w, INPUT_HEIGHT),
    };
    inputs.push((PropertyFocus::VideoSrc, url));
}

/// Push the five playback-toggle hit rectangles.
fn push_video_action_rects(
    actions: &mut Vec<(PropertyPanelAction, Rect)>,
    x: f32,
    y: f32,
    width: f32,
) {
    let usable_w = width - PAD_X * 2.0;
    let half_w = (usable_w - 8.0) / 2.0;
    let mut y = y + SECTION_HEADER_HEIGHT + INPUT_HEIGHT + 6.0 + NOTE_HEIGHT + 6.0;
    push_toggle(
        actions,
        PropertyPanelAction::ToggleVideoAutoplay,
        x + PAD_X,
        y,
        half_w,
    );
    push_toggle(
        actions,
        PropertyPanelAction::ToggleVideoLoop,
        x + PAD_X + half_w + 8.0,
        y,
        half_w,
    );
    y += TOGGLE_ROW_HEIGHT + TOGGLE_ROW_GAP;
    push_toggle(
        actions,
        PropertyPanelAction::ToggleVideoMuted,
        x + PAD_X,
        y,
        half_w,
    );
    push_toggle(
        actions,
        PropertyPanelAction::ToggleVideoHoldLastFrame,
        x + PAD_X + half_w + 8.0,
        y,
        half_w,
    );
    y += TOGGLE_ROW_HEIGHT + TOGGLE_ROW_GAP;
    push_toggle(
        actions,
        PropertyPanelAction::ToggleVideoClickToReplay,
        x + PAD_X,
        y,
        usable_w,
    );
}

fn push_toggle(
    actions: &mut Vec<(PropertyPanelAction, Rect)>,
    action: PropertyPanelAction,
    x: f32,
    y: f32,
    width: f32,
) {
    actions.push((
        action,
        Rect {
            origin: Point2D::new(x, y),
            size: Point2D::new(width, TOGGLE_ROW_HEIGHT),
        },
    ));
}

/// Paint the selected image node's video metadata.
#[allow(clippy::too_many_arguments)]
pub fn paint_video_section(
    cx: &mut PaintCx<'_>,
    theme: &Theme,
    snapshot: &NodeSnapshot,
    edit: &EditContext<'_>,
    locale: op_editor_core::Locale,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let Some(video) = snapshot.video.as_ref() else {
        return y;
    };
    let mut y = paint_section_label(
        cx,
        theme,
        op_i18n::translate(locale, "video.title"),
        x,
        y,
        width,
    );
    let url_rect = Rect {
        origin: Point2D::new(x + PAD_X, y),
        size: Point2D::new(width - PAD_X * 2.0, INPUT_HEIGHT),
    };
    paint_input_with_prefix_focused_state(
        cx,
        theme,
        url_rect,
        op_i18n::translate(locale, "video.url"),
        edit.value_for(PropertyFocus::VideoSrc, &video.src),
        edit.focus == Some(PropertyFocus::VideoSrc),
        edit.caret_at(PropertyFocus::VideoSrc),
        edit.select_all_at(PropertyFocus::VideoSrc),
        edit.input_at(PropertyFocus::VideoSrc),
        edit.now_ms,
    );
    y += INPUT_HEIGHT + 6.0;

    let poster_note = Rect {
        origin: Point2D::new(x + PAD_X, y),
        size: Point2D::new(width - PAD_X * 2.0, NOTE_HEIGHT),
    };
    cx.backend
        .fill_round_rect(poster_note, INPUT_RADIUS, theme.muted);
    draw_icon(
        cx.backend,
        Icon::ImagePlus,
        Point2D::new(poster_note.origin.x + 7.0, poster_note.origin.y + 6.0),
        16.0,
        theme.muted_foreground,
        1.3,
    );
    let poster = TextLayout::single_run(
        op_i18n::translate(locale, "video.posterThisImage"),
        "system-ui",
        11.0,
        (theme.muted_foreground).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(
        &poster,
        Point2D::new(poster_note.origin.x + 29.0, poster_note.origin.y + 18.0),
    );
    y += NOTE_HEIGHT + 6.0;

    let usable_w = width - PAD_X * 2.0;
    let half_w = (usable_w - 8.0) / 2.0;
    paint_toggle(
        cx,
        theme,
        Rect {
            origin: Point2D::new(x + PAD_X, y),
            size: Point2D::new(half_w, TOGGLE_ROW_HEIGHT),
        },
        op_i18n::translate(locale, "video.autoplay"),
        video.autoplay,
    );
    paint_toggle(
        cx,
        theme,
        Rect {
            origin: Point2D::new(x + PAD_X + half_w + 8.0, y),
            size: Point2D::new(half_w, TOGGLE_ROW_HEIGHT),
        },
        op_i18n::translate(locale, "video.loop"),
        video.loop_video,
    );
    y += TOGGLE_ROW_HEIGHT + TOGGLE_ROW_GAP;
    paint_toggle(
        cx,
        theme,
        Rect {
            origin: Point2D::new(x + PAD_X, y),
            size: Point2D::new(half_w, TOGGLE_ROW_HEIGHT),
        },
        op_i18n::translate(locale, "video.muted"),
        video.muted,
    );
    paint_toggle(
        cx,
        theme,
        Rect {
            origin: Point2D::new(x + PAD_X + half_w + 8.0, y),
            size: Point2D::new(half_w, TOGGLE_ROW_HEIGHT),
        },
        op_i18n::translate(locale, "video.holdLastFrame"),
        video.hold_last_frame,
    );
    y += TOGGLE_ROW_HEIGHT + TOGGLE_ROW_GAP;
    paint_toggle(
        cx,
        theme,
        Rect {
            origin: Point2D::new(x + PAD_X, y),
            size: Point2D::new(usable_w, TOGGLE_ROW_HEIGHT),
        },
        op_i18n::translate(locale, "video.clickToReplay"),
        video.click_to_replay,
    );
    y += TOGGLE_ROW_HEIGHT + 12.0;
    paint_section_divider(cx, theme, x, y, width);
    y + 1.0 + SECTION_GAP
}

fn paint_toggle(cx: &mut PaintCx<'_>, theme: &Theme, rect: Rect, label: &str, checked: bool) {
    let box_size = 16.0;
    let box_rect = Rect {
        origin: Point2D::new(
            rect.origin.x,
            rect.origin.y + (rect.size.y - box_size) / 2.0,
        ),
        size: Point2D::new(box_size, box_size),
    };
    jian_widgets::components::checkbox::Checkbox {
        checked,
        enabled: true,
    }
    .paint(
        cx.backend,
        box_rect,
        &crate::widgets::button::tokens_from_theme(theme),
    );
    let label = text_metrics::fit_chrome(cx.backend, label, (rect.size.x - 22.0).max(0.0), 11.0);
    let layout = TextLayout::single_run(
        &label,
        "system-ui",
        11.0,
        (theme.foreground).to_jian(),
        Point2D::new(0.0, 0.0),
    );
    cx.backend.draw_text(
        &layout,
        Point2D::new(
            rect.origin.x + 22.0,
            rect.origin.y + rect.size.y / 2.0 + 4.0,
        ),
    );
}

/// Map one toggle action to its corresponding command field.
pub fn playback_field(action: &PropertyPanelAction) -> Option<VideoPlaybackField> {
    match action {
        PropertyPanelAction::ToggleVideoAutoplay => Some(VideoPlaybackField::Autoplay),
        PropertyPanelAction::ToggleVideoLoop => Some(VideoPlaybackField::Loop),
        PropertyPanelAction::ToggleVideoMuted => Some(VideoPlaybackField::Muted),
        PropertyPanelAction::ToggleVideoHoldLastFrame => Some(VideoPlaybackField::HoldLastFrame),
        PropertyPanelAction::ToggleVideoClickToReplay => Some(VideoPlaybackField::ClickToReplay),
        _ => None,
    }
}
