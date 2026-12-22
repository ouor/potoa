//! Folders and files (PRD 4.1).

use std::{
    cmp::Reverse,
    path::{Path, PathBuf},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    date::DateSource,
    ids::{FileId, FolderId, PhotoId},
};
use potoa_store::{
    edits,
    library::{self, SkipReason},
    people, review, search,
    tags::Photos,
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Engine, import::ImportScope, jobs::JobKind, now, people::PHOTOS_TO_SHOW};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Folder {
    pub id: FolderId,
    pub path: String,
    pub connected: bool,
    pub photos: u32,
    pub missing: u32,
    pub cloud_only: u32,
    /// Folders inside that could not be opened. Their photos are missing here.
    pub unreadable_folders: u32,
    /// Photos Windows says nothing about.
    pub unreadable_files: u32,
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
    /// Photos in the unsure groups of `list_review_groups`.
    pub to_review: u32,
    /// Groups to name and questions to answer, as in `get_people`.
    pub people_to_do: u32,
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
        self.read(|db| {
            let mut folders = Vec::new();
            for folder in library::folders(db)? {
                let counts = library::folder_counts(db, folder.id)?;
                let (mut cloud_only, mut unreadable_folders, mut unreadable_files) = (0, 0, 0);
                let mut skipped = Vec::new();
                for ((reason, extension), files) in library::skipped(db, folder.id)? {
                    match reason {
                        SkipReason::CloudOnly => cloud_only += files,
                        SkipReason::UnreadableFolder => unreadable_folders += files,
                        SkipReason::UnreadableFile => unreadable_files += files,
                        SkipReason::Unsupported => skipped.push(SkippedFiles { extension, files }),
                    }
                }
                skipped.sort_by_key(|skipped| Reverse(skipped.files));
                folders.push(Folder {
                    id: folder.id,
                    path: folder.path,
                    connected: folder.connected,
                    photos: counts.photos,
                    missing: counts.missing,
                    cloud_only,
                    unreadable_folders,
                    unreadable_files,
                    skipped,
                });
            }
            Ok(folders)
        })
    }

    /// Starts reading at once. A folder that was removed before gets its data back.
    pub fn add_folder(&self, path: PathBuf) -> AppResult<FolderId> {
        if !path.is_absolute() {
            return Err(AppError::invalid("path", "relative"));
        }
        if !path.is_dir() {
            return Err(AppError::new(ErrorCode::FolderDisconnected, "add_folder"));
        }
        let path = path
            .to_str()
            .ok_or_else(|| AppError::invalid("path", "not Unicode"))?;
        let path = tidy(path);
        let folder = self.change_for_good(|db| library::add_folder(db, &path, now()))?;
        self.start_import(Some(folder))?;
        Ok(folder)
    }

    /// Only takes it off the list. Files and decisions stay.
    pub fn remove_folder(&self, folder: FolderId) -> AppResult<()> {
        self.change_for_good(|db| library::remove_folder(db, folder, now()))
    }

    /// Looks for changes in all folders. Does not start any AI.
    pub fn rescan(&self) -> AppResult<()> {
        self.start_import(None)
    }

    /// For the start of the app: finds what changed while it was closed (PRD IMP-8). Nobody
    /// sees it unless there is something to read.
    pub fn look_for_changes(&self) -> AppResult<()> {
        let has_folders = !self.read(library::folders)?.is_empty();
        // One that the last run left open looks through the folders again anyway.
        let is_looking = self.jobs.has(JobKind::Import);
        if has_folders && !is_looking {
            let scope = ImportScope {
                folder: None,
                quiet: true,
            };
            self.start_job(JobKind::Import, &scope, None)?;
        }
        Ok(())
    }

    fn start_import(&self, folder: Option<FolderId>) -> AppResult<()> {
        let scope = ImportScope { folder, quiet: false };
        self.start_job(JobKind::Import, &scope, None)?;
        Ok(())
    }

    pub fn get_library_summary(&self) -> AppResult<LibrarySummary> {
        self.read(|db| {
            let (dates, undated) = split_undated(search::count_by_source(db)?);
            Ok(LibrarySummary {
                photos: library::count_photos(db)?,
                dates,
                undated,
                with_place: library::count_with_place(db)?,
                new_photos: library::new_photos(db)?.len() as u32,
                edit_questions: edits::questions(db)?.len() as u32,
                to_review: review::count_to_review(db, Photos::All)?.tags,
                people_to_do: people::count_unnamed(db, PHOTOS_TO_SHOW)?
                    + people::open_questions(db)?.len() as u32,
            })
        })
    }

    pub fn list_problem_files(&self) -> AppResult<Vec<ProblemFile>> {
        let problems = self.read(library::problems)?;
        let problems = problems.into_iter().map(|row| ProblemFile {
            path: row.path,
            code: row.code,
            file: row.file,
        });
        Ok(problems.collect())
    }

    /// Empty: all of them. Reads files again at once. Photos the AI failed on count as not
    /// analyzed again and get their answer in the next run.
    pub fn retry_problem_files(&self, paths: Vec<String>) -> AppResult<()> {
        self.change(|db| library::forget_problems(db, &paths))?;
        self.start_import(None)
    }

    pub fn list_edit_questions(&self) -> AppResult<Vec<EditQuestion>> {
        let pairs = self.read(edits::questions)?;
        let questions = pairs
            .into_iter()
            .map(|(old_photo, new_photo)| EditQuestion { old_photo, new_photo });
        Ok(questions.collect())
    }

    /// "같아요" takes the tags, people and date that a person chose over to the new photo.
    pub fn answer_edit_question(&self, question: EditQuestion, answer: PairAnswer) -> AppResult<()> {
        let EditQuestion { old_photo, new_photo } = question;
        let is_same = match answer {
            PairAnswer::Same => Some(true),
            PairAnswer::Different => Some(false),
            PairAnswer::Unknown => None,
        };
        self.change_for_good(|db| edits::answer(db, old_photo, new_photo, is_same))
    }

    pub fn show_in_explorer(&self, file: FileId) -> AppResult<()> {
        let path = self.read(|db| library::file_path(db, file))?;
        self.context.ports.files.show_in_explorer(Path::new(&path))
    }

    /// For files of [`Self::list_problem_files`] without an id. `path` only picks one from
    /// that list, so nothing else can be opened with it.
    pub fn show_problem_file(&self, path: String) -> AppResult<()> {
        let problems = self.read(library::problems)?;
        let file = problems
            .iter()
            .find(|file| file.path == path)
            .ok_or_else(|| AppError::new(ErrorCode::NotFound, "problem file"))?;
        self.context.ports.files.show_in_explorer(Path::new(&file.path))
    }
}

/// The same folder always gets the same text: `C:\a\` and `C:/a` become `C:\a`.
fn tidy(path: &str) -> String {
    let path = path.replace('/', "\\");
    let trimmed = path.trim_end_matches('\\');
    if trimmed.ends_with(':') {
        format!("{trimmed}\\")
    } else {
        trimmed.to_owned()
    }
}

pub(crate) fn split_undated(counts: Vec<(Option<DateSource>, u32)>) -> (Vec<SourceCount>, u32) {
    let undated = counts.iter().filter(|(source, _)| source.is_none());
    let undated = undated.map(|(_, photos)| photos).sum();
    let dated = counts.into_iter().filter_map(|(source, photos)| {
        Some(SourceCount {
            source: source?,
            photos,
        })
    });
    (dated.collect(), undated)
}

#[cfg(test)]
mod tests {
    use super::tidy;

    #[test]
    fn folders_have_one_spelling() {
        assert_eq!(tidy("C:/사진/여행/"), "C:\\사진\\여행");
        assert_eq!(tidy("D:\\"), "D:\\");
        assert_eq!(tidy("\\\\nas\\photo\\"), "\\\\nas\\photo");
    }
}
