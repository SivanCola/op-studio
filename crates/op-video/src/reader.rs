//! Pictures of one recording at any position.

use crate::pixels::{shrink, to_rgba};
use crate::sample_table::units;
use crate::{Recording, VideoError};
use jian_widgets::VideoFrame;
use rusty_h264_common::YuvFrame;
use rusty_h264_decoder::Decoder;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Pictures kept after decoding. Pictures are stored out of order by a few
/// places, so playing forwards finds most of them here.
const KEPT: usize = 10;

/// Pictures decoded beyond the one on screen while playing forwards.
const AHEAD: usize = 3;

/// Longest edge of the small copies that stand in while the exact picture is
/// being decoded, and how much memory they may take.
const ROUGH_EDGE: u32 = 480;
const ROUGH_BYTES: usize = 48 * 1024 * 1024;

/// How far from the wanted position a stand-in may be.
const ROUGH_MS: f64 = 250.0;

/// Decodes on demand. Moving forwards continues from the last picture; going
/// back or far ahead restarts at the nearest picture that allows it.
pub struct PictureReader {
    recording: Arc<Recording>,
    identity: u64,
    max_edge: u32,
    decoder: Decoder,
    /// The next picture to feed, in decoding order.
    next: usize,
    kept: Vec<(usize, YuvFrame)>,
    /// Small copies of the pictures decoded so far, if asked for.
    rough: Option<BTreeMap<usize, YuvFrame>>,
}

impl PictureReader {
    /// `identity` tells this recording's pictures apart from those of others.
    /// Pictures larger than `max_edge` are reduced.
    pub fn new(recording: Arc<Recording>, identity: u64, max_edge: u32) -> Self {
        Self {
            recording,
            identity,
            max_edge,
            decoder: Decoder::new(),
            next: usize::MAX,
            kept: Vec::new(),
            rough: None,
        }
    }

    /// Remember small copies of decoded pictures for [`Self::rough_picture`].
    pub(crate) fn keep_rough_pictures(&mut self) {
        self.rough = Some(BTreeMap::new());
    }

    pub fn recording(&self) -> &Recording {
        &self.recording
    }

    /// Identifies the picture shown at `position_ms` without decoding it.
    pub fn picture_id(&self, position_ms: f64) -> u64 {
        self.sample_id(self.recording.sample_at(position_ms))
    }

    fn sample_id(&self, sample: usize) -> u64 {
        self.identity ^ (sample as u64).wrapping_mul(GOLDEN)
    }

    pub fn picture_at(&mut self, position_ms: f64) -> Result<VideoFrame, VideoError> {
        if let Some(picture) = self.kept_picture(position_ms) {
            return Ok(picture);
        }
        let target = self.recording.sample_at(position_ms);
        self.approach(position_ms)?;
        while self.next <= target {
            self.approach(position_ms)?;
        }
        self.kept_picture(position_ms)
            .ok_or_else(|| VideoError::Decode("a picture is missing".into()))
    }

    /// The exact picture at `position_ms` if it is decoded already.
    pub(crate) fn kept_picture(&self, position_ms: f64) -> Option<VideoFrame> {
        let target = self.recording.sample_at(position_ms);
        let (_, picture) = self.kept.iter().find(|(sample, _)| *sample == target)?;
        Some(self.frame(picture, self.sample_id(target)))
    }

    /// A small picture shown near `position_ms`, if one was decoded before.
    pub(crate) fn rough_picture(&self, position_ms: f64) -> Option<VideoFrame> {
        let away = |sample: usize| (self.shown_ms(sample) - position_ms).abs();
        let (sample, picture) = (self.rough.as_ref()?.iter())
            .min_by(|(a, _), (b, _)| away(**a).total_cmp(&away(**b)))?;
        let id = self.sample_id(*sample) ^ ROUGH;
        (away(*sample) <= ROUGH_MS).then(|| self.frame(picture, id))
    }

    /// The picture decoded last, small.
    pub(crate) fn latest_picture(&self) -> Option<VideoFrame> {
        let (sample, picture) = self
            .rough
            .as_ref()?
            .get_key_value(&self.next.checked_sub(1)?)?;
        Some(self.frame(picture, self.sample_id(*sample) ^ ROUGH))
    }

    /// How many pictures have to be fed before the one at `position_ms` is
    /// decoded, and whether that starts over at an earlier one.
    pub(crate) fn distance(&self, position_ms: f64) -> (usize, bool) {
        let target = self.recording.sample_at(position_ms);
        if self.is_kept(target) {
            return (0, false);
        }
        let restart = self.recording.restart_before(target);
        if self.must_restart(target, restart) {
            (target + 1 - restart, true)
        } else {
            (target + 1 - self.next, false)
        }
    }

    fn frame(&self, picture: &YuvFrame, id: u64) -> VideoFrame {
        let recording = &self.recording;
        let pixels = to_rgba(picture, recording.color, recording.rotation, self.max_edge);
        VideoFrame {
            width: pixels.width,
            height: pixels.height,
            id,
            rgba: pixels.rgba,
        }
    }

    /// The picture at `position_ms`, or one that decodes on its own if it is
    /// no further away than `tolerance_ms`: much cheaper in a long recording.
    pub(crate) fn picture_near(
        &mut self,
        position_ms: f64,
        tolerance_ms: f64,
    ) -> Result<VideoFrame, VideoError> {
        let restart = self
            .recording
            .restart_before(self.recording.sample_at(position_ms));
        let restart_ms = self.shown_ms(restart);
        let near = (position_ms - restart_ms).abs() <= tolerance_ms;
        self.picture_at(if near { restart_ms } else { position_ms })
    }

    fn shown_ms(&self, sample: usize) -> f64 {
        self.recording.samples[sample].shown_ms
    }

    fn is_kept(&self, sample: usize) -> bool {
        self.kept.iter().any(|(kept, _)| *kept == sample)
    }

    fn must_restart(&self, target: usize, restart: usize) -> bool {
        self.next > target || self.next < restart
    }

    /// Decode one more picture on the way to the one at `position_ms`.
    pub(crate) fn approach(&mut self, position_ms: f64) -> Result<(), VideoError> {
        let target = self.recording.sample_at(position_ms);
        let restart = self.recording.restart_before(target);
        if self.must_restart(target, restart) {
            self.decoder = Decoder::new();
            self.decoder
                .decode(&self.recording.parameter_sets)
                .map_err(failed)?;
            self.next = restart;
        }
        // No picture depends on a disposable one, so passing it over makes a
        // long jump cheaper. Those near the end are decoded all the same:
        // stepping back from there then finds them ready.
        while self.next + KEPT <= target && self.is_disposable(self.next) {
            self.next += 1;
        }
        self.decode_next(target)
    }

    /// Decode one picture beyond the one at `position_ms`, unless enough of
    /// them are ready. Returns whether it did.
    pub(crate) fn look_ahead(&mut self, position_ms: f64) -> Result<bool, VideoError> {
        let target = self.recording.sample_at(position_ms);
        let now = self.shown_ms(target);
        let later = (self.kept.iter())
            .filter(|(sample, _)| self.shown_ms(*sample) > now)
            .count();
        if later >= AHEAD || self.next >= self.recording.samples.len() {
            return Ok(false);
        }
        self.decode_next(target)?;
        Ok(true)
    }

    /// Feed the next picture, keeping those around `target`.
    fn decode_next(&mut self, target: usize) -> Result<(), VideoError> {
        let sample = self.next;
        let recording = &self.recording;
        let mut stream = Vec::new();
        for unit in units(recording.sample_bytes(sample), recording.length_size) {
            stream.extend_from_slice(&[0, 0, 0, 1]);
            stream.extend_from_slice(unit);
        }
        let picture = self.decoder.decode(&stream).map_err(|error| {
            // The decoder's state is unknown now: start afresh next time.
            self.next = usize::MAX;
            failed(error)
        })?;
        self.next = sample + 1;
        let Some(picture) = picture else {
            return Ok(());
        };
        self.remember_rough(sample, target, &picture);
        if self.kept.len() == KEPT {
            if let Some(index) = self.furthest(self.kept.iter().map(|(kept, _)| *kept), target) {
                let (_, unused) = self.kept.swap_remove(index);
                self.decoder.recycle_frame(unused);
            }
        }
        self.kept.push((sample, picture));
        Ok(())
    }

    fn remember_rough(&mut self, sample: usize, target: usize, picture: &YuvFrame) {
        let Some(mut rough) = self.rough.take() else {
            return;
        };
        let small = (rough.remove(&sample)).unwrap_or_else(|| shrink(picture, ROUGH_EDGE));
        let limit = (ROUGH_BYTES / (small.y.len() * 3 / 2).max(1)).max(1);
        if rough.len() >= limit {
            let index = self.furthest(rough.keys().copied(), target);
            if let Some(unused) = index.and_then(|index| rough.keys().nth(index).copied()) {
                rough.remove(&unused);
            }
        }
        rough.insert(sample, small);
        self.rough = Some(rough);
    }

    /// Which of `samples` is shown furthest from `target`.
    fn furthest(&self, samples: impl Iterator<Item = usize>, target: usize) -> Option<usize> {
        let now = self.shown_ms(target);
        samples
            .map(|sample| (self.shown_ms(sample) - now).abs())
            .enumerate()
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(index, _)| index)
    }

    /// Whether the picture is never used to predict another.
    fn is_disposable(&self, sample: usize) -> bool {
        let sample = self.recording.sample_bytes(sample);
        let mut slices = units(sample, self.recording.length_size)
            .filter_map(|unit| unit.first())
            .filter(|head| matches!(*head & 0x1f, 1..=5))
            .peekable();
        slices.peek().is_some() && slices.all(|head| head & 0x60 == 0)
    }
}

/// 2^64 divided by the golden ratio: spreads consecutive pictures apart.
const GOLDEN: u64 = 0x9e37_79b9_7f4a_7c15;

/// Tells a stand-in from the exact picture.
const ROUGH: u64 = 1 << 63;

fn failed(error: rusty_h264_decoder::DecodeError) -> VideoError {
    VideoError::Decode(error.to_string())
}

#[cfg(test)]
#[path = "reader_tests.rs"]
mod tests;
