use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::SystemTime,
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    photo::{Orientation, PhotoFormat},
    ports::{
        AssetId, AssetInfo, AssetStore, FileMetadata, FileStat, FileSystem, MetadataTool, PhotoDecoder,
        Power, RgbImage,
    },
    save::WritableFields,
};

/// Decodes every path to the same small picture, unless told to fail.
#[derive(Clone, Default)]
pub struct FakeDecoder(Arc<Mutex<Decoded>>);

#[derive(Default)]
struct Decoded {
    names: Vec<String>,
    failures: BTreeMap<String, ErrorCode>,
}

impl FakeDecoder {
    pub fn fail(&self, file_name: &str, code: ErrorCode) {
        self.state().failures.insert(file_name.to_owned(), code);
    }

    /// File names in the order they were decoded.
    pub fn decoded(&self) -> Vec<String> {
        self.state().names.clone()
    }

    pub fn forget(&self) {
        self.state().names.clear();
    }

    fn state(&self) -> MutexGuard<'_, Decoded> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl PhotoDecoder for FakeDecoder {
    fn decode(&self, path: &Path, _: PhotoFormat, _: Orientation, _: u32) -> AppResult<RgbImage> {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut state = self.state();
        if let Some(code) = state.failures.get(&name) {
            return Err(AppError::new(*code, "from the test"));
        }
        state.names.push(name);
        Ok(RgbImage {
            width: 1,
            height: 1,
            pixels: vec![0; 3],
        })
    }

    fn encode_jpeg(&self, _: &RgbImage, _: u8) -> AppResult<Vec<u8>> {
        Ok(vec![0xFF, 0xD8])
    }
}

/// Counts who keeps the PC awake.
#[derive(Clone, Default)]
pub struct FakePower(Arc<AtomicUsize>);

impl FakePower {
    pub fn held(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

impl Power for FakePower {
    fn stay_awake(&self) -> AppResult<Box<dyn Send>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Awake(self.0.clone())))
    }
}

struct Awake(Arc<AtomicUsize>);

impl Drop for Awake {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The ports that jobs of the AI hardly touch: every file exists, and nothing else works.
#[derive(Clone, Default)]
pub struct FakeWorld;

fn unused<T>() -> AppResult<T> {
    Err(AppError::new(ErrorCode::Internal, "not part of this fake"))
}

impl FileSystem for FakeWorld {
    fn stat(&self, _: &Path) -> AppResult<FileStat> {
        Ok(FileStat {
            size: 1,
            modified: SystemTime::UNIX_EPOCH,
            created: SystemTime::UNIX_EPOCH,
            read_only: false,
            cloud_only: false,
        })
    }

    fn replace(&self, _: &Path, _: &Path, _: &Path) -> AppResult<()> {
        unused()
    }

    fn move_new(&self, _: &Path, _: &Path) -> AppResult<()> {
        unused()
    }

    fn flush(&self, _: &Path) -> AppResult<()> {
        unused()
    }

    fn sha256(&self, _: &Path) -> AppResult<String> {
        unused()
    }

    fn free_space(&self, _: &Path) -> AppResult<u64> {
        unused()
    }

    fn show_in_explorer(&self, _: &Path) -> AppResult<()> {
        unused()
    }
}

impl MetadataTool for FakeWorld {
    fn read(&self, _: &[&Path]) -> AppResult<Vec<AppResult<FileMetadata>>> {
        unused()
    }

    fn read_fields(&self, _: &Path) -> AppResult<WritableFields> {
        unused()
    }

    fn write_copy(&self, _: &Path, _: &Path, _: &WritableFields) -> AppResult<()> {
        unused()
    }

    fn verify_copy(&self, _: &Path, _: &Path, _: &WritableFields) -> AppResult<()> {
        unused()
    }

    fn create_sidecar(&self, _: &Path, _: &WritableFields) -> AppResult<()> {
        unused()
    }

    fn raw_preview(&self, _: &Path) -> AppResult<Vec<u8>> {
        unused()
    }
}

impl AssetStore for FakeWorld {
    fn list(&self) -> Vec<AssetInfo> {
        Vec::new()
    }

    fn path(&self, _: AssetId) -> Option<PathBuf> {
        None
    }

    fn folder(&self) -> &Path {
        Path::new("")
    }
    fn received(&self, _: AssetId) -> u64 {
        0
    }
    fn download(&self, _: AssetId, _: &dyn Fn(u64), _: &AtomicBool) -> AppResult<()> {
        unused()
    }

    fn import(&self, _: AssetId, _: PathBuf) -> AppResult<()> {
        unused()
    }
}
