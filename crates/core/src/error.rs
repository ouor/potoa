//! The one error type that crosses crate and IPC boundaries.

use std::{
    io,
    path::{Component, Path, Prefix},
};

use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

pub type AppResult<T> = Result<T, AppError>;

/// What went wrong, as a stable code. The UI owns the wording for each code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// The feature exists in the contract but has no implementation yet.
    NotImplemented,
    Internal,
    InvalidInput,
    NotFound,
    /// The data changed since the caller last read it. Reload and retry.
    Stale,
    /// A trial has to finish before the full run.
    TrialRequired,
    ModelMissing,
    ModelFailed,
    GpuUnavailable,
    GpuOutOfMemory,
    ModelTimeout,
    DownloadFailed,
    ChecksumMismatch,
    DiskFull,
    FileMissing,
    FileInUse,
    FileReadOnly,
    FileCloudOnly,
    FileCorrupt,
    FileChanged,
    FormatUnsupported,
    FolderDisconnected,
    DatabaseDamaged,
    Cancelled,
}

impl ErrorCode {
    /// The name used by the UI and stored in the database.
    pub fn name(self) -> String {
        match serde_json::to_value(self) {
            Ok(serde_json::Value::String(name)) => name,
            _ => unreachable!("a code is written as its name"),
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        serde_json::from_value(name.into()).ok()
    }
}

/// How much room is missing, and where.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DiskShortage {
    /// "C:". `None` for a network folder.
    pub drive: Option<String>,
    /// Bytes. `None` when only the attempt to write showed that the disk is full.
    #[specta(type = Option<Number>)]
    pub missing: Option<u64>,
}

impl DiskShortage {
    pub fn at(folder: &Path, missing: Option<u64>) -> Self {
        let drive = folder.components().next().and_then(|first| match first {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
                    Some(format!("{}:", char::from(letter.to_ascii_uppercase())))
                }
                _ => None,
            },
            _ => None,
        });
        Self { drive, missing }
    }
}

/// `detail` is for developers and goes to the log: never put paths, file names, tag
/// values, people, accounts or places in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type, thiserror::Error)]
#[serde(rename_all = "camelCase")]
#[error("{code:?}: {detail}")]
pub struct AppError {
    pub code: ErrorCode,
    pub detail: String,
    /// The input field at fault, for `InvalidInput`.
    pub field: Option<String>,
    /// For `DiskFull`, when it is known.
    pub shortage: Option<DiskShortage>,
}

impl AppError {
    pub fn new(code: ErrorCode, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
            field: None,
            shortage: None,
        }
    }

    /// For errors while using a file.
    pub fn io(error: &io::Error) -> Self {
        const SHARING_VIOLATION: i32 = 32;
        const LOCK_VIOLATION: i32 = 33;
        let code = match (error.raw_os_error(), error.kind()) {
            (Some(SHARING_VIOLATION | LOCK_VIOLATION), _) => ErrorCode::FileInUse,
            (_, io::ErrorKind::NotFound) => ErrorCode::FileMissing,
            (_, io::ErrorKind::PermissionDenied) => ErrorCode::FileReadOnly,
            (_, io::ErrorKind::StorageFull) => ErrorCode::DiskFull,
            _ => ErrorCode::Internal,
        };
        // The number only: messages of the system can contain the path.
        Self::new(code, format!("os error {:?}", error.raw_os_error()))
    }

    pub fn disk_full(shortage: DiskShortage, detail: impl Into<String>) -> Self {
        Self {
            shortage: Some(shortage),
            ..Self::new(ErrorCode::DiskFull, detail)
        }
    }

    pub fn not_implemented(what: &'static str) -> Self {
        Self::new(ErrorCode::NotImplemented, what)
    }

    pub fn invalid(field: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            field: Some(field.into()),
            ..Self::new(ErrorCode::InvalidInput, detail)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{DiskShortage, ErrorCode};

    #[test]
    fn only_the_drive_of_a_folder_is_told() {
        let drive = |path: &str| DiskShortage::at(Path::new(path), None).drive;
        assert_eq!(drive("c:\\photos"), Some("C:".to_owned()));
        assert_eq!(drive("\\\\?\\D:\\photos"), Some("D:".to_owned()));
        assert_eq!(drive("\\\\server\\photos"), None);
    }

    #[test]
    fn stored_names_come_back() {
        assert_eq!(ErrorCode::GpuOutOfMemory.name(), "gpuOutOfMemory");
        assert_eq!(
            ErrorCode::from_name("gpuOutOfMemory"),
            Some(ErrorCode::GpuOutOfMemory)
        );
        assert_eq!(ErrorCode::from_name("something else"), None);
    }
}
