use std::path::Path;

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

use crate::backup::BEFORE_UPDATE;

/// Never edit a released migration. Add the next file and list it here.
const STEPS: &[M<'_>] = &[
    M::up(include_str!("../migrations/0001_initial.sql")).foreign_key_check(),
    M::up(include_str!("../migrations/0002_undo_tag_settings.sql")).foreign_key_check(),
];
const MIGRATIONS: Migrations<'_> = Migrations::from_slice(STEPS);

#[derive(Debug, thiserror::Error)]
pub enum MigrateError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    #[error("migration failed")]
    Failed(#[source] rusqlite_migration::Error),
    #[error("made by a newer version of the app")]
    TooNew,
}

pub fn run(connection: &mut Connection, path: &Path) -> Result<(), MigrateError> {
    let current: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let current = current as usize;
    if current > STEPS.len() {
        return Err(MigrateError::TooNew);
    }
    if current > 0 && current < STEPS.len() {
        let copy = path.with_extension(format!("{BEFORE_UPDATE}{}.db", STEPS.len()));
        connection.backup(rusqlite::MAIN_DB, copy, None::<fn(rusqlite::backup::Progress)>)?;
    }
    MIGRATIONS.to_latest(connection).map_err(MigrateError::Failed)
}

#[cfg(test)]
mod tests {
    #[test]
    fn migrations_are_valid() {
        super::MIGRATIONS.validate().unwrap();
    }
}
