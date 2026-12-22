//! Pinned programs and models: what they are, where they are, and getting them.
//!
//! `assets.json` is the single list of versions, addresses and hashes. The app and
//! `tools/dev-assets.ps1` both read it.

use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use potoa_core::{
    AppError, AppResult,
    ports::{AssetId, AssetInfo, AssetStore},
};
use serde::Deserialize;

/// Fields that only `tools/dev-assets.ps1` reads are left out.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Entry {
    id: AssetId,
    name: String,
    version: String,
    source: String,
    license: String,
    bytes: u64,
    /// Below the bundled or the downloaded folder.
    path: PathBuf,
    /// Downloaded by the app when the user agrees. Otherwise part of the installer.
    downloaded: bool,
}

pub struct Assets {
    entries: Vec<Entry>,
    bundled: PathBuf,
    downloaded: PathBuf,
}

impl Assets {
    /// During development both folders are `.local`.
    pub fn new(bundled: &Path, downloaded: &Path) -> AppResult<Self> {
        let entries = serde_json::from_str(include_str!("../assets.json"))
            .map_err(|e| AppError::new(potoa_core::ErrorCode::Internal, format!("assets.json: {e}")))?;
        Ok(Self {
            entries,
            bundled: bundled.to_owned(),
            downloaded: downloaded.to_owned(),
        })
    }
}

impl AssetStore for Assets {
    fn list(&self) -> Vec<AssetInfo> {
        let info = |entry: &Entry| AssetInfo {
            id: entry.id,
            name: entry.name.clone(),
            version: entry.version.clone(),
            source: entry.source.clone(),
            license: entry.license.clone(),
            bytes: entry.bytes,
            downloaded: entry.downloaded,
        };
        self.entries.iter().map(info).collect()
    }

    /// Downloads get their final name only after the hash check, so being there means
    /// being verified.
    fn path(&self, id: AssetId) -> Option<PathBuf> {
        let entry = self.entries.iter().find(|entry| entry.id == id)?;
        let folder = if entry.downloaded {
            &self.downloaded
        } else {
            &self.bundled
        };
        Some(folder.join(&entry.path)).filter(|path| path.is_file())
    }

    fn download(&self, _: AssetId, _: &dyn Fn(u64), _: &AtomicBool) -> AppResult<()> {
        Err(AppError::not_implemented("assets.download"))
    }

    fn import(&self, _: AssetId, _: PathBuf) -> AppResult<()> {
        Err(AppError::not_implemented("assets.import"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_is_complete_and_missing_files_have_no_path() {
        let assets = Assets::new(Path::new("nowhere"), Path::new("nowhere")).unwrap();
        let ids: Vec<_> = assets.list().iter().map(|info| info.id).collect();
        use AssetId::*;
        let all = [
            LlamaServer,
            ExifTool,
            OnnxRuntime,
            FaceDetector,
            FaceRecognizer,
            PlaceData,
            DecisionModel,
            DecisionProjector,
            DraftModel,
        ];
        assert_eq!(ids, all);
        assert!(all.iter().all(|id| assets.path(*id).is_none()));
    }
}
