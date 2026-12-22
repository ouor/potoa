//! Folders and files (PRD 4.1).

use std::path::PathBuf;

use potoa_core::{
    AppError, AppResult, ErrorCode,
    date::DateSource,
    ids::{FileId, FolderId, PhotoId},
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::Engine;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: FolderId,
    pub path: String,
    pub connected: bool,
    pub photos: u32,
    pub missing: u32,
    pub cloud_only: u32,
    /// Files that are not photos, by extension.
    pub skipped: Vec<SkippedFiles>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SkippedFiles {
    pub extension: String,
    pub files: u32,
}

/// PRD IMP-13, and what the UI needs to hide or show date and place features.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySummary {
    pub photos: u32,
    pub dates: Vec<SourceCount>,
    pub undated: u32,
    pub with_place: u32,
    /// Found but not analyzed because the user has not asked yet.
    pub new_photos: u32,
    pub edit_questions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SourceCount {
    pub source: DateSource,
    pub photos: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ProblemFile {
    pub path: String,
    pub code: ErrorCode,
    /// Set when the file can be shown in Explorer.
    pub file: Option<FileId>,
}

/// "같은 사진을 편집한 것인가요?" (PRD EX-12)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct EditQuestion {
    pub old_photo: PhotoId,
    pub new_photo: PhotoId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum PairAnswer {
    Same,
    Different,
    Unknown,
}

impl Engine {
    pub fn list_folders(&self) -> AppResult<Vec<Folder>> {
        Err(AppError::not_implemented("library.list_folders"))
    }

    /// Starts reading at once. A folder that was removed before gets its data back.
    pub fn add_folder(&self, _path: PathBuf) -> AppResult<FolderId> {
        Err(AppError::not_implemented("library.add_folder"))
    }

    /// Only takes it off the list. Files and decisions stay.
    pub fn remove_folder(&self, _folder: FolderId) -> AppResult<()> {
        Err(AppError::not_implemented("library.remove_folder"))
    }

    /// Looks for changes in all folders. Does not start any AI.
    pub fn rescan(&self) -> AppResult<()> {
        Err(AppError::not_implemented("library.rescan"))
    }

    pub fn get_library_summary(&self) -> AppResult<LibrarySummary> {
        Err(AppError::not_implemented("library.get_library_summary"))
    }

    pub fn list_problem_files(&self) -> AppResult<Vec<ProblemFile>> {
        Err(AppError::not_implemented("library.list_problem_files"))
    }

    /// Empty: all of them.
    pub fn retry_problem_files(&self, _paths: Vec<String>) -> AppResult<()> {
        Err(AppError::not_implemented("library.retry_problem_files"))
    }

    pub fn list_edit_questions(&self) -> AppResult<Vec<EditQuestion>> {
        Err(AppError::not_implemented("library.list_edit_questions"))
    }

    pub fn answer_edit_question(&self, _question: EditQuestion, _answer: PairAnswer) -> AppResult<()> {
        Err(AppError::not_implemented("library.answer_edit_question"))
    }

    pub fn show_in_explorer(&self, _file: FileId) -> AppResult<()> {
        Err(AppError::not_implemented("library.show_in_explorer"))
    }
}
