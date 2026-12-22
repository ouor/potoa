use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    photo::{ContentHash, Coordinates, Fingerprint, Orientation, PhotoFormat},
    ports::{FileMetadata, FileStat, FileSystem, MetadataTool},
    save::{JpegBlocks, WritableFields},
};

/// Real files with a description instead of a photo, one `name=value` on each line:
/// `hash` (the image content), `captured`, `orientation`, `at=<latitude>,<longitude>`,
/// `keyword`, `description`, `error=<code>` for a file that cannot be read, and `cloud` for one that is
/// not on this PC.
#[derive(Clone, Default)]
pub struct FakeDisk {
    read: Arc<Mutex<Vec<PathBuf>>>,
    shown: Arc<Mutex<Vec<PathBuf>>>,
}

impl FakeDisk {
    /// Files whose content was read, in order.
    pub fn take_read(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self.read.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Files that were shown in the Explorer.
    pub fn take_shown(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *self.shown.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Nothing is read until the guard is dropped.
    pub fn hold(&self) -> impl Drop {
        self.read.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn read_one(&self, path: &Path) -> AppResult<FileMetadata> {
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        read.push(path.to_owned());
        let text = describe(path)?;
        let get = |name: &str| values(&text, name).next();
        if let Some(code) = get("error").and_then(ErrorCode::from_name) {
            return Err(AppError::new(code, "from the test"));
        }
        let numbers = |text: &str| -> Option<(f64, f64)> {
            let (a, b) = text.split_once(',')?;
            Some((a.parse().ok()?, b.parse().ok()?))
        };
        let keywords: Vec<String> = values(&text, "keyword").map(str::to_owned).collect();
        Ok(FileMetadata {
            fingerprint: Fingerprint {
                format: PhotoFormat::Jpeg,
                width: 400,
                height: 300,
                hash: ContentHash::ImageData(get("hash").unwrap_or(&text).to_owned()),
            },
            orientation: Orientation::from_exif(get("orientation").and_then(|o| o.parse().ok()).unwrap_or(1)),
            captured: get("captured").and_then(|date| date.parse().ok()),
            coordinates: get("at")
                .and_then(numbers)
                .map(|(latitude, longitude)| Coordinates { latitude, longitude }),
            fields: WritableFields {
                xmp_subject: (!keywords.is_empty()).then_some(keywords),
                xmp_description: get("description").map(str::to_owned),
                ..WritableFields::default()
            },
        })
    }
}

fn describe(path: &Path) -> AppResult<String> {
    fs::read_to_string(path).map_err(|_| AppError::new(ErrorCode::FileMissing, "gone"))
}

fn values<'a>(text: &'a str, name: &str) -> impl Iterator<Item = &'a str> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter(move |(key, _)| *key == name)
        .map(|(_, value)| value)
}

fn unused<T>() -> AppResult<T> {
    Err(AppError::new(ErrorCode::Internal, "not part of this fake"))
}

impl FileSystem for FakeDisk {
    fn stat(&self, path: &Path) -> AppResult<FileStat> {
        let missing = |_| AppError::new(ErrorCode::FileMissing, "gone");
        let data = fs::metadata(path).map_err(missing)?;
        Ok(FileStat {
            size: data.len(),
            modified: data.modified().map_err(missing)?,
            created: data.created().map_err(missing)?,
            read_only: data.permissions().readonly(),
            cloud_only: describe(path)?.lines().any(|line| line == "cloud"),
        })
    }

    fn replace(&self, _: &Path, _: &Path, _: &Path) -> AppResult<()> {
        unused()
    }

    fn move_new(&self, from: &Path, to: &Path) -> AppResult<()> {
        if to.exists() {
            return Err(AppError::new(ErrorCode::Internal, "there is a file already"));
        }
        fs::rename(from, to).map_err(|e| AppError::io(&e))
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

    fn show_in_explorer(&self, path: &Path) -> AppResult<()> {
        let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
        shown.push(path.to_owned());
        Ok(())
    }
}

impl MetadataTool for FakeDisk {
    fn read(&self, paths: &[&Path]) -> AppResult<Vec<AppResult<FileMetadata>>> {
        Ok(paths.iter().map(|path| self.read_one(path)).collect())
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
