//! Video embedded in a document.
//!
//! [`Recording`] reads the MP4 or MOV container and is available everywhere.
//! Desktop hosts also decode pictures with [`PictureReader`] and
//! [`VideoPlayer`], and import files with [`import_video`]; browsers decode
//! with their own `<video>` element.

// Browsers and phones read recordings without decoding their pictures.
#![cfg_attr(
    not(any(target_os = "macos", target_os = "linux", target_os = "windows")),
    allow(dead_code)
)]

mod boxes;
mod error;
mod recording;
mod sample_table;

#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod film;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod import;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod pixels;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod player;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
mod reader;

pub use error::VideoError;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub use film::Film;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub use import::import_video;
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub use player::{source_identity, VideoPlayer};
#[cfg(any(target_os = "macos", target_os = "linux", target_os = "windows"))]
pub use reader::PictureReader;
pub use recording::{embedded_bytes, ColorSpace, Recording, Rotation};

/// File name extensions offered by pickers and accepted from drops.
pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "mov", "m4v", "webm", "mkv", "avi"];

/// Whether a file's name says it is a video.
pub fn is_video_name(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        (VIDEO_EXTENSIONS.iter()).any(|known| known.eq_ignore_ascii_case(extension))
    })
}

/// Largest file that can be embedded.
pub const MAX_VIDEO_BYTES: u64 = 32 * 1024 * 1024;

/// Longest recording, matching the longest MP4 export.
pub const MAX_VIDEO_DURATION_MS: u64 = 600_000;

/// Longest edge of a picture in a film, twice what a timeline row shows.
pub const FILM_EDGE: u32 = 160;

/// How many pictures a recording's film has. Picture `n` shows the middle of
/// the recording's `n`th equal part. Side by side they fit one texture.
pub fn film_count(duration_ms: u64) -> u32 {
    (duration_ms / 250).clamp(1, 24) as u32
}

#[cfg(test)]
mod tests {
    use super::is_video_name;

    #[test]
    fn a_video_is_known_by_its_extension() {
        assert!(is_video_name("Clip.MOV") && is_video_name("a.b.webm"));
        assert!(!is_video_name("mp4") && !is_video_name("clip.mp4.op"));
    }
}
