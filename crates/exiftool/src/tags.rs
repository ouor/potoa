//! ExifTool's JSON for one file.

use std::collections::BTreeMap;

use base64::{Engine as _, engine::general_purpose::STANDARD};
use potoa_core::{AppError, AppResult, ErrorCode, photo::PhotoFormat, save::WritableFields};
use serde_json::Value;

pub const SUBJECT: &str = "XMP-dc:Subject";
pub const DESCRIPTION: &str = "XMP-dc:Description";
pub const KEYWORDS: &str = "IPTC:Keywords";
pub const CAPTION: &str = "IPTC:Caption-Abstract";
pub const XP_KEYWORDS: &str = "IFD0:XPKeywords";
/// The whole block.
pub const IPTC: &str = "IPTC:IPTC";
/// What Photoshop wrote about the IPTC block when it last matched the XMP, and the same for
/// the block as it is. If they differ, some programs do not trust one of the two.
pub const DIGEST: &str = "Photoshop:IPTCDigest";
pub const CURRENT_DIGEST: &str = "File:CurrentIPTCDigest";
pub const CHARACTER_SET: &str = "IPTC:CodedCharacterSet";

/// Arguments that make values exact: numbers as text, and groups in the names.
pub const JSON: [&str; 5] = ["-j", "-G1", "-n", "-api", "StructFormat=JSONQ"];

/// Decodes a value that ExifTool gave with `-b`.
pub fn binary(value: &str) -> Option<Vec<u8>> {
    STANDARD.decode(value.strip_prefix("base64:")?).ok()
}

/// `group:name` to value, for one file.
pub struct Tags(pub BTreeMap<String, Value>);

impl Tags {
    /// For exactly `N` files, in the order they were asked for.
    pub fn parse<const N: usize>(json: &[u8]) -> AppResult<[Self; N]> {
        let nothing = || AppError::new(ErrorCode::FileCorrupt, "no metadata from exiftool");
        let files: Vec<BTreeMap<String, Value>> = serde_json::from_slice(json).map_err(|_| nothing())?;
        let files: Vec<_> = files
            .into_iter()
            .map(|mut tags| {
                tags.remove("SourceFile");
                Self(tags)
            })
            .collect();
        files.try_into().map_err(|_| nothing())
    }

    pub fn text(&self, name: &str) -> Option<&str> {
        self.0.get(name)?.as_str()
    }

    /// A list with one item comes as plain text.
    pub fn list(&self, name: &str) -> Option<Vec<String>> {
        match self.0.get(name)? {
            Value::Array(items) => Some(
                items
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect(),
            ),
            Value::String(item) => Some(vec![item.clone()]),
            _ => None,
        }
    }

    /// `None` for what is not a photo, a sidecar for example.
    pub fn format(&self) -> Option<PhotoFormat> {
        // It can say more, like "WEBP (lossless)".
        match self.text("File:FileType")?.split(" (").next()? {
            "JPEG" | "MPO" => Some(PhotoFormat::Jpeg),
            "HEIC" | "HEIF" | "HEICS" | "HEIFS" => Some(PhotoFormat::Heic),
            "PNG" => Some(PhotoFormat::Png),
            "WEBP" | "Extended WEBP" => Some(PhotoFormat::Webp),
            "CR2" | "CR3" | "NEF" | "ARW" | "DNG" | "RAF" | "RW2" | "ORF" => Some(PhotoFormat::Raw),
            _ => None,
        }
    }

    pub fn fields(&self) -> WritableFields {
        let text = |name| self.text(name).map(str::to_owned);
        let mut fields = WritableFields {
            xmp_subject: self.list(SUBJECT),
            xmp_description: text(DESCRIPTION),
            ..Default::default()
        };
        if self.format() == Some(PhotoFormat::Jpeg) {
            fields.iptc_keywords = self.list(KEYWORDS);
            fields.iptc_caption = text(CAPTION);
            fields.xp_keywords = text(XP_KEYWORDS);
        }
        fields
    }
}
