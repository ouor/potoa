//! Writing tags into files and taking it back (PRD 4.7, S10). Steps: ARCHITECTURE.md 6.

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{JobId, PhotoId, SavePreviewId, SaveRunId},
    save::SaveOptions,
    search::SearchQuery,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::Engine;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SaveTarget {
    AllChanges,
    Search { query: SearchQuery },
    Photos { photos: Vec<PhotoId> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SavePreview {
    /// Saving needs this id, so that only what was shown gets written.
    pub id: SavePreviewId,
    pub photos: u32,
    pub files: u32,
    pub added: Vec<KeywordCount>,
    pub removed: Vec<KeywordCount>,
    pub blocked: Vec<BlockedFile>,
    /// Photos with tags that are left out because they are not certain.
    pub unsure: u32,
    pub not_analyzed: u32,
    pub human_dates: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct KeywordCount {
    pub keyword: String,
    pub files: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BlockedFile {
    pub path: String,
    pub code: ErrorCode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveRun {
    pub id: SaveRunId,
    /// UTC milliseconds.
    #[specta(type = Number)]
    pub started_at: i64,
    pub options: SaveOptions,
    /// What was chosen, to show it like a search.
    pub target: SaveTarget,
    pub status: SaveStatus,
    pub planned: u32,
    pub saved: u32,
    pub skipped: Vec<BlockedFile>,
    pub failed: Vec<BlockedFile>,
    pub restored: u32,
    /// Changed by another program, so left as they are.
    pub restore_skipped: Vec<BlockedFile>,
    /// Not reachable yet; `restore_save` tries them again.
    pub restore_waiting: u32,
    /// The newest run that is not restored yet.
    pub can_restore: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum SaveStatus {
    Running,
    /// The app ended while saving. Ask what to do before anything else.
    Interrupted,
    Done,
    Restoring,
    Restored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum InterruptedChoice {
    Continue,
    Restore,
    Leave,
}

impl Engine {
    /// Reads the files and writes nothing.
    pub fn preview_save(&self, _target: SaveTarget, _options: SaveOptions) -> AppResult<SavePreview> {
        Err(AppError::not_implemented("save.preview_save"))
    }

    /// `Stale` when tags changed after the preview.
    pub fn start_save(&self, _preview: SavePreviewId) -> AppResult<JobId> {
        Err(AppError::not_implemented("save.start_save"))
    }

    pub fn retry_save(&self, _run: SaveRunId) -> AppResult<JobId> {
        Err(AppError::not_implemented("save.retry_save"))
    }

    /// Newest first.
    pub fn list_save_runs(&self) -> AppResult<Vec<SaveRun>> {
        Err(AppError::not_implemented("save.list_save_runs"))
    }

    pub fn restore_save(&self, _run: SaveRunId) -> AppResult<JobId> {
        Err(AppError::not_implemented("save.restore_save"))
    }

    pub fn resolve_interrupted_save(&self, _run: SaveRunId, _choice: InterruptedChoice) -> AppResult<()> {
        Err(AppError::not_implemented("save.resolve_interrupted_save"))
    }
}
