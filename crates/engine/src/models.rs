//! Model files (PRD SET-1, SET-2).

use std::path::PathBuf;

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{AssetId, AssetInfo},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::Engine;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub info: AssetInfo,
    pub state: ModelState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ModelState {
    Missing,
    Downloading {
        #[specta(type = Number)]
        received: u64,
    },
    /// Partly there. Downloading again continues.
    Stopped {
        #[specta(type = Number)]
        received: u64,
        /// `DownloadFailed`, `DiskFull`, `ChecksumMismatch`, or `None` when cancelled.
        problem: Option<ErrorCode>,
    },
    Ready,
}

impl Engine {
    /// Only what the user has to download.
    pub fn list_models(&self) -> AppResult<Vec<Model>> {
        Err(AppError::not_implemented("models.list_models"))
    }

    /// Call only after the user agreed to the licenses on screen. This is the only thing
    /// in the app that uses the internet.
    pub fn download_models(&self, _models: Vec<AssetId>) -> AppResult<()> {
        Err(AppError::not_implemented("models.download_models"))
    }

    pub fn cancel_downloads(&self) -> AppResult<()> {
        Err(AppError::not_implemented("models.cancel_downloads"))
    }

    /// Finds out from its hash which model the file is.
    pub fn import_model(&self, _file: PathBuf) -> AppResult<AssetId> {
        Err(AppError::not_implemented("models.import_model"))
    }
}
