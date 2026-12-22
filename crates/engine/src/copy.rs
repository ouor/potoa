//! Copying photos into a new folder (PRD 13.1, OUT). Originals are only read.

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{CopyPreviewId, CopyRunId, FileId, JobId, PhotoId},
    search::SearchQuery,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::Engine;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CopyTarget {
    /// What the screen shows. Names the folder and says which photos are unsure.
    pub query: SearchQuery,
    /// Only these. `None`: every photo the query shows, which needs a condition then.
    pub photos: Option<Vec<PhotoId>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CopyPreview {
    /// Copying needs this id, so that only what was shown is copied.
    pub id: CopyPreviewId,
    pub photos: u32,
    /// Part of `photos`: shown only because of "애매한 사진도 보기".
    pub unsure: u32,
    /// Of the photos that can be read now, without the `.xmp` files of RAW photos.
    #[specta(type = Number)]
    pub bytes: u64,
    /// The folder in which the new one will be made.
    pub place: String,
    /// The name it will get. Not always what was asked for: Windows allows less, and a name
    /// that is taken gets " (2)".
    pub name: String,
    /// `None` when that cannot be told now.
    #[specta(type = Option<Number>)]
    pub free_bytes: Option<u64>,
    /// Why it cannot start: `folderInLibrary`, `folderDisconnected`, `folderReadOnly` or
    /// `diskFull`.
    pub problem: Option<ErrorCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CopyRun {
    pub id: CopyRunId,
    /// The last job that worked on it.
    pub job: Option<JobId>,
    /// That job is not over. It can also be paused or interrupted: see its own status.
    pub is_open: bool,
    /// UTC milliseconds.
    #[specta(type = Number)]
    pub started_at: i64,
    /// Full path of the new folder.
    pub folder: String,
    pub photos: u32,
    pub copied: u32,
    pub failed: Vec<UncopiedPhoto>,
    /// `failed` and those that were not reached. `retry_copy` tries them again.
    pub retryable: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UncopiedPhoto {
    pub photo: PhotoId,
    /// For "탐색기에서 보기".
    pub file: Option<FileId>,
    pub path: Option<String>,
    pub code: ErrorCode,
}

impl Engine {
    /// Makes nothing. `place` is the folder to put the new one into, by default the last
    /// one or the desktop. `name` is for the new folder, by default after the query.
    pub fn preview_copy(
        &self,
        _target: CopyTarget,
        _place: Option<String>,
        _name: Option<String>,
    ) -> AppResult<CopyPreview> {
        Err(AppError::not_implemented("copy"))
    }

    /// Makes the folder and starts to copy. Fails with the `problem` of the preview, also
    /// when that came up only now. `stale`: not the last preview.
    pub fn start_copy(&self, _preview: CopyPreviewId) -> AppResult<JobId> {
        Err(AppError::not_implemented("copy"))
    }

    /// Copies what is missing into the same folder. `stale` while the run is open or
    /// nothing is missing.
    pub fn retry_copy(&self, _run: CopyRunId) -> AppResult<JobId> {
        Err(AppError::not_implemented("copy"))
    }

    /// The last ones, newest first.
    pub fn list_copy_runs(&self) -> AppResult<Vec<CopyRun>> {
        Err(AppError::not_implemented("copy"))
    }

    /// Shows the new folder in Explorer.
    pub fn open_copy_folder(&self, _run: CopyRunId) -> AppResult<()> {
        Err(AppError::not_implemented("copy"))
    }
}
