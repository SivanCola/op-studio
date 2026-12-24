//! The pictures of timeline videos: which one each video shows at a time,
//! and where hosts plug in what decodes them.

use crate::layout_scene::SceneNode;
use jian_core::motion::ClipTrigger;
use jian_widgets::VideoFrame;
use op_editor_core::video_tracks::{picture_position_ms, starts_with};
use std::cell::RefCell;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// One video to draw: `place` names the layer it plays in.
pub struct PictureRequest<'a> {
    pub place: u64,
    pub source: &'a Arc<str>,
    /// Position in the recording.
    pub position_ms: f64,
}

/// Returns the picture to draw now, or `None` to keep the poster.
pub type PictureSource = dyn FnMut(PictureRequest<'_>) -> Option<VideoFrame>;

/// Small pictures of a whole recording, side by side in one image: picture
/// `n` shows the middle of the recording's `n`th equal part.
#[derive(Debug, Clone, PartialEq)]
pub struct FilmStrip {
    pub frame: VideoFrame,
    pub count: u32,
    /// How many are drawn so far, from the first.
    pub ready: u32,
}

/// Returns a recording's film strip once it has a picture.
pub type FilmStripSource = dyn FnMut(&Arc<str>) -> Option<FilmStrip>;

thread_local! {
    static FILM_STRIPS: RefCell<Option<Box<FilmStripSource>>> = const { RefCell::new(None) };
    static CANVAS_PICTURES: RefCell<Option<Box<PictureSource>>> = const { RefCell::new(None) };
}

/// Set what decodes the videos on this thread's canvas. Without it they show
/// their posters.
pub fn set_canvas_pictures(source: Box<PictureSource>) {
    CANVAS_PICTURES.with(|slot| *slot.borrow_mut() = Some(source));
}

/// Set what draws the film strips of this thread's timeline. Without it its
/// parts are plain.
pub fn set_film_strips(source: Box<FilmStripSource>) {
    FILM_STRIPS.with(|slot| *slot.borrow_mut() = Some(source));
}

pub(crate) fn film_strip(source: &Arc<str>) -> Option<FilmStrip> {
    FILM_STRIPS.with(|slot| slot.borrow_mut().as_mut()?(source))
}

/// The place name of a layer.
pub fn place_of(node_id: &str) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    node_id.hash(&mut hash);
    hash.finish()
}

/// Whether `node` or a visible layer in it holds a video `trigger` starts.
pub fn plays_video(node: &SceneNode, trigger: &ClipTrigger) -> bool {
    !node.hidden
        && (plays(node, trigger)
            || node
                .children
                .iter()
                .any(|child| plays_video(child, trigger)))
}

fn plays(node: &SceneNode, trigger: &ClipTrigger) -> bool {
    node.video.as_ref().is_some_and(|video| {
        !video.segments.is_empty() && starts_with(video.trigger, video.clip_id.as_deref(), trigger)
    })
}

/// Give every video under `node` that `trigger` starts its picture at
/// `time_ms`. Stops at the first error from `picture`.
pub fn fill_video_frames<E>(
    node: &mut SceneNode,
    trigger: &ClipTrigger,
    time_ms: f64,
    picture: &mut dyn FnMut(PictureRequest<'_>) -> Result<Option<VideoFrame>, E>,
) -> Result<(), E> {
    if node.hidden {
        return Ok(());
    }
    if plays(node, trigger) {
        let place = place_of(&node.id);
        if let Some(video) = &mut node.video {
            if let Some(position_ms) = picture_position_ms(&video.segments, time_ms) {
                video.frame = picture(PictureRequest {
                    place,
                    source: &video.src,
                    position_ms,
                })?;
            }
        }
    }
    for child in &mut node.children {
        fill_video_frames(child, trigger, time_ms, picture)?;
    }
    Ok(())
}

/// [`fill_video_frames`] from this thread's canvas source.
pub(crate) fn fill_canvas_frames(node: &mut SceneNode, trigger: &ClipTrigger, time_ms: f64) {
    CANVAS_PICTURES.with(|slot| {
        if let Some(source) = slot.borrow_mut().as_mut() {
            let mut picture =
                |request: PictureRequest<'_>| Ok::<_, std::convert::Infallible>(source(request));
            let Ok(()) = fill_video_frames(node, trigger, time_ms, &mut picture);
        }
    });
}

#[cfg(test)]
#[path = "video_frames_tests.rs"]
mod tests;
