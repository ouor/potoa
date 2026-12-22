use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::AppResult;

/// Programs, models and data the app runs. Versions and hashes are in `potoa-assets`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum AssetId {
    LlamaServer,
    ExifTool,
    OnnxRuntime,
    FaceDetector,
    FaceRecognizer,
    PlaceData,
    DecisionModel,
    DecisionProjector,
    DraftModel,
}

/// Everything the UI shows before a download (PRD SET-1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AssetInfo {
    pub id: AssetId,
    pub name: String,
    pub version: String,
    /// Web page of the maker, as text. The app never opens it by itself.
    pub source: String,
    pub license: String,
    #[specta(type = Number)]
    pub bytes: u64,
    /// `false`: part of the installer.
    pub downloaded: bool,
}

pub trait AssetStore: Send + Sync {
    fn list(&self) -> Vec<AssetInfo>;
    /// The verified file, or `None` when it is not installed.
    fn path(&self, id: AssetId) -> Option<PathBuf>;
    /// Where downloads go. It may not exist yet.
    fn folder(&self) -> &Path;
    /// Bytes of an unfinished download, which the next one continues.
    fn received(&self, id: AssetId) -> u64;
    /// The only code in the app that uses the internet. Continues a partial file and
    /// installs it only when its hash is right. `progress` gets all bytes so far, often.
    fn download(&self, id: AssetId, progress: &dyn Fn(u64), cancelled: &AtomicBool) -> AppResult<()>;
    /// Copies a file the user already has, after checking its hash.
    fn import(&self, id: AssetId, file: PathBuf) -> AppResult<()>;
    /// Compares a downloaded file with its hash, which takes seconds. A wrong one is deleted.
    fn remove_if_damaged(&self, id: AssetId) -> AppResult<bool>;
}
