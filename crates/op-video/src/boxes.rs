//! Bounds-checked access to the box structure of an MP4 or MOV file. Every
//! length comes from the file, so nothing here trusts one.

pub(crate) struct Mp4Box<'a> {
    pub kind: [u8; 4],
    pub body: &'a [u8],
}

/// The boxes laid out in `data`, stopping at the first one that does not fit.
pub(crate) fn boxes(data: &[u8]) -> impl Iterator<Item = Mp4Box<'_>> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let size = u64::from(be32(rest, 0)?);
        let kind = rest.get(4..8)?.try_into().ok()?;
        let (header, size) = match size {
            0 => (8, rest.len() as u64),
            1 => (16, be64(rest, 8)?),
            size => (8, size),
        };
        let body = rest.get(header..usize::try_from(size).ok()?)?;
        rest = &rest[size as usize..];
        Some(Mp4Box { kind, body })
    })
}

/// The first box called `kind` directly inside `data`.
pub(crate) fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(data)
        .find(|entry| entry.kind == *kind)
        .map(|entry| entry.body)
}

/// Follow a chain of nested boxes.
pub(crate) fn descend<'a>(data: &'a [u8], path: &[&[u8; 4]]) -> Option<&'a [u8]> {
    path.iter().try_fold(data, |data, kind| child(data, kind))
}

pub(crate) fn be16(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes(bytes.try_into().ok()?))
}

pub(crate) fn be32(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

pub(crate) fn be64(data: &[u8], at: usize) -> Option<u64> {
    let bytes = data.get(at..at.checked_add(8)?)?;
    Some(u64::from_be_bytes(bytes.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut out = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        out.extend_from_slice(kind);
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn nested_boxes_are_found_by_path() {
        let data = [
            boxed(b"ftyp", b"isom"),
            boxed(b"moov", &boxed(b"trak", b"x")),
        ]
        .concat();
        assert_eq!(descend(&data, &[b"moov", b"trak"]), Some(&b"x"[..]));
        assert_eq!(descend(&data, &[b"moov", b"mvhd"]), None);
    }

    #[test]
    fn sizes_beyond_the_data_end_the_walk() {
        let mut data = boxed(b"free", b"abc");
        data.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, b'm', b'd', b'a', b't', 1]);
        assert_eq!(boxes(&data).count(), 1);
        // A size smaller than its own header must not loop forever.
        assert_eq!(boxes(&[0, 0, 0, 4, b'f', b'r', b'e', b'e']).count(), 0);
        assert_eq!(boxes(&[0, 0, 0]).count(), 0);
    }
}
