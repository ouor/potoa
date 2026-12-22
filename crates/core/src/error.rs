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
    /// The question and the photo do not fit into the model together.
    QuestionTooLong,
    DownloadFailed,
    ChecksumMismatch,
    DiskFull,
    FileMissing,
    FileInUse,
    FileReadOnly,
    FileCloudOnly,
    FileCorrupt,
    FileChanged,
    /// A program gave up on it. The disk may be slow or far away.
    FileTimeout,
    FormatUnsupported,
    /// A save that never ended left the original beside the photo, under another name.
    OriginalLeft,
    /// What the app stored about a file or a save is damaged or from another version.
    RecordUnreadable,
    /// The drive or the network is away. Also where nobody looked closer.
    FolderDisconnected,
    /// The drive is there and the folder is not.
    FolderMissing,
    /// The app may not write into the folder.
    FolderReadOnly,
    /// Copies must not land in a folder whose photos the app shows.
    FolderInLibrary,
    DatabaseDamaged,
    /// A newer version of the app made it.
    DatabaseTooNew,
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

    /// What this means when it happened while reading the file of a photo. An error nobody
    /// thought of is a matter of that photo alone: it must not end the work on the others.
    pub fn while_reading(self) -> ReadProblem {
        match self {
            Self::FileCorrupt | Self::FormatUnsupported => ReadProblem::Broken,
            Self::DiskFull | Self::DatabaseDamaged | Self::DatabaseTooNew | Self::Cancelled => {
                ReadProblem::Stop
            }
            _ => ReadProblem::NotNow,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadProblem {
    /// The content is at fault. Reading it again makes sense only after it changed.
    Broken,
    /// It is gone, in use, out of reach or unknown. The next run tries again.
    NotNow,
    /// Nothing to do with the photo: the others would fail too.
    Stop,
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
        /// Not ready, gone from the network, unexpected network error, network name gone,
        /// time is up, cloud files not running, another disk inside, I/O device error,
        /// device unplugged.
        const OUT_OF_REACH: [i32; 9] = [21, 55, 59, 64, 121, 362, 1006, 1117, 1167];
        /// Bad checksum, damaged file.
        const DAMAGED: [i32; 2] = [23, 1392];
        let code = match (error.raw_os_error(), error.kind()) {
            (Some(SHARING_VIOLATION | LOCK_VIOLATION), _) => ErrorCode::FileInUse,
            (Some(number), _) if OUT_OF_REACH.contains(&number) => ErrorCode::FolderDisconnected,
            (Some(number), _) if DAMAGED.contains(&number) => ErrorCode::FileCorrupt,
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
    use std::{io, path::Path};

    use super::{AppError, DiskShortage, ErrorCode, ReadProblem};

    #[test]
    fn a_photo_that_cannot_be_read_is_its_own_problem() {
        let problem = |number| {
            let error = AppError::io(&io::Error::from_raw_os_error(number));
            error.code.while_reading()
        };
        // Also a number that means nothing to us.
        for number in [
            2, 3, 5, 21, 32, 53, 55, 59, 64, 67, 121, 362, 1006, 1117, 1167, 9999,
        ] {
            assert_eq!(problem(number), ReadProblem::NotNow, "{number}");
        }
        for number in [23, 1392] {
            assert_eq!(problem(number), ReadProblem::Broken, "{number}");
        }
        assert_eq!(problem(112), ReadProblem::Stop);
    }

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
