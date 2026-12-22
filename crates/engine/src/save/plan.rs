//! What a save would change. Reads the files where the database may be behind.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{FileId, PhotoId},
    photo::PhotoFormat,
    ports::{FileStat, FileSystem},
    save::{SaveInput, SaveOptions, WritableFields, plan},
};
use potoa_store::{
    library::Stamp,
    save::{self as rows, After, LeftOut, SavableFile, Written},
    search,
};

use super::{BlockedFile, SaveTarget};
use crate::Context;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Plan {
    pub files: Vec<PlannedFile>,
    pub blocked: Vec<BlockedFile>,
    pub left_out: LeftOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PlannedFile {
    pub file: FileId,
    pub photo: PhotoId,
    pub path: String,
    pub after: After,
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

pub(super) fn make(context: &Context, target: &SaveTarget, options: SaveOptions) -> AppResult<Plan> {
    let (files, words, left_out) = context.store.read(|db| {
        let photos = match target {
            SaveTarget::AllChanges => rows::all_photos(db)?,
            SaveTarget::Photos { photos } => photos.clone(),
            SaveTarget::Search { query } => search::find(db, query)?
                .into_iter()
                .filter(|hit| hit.is_shown(query))
                .map(|hit| hit.photo)
                .collect(),
        };
        Ok((
            rows::files(db, &photos)?,
            rows::wanted_words(db, &photos, options)?,
            rows::count_left_out(db, &photos)?,
        ))
    })?;
    let mut result = Plan {
        files: Vec::new(),
        blocked: Vec::new(),
        left_out,
    };
    let nothing = BTreeSet::new();
    for file in files {
        let wanted = words.get(&file.photo).unwrap_or(&nothing);
        if wanted.is_empty() && file.written == Written::default() {
            continue;
        }
        let path = target_path(&*context.ports.files, &file);
        match plan_file(context, &file, &path, wanted, options) {
            Ok(planned) => result.files.extend(planned),
            Err(error) if error.code == ErrorCode::ModelMissing => return Err(error),
            Err(error) => result.blocked.push(BlockedFile {
                file: Some(file.id),
                path: file.path,
                code: error.code,
            }),
        }
    }
    Ok(result)
}

/// `None` when the file already says it all. An error when it does not and cannot be
/// written.
fn plan_file(
    context: &Context,
    file: &SavableFile,
    path: &Path,
    wanted: &BTreeSet<String>,
    options: SaveOptions,
) -> AppResult<Option<PlannedFile>> {
    let current = current_fields(context, file, path);
    let known = current.as_ref().unwrap_or(&file.fields);
    let Some(plan) = plan(&SaveInput {
        format: file.format,
        current: known,
        written_by_app: &file.written.words,
        hashtags_by_app: &file.written.hashtags,
        wanted,
        google_description: options.google_description,
    }) else {
        return Ok(None);
    };
    current?;
    Ok(Some(PlannedFile {
        file: file.id,
        photo: file.photo,
        path: path
            .to_str()
            .ok_or_else(|| AppError::new(ErrorCode::FormatUnsupported, "file name is not Unicode"))?
            .to_owned(),
        after: After {
            wanted: wanted.clone(),
            fields: plan.target,
            written: plan.owned_after,
            hashtags: plan.hashtags_after,
            caption_too_long: plan.caption_too_long,
        },
        added: plan.added,
        removed: plan.removed,
    }))
}

fn current_fields(context: &Context, file: &SavableFile, path: &Path) -> AppResult<WritableFields> {
    if let Some(code) = file.problem {
        return Err(AppError::new(code, "at the last check"));
    }
    let files = &*context.ports.files;
    let is_raw = file.format == PhotoFormat::Raw;
    if is_raw {
        files.stat(Path::new(&file.path))?;
    }
    let found = match files.stat(path) {
        Err(error) if is_raw && error.code == ErrorCode::FileMissing => return Ok(WritableFields::default()),
        found => writable(found?)?,
    };
    if !is_raw && stamp(&found) == file.stamp {
        return Ok(file.fields.clone());
    }
    context.ports.metadata.read_fields(path)
}

/// Refuses files the app must not touch.
pub(super) fn writable(found: FileStat) -> AppResult<FileStat> {
    match found {
        _ if found.cloud_only => Err(AppError::new(ErrorCode::FileCloudOnly, "not on this PC")),
        _ if found.read_only => Err(AppError::new(ErrorCode::FileReadOnly, "attribute")),
        _ => Ok(found),
    }
}

const RAW_EXTENSIONS: [&str; 8] = ["cr2", "cr3", "nef", "arw", "dng", "raf", "rw2", "orf"];

/// The photo itself, or the `.xmp` next to a RAW (PRD 4.7).
fn target_path(files: &dyn FileSystem, file: &SavableFile) -> PathBuf {
    let path = PathBuf::from(&file.path);
    if file.format != PhotoFormat::Raw {
        return path;
    }
    let mut long = path.clone().into_os_string();
    long.push(".xmp");
    let long = PathBuf::from(long);
    let exists = |path: &Path| files.stat(path).is_ok();
    let shares_name = || {
        let own = path.extension().unwrap_or_default();
        let mut others = RAW_EXTENSIONS
            .iter()
            .filter(|other| !own.eq_ignore_ascii_case(other));
        others.any(|other| exists(&path.with_extension(other)))
    };
    if exists(&long) || shares_name() {
        long
    } else {
        path.with_extension("xmp")
    }
}

pub(super) fn stamp(found: &FileStat) -> Stamp {
    let since = found.modified.duration_since(SystemTime::UNIX_EPOCH);
    Stamp {
        size: found.size,
        modified_ns: match since {
            Ok(after) => after.as_nanos() as i64,
            Err(before) => -(before.duration().as_nanos() as i64),
        },
    }
}

pub(super) fn from_ns(ns: i64) -> SystemTime {
    let distance = Duration::from_nanos(ns.unsigned_abs());
    if ns < 0 {
        SystemTime::UNIX_EPOCH - distance
    } else {
        SystemTime::UNIX_EPOCH + distance
    }
}
