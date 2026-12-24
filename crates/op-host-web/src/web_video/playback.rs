//! One `<video>` element per timeline video, kept at the playhead.

use super::film::Films;
use super::{new_element, ObjectUrl, Sketch};
use crate::listener::{add_listener, Listener};
use jian_widgets::VideoFrame;
use op_editor_core::video_tracks::{
    audible_segments, collect_videos, picture_position_ms, VideoMeta, VideoSegment,
};
use op_editor_core::EditorState;
use op_editor_ui::widgets::host_canvas_geometry::motion_timeline_shown;
use op_editor_ui::widgets::video_frames::{place_of, set_canvas_pictures};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::HtmlVideoElement;

/// Longest edge of a picture on the canvas, in pixels.
const PICTURE_EDGE: u32 = 1280;

/// How far a playing element may drift from the playhead before it jumps.
const MAX_DRIFT_S: f64 = 0.25;

/// Recordings rarely hold more than 30 pictures a second, and reading one
/// back is the slowest step of a frame.
const PICTURE_GAP_S: f64 = 0.03;

type Pictures = Rc<RefCell<HashMap<u64, VideoFrame>>>;

pub(crate) struct CanvasVideos {
    players: HashMap<u64, Player>,
    pictures: Pictures,
    films: Films,
    next_picture: u64,
}

impl CanvasVideos {
    /// Take over this thread's canvas pictures.
    pub(crate) fn install() -> Self {
        let pictures = Pictures::default();
        let shown = pictures.clone();
        set_canvas_pictures(Box::new(move |request| {
            shown.borrow().get(&request.place).cloned()
        }));
        Self {
            players: HashMap::new(),
            pictures,
            films: Films::install(),
            next_picture: 0,
        }
    }

    /// Follow the timeline. Returns whether a video just turned out to be one
    /// this browser cannot play.
    pub(crate) fn sync(&mut self, state: &EditorState) -> bool {
        let timeline = &state.editor_ui.motion_timeline;
        let videos = match (state.motion_timeline_scope(), timeline.clip_trigger()) {
            (Some(root), Some(trigger)) if motion_timeline_shown(state) => {
                collect_videos(root, &trigger)
            }
            _ => Vec::new(),
        };
        self.films.sync(&videos);
        let mut wanted = Vec::with_capacity(videos.len());
        let mut newly_failed = false;
        for (id, video) in videos {
            let Some(position_ms) = picture_position_ms(&video.segments, timeline.playhead_ms)
            else {
                continue;
            };
            let place = place_of(id);
            wanted.push(place);
            let source = video.src.as_arc();
            let known = self.players.get(&place);
            if known.is_none_or(|player| !Arc::ptr_eq(&player.source, &source)) {
                self.pictures.borrow_mut().remove(&place);
                self.players.insert(place, Player::new(source));
            }
            let Some(player) = self.players.get_mut(&place) else {
                continue;
            };
            let sounding = timeline
                .playing
                .then(|| segment_at(video, timeline.playhead_ms))
                .flatten();
            player.follow(
                position_ms / 1000.0,
                sounding.map(|part| loudness(video, part)),
            );
            if let Some(frame) = player.new_picture(self.next_picture) {
                self.next_picture += 1;
                self.pictures.borrow_mut().insert(place, frame);
            }
            newly_failed |= player.failed.get() && !std::mem::replace(&mut player.reported, true);
        }
        self.players.retain(|place, _| wanted.contains(place));
        self.pictures
            .borrow_mut()
            .retain(|place, _| wanted.contains(place));
        newly_failed
    }
}

fn segment_at(video: &VideoMeta, time_ms: f64) -> Option<&VideoSegment> {
    video
        .segments
        .iter()
        .find(|part| (part.start_ms as f64..part.end_ms() as f64).contains(&time_ms))
}

/// The element's volume for a part; an element cannot amplify.
fn loudness(video: &VideoMeta, part: &VideoSegment) -> f64 {
    if audible_segments(video).any(|audible| audible.id == part.id) {
        f64::from(part.volume).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

struct Player {
    source: Arc<str>,
    element: Option<HtmlVideoElement>,
    sketch: Option<Sketch>,
    /// Where the element was last sent, in seconds.
    asked_s: Option<f64>,
    /// Where the latest picture was taken.
    pictured_s: Option<f64>,
    failed: Rc<Cell<bool>>,
    reported: bool,
    /// The browser refused sound without a click; the picture still plays.
    silenced: Rc<Cell<bool>>,
    refused: Closure<dyn FnMut(JsValue)>,
    _listeners: Vec<Listener>,
    _url: Option<ObjectUrl>,
}

impl Player {
    fn new(source: Arc<str>) -> Self {
        let silenced = Rc::new(Cell::new(false));
        let mute = silenced.clone();
        let refused = Closure::new(move |error: JsValue| {
            let name = error.dyn_ref::<js_sys::Error>().map(|error| error.name());
            // Pausing before playback starts also rejects, which is harmless.
            if name.is_some_and(|name| name == "NotAllowedError") {
                mute.set(true);
                crate::repaint_coalescer::request();
            }
        });
        let mut player = Self {
            source,
            element: None,
            sketch: None,
            asked_s: None,
            pictured_s: None,
            failed: Rc::default(),
            reported: false,
            silenced,
            refused,
            _listeners: Vec::new(),
            _url: None,
        };
        if let Err(error) = player.load() {
            web_sys::console::error_2(&"[video] cannot load".into(), &error);
            player.failed.set(true);
        }
        player
    }

    fn load(&mut self) -> Result<(), JsValue> {
        let bytes = op_video::embedded_bytes(&self.source)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let url = ObjectUrl::video(&bytes)?;
        let element = new_element()?;
        for ready in ["loadeddata", "seeked"] {
            add_listener::<web_sys::Event, _, _>(
                &element,
                ready,
                &mut self._listeners,
                move |_| crate::repaint_coalescer::request(),
            )?;
        }
        let failed = self.failed.clone();
        add_listener::<web_sys::Event, _, _>(&element, "error", &mut self._listeners, move |_| {
            failed.set(true);
            crate::repaint_coalescer::request();
        })?;
        // Without frames nothing would stop a hidden page's sound at the end of
        // its part. The next frame plays on from the playhead.
        let (document, hidden) = (super::document()?, element.clone());
        let page = document.clone();
        add_listener::<web_sys::Event, _, _>(
            &page,
            "visibilitychange",
            &mut self._listeners,
            move |_| {
                if document.hidden() {
                    let _ = hidden.pause();
                }
            },
        )?;
        element.set_src(&url.0);
        self.sketch = Some(Sketch::new()?);
        self._url = Some(url);
        self.element = Some(element);
        Ok(())
    }

    /// Show `target_s`; play from there at the given volume when it is set.
    fn follow(&mut self, target_s: f64, playing: Option<f64>) {
        let Some(element) = self.element.as_ref().filter(|_| !self.failed.get()) else {
            return;
        };
        let Some(volume) = playing else {
            if !element.paused() {
                let _ = element.pause();
                self.asked_s = None;
            }
            // Asking again during a seek would restart it, and dragging the
            // playhead would never show a picture.
            if self.asked_s != Some(target_s) && !element.seeking() {
                element.set_current_time(target_s);
                self.asked_s = Some(target_s);
            }
            return;
        };
        element.set_volume(volume);
        element.set_muted(volume == 0.0 || self.silenced.get());
        let drifted = (element.current_time() - target_s).abs() > MAX_DRIFT_S;
        if drifted && !element.seeking() {
            element.set_current_time(target_s);
        }
        self.asked_s = None;
        if element.paused() {
            if let Ok(started) = element.play() {
                let _ = started.catch(&self.refused);
            }
        }
    }

    fn new_picture(&mut self, id: u64) -> Option<VideoFrame> {
        const HAVE_CURRENT_DATA: u16 = 2;
        let element = self.element.as_ref()?;
        if element.ready_state() < HAVE_CURRENT_DATA || element.seeking() {
            return None;
        }
        let now_s = element.current_time();
        let gap = if element.paused() { 0.0 } else { PICTURE_GAP_S };
        if (self.pictured_s).is_some_and(|last| (now_s - last).abs() <= gap) {
            return None;
        }
        let sketch = self.sketch.as_ref()?;
        let (width, height) = sketch.draw(element, PICTURE_EDGE).ok()??;
        let pixels = sketch
            .context
            .get_image_data(0.0, 0.0, f64::from(width), f64::from(height))
            .ok()?;
        self.pictured_s = Some(now_s);
        Some(VideoFrame {
            width,
            height,
            id,
            rgba: pixels.data().0.into(),
        })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        if let Some(element) = &self.element {
            super::release(element);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_is_as_loud_as_an_element_can_play_it() {
        let part = |id: &str, volume, muted| VideoSegment {
            id: id.into(),
            start_ms: 100,
            trim_start_ms: 0,
            duration_ms: 400,
            volume,
            muted,
        };
        let mut video = op_editor_core::video_node_props::default_video_meta();
        video.has_audio = true;
        video.segments = vec![part("a", 0.5, false)];
        assert_eq!(segment_at(&video, 99.0), None);
        assert_eq!(segment_at(&video, 500.0), None);
        let first = segment_at(&video, 100.0).unwrap();
        assert_eq!(loudness(&video, first), 0.5);
        assert_eq!(loudness(&video, &part("a", 2.0, false)), 1.0);
        video.segments[0].muted = true;
        assert_eq!(loudness(&video, &video.segments[0]), 0.0);
    }
}
