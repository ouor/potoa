//! Photos copied into folders outside of the library (PRD OUT).

use potoa_core::{
    ErrorCode,
    ids::{CopyRunId, FileId, JobId, PhotoId},
    photo::PhotoFormat,
    ports::SyncService,
};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};

use crate::{
    StoreResult,
    convert::{Db, id_list},
    library::Stamp,
    now_ms,
};

/// Runs whose result can still be looked at.
const KEPT: u32 = 10;

/// A file that a photo can be copied from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub file: FileId,
    pub photo: PhotoId,
    pub format: PhotoFormat,
    pub path: String,
    /// As the import or a save of tags left it.
    pub stamp: Stamp,
    /// The registered folder it is in.
    pub folder: String,
    /// It was there at the last scan.
    pub was_there: bool,
}

/// By photo, and for each the most promising file first.
pub fn sources(db: &Transaction<'_>, photos: &[PhotoId]) -> StoreResult<Vec<Source>> {
    let mut statement = db.prepare_cached(
        "SELECT f.id, f.photo_id, p.format, f.path, f.size, f.modified_ns, d.path,
             d.connected = 1 AND f.status = 'present' AS was_there
         FROM photo_file f JOIN photo p ON p.id = f.photo_id
             JOIN folder d ON d.id = f.folder_id AND d.active = 1
         WHERE f.photo_id IN (SELECT value FROM json_each(?1))
         ORDER BY f.photo_id, was_there DESC, f.path_key",
    )?;
    let rows = statement.query_map([id_list(photos)], |row| {
        Ok(Source {
            file: FileId(row.get(0)?),
            photo: PhotoId(row.get(1)?),
            format: row.get::<_, Db<_>>(2)?.0,
            path: row.get(3)?,
            stamp: Stamp {
                size: row.get::<_, i64>(4)? as u64,
                modified_ns: row.get(5)?,
            },
            folder: row.get(6)?,
            was_there: row.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Each of `photos` once, without what is not in the library.
pub fn known(db: &Transaction<'_>, photos: &[PhotoId]) -> StoreResult<Vec<PhotoId>> {
    let mut statement =
        db.prepare("SELECT id FROM photo WHERE visible = 1 AND id IN (SELECT value FROM json_each(?1))")?;
    let rows = statement.query_map([id_list(photos)], |row| row.get(0).map(PhotoId))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Forgets old runs, except those with something left to tidy up.
pub fn start(
    db: &Transaction<'_>,
    folder: &str,
    mark: &str,
    uploads: Option<&SyncService>,
    photos: &[PhotoId],
) -> StoreResult<CopyRunId> {
    db.execute(
        "DELETE FROM copy_run WHERE id NOT IN (SELECT id FROM copy_run ORDER BY id DESC LIMIT ?1)
             AND NOT EXISTS (SELECT 1 FROM copy_item i WHERE i.run_id = copy_run.id AND i.step = 'copying')
             AND NOT EXISTS (SELECT 1 FROM job j WHERE j.kind = 'copy' AND j.ended_at IS NULL
                 AND json_extract(j.scope, '$.run') = copy_run.id)",
        [KEPT - 1],
    )?;
    db.execute(
        "INSERT INTO copy_run (folder, mark, started_at, uploads_to) VALUES (?1, ?2, ?3, ?4)",
        params![
            folder,
            mark,
            now_ms(),
            uploads.map(|to| to.name.as_deref().unwrap_or(""))
        ],
    )?;
    let run = CopyRunId(db.last_insert_rowid() as u32);
    let mut add = db.prepare("INSERT INTO copy_item (run_id, photo_id, step) VALUES (?1, ?2, 'planned')")?;
    for photo in photos {
        add.execute(params![run.0, photo.0])?;
    }
    Ok(run)
}

/// For a run that never began.
pub fn discard(db: &Transaction<'_>, run: CopyRunId) -> StoreResult<()> {
    db.execute("DELETE FROM copy_run WHERE id = ?1", [run.0])?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub folder: String,
    pub mark: String,
}

pub fn place(db: &Transaction<'_>, run: CopyRunId) -> StoreResult<Option<Place>> {
    let mut statement = db.prepare_cached("SELECT folder, mark FROM copy_run WHERE id = ?1")?;
    let read = |row: &rusqlite::Row<'_>| {
        Ok(Place {
            folder: row.get(0)?,
            mark: row.get(1)?,
        })
    };
    Ok(statement.query_row([run.0], read).optional()?)
}

/// By id, so in the order in which they are copied.
pub fn planned(db: &Transaction<'_>, run: CopyRunId) -> StoreResult<Vec<PhotoId>> {
    let mut statement = db
        .prepare("SELECT photo_id FROM copy_item WHERE run_id = ?1 AND step = 'planned' ORDER BY photo_id")?;
    let rows = statement.query_map([run.0], |row| row.get(0).map(PhotoId))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn plan_again(db: &Transaction<'_>, run: CopyRunId) -> StoreResult<()> {
    db.execute(
        "UPDATE copy_item SET step = 'planned', file_id = NULL, code = NULL
         WHERE run_id = ?1 AND step = 'failed'",
        [run.0],
    )?;
    Ok(())
}

/// A file of the app in the folder, under its final name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Made {
    pub name: String,
    pub hash: String,
    /// Its dates are not those of the original.
    #[serde(default)]
    pub undated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    Planned,
    /// With the names that the copies are about to get. Empty: not that far.
    Copying(Vec<Made>),
    Copied(Vec<Made>),
    Failed(Option<FileId>, ErrorCode),
}

pub fn put(db: &Transaction<'_>, run: CopyRunId, photo: PhotoId, progress: &Progress) -> StoreResult<()> {
    let (step, made, file, code) = match progress {
        Progress::Planned => ("planned", None, None, None),
        Progress::Copying(made) => ("copying", Some(made), None, None),
        Progress::Copied(made) => ("copied", Some(made), None, None),
        Progress::Failed(file, code) => ("failed", None, *file, Some(code.name())),
    };
    let made = made.map(serde_json::to_string).transpose()?;
    db.prepare_cached(
        "UPDATE copy_item SET step = ?3, made = ?4, file_id = ?5, code = ?6 WHERE run_id = ?1 AND photo_id = ?2",
    )?
    .execute(params![run.0, photo.0, step, made, file.map(|file| file.0), code])?;
    Ok(())
}

/// Photos that were being copied when the app ended or the folder went away.
pub fn unfinished(db: &Transaction<'_>) -> StoreResult<Vec<(CopyRunId, PhotoId, Vec<Made>)>> {
    let mut statement =
        db.prepare("SELECT run_id, photo_id, made FROM copy_item WHERE step = 'copying' ORDER BY run_id")?;
    let rows = statement.query_and_then([], |row| {
        let made: Option<String> = row.get(2)?;
        // Without the names the copies are only unfinished ones, which are made again.
        let made = made.and_then(|json| serde_json::from_str(&json).ok());
        Ok((
            CopyRunId(row.get(0)?),
            PhotoId(row.get(1)?),
            made.unwrap_or_default(),
        ))
    })?;
    rows.collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRow {
    pub id: CopyRunId,
    pub folder: String,
    pub started_at: i64,
    /// The last job for it, and whether that is not over.
    pub job: Option<(JobId, bool)>,
    pub photos: u32,
    pub copied: u32,
    /// Part of `copied`: with other dates than the originals.
    pub undated: u32,
    /// As it was at the start.
    pub uploads: Option<SyncService>,
    pub failed: Vec<Problem>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub photo: PhotoId,
    pub file: Option<FileId>,
    pub path: Option<String>,
    pub code: ErrorCode,
}

/// Newest first.
pub fn runs(db: &Transaction<'_>) -> StoreResult<Vec<RunRow>> {
    let mut runs = db.prepare(
        "SELECT r.id, r.folder, r.started_at, j.id, j.ended_at IS NULL, count(i.photo_id),
             count(*) FILTER (WHERE i.step = 'copied'),
             count(*) FILTER (WHERE i.step = 'copied'
                 AND EXISTS (SELECT 1 FROM json_each(i.made) m WHERE m.value ->> '$.undated')),
             r.uploads_to
         FROM copy_run r LEFT JOIN copy_item i ON i.run_id = r.id
             LEFT JOIN job j ON j.id = (SELECT max(id) FROM job
                 WHERE kind = 'copy' AND json_extract(scope, '$.run') = r.id)
         GROUP BY r.id ORDER BY r.id DESC",
    )?;
    let mut problems = db.prepare(
        "SELECT i.photo_id, i.file_id, f.path, i.code
         FROM copy_item i LEFT JOIN photo_file f ON f.id = i.file_id
         WHERE i.run_id = ?1 AND i.step = 'failed' ORDER BY f.path_key, i.photo_id",
    )?;
    let rows = runs.query_and_then([], |row| {
        let id: u32 = row.get(0)?;
        let failed = problems.query_map([id], |row| {
            let code: Option<String> = row.get(3)?;
            Ok(Problem {
                photo: PhotoId(row.get(0)?),
                file: row.get::<_, Option<_>>(1)?.map(FileId),
                path: row.get(2)?,
                code: code
                    .and_then(|code| ErrorCode::from_name(&code))
                    .unwrap_or(ErrorCode::Internal),
            })
        })?;
        let job: Option<u32> = row.get(3)?;
        let is_open = row.get(4)?;
        Ok(RunRow {
            id: CopyRunId(id),
            folder: row.get(1)?,
            started_at: row.get(2)?,
            job: job.map(|job| (JobId(job), is_open)),
            photos: row.get(5)?,
            copied: row.get(6)?,
            undated: row.get(7)?,
            uploads: row.get::<_, Option<String>>(8)?.map(|name| SyncService {
                name: Some(name).filter(|name| !name.is_empty()),
            }),
            failed: failed.collect::<Result<_, _>>()?,
        })
    })?;
    rows.collect()
}
