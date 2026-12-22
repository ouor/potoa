//! ExifTool's JSON for one file.

use std::collections::BTreeMap;

use potoa_core::{AppError, AppResult, ErrorCode, photo::PhotoFormat, save::WritableFields};
use serde_json::Value;

pub const SUBJECT: &str = "XMP-dc:Subject";
pub const DESCRIPTION: &str = "XMP-dc:Description";
pub const KEYWORDS: &str = "IPTC:Keywords";
pub const CAPTION: &str = "IPTC:Caption-Abstract";
pub const XP_KEYWORDS: &str = "IFD0:XPKeywords";
pub const CHARACTER_SET: &str = "IPTC:CodedCharacterSet";

/// Arguments that make values exact: numbers as text, and groups in the names.
pub const JSON: [&str; 5] = ["-j", "-G1", "-n", "-api", "StructFormat=JSONQ"];

/// `group:name` to value, for one file.
pub struct Tags(pub BTreeMap<String, Value>);

impl Tags {
    pub fn parse(json: &[u8]) -> AppResult<Self> {
        let files: Vec<BTreeMap<String, Value>> = serde_json::from_slice(json)
            .map_err(|_| AppError::new(ErrorCode::FileCorrupt, "no metadata from exiftool"))?;
        let mut tags = files.into_iter().next().unwrap_or_default();
        tags.remove("SourceFile");
        Ok(Self(tags))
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
        match self.text("File:FileType")? {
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
