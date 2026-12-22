//! Pinned programs and models: what they are, where they are, and getting them.
//!
//! `assets.json` is the single list of versions, addresses and hashes. The app and
//! `tools/dev-assets.ps1` both read it.

mod download;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use download::Expected;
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
    url: Option<String>,
    /// Of the file at `url`, which is the installed file for everything the app downloads.
    sha256: Option<String>,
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
        Some(self.target(self.entry(id)?)).filter(|path| path.is_file())
    }

    fn folder(&self) -> &Path {
        &self.downloaded
    }

    fn received(&self, id: AssetId) -> u64 {
        self.entry(id).map_or(0, |entry| {
            download::size(&with_ending(&self.target(entry), ".part"))
        })
    }

    fn download(&self, id: AssetId, progress: &dyn Fn(u64), cancelled: &AtomicBool) -> AppResult<()> {
        let (entry, url, expected) = self.downloadable(id)?;
        let target = self.target(entry);
        if target.is_file() {
            return Ok(());
        }
        let part = with_ending(&target, ".part");
        let agent = download::agent(true);
        download::download(&agent, url, &expected, &part, &target, progress, cancelled)
    }

    fn import(&self, id: AssetId, file: PathBuf) -> AppResult<()> {
        let (entry, _, expected) = self.downloadable(id)?;
        let target = self.target(entry);
        download::import(&file, &expected, &with_ending(&target, ".import"), &target)?;
        // Gigabytes nobody needs any more. It stays while a download is still writing it.
        let _ = std::fs::remove_file(with_ending(&target, ".part"));
        Ok(())
    }
}

impl Assets {
    fn entry(&self, id: AssetId) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    fn target(&self, entry: &Entry) -> PathBuf {
        let folder = if entry.downloaded {
            &self.downloaded
        } else {
            &self.bundled
        };
        folder.join(&entry.path)
    }

    fn downloadable(&self, id: AssetId) -> AppResult<(&Entry, &str, Expected<'_>)> {
        let entry = self.entry(id).filter(|entry| entry.downloaded);
        entry
            .and_then(|entry| {
                let expected = Expected {
                    bytes: entry.bytes,
                    sha256: entry.sha256.as_deref()?,
                };
                Some((entry, entry.url.as_deref()?, expected))
            })
            .ok_or_else(|| AppError::invalid("models", "not a download"))
    }
}

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(ending);
    name.into()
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
        let downloaded = |info: &AssetInfo| info.downloaded;
        for info in assets.list().into_iter().filter(downloaded) {
            assert!(assets.downloadable(info.id).is_ok(), "{:?}", info.id);
        }
        assert!(assets.downloadable(AssetId::ExifTool).is_err());
    }
}
