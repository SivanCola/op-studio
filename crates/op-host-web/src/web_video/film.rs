//! The film strips of the timeline's videos, drawn from a second element that
//! seeks through each recording while the first one plays it.

use super::{new_element, ObjectUrl, Sketch};
use crate::listener::{add_listener, Listener};
use jian_widgets::VideoFrame;
use op_editor_core::video_tracks::VideoMeta;
use op_editor_ui::widgets::video_frames::{set_film_strips, FilmStrip};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::JsValue;
use web_sys::HtmlVideoElement;

type Shown = Rc<RefCell<Vec<(Arc<str>, FilmStrip)>>>;

#[derive(Default)]
pub(super) struct Films {
    jobs: Vec<Job>,
    shown: Shown,
    next_id: u64,
}

impl Films {
    /// Take over this thread's film strips.
    pub(super) fn install() -> Self {
        let films = Self::default();
        let shown = films.shown.clone();
        set_film_strips(Box::new(move |source| {
            (shown.borrow().iter())
                .find(|(known, _)| Arc::ptr_eq(known, source))
                .map(|(_, film)| film.clone())
        }));
        films
    }

    /// Draw the next picture of each video whose element is ready for it.
    pub(super) fn sync(&mut self, videos: &[(&str, &VideoMeta)]) {
        let sources: Vec<_> = (videos.iter())
            .map(|(_, video)| (video.src.as_arc(), video.source_duration_ms))
            .collect();
        let wanted =
            |known: &Arc<str>| sources.iter().any(|(source, _)| Arc::ptr_eq(source, known));
        self.jobs.retain(|job| wanted(&job.source));
        self.shown.borrow_mut().retain(|(source, _)| wanted(source));
        for (source, duration_ms) in &sources {
            if !(self.jobs.iter()).any(|job| Arc::ptr_eq(&job.source, source)) {
                self.jobs.push(Job::new(source.clone(), *duration_ms));
            }
        }
        for job in &mut self.jobs {
            let Some(frame) = job.next_picture(self.next_id) else {
                continue;
            };
            self.next_id += 1;
            let film = FilmStrip {
                frame,
                count: job.count,
                ready: job.ready,
            };
            let mut shown = self.shown.borrow_mut();
            shown.retain(|(source, _)| !Arc::ptr_eq(source, &job.source));
            shown.push((job.source.clone(), film));
        }
    }
}

struct Job {
    source: Arc<str>,
    step_s: f64,
    count: u32,
    ready: u32,
    film: Vec<u8>,
    /// Gone once the film is complete or the browser cannot play it, which
    /// the canvas reports.
    reel: Option<Reel>,
}

struct Reel {
    element: HtmlVideoElement,
    sketch: Sketch,
    asked: bool,
    _listeners: Vec<Listener>,
    _url: ObjectUrl,
}

impl Job {
    fn new(source: Arc<str>, duration_ms: u64) -> Self {
        let reel = Reel::new(&source)
            .inspect_err(|error| web_sys::console::warn_2(&"[video] no film".into(), error))
            .ok();
        let count = op_video::film_count(duration_ms);
        Self {
            source,
            step_s: duration_ms as f64 / 1000.0 / f64::from(count),
            count,
            ready: 0,
            film: Vec::new(),
            reel,
        }
    }

    fn next_picture(&mut self, id: u64) -> Option<VideoFrame> {
        const HAVE_CURRENT_DATA: u16 = 2;
        let reel = self.reel.as_mut()?;
        let element = &reel.element;
        if element.ready_state() < HAVE_CURRENT_DATA || element.seeking() {
            return None;
        }
        if !std::mem::replace(&mut reel.asked, true) {
            element.set_current_time((f64::from(self.ready) + 0.5) * self.step_s);
            return None;
        }
        reel.asked = false;
        let (width, height) = reel.sketch.draw(element, op_video::FILM_EDGE).ok()??;
        let picture = (reel.sketch.context)
            .get_image_data(0.0, 0.0, f64::from(width), f64::from(height))
            .ok()?
            .data()
            .0;
        let row = width as usize * 4;
        let film_row = row * self.count as usize;
        self.film.resize(film_row * height as usize, 0);
        let left = row * self.ready as usize;
        for (to, from) in (self.film.chunks_exact_mut(film_row)).zip(picture.chunks_exact(row)) {
            to[left..left + row].copy_from_slice(from);
        }
        self.ready += 1;
        let rgba = self.film.as_slice().into();
        if self.ready == self.count {
            self.reel = None;
            self.film = Vec::new();
        } else {
            // The next picture is asked for on the next frame.
            crate::repaint_coalescer::request();
        }
        Some(VideoFrame {
            width: width * self.count,
            height,
            id,
            rgba,
        })
    }
}

impl Reel {
    fn new(source: &str) -> Result<Self, JsValue> {
        let bytes = op_video::embedded_bytes(source)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let url = ObjectUrl::video(&bytes)?;
        let element = new_element()?;
        element.set_muted(true);
        let mut listeners = Vec::new();
        for ready in ["loadeddata", "seeked"] {
            add_listener::<web_sys::Event, _, _>(&element, ready, &mut listeners, move |_| {
                crate::repaint_coalescer::request()
            })?;
        }
        element.set_src(&url.0);
        Ok(Self {
            element,
            sketch: Sketch::new()?,
            asked: false,
            _listeners: listeners,
            _url: url,
        })
    }
}

impl Drop for Reel {
    fn drop(&mut self) {
        super::release(&self.element);
    }
}
