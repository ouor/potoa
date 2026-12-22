//! Daily copies of the database (PRD SET-6). Restoring works without an open [`Store`],
//! because it is needed when the database is damaged.
//!
//! [`Store`]: crate::Store

use std::path::Path;

use potoa_core::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    /// UTC milliseconds.
    #[specta(type = Number)]
    pub made_at: i64,
}

/// Newest first.
pub fn list(_database: &Path) -> AppResult<Vec<Backup>> {
    Err(AppError::not_implemented("backup.list"))
}

/// Puts the newest backup in place at the next start and keeps the damaged file.
pub fn restore_at_next_start(_database: &Path) -> AppResult<()> {
    Err(AppError::not_implemented("backup.restore_at_next_start"))
}
