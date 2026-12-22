use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::SystemTime,
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    faces::{CHILDHOOD, DIMENSIONS},
    photo::{Orientation, PhotoFormat},
    ports::{
        AssetId, AssetInfo, AssetStore, CutOff, DetectedFace, FaceAnalyzer, FaceBox, FileMetadata, FileStat,
        FileSystem, MetadataTool, PhotoDecoder, Power, RgbImage,
    },
    save::{JpegBlocks, WritableFields},
};

/// Decodes `<number>.jpg` to one pixel that holds the number, unless told to fail.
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
    fn decode(&self, path: &Path, _: PhotoFormat, _: Orientation, _: u32, _: CutOff) -> AppResult<RgbImage> {
        let name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let mut state = self.state();
        if let Some(code) = state.failures.get(&name) {
            return Err(AppError::new(*code, "from the test"));
        }
        let number: u32 = name.split('.').next().and_then(|n| n.parse().ok()).unwrap_or(0);
        state.names.push(name);
        Ok(RgbImage {
            width: 1,
            height: 1,
            pixels: number.to_le_bytes()[..3].to_vec(),
        })
    }

    fn shrink(&self, image: &RgbImage, _: u32) -> AppResult<RgbImage> {
        Ok(image.clone())
    }

    fn encode_jpeg(&self, _: &RgbImage, _: u8) -> AppResult<Vec<u8>> {
        Ok(vec![0xFF, 0xD8])
    }
}

/// Finds the faces a test put into the pictures of [`FakeDecoder`].
#[derive(Clone, Default)]
pub struct FakeFaces {
    photos: Arc<Mutex<BTreeMap<u32, Vec<f32>>>>,
    failures: Arc<Mutex<BTreeSet<u32>>>,
}

impl FakeFaces {
    /// Each face is an angle in degrees, and two are as similar as the cosine between them:
    /// up to 60 degrees is the same person, up to 66 is worth a question.
    pub fn put(&self, photo: u32, faces: &[f32]) {
        let mut photos = self.photos.lock().unwrap_or_else(PoisonError::into_inner);
        photos.insert(photo, faces.to_vec());
    }

    /// The models fail with these photos.
    pub fn fail(&self, photos: impl IntoIterator<Item = u32>) {
        let mut failures = self.failures.lock().unwrap_or_else(PoisonError::into_inner);
        failures.extend(photos);
    }
}

impl FaceAnalyzer for FakeFaces {
    fn models(&self) -> String {
        "fake".into()
    }

    fn analyze(&self, photo: &RgbImage) -> AppResult<Vec<DetectedFace>> {
        let number = photo
            .pixels
            .iter()
            .rev()
            .fold(0, |sum, byte| sum << 8 | u32::from(*byte));
        let failures = self.failures.lock().unwrap_or_else(PoisonError::into_inner);
        if failures.contains(&number) {
            return Err(AppError::new(ErrorCode::ModelFailed, "from the test"));
        }
        let photos = self.photos.lock().unwrap_or_else(PoisonError::into_inner);
        let angles = photos.get(&number).into_iter().flatten().enumerate();
        let faces = angles.map(|(index, angle)| {
            let mut vector = Box::new([0.0; DIMENSIONS]);
            (vector[1], vector[0]) = angle.to_radians().sin_cos();
            // The other way round than `Embedding::telling`.
            vector
                .iter_mut()
                .zip(CHILDHOOD)
                .for_each(|(value, common)| *value += common);
            DetectedFace {
                area: FaceBox {
                    left: index as f32 * 0.1,
                    top: 0.1,
                    width: 0.1,
                    height: 0.1,
                },
                score: 0.9,
                vector,
            }
        });
        Ok(faces.collect())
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

    fn read_original(&self, _: &Path) -> AppResult<(WritableFields, Option<JpegBlocks>)> {
        unused()
    }

    fn write_copy(&self, _: &Path, _: &Path, _: &WritableFields, _: Option<&JpegBlocks>) -> AppResult<()> {
        unused()
    }

    fn verify_copy(&self, _: &Path, _: &Path, _: &WritableFields, _: Option<&JpegBlocks>) -> AppResult<()> {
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
    fn remove_if_damaged(&self, _: AssetId) -> AppResult<bool> {
        Ok(false)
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
