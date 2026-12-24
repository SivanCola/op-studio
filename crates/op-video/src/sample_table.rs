//! Where each picture of a track is stored and when it is shown.

use crate::boxes::{be32, be64, child};
use crate::VideoError;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sample {
    pub offset: usize,
    pub size: usize,
    pub shown_ms: f64,
    pub length_ms: f64,
    /// Whether decoding can begin here.
    pub restart: bool,
}

/// Far above ten minutes at any real frame rate.
const MAX_SAMPLES: usize = 200_000;

const BROKEN: VideoError = VideoError::Malformed("sample table");

/// Read the tables in `table`. `milliseconds` maps a media tick to its
/// position in the recording.
pub(crate) fn read_samples(
    table: &[u8],
    data: &[u8],
    length_size: usize,
    milliseconds: impl Fn(i64) -> f64,
) -> Result<Vec<Sample>, VideoError> {
    let sizes = child(table, b"stsz").ok_or(BROKEN)?;
    let same_size = be32(sizes, 4).ok_or(BROKEN)?;
    let count = be32(sizes, 8).ok_or(BROKEN)? as usize;
    if count == 0 || count > MAX_SAMPLES {
        return Err(BROKEN);
    }
    let size_of = |index: usize| match same_size {
        0 => be32(sizes, 12 + index * 4),
        size => Some(size),
    };

    let mut samples = Vec::with_capacity(count);
    let mut times = Runs::new(child(table, b"stts"));
    let mut delays = Runs::new(child(table, b"ctts"));
    let mut decoded_at = 0_i64;
    let mut place = |offset: usize, size: usize| -> Result<(), VideoError> {
        let end = offset.checked_add(size).ok_or(BROKEN)?;
        let bytes = data.get(offset..end).ok_or(BROKEN)?;
        let length = i64::from(times.next().ok_or(BROKEN)?);
        // Version 0 declares delays unsigned, yet encoders store negative ones.
        let delay = i64::from(delays.next().unwrap_or(0) as i32);
        let shown = decoded_at + delay;
        samples.push(Sample {
            offset,
            size,
            shown_ms: milliseconds(shown),
            length_ms: milliseconds(shown + length) - milliseconds(shown),
            restart: starts_sequence(bytes, length_size),
        });
        decoded_at += length;
        Ok(())
    };

    let chunks = ChunkOffsets::new(table)?;
    let groups = child(table, b"stsc").ok_or(BROKEN)?;
    let group_count = be32(groups, 4).ok_or(BROKEN)? as usize;
    let mut index = 0;
    for group in 0..group_count {
        let at = 8 + group * 12;
        let first = be32(groups, at).ok_or(BROKEN)? as usize;
        let per_chunk = be32(groups, at + 4).ok_or(BROKEN)?;
        let next = if group + 1 < group_count {
            be32(groups, at + 12).ok_or(BROKEN)? as usize
        } else {
            chunks.count + 1
        };
        if first == 0 || next < first {
            return Err(BROKEN);
        }
        for chunk in first..next.min(chunks.count + 1) {
            let mut offset = chunks.get(chunk - 1).ok_or(BROKEN)?;
            for _ in 0..per_chunk {
                if index == count {
                    break;
                }
                let size = size_of(index).ok_or(BROKEN)? as usize;
                place(offset, size)?;
                offset += size;
                index += 1;
            }
        }
    }
    if index != count {
        return Err(BROKEN);
    }
    if !samples[0].restart {
        return Err(VideoError::Unsupported(
            "the first picture depends on another".into(),
        ));
    }
    Ok(samples)
}

/// Whether a picture resets the decoder (an IDR picture). The container's own
/// list of sync samples also names pictures that later ones may reach past.
fn starts_sequence(sample: &[u8], length_size: usize) -> bool {
    units(sample, length_size).any(|unit| unit.first().is_some_and(|head| head & 0x1f == 5))
}

/// The NAL units of one length-prefixed picture.
pub(crate) fn units(sample: &[u8], length_size: usize) -> impl Iterator<Item = &[u8]> {
    let mut rest = sample;
    std::iter::from_fn(move || {
        let prefix = rest.get(..length_size)?;
        let length = prefix
            .iter()
            .fold(0_usize, |length, byte| length << 8 | usize::from(*byte));
        let unit = rest.get(length_size..length_size.checked_add(length)?)?;
        rest = &rest[length_size + length..];
        Some(unit)
    })
}

/// Run-length coded values: `(count, value)` pairs.
struct Runs<'a> {
    table: &'a [u8],
    at: usize,
    left: u32,
    value: u32,
}

impl<'a> Runs<'a> {
    fn new(table: Option<&'a [u8]>) -> Self {
        Self {
            table: table.unwrap_or_default(),
            at: 8,
            left: 0,
            value: 0,
        }
    }

    fn next(&mut self) -> Option<u32> {
        while self.left == 0 {
            self.left = be32(self.table, self.at)?;
            self.value = be32(self.table, self.at + 4)?;
            self.at += 8;
        }
        self.left -= 1;
        Some(self.value)
    }
}

struct ChunkOffsets<'a> {
    table: &'a [u8],
    wide: bool,
    count: usize,
}

impl<'a> ChunkOffsets<'a> {
    fn new(table: &'a [u8]) -> Result<Self, VideoError> {
        let (table, wide) = match child(table, b"stco") {
            Some(offsets) => (offsets, false),
            None => (child(table, b"co64").ok_or(BROKEN)?, true),
        };
        let count = be32(table, 4).ok_or(BROKEN)? as usize;
        Ok(Self { table, wide, count })
    }

    fn get(&self, index: usize) -> Option<usize> {
        if self.wide {
            usize::try_from(be64(self.table, 8 + index * 8)?).ok()
        } else {
            Some(be32(self.table, 8 + index * 4)? as usize)
        }
    }
}
