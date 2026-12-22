//! Copying one photo after the other. The database always knows more than the folder: a
//! photo is marked before anything is made for it, and the names and hashes of its copies
//! are stored before they get these names. So [`settle`] can tell what is the app's.

use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    copy::{numbered, work_name},
    ids::{CopyRunId, PhotoId},
    photo::PhotoFormat,
    ports::{Copied, CopyError, CopyFolder},
};
use potoa_store::{
    copy::{self as rows, Made, Progress as Reached, Source},
    library::Stamp,
};
use serde::{Deserialize, Serialize};

use super::{as_place, refuse_library, require_room};
use crate::{
    Context,
    jobs::{self, Progress, Work, time_left},
    save::work::{HELD, patiently},
};

/// The scope of the job, as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Scope {
    pub run: CopyRunId,
}

/// The photo, and what a RAW photo has next to it.
const PARTS: usize = 2;

pub(crate) struct CopyWork {
    context: Arc<Context>,
    run: CopyRunId,
    place: PathBuf,
    mark: String,
    folder: Option<Box<dyn CopyFolder>>,
    /// The next one is at the end.
    planned: Vec<PhotoId>,
    /// Registered folders that are out of reach. Asking for each photo again could take
    /// half a minute each.
    gone: HashSet<String>,
    done: u32,
    /// One after the other that failed for no reason known here.
    strange: u32,
    /// Some originals are other ones than those that were imported.
    files_changed: bool,
    started: Instant,
}

impl CopyWork {
    pub(crate) fn open(context: &Arc<Context>, Scope { run }: Scope) -> AppResult<Self> {
        let (place, planned) = context
            .store
            .read(|db| Ok((rows::place(db, run)?, rows::planned(db, run)?)))?;
        let place = place.ok_or_else(|| AppError::new(ErrorCode::NotFound, "the copy"))?;
        Ok(Self {
            context: context.clone(),
            run,
            place: place.folder.into(),
            mark: place.mark,
            folder: None,
            planned: planned.into_iter().rev().collect(),
            gone: HashSet::new(),
            done: 0,
            strange: 0,
            files_changed: false,
            started: Instant::now(),
        })
    }

    fn put(&self, photo: PhotoId, reached: &Reached) -> AppResult<()> {
        let run = self.run;
        Ok(self
            .context
            .store
            .write(|db| rows::put(db, run, photo, reached))?)
    }

    /// Problems of the photo are stored with it. An error is about the folder.
    fn copy(&mut self, folder: &dyn CopyFolder, photo: PhotoId) -> AppResult<()> {
        let sources = self.context.store.read(|db| rows::sources(db, &[photo]))?;
        let mut problem = None;
        for source in &sources {
            let copied = if self.gone.contains(&source.folder) {
                Err(CopyError::Source(AppError::new(
                    ErrorCode::FolderDisconnected,
                    "still",
                )))
            } else {
                self.copy_file(folder, source)
            };
            let error = match copied {
                Ok(()) => {
                    self.strange = 0;
                    return Ok(());
                }
                Err(CopyError::Folder(error)) if self.stops_everything(&error) => {
                    // When the folder is gone too, the next try or the next start does it.
                    if let Err(error) = settle(&self.context, folder, &self.mark, self.run) {
                        tracing::warn!(%error, photo = photo.0, "a copy is left unfinished");
                    }
                    return Err(error);
                }
                Err(CopyError::Source(error) | CopyError::Folder(error)) => error,
            };
            tracing::warn!(%error, file = source.file.0, "a photo was not copied");
            settle(&self.context, folder, &self.mark, self.run).map_err(|e| self.of_folder(e))?;
            let code = self.why(source, error.code);
            self.files_changed |= code == ErrorCode::FileChanged;
            problem.get_or_insert((source.file, code));
        }
        let (file, code) = problem.map_or((None, ErrorCode::FileMissing), |(file, code)| (Some(file), code));
        self.put(photo, &Reached::Failed(file, code))
    }

    /// What nobody thought of may be about this photo alone, until it happens with one after
    /// the other.
    fn stops_everything(&mut self, error: &AppError) -> bool {
        const TOO_MANY: u32 = 5;
        use ErrorCode::*;
        if matches!(
            error.code,
            DiskFull | FolderDisconnected | FolderReadOnly | DatabaseDamaged
        ) {
            return true;
        }
        self.strange += 1;
        self.strange > TOO_MANY
    }

    /// A drive that is unplugged looks like a missing file.
    fn why(&mut self, source: &Source, code: ErrorCode) -> ErrorCode {
        let is_gone = matches!(code, ErrorCode::FileMissing | ErrorCode::FolderDisconnected)
            && !Path::new(&source.folder).is_dir();
        if is_gone {
            self.gone.insert(source.folder.clone());
            ErrorCode::FolderDisconnected
        } else {
            code
        }
    }

    fn copy_file(&self, folder: &dyn CopyFolder, source: &Source) -> Result<(), CopyError> {
        let of_folder = |error| CopyError::Folder(self.of_folder(error));
        let photo = source.photo;
        let path = Path::new(&source.path);
        let mut parts = vec![path.to_owned()];
        if source.format == PhotoFormat::Raw {
            let sidecar = path.with_extension("xmp");
            match self.context.ports.copies.stat(&sidecar) {
                Err(error) if error.code == ErrorCode::FileMissing => {}
                _ => parts.push(sidecar),
            }
        }
        self.put(photo, &Reached::Copying(Vec::new()))
            .map_err(CopyError::Folder)?;
        let temps: Vec<_> = (0..parts.len())
            .map(|n| work_name(&self.mark, photo, n))
            .collect();
        let mut copies = Vec::new();
        for (part, temp) in parts.iter().zip(&temps) {
            let copied = copy_in(folder, part, temp).map_err(|error| match error {
                CopyError::Folder(error) => of_folder(error),
                error => error,
            })?;
            // Read without anybody writing to it, so this is what was copied. The words next to
            // a RAW photo may change: they show nothing.
            if part == path && Stamp::of(&copied.source) != source.stamp {
                let error = AppError::new(ErrorCode::FileChanged, "since the import");
                return Err(CopyError::Source(error));
            }
            let there = patiently(HELD, || folder.sha256(temp)).map_err(of_folder)?;
            let gone = || of_folder(AppError::new(ErrorCode::FileMissing, "the new copy"));
            if there.ok_or_else(gone)? != copied.hash {
                let error = AppError::new(ErrorCode::Internal, "the copy is not like the photo");
                return Err(CopyError::Folder(error));
            }
            copies.push(copied);
        }
        let made = self.give_names(folder, photo, &parts, &temps, &copies)?;
        self.put(photo, &Reached::Copied(made)).map_err(CopyError::Folder)
    }

    /// The first number that is free for all parts, so that they still belong together.
    fn give_names(
        &self,
        folder: &dyn CopyFolder,
        photo: PhotoId,
        parts: &[PathBuf],
        temps: &[String],
        copies: &[Copied],
    ) -> Result<Vec<Made>, CopyError> {
        let of_folder = |error| CopyError::Folder(self.of_folder(error));
        let rename = |from: &str, to: &str| patiently(HELD, || folder.rename(from, to)).map_err(of_folder);
        let mut number = 0;
        'numbers: loop {
            number += 1;
            let made: Vec<_> = parts
                .iter()
                .zip(copies)
                .map(|(part, copied)| Made {
                    name: name(part, number),
                    hash: copied.hash.clone(),
                    undated: !copied.is_dated,
                })
                .collect();
            for one in &made {
                if folder.has(&one.name).map_err(of_folder)? {
                    continue 'numbers;
                }
            }
            self.put(photo, &Reached::Copying(made.clone()))
                .map_err(CopyError::Folder)?;
            for (index, (temp, one)) in temps.iter().zip(&made).enumerate() {
                if !rename(temp, &one.name)? {
                    // Somebody was faster.
                    for (temp, one) in temps.iter().zip(&made).take(index) {
                        rename(&one.name, temp)?;
                    }
                    continue 'numbers;
                }
            }
            return Ok(made);
        }
    }

    fn of_folder(&self, error: AppError) -> AppError {
        as_place(&self.place, error)
    }
}

impl Work for CopyWork {
    fn prepare(&mut self) -> AppResult<()> {
        // It may have been registered meanwhile.
        let gone = || AppError::new(ErrorCode::FolderDisconnected, "for the copies");
        let copies = &self.context.ports.copies;
        let folder = copies.open_folder(&self.place).map_err(|e| self.of_folder(e))?;
        let folder = folder.ok_or_else(gone)?;
        refuse_library(&self.context, &self.place)?;
        let run = self.run;
        settle(&self.context, &*folder, &self.mark, run).map_err(|e| self.of_folder(e))?;
        let planned = self.context.store.read(|db| rows::planned(db, run))?;
        require_room(&self.context, &planned, &self.place)?;
        self.planned = planned.into_iter().rev().collect();
        self.folder = Some(folder);
        self.started = Instant::now();
        Ok(())
    }

    fn step(&mut self, _wanted: &dyn Fn() -> bool) -> AppResult<jobs::Step> {
        let Some(&photo) = self.planned.last() else {
            return Ok(jobs::Step::Finished);
        };
        let folder = self.folder.take();
        let folder = folder.ok_or_else(|| AppError::new(ErrorCode::Internal, "not prepared"))?;
        self.copy(&*folder, photo)?;
        self.folder = Some(folder);
        self.planned.pop();
        self.done += 1;
        Ok(jobs::Step::More)
    }

    fn progress(&self) -> Progress {
        let left = self.planned.len() as u32;
        Progress {
            left: Some(left),
            seconds_left: time_left(self.started, self.done, left),
            files_changed: self.files_changed,
            ..Progress::default()
        }
    }
}

fn name(path: &Path, number: u32) -> String {
    let text = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let ending = path.extension().map(|_| format!(".{}", text(path.extension())));
    numbered(&text(path.file_stem()), &ending.unwrap_or_default(), number)
}

/// Tries again while another program holds the photo or the new file for a moment.
fn copy_in(folder: &dyn CopyFolder, source: &Path, temp: &str) -> Result<Copied, CopyError> {
    let mut of_source = false;
    let copied = patiently(HELD, || {
        of_source = false;
        folder.remove_unfinished(temp)?;
        folder.copy_in(source, temp).map_err(|error| match error {
            CopyError::Source(error) => {
                of_source = true;
                error
            }
            CopyError::Folder(error) => error,
        })
    });
    copied.map_err(|error| {
        if of_source {
            CopyError::Source(error)
        } else {
            CopyError::Folder(error)
        }
    })
}

/// After the app was ended: nothing half done stays. Folders out of reach are looked at
/// again the next time.
pub(crate) fn recover(context: &Context) -> AppResult<()> {
    let unfinished = context.store.read(rows::unfinished)?;
    let runs: BTreeSet<_> = unfinished.iter().map(|(run, ..)| *run).collect();
    for run in runs {
        let Some(place) = context.store.read(|db| rows::place(db, run))? else {
            continue;
        };
        let settled = context
            .ports
            .copies
            .open_folder(Path::new(&place.folder))
            .and_then(|folder| folder.map_or(Ok(()), |folder| settle(context, &*folder, &place.mark, run)));
        if let Err(error) = settled {
            tracing::warn!(%error, run = run.0, "copies are left unfinished");
        }
    }
    Ok(())
}

/// Afterwards each photo has all its copies or none. A name that somebody else took first is
/// not touched: only what was renamed has no unfinished copy any more.
fn settle(context: &Context, folder: &dyn CopyFolder, mark: &str, run: CopyRunId) -> AppResult<()> {
    let unfinished = context.store.read(rows::unfinished)?;
    for (_, photo, made) in unfinished.into_iter().filter(|item| item.0 == run) {
        let temp = |part| work_name(mark, photo, part);
        let mut renamed = Vec::new();
        for (part, one) in made.iter().enumerate() {
            let is_ours = !folder.has(&temp(part))?
                && patiently(HELD, || folder.sha256(&one.name))?.as_ref() == Some(&one.hash);
            if is_ours {
                renamed.push((part, one));
            }
        }
        let reached = if !made.is_empty() && renamed.len() == made.len() {
            Reached::Copied(made)
        } else {
            for (part, one) in renamed {
                patiently(HELD, || folder.rename(&one.name, &temp(part)))?;
            }
            for part in 0..PARTS {
                patiently(HELD, || folder.remove_unfinished(&temp(part)))?;
            }
            Reached::Planned
        };
        context.store.write(|db| rows::put(db, run, photo, &reached))?;
    }
    Ok(())
}
