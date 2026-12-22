//! Small values under a name, as JSON.

use rusqlite::{OptionalExtension, Transaction};
use serde::{Serialize, de::DeserializeOwned};

use crate::StoreResult;

/// `None` when it was never set.
pub fn get<T: DeserializeOwned>(db: &Transaction<'_>, key: &str) -> StoreResult<Option<T>> {
    let json: Option<String> = db
        .query_row("SELECT value FROM setting WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(json.map(|json| serde_json::from_str(&json)).transpose()?)
}

pub fn set(db: &Transaction<'_>, key: &str, value: &impl Serialize) -> StoreResult<()> {
    db.execute(
        "INSERT INTO setting (key, value) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = excluded.value",
        [key, &serde_json::to_string(value)?],
    )?;
    Ok(())
}
