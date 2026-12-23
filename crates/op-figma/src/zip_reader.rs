//! Minimal ZIP archive reader — just enough to enumerate entries of a
//! `.fig` archive (Figma wraps `canvas.fig` + `images/*` in a plain
//! store/deflate ZIP). Hand-rolled to avoid pulling the full `zip`
//! crate's dependency tree; covers standard 32-bit ZIP with
//! store (method 0) and deflate (method 8) entries.

use std::io::Read;

/// One decompressed archive entry.
pub struct ZipEntry {
    pub name: String,
    pub data: Vec<u8>,
}

#[derive(Debug)]
pub enum ZipError {
    NotZip,
    Truncated,
    UnsupportedMethod(u16),
    Inflate(String),
    TooLarge,
}

impl std::fmt::Display for ZipError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ZipError::NotZip => write!(f, "not a ZIP archive (no end-of-central-directory record)"),
            ZipError::Truncated => write!(f, "ZIP archive is truncated"),
            ZipError::UnsupportedMethod(m) => write!(f, "unsupported ZIP compression method {m}"),
            ZipError::Inflate(e) => write!(f, "ZIP inflate failed: {e}"),
            ZipError::TooLarge => write!(f, "ZIP entry exceeds size limit"),
        }
    }
}

const EOCD_SIG: u32 = 0x0605_4b50;
const CDFH_SIG: u32 = 0x0201_4b50;
const LFH_SIG: u32 = 0x0403_4b50;
/// Per-entry decompressed ceiling — zip-bomb defence (512 MiB).
const MAX_ENTRY_SIZE: usize = 512 * 1024 * 1024;
/// Aggregate decompressed ceiling across the whole archive (2 GiB).
const MAX_TOTAL_SIZE: usize = 2 * 1024 * 1024 * 1024;
/// Cap on the number of archive entries (many-tiny-files zip bomb).
const MAX_ENTRIES: usize = 10_000;

fn u16_le(b: &[u8], off: usize) -> Option<u16> {
    let end = off.checked_add(2)?;
    b.get(off..end).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_le(b: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    b.get(off..end)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Locate the End-of-Central-Directory record by scanning backwards
/// from the buffer tail (the EOCD's trailing comment is variable-length
/// so it cannot be addressed by a fixed offset).
fn find_eocd(buf: &[u8]) -> Option<usize> {
    if buf.len() < 22 {
        return None;
    }
    // EOCD is 22 bytes + up to 64 KiB comment.
    let scan_start = buf.len().saturating_sub(22 + 0xffff);
    (scan_start..=buf.len() - 22)
        .rev()
        .find(|&off| u32_le(buf, off) == Some(EOCD_SIG))
}

/// Parse a ZIP archive into its decompressed entries. Entry order
/// follows the central directory.
pub fn read_zip(buf: &[u8]) -> Result<Vec<ZipEntry>, ZipError> {
    read_zip_with_limits(buf, MAX_ENTRY_SIZE, MAX_TOTAL_SIZE)
}

fn read_zip_with_limits(
    buf: &[u8],
    max_entry_size: usize,
    max_total_size: usize,
) -> Result<Vec<ZipEntry>, ZipError> {
    let eocd = find_eocd(buf).ok_or(ZipError::NotZip)?;
    let total_entries = u16_le(buf, eocd + 10).ok_or(ZipError::Truncated)? as usize;
    let cd_offset = u32_le(buf, eocd + 16).ok_or(ZipError::Truncated)? as usize;
    if total_entries > MAX_ENTRIES {
        return Err(ZipError::TooLarge);
    }

    let mut entries = Vec::with_capacity(total_entries.min(MAX_ENTRIES));
    let mut total_size = 0usize;
    let mut actual_total_size = 0usize;
    let mut cursor = cd_offset;
    for _ in 0..total_entries {
        if u32_le(buf, cursor) != Some(CDFH_SIG) {
            break;
        }
        let field_off = |off: usize| cursor.checked_add(off).ok_or(ZipError::Truncated);
        let method = u16_le(buf, field_off(10)?).ok_or(ZipError::Truncated)?;
        let comp_size = u32_le(buf, field_off(20)?).ok_or(ZipError::Truncated)? as usize;
        let uncomp_size = u32_le(buf, field_off(24)?).ok_or(ZipError::Truncated)? as usize;
        let name_len = u16_le(buf, field_off(28)?).ok_or(ZipError::Truncated)? as usize;
        let extra_len = u16_le(buf, field_off(30)?).ok_or(ZipError::Truncated)? as usize;
        let comment_len = u16_le(buf, field_off(32)?).ok_or(ZipError::Truncated)? as usize;
        let local_off = u32_le(buf, field_off(42)?).ok_or(ZipError::Truncated)? as usize;

        let name_start = cursor.checked_add(46).ok_or(ZipError::Truncated)?;
        let name_end = name_start
            .checked_add(name_len)
            .ok_or(ZipError::Truncated)?;
        let name_bytes = buf.get(name_start..name_end).ok_or(ZipError::Truncated)?;
        let name = String::from_utf8_lossy(name_bytes).into_owned();

        // Aggregate-size guard runs on the central-directory's declared
        // size *before* the entry is decompressed, and again on the actual
        // decompressed byte length below so forged headers cannot lie.
        total_size = total_size
            .checked_add(uncomp_size)
            .ok_or(ZipError::TooLarge)?;
        if total_size > max_total_size {
            return Err(ZipError::TooLarge);
        }
        let remaining = max_total_size.saturating_sub(actual_total_size);
        let entry_limit = max_entry_size.min(remaining);
        let data = read_entry_data(buf, local_off, method, comp_size, uncomp_size, entry_limit)?;
        actual_total_size = actual_total_size
            .checked_add(data.len())
            .ok_or(ZipError::TooLarge)?;
        if actual_total_size > max_total_size {
            return Err(ZipError::TooLarge);
        }
        entries.push(ZipEntry { name, data });

        cursor = name_end
            .checked_add(extra_len)
            .and_then(|value| value.checked_add(comment_len))
            .ok_or(ZipError::Truncated)?;
    }
    Ok(entries)
}

/// Read + decompress one entry's payload, located via its local file
/// header (the central-directory sizes are authoritative — local
/// headers may carry zeroed sizes when a data descriptor is used).
fn read_entry_data(
    buf: &[u8],
    local_off: usize,
    method: u16,
    comp_size: usize,
    uncomp_size: usize,
    max_entry_size: usize,
) -> Result<Vec<u8>, ZipError> {
    if u32_le(buf, local_off) != Some(LFH_SIG) {
        return Err(ZipError::Truncated);
    }
    let lfh_name_len = u16_le(buf, local_off.checked_add(26).ok_or(ZipError::Truncated)?)
        .ok_or(ZipError::Truncated)? as usize;
    let lfh_extra_len = u16_le(buf, local_off.checked_add(28).ok_or(ZipError::Truncated)?)
        .ok_or(ZipError::Truncated)? as usize;
    let data_start = local_off
        .checked_add(30)
        .and_then(|value| value.checked_add(lfh_name_len))
        .and_then(|value| value.checked_add(lfh_extra_len))
        .ok_or(ZipError::Truncated)?;
    let data_end = data_start
        .checked_add(comp_size)
        .ok_or(ZipError::Truncated)?;
    let raw = buf.get(data_start..data_end).ok_or(ZipError::Truncated)?;

    match method {
        0 => {
            if comp_size > max_entry_size {
                return Err(ZipError::TooLarge);
            }
            Ok(raw.to_vec())
        }
        8 => {
            if uncomp_size > max_entry_size {
                return Err(ZipError::TooLarge);
            }
            let mut out = Vec::with_capacity(uncomp_size.min(max_entry_size).min(8 * 1024 * 1024));
            flate2::read::DeflateDecoder::new(raw)
                .take(max_entry_size as u64 + 1)
                .read_to_end(&mut out)
                .map_err(|e| ZipError::Inflate(e.to_string()))?;
            if out.len() > max_entry_size {
                return Err(ZipError::TooLarge);
            }
            Ok(out)
        }
        other => Err(ZipError::UnsupportedMethod(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Build a minimal single-entry ZIP with one stored (method 0) file.
    fn make_stored_zip(name: &str, data: &[u8]) -> Vec<u8> {
        let mut z = Vec::new();
        let name_b = name.as_bytes();
        // Local file header.
        let local_off = z.len() as u32;
        z.extend_from_slice(&LFH_SIG.to_le_bytes());
        z.extend_from_slice(&[20, 0]); // version needed
        z.extend_from_slice(&[0, 0]); // flags
        z.extend_from_slice(&[0, 0]); // method = store
        z.extend_from_slice(&[0, 0, 0, 0]); // time+date
        z.extend_from_slice(&[0, 0, 0, 0]); // crc32 (unchecked)
        z.extend_from_slice(&(data.len() as u32).to_le_bytes());
        z.extend_from_slice(&(data.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        z.extend_from_slice(&[0, 0]); // extra len
        z.extend_from_slice(name_b);
        z.extend_from_slice(data);
        // Central directory.
        let cd_off = z.len() as u32;
        z.extend_from_slice(&CDFH_SIG.to_le_bytes());
        z.extend_from_slice(&[20, 0, 20, 0]); // version made/needed
        z.extend_from_slice(&[0, 0, 0, 0]); // flags+method
        z.extend_from_slice(&[0, 0, 0, 0]); // time+date
        z.extend_from_slice(&[0, 0, 0, 0]); // crc32
        z.extend_from_slice(&(data.len() as u32).to_le_bytes());
        z.extend_from_slice(&(data.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        z.extend_from_slice(&[0, 0, 0, 0]); // extra+comment len
        z.extend_from_slice(&[0, 0, 0, 0]); // disk+internal attrs
        z.extend_from_slice(&[0, 0, 0, 0]); // external attrs
        z.extend_from_slice(&local_off.to_le_bytes());
        z.extend_from_slice(name_b);
        let cd_size = z.len() as u32 - cd_off;
        // EOCD.
        z.extend_from_slice(&EOCD_SIG.to_le_bytes());
        z.extend_from_slice(&[0, 0, 0, 0]); // disk numbers
        z.extend_from_slice(&[1, 0, 1, 0]); // entries on disk / total
        z.extend_from_slice(&cd_size.to_le_bytes());
        z.extend_from_slice(&cd_off.to_le_bytes());
        z.extend_from_slice(&[0, 0]); // comment len
        z
    }

    /// Build a single-entry ZIP whose payload is raw-deflate compressed.
    fn make_deflate_zip(name: &str, data: &[u8]) -> Vec<u8> {
        let mut enc =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(data).unwrap();
        let comp = enc.finish().unwrap();
        let mut z = Vec::new();
        let name_b = name.as_bytes();
        let local_off = z.len() as u32;
        z.extend_from_slice(&LFH_SIG.to_le_bytes());
        z.extend_from_slice(&[20, 0, 0, 0]);
        z.extend_from_slice(&[8, 0]); // method = deflate
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        z.extend_from_slice(&(data.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        z.extend_from_slice(&[0, 0]);
        z.extend_from_slice(name_b);
        z.extend_from_slice(&comp);
        let cd_off = z.len() as u32;
        z.extend_from_slice(&CDFH_SIG.to_le_bytes());
        z.extend_from_slice(&[20, 0, 20, 0]);
        z.extend_from_slice(&[0, 0]);
        z.extend_from_slice(&[8, 0]); // method = deflate
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        z.extend_from_slice(&(data.len() as u32).to_le_bytes());
        z.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&local_off.to_le_bytes());
        z.extend_from_slice(name_b);
        let cd_size = z.len() as u32 - cd_off;
        z.extend_from_slice(&EOCD_SIG.to_le_bytes());
        z.extend_from_slice(&[0, 0, 0, 0]);
        z.extend_from_slice(&[1, 0, 1, 0]);
        z.extend_from_slice(&cd_size.to_le_bytes());
        z.extend_from_slice(&cd_off.to_le_bytes());
        z.extend_from_slice(&[0, 0]);
        z
    }

    #[test]
    fn reads_stored_entry() {
        let zip = make_stored_zip("canvas.fig", b"hello fig");
        let entries = read_zip(&zip).expect("stored zip parses");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "canvas.fig");
        assert_eq!(entries[0].data, b"hello fig");
    }

    #[test]
    fn reads_deflate_entry() {
        let payload = b"the quick brown fox jumps over the lazy dog".repeat(20);
        let zip = make_deflate_zip("images/abc", &payload);
        let entries = read_zip(&zip).expect("deflate zip parses");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "images/abc");
        assert_eq!(entries[0].data, payload);
    }

    #[test]
    fn checks_actual_inflated_total_size_against_forged_small_headers() {
        // Two deflate entries, each 64 uncompressed bytes, with central
        // directory `uncomp_size` fields forged down to 1 byte so the header
        // pre-check sees a total of 2 bytes while actual output is 128 bytes.
        let part_a = vec![b'a'; 64];
        let part_b = vec![b'b'; 64];
        let mut buf = Vec::new();
        let mut central = Vec::new();
        let name_a = b"a.bin";
        let comp_a = deflate_bytes(&part_a);
        let name_b = b"b.bin";
        let comp_b = deflate_bytes(&part_b);
        for (name, raw, comp) in [
            (name_a.as_slice(), part_a.as_slice(), comp_a.as_slice()),
            (name_b.as_slice(), part_b.as_slice(), comp_b.as_slice()),
        ] {
            let local_off = buf.len() as u32;
            push_local_entry(&mut buf, name, comp, raw.len() as u32, true);
            push_central_entry(
                &mut central,
                name,
                comp,
                1, // forged uncomp_size: 1 byte instead of 64
                local_off,
                true,
            );
        }
        let cd_off = buf.len() as u32;
        let cd_size = central.len() as u32;
        buf.extend_from_slice(&central);
        push_eocd(&mut buf, cd_off, cd_size, 2);

        // Declared total (1 + 1 = 2) fits under limit 100, actual 128 does not.
        assert!(matches!(
            read_zip_with_limits(&buf, 1024, 100),
            Err(ZipError::TooLarge)
        ));
        // With an adequate actual-total budget both entries decode fully.
        let entries = read_zip_with_limits(&buf, 1024, 1024).expect("fits actual limit");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].data, part_a);
        assert_eq!(entries[1].data, part_b);
    }

    fn deflate_bytes(data: &[u8]) -> Vec<u8> {
        let mut enc =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(data).unwrap();
        enc.finish().unwrap()
    }

    fn push_local_entry(out: &mut Vec<u8>, name: &[u8], comp: &[u8], uncomp: u32, deflate: bool) {
        out.extend_from_slice(&LFH_SIG.to_le_bytes());
        out.extend_from_slice(&[20, 0, 0, 0]);
        out.extend_from_slice(&(if deflate { 8u16 } else { 0u16 }).to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&uncomp.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(name);
        out.extend_from_slice(comp);
    }

    fn push_central_entry(
        out: &mut Vec<u8>,
        name: &[u8],
        comp: &[u8],
        uncomp: u32,
        local_off: u32,
        deflate: bool,
    ) {
        out.extend_from_slice(&CDFH_SIG.to_le_bytes());
        out.extend_from_slice(&[20, 0, 20, 0, 0, 0]);
        out.extend_from_slice(&(if deflate { 8u16 } else { 0u16 }).to_le_bytes());
        out.extend_from_slice(&[0; 8]);
        out.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        out.extend_from_slice(&uncomp.to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&[0; 12]);
        out.extend_from_slice(&local_off.to_le_bytes());
        out.extend_from_slice(name);
    }

    fn push_eocd(out: &mut Vec<u8>, cd_off: u32, cd_size: u32, count: u16) {
        out.extend_from_slice(&EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
    }

    #[test]
    fn rejects_non_zip() {
        assert!(matches!(
            read_zip(b"not a zip at all"),
            Err(ZipError::NotZip)
        ));
    }

    #[test]
    fn clamps_each_entry_inflation_to_remaining_aggregate_budget() {
        // First entry consumes 60 of a 100-byte aggregate budget; the second
        // entry's central directory claims only 1 byte, but actually inflates
        // to 4 KiB. With the remaining budget (40 bytes) passed into the
        // reader, inflation stops at byte 41 instead of reading 4 KiB first.
        let part_a = vec![b'a'; 60];
        let part_b = vec![b'b'; 4096];
        let mut buf = Vec::new();
        let mut central = Vec::new();
        for (name, raw) in [
            (b"a.bin".as_slice(), part_a.as_slice()),
            (b"b.bin".as_slice(), part_b.as_slice()),
        ] {
            let comp = deflate_bytes(raw);
            let local_off = buf.len() as u32;
            push_local_entry(&mut buf, name, &comp, raw.len() as u32, true);
            push_central_entry(&mut central, name, &comp, 1, local_off, true);
        }
        let cd_off = buf.len() as u32;
        let cd_size = central.len() as u32;
        buf.extend_from_slice(&central);
        push_eocd(&mut buf, cd_off, cd_size, 2);

        assert!(matches!(
            read_zip_with_limits(&buf, 1024 * 1024, 100),
            Err(ZipError::TooLarge)
        ));
        let entries = read_zip_with_limits(&buf, 1024 * 1024, 64 + 4096).expect("fits full budget");
        assert_eq!(entries[1].data, part_b);
    }
}
