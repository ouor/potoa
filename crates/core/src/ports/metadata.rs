use std::path::Path;

use crate::{
    AppResult,
    date::PartialDate,
    photo::{Coordinates, Fingerprint, Orientation},
    save::{JpegBlocks, WritableFields},
};

#[derive(Debug, Clone)]
pub struct FileMetadata {
    /// Width and height as stored, before `orientation` is applied.
    pub fingerprint: Fingerprint,
    /// How viewers turn the stored pixels. For HEIC this is the rotation inside the image
    /// itself, which decoders apply already; it is only good for the shown shape.
    pub orientation: Orientation,
    /// `DateTimeOriginal`, then `CreateDate`. Never the file's own dates.
    pub captured: Option<PartialDate>,
    pub coordinates: Option<Coordinates>,
    pub fields: WritableFields,
}

pub trait MetadataTool: Send + Sync {
    /// One result per path, in order. One bad file does not fail the others.
    fn read(&self, paths: &[&Path]) -> AppResult<Vec<AppResult<FileMetadata>>>;
    /// Only the writable fields. IPTC and `XPKeywords` exist for JPEG only. Also reads `.xmp` sidecars, which have no image.
    fn read_fields(&self, path: &Path) -> AppResult<WritableFields>;
    /// Everything that a save may change, to put it back later. The blocks are for JPEG only.
    fn read_original(&self, path: &Path) -> AppResult<(WritableFields, Option<JpegBlocks>)>;
    /// Writes a copy of `source` with `fields` to `target`, which must not exist. A field
    /// that is `None` is removed. With `blocks` the copy gets exactly these, and `fields`
    /// has to agree with them. `source` is only read. After an error or a crash there may
    /// be leftovers whose names start with the one of `target`.
    fn write_copy(
        &self,
        source: &Path,
        target: &Path,
        fields: &WritableFields,
        blocks: Option<&JpegBlocks>,
    ) -> AppResult<()>;
    /// Fails unless `copy` holds the same image as `source`, exactly `fields` and `blocks`, and all the
    /// metadata of `source` that the app does not manage. `FormatUnsupported`: this file
    /// cannot be written without a loss.
    fn verify_copy(
        &self,
        source: &Path,
        copy: &Path,
        fields: &WritableFields,
        blocks: Option<&JpegBlocks>,
    ) -> AppResult<()>;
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
