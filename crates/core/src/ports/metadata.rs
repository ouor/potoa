use std::path::Path;

use crate::{
    AppResult,
    date::PartialDate,
    photo::{Coordinates, Fingerprint, Orientation},
    save::WritableFields,
};

#[derive(Debug, Clone)]
pub struct FileMetadata {
    pub fingerprint: Fingerprint,
    pub orientation: Orientation,
    /// `DateTimeOriginal`, then `CreateDate`. Never the file's own dates.
    pub captured: Option<PartialDate>,
    pub coordinates: Option<Coordinates>,
    pub fields: WritableFields,
}

pub trait MetadataTool: Send + Sync {
    /// One result per path, in order. One bad file does not fail the others.
    fn read(&self, paths: &[&Path]) -> AppResult<Vec<AppResult<FileMetadata>>>;
    /// Only the writable fields. Also reads `.xmp` sidecars, which have no image.
    fn read_fields(&self, path: &Path) -> AppResult<WritableFields>;
    /// Writes a copy of `source` with `fields` to `target`, which must not exist. A field
    /// that is `None` is removed. `source` is never modified.
    fn write_copy(&self, source: &Path, target: &Path, fields: &WritableFields) -> AppResult<()>;
    /// Creates a new `.xmp` sidecar at `target`, which must not exist.
    fn create_sidecar(&self, target: &Path, fields: &WritableFields) -> AppResult<()>;
    /// The largest JPEG inside a RAW file.
    fn raw_preview(&self, path: &Path) -> AppResult<Vec<u8>>;
}

/// Names from the largest area to the smallest, in Korean.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceNames {
    pub country_code: String,
    pub country: String,
    pub region: Option<String>,
    pub city: Option<String>,
}

pub trait PlaceLookup: Send + Sync {
    fn lookup(&self, at: Coordinates) -> Option<PlaceNames>;
    /// Whether the text names a country, region or city, also in short: "제주도", "서울".
    fn is_place(&self, text: &str) -> bool;
}
