//! The library database. All SQL of the app is in this crate.
//!
//! One connection writes, several read (WAL). Writes go through [`Store::write`], so a
//! change and everything derived from it land in one transaction.

pub mod analysis;
pub mod backup;
mod convert;
pub mod copy;
pub mod edits;
pub mod faces;
pub mod jobs;
pub mod library;
mod migrate;
pub mod people;
pub mod photos;
pub mod pictures;
pub mod review;
pub mod save;
pub mod search;
pub mod settings;
pub mod tags;
pub mod trial;
pub mod undo;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use potoa_core::{AppError, ErrorCode};
use rusqlite::{Connection, OpenFlags};

pub use migrate::MigrateError;
/// What the closures of [`Store::read`] and [`Store::write`] get.
pub use rusqlite::Transaction;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error(transparent)]
    Migrate(#[from] MigrateError),
    /// A stored value is not what this version writes.
    #[error("unreadable JSON")]
    Json(#[from] serde_json::Error),
    /// The request makes no sense for the data, for example an unknown id.
    #[error(transparent)]
    Refused(#[from] AppError),
}

pub type StoreResult<T> = Result<T, StoreError>;

impl From<StoreError> for AppError {
    fn from(error: StoreError) -> Self {
        use rusqlite::ErrorCode as Sql;
        // Only the SQLite code is kept: messages can quote values.
        let (what, sqlite) = match error {
            StoreError::Refused(error) => return error,
            StoreError::Json(_) => return Self::new(ErrorCode::Internal, "stored JSON"),
            StoreError::Migrate(MigrateError::TooNew) => {
                return Self::new(ErrorCode::DatabaseTooNew, "made by a newer version");
            }
            StoreError::Sqlite(e) | StoreError::Migrate(MigrateError::Sqlite(e)) => {
                ("database".to_owned(), e.sqlite_error_code())
            }
            StoreError::Migrate(MigrateError::Failed { from, step, sqlite }) => {
                (format!("migration from {from}, step {step:?}"), sqlite)
            }
        };
        let code = match sqlite {
            Some(Sql::DatabaseCorrupt | Sql::NotADatabase) => ErrorCode::DatabaseDamaged,
            Some(Sql::DiskFull) => ErrorCode::DiskFull,
            _ => ErrorCode::Internal,
        };
        Self::new(code, format!("{what}: {sqlite:?}"))
    }
}

/// Readers that are kept for the next request. Each can hold 32 MB of pages.
const MOST_IDLE: usize = 4;

pub struct Store {
    path: PathBuf,
    writer: Mutex<Connection>,
    readers: Mutex<Vec<Connection>>,
    /// Held while a copy is made: one from before a deletion must not appear after it.
    copying: Mutex<()>,
}

impl Store {
    /// Opens or creates the database and brings it to the newest schema. A copy is made
    /// next to it before an existing database is migrated.
    pub fn open(path: &Path) -> StoreResult<Self> {
        backup::finish_replacement(path)?;
        let mut writer = Connection::open(path)?;
        configure(&writer)?;
        // Damage in the middle of the file would show only later, in some search.
        if !backup::is_healthy(&writer)? {
            return Err(AppError::new(ErrorCode::DatabaseDamaged, "quick_check").into());
        }
        migrate::run(&mut writer, path)?;
        let store = Self {
            path: path.to_owned(),
            writer: Mutex::new(writer),
            readers: Mutex::default(),
            copying: Mutex::default(),
        };
        store.write(tags::add_builtin)?;
        store.write(tags::rebuild_forgotten)?;
        Ok(store)
    }

    /// Runs `work` in one write transaction. An error rolls everything back.
    pub fn write<T>(&self, work: impl FnOnce(&Transaction<'_>) -> StoreResult<T>) -> StoreResult<T> {
        let mut writer = lock(&self.writer);
        let transaction = writer.transaction()?;
        let result = work(&transaction)?;
        transaction.commit()?;
        Ok(result)
    }

    /// The log keeps old pages until it is written over.
    fn empty_log(&self) -> StoreResult<()> {
        let is_busy: bool =
            lock(&self.writer).query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
        if is_busy {
            return Err(AppError::new(ErrorCode::Internal, "the log is being read").into());
        }
        Ok(())
    }

    /// Runs `work` on a read-only connection with one consistent view of the data.
    pub fn read<T>(&self, work: impl FnOnce(&Transaction<'_>) -> StoreResult<T>) -> StoreResult<T> {
        let pooled = lock(&self.readers).pop();
        let mut reader = match pooled {
            Some(reader) => reader,
            None => open_reader(&self.path)?,
        };
        let result = reader
            .transaction()
            .map_err(StoreError::from)
            .and_then(|view| work(&view));
        let mut readers = lock(&self.readers);
        if readers.len() < MOST_IDLE {
            readers.push(reader);
        }
        result
    }
}

fn open_reader(path: &Path) -> StoreResult<Connection> {
    let reader = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    configure(&reader)?;
    Ok(reader)
}

fn configure(connection: &Connection) -> rusqlite::Result<()> {
    connection.busy_timeout(std::time::Duration::from_secs(5))?;
    connection.pragma_update(None, "foreign_keys", true)?;
    connection.pragma_update(None, "cache_size", -32 * 1024)?;
    connection.pragma_update(None, "temp_store", "memory")?;
    if !connection.is_readonly(rusqlite::MAIN_DB)? {
        connection.pragma_update(None, "journal_mode", "wal")?;
        // Deleted faces must not stay readable in the file (PRD SET-4).
        connection.pragma_update(None, "secure_delete", true)?;
        // Decisions of a person and steps of a file save must survive a power cut.
        connection.pragma_update(None, "synchronous", "full")?;
    }
    Ok(())
}

/// Moments in the database: UTC milliseconds.
pub(crate) fn now_ms() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    since.as_millis() as i64
}

/// A panic elsewhere rolled its transaction back, so the connection is still good.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
