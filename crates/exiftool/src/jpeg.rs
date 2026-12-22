//! The name of the XMP block in a JPEG, which ExifTool does not repair itself.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XmpName {
    Right,
    /// Some libraries overwrite the first four bytes. ExifTool reads such a block but never
    /// changes it, and puts a second one beside it instead.
    Broken,
}

impl XmpName {
    fn bytes(self) -> &'static [u8; 29] {
        match self {
            Self::Right => b"http://ns.adobe.com/xap/1.0/\0",
            Self::Broken => b"XMP\0://ns.adobe.com/xap/1.0/\0",
        }
    }
}

/// The name of the XMP block and where it starts. `None` also when there are several
/// blocks: nobody can say which one counts.
pub fn find_xmp(jpeg: &Path) -> io::Result<Option<(XmpName, u64)>> {
    const APP1: u8 = 0xE1;
    const START_OF_SCAN: u8 = 0xDA;
    let mut file = File::open(jpeg)?;
    let mut found = Vec::new();
    let mut at = 2;
    loop {
        file.seek(SeekFrom::Start(at))?;
        let mut segment = Vec::new();
        (&mut file).take(4 + 29).read_to_end(&mut segment)?;
        let [0xFF, marker, high, low, text @ ..] = &segment[..] else {
            break;
        };
        match *marker {
            START_OF_SCAN => break,
            APP1 => {
                let names = [XmpName::Right, XmpName::Broken].into_iter();
                found.extend(
                    names
                        .filter(|name| text == name.bytes())
                        .map(|name| (name, at + 4)),
                );
            }
            _ => {}
        }
        at += 2 + u64::from(u16::from_be_bytes([*high, *low]));
    }
    Ok(match found[..] {
        [only] => Some(only),
        _ => None,
    })
}

/// Changes the name of the only XMP block, if there is one. Nothing else moves or changes.
pub fn name_xmp(jpeg: &Path, name: XmpName) -> io::Result<()> {
    if let Some((_, start)) = find_xmp(jpeg)? {
        let mut file = File::options().write(true).open(jpeg)?;
        file.seek(SeekFrom::Start(start))?;
        file.write_all(name.bytes())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jpeg(names: &[&[u8]]) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xD8];
        for name in names {
            let length = (2 + name.len() + 5) as u16;
            bytes.extend([0xFF, 0xE1]);
            bytes.extend(length.to_be_bytes());
            bytes.extend([name, &b"<xmp>"[..]].concat());
        }
        bytes.extend([0xFF, 0xDA, 0, 2, 1, 2, 3]);
        bytes
    }

    #[test]
    fn only_the_name_of_a_single_block_is_changed() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.jpg");
        let (right, broken): (&[u8], &[u8]) = (XmpName::Right.bytes(), XmpName::Broken.bytes());
        let exif = b"Exif\0\0";
        std::fs::write(&path, jpeg(&[exif, broken])).unwrap();
        assert_eq!(find_xmp(&path).unwrap().unwrap().0, XmpName::Broken);
        name_xmp(&path, XmpName::Right).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), jpeg(&[exif, right]));
        name_xmp(&path, XmpName::Broken).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), jpeg(&[exif, broken]));

        for unclear in [&[broken, right][..], &[broken, broken], &[exif]] {
            std::fs::write(&path, jpeg(unclear)).unwrap();
            name_xmp(&path, XmpName::Right).unwrap();
            assert_eq!(std::fs::read(&path).unwrap(), jpeg(unclear));
        }
        // Cut off in the middle.
        std::fs::write(&path, &jpeg(&[broken])[..20]).unwrap();
        assert_eq!(find_xmp(&path).unwrap(), None);
    }
}
