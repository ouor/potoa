//! Daily copies of the database (PRD SET-6). Restoring works without an open [`Store`],
//! because it is needed when the database is damaged.
//!
//! [`Store`]: crate::Store

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
};

use potoa_core::{AppError, AppResult, ErrorCode};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::{Store, StoreError, now_ms, open_reader};

const KEEP: usize = 3;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    /// UTC milliseconds.
    #[specta(type = Number)]
    pub made_at: i64,
}

/// Newest first.
pub fn list(database: &Path) -> AppResult<Vec<Backup>> {
    let entries = match fs::read_dir(folder(database)) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(file_error(&error)),
    };
    let mut backups: Vec<Backup> = entries
        .filter_map(|entry| {
            let name = entry.ok()?.file_name().into_string().ok()?;
            let made_at = name.strip_prefix("potoa-")?.strip_suffix(".db")?.parse().ok()?;
            Some(Backup { made_at })
        })
        .collect();
    backups.sort_by_key(|backup| std::cmp::Reverse(backup.made_at));
    Ok(backups)
}

/// Makes the copy of the day when the last one is older, and deletes the oldest. A
/// damaged database never replaces a good copy.
pub fn make_if_due(store: &Store) -> AppResult<()> {
    let backups = list(&store.path)?;
    let now = now_ms();
    // A copy from the future means that the clock was wrong; do not wait for it.
    if backups
        .first()
        .is_some_and(|last| (now - DAY_MS..=now).contains(&last.made_at))
    {
        return Ok(());
    }
    make(store, KEEP)
}

/// Replaces all copies by a new one, after something was deleted for good.
pub fn make_only(store: &Store) -> AppResult<()> {
    store.empty_log()?;
    make(store, 1)
}

fn make(store: &Store, keep: usize) -> AppResult<()> {
    fs::create_dir_all(folder(&store.path)).map_err(|e| file_error(&e))?;
    let unfinished = folder(&store.path).join("unfinished.tmp");
    remove(&unfinished)?;
    copy(&store.path, &unfinished)?;
    let finished = file(&store.path, Backup { made_at: now_ms() });
    fs::rename(&unfinished, finished).map_err(|e| file_error(&e))?;
    for old in list(&store.path)?.into_iter().skip(keep) {
        remove(&file(&store.path, old))?;
    }
    Ok(())
}

fn copy(database: &Path, target: &Path) -> AppResult<()> {
    let copied = open_reader(database).and_then(|reader| {
        reader.backup(rusqlite::MAIN_DB, target, None::<fn(rusqlite::backup::Progress)>)?;
        is_healthy(&Connection::open(target)?).map_err(StoreError::from)
    });
    match copied {
        Ok(true) => Ok(()),
        Ok(false) => {
            remove(target)?;
            Err(AppError::new(ErrorCode::DatabaseDamaged, "the copy has errors"))
        }
        Err(error) => Err(error.into()),
    }
}

pub(crate) fn is_healthy(connection: &Connection) -> rusqlite::Result<bool> {
    connection.query_row("PRAGMA quick_check(1)", [], |row| {
        Ok(row.get::<_, String>(0)? == "ok")
    })
}

/// Puts the newest backup in place at the next start and keeps the damaged file.
pub fn restore_at_next_start(database: &Path) -> AppResult<()> {
    if list(database)?.is_empty() {
        return Err(AppError::new(ErrorCode::NotFound, "no backup"));
    }
    fs::write(marker(database), "").map_err(|e| file_error(&e))
}

/// Called before the database is opened. Can be interrupted anywhere: the marker goes
/// last, and until then the next start does it again.
pub(crate) fn finish_restore(database: &Path) -> AppResult<()> {
    if !marker(database).exists() {
        return Ok(());
    }
    if let Some(newest) = list(database)?.first() {
        let ready = with_suffix(database, ".restoring");
        fs::copy(file(database, *newest), &ready).map_err(|e| file_error(&e))?;
        let damaged = with_suffix(database, &format!(".damaged-{}", now_ms()));
        // The log belongs to the damaged file and would spoil the restored one.
        for suffix in ["", "-wal", "-shm"] {
            let (from, to) = (with_suffix(database, suffix), with_suffix(&damaged, suffix));
            match fs::rename(from, to) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(file_error(&error)),
                _ => {}
            }
        }
        fs::rename(ready, database).map_err(|e| file_error(&e))?;
    }
    remove(&marker(database))
}

fn folder(database: &Path) -> PathBuf {
    database.with_file_name("backups")
}

fn file(database: &Path, backup: Backup) -> PathBuf {
    folder(database).join(format!("potoa-{}.db", backup.made_at))
}

fn marker(database: &Path) -> PathBuf {
    with_suffix(database, ".restore")
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

fn remove(path: &Path) -> AppResult<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(file_error(&error)),
        _ => Ok(()),
    }
}

/// The number only: messages of the system can contain the path.
fn file_error(error: &io::Error) -> AppError {
    let code = match error.kind() {
        io::ErrorKind::StorageFull => ErrorCode::DiskFull,
        _ => ErrorCode::Internal,
    };
    AppError::new(code, format!("backup: os error {:?}", error.raw_os_error()))
}
