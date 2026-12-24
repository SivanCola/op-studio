//! The button above the lanes that adds a video or a recording, and its menu.

use crate::theme::Theme;
use crate::widgets::icons::Icon;
use crate::widgets::motion_timeline::MotionTimelineView;
use crate::widgets::motion_timeline_layout::MENU_ROW_H;
use crate::widgets::motion_timeline_layout::{LABEL_W, RULER_H};
use crate::widgets::motion_timeline_menu::{LaneMenu, LaneMenuRow, MENU_PAD};
use crate::widgets::motion_timeline_paint::{icon_at, text};
use crate::widgets::{text_metrics, PaintCx};
use crate::Rect;
use op_editor_core::audio_request::VoiceoverProvider;
use op_editor_core::{EditorState, Locale};

/// Something the timeline can take in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineMedia {
    Video,
    Audio,
    Voiceover(VoiceoverProvider),
}

/// What this platform can add: recordings are made and imported by native
/// tools, videos in the browser too, and phones add neither.
const MEDIA: &[TimelineMedia] = if cfg!(any(
    target_os = "macos",
    target_os = "linux",
    target_os = "windows"
)) {
    &[
        TimelineMedia::Video,
        TimelineMedia::Audio,
        TimelineMedia::Voiceover(VoiceoverProvider::System),
        TimelineMedia::Voiceover(VoiceoverProvider::Neural),
    ]
} else if cfg!(target_arch = "wasm32") {
    &[TimelineMedia::Video]
} else {
    &[]
};

impl TimelineMedia {
    fn describe(self) -> (Icon, &'static str) {
        match self {
            Self::Video => (Icon::Film, "video.import"),
            Self::Audio => (Icon::Music, "audio.import"),
            Self::Voiceover(VoiceoverProvider::System) => (Icon::MessageSquare, "audio.generate"),
            Self::Voiceover(VoiceoverProvider::Neural) => (Icon::Sparkles, "audio.neural"),
        }
    }
}

pub type AddMenu = LaneMenu<TimelineMedia>;

pub(crate) fn button(ruler_row_x: f32, ruler_y: f32) -> Option<Rect> {
    (!MEDIA.is_empty()).then(|| {
        Rect::xywh(
            ruler_row_x + 6.0,
            ruler_y + 3.0,
            LABEL_W - 12.0,
            RULER_H - 6.0,
        )
    })
}

pub(crate) fn menu(state: &EditorState) -> Option<AddMenu> {
    let locale = state.editor_ui.effective_locale();
    state
        .editor_ui
        .motion_timeline
        .add_menu_open
        .then(|| LaneMenu {
            node_id: String::new(),
            item_id: String::new(),
            rows: MEDIA.iter().map(|media| row(*media, locale)).collect(),
        })
}

fn row(media: TimelineMedia, locale: Locale) -> LaneMenuRow<TimelineMedia> {
    let (icon, key) = media.describe();
    LaneMenuRow::new(op_i18n::translate(locale, key), media).icon(icon)
}

/// The menu drops from the button.
pub(crate) fn menu_layout(menu: &AddMenu, button: Rect) -> (Rect, Vec<Rect>) {
    let height = menu.rows.len() as f32 * MENU_ROW_H + MENU_PAD * 2.0;
    menu.layout(
        button.origin.x,
        button.origin.y + button.size.y + 4.0 + height,
    )
}

/// Pressing the button adds the only thing there is, or lists them.
pub(crate) fn press(state: &mut EditorState, was_open: bool) {
    match MEDIA {
        [only] => add(state, *only),
        _ => state.editor_ui.motion_timeline.add_menu_open = !was_open,
    }
}

pub(crate) fn add(state: &mut EditorState, media: TimelineMedia) {
    match media {
        TimelineMedia::Video => state.request_native_video(),
        TimelineMedia::Audio => state.request_native_audio(None),
        TimelineMedia::Voiceover(provider) => state.request_native_audio(Some(provider)),
    }
}

/// The button, or what is being prepared in its place.
pub(crate) fn paint(cx: &mut PaintCx<'_>, theme: &Theme, view: &MotionTimelineView, rect: Rect) {
    let busy = match (view.video_busy, view.audio_busy) {
        (true, _) => Some("video.busy"),
        (false, true) => Some("audio.busy"),
        (false, false) => None,
    };
    let add = match MEDIA {
        [only] => only.describe().1,
        _ => "media.add",
    };
    let (glyph, key, color) = match busy {
        Some(key) => (Icon::Loader, key, theme.muted_foreground),
        None => (Icon::Plus, add, theme.foreground),
    };
    if view.add_menu.is_some() {
        cx.backend.fill_round_rect(rect, 5.0, theme.button_hover);
    }
    icon_at(cx, glyph, rect.origin.x + 7.0, rect, theme.muted_foreground);
    let label = op_i18n::translate(view.locale, key);
    let label = text_metrics::fit_chrome(cx.backend, label, rect.size.x - 32.0, 12.0);
    text(cx, &label, rect.origin.x + 25.0, rect, 12.0, color);
}
