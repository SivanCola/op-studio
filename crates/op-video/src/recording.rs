//! What an MP4 or MOV file says about its picture track, without decoding it.

use crate::boxes::{be16, be32, be64, boxes, child, descend};
use crate::sample_table::{read_samples, Sample};
use crate::VideoError;
use base64::Engine as _;

/// Clockwise turn that brings the stored picture upright.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rotation {
    #[default]
    None,
    Quarter,
    Half,
    ThreeQuarter,
}

/// How the stored luma and chroma become RGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorSpace {
    pub bt709: bool,
    pub full_range: bool,
}

/// An H.264 recording and the location of each of its pictures.
pub struct Recording {
    data: Vec<u8>,
    /// Size at which the picture is meant to be shown, already turned upright.
    pub width: u32,
    pub height: u32,
    pub rotation: Rotation,
    pub color: ColorSpace,
    pub duration_ms: u64,
    pub has_audio: bool,
    /// Parameter sets every picture depends on, as an Annex B stream.
    pub(crate) parameter_sets: Vec<u8>,
    pub(crate) length_size: usize,
    /// In decoding order.
    pub(crate) samples: Vec<Sample>,
    /// Indices into `samples` in the order the pictures are shown.
    pub(crate) shown: Vec<u32>,
}

impl std::fmt::Debug for Recording {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Recording")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("rotation", &self.rotation)
            .field("duration_ms", &self.duration_ms)
            .field("has_audio", &self.has_audio)
            .field("pictures", &self.samples.len())
            .finish_non_exhaustive()
    }
}

impl Recording {
    /// Read the recording a `data:video/…;base64,…` URL carries.
    pub fn from_data_url(url: &str) -> Result<Self, VideoError> {
        Self::parse(embedded_bytes(url)?)
    }

    pub fn parse(data: Vec<u8>) -> Result<Self, VideoError> {
        let moov = child(&data, b"moov").ok_or(VideoError::Malformed("no movie header"))?;
        if child(moov, b"mvex").is_some() {
            return Err(VideoError::Unsupported("fragmented MP4".into()));
        }
        let movie_scale = child(moov, b"mvhd")
            .and_then(|header| clock(header).map(|(scale, _)| scale))
            .ok_or(VideoError::Malformed("no movie clock"))?;
        let tracks = || boxes(moov).filter(|entry| entry.kind == *b"trak");
        let has_audio = tracks().any(|track| handler(track.body) == Some(*b"soun"));
        let track = tracks()
            .find(|track| handler(track.body) == Some(*b"vide"))
            .ok_or(VideoError::Malformed("no picture track"))?
            .body;
        let layout = TrackHeader::read(track)?;
        let media = child(track, b"mdia").ok_or(VideoError::Malformed("no media"))?;
        let (scale, _) = child(media, b"mdhd")
            .and_then(clock)
            .ok_or(VideoError::Malformed("no media clock"))?;
        let table =
            descend(media, &[b"minf", b"stbl"]).ok_or(VideoError::Malformed("no sample table"))?;
        let coding = Coding::read(table)?;
        let edit = Edit::read(track, movie_scale)?;
        let samples = read_samples(table, &data, coding.length_size, |ticks| {
            (ticks - edit.media_start) as f64 * 1000.0 / f64::from(scale) + edit.delay_ms
        })?;

        let mut shown: Vec<u32> = (0..samples.len() as u32).collect();
        shown.sort_by(|a, b| {
            samples[*a as usize]
                .shown_ms
                .total_cmp(&samples[*b as usize].shown_ms)
        });
        let last = shown
            .last()
            .map(|index| &samples[*index as usize])
            .ok_or(VideoError::Malformed("no pictures"))?;
        let end = last.shown_ms + last.length_ms;
        let duration_ms = edit.length_ms.map_or(end, |length| end.min(length)).round();
        if !(1.0..=crate::MAX_VIDEO_DURATION_MS as f64).contains(&duration_ms) {
            return Err(VideoError::Duration);
        }

        // The header's size already includes the pixel shape; without one, the
        // stored size is used.
        let (stored_width, stored_height) = coding.size;
        let (width, height) = if layout.width > 0 && layout.height > 0 {
            (layout.width, layout.height)
        } else {
            (stored_width, stored_height)
        };
        let upright = match layout.rotation {
            Rotation::None | Rotation::Half => (width, height),
            Rotation::Quarter | Rotation::ThreeQuarter => (height, width),
        };
        Ok(Self {
            width: upright.0,
            height: upright.1,
            rotation: layout.rotation,
            color: coding.color,
            duration_ms: duration_ms as u64,
            has_audio,
            parameter_sets: coding.parameter_sets,
            length_size: coding.length_size,
            samples,
            shown,
            data,
        })
    }

    pub fn picture_count(&self) -> usize {
        self.samples.len()
    }

    /// When each picture appears, in the order they are shown.
    pub fn picture_times_ms(&self) -> impl Iterator<Item = f64> + '_ {
        self.shown
            .iter()
            .map(|index| self.samples[*index as usize].shown_ms)
    }

    /// The picture on screen at `position_ms`, as an index in decoding order.
    pub(crate) fn sample_at(&self, position_ms: f64) -> usize {
        // Positions are whole milliseconds while pictures start between them.
        let position = position_ms + 0.5;
        let after = self
            .shown
            .partition_point(|index| self.samples[*index as usize].shown_ms <= position);
        self.shown[after.saturating_sub(1)] as usize
    }

    /// The last picture at or before `sample` that decodes on its own.
    pub(crate) fn restart_before(&self, sample: usize) -> usize {
        self.samples[..=sample]
            .iter()
            .rposition(|sample| sample.restart)
            .unwrap_or(0)
    }

    pub(crate) fn sample_bytes(&self, sample: usize) -> &[u8] {
        let sample = &self.samples[sample];
        &self.data[sample.offset..sample.offset + sample.size]
    }
}

/// The file inside an embedded video.
pub fn embedded_bytes(url: &str) -> Result<Vec<u8>, VideoError> {
    let encoded = url
        .strip_prefix("data:video/")
        .and_then(|rest| rest.split_once(";base64,"))
        .ok_or(VideoError::Unsupported(
            "the video is not embedded in the document".into(),
        ))?
        .1;
    let limit = crate::MAX_VIDEO_BYTES;
    if encoded.len() as u64 > limit / 3 * 4 + 8 {
        return Err(VideoError::FileSize {
            bytes: encoded.len() as u64 / 4 * 3,
        });
    }
    base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .map_err(|_| VideoError::Malformed("embedded data"))
}

/// `(ticks per second, length in ticks)` from `mvhd` or `mdhd`.
fn clock(header: &[u8]) -> Option<(u32, u64)> {
    let (scale, length) = if *header.first()? == 1 {
        (be32(header, 20)?, be64(header, 24)?)
    } else {
        (be32(header, 12)?, u64::from(be32(header, 16)?))
    };
    (scale > 0).then_some((scale, length))
}

fn handler(track: &[u8]) -> Option<[u8; 4]> {
    descend(track, &[b"mdia", b"hdlr"])?
        .get(8..12)?
        .try_into()
        .ok()
}

struct TrackHeader {
    width: u32,
    height: u32,
    rotation: Rotation,
}

impl TrackHeader {
    fn read(track: &[u8]) -> Result<Self, VideoError> {
        const BROKEN: VideoError = VideoError::Malformed("track header");
        let header = child(track, b"tkhd").ok_or(BROKEN)?;
        let matrix = if header.first() == Some(&1) { 52 } else { 40 };
        let cell = |index: usize| be32(header, matrix + index * 4).map(|value| value as i32);
        let (Some(a), Some(b), Some(c), Some(d)) = (cell(0), cell(1), cell(3), cell(4)) else {
            return Err(BROKEN);
        };
        let rotation = match (a.signum(), b.signum(), c.signum(), d.signum()) {
            (1, 0, 0, 1) | (0, 0, 0, 0) => Rotation::None,
            (0, 1, -1, 0) => Rotation::Quarter,
            (-1, 0, 0, -1) => Rotation::Half,
            (0, -1, 1, 0) => Rotation::ThreeQuarter,
            _ => return Err(VideoError::Unsupported("mirrored picture".into())),
        };
        // 16.16 fixed point.
        let size =
            |at| be32(header, matrix + at).map_or(0, |value| value.saturating_add(0x8000) >> 16);
        Ok(Self {
            width: size(36),
            height: size(40),
            rotation,
        })
    }
}

struct Edit {
    /// Media tick shown at the start of the recording.
    media_start: i64,
    /// Blank time before it.
    delay_ms: f64,
    length_ms: Option<f64>,
}

impl Edit {
    fn read(track: &[u8], movie_scale: u32) -> Result<Self, VideoError> {
        const BROKEN: VideoError = VideoError::Malformed("edit list");
        let mut edit = Self {
            media_start: 0,
            delay_ms: 0.0,
            length_ms: None,
        };
        let Some(list) = descend(track, &[b"edts", b"elst"]) else {
            return Ok(edit);
        };
        let wide = list.first() == Some(&1);
        let count = be32(list, 4).ok_or(BROKEN)?;
        let milliseconds = |ticks: u64| ticks as f64 * 1000.0 / f64::from(movie_scale);
        let mut found = false;
        for index in 0..count as usize {
            let at = 8 + index * if wide { 20 } else { 12 };
            let (length, start) = if wide {
                (be64(list, at), be64(list, at + 8).map(|v| v as i64))
            } else {
                (
                    be32(list, at).map(u64::from),
                    be32(list, at + 4).map(|v| i64::from(v as i32)),
                )
            };
            let (Some(length), Some(start)) = (length, start) else {
                return Err(BROKEN);
            };
            if start < 0 && !found {
                edit.delay_ms += milliseconds(length);
            } else if !found {
                found = true;
                edit.media_start = start;
                // Zero means "to the end" in files written while recording.
                edit.length_ms = (length > 0).then(|| edit.delay_ms + milliseconds(length));
            } else {
                return Err(VideoError::Unsupported("several edits".into()));
            }
        }
        Ok(edit)
    }
}

struct Coding {
    size: (u32, u32),
    color: ColorSpace,
    parameter_sets: Vec<u8>,
    length_size: usize,
}

impl Coding {
    fn read(table: &[u8]) -> Result<Self, VideoError> {
        const BROKEN: VideoError = VideoError::Malformed("sample description");
        /// Fixed fields of a picture entry before its own boxes.
        const FIXED: usize = 78;
        let list = child(table, b"stsd").ok_or(BROKEN)?;
        if be32(list, 4) != Some(1) {
            return Err(VideoError::Unsupported("several picture formats".into()));
        }
        let entry = list
            .get(8..)
            .and_then(|list| boxes(list).next())
            .ok_or(BROKEN)?;
        if !matches!(&entry.kind, b"avc1" | b"avc3") {
            return Err(VideoError::Unsupported(codec_name(entry.kind)));
        }
        let size = (
            u32::from(be16(entry.body, 24).ok_or(BROKEN)?),
            u32::from(be16(entry.body, 26).ok_or(BROKEN)?),
        );
        let extra = entry.body.get(FIXED..).ok_or(BROKEN)?;
        let config = child(extra, b"avcC").ok_or(BROKEN)?;
        // Baseline, Main, Extended and High store 8-bit 4:2:0 pictures.
        if !matches!(config.get(1), Some(66 | 77 | 88 | 100)) {
            return Err(VideoError::Unsupported("H.264 beyond 8-bit 4:2:0".into()));
        }
        let length_size = usize::from(config.get(4).ok_or(BROKEN)? & 3) + 1;
        let mut parameter_sets = Vec::new();
        let mut at = 5;
        for mask in [0x1f, 0xff] {
            let count = config.get(at).ok_or(BROKEN)? & mask;
            at += 1;
            for _ in 0..count {
                let length = usize::from(be16(config, at).ok_or(BROKEN)?);
                let unit = config.get(at + 2..at + 2 + length).ok_or(BROKEN)?;
                parameter_sets.extend_from_slice(&[0, 0, 0, 1]);
                parameter_sets.extend_from_slice(unit);
                at += 2 + length;
            }
        }
        Ok(Self {
            size,
            color: color_space(child(extra, b"colr"), size.1),
            parameter_sets,
            length_size,
        })
    }
}

/// Recordings without a colour note follow the usual split by picture height.
fn color_space(note: Option<&[u8]>, height: u32) -> ColorSpace {
    let kind = note.and_then(|note| note.get(..4));
    let matrix = note.and_then(|note| be16(note, 8));
    ColorSpace {
        bt709: match (kind, matrix) {
            (Some(b"nclx" | b"nclc"), Some(1)) => true,
            (Some(b"nclx" | b"nclc"), Some(5 | 6)) => false,
            _ => height >= 720,
        },
        full_range: kind == Some(b"nclx")
            && note
                .and_then(|note| note.get(10))
                .is_some_and(|v| v >> 7 == 1),
    }
}

fn codec_name(kind: [u8; 4]) -> String {
    match &kind {
        b"hvc1" | b"hev1" => "HEVC (H.265)".into(),
        b"av01" => "AV1".into(),
        b"vp08" | b"vp09" => "VP9".into(),
        other => String::from_utf8_lossy(other).trim().to_owned(),
    }
}

#[cfg(test)]
#[path = "recording_tests.rs"]
mod tests;
