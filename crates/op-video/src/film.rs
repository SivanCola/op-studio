//! Small pictures of a whole recording for a timeline.

use crate::{film_count, PictureReader, Recording, VideoError, FILM_EDGE};
use jian_widgets::VideoFrame;
use std::sync::Arc;

/// Pictures side by side in one image, drawn from the first on.
#[derive(Debug, Clone)]
pub struct Film {
    pub frame: VideoFrame,
    pub count: u32,
    pub ready: u32,
}

/// Decode the film of `recording`, handing it to `show` after each picture
/// until that returns false.
pub(crate) fn shoot(
    recording: Arc<Recording>,
    identity: u64,
    mut show: impl FnMut(Film) -> bool,
) -> Result<(), VideoError> {
    let count = film_count(recording.duration_ms);
    let step_ms = recording.duration_ms as f64 / f64::from(count);
    let mut reader = PictureReader::new(recording, identity, FILM_EDGE);
    let mut film = Vec::new();
    for index in 0..count {
        let middle_ms = (f64::from(index) + 0.5) * step_ms;
        let picture = reader.picture_near(middle_ms, step_ms / 2.0)?;
        let row = picture.width as usize * 4;
        let film_row = row * count as usize;
        film.resize(film_row * picture.height as usize, 0);
        let left = row * index as usize;
        for (to, from) in (film.chunks_exact_mut(film_row)).zip(picture.rgba.chunks_exact(row)) {
            to[left..left + row].copy_from_slice(from);
        }
        let shown = show(Film {
            frame: VideoFrame {
                width: picture.width * count,
                height: picture.height,
                id: identity ^ u64::from(index + 1),
                rgba: film.as_slice().into(),
            },
            count,
            ready: index + 1,
        });
        if !shown {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_film_fills_up_from_the_first_picture() {
        let data = include_bytes!("../fixtures/levels.mp4").to_vec();
        let recording = Arc::new(Recording::parse(data).unwrap());
        let count = film_count(recording.duration_ms);
        let mut films = Vec::new();
        shoot(recording, 7, |film| {
            films.push(film);
            true
        })
        .unwrap();
        assert_eq!(films.len(), count as usize);
        let last = &films.last().unwrap().frame;
        assert_eq!(last.rgba.len(), (last.width * last.height * 4) as usize);
        let one = last.width / count;
        let level = |index: u32| last.rgba[(index * one * 4) as usize];
        // The fixture gets lighter with time.
        assert!(
            level(count - 1) > level(0),
            "{} {}",
            level(0),
            level(count - 1)
        );
        let first = &films[0];
        assert_eq!((first.ready, first.count), (1, count));
        assert_ne!(first.frame.id, last.id);
    }

    #[test]
    fn long_recordings_spread_their_pictures() {
        assert_eq!(film_count(100), 1);
        assert_eq!(film_count(4_000), 16);
        assert_eq!(film_count(600_000), 24);
    }
}
