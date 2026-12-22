//! Changing files a few at a time, and putting them right after a crash. The files do not
//! share anything: each goes through all steps in order on its own thread.
//!
//! The database always knows more than the disk: a file is marked as being replaced, with
//! the hashes of its old and its new content, before it is. So whatever is found after a
//! crash is one of the two, and [`settle`] can tell which.

use std::{
    fs, io,
    panic::resume_unwind,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, AppResult, DiskShortage, ErrorCode,
    ids::{FileId, SaveRunId},
    photo::PhotoFormat,
    save::{JpegBlocks, SaveInput, SaveOptions, WritableFields, backup_name, plan, work_name},
};
use potoa_store::{
    backup,
    library::Stamp,
    save::{self as rows, After, Before, Found, Item, RunStatus, Step, Unreadable, Written},
};
use serde::{Deserialize, Serialize};

use super::plan::{from_ns, writable};
use crate::{
    Context, Event,
    jobs::{self, JobKind, Progress, Work, time_left},
};

/// The scope of both jobs, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Scope {
    pub run: SaveRunId,
}

/// Most of the time goes into ExifTool, one process for each. More than three files at a
/// time would take the PC away from its user.
const AT_ONCE: usize = 3;
/// Enough to keep all threads busy, and few enough to pause soon.
const PER_STEP: usize = 12;

pub(crate) struct FileWork {
    context: Arc<Context>,
    run: SaveRunId,
    restoring: bool,
    options: SaveOptions,
    /// Files are done in the order of their ids.
    last: FileId,
    left: u32,
    done: u32,
    pub per_step: usize,
    started: Instant,
}

impl FileWork {
    pub(crate) fn open(context: &Arc<Context>, kind: JobKind, scope: Scope) -> AppResult<Self> {
        let run = scope.run;
        let restoring = kind == JobKind::Restore;
        let (options, left) = context.store.read(|db| {
            // Taking back does not need them.
            let options = if restoring {
                SaveOptions::default()
            } else {
                rows::options(db, run)?
            };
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
            per_step: PER_STEP,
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

    fn step(&mut self, _wanted: &dyn Fn() -> bool) -> AppResult<jobs::Step> {
        let (run, step, last) = (self.run, from(self.restoring), self.last);
        let items = self
            .context
            .store
            .read(|db| rows::next(db, run, step, last, self.per_step))?;
        let Some(new_last) = items.last().map(|item| match item {
            Ok(item) => item.file,
            Err(unreadable) => unreadable.file,
        }) else {
            self.set_status(if self.restoring {
                RunStatus::Restored
            } else {
                RunStatus::Done
            })?;
            self.context.events.emit(Event::LibraryChanged);
            if let Err(error) = backup::make_now(&self.context.store) {
                tracing::warn!(%error, "no backup after a save");
            }
            return Ok(jobs::Step::Finished);
        };
        let (context, options, restoring) = (&*self.context, self.options, self.restoring);
        let change = |item: Found| match item {
            Ok(mut item) if restoring => restore(context, &mut item),
            Ok(mut item) => save(context, &mut item, options),
            Err(unreadable) => give_up(context, &unreadable),
        };
        let count = items.len() as u32;
        let waiting = Mutex::new(items);
        let next = || waiting.lock().unwrap_or_else(PoisonError::into_inner).pop();
        let work = || {
            while let Some(item) = next() {
                change(item).inspect_err(|_| while next().is_some() {})?;
            }
            Ok(())
        };
        thread::scope(|scope| {
            let threads = [(); AT_ONCE].map(|()| scope.spawn(work));
            let ends = threads.map(|thread| thread.join().unwrap_or_else(|panic| resume_unwind(panic)));
            ends.into_iter().collect::<AppResult<()>>()
        })?;
        self.last = new_last;
        self.left = self.left.saturating_sub(count);
        self.done += count;
        Ok(jobs::Step::More)
    }

    fn progress(&self) -> Progress {
        Progress {
            left: Some(self.left),
            seconds_left: time_left(self.started, self.done, self.left),
            ..Progress::default()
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
        | ErrorCode::FolderMissing
        | ErrorCode::FormatUnsupported => Step::Skipped,
        _ => Step::Failed,
    };
    item.code = Some(error.code);
    put(context, item)
}

fn write_words(context: &Context, item: &mut Item, options: SaveOptions) -> AppResult<()> {
    let path = PathBuf::from(&item.path);
    let written = context.store.read(|db| rows::written(db, item.file))?;
    let before = look(context, item, &path)?;
    // Planned again, because other programs may have changed the file since the preview.
    // The words stay those the user saw.
    let plan = plan(&SaveInput {
        format: item.format,
        current: &before.fields,
        written_by_app: &written.words,
        hashtags_by_app: &written.hashtags,
        wanted: &item.after.wanted,
        google_description: options.google_description,
    });
    let Some(plan) = plan else {
        item.step = Step::Skipped;
        let still = Written {
            words: written.words.intersection(&item.after.wanted).cloned().collect(),
            ..written
        };
        return Ok(context.store.write(|db| {
            rows::put_written(db, item.file, &still)?;
            rows::put(db, item)
        })?);
    };
    refuse_backup(item)?;
    item.before = Before {
        written: written.words,
        hashtags: written.hashtags,
        ..before
    };
    item.after = After {
        wanted: std::mem::take(&mut item.after.wanted),
        fields: plan.target,
        written: plan.owned_after,
        hashtags: plan.hashtags_after,
        caption_too_long: plan.caption_too_long,
    };
    item.saved_hash = None;
    item.step = Step::Replacing;
    put(context, item)?;

    let temp = temp_path(item);
    item.saved_hash = Some(finish_new_file(context, item, &path, &temp)?);
    put(context, item)?;
    let old = item.before.hash.clone();
    swap(context, item, old.as_deref(), Some(&temp))?;
    settle(context, item)
}

/// The file as it is, before anything is done to it.
fn look(context: &Context, item: &Item, path: &Path) -> AppResult<Before> {
    let files = &context.ports.files;
    require_folder(path)?;
    let found = match files.stat(path) {
        Err(error) if item.format == PhotoFormat::Raw && error.code == ErrorCode::FileMissing => {
            return Ok(Default::default());
        }
        found => writable(found?)?,
    };
    let hash = files.sha256(path)?;
    let (fields, blocks) = context.ports.metadata.read_original(path)?;
    Ok(Before {
        fields,
        blocks,
        hash: Some(hash),
        modified_ns: Stamp::of(&found).modified_ns,
        ..Default::default()
    })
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
        code => {
            if matches!(
                code,
                ErrorCode::FileChanged | ErrorCode::FormatUnsupported | ErrorCode::FileCorrupt
            ) {
                item.step = Step::RestoreSkipped;
            }
            item.code = Some(code);
            put(context, item)
        }
    }
}

fn take_back(context: &Context, item: &mut Item) -> AppResult<()> {
    let path = PathBuf::from(&item.path);
    let files = &context.ports.files;
    if context.store.read(|db| rows::is_saved_later(db, item))? {
        return Err(AppError::new(ErrorCode::Stale, "a later save comes first"));
    }
    require_folder(&path)?;
    writable(files.stat(&path)?)?;
    let saved = item.saved_hash.clone();
    if Some(files.sha256(&path)?) != saved {
        return Err(AppError::new(ErrorCode::FileChanged, "by another program"));
    }
    refuse_backup(item)?;
    item.restored_hash = None;
    item.step = Step::Restoring;
    put(context, item)?;
    let temp = (!item.is_new_file()).then(|| temp_path(item));
    if let Some(temp) = &temp {
        item.restored_hash = Some(finish_new_file(context, item, &path, temp)?);
        put(context, item)?;
    }
    swap(context, item, saved.as_deref(), temp.as_deref())?;
    settle(context, item)
}

// Both ----------------------------------------------------------------------

/// Makes the file that takes the place of `path`, checks it and writes it through to the
/// disk. Returns its hash.
fn finish_new_file(context: &Context, item: &Item, path: &Path, temp: &Path) -> AppResult<String> {
    let make = || {
        if item.is_new_file() {
            make_sidecar(context, temp, &item.after.fields)?;
        } else {
            make_copy(context, item, path, temp)?;
        }
        if item.step == Step::Replacing && !item.is_new_file() {
            try_to_take_back(context, item, temp)?;
        }
        patiently(HELD, || context.ports.files.flush(temp))?;
        context.ports.files.sha256(temp)
    };
    check_space(context, path)?;
    make().map_err(|error| match error.code {
        ErrorCode::DiskFull => {
            let folder = path.parent().unwrap_or(path);
            AppError::disk_full(DiskShortage::at(folder, None), error.detail)
        }
        // ExifTool does not tell a full drive from a damaged photo.
        ErrorCode::FileCorrupt => check_space(context, path).err().unwrap_or(error),
        _ => error,
    })
}

fn make_sidecar(context: &Context, temp: &Path, fields: &WritableFields) -> AppResult<()> {
    let metadata = &context.ports.metadata;
    metadata.create_sidecar(temp, fields)?;
    if metadata.read_fields(temp)? != *fields {
        return Err(AppError::new(
            ErrorCode::FormatUnsupported,
            "the sidecar is wrong",
        ));
    }
    Ok(())
}

/// A verified copy of `path` with the fields of before or after the save and the same
/// dates.
fn make_copy(context: &Context, item: &Item, path: &Path, temp: &Path) -> AppResult<()> {
    let (fields, blocks) = if item.step == Step::Restoring {
        (&item.before.fields, item.before.blocks.as_ref())
    } else {
        (&item.after.fields, None)
    };
    make_verified(context, path, temp, fields, blocks)?;
    let set_time = || {
        let file = fs::OpenOptions::new().write(true).open(temp)?;
        file.set_modified(from_ns(item.before.modified_ns))
    };
    patiently(HELD, || set_time().map_err(|e| AppError::io(&e)))
}

fn make_verified(
    context: &Context,
    source: &Path,
    copy: &Path,
    fields: &WritableFields,
    blocks: Option<&JpegBlocks>,
) -> AppResult<()> {
    let metadata = &context.ports.metadata;
    // `Internal`: ExifTool itself died.
    patiently(&[ErrorCode::FileInUse, ErrorCode::Internal], || {
        remove_leftovers(copy)?;
        metadata.write_copy(source, copy, fields, blocks)
    })?;
    metadata.verify_copy(source, copy, fields, blocks)
}

/// Does what taking back this save will do, because a file that cannot be taken back must
/// not be written.
fn try_to_take_back(context: &Context, item: &Item, saved: &Path) -> AppResult<()> {
    let trial = trial_path(item);
    let (fields, blocks) = (&item.before.fields, item.before.blocks.as_ref());
    make_verified(context, saved, &trial, fields, blocks)
        .and_then(|()| remove_leftovers(&trial))
        .map_err(|error| AppError {
            detail: format!("taking back: {}", error.detail),
            ..error
        })
}

/// Whether another version of `path` fits next to it.
fn check_space(context: &Context, path: &Path) -> AppResult<()> {
    /// For the trial, and the other files that are written at the same time.
    const SPARE: u64 = 64 << 20;
    let files = &context.ports.files;
    let folder = path.parent().unwrap_or(path);
    let size = match files.stat(path) {
        // A sidecar that is not there yet.
        Err(error) if error.code == ErrorCode::FileMissing => 0,
        found => found?.size,
    };
    let (needed, free) = (size + SPARE, files.free_space(folder)?);
    if needed > free {
        let shortage = DiskShortage::at(folder, Some(needed - free));
        return Err(AppError::disk_full(shortage, "for the copy of a photo"));
    }
    Ok(())
}

/// What Windows says about a file that another program has open.
pub(crate) const HELD: &[ErrorCode] = &[ErrorCode::FileInUse, ErrorCode::FileReadOnly];

/// Virus scanners and search indexes look at every new file and hold it for a moment.
/// That is no reason to give up on a photo.
pub(crate) fn patiently<T>(codes: &[ErrorCode], mut attempt: impl FnMut() -> AppResult<T>) -> AppResult<T> {
    for pause in [5, 10, 20, 50, 100, 200, 400, 800] {
        match attempt() {
            Err(error) if codes.contains(&error.code) => thread::sleep(Duration::from_millis(pause)),
            result => return result,
        }
    }
    attempt()
}

/// Puts the finished file in place, or nothing, and keeps what was there as the backup.
/// Another program can still change the file between the look and the swap: [`settle`]
/// decides with the backup.
fn swap(context: &Context, item: &Item, old: Option<&str>, temp: Option<&Path>) -> AppResult<()> {
    let files = &context.ports.files;
    let (path, backup) = (Path::new(&item.path), backup_path(item));
    // Whoever holds the file may write to it before letting go, so each try looks again.
    patiently(HELD, || {
        if hash_if_there(context, path)?.as_deref() != old {
            return Err(AppError::new(ErrorCode::FileChanged, "during the save"));
        }
        match (old, temp) {
            (Some(_), Some(temp)) => files.replace(path, temp, &backup),
            (Some(_), None) => files.move_new(path, &backup),
            (None, Some(temp)) => files.move_new(temp, path),
            (None, None) => Ok(()),
        }
    })
}

/// A backup that an earlier try left is the user's photo. The next one would overwrite it.
fn refuse_backup(item: &Item) -> AppResult<()> {
    if backup_path(item).exists() {
        return Err(AppError::new(ErrorCode::FileChanged, "a backup is still there"));
    }
    Ok(())
}

/// Records that the file has its new content.
fn complete(context: &Context, item: &mut Item) -> AppResult<()> {
    let stamp = match context.ports.files.stat(Path::new(&item.path)) {
        Err(error) if error.code == ErrorCode::FileMissing => None,
        found => Some(Stamp::of(&found?)),
    };
    item.code = None;
    let is_restored = item.step == Step::Restoring;
    item.step = if is_restored { Step::Restored } else { Step::Saved };
    let item = &*item;
    let (before, after) = (&item.before, &item.after);
    let (fields, words, hashtags) = if is_restored {
        (&before.fields, &before.written, &before.hashtags)
    } else {
        (&after.fields, &after.written, &after.hashtags)
    };
    let written = Written {
        words: words.clone(),
        hashtags: hashtags.clone(),
    };
    Ok(context.store.write(|db| {
        if is_restored {
            rows::hand_down_hash(db, item)?;
        }
        rows::put_content(db, item, fields, &written, stamp)?;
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
    for item in context.store.read(rows::unfinished)? {
        let mut item = match item {
            Ok(item) => item,
            Err(unreadable) => {
                give_up(context, &unreadable)?;
                continue;
            }
        };
        // Unreachable files stay marked and are looked at again the next time.
        if let Err(error) = settle(context, &mut item) {
            warn(&item, &error);
        }
    }
    Ok(())
}

/// Nobody knows what the file should be, so it stays as it is and the user hears of it.
fn give_up(context: &Context, item: &Unreadable) -> AppResult<()> {
    let (run, file) = (item.run.0, item.file.0);
    tracing::warn!(run, file, step = ?item.step, "the record of a file is unreadable");
    Ok(context.store.write(|db| rows::give_up(db, item))?)
}

/// Ends a swap, and makes a half replaced file whole, either old or new. Removes what is
/// left over. Anything the app did not write itself is left alone or put back.
fn settle(context: &Context, item: &mut Item) -> AppResult<()> {
    let (old, new, back) = match item.step {
        Step::Replacing => (item.before.hash.as_ref(), item.saved_hash.as_ref(), Step::Planned),
        Step::Restoring => (item.saved_hash.as_ref(), item.restored_hash.as_ref(), Step::Saved),
        _ => return Ok(()),
    };
    // Only taking back a new sidecar ends without a file.
    let ends_without = item.step == Step::Restoring && item.is_new_file();
    let path = Path::new(&item.path);
    require_folder(path)?;
    let files = &context.ports.files;
    let (temp, backup) = (temp_path(item), backup_path(item));
    let hash = |path| patiently(HELD, || hash_if_there(context, path));
    let backup_hash = hash(&backup)?;
    let is_changed = backup_hash.is_some() && backup_hash.as_ref() != old;
    if !path.exists() && backup_hash.is_some() && (is_changed || !ends_without) {
        patiently(HELD, || files.move_new(&backup, path))?;
    }
    let mut now = hash(path)?;
    if is_changed && new.is_some() && now.as_ref() == new {
        // Changed between the last look and the swap.
        patiently(HELD, || files.replace(path, &backup, &temp))?;
        now = backup_hash;
    }
    let is_new = now.as_ref() == new && (new.is_some() || ends_without);
    let is_old = now.as_ref() == old;
    remove_leftovers(&temp)?;
    remove_leftovers(&trial_path(item))?;
    if is_new {
        remove(&backup)?;
        return complete(context, item);
    }
    if is_old && !is_changed {
        remove(&backup)?;
        item.step = back;
        item.code = None;
    } else {
        // Someone else changed it. A backup, if any, stays: it is the user's photo. The next
        // import tells of it.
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

/// A folder that is gone and a drive that is away need different things from the user.
fn require_folder(path: &Path) -> AppResult<()> {
    let folder = path.parent().unwrap_or(path);
    if folder.is_dir() {
        return Ok(());
    }
    let has_drive = folder.ancestors().last().is_some_and(Path::is_dir);
    Err(if has_drive {
        AppError::new(ErrorCode::FolderMissing, "no folder")
    } else {
        AppError::new(ErrorCode::FolderDisconnected, "no drive")
    })
}

/// In the same folder, because only then can Windows swap the files.
fn temp_path(item: &Item) -> PathBuf {
    work_path(item, "tmp")
}

fn trial_path(item: &Item) -> PathBuf {
    work_path(item, "back")
}

fn work_path(item: &Item, what: &str) -> PathBuf {
    // By content, because ExifTool refuses a wrong extension.
    let extension = match item.format {
        PhotoFormat::Jpeg => "jpg",
        PhotoFormat::Heic => "heic",
        PhotoFormat::Png => "png",
        PhotoFormat::Webp => "webp",
        PhotoFormat::Raw => "xmp",
    };
    let name = work_name(item.run, item.file, &format!("{what}.{extension}"));
    Path::new(&item.path).with_file_name(name)
}

fn backup_path(item: &Item) -> PathBuf {
    let path = Path::new(&item.path);
    let original = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(backup_name(item.run, item.file, &original))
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
