//! Changing files one by one, and putting them right after a crash.
//!
//! The database always knows more than the disk: a file is marked as being replaced, with
//! the hashes of its old and its new content, before it is. So whatever is found after a
//! crash is one of the two, and [`settle`] can tell which.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, AppResult, DiskShortage, ErrorCode,
    ids::{FileId, SaveRunId},
    photo::PhotoFormat,
    save::{SaveInput, SaveOptions, WritableFields, plan, work_name},
};
use potoa_store::save::{self as rows, After, Before, Item, RunStatus, Step};
use serde::{Deserialize, Serialize};

use super::plan::{from_ns, stamp, writable};
use crate::{
    Context, Event,
    jobs::{self, JobKind, Progress, Work},
};

/// The scope of both jobs, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Scope {
    pub run: SaveRunId,
}

pub(crate) struct FileWork {
    context: Arc<Context>,
    run: SaveRunId,
    restoring: bool,
    options: SaveOptions,
    /// Files are done in the order of their ids.
    last: FileId,
    left: u32,
    done: u32,
    started: Instant,
}

impl FileWork {
    pub(crate) fn open(context: &Arc<Context>, kind: JobKind, scope: Scope) -> AppResult<Self> {
        let run = scope.run;
        let restoring = kind == JobKind::Restore;
        let (options, left) = context.store.read(|db| {
            let options = rows::options(db, run)?;
            Ok((options, rows::count(db, run, from(restoring))?))
        })?;
        Ok(Self {
            context: context.clone(),
            run,
            restoring,
            options,
            last: FileId(0),
            left,
            done: 0,
            started: Instant::now(),
        })
    }

    fn set_status(&self, status: RunStatus) -> AppResult<()> {
        let run = self.run;
        Ok(self.context.store.write(|db| rows::set_status(db, run, status))?)
    }
}

/// The step of the files that are still to do.
fn from(restoring: bool) -> Step {
    if restoring { Step::Saved } else { Step::Planned }
}

impl Work for FileWork {
    fn prepare(&mut self) -> AppResult<()> {
        settle_all(&self.context)?;
        let (run, step) = (self.run, from(self.restoring));
        self.left = self.context.store.read(|db| rows::count(db, run, step))?;
        self.started = Instant::now();
        self.set_status(if self.restoring {
            RunStatus::Restoring
        } else {
            RunStatus::Running
        })
    }

    fn step(&mut self) -> AppResult<jobs::Step> {
        let (run, step, last) = (self.run, from(self.restoring), self.last);
        let next = self.context.store.read(|db| rows::next(db, run, step, last))?;
        let Some(mut item) = next else {
            self.set_status(if self.restoring {
                RunStatus::Restored
            } else {
                RunStatus::Done
            })?;
            self.context.events.emit(Event::LibraryChanged);
            return Ok(jobs::Step::Finished);
        };
        if self.restoring {
            restore(&self.context, &mut item)?;
        } else {
            save(&self.context, &mut item, self.options)?;
        }
        self.last = item.file;
        self.left = self.left.saturating_sub(1);
        self.done += 1;
        Ok(jobs::Step::More)
    }

    fn progress(&self) -> Progress {
        // The first files say little about the speed.
        let seconds_left = (self.done >= 10).then(|| {
            let each = self.started.elapsed().as_secs_f64() / f64::from(self.done);
            (each * f64::from(self.left)).ceil() as u32
        });
        Progress {
            left: Some(self.left),
            seconds_left,
            position: None,
        }
    }
}

// Saving --------------------------------------------------------------------

/// Problems of this file are stored with it. An error here is one that would stop every
/// other file too.
fn save(context: &Context, item: &mut Item, options: SaveOptions) -> AppResult<()> {
    let Err(error) = write_words(context, item, options) else {
        return Ok(());
    };
    warn(item, &error);
    if let Err(unclear) = settle(context, item) {
        // The next start or the next run looks again.
        item.code = Some(unclear.code);
        return put(context, item);
    }
    if item.step != Step::Planned {
        return Ok(());
    }
    if stops_everything(error.code) {
        return Err(error);
    }
    item.step = match error.code {
        ErrorCode::FileMissing
        | ErrorCode::FileReadOnly
        | ErrorCode::FileCloudOnly
        | ErrorCode::FolderDisconnected
        | ErrorCode::FormatUnsupported => Step::Skipped,
        _ => Step::Failed,
    };
    item.code = Some(error.code);
    put(context, item)
}

fn write_words(context: &Context, item: &mut Item, options: SaveOptions) -> AppResult<()> {
    let path = PathBuf::from(&item.path);
    let written = context.store.read(|db| rows::written(db, item.file))?;
    let (before, fields) = look(context, item, &path)?;
    // Planned again, because other programs may have changed the file since the preview.
    // The words stay those the user saw.
    let plan = plan(&SaveInput {
        format: item.format,
        current: &fields,
        written_by_app: &written,
        wanted: &item.after.wanted,
        google_description: options.google_description,
    });
    let Some(plan) = plan else {
        item.step = Step::Skipped;
        let still = written.intersection(&item.after.wanted).cloned().collect();
        return Ok(context.store.write(|db| {
            rows::put_written(db, item.file, &still)?;
            rows::put(db, item)
        })?);
    };
    item.before = Before {
        written,
        fields,
        ..before
    };
    item.after = After {
        wanted: std::mem::take(&mut item.after.wanted),
        fields: plan.target,
        written: plan.owned_after,
        caption_too_long: plan.caption_too_long,
    };
    item.saved_hash = None;
    item.step = Step::Replacing;
    put(context, item)?;

    let temp = temp_path(item);
    if item.is_new_file() {
        let metadata = &context.ports.metadata;
        metadata.create_sidecar(&temp, &item.after.fields)?;
        if metadata.read_fields(&temp)? != item.after.fields {
            return Err(AppError::new(
                ErrorCode::FormatUnsupported,
                "the sidecar is wrong",
            ));
        }
    } else {
        make_copy(context, item, &path, &temp, &item.after.fields)?;
    }
    item.saved_hash = Some(finished_hash(context, &temp)?);
    put(context, item)?;
    let old = item.before.hash.clone();
    replace(context, item, &path, &temp, old.as_deref())?;
    complete(context, item)
}

/// The file as it is, before anything is done to it.
fn look(context: &Context, item: &Item, path: &Path) -> AppResult<(Before, WritableFields)> {
    let files = &context.ports.files;
    if !has_folder(path) {
        return Err(AppError::new(ErrorCode::FolderDisconnected, "no folder"));
    }
    let found = match files.stat(path) {
        Err(error) if item.format == PhotoFormat::Raw && error.code == ErrorCode::FileMissing => {
            return Ok(Default::default());
        }
        found => writable(found?)?,
    };
    let before = Before {
        hash: Some(files.sha256(path)?),
        modified_ns: stamp(&found).modified_ns,
        ..Default::default()
    };
    Ok((before, context.ports.metadata.read_fields(path)?))
}

// Restoring -----------------------------------------------------------------

/// A file that cannot be reached now stays as it is and can be taken back later.
fn restore(context: &Context, item: &mut Item) -> AppResult<()> {
    let Err(error) = take_back(context, item) else {
        return Ok(());
    };
    warn(item, &error);
    if let Err(unclear) = settle(context, item) {
        item.code = Some(unclear.code);
        return put(context, item);
    }
    if item.step != Step::Saved {
        return Ok(());
    }
    match error.code {
        code if stops_everything(code) => Err(error),
        code @ (ErrorCode::FileChanged | ErrorCode::FormatUnsupported | ErrorCode::FileCorrupt) => {
            item.step = Step::RestoreSkipped;
            item.code = Some(code);
            put(context, item)
        }
        _ => Ok(()),
    }
}

fn take_back(context: &Context, item: &mut Item) -> AppResult<()> {
    let path = PathBuf::from(&item.path);
    let files = &context.ports.files;
    if context.store.read(|db| rows::is_saved_later(db, item))? {
        return Err(AppError::new(ErrorCode::Stale, "a later save comes first"));
    }
    writable(files.stat(&path)?)?;
    let saved = item.saved_hash.clone();
    if Some(files.sha256(&path)?) != saved {
        return Err(AppError::new(ErrorCode::FileChanged, "by another program"));
    }
    item.restored_hash = None;
    item.step = Step::Restoring;
    put(context, item)?;
    if item.is_new_file() {
        remove(&path)?;
        return complete(context, item);
    }
    let temp = temp_path(item);
    make_copy(context, item, &path, &temp, &item.before.fields)?;
    item.restored_hash = Some(finished_hash(context, &temp)?);
    put(context, item)?;
    replace(context, item, &path, &temp, saved.as_deref())?;
    complete(context, item)
}

// Both ----------------------------------------------------------------------

/// A verified copy of `path` with other fields and the same dates.
fn make_copy(
    context: &Context,
    item: &Item,
    path: &Path,
    temp: &Path,
    fields: &WritableFields,
) -> AppResult<()> {
    check_space(context, path)?;
    let metadata = &context.ports.metadata;
    // `Internal`: ExifTool itself died.
    patiently(&[ErrorCode::FileInUse, ErrorCode::Internal], || {
        remove_leftovers(temp)?;
        metadata.write_copy(path, temp, fields)
    })?;
    metadata.verify_copy(path, temp, fields)?;
    let set_time = || {
        let file = fs::OpenOptions::new().write(true).open(temp)?;
        file.set_modified(from_ns(item.before.modified_ns))
    };
    patiently(HELD, || set_time().map_err(|e| AppError::io(&e)))
}

/// ExifTool does not tell a full drive from a damaged photo.
fn check_space(context: &Context, path: &Path) -> AppResult<()> {
    const SPARE: u64 = 1 << 20;
    let files = &context.ports.files;
    let folder = path.parent().unwrap_or(path);
    let (needed, free) = (files.stat(path)?.size + SPARE, files.free_space(folder)?);
    if needed > free {
        let shortage = DiskShortage::at(folder, Some(needed - free));
        return Err(AppError::disk_full(shortage, "for the copy of a photo"));
    }
    Ok(())
}

fn finished_hash(context: &Context, temp: &Path) -> AppResult<String> {
    patiently(HELD, || context.ports.files.flush(temp))?;
    context.ports.files.sha256(temp)
}

/// What Windows says about a file that another program has open.
const HELD: &[ErrorCode] = &[ErrorCode::FileInUse, ErrorCode::FileReadOnly];

/// Virus scanners and search indexes look at every new file and hold it for a moment.
/// That is no reason to give up on a photo.
fn patiently<T>(codes: &[ErrorCode], mut attempt: impl FnMut() -> AppResult<T>) -> AppResult<T> {
    for pause in [50, 100, 200, 400, 800] {
        match attempt() {
            Err(error) if codes.contains(&error.code) => thread::sleep(Duration::from_millis(pause)),
            result => return result,
        }
    }
    attempt()
}

/// Puts the finished file in place, unless `path` changed meanwhile.
fn replace(context: &Context, item: &Item, path: &Path, temp: &Path, old: Option<&str>) -> AppResult<()> {
    let files = &context.ports.files;
    if hash_if_there(context, path)?.as_deref() != old {
        return Err(AppError::new(ErrorCode::FileChanged, "during the save"));
    }
    patiently(HELD, || match old {
        Some(_) => files.replace(path, temp, &backup_path(item)),
        None => files.move_new(temp, path),
    })
}

/// Records that the file has its new content.
fn complete(context: &Context, item: &mut Item) -> AppResult<()> {
    let stamp = match context.ports.files.stat(Path::new(&item.path)) {
        Err(error) if error.code == ErrorCode::FileMissing => None,
        found => Some(stamp(&found?)),
    };
    item.code = None;
    let is_restored = item.step == Step::Restoring;
    item.step = if is_restored { Step::Restored } else { Step::Saved };
    let item = &*item;
    Ok(context.store.write(|db| {
        if is_restored {
            rows::hand_down_hash(db, item)?;
            rows::put_content(db, item, &item.before.fields, &item.before.written, stamp)?;
        } else {
            rows::put_content(db, item, &item.after.fields, &item.after.written, stamp)?;
        }
        rows::put(db, item)
    })?)
}

// After a crash or an error ---------------------------------------------------

/// Before anything else reads the folders: a photo may exist only under its backup name.
pub(crate) fn recover(context: &Context) -> AppResult<()> {
    context.store.write(rows::interrupt_all)?;
    settle_all(context)
}

fn settle_all(context: &Context) -> AppResult<()> {
    for mut item in context.store.read(rows::unfinished)? {
        // Unreachable files stay marked and are looked at again the next time.
        if let Err(error) = settle(context, &mut item) {
            warn(&item, &error);
        }
    }
    Ok(())
}

/// Makes a half replaced file whole, either old or new, and removes what is left over.
/// Anything the app did not write itself is left alone.
fn settle(context: &Context, item: &mut Item) -> AppResult<()> {
    let (old, new, back) = match item.step {
        Step::Replacing => (item.before.hash.as_ref(), item.saved_hash.as_ref(), Step::Planned),
        Step::Restoring => (item.saved_hash.as_ref(), item.restored_hash.as_ref(), Step::Saved),
        _ => return Ok(()),
    };
    // Only taking back a new sidecar ends without a file.
    let ends_without = item.step == Step::Restoring && item.is_new_file();
    let path = Path::new(&item.path);
    if !has_folder(path) {
        return Err(AppError::new(ErrorCode::FolderDisconnected, "no folder"));
    }
    let backup = backup_path(item);
    if !path.exists() && backup.exists() {
        context.ports.files.move_new(&backup, path)?;
    }
    let now = hash_if_there(context, path)?;
    let is_new = now.as_ref() == new && (new.is_some() || ends_without);
    let is_old = now.as_ref() == old;
    remove_leftovers(&temp_path(item))?;
    if is_new {
        remove(&backup)?;
        return complete(context, item);
    }
    if is_old {
        remove(&backup)?;
        item.step = back;
        item.code = None;
    } else {
        // Someone else changed it. A backup, if any, stays: it is the user's photo.
        item.step = if back == Step::Planned {
            Step::Failed
        } else {
            Step::RestoreSkipped
        };
        item.code = Some(ErrorCode::FileChanged);
    }
    put(context, item)
}

fn put(context: &Context, item: &Item) -> AppResult<()> {
    Ok(context.store.write(|db| rows::put(db, item))?)
}

fn hash_if_there(context: &Context, path: &Path) -> AppResult<Option<String>> {
    match context.ports.files.sha256(path) {
        Err(error) if error.code == ErrorCode::FileMissing => Ok(None),
        hash => hash.map(Some),
    }
}

fn has_folder(path: &Path) -> bool {
    path.parent().is_some_and(Path::is_dir)
}

/// In the same folder, because only then can Windows swap the files.
fn temp_path(item: &Item) -> PathBuf {
    // By content, because ExifTool refuses a wrong extension.
    let ending = match item.format {
        PhotoFormat::Jpeg => "tmp.jpg",
        PhotoFormat::Heic => "tmp.heic",
        PhotoFormat::Png => "tmp.png",
        PhotoFormat::Webp => "tmp.webp",
        PhotoFormat::Raw => "tmp.xmp",
    };
    Path::new(&item.path).with_file_name(work_name(item.run, item.file, ending))
}

fn backup_path(item: &Item) -> PathBuf {
    Path::new(&item.path).with_file_name(work_name(item.run, item.file, "bak"))
}

/// ExifTool has a temporary file of its own while it writes.
fn remove_leftovers(temp: &Path) -> AppResult<()> {
    let mut inner = temp.as_os_str().to_owned();
    inner.push("_exiftool_tmp");
    remove(Path::new(&inner))?;
    remove(temp)
}

fn remove(path: &Path) -> AppResult<()> {
    patiently(HELD, || match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(AppError::io(&error)),
        _ => Ok(()),
    })
}

/// Not about one file: going on would only fail thousands of times.
fn stops_everything(code: ErrorCode) -> bool {
    matches!(
        code,
        ErrorCode::DiskFull | ErrorCode::ModelMissing | ErrorCode::DatabaseDamaged
    )
}

fn warn(item: &Item, error: &AppError) {
    let (run, file) = (item.run.0, item.file.0);
    tracing::warn!(run, file, step = ?item.step, code = ?error.code, detail = error.detail, "file not written");
}
