//! What all jobs that look at photos share.

use std::{collections::HashSet, path::Path};

use potoa_core::{
    AppError, AppResult, ErrorCode, ReadProblem,
    ids::PhotoId,
    ports::{CutOff, RgbImage},
};
use potoa_store::{
    analysis::{self as rows, PhotoSource, QueuedPhoto},
    library::Stamp,
};

use super::Position;
use crate::{Context, pictures::keep_tile};

pub(super) enum Look<T = RgbImage> {
    Photo(T),
    /// It cannot be read now. It may be back at the next run.
    NotNow(ErrorCode),
    /// The content is damaged or of an unknown kind.
    Broken(ErrorCode),
}

/// An error here is not a matter of this photo.
pub(super) fn look(context: &Context, photo: PhotoId, long_side: u32) -> AppResult<Look> {
    let Some(source) = context.store.read(|db| rows::source(db, photo))? else {
        return Ok(Look::NotNow(ErrorCode::FileMissing));
    };
    let error = match read(context, &source, long_side) {
        Ok(image) => {
            keep_tile(context, photo, source.orientation, &image);
            return Ok(Look::Photo(image));
        }
        Err(error) => error,
    };
    match error.code.while_reading() {
        ReadProblem::Broken => Ok(Look::Broken(error.code)),
        ReadProblem::Stop => Err(error),
        ReadProblem::NotNow => {
            tracing::warn!(photo = photo.0, %error, "photo skipped for now");
            // An unplugged drive looks like a missing file.
            let gone = error.code == ErrorCode::FileMissing && !Path::new(&source.folder).is_dir();
            Ok(Look::NotNow(if gone {
                ErrorCode::FolderDisconnected
            } else {
                error.code
            }))
        }
    }
}

fn read(context: &Context, source: &PhotoSource, long_side: u32) -> AppResult<RgbImage> {
    let path = Path::new(&source.path);
    let found = context.ports.files.stat(path)?;
    // Opening a file that is only in the cloud would download it.
    if found.cloud_only {
        return Err(AppError::new(ErrorCode::FileCloudOnly, "photo"));
    }
    // It may show something else by now, which the next import finds out.
    if Stamp::of(&found) != source.stamp {
        return Err(AppError::new(ErrorCode::FileChanged, "since the import"));
    }
    let decoder = &context.ports.decoder;
    decoder.decode(path, source.format, source.orientation, long_side, CutOff::Refuse)
}

/// Failures of the model since it last worked. They are stored as the photos' own problem
/// only once the model has worked again, so a broken model does not mark good photos.
pub(super) struct Suspects<T> {
    failures: Vec<T>,
    last: Option<ErrorCode>,
    model_works: bool,
}

impl<T> Suspects<T> {
    pub fn new() -> Self {
        Self {
            failures: Vec::new(),
            last: None,
            model_works: false,
        }
    }

    pub fn add(&mut self, failure: T, code: ErrorCode) -> AppResult<()> {
        const IN_A_ROW: usize = 5;
        self.failures.push(failure);
        self.last = Some(code);
        if self.failures.len() >= IN_A_ROW {
            return Err(AppError::new(code, "too many failures in a row"));
        }
        Ok(())
    }

    /// The model works, so these really are the photos' own.
    pub fn acquit_model(&mut self) -> Vec<T> {
        self.model_works = true;
        std::mem::take(&mut self.failures)
    }

    /// When no photo is left. Without a single success the model may be broken: that is an
    /// error, unless the user has seen it already.
    pub fn at_the_end(&mut self, insisted: bool) -> AppResult<Vec<T>> {
        match self.last {
            Some(code) if !self.model_works && !insisted && !self.failures.is_empty() => {
                Err(AppError::new(code, "the model did not work once"))
            }
            _ => Ok(std::mem::take(&mut self.failures)),
        }
    }

    pub fn forget(&mut self) {
        self.failures.clear();
    }
}

/// Photos of this run that could not be read. The next run tries them again.
pub(super) struct Skipped {
    photos: HashSet<PhotoId>,
    /// Some files are other ones than those that were imported.
    changed: bool,
    out_of_reach: usize,
    /// The user went on after such a stop, so the photos within reach get their turn.
    insisted: bool,
}

impl Skipped {
    pub fn new(insisted: bool) -> Self {
        Self {
            photos: HashSet::new(),
            changed: false,
            out_of_reach: 0,
            insisted,
        }
    }

    pub fn contains(&self, photo: PhotoId) -> bool {
        self.photos.contains(&photo)
    }

    /// Stops the job when a whole drive seems to be gone.
    pub fn add(&mut self, photo: PhotoId, code: ErrorCode) -> AppResult<()> {
        use ErrorCode::*;
        const IN_A_ROW: usize = 5;
        self.photos.insert(photo);
        self.changed |= code == FileChanged;
        // These say something about one file, however many there are.
        if matches!(
            code,
            FileMissing | FileInUse | FileReadOnly | FileCloudOnly | FileChanged
        ) {
            return Ok(());
        }
        self.out_of_reach += 1;
        if self.out_of_reach >= IN_A_ROW && !self.insisted {
            return Err(AppError::new(FolderDisconnected, "many photos in a row"));
        }
        Ok(())
    }

    pub fn count(&self) -> u32 {
        self.photos.len() as u32
    }

    pub fn has_changed_files(&self) -> bool {
        self.changed
    }

    /// A file could be read, even if its content is damaged.
    pub fn in_reach(&mut self) {
        self.out_of_reach = 0;
    }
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
