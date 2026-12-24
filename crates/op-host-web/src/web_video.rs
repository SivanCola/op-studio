//! Embedded video in the browser: the browser's own `<video>` elements decode
//! what the motion timeline shows and play its sound.

mod film;
mod import;
mod playback;

pub(crate) use import::{drain_pending_video_pick, import_video};
pub(crate) use playback::CanvasVideos;

use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlVideoElement};

/// An object URL that is released with its owner. Browsers play it with
/// seeking, which some refuse for a `data:` URL.
pub(crate) struct ObjectUrl(String);

impl ObjectUrl {
    fn video(bytes: &[u8]) -> Result<Self, JsValue> {
        let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
        let options = web_sys::BlobPropertyBag::new();
        options.set_type("video/mp4");
        let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &options)?;
        Ok(Self(web_sys::Url::create_object_url_with_blob(&blob)?))
    }
}

impl Drop for ObjectUrl {
    fn drop(&mut self) {
        let _ = web_sys::Url::revoke_object_url(&self.0);
    }
}

/// A detached element that only decodes.
fn new_element() -> Result<HtmlVideoElement, JsValue> {
    let element = document()?
        .create_element("video")?
        .dyn_into::<HtmlVideoElement>()?;
    element.set_attribute("playsinline", "")?;
    element.set_preload("auto");
    Ok(element)
}

/// Lets the browser free an element's decoder now rather than at collection.
fn release(element: &HtmlVideoElement) {
    let _ = element.pause();
    let _ = element.remove_attribute("src");
    element.load();
}

fn document() -> Result<web_sys::Document, JsValue> {
    web_sys::window()
        .and_then(|window| window.document())
        .ok_or_else(|| JsValue::from_str("document unavailable"))
}

/// Draws an element's current picture no larger than `max_edge`.
struct Sketch {
    canvas: HtmlCanvasElement,
    context: CanvasRenderingContext2d,
}

impl Sketch {
    fn new() -> Result<Self, JsValue> {
        let canvas = document()?
            .create_element("canvas")?
            .dyn_into::<HtmlCanvasElement>()?;
        let options = js_sys::Object::new();
        js_sys::Reflect::set(&options, &"willReadFrequently".into(), &JsValue::TRUE)?;
        let context = canvas
            .get_context_with_context_options("2d", &options)?
            .ok_or_else(|| JsValue::from_str("2d canvas unavailable"))?
            .dyn_into::<CanvasRenderingContext2d>()?;
        Ok(Self { canvas, context })
    }

    /// The size drawn, or `None` before the element has a picture.
    fn draw(
        &self,
        element: &HtmlVideoElement,
        max_edge: u32,
    ) -> Result<Option<(u32, u32)>, JsValue> {
        let Some((width, height)) = fitted(element.video_width(), element.video_height(), max_edge)
        else {
            return Ok(None);
        };
        if (self.canvas.width(), self.canvas.height()) != (width, height) {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
        }
        self.context
            .draw_image_with_html_video_element_and_dw_and_dh(
                element,
                0.0,
                0.0,
                f64::from(width),
                f64::from(height),
            )?;
        Ok(Some((width, height)))
    }
}

fn fitted(width: u32, height: u32, max_edge: u32) -> Option<(u32, u32)> {
    let longest = width.max(height);
    if width == 0 || height == 0 {
        return None;
    }
    let scale = (f64::from(max_edge) / f64::from(longest)).min(1.0);
    let edge = |length: u32| ((f64::from(length) * scale).round() as u32).max(1);
    Some((edge(width), edge(height)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_only_ever_made_smaller() {
        assert_eq!(fitted(640, 360, 1280), Some((640, 360)));
        assert_eq!(fitted(1920, 1080, 1280), Some((1280, 720)));
        assert_eq!(fitted(4000, 1, 1280), Some((1280, 1)));
        assert_eq!(fitted(0, 0, 1280), None);
    }
}
