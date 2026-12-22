//! Copying photos into a new folder (PRD 13.1, OUT). Originals are only read.

pub(crate) mod work;

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use potoa_core::{
    AppError, AppResult, DiskShortage, ErrorCode,
    copy::{clean_name, date_words, folder_name, numbered},
    ids::{CopyPreviewId, CopyRunId, FileId, JobId, PhotoId},
    search::SearchQuery,
};
use potoa_store::{
    copy::{self as rows, RunRow},
    library, settings,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use self::work::Scope;
use crate::{Context, Engine, jobs::JobKind, now};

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
    /// What is copied there goes to the internet by itself. That is no `problem`, but the user
    /// should know. `None`: not that Windows knows of, which is no promise.
    pub uploads: Option<CopyUploads>,
    /// Why it cannot start: `folderInLibrary`, `folderDisconnected`, `folderReadOnly` or
    /// `diskFull`.
    pub problem: Option<ErrorCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct CopyUploads {
    /// "OneDrive", as the service calls itself.
    pub service: Option<String>,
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
    /// Part of `copied`: the copy is complete, but the drive did not take the dates of the
    /// original file.
    pub undated: u32,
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

/// The folder of the last copy, in the settings.
const LAST_PLACE: &str = "copy_place";
/// Stays free: Windows and the app itself need some room.
const SPARE: u64 = 64 << 20;

/// The last preview. Only one is on the screen at a time.
#[derive(Default)]
pub(crate) struct LastPreview(Mutex<Option<Shown>>);

struct Shown {
    id: CopyPreviewId,
    photos: Vec<PhotoId>,
    place: PathBuf,
    /// Without a number.
    name: String,
}

impl LastPreview {
    fn lock(&self) -> MutexGuard<'_, Option<Shown>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Engine {
    /// Makes nothing. `place` is the folder to put the new one into, by default the last
    /// one or the desktop. `name` is for the new folder, by default after the query.
    pub fn preview_copy(
        &self,
        target: CopyTarget,
        place: Option<String>,
        name: Option<String>,
    ) -> AppResult<CopyPreview> {
        let (photos, unsure) = self.photos_to_copy(&target)?;
        let place = match place.map(PathBuf::from) {
            Some(place) if place.is_absolute() => place,
            Some(_) => return Err(AppError::invalid("place", "relative")),
            None => self.usual_place()?,
        };
        let shown_place = place
            .to_str()
            .ok_or_else(|| AppError::invalid("place", "not Unicode"))?;
        let name = match name.and_then(|name| clean_name(&name)) {
            Some(name) => name,
            None => self.name_after(&target.query)?,
        };
        let room = room(&self.context, &photos, &place)?;
        let problem = refuse_library(&self.context, &place)
            .err()
            .map(|error| error.code);
        let service = self.context.ports.copies.sync_service(&place);
        let mut last = self.context.copy_preview.lock();
        let id = CopyPreviewId(last.as_ref().map_or(1, |shown| shown.id.0 + 1));
        let is_free = |name: &String| place.join(name).symlink_metadata().is_err();
        let preview = CopyPreview {
            id,
            photos: photos.len() as u32,
            unsure,
            bytes: room.bytes,
            place: shown_place.to_owned(),
            name: names(&name).find(is_free).unwrap_or_default(),
            free_bytes: room.free,
            uploads: service.map(|service| CopyUploads {
                service: service.name,
            }),
            problem: problem.or(room.missing.map(|_| ErrorCode::DiskFull)),
        };
        *last = Some(Shown {
            id,
            photos,
            place,
            name,
        });
        Ok(preview)
    }

    /// Makes the folder and starts to copy. Fails with the `problem` of the preview, also
    /// when that came up only now. `stale`: not the last preview.
    pub fn start_copy(&self, preview: CopyPreviewId) -> AppResult<JobId> {
        // Taken out, so that a second click does not start a second copy.
        let shown = self
            .context
            .copy_preview
            .lock()
            .take_if(|shown| shown.id == preview);
        let shown = shown.ok_or_else(|| AppError::new(ErrorCode::Stale, "not the last preview"))?;
        self.start_shown(&shown).inspect_err(|_| {
            // It can be tried again, unless there is a new one.
            self.context.copy_preview.lock().get_or_insert(shown);
        })
    }

    fn start_shown(&self, shown: &Shown) -> AppResult<JobId> {
        let place = &shown.place;
        refuse_library(&self.context, place)?;
        require_room(&self.context, &shown.photos, place)?;
        let mut mark = [0; 8];
        getrandom::fill(&mut mark).map_err(|_| AppError::new(ErrorCode::Internal, "no random number"))?;
        let mark = format!("{:016x}", u64::from_ne_bytes(mark));
        let folder = self.make_folder(place, &shown.name)?;
        self.start_in(&folder, shown, &mark).inspect_err(|_| {
            // Nobody asked for an empty folder.
            if let Err(error) = self.context.ports.copies.remove_empty_folder(&folder) {
                tracing::warn!(%error, "an empty folder is left");
            }
        })
    }

    fn start_in(&self, folder: &Path, shown: &Shown, mark: &str) -> AppResult<JobId> {
        let (Some(folder), Some(place)) = (folder.to_str(), shown.place.to_str()) else {
            return Err(AppError::invalid("place", "not Unicode"));
        };
        let store = &self.context.store;
        let run = store.write(|db| {
            settings::set(db, LAST_PLACE, &place)?;
            rows::start(db, folder, mark, &shown.photos)
        })?;
        self.start_job(JobKind::Copy, &Scope { run }, None)
            .inspect_err(|_| {
                let _ = store.write(|db| rows::discard(db, run));
            })
    }

    /// Copies what is missing into the same folder. `stale` while the run is open or
    /// nothing is missing.
    pub fn retry_copy(&self, run: CopyRunId) -> AppResult<JobId> {
        self.context.store.write(|db| {
            let row = rows::runs(db)?.into_iter().find(|row| row.id == run);
            if row.is_none_or(|row| describe(row).retryable == 0) {
                return Err(AppError::new(ErrorCode::Stale, "nothing to copy again").into());
            }
            rows::plan_again(db, run)
        })?;
        self.start_job(JobKind::Copy, &Scope { run }, None)
    }

    /// The last ones, newest first.
    pub fn list_copy_runs(&self) -> AppResult<Vec<CopyRun>> {
        let runs = self.read(rows::runs)?;
        Ok(runs.into_iter().map(describe).collect())
    }

    /// Shows the new folder in Explorer.
    pub fn open_copy_folder(&self, run: CopyRunId) -> AppResult<()> {
        let place = self.read(|db| rows::place(db, run))?;
        let place = place.ok_or_else(|| AppError::new(ErrorCode::NotFound, "the copy"))?;
        self.context.ports.copies.show_folder(Path::new(&place.folder))
    }

    /// With how many of them are unsure.
    fn photos_to_copy(&self, target: &CopyTarget) -> AppResult<(Vec<PhotoId>, u32)> {
        let nothing = || AppError::invalid("photos", "nothing to copy");
        let has_condition = SearchQuery {
            unsure: Default::default(),
            ..target.query.clone()
        } != SearchQuery::default();
        if target.photos.is_none() && !has_condition {
            return Err(nothing());
        }
        let found = self.search_photos(target.query.clone())?;
        let photos = match &target.photos {
            Some(chosen) => self.read(|db| rows::known(db, chosen))?,
            None => found.photos,
        };
        if photos.is_empty() {
            return Err(nothing());
        }
        let unsure: HashSet<_> = found.unsure.into_iter().collect();
        let count = photos.iter().filter(|photo| unsure.contains(photo)).count() as u32;
        Ok((photos, count))
    }

    /// Where the last copy went, as long as that is there.
    fn usual_place(&self) -> AppResult<PathBuf> {
        if let settings::Stored::Value(last) = self.read(|db| settings::get::<PathBuf>(db, LAST_PLACE))?
            && last.is_dir()
        {
            return Ok(last);
        }
        let desktop = self.context.ports.copies.desktop();
        desktop.ok_or_else(|| AppError::invalid("place", "no desktop"))
    }

    /// "바다 2019년"
    fn name_after(&self, query: &SearchQuery) -> AppResult<String> {
        let labels = self.describe_query(query.clone())?;
        let names = [
            labels.people.into_iter().map(|(_, name)| name).collect(),
            labels.values.into_iter().map(|(_, name)| name).collect(),
            labels.places.into_iter().map(|(_, name)| name).collect(),
            query.accounts.clone(),
            query.dates.iter().map(date_words).collect::<Vec<_>>(),
        ];
        Ok(folder_name(names.into_iter().flatten())
            .unwrap_or_else(|| format!("포토아 사진 {}", now().date())))
    }

    fn make_folder(&self, place: &Path, name: &str) -> AppResult<PathBuf> {
        for name in names(name) {
            let made = self.context.ports.copies.make_folder(place, &name);
            if made.map_err(|error| as_place(place, error))? {
                return Ok(place.join(name));
            }
        }
        Err(AppError::new(ErrorCode::Internal, "no name is free"))
    }
}

/// "바다", "바다 (2)", "바다 (3)"
fn names(name: &str) -> impl Iterator<Item = String> {
    (1..=u32::MAX).map(move |n| numbered(name, "", n))
}

/// What an error of the file system means for the folder that gets the copies.
fn as_place(place: &Path, error: AppError) -> AppError {
    let code = match error.code {
        ErrorCode::FileMissing => ErrorCode::FolderDisconnected,
        ErrorCode::FileReadOnly => ErrorCode::FolderReadOnly,
        ErrorCode::DiskFull => return AppError::disk_full(DiskShortage::at(place, None), error.detail),
        code => code,
    };
    AppError { code, ..error }
}

/// Copies in a registered folder would come back as photos of the library.
fn refuse_library(context: &Context, place: &Path) -> AppResult<()> {
    let folders = context.store.read(library::folders)?;
    let folders: Vec<_> = folders
        .into_iter()
        .map(|folder| PathBuf::from(folder.path))
        .collect();
    let is_inside = context.ports.copies.is_inside(place, &folders);
    if is_inside.map_err(|error| as_place(place, error))? {
        return Err(AppError::new(ErrorCode::FolderInLibrary, "for the copies"));
    }
    Ok(())
}

struct Room {
    bytes: u64,
    /// `None`: Windows does not tell. Then the copy shows it.
    free: Option<u64>,
    missing: Option<u64>,
}

fn room(context: &Context, photos: &[PhotoId], place: &Path) -> AppResult<Room> {
    let sources = context.store.read(|db| rows::sources(db, photos))?;
    let mut sizes = HashMap::new();
    for source in sources.iter().filter(|source| source.was_there) {
        sizes.entry(source.photo).or_insert(source.stamp.size);
    }
    let bytes: u64 = sizes.values().sum();
    let free = context.ports.copies.free_space(place).ok();
    let missing = free.and_then(|free| (bytes + SPARE).checked_sub(free));
    Ok(Room {
        bytes,
        free,
        missing: missing.filter(|&missing| missing > 0),
    })
}

fn require_room(context: &Context, photos: &[PhotoId], place: &Path) -> AppResult<()> {
    match room(context, photos, place)?.missing {
        Some(missing) => Err(AppError::disk_full(
            DiskShortage::at(place, Some(missing)),
            "for the copies",
        )),
        None => Ok(()),
    }
}

fn describe(row: RunRow) -> CopyRun {
    let is_open = row.job.is_some_and(|(_, is_open)| is_open);
    let failed = row.failed.into_iter().map(|problem| UncopiedPhoto {
        photo: problem.photo,
        file: problem.file,
        path: problem.path,
        code: problem.code,
    });
    CopyRun {
        id: row.id,
        job: row.job.map(|(job, _)| job),
        is_open,
        started_at: row.started_at,
        folder: row.folder,
        photos: row.photos,
        copied: row.copied,
        undated: row.undated,
        failed: failed.collect(),
        retryable: if is_open { 0 } else { row.photos - row.copied },
    }
}

#[cfg(test)]
mod tests;
