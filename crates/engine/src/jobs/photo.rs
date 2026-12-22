//! What all jobs that look at photos share.

use std::path::Path;

use potoa_core::{AppError, AppResult, ErrorCode, ids::PhotoId, ports::RgbImage};
use potoa_store::analysis::{self as rows, QueuedPhoto};

use super::Position;
use crate::Context;

/// Why a photo cannot be looked at.
pub(super) enum Unreadable {
    /// It is gone, in use or only in the cloud. It may be back at the next run.
    NotNow,
    /// The content is damaged or of an unknown kind.
    Broken(ErrorCode),
    /// Not a problem of this photo.
    Other(AppError),
}

pub(super) fn decode(context: &Context, photo: PhotoId, long_side: u32) -> Result<RgbImage, Unreadable> {
    use ErrorCode::*;
    read(context, photo, long_side).map_err(|error| match error.code {
        FileCorrupt | FormatUnsupported => Unreadable::Broken(error.code),
        FileMissing | FileInUse | FileReadOnly | FileCloudOnly | FileChanged | FolderDisconnected => {
            tracing::warn!(photo = photo.0, code = ?error.code, "photo skipped for now");
            Unreadable::NotNow
        }
        _ => Unreadable::Other(error),
    })
}

fn read(context: &Context, photo: PhotoId, long_side: u32) -> AppResult<RgbImage> {
    let source = context.store.read(|db| rows::source(db, photo))?;
    let source = source.ok_or_else(|| AppError::new(ErrorCode::FileMissing, "no readable file"))?;
    let path = Path::new(&source.path);
    // Opening a file that is only in the cloud would download it.
    if context.ports.files.stat(path)?.cloud_only {
        return Err(AppError::new(ErrorCode::FileCloudOnly, "photo"));
    }
    let decoder = &context.ports.decoder;
    decoder.decode(path, source.format, source.orientation, long_side)
}

pub(super) fn position(photo: &QueuedPhoto) -> Position {
    match photo.year {
        Some(year) => Position::Month {
            year,
            month: photo.month,
        },
        None => Position::Undated,
    }
}
