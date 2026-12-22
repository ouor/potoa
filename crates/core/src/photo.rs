//! Photo identity and format.

use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PhotoFormat {
    Jpeg,
    Heic,
    Png,
    Webp,
    Raw,
}

/// In lower case.
pub const RAW_EXTENSIONS: [&str; 8] = ["cr2", "cr3", "nef", "arw", "dng", "raf", "rw2", "orf"];

impl PhotoFormat {
    /// As stored, also in fingerprints. Never change one.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Heic => "heic",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Raw => "raw",
        }
    }

    /// `None`: not a photo.
    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension.to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "heic" | "heif" => Some(Self::Heic),
            "png" => Some(Self::Png),
            "webp" => Some(Self::Webp),
            raw if RAW_EXTENSIONS.contains(&raw) => Some(Self::Raw),
            _ => None,
        }
    }
}

/// Identifies image content, not a file: saving tags, renaming and moving keep it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Fingerprint {
    pub format: PhotoFormat,
    pub width: u32,
    pub height: u32,
    pub hash: ContentHash,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ContentHash {
    /// ExifTool `ImageDataHash` with SHA-256, as lower-case hex.
    ImageData(String),
    /// SHA-256 of the whole file, when ExifTool gives no image hash (RAW only).
    WholeFile(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Coordinates {
    pub latitude: f64,
    pub longitude: f64,
}

/// EXIF orientation, 1 to 8. HEIC decoders apply their own rotation already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Orientation(u8);

impl Orientation {
    pub const NORMAL: Self = Self(1);

    /// Out-of-range values are treated as "not rotated", like other viewers do.
    pub fn from_exif(value: u16) -> Self {
        u8::try_from(value)
            .ok()
            .filter(|v| (1..=8).contains(v))
            .map_or(Self::NORMAL, Self)
    }

    pub fn exif(self) -> u8 {
        self.0
    }
}
