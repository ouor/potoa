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

    /// Downloads get their final name only after the hash check. The size also tells an
    /// older version of the file.
    fn path(&self, id: AssetId) -> Option<PathBuf> {
        let entry = self.entry(id)?;
        let found =
            |path: &PathBuf| path.is_file() && (!entry.downloaded || download::size(path) == entry.bytes);
        Some(self.target(entry)).filter(found)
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
        if self.path(id).is_some() {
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

    fn remove_if_damaged(&self, id: AssetId) -> AppResult<bool> {
        let (entry, _, expected) = self.downloadable(id)?;
        download::remove_if_damaged(&self.target(entry), &expected)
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

    /// A file that is there is taken for the right one, so a path means one file for ever.
    /// Another version gets another path (put the version in it) and a line here. Never
    /// change or remove a line: somebody may still have the file.
    #[test]
    fn a_path_never_gets_another_file() {
        let files = [
            (
                "bin/llama-vulkan/llama-server.exe",
                "9e1bf188ad916d7968794ff4db9ff5e980a570c6f80bdcb327534c23945c96bd",
            ),
            (
                "bin/exiftool/exiftool-13.70_64/exiftool.exe",
                "e57d6ad01bbfe958f42fecdf9d5ff9aaa8ab6307910fc7a9fef0a34454fabd77",
            ),
            (
                "bin/onnxruntime/onnxruntime.dll",
                "6871ccbc97f3d5bdb4095a1dcec33aa78d56f6ed8de5980ef5fa1d9f2e7c679a",
            ),
            (
                "faces/yunet-2026may.onnx",
                "ebafce4e3c118d6554634be5c27ab333b4c047a9a8c3faf1d7cf93101c22f0f0",
            ),
            (
                "faces/sface.onnx",
                "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79",
            ),
            (
                "geo/places.json",
                "0dabff1506d81a0de6f17add068bdbcf40853136b048714913f50ac816b01850",
            ),
            (
                "models/d1-2B-Q4_K_M.gguf",
                "cffbc50726df43a4e398253e160e3ea1f36ae9c8707082eabe1744016f97220a",
            ),
            (
                "models/mmproj-d1-2B-Q8_0.gguf",
                "577bf3ff355e0d68c3c6e06897e4aa3554b371114e063aabc8c8839fc2f3eecc",
            ),
            (
                "models/Qwen3.5-2B-Q4_K_M.gguf",
                "aaf42c8b7c3cab2bf3d69c355048d4a0ee9973d48f16c731c0520ee914699223",
            ),
        ];
        for entry in Assets::new(Path::new(""), Path::new("")).unwrap().entries {
            let file = (entry.path.to_str().unwrap(), entry.sha256.as_deref().unwrap());
            assert!(files.contains(&file), "a new path for {}", entry.name);
        }
        let paths: std::collections::HashSet<_> = files.iter().map(|(path, _)| path).collect();
        assert_eq!(paths.len(), files.len());
    }
}
