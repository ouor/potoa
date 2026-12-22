//! Daily copies of the database (PRD SET-6), and what to do when it is damaged: restore
//! one, or start with an empty library. Both work without an open [`Store`], keep the
//! damaged file and never touch photos.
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

use crate::{Store, StoreError, library, lock, now_ms, open_reader};

/// Of different days.
const KEEP: usize = 3;
/// Followed by the moment.
const DAMAGED: &str = ".damaged-";
const RESTORING: &str = ".restoring";
const UNFINISHED: &str = "unfinished.tmp";
/// Instead of the extension, followed by the version and ".db".
pub(crate) const BEFORE_UPDATE: &str = "before-v";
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
    let mut backups: Vec<Backup> = files_in(&folder(database))?
        .iter()
        .filter_map(|(name, _)| number_in(name, "potoa-", ".db").map(|made_at| Backup { made_at }))
        .collect();
    backups.sort_by_key(|backup| std::cmp::Reverse(backup.made_at));
    Ok(backups)
}

/// The backups that would work, newest first. Reads them completely.
pub fn list_healthy(database: &Path) -> AppResult<Vec<Backup>> {
    let mut backups = list(database)?;
    backups.retain(|backup| {
        let opened = Connection::open(file(database, *backup));
        opened.is_ok_and(|copy| is_healthy(&copy).unwrap_or(false))
    });
    Ok(backups)
}

/// Makes the copy of the day when the last one is older, and deletes the oldest. A
/// damaged database never replaces a good copy, and neither does a library without photos.
pub fn make_if_due(store: &Store) -> AppResult<()> {
    let _alone = lock(&store.copying);
    let backups = list(&store.path)?;
    let now = now_ms();
    // A copy from the future means that the clock was wrong; do not wait for it.
    if backups
        .first()
        .is_some_and(|last| (now - DAY_MS..=now).contains(&last.made_at))
    {
        return Ok(());
    }
    if !store.read(library::has_photos).map_err(AppError::from)? {
        return Ok(());
    }
    make(store)?;
    delete_old(store)
}

/// After a save or a restore. An older copy would not know which words in the files are
/// the app's, and could not take the save back. Takes about a second for every 100 MB.
pub fn make_now(store: &Store) -> AppResult<()> {
    let _alone = lock(&store.copying);
    make(store)?;
    delete_old(store)
}

/// Keeps the newest copy of each day, so that many saves on one day do not push out the
/// days before.
fn delete_old(store: &Store) -> AppResult<()> {
    let all = list(&store.path)?;
    let mut kept = all.clone();
    kept.dedup_by_key(|backup| backup.made_at / DAY_MS);
    kept.truncate(KEEP);
    for old in all.into_iter().filter(|backup| !kept.contains(backup)) {
        remove(&file(&store.path, old))?;
    }
    Ok(())
}

/// Replaces all copies by a new one, after something was deleted for good. Damaged
/// databases and copies from before an update go too. Returns the files that are still
/// there: only without any is it gone.
pub fn make_only(store: &Store) -> AppResult<Vec<PathBuf>> {
    let _alone = lock(&store.copying);
    store.empty_log()?;
    let new = make(store)?;
    let mut old = copies(&store.path)?;
    old.retain(|path| *path != new && remove(path).is_err());
    Ok(old)
}

/// Whether a damaged database was set aside. Its owner may still hope to rescue it.
pub fn has_damaged(store: &Store) -> AppResult<bool> {
    let files = files_in(parent(&store.path))?;
    let damaged = prefix(&store.path, DAMAGED);
    Ok(files
        .iter()
        .any(|(name, _)| number_in(name, &damaged, "").is_some()))
}

fn make(store: &Store) -> AppResult<PathBuf> {
    fs::create_dir_all(folder(&store.path)).map_err(|e| file_error(&e))?;
    let unfinished = folder(&store.path).join(UNFINISHED);
    remove(&unfinished)?;
    copy(&store.path, &unfinished)?;
    let finished = file(&store.path, Backup { made_at: now_ms() });
    fs::rename(&unfinished, &finished).map_err(|e| file_error(&e))?;
    Ok(finished)
}

/// Every copy the app ever makes of the database, by the exact form of its name: other
/// files in the folder are not ours to delete.
fn copies(database: &Path) -> AppResult<Vec<PathBuf>> {
    let damaged = prefix(database, DAMAGED);
    let restoring = prefix(database, RESTORING);
    let before_update = database.with_extension(BEFORE_UPDATE);
    let before_update = before_update.file_name().unwrap_or_default().to_string_lossy();
    let is_beside = |name: &str| {
        name == restoring
            || number_in(name, &damaged, "").is_some()
            || number_in(name, &before_update, ".db").is_some()
    };
    let is_backup = |name: &str| name == UNFINISHED || number_in(name, "potoa-", ".db").is_some();
    // SQLite leaves files of its own after a crash.
    let without_log = |name: &str| {
        let logs = ["-wal", "-shm", "-journal"];
        let database = logs.iter().find_map(|log| name.strip_suffix(log));
        database.unwrap_or(name).to_owned()
    };
    let beside = files_in(parent(database))?;
    let beside = beside
        .into_iter()
        .filter(|(name, _)| is_beside(&without_log(name)));
    let backups = files_in(&folder(database))?;
    let backups = backups
        .into_iter()
        .filter(|(name, _)| is_backup(&without_log(name)));
    Ok(beside.chain(backups).map(|(_, path)| path).collect())
}

/// Names and paths. A folder that does not exist has none.
fn files_in(folder: &Path) -> AppResult<Vec<(String, PathBuf)>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(file_error(&error)),
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| file_error(&e))?;
        if entry.file_type().is_ok_and(|kind| kind.is_file())
            && let Ok(name) = entry.file_name().into_string()
        {
            files.push((name, entry.path()));
        }
    }
    Ok(files)
}

/// The number between the two, written as the app writes it.
fn number_in(name: &str, before: &str, after: &str) -> Option<i64> {
    let digits = name.strip_prefix(before)?.strip_suffix(after)?;
    let number: i64 = digits.parse().ok()?;
    (number >= 0 && number.to_string() == digits).then_some(number)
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

/// Puts the newest healthy backup in place at the next start and keeps the damaged file.
/// What was decided since then is lost, so a working database is refused.
pub fn restore_at_next_start(database: &Path) -> AppResult<()> {
    if list_healthy(database)?.is_empty() {
        return Err(AppError::new(ErrorCode::NotFound, "no healthy backup"));
    }
    refuse_working(database)?;
    fs::write(marker(database), RESTORE).map_err(|e| file_error(&e))
}

/// Begins an empty library at the next start and keeps the damaged file. Everything that
/// was only in the app is gone from it, so a working database is refused.
pub fn start_new_at_next_start(database: &Path) -> AppResult<()> {
    refuse_working(database)?;
    fs::write(marker(database), START_NEW).map_err(|e| file_error(&e))
}

fn refuse_working(database: &Path) -> AppResult<()> {
    if is_damaged(database) {
        return Ok(());
    }
    Err(AppError::invalid("database", "not damaged"))
}

fn is_damaged(database: &Path) -> bool {
    match open_reader(database).and_then(|reader| Ok(is_healthy(&reader)?)) {
        Ok(healthy) => !healthy,
        Err(error) => AppError::from(error).code == ErrorCode::DatabaseDamaged,
    }
}

/// What is in the marker.
const RESTORE: &str = "";
const START_NEW: &str = "new";

/// Called before the database is opened. Can be interrupted anywhere: the marker goes
/// last, and until then the next start does it again.
pub(crate) fn finish_replacement(database: &Path) -> AppResult<()> {
    let wish = match fs::read_to_string(marker(database)) {
        Ok(wish) => wish,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(file_error(&error)),
    };
    if wish == START_NEW {
        set_aside(database)?;
    } else if let Some(newest) = list_healthy(database)?.first() {
        let ready = with_suffix(database, RESTORING);
        fs::copy(file(database, *newest), &ready).map_err(|e| file_error(&e))?;
        set_aside(database)?;
        fs::rename(ready, database).map_err(|e| file_error(&e))?;
    }
    remove(&marker(database))
}

/// The log goes too: it belongs to the damaged file and would spoil the next one.
fn set_aside(database: &Path) -> AppResult<()> {
    let damaged = with_suffix(database, &format!("{DAMAGED}{}", now_ms()));
    for suffix in ["", "-wal", "-shm"] {
        let (from, to) = (with_suffix(database, suffix), with_suffix(&damaged, suffix));
        match fs::rename(from, to) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(file_error(&error)),
            _ => {}
        }
    }
    Ok(())
}

fn parent(database: &Path) -> &Path {
    database.parent().unwrap_or(Path::new("."))
}

/// How the names of files begin that belong to the database.
fn prefix(database: &Path, suffix: &str) -> String {
    let name = with_suffix(database, suffix);
    name.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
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
