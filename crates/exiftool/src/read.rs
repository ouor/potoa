//! What the library needs to know about a photo file.

use std::path::Path;

use potoa_core::{
    AppError, AppResult, ErrorCode,
    date::{DatePrecision, PartialDate},
    photo::{ContentHash, Coordinates, Fingerprint, Orientation, PhotoFormat},
    ports::FileMetadata,
    save::JpegBlocks,
};

use crate::tags::{CAPTION, DESCRIPTION, DIGEST, IPTC, KEYWORDS, SUBJECT, Tags, XP_KEYWORDS};

const HASH: &str = "File:ImageDataHash";
const SIZE: &str = "Composite:ImageSize";
const EXIF_ORIENTATION: &str = "IFD0:Orientation";
const HEIC_ROTATION: &str = "QuickTime:Rotation";
/// Latitude and longitude, best first. Some editors write XMP only.
const POSITIONS: [[&str; 2]; 2] = [
    ["Composite:GPSLatitude", "Composite:GPSLongitude"],
    ["XMP-exif:GPSLatitude", "XMP-exif:GPSLongitude"],
];
/// Best first. Other groups are left out: dates of containers and of the file itself.
const CAPTURED: [&str; 4] = [
    "ExifIFD:DateTimeOriginal",
    "XMP-exif:DateTimeOriginal",
    "ExifIFD:CreateDate",
    "XMP-xmp:CreateDate",
];

pub fn field_arguments() -> impl Iterator<Item = String> {
    [
        "File:FileType",
        SUBJECT,
        DESCRIPTION,
        KEYWORDS,
        CAPTION,
        XP_KEYWORDS,
    ]
    .into_iter()
    .map(|tag| format!("-{tag}"))
}

pub fn arguments() -> impl Iterator<Item = String> {
    let options = ["-api", "ImageHashType=SHA256"].map(str::to_owned);
    let tags = [HASH, SIZE, EXIF_ORIENTATION, HEIC_ROTATION]
        .into_iter()
        .chain(POSITIONS.into_iter().flatten())
        .chain(CAPTURED)
        .map(|tag| format!("-{tag}"));
    options.into_iter().chain(field_arguments()).chain(tags)
}

/// The IPTC block with everything in it, and what Photoshop noted about it.
pub fn iptc_arguments() -> impl Iterator<Item = String> {
    [
        "-b",
        "-IPTC:All",
        "-IPTC",
        "-Photoshop:IPTCDigest",
        "-File:CurrentIPTCDigest",
    ]
    .into_iter()
    .map(str::to_owned)
}

/// From tags that were read with [`iptc_arguments`].
pub fn iptc_block(tags: &Tags) -> JpegBlocks {
    let text = |name| tags.text(name).map(str::to_owned);
    JpegBlocks {
        // Some files have an empty block, which ExifTool cannot write.
        iptc: text(IPTC).filter(|block| !block.is_empty()),
        iptc_digest: text(DIGEST),
        has_broken_xmp: false,
    }
}

pub fn metadata(path: &Path, tags: &Tags) -> AppResult<FileMetadata> {
    Ok(FileMetadata {
        fingerprint: fingerprint(path, tags)?,
        orientation: orientation(tags),
        captured: CAPTURED
            .iter()
            .find_map(|name| tags.text(name).and_then(parse_date)),
        coordinates: POSITIONS.iter().find_map(|names| coordinates(tags, *names)),
        fields: tags.fields(),
    })
}

pub fn fingerprint(path: &Path, tags: &Tags) -> AppResult<Fingerprint> {
    let format = tags
        .format()
        .ok_or_else(|| AppError::new(ErrorCode::FormatUnsupported, "file type"))?;
    let (width, height) = tags
        .text(SIZE)
        .and_then(|size| {
            let (width, height) = size.split_once([' ', 'x'])?;
            Some((width.parse().ok()?, height.parse().ok()?))
        })
        .filter(|(width, height)| *width > 0 && *height > 0)
        .ok_or_else(|| AppError::new(ErrorCode::FileCorrupt, "no image size"))?;
    let hash = match tags.text(HASH) {
        Some(hash) => ContentHash::ImageData(hash.to_owned()),
        // Safe because the app never writes into RAW files.
        None if format == PhotoFormat::Raw => ContentHash::WholeFile(potoa_platform::sha256(path)?),
        None => return Err(AppError::new(ErrorCode::FileCorrupt, "no image data")),
    };
    Ok(Fingerprint {
        format,
        width,
        height,
        hash,
    })
}

fn orientation(tags: &Tags) -> Orientation {
    let number = |name| tags.text(name).and_then(|text| text.parse::<u16>().ok());
    if tags.format() == Some(PhotoFormat::Heic) {
        // Quarter turns against the clock.
        return Orientation::from_exif(match number(HEIC_ROTATION) {
            Some(1) => 8,
            Some(2) => 3,
            Some(3) => 6,
            _ => 1,
        });
    }
    number(EXIF_ORIENTATION).map_or(Orientation::NORMAL, Orientation::from_exif)
}

/// `2023:05:01 12:30:45`, with or without fractions and a time zone, which are dropped:
/// the date of a photo is the local one where it was taken. XMP dates can be shorter.
fn parse_date(text: &str) -> Option<PartialDate> {
    let text = text.trim();
    let (day, time) = text.split_once([' ', 'T']).unwrap_or((text, ""));
    let mut parts = day.split([':', '-']).map(|part| part.parse::<i16>().ok());
    let year = parts.next()??;
    let mut precision = DatePrecision::Year;
    let mut next = |finer| match parts.next() {
        Some(part) => {
            precision = finer;
            i8::try_from(part?).ok()
        }
        None => Some(1),
    };
    let (month, day) = (next(DatePrecision::Month)?, next(DatePrecision::Day)?);
    let clock = time.get(..8).and_then(|time| {
        let mut parts = time.split(':').map(|part| part.parse::<i8>().ok());
        Some((parts.next()??, parts.next()??, parts.next()??))
    });
    if clock.is_some() {
        precision = DatePrecision::Time;
    }
    let (hour, minute, second) = clock.unwrap_or_default();
    let at = jiff::civil::DateTime::new(year, month, day, hour, minute, second, 0).ok()?;
    PartialDate::new(at, precision).ok()
}

fn coordinates(tags: &Tags, [latitude, longitude]: [&str; 2]) -> Option<Coordinates> {
    let number = |name| tags.text(name)?.parse::<f64>().ok();
    let (latitude, longitude) = (number(latitude)?, number(longitude)?);
    let on_earth = latitude.abs() <= 90.0 && longitude.abs() <= 180.0;
    // Devices without a fix write zeros.
    let has_fix = (latitude, longitude) != (0.0, 0.0);
    (on_earth && has_fix).then_some(Coordinates { latitude, longitude })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_keep_their_precision() {
        for (text, expected) in [
            ("2023:05:01 12:30:45", Some("2023-05-01T12:30:45")),
            ("2023:05:01 12:30:45.123+09:00", Some("2023-05-01T12:30:45")),
            ("2023:05:01", Some("2023-05-01")),
            ("2023:05", Some("2023-05")),
            ("2023", Some("2023")),
            ("0000:00:00 00:00:00", None),
            ("2023:02:30 10:00:00", None),
            ("    :  :     :  :  ", None),
            ("", None),
        ] {
            let found = parse_date(text).map(|date| date.to_string());
            assert_eq!(found.as_deref(), expected, "{text}");
        }
    }

    #[test]
    fn places_without_a_fix_are_no_places() {
        let at = |latitude: &str, longitude: &str| {
            let json = format!(r#"[{{"a": "{latitude}", "b": "{longitude}"}}]"#);
            let [tags] = Tags::parse(json.as_bytes()).unwrap();
            coordinates(&tags, ["a", "b"])
        };
        assert!(at("37.5", "-127").is_some());
        assert!(at("0", "0").is_none());
        assert!(at("137.5", "127").is_none());
    }
}
