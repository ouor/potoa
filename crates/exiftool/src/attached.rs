//! Data next to the picture, above all the video of a motion photo. ExifTool lists it only
//! in part, so a copy is compared byte by byte.

use std::{fs, io, path::Path};

/// Everything in the file that belongs neither to the picture nor to its metadata. A file
/// that ends too early has nothing.
pub fn attached(photo: &Path) -> io::Result<Vec<u8>> {
    let bytes = fs::read(photo)?;
    Ok(match &bytes[..] {
        [0xFF, 0xD8, ..] => bytes.get(end_of_jpeg(&bytes)..).unwrap_or_default().to_vec(),
        [0x89, b'P', b'N', b'G', ..] => bytes.get(end_of_png(&bytes)..).unwrap_or_default().to_vec(),
        [b'R', b'I', b'F', b'F', size @ ..] => {
            let size = size
                .first_chunk()
                .map_or(0, |size| u32::from_le_bytes(*size) as usize);
            // Chunks have an even length.
            let end = 8 + size + size % 2;
            bytes.get(end..).unwrap_or_default().to_vec()
        }
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => other_boxes(&bytes),
        _ => Vec::new(),
    })
}

fn end_of_jpeg(bytes: &[u8]) -> usize {
    const END_OF_IMAGE: u8 = 0xD9;
    const START_OF_SCAN: u8 = 0xDA;
    let mut at = 2;
    while let Some([0xFF, marker, rest @ ..]) = bytes.get(at..) {
        match (*marker, rest) {
            (END_OF_IMAGE, _) => return at + 2,
            // Any number of these may stand before a marker.
            (0xFF, _) => at += 1,
            (_, [high, low, ..]) => {
                at += 2 + usize::from(u16::from_be_bytes([*high, *low]));
                if *marker == START_OF_SCAN {
                    at += length_of_scan(bytes.get(at..).unwrap_or_default());
                }
            }
            _ => break,
        }
    }
    bytes.len()
}

/// The picture data goes on until a marker that is not part of it.
fn length_of_scan(bytes: &[u8]) -> usize {
    let is_marker = |pair: &[u8]| pair[0] == 0xFF && !matches!(pair[1], 0 | 0xD0..=0xD7 | 0xFF);
    bytes.windows(2).position(is_marker).unwrap_or(bytes.len())
}

fn end_of_png(bytes: &[u8]) -> usize {
    let mut at = 8;
    while let Some([a, b, c, d, name @ ..]) = bytes.get(at..) {
        at = at.saturating_add(12 + u32::from_be_bytes([*a, *b, *c, *d]) as usize);
        if name.starts_with(b"IEND") {
            return at;
        }
    }
    bytes.len()
}

/// Of a HEIC. The picture is in the first `mdat`.
fn other_boxes(bytes: &[u8]) -> Vec<u8> {
    let mut others = Vec::new();
    let mut has_picture = false;
    let mut rest = bytes;
    while let Some((size, name)) = box_header(rest).filter(|(size, _)| (8..=rest.len()).contains(size)) {
        let (whole, next) = rest.split_at(size);
        match name {
            b"meta" | b"free" | b"skip" => {}
            b"mdat" if !has_picture => has_picture = true,
            _ => others.extend(whole),
        }
        rest = next;
    }
    others.extend(rest);
    others
}

fn box_header(bytes: &[u8]) -> Option<(usize, &[u8; 4])> {
    let size = u32::from_be_bytes(*bytes.first_chunk()?);
    let name = bytes.get(4..)?.first_chunk()?;
    let size = match size {
        // Up to the end of the file.
        0 => bytes.len(),
        1 => u64::from_be_bytes(*bytes.get(8..)?.first_chunk()?)
            .try_into()
            .ok()?,
        size => size as usize,
    };
    Some((size, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(photo: &[&[u8]]) -> Vec<u8> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("photo");
        fs::write(&path, photo.concat()).unwrap();
        attached(&path).unwrap()
    }

    #[test]
    fn what_follows_the_picture_is_found() {
        // The thumbnail in the first segment has an end of its own.
        let jpeg = b"\xFF\xD8\xFF\xE1\0\x04\xFF\xD9\xFF\xDA\0\x03\x01ab\xFF\0c\xFF\xD0d\xFF\xD9";
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\x01IDATx1234\0\0\0\0IEND1234";
        let webp = b"RIFF\x05\0\0\0WEBPx\0";
        for photo in [&jpeg[..], png, webp] {
            assert_eq!(of(&[photo]), b"");
            assert_eq!(of(&[photo, b"video"]), b"video");
            assert_eq!(of(&[&photo[..photo.len() - 3]]), b"", "cut off");
        }
        let heic = b"\0\0\0\x0Cftypheic\0\0\0\x09metax\0\0\0\x0Amdatab";
        assert_eq!(of(&[heic]), b"\0\0\0\x0Cftypheic");
        let video = b"\0\0\0\x0BmpvdabcSEFT";
        assert_eq!(of(&[heic, video]), [&b"\0\0\0\x0Cftypheic"[..], video].concat());
    }
}
