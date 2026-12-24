//! Bring a picked or dropped file into the document. The file must be one the
//! desktop app and MP4 export read too, so the container is checked here and
//! not only by the browser.

use super::{new_element, ObjectUrl, Sketch};
use crate::dom_io::{js_bytes, open_file_picker, read_file, ReadMode};
use crate::listener::{add_listener, now_ms_perf, Listener};
use crate::repaint_ctx::RepaintContext;
use base64::Engine as _;
use op_editor_core::editor_toast::EditorToastLevel;
use op_editor_core::video_import::{NativeVideoRequest, VideoAsset};
use op_video::{Recording, VideoError};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::JsValue;

/// Longest edge of a poster in pixels.
const POSTER_EDGE: u32 = 2048;

/// A browser that neither shows a picture nor reports an error by then never
/// will.
const DECODE_TIMEOUT_MS: i32 = 20_000;

type InnerRc<C> = Rc<RefCell<C>>;

/// Serve the timeline's import button from inside the click that pressed it.
pub(crate) fn drain_pending_video_pick<C: RepaintContext + 'static>(inner: &InnerRc<C>) {
    let request = inner
        .borrow_mut()
        .host_mut()
        .editor_state_mut()
        .editor_ui
        .motion_timeline
        .video_request
        .take();
    let Some(request) = request else {
        return;
    };
    let accept: Vec<String> = op_video::VIDEO_EXTENSIONS
        .iter()
        .map(|extension| format!(".{extension}"))
        .collect();
    let inner = inner.clone();
    open_file_picker(
        &accept.join(","),
        Box::new(move |file| import_video(&inner, file, request)),
    );
}

pub(crate) fn import_video<C: RepaintContext + 'static>(
    inner: &InnerRc<C>,
    file: web_sys::File,
    request: NativeVideoRequest,
) {
    let bytes = file.size() as u64;
    if bytes == 0 || bytes > op_video::MAX_VIDEO_BYTES {
        report(inner, &VideoError::FileSize { bytes });
        return;
    }
    set_busy(inner, true);
    let name = file.name();
    let inner = inner.clone();
    read_file(
        file,
        ReadMode::Bytes,
        Box::new(move |value| {
            let Some(bytes) = js_bytes(&value) else {
                finish(&inner, &request, Err(VideoError::Io("no data".into())));
                return;
            };
            let recording = match Recording::parse(bytes.clone()) {
                Ok(recording) => recording,
                Err(error) => {
                    finish(&inner, &request, Err(error));
                    return;
                }
            };
            let url = ObjectUrl::video(&bytes);
            let finished = inner.clone();
            let poster_done = move |poster: Result<String, JsValue>| {
                let asset = poster
                    .map(|poster| VideoAsset {
                        name,
                        source: format!(
                            "data:video/mp4;base64,{}",
                            base64::engine::general_purpose::STANDARD.encode(&bytes)
                        )
                        .into(),
                        poster,
                        width: recording.width,
                        height: recording.height,
                        duration_ms: recording.duration_ms,
                        has_audio: recording.has_audio,
                    })
                    .map_err(|error| VideoError::Unsupported(format!("{error:?}")));
                finish(&finished, &request, asset);
            };
            match url {
                Ok(url) => take_poster(url, Box::new(poster_done)),
                Err(error) => poster_done(Err(error)),
            }
        }),
    );
}

fn finish<C: RepaintContext + 'static>(
    inner: &InnerRc<C>,
    request: &NativeVideoRequest,
    result: Result<VideoAsset, VideoError>,
) {
    set_busy(inner, false);
    match result {
        Ok(asset) => {
            let mut shell = inner.borrow_mut();
            let host = shell.host_mut();
            if host.editor_state().document_generation() == request.document_generation {
                host.editor_state_mut().insert_video(asset, request);
                host.mark_editor_state_dirty();
            }
        }
        Err(error) => {
            web_sys::console::warn_1(&format!("[video] {error}").into());
            report(inner, &error);
        }
    }
    crate::repaint_coalescer::request();
}

fn set_busy<C: RepaintContext + 'static>(inner: &InnerRc<C>, busy: bool) {
    let mut shell = inner.borrow_mut();
    let host = shell.host_mut();
    host.editor_state_mut().editor_ui.motion_timeline.video_busy = busy;
    host.mark_editor_state_dirty();
    crate::repaint_coalescer::request();
}

/// The message for a file that cannot be brought in. There is no converter
/// here, so every unreadable file gets the same advice.
fn message(error: &VideoError) -> &'static str {
    match error {
        VideoError::FileSize { bytes } if *bytes > op_video::MAX_VIDEO_BYTES => "video.errorSize",
        VideoError::Duration => "video.errorDuration",
        _ => "video.errorBrowser",
    }
}

fn report<C: RepaintContext + 'static>(inner: &InnerRc<C>, error: &VideoError) {
    let mut shell = inner.borrow_mut();
    let host = shell.host_mut();
    host.editor_state_mut().editor_ui.show_toast(
        message(error),
        vec![],
        EditorToastLevel::Warn,
        now_ms_perf(),
    );
    host.mark_editor_state_dirty();
    crate::repaint_coalescer::request();
}

type PosterDone = Box<dyn FnOnce(Result<String, JsValue>)>;

/// Everything that must outlive the wait for the first picture.
struct Waiting {
    done: PosterDone,
    _url: ObjectUrl,
    _listeners: Vec<Listener>,
}

/// Decode the first picture and hand it over as a PNG `data:` URL.
fn take_poster(url: ObjectUrl, done: PosterDone) {
    let element = match new_element() {
        Ok(element) => element,
        Err(error) => return done(Err(error)),
    };
    element.set_muted(true);
    let waiting = Rc::new(RefCell::new(None::<Waiting>));
    let settle = {
        let waiting = waiting.clone();
        let element = element.clone();
        move |shown: bool| {
            let Some(waited) = waiting.borrow_mut().take() else {
                return;
            };
            let poster = if shown {
                poster_of(&element)
            } else {
                Err(JsValue::from_str("the browser cannot decode it"))
            };
            // The running listener is one of these; free it after it returns.
            let Waiting {
                done,
                _url,
                _listeners,
            } = waited;
            wasm_bindgen_futures::spawn_local(async move { drop((_url, _listeners)) });
            done(poster);
        }
    };
    let mut listeners = Vec::new();
    let mut listening = Ok(());
    for (event, shown) in [("loadeddata", true), ("error", false)] {
        let settle = settle.clone();
        listening = listening.and_then(|()| {
            add_listener::<web_sys::Event, _, _>(&element, event, &mut listeners, move |_| {
                settle(shown);
            })
        });
    }
    if let Err(error) = listening {
        return done(Err(error));
    }
    let source = url.0.clone();
    *waiting.borrow_mut() = Some(Waiting {
        done,
        _url: url,
        _listeners: listeners,
    });
    element.set_src(&source);
    let give_up = wasm_bindgen::closure::Closure::once_into_js(move || settle(false));
    if let Some(window) = web_sys::window() {
        let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
            wasm_bindgen::JsCast::unchecked_ref(&give_up),
            DECODE_TIMEOUT_MS,
        );
    }
}

fn poster_of(element: &web_sys::HtmlVideoElement) -> Result<String, JsValue> {
    let sketch = Sketch::new()?;
    sketch
        .draw(element, POSTER_EDGE)?
        .ok_or_else(|| JsValue::from_str("the browser shows no picture"))?;
    sketch.canvas.to_data_url_with_type("image/png")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_failure_names_what_to_do_about_it() {
        let large = VideoError::FileSize { bytes: 1 << 30 };
        assert_eq!(message(&large), "video.errorSize");
        assert_eq!(message(&VideoError::Duration), "video.errorDuration");
        for unreadable in [
            VideoError::FileSize { bytes: 0 },
            VideoError::Malformed("moov"),
            VideoError::Unsupported("HEVC".into()),
        ] {
            assert_eq!(message(&unreadable), "video.errorBrowser");
        }
    }
}
