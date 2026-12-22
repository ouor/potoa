use std::path::Path;

use rusqlite::Connection;
use rusqlite_migration::{M, Migrations};

use crate::backup::BEFORE_UPDATE;

/// Never edit a released migration. Add the next file and list it here, with a file of the
/// same name in `migrations/data` that fills what is new.
///
/// A new column with a default needs only `ALTER TABLE ... ADD COLUMN`. SQLite cannot
/// change a CHECK or a type, so the table has to be made again:
///
/// 1. `DROP VIEW` every view that reads the table, also through another view.
/// 2. `CREATE TABLE x_new` with the new form.
/// 3. `INSERT INTO x_new (columns) SELECT columns FROM x`, without generated columns.
/// 4. `DROP TABLE x`. Its indexes and triggers go too.
/// 5. `ALTER TABLE x_new RENAME TO x`. The other way round, renaming `x` first, would
///    turn the references of other tables to the old one.
/// 6. Create the indexes, triggers and views again.
///
/// [`migrate`] switches foreign keys off meanwhile. A migration cannot do that itself, and
/// with them on step 4 would delete every row that refers to the table, such as what
/// people decided about photos.
const STEPS: &[&str] = &[
    include_str!("../migrations/0001_initial.sql"),
    include_str!("../migrations/0002_undo_tag_settings.sql"),
    include_str!("../migrations/0003_written_hashtag.sql"),
    include_str!("../migrations/0004_skip_reasons.sql"),
    include_str!("../migrations/0005_copies.sql"),
    include_str!("../migrations/0006_ask_for_faces.sql"),
    include_str!("../migrations/0007_seen_groups.sql"),
    include_str!("../migrations/0008_copy_uploads.sql"),
];

#[derive(Debug, thiserror::Error)]
pub enum MigrateError {
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),
    /// The database is as it was. Nothing of the messages is kept: they can quote values.
    #[error("migration from {from} failed")]
    Failed {
        from: usize,
        /// `None`: unknown, or rows that refer to nothing.
        step: Option<usize>,
        sqlite: Option<rusqlite::ErrorCode>,
    },
    #[error("made by a newer version of the app")]
    TooNew,
}

pub fn run(connection: &mut Connection, path: &Path) -> Result<(), MigrateError> {
    let current = version(connection)?;
    if current > STEPS.len() {
        return Err(MigrateError::TooNew);
    }
    if current == STEPS.len() {
        return Ok(());
    }
    if current > 0 {
        let copy = path.with_extension(format!("{BEFORE_UPDATE}{}.db", STEPS.len()));
        connection.backup(rusqlite::MAIN_DB, copy, None::<fn(rusqlite::backup::Progress)>)?;
    }
    migrate(connection, STEPS)
}

fn version(connection: &Connection) -> rusqlite::Result<usize> {
    let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
    Ok(version as usize)
}

/// All steps that are missing, or none: they are one transaction.
fn migrate(connection: &mut Connection, steps: &[&'static str]) -> Result<(), MigrateError> {
    let from = version(connection)?;
    // Every step is checked for rows that refer to nothing.
    let checked = steps.iter().map(|sql| M::up(sql).foreign_key_check()).collect();
    connection.pragma_update(None, "foreign_keys", false)?;
    let migrated = Migrations::new(checked).to_latest(connection);
    connection.pragma_update(None, "foreign_keys", true)?;
    migrated.map_err(|error| {
        let (step, sqlite) = match error {
            rusqlite_migration::Error::RusqliteError { query, err } => (
                steps.iter().position(|sql| *sql == query).map(|index| index + 1),
                err.sqlite_error_code(),
            ),
            _ => (None, None),
        };
        MigrateError::Failed { from, step, sqlite }
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rusqlite::types::Value;

    use super::*;

    /// Data as each version could have written it. Like the migrations, never edited after
    /// a release.
    const DATA: &[&str] = &[
        include_str!("../migrations/data/0001_initial.sql"),
        include_str!("../migrations/data/0002_undo_tag_settings.sql"),
        include_str!("../migrations/data/0003_written_hashtag.sql"),
        include_str!("../migrations/data/0004_skip_reasons.sql"),
        include_str!("../migrations/data/0005_copies.sql"),
        include_str!("../migrations/data/0006_ask_for_faces.sql"),
        include_str!("../migrations/data/0007_seen_groups.sql"),
        include_str!("../migrations/data/0008_copy_uploads.sql"),
    ];

    /// Tables that a step may empty, by its version. Say why.
    const EMPTIED: &[(usize, &str)] = &[
        // The one step to undo is not worth moving.
        (2, "change_batch"),
        (2, "change_item"),
    ];

    /// The columns, and the rows in the order of all of them.
    type Table = (Vec<String>, Vec<Vec<Value>>);

    fn open() -> Connection {
        let connection = Connection::open_in_memory().unwrap();
        connection.pragma_update(None, "foreign_keys", true).unwrap();
        connection
    }

    /// The newest version, with the data of all.
    fn with_data() -> Connection {
        let mut connection = open();
        for (version, data) in (1..).zip(DATA) {
            migrate(&mut connection, &STEPS[..version]).unwrap();
            fill(&connection, data);
        }
        connection
    }

    /// In one transaction, because tags and their questions refer to each other.
    fn fill(connection: &Connection, data: &str) {
        connection
            .execute_batch(&format!("BEGIN; {data} COMMIT;"))
            .unwrap();
    }

    fn rows(connection: &Connection, table: &str, columns: &[String]) -> Vec<Vec<Value>> {
        let list = columns.join(", ");
        let sql = format!("SELECT {list} FROM {table} ORDER BY {list}");
        let mut statement = connection.prepare(&sql).unwrap();
        let read = |row: &rusqlite::Row<'_>| (0..columns.len()).map(|column| row.get(column)).collect();
        statement
            .query_map([], read)
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    fn tables(connection: &Connection) -> BTreeMap<String, Table> {
        let names = "SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%'";
        let mut statement = connection.prepare(names).unwrap();
        let names = statement.query_map([], |row| row.get::<_, String>(0)).unwrap();
        names
            .map(|name| {
                let name = name.unwrap();
                let all = connection.prepare(&format!("SELECT * FROM {name}")).unwrap();
                let columns: Vec<String> = all.column_names().map(str::to_owned).collect();
                let rows = rows(connection, &name, &columns);
                (name, (columns, rows))
            })
            .collect()
    }

    fn foreign_keys_are_on(connection: &Connection) -> bool {
        connection
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap()
    }

    /// A step that drops or renames a table or column on purpose needs a word here too.
    #[test]
    fn no_step_loses_what_was_there() {
        assert_eq!(DATA.len(), STEPS.len(), "each version needs data");
        let mut connection = open();
        for version in 1..=STEPS.len() {
            let before = tables(&connection);
            migrate(&mut connection, &STEPS[..version]).unwrap();
            assert_eq!(super::version(&connection).unwrap(), version);
            assert!(foreign_keys_are_on(&connection));
            for (table, (columns, old)) in before {
                if !EMPTIED.contains(&(version, &table)) {
                    assert_eq!(rows(&connection, &table, &columns), old, "{table} in {version}");
                }
            }
            fill(&connection, DATA[version - 1]);
        }
        for (table, (_, rows)) in tables(&connection) {
            assert!(
                !rows.is_empty(),
                "{table} has no data, so nothing is known about it"
            );
        }
    }

    /// In version 5 "yes" was the default, not an answer.
    #[test]
    fn faces_are_asked_about_unless_they_were_looked_for() {
        let answer = |stored: Option<&str>, scanned: bool| -> Option<bool> {
            let mut connection = open();
            for (version, data) in (1..=5).zip(DATA) {
                migrate(&mut connection, &STEPS[..version]).unwrap();
                fill(&connection, data);
            }
            connection.execute("DELETE FROM setting", []).unwrap();
            if let Some(stored) = stored {
                let settings = format!(r#"{{"facesEnabled":{stored}}}"#);
                let insert = "INSERT INTO setting VALUES ('settings', ?1)";
                connection.execute(insert, [settings]).unwrap();
            }
            if !scanned {
                connection.execute("DELETE FROM face_scan", []).unwrap();
            }
            migrate(&mut connection, STEPS).unwrap();
            let answer = "SELECT json_extract(value, '$.facesEnabled') FROM setting";
            connection.query_row(answer, [], |row| row.get(0)).unwrap()
        };
        assert_eq!(answer(Some("true"), true), Some(true));
        assert_eq!(answer(Some("true"), false), None);
        assert_eq!(answer(Some("false"), false), Some(false));
        assert_eq!(answer(None, true), Some(true));
    }

    /// The way that is written down at [`STEPS`], with the table most others refer to.
    #[test]
    fn a_table_can_be_made_again() {
        let mut connection = with_data();
        let before = tables(&connection);
        let sql = |name: &str| -> String {
            connection
                .query_row("SELECT sql FROM sqlite_schema WHERE name = ?1", [name], |row| {
                    row.get(0)
                })
                .unwrap()
        };
        let table = sql("photo")
            .replace("CREATE TABLE photo", "CREATE TABLE photo_new")
            .replace("'raw')", "'raw', 'avif')");
        let columns =
            "id, fingerprint, format, width, height, latitude, longitude, country_id, region_id, city_id,
            auto_date_start, auto_date_end, auto_date_precision, auto_date_source,
            human_date_start, human_date_end, human_date_precision,
            visible, main_folder_key, main_name_key, ratio, created_at";
        let step = format!(
            "DROP VIEW shown_face;
             {table};
             INSERT INTO photo_new ({columns}) SELECT {columns} FROM photo;
             DROP TABLE photo;
             ALTER TABLE photo_new RENAME TO photo;
             {};
             {};",
            sql("photo_order"),
            sql("shown_face"),
        );
        let steps = [STEPS, &[step.leak()]].concat();
        migrate(&mut connection, &steps).unwrap();
        assert_eq!(tables(&connection), before);
        connection
            .execute("UPDATE photo SET format = 'avif' WHERE id = 1", [])
            .unwrap();
        let faces: u32 = connection
            .query_row("SELECT count(*) FROM shown_face", [], |row| row.get(0))
            .unwrap();
        assert!(faces > 0);
        assert!(foreign_keys_are_on(&connection));
    }

    #[test]
    fn a_step_that_fails_changes_nothing() {
        let mut connection = with_data();
        let before = tables(&connection);
        for (bad, wrong_step) in [
            (
                "DELETE FROM tag_value; SELECT * FROM nothing;",
                Some(STEPS.len() + 2),
            ),
            // Answers that refer to no photo.
            ("DELETE FROM photo;", None),
        ] {
            let steps = [STEPS, &["CREATE TABLE fine (id INTEGER) STRICT;", bad]].concat();
            let error = migrate(&mut connection, &steps).unwrap_err();
            assert!(matches!(
                error,
                MigrateError::Failed { from, step, .. } if from == STEPS.len() && step == wrong_step
            ));
            assert_eq!(tables(&connection), before);
            assert_eq!(super::version(&connection).unwrap(), STEPS.len());
            assert!(foreign_keys_are_on(&connection));
        }
    }
}
