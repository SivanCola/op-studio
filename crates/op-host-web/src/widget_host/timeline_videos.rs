//! Connects the browser's `<video>` elements (`web_video`) with the shared
//! widgets: what the timeline shows, and who draws its pictures.

use super::WidgetHost;
use jian_widgets::VideoFrame;
use op_editor_core::video_import::VideoPlace;
use op_editor_core::video_tracks::{collect_videos, VideoMeta};
use op_editor_core::EditorState;
use op_editor_ui::widgets::host_canvas_geometry::{canvas_doc_point, motion_timeline_shown};
use op_editor_ui::widgets::video_frames;
use std::sync::Arc;

pub(crate) use op_editor_ui::widgets::video_frames::{place_of, FilmStrip};

/// The videos on the open timeline with their layers' ids; none while it is
/// closed.
pub(crate) fn shown_videos(state: &EditorState) -> Vec<(&str, &VideoMeta)> {
    let trigger = state.editor_ui.motion_timeline.clip_trigger();
    match (state.motion_timeline_scope(), trigger) {
        (Some(root), Some(trigger)) if motion_timeline_shown(state) => {
            collect_videos(root, &trigger)
        }
        _ => Vec::new(),
    }
}

/// Draw this thread's canvas videos from `picture`, which is given the place
/// of a layer.
pub(crate) fn draw_canvas_with(picture: impl Fn(u64) -> Option<VideoFrame> + 'static) {
    video_frames::set_canvas_pictures(Box::new(move |request| picture(request.place)));
}

/// Draw this thread's film strips from `film`, which is given a recording.
pub(crate) fn draw_films_with(film: impl Fn(&Arc<str>) -> Option<FilmStrip> + 'static) {
    video_frames::set_film_strips(Box::new(film));
}

impl WidgetHost {
    /// Where on the canvas a video dropped at `(x, y)` lands: the middle of
    /// its view when the drop missed the canvas.
    pub(crate) fn video_drop_place(&self, x: f32, y: f32, viewport: (f32, f32)) -> VideoPlace {
        canvas_doc_point(&self.editor_state, x, y, viewport.0, viewport.1)
            .map_or(VideoPlace::View, |point| {
                VideoPlace::Point(point.x.into(), point.y.into())
            })
    }
}
