//! Rows of background jobs. What is left of a job is never stored: see the schema.

use potoa_core::ids::{JobId, PhotoId};
use rusqlite::{Row, Transaction, params};

use crate::{StoreResult, now_ms};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobRow {
    pub id: JobId,
    pub kind: String,
    pub status: String,
    /// The name of the `ErrorCode` for which the app paused it.
    pub pause_code: Option<String>,
    pub scope: String,
    pub total: Option<u32>,
}

/// Jobs that are not over, oldest first.
pub fn list_open(db: &Transaction<'_>) -> StoreResult<Vec<JobRow>> {
    let mut rows = db.prepare(
        "SELECT id, kind, status, pause_code, scope, total FROM job WHERE ended_at IS NULL ORDER BY id",
    )?;
    let jobs = rows.query_map([], job_row)?.collect::<Result<_, _>>()?;
    Ok(jobs)
}

fn job_row(row: &Row<'_>) -> rusqlite::Result<JobRow> {
    Ok(JobRow {
        id: JobId(row.get(0)?),
        kind: row.get(1)?,
        status: row.get(2)?,
        pause_code: row.get(3)?,
        scope: row.get(4)?,
        total: row.get(5)?,
    })
}

/// `photos` fixes the photos of the job. Without them its scope alone says what it covers.
pub fn insert(
    db: &Transaction<'_>,
    kind: &str,
    scope: &str,
    photos: Option<&[PhotoId]>,
) -> StoreResult<JobId> {
    db.execute(
        "INSERT INTO job (kind, status, scope, created_at) VALUES (?1, 'queued', ?2, ?3)",
        params![kind, scope, now_ms()],
    )?;
    let id = db.last_insert_rowid();
    let mut add = db.prepare("INSERT OR IGNORE INTO job_photo (job_id, photo_id) VALUES (?1, ?2)")?;
    for photo in photos.unwrap_or_default() {
        add.execute(params![id, photo.0])?;
    }
    Ok(JobId(id as u32))
}

/// What jobs of this kind were started for, newest first, without cancelled ones.
pub fn scopes(db: &Transaction<'_>, kind: &str) -> StoreResult<Vec<String>> {
    let mut rows = db
        .prepare_cached("SELECT scope FROM job WHERE kind = ?1 AND status <> 'cancelled' ORDER BY id DESC")?;
    Ok(rows
        .query_map([kind], |row| row.get(0))?
        .collect::<Result<_, _>>()?)
}

/// `done` and `cancelled` end the job.
pub fn set_status(
    db: &Transaction<'_>,
    job: JobId,
    status: &str,
    pause_code: Option<&str>,
) -> StoreResult<()> {
    let ended = matches!(status, "done" | "cancelled").then(now_ms);
    db.execute(
        "UPDATE job SET status = ?2, pause_code = ?3, ended_at = ?4 WHERE id = ?1",
        params![job.0, status, pause_code, ended],
    )?;
    Ok(())
}

/// What the jobs of this kind that came to their end were started for.
pub fn finished_scopes(db: &Transaction<'_>, kind: &str) -> StoreResult<Vec<String>> {
    let mut statement = db.prepare("SELECT DISTINCT scope FROM job WHERE kind = ?1 AND status = 'done'")?;
    let scopes = statement.query_map([kind], |row| row.get(0))?;
    Ok(scopes.collect::<Result<_, _>>()?)
}

pub fn set_total(db: &Transaction<'_>, job: JobId, total: u32) -> StoreResult<()> {
    db.execute("UPDATE job SET total = ?2 WHERE id = ?1", params![job.0, total])?;
    Ok(())
}

pub struct LibraryState {
    pub has_folder: bool,
    pub photos: u32,
}

pub fn library_state(db: &Transaction<'_>) -> StoreResult<LibraryState> {
    let sql = "SELECT EXISTS (SELECT 1 FROM folder WHERE active = 1), (SELECT count(*) FROM photo WHERE visible = 1)";
    let read = |row: &Row<'_>| {
        Ok(LibraryState {
            has_folder: row.get(0)?,
            photos: row.get(1)?,
        })
    };
    Ok(db.query_row(sql, [], read)?)
}
