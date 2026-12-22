//! ExifTool as a resident process. The only code that knows its arguments and tag names.

use std::{path::Path, sync::Arc};

use potoa_core::{
    AppError, AppResult,
    ports::{AssetStore, FileMetadata, MetadataTool},
    save::WritableFields,
};

pub struct ExifTool {
    _assets: Arc<dyn AssetStore>,
}

impl ExifTool {
    /// The process starts with the first request and restarts after a crash or timeout.
    pub fn new(assets: Arc<dyn AssetStore>) -> Self {
        Self { _assets: assets }
    }
}

impl MetadataTool for ExifTool {
    fn read(&self, _: &[&Path]) -> AppResult<Vec<AppResult<FileMetadata>>> {
        Err(AppError::not_implemented("exiftool.read"))
    }

    fn read_fields(&self, _: &Path) -> AppResult<WritableFields> {
        Err(AppError::not_implemented("exiftool.read_fields"))
    }

    fn write_copy(&self, _: &Path, _: &Path, _: &WritableFields) -> AppResult<()> {
        Err(AppError::not_implemented("exiftool.write_copy"))
    }

    fn create_sidecar(&self, _: &Path, _: &WritableFields) -> AppResult<()> {
        Err(AppError::not_implemented("exiftool.create_sidecar"))
    }

    fn raw_preview(&self, _: &Path) -> AppResult<Vec<u8>> {
        Err(AppError::not_implemented("exiftool.raw_preview"))
    }
}
