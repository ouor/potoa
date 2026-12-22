//! Small values under a name, as JSON.

use rusqlite::{OptionalExtension, Transaction};
use serde::{Serialize, de::DeserializeOwned};

use crate::StoreResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored<T> {
    Value(T),
    /// Never set.
    Nothing,
    /// Damaged or from another version.
    Unreadable,
}

pub fn get<T: DeserializeOwned>(db: &Transaction<'_>, key: &str) -> StoreResult<Stored<T>> {
    let json: Option<String> = db
        .query_row("SELECT value FROM setting WHERE key = ?1", [key], |row| {
            row.get(0)
        })
        .optional()?;
    Ok(match json.map(|json| serde_json::from_str(&json)) {
        Some(Ok(value)) => Stored::Value(value),
        Some(Err(_)) => Stored::Unreadable,
        None => Stored::Nothing,
    })
}

pub fn set(db: &Transaction<'_>, key: &str, value: &impl Serialize) -> StoreResult<()> {
    db.execute(
        "INSERT INTO setting (key, value) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET value = excluded.value",
        [key, &serde_json::to_string(value)?],
    )?;
    Ok(())
}
