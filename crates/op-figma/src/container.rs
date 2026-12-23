//! `.fig` binary container layer — ports `fig-parser.ts::figToBinaryParts`.
//! Splits a `.fig` file into its decompressed binary parts (part 0 =
//! Kiwi schema, part 1 = Kiwi-encoded data) and extracts any embedded
//! images. Handles both the bare `fig-kiwi` container and the ZIP
//! archive wrapper (`canvas.fig` + `images/*`).

use crate::zip_reader::{read_zip, ZipError};
use std::collections::HashMap;
use std::io::Read;

/// 8-byte ASCII magic that prefixes the bare `fig-kiwi` container.
pub const FIG_KIWI_MAGIC: &[u8; 8] = b"fig-kiwi";
/// Zstandard frame magic (`0x28 0xB5 0x2F 0xFD`, little-endian u32).
const ZSTD_MAGIC: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];

/// Per-chunk decompressed ceiling — zip-bomb defence (1 GiB).
const MAX_CHUNK_SIZE: usize = 1024 * 1024 * 1024;
/// Aggregate decompressed ceiling across all container chunks (1 GiB).
const MAX_TOTAL_DECOMPRESSED: usize = 1024 * 1024 * 1024;

/// Result of splitting a `.fig` container.
pub struct FigBinaryParts {
    /// Decompressed binary parts in container order.
    pub parts: Vec<Vec<u8>>,
    /// Embedded image files keyed by the archive path minus `images/`.
    pub image_files: HashMap<String, Vec<u8>>,
}

#[derive(Debug)]
pub enum ContainerError {
    /// Input is neither a `fig-kiwi` container nor a ZIP holding one.
    NotFigContainer,
    /// ZIP wrapper present but `canvas.fig` is missing.
    NoCanvasFig,
    Zip(ZipError),
    /// Decompressed output exceeded the per-chunk or aggregate ceiling.
    LimitExceeded,
}

impl std::fmt::Display for ContainerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ContainerError::NotFigContainer => {
                write!(f, "not a .fig file: missing fig-kiwi header")
            }
            ContainerError::NoCanvasFig => {
                write!(f, "invalid .fig archive: no canvas.fig inside")
            }
            ContainerError::Zip(e) => write!(f, "{e}"),
            ContainerError::LimitExceeded => {
                write!(f, "fig container exceeds decompressed size limit")
            }
        }
    }
}

fn has_fig_kiwi_magic(bytes: &[u8]) -> bool {
    bytes.len() >= 8 && &bytes[0..8] == FIG_KIWI_MAGIC
}

fn is_zstd(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && bytes[0..4] == ZSTD_MAGIC
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 137 && bytes[1] == 80
}

fn u32_le(b: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    b.get(off..end)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Decompress one container chunk. Figma uses raw-deflate for the
/// schema chunk and may use zstd for the data chunk; PNG payloads are
/// passed through untouched. Mirrors `decompressChunk` exactly,
/// including the deflate→zstd→raw fallback chain.
fn decompress_chunk(bytes: &[u8], max_output: usize) -> Result<Vec<u8>, ContainerError> {
    let limit = max_output.min(MAX_CHUNK_SIZE);
    if is_png(bytes) {
        if bytes.len() > limit {
            return Err(ContainerError::LimitExceeded);
        }
        return Ok(bytes.to_vec());
    }
    if is_zstd(bytes) {
        if let Some(out) = zstd_decompress(bytes, limit)? {
            return Ok(out);
        }
    }
    // Try raw deflate, capped at the remaining budget + 1 byte so an
    // over-budget stream aborts before inflating into memory.
    let mut out = Vec::new();
    match flate2::read::DeflateDecoder::new(bytes)
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
    {
        Ok(_) if out.len() <= limit => return Ok(out),
        Ok(_) => return Err(ContainerError::LimitExceeded),
        Err(_) => {}
    }
    // Deflate failed — fall back to zstd, then to the raw bytes.
    if let Some(out) = zstd_decompress(bytes, limit)? {
        return Ok(out);
    }
    if bytes.len() > limit {
        return Err(ContainerError::LimitExceeded);
    }
    Ok(bytes.to_vec())
}

fn zstd_decompress(bytes: &[u8], max_output: usize) -> Result<Option<Vec<u8>>, ContainerError> {
    let limit = max_output.min(MAX_CHUNK_SIZE);
    // Parse and cap the frame window before ruzstd allocates its decode ring
    // buffer: a crafted descriptor can otherwise request terabytes of window.
    if let Some(window_size) = zstd_frame_window_size(bytes) {
        if window_size > limit as u64 {
            return Err(ContainerError::LimitExceeded);
        }
    }
    let Ok(mut decoder) =
        ruzstd::decoding::StreamingDecoder::new_with_max_window_size(bytes, limit as u64)
    else {
        return Ok(None);
    };
    let mut out = Vec::new();
    if decoder
        .by_ref()
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
        .is_err()
    {
        return Ok(None);
    }
    if out.len() > limit {
        return Err(ContainerError::LimitExceeded);
    }
    Ok(Some(out))
}

/// Reads `Window_Size` from a Zstandard frame header per RFC 8878:
/// single-segment frames use `Frame_Content_Size`, others derive it from
/// `Window_Descriptor`. Returns `None` if the magic or header is incomplete.
fn zstd_frame_window_size(bytes: &[u8]) -> Option<u64> {
    if !is_zstd(bytes) {
        return None;
    }
    let desc = *bytes.get(4)?;
    let single_segment = desc & 0x20 != 0;
    let fcs_flag = desc >> 6;
    let dict_id_len = [0usize, 1, 2, 4][usize::from(desc & 0x03)];
    let mut offset = 5usize;
    let mut window_descriptor = 0u8;
    if !single_segment {
        window_descriptor = *bytes.get(offset)?;
        offset += 1;
    }
    offset = offset.checked_add(dict_id_len)?;
    let fcs_len = match fcs_flag {
        0 if single_segment => 1,
        0 => 0,
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let fcs_bytes = bytes.get(offset..offset.checked_add(fcs_len)?)?;
    let mut frame_content_size = 0u64;
    for (i, byte) in fcs_bytes.iter().enumerate() {
        frame_content_size |= u64::from(*byte) << (8 * i);
    }
    if fcs_len == 2 {
        frame_content_size += 256;
    }
    if single_segment {
        return Some(frame_content_size);
    }
    let window_log = 10 + u32::from(window_descriptor >> 3);
    let window_base = 1u64.checked_shl(window_log)?;
    let window_add = (window_base / 8) * u64::from(window_descriptor & 0x7);
    Some(window_base + window_add)
}

/// Split a `.fig` file buffer into schema + data binary parts and
/// extract embedded images.
pub fn fig_to_binary_parts(file_buffer: &[u8]) -> Result<FigBinaryParts, ContainerError> {
    fig_to_binary_parts_with_limit(file_buffer, MAX_TOTAL_DECOMPRESSED)
}

fn fig_to_binary_parts_with_limit(
    file_buffer: &[u8],
    max_total_decompressed: usize,
) -> Result<FigBinaryParts, ContainerError> {
    let mut image_files: HashMap<String, Vec<u8>> = HashMap::new();

    // ZIP wrapper: anything not starting with the fig-kiwi magic.
    let canvas: Vec<u8> = if has_fig_kiwi_magic(file_buffer) {
        file_buffer.to_vec()
    } else {
        let entries = read_zip(file_buffer).map_err(|e| match e {
            ZipError::NotZip => ContainerError::NotFigContainer,
            other => ContainerError::Zip(other),
        })?;
        let mut canvas_fig: Option<Vec<u8>> = None;
        for entry in entries {
            if let Some(key) = entry.name.strip_prefix("images/") {
                if !entry.data.is_empty() {
                    image_files.insert(key.to_string(), entry.data);
                }
            } else if entry.name == "canvas.fig" {
                canvas_fig = Some(entry.data);
            }
        }
        canvas_fig.ok_or(ContainerError::NoCanvasFig)?
    };

    if !has_fig_kiwi_magic(&canvas) {
        return Err(ContainerError::NotFigContainer);
    }

    // Skip 8-byte magic + 4-byte delimiter, then read length-prefixed
    // chunks until the buffer is exhausted.
    let mut start = 12usize;
    let mut parts: Vec<Vec<u8>> = Vec::new();
    let mut total_decompressed: usize = 0;
    while start < canvas.len() {
        let chunk_size = match u32_le(&canvas, start) {
            Some(s) => s as usize,
            None => break,
        };
        start = match start.checked_add(4) {
            Some(next) => next,
            None => break,
        };
        let end = match start.checked_add(chunk_size) {
            Some(end) if end <= canvas.len() => end,
            _ => break,
        };
        if chunk_size == 0 {
            break;
        }
        let raw_chunk = &canvas[start..end];
        let remaining = max_total_decompressed.saturating_sub(total_decompressed);
        let part = decompress_chunk(raw_chunk, remaining)?;
        total_decompressed = total_decompressed
            .checked_add(part.len())
            .filter(|total| *total <= max_total_decompressed)
            .ok_or(ContainerError::LimitExceeded)?;
        parts.push(part);
        start = end;
    }

    Ok(FigBinaryParts { parts, image_files })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Assemble a bare `fig-kiwi` container from raw (uncompressed)
    /// chunk payloads. Chunks are stored deflate-compressed so the
    /// decompressor round-trips them.
    fn make_fig_container(chunks: &[&[u8]]) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(FIG_KIWI_MAGIC);
        buf.extend_from_slice(&[0, 0, 0, 0]); // 4-byte delimiter
        for chunk in chunks {
            let mut enc =
                flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(chunk).unwrap();
            let comp = enc.finish().unwrap();
            buf.extend_from_slice(&(comp.len() as u32).to_le_bytes());
            buf.extend_from_slice(&comp);
        }
        buf
    }

    #[test]
    fn splits_bare_container_into_parts() {
        let fig = make_fig_container(&[b"SCHEMA-BYTES", b"DATA-BYTES"]);
        let result = fig_to_binary_parts(&fig).expect("container parses");
        assert_eq!(result.parts.len(), 2);
        assert_eq!(result.parts[0], b"SCHEMA-BYTES");
        assert_eq!(result.parts[1], b"DATA-BYTES");
        assert!(result.image_files.is_empty());
    }

    #[test]
    fn deflate_chunk_round_trips() {
        let fig = make_fig_container(&[b"only-one"]);
        let result = fig_to_binary_parts(&fig).expect("parses");
        assert_eq!(result.parts.len(), 1);
        assert_eq!(result.parts[0], b"only-one");
    }

    #[test]
    fn zstd_chunk_round_trips() {
        // Single-segment Zstandard frames containing a raw block and an RLE
        // block. Keep the decoder path covered without a native encoder dep.
        let frames: &[(&[u8], &[u8])] = &[
            (b"\x28\xb5\x2f\xfd\x20\x05\x29\x00\x00hello", b"hello"),
            (b"\x28\xb5\x2f\xfd\x20\x05\x2b\x00\x00a", b"aaaaa"),
        ];
        for (frame, expected) in frames {
            let mut fig = FIG_KIWI_MAGIC.to_vec();
            fig.extend_from_slice(&[0; 4]);
            fig.extend_from_slice(&(frame.len() as u32).to_le_bytes());
            fig.extend_from_slice(frame);
            let result = fig_to_binary_parts(&fig).expect("zstd container parses");
            assert_eq!(result.parts, vec![expected.to_vec()]);
        }
    }

    #[test]
    fn rejects_truncated_zstd_chunk() {
        assert!(
            zstd_decompress(b"\x28\xb5\x2f\xfd\x20\x05\x29\x00\x00he", MAX_CHUNK_SIZE)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn rejects_zstd_window_larger_than_remaining_budget_before_allocating() {
        // Non-single-segment frame with maximum window descriptor (0xff):
        // windowLog = 41, ~2.2 TiB window — refused before StreamingDecoder.
        let huge_window: &[u8] = b"\x28\xb5\x2f\xfd\x00\xff\x29\x00\x00hello";
        assert!(matches!(
            zstd_decompress(huge_window, 64),
            Err(ContainerError::LimitExceeded)
        ));

        // A 1 KiB window frame fits a 1 KiB budget and decodes, but is refused
        // when only 64 bytes of aggregate budget remain.
        let one_kib_window: &[u8] = b"\x28\xb5\x2f\xfd\x00\x00\x29\x00\x00hello";
        assert!(matches!(
            zstd_decompress(one_kib_window, 64),
            Err(ContainerError::LimitExceeded)
        ));
        assert_eq!(
            zstd_decompress(one_kib_window, 1024).unwrap(),
            Some(b"hello".to_vec())
        );
    }

    #[test]
    fn rejects_non_container() {
        assert!(matches!(
            fig_to_binary_parts(b"random bytes here not a fig"),
            Err(ContainerError::NotFigContainer)
        ));
    }

    #[test]
    fn zip_wrapper_extracts_canvas_and_images() {
        use crate::zip_reader;
        let _ = zip_reader::read_zip; // keep the import meaningful
                                      // Build a ZIP holding canvas.fig (a real fig container) + an image.
        let inner = make_fig_container(&[b"S", b"D"]);
        let zip = make_zip_with(&[("canvas.fig", &inner), ("images/hash1", b"\x89PNGdata")]);
        let result = fig_to_binary_parts(&zip).expect("zip wrapper parses");
        assert_eq!(result.parts.len(), 2);
        assert_eq!(
            result.image_files.get("hash1").map(|v| v.as_slice()),
            Some(&b"\x89PNGdata"[..])
        );
    }

    #[test]
    fn rejects_huge_chunk_length_without_overflow_or_panic() {
        let mut fig = FIG_KIWI_MAGIC.to_vec();
        fig.extend_from_slice(&[0; 4]);
        // Declared chunk length near u32::MAX far exceeds the remaining bytes.
        fig.extend_from_slice(&u32::MAX.to_le_bytes());
        fig.extend_from_slice(b"tiny");
        let result = fig_to_binary_parts(&fig).expect("parses cleanly");
        assert!(result.parts.is_empty());
    }

    #[test]
    fn enforces_total_decompressed_ceiling_across_chunks() {
        let a = vec![b'a'; 64];
        let b = vec![b'b'; 64];
        let fig = make_fig_container(&[&a, &b]);
        // Each chunk fits individually (64 bytes), but the two together
        // exceed a 100-byte cumulative ceiling: the container fails closed
        // instead of silently returning a partial parts list.
        assert!(matches!(
            fig_to_binary_parts_with_limit(&fig, 100),
            Err(ContainerError::LimitExceeded)
        ));
        // A cumulative ceiling that fits both keeps both chunks.
        let full = fig_to_binary_parts_with_limit(&fig, 128).expect("parses");
        assert_eq!(full.parts.len(), 2);
    }

    #[test]
    fn aborts_inflation_and_errors_when_aggregate_budget_exhausts() {
        // Second chunk is a 64 KiB deflate stream that would exceed a 100-byte
        // remaining budget after the first 64-byte chunk.
        let a = vec![b'a'; 64];
        let b = vec![b'b'; 65_536];
        let fig = make_fig_container(&[&a, &b]);
        assert!(matches!(
            fig_to_binary_parts_with_limit(&fig, 100),
            Err(ContainerError::LimitExceeded)
        ));

        // Zstandard chunk path also respects the remaining budget before
        // inflating (RLE block expanding to 100 bytes, budget only 10).
        let zstd_frame: &[u8] = b"\x28\xb5\x2f\xfd\x20\x64\x23\x03\x00a";
        let mut zfig = FIG_KIWI_MAGIC.to_vec();
        zfig.extend_from_slice(&[0; 4]);
        zfig.extend_from_slice(&(zstd_frame.len() as u32).to_le_bytes());
        zfig.extend_from_slice(zstd_frame);
        assert!(matches!(
            fig_to_binary_parts_with_limit(&zfig, 10),
            Err(ContainerError::LimitExceeded)
        ));
        assert_eq!(
            fig_to_binary_parts_with_limit(&zfig, 100).unwrap().parts[0],
            vec![b'a'; 100]
        );
    }

    /// Minimal multi-entry stored ZIP builder for tests.
    fn make_zip_with(files: &[(&str, &[u8])]) -> Vec<u8> {
        const LFH: u32 = 0x0403_4b50;
        const CDFH: u32 = 0x0201_4b50;
        const EOCD: u32 = 0x0605_4b50;
        let mut z = Vec::new();
        let mut cd = Vec::new();
        for (name, data) in files {
            let nb = name.as_bytes();
            let local_off = z.len() as u32;
            z.extend_from_slice(&LFH.to_le_bytes());
            z.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            z.extend_from_slice(&(data.len() as u32).to_le_bytes());
            z.extend_from_slice(&(data.len() as u32).to_le_bytes());
            z.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            z.extend_from_slice(&[0, 0]);
            z.extend_from_slice(nb);
            z.extend_from_slice(data);
            cd.extend_from_slice(&CDFH.to_le_bytes());
            cd.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(data.len() as u32).to_le_bytes());
            cd.extend_from_slice(&(nb.len() as u16).to_le_bytes());
            cd.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            cd.extend_from_slice(&local_off.to_le_bytes());
            cd.extend_from_slice(nb);
        }
        let cd_off = z.len() as u32;
        let cd_size = cd.len() as u32;
        z.extend_from_slice(&cd);
        z.extend_from_slice(&EOCD.to_le_bytes());
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&(files.len() as u16).to_le_bytes());
        z.extend_from_slice(&(files.len() as u16).to_le_bytes());
        z.extend_from_slice(&cd_size.to_le_bytes());
        z.extend_from_slice(&cd_off.to_le_bytes());
        z.extend_from_slice(&[0, 0]);
        z
    }
}
