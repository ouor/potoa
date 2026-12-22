//! Looking through folders and reading new and changed files (PRD IMP-1 to IMP-6).
//!
//! Nothing here starts any AI, and files are only read. The one exception: an original that
//! a lost save left under its backup name gets its name back (see [`Scan::bring_back`]).

use std::{
    collections::{HashMap, HashSet},
    fs::{self, ReadDir},
    path::{Path, PathBuf},
    sync::Arc,
};

use jiff::tz::TimeZone;
use potoa_core::{
    AppError, AppResult, ErrorCode, ReadProblem,
    file_name::NameContext,
    ids::{FileId, FolderId},
    photo::PhotoFormat,
    save::{file_of_work_name, is_work_name, read_backup_name},
};
use potoa_store::{
    backup,
    edits::{self, Arrivals},
    library::{
        self, FileStatus, KnownFile, ProblemStage, ReadFile, ReadProblemRow, SkipReason, Skipped, Stamp,
        path_key,
    },
    save,
};
use serde::{Deserialize, Serialize};

use crate::{
    Context,
    jobs::{Progress, Step, Work},
    now,
};

/// Directory entries looked at in one step.
const ENTRIES: usize = 2000;
/// Files read in one step.
const FILES: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ImportScope {
    /// `None`: all folders on the list.
    pub folder: Option<FolderId>,
    /// The app looks by itself. See [`crate::jobs::is_quiet`].
    #[serde(default)]
    pub quiet: bool,
}

/// First looks through the folders, then reads what is new or changed. A renamed file is
/// recognized because its old name is known to be missing by then. After an interruption
/// the folders are looked through again, which is fast because nothing is opened.
pub(crate) struct Import {
    context: Arc<Context>,
    scope: ImportScope,
    scan: Option<Scan>,
}

impl Import {
    pub fn new(context: Arc<Context>, scope: ImportScope) -> Self {
        Self {
            context,
            scope,
            scan: None,
        }
    }
}

impl Work for Import {
    fn step(&mut self, _wanted: &dyn Fn() -> bool) -> AppResult<Step> {
        let Some(scan) = &mut self.scan else {
            update_old_photos(&self.context)?;
            self.scan = Some(Scan::new(&self.context, &self.scope)?);
            return Ok(Step::More);
        };
        if scan.walk_on(&self.context)? {
            return Ok(Step::More);
        }
        if !scan.to_read.is_empty() {
            scan.read_some(&self.context)?;
            return Ok(Step::More);
        }
        self.context.store.write(|db| edits::settle(db, &scan.arrivals))?;
        // The first import makes the first backup: at the start there was nothing to copy.
        if let Err(error) = backup::make_if_due(&self.context.store) {
            tracing::warn!(%error, "no backup after an import");
        }
        Ok(Step::Finished)
    }

    fn progress(&self) -> Progress {
        let counted = self.scan.as_ref().filter(|scan| scan.has_walked());
        Progress {
            left: counted.map(|scan| scan.to_read.len() as u32),
            ..Progress::default()
        }
    }
}

/// What newer rules or newly installed place data say about photos that are here already.
fn update_old_photos(context: &Context) -> AppResult<()> {
    let names = name_context();
    context.store.write(|db| {
        library::parse_old_names(db, &names)?;
        let Some(places) = &context.ports.places else {
            return Ok(());
        };
        for (photo, at) in library::unnamed_places(db)? {
            if let Some(place) = places.lookup(at) {
                library::put_place(db, photo, &place)?;
            }
        }
        Ok(())
    })?;
    Ok(())
}

pub(crate) fn name_context() -> NameContext {
    NameContext {
        time_zone: TimeZone::system(),
        now: now(),
    }
}

/// Not worth mentioning as skipped: files of Windows, and notes next to RAW files.
fn is_silent(extension: &str) -> bool {
    matches!(extension, "db" | "ini" | "lnk" | "xmp")
}

fn is_ignored(name: &str) -> bool {
    name.eq_ignore_ascii_case("$RECYCLE.BIN") || name.eq_ignore_ascii_case("System Volume Information")
}

struct FoundFile {
    path: PathBuf,
    stamp: Stamp,
}

struct Scan {
    /// All folders on the list, not only those of this scan.
    folder_keys: HashSet<String>,
    known: HashMap<String, KnownFile>,
    problems: HashMap<String, ReadProblemRow>,
    walks: Vec<Walk>,
    to_read: Vec<FoundFile>,
    arrivals: Arrivals,
}

impl Scan {
    fn new(context: &Context, scope: &ImportScope) -> AppResult<Self> {
        Ok(context.store.read(|db| {
            let folders = library::folders(db)?;
            Ok(Self {
                folder_keys: folders.iter().map(|folder| path_key(&folder.path)).collect(),
                known: library::known_files(db)?,
                problems: library::read_problems(db)?,
                walks: folders
                    .into_iter()
                    .filter(|folder| scope.folder.is_none_or(|id| id == folder.id))
                    .map(|folder| Walk::new(folder.id, folder.path.into()))
                    .collect(),
                to_read: Vec::new(),
                arrivals: Arrivals::default(),
            })
        })?)
    }

    fn has_walked(&self) -> bool {
        self.walks.is_empty()
    }

    /// `false` once there is nothing left to look through.
    fn walk_on(&mut self, context: &Context) -> AppResult<bool> {
        let Some(mut walk) = self.walks.pop() else {
            return Ok(false);
        };
        match walk.look_at(ENTRIES, self, context) {
            Walked::Partly => self.walks.push(walk),
            Walked::Completely => {
                self.bring_back(&mut walk, context)?;
                self.finish(&walk, context)?;
            }
            Walked::Disconnected => {
                context
                    .store
                    .write(|db| library::set_disconnected(db, walk.folder))?;
            }
        }
        Ok(true)
    }

    /// Going back to an older copy of the database loses the save that was under way, and the
    /// original may exist only under its backup name. It gets its place back when that is
    /// empty. Otherwise both are kept and the user decides.
    fn bring_back(&mut self, walk: &mut Walk, context: &Context) -> AppResult<()> {
        let files = &context.ports.files;
        for path in std::mem::take(&mut walk.backups) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let backup = read_backup_name(&name);
            let is_needed = match &backup {
                Some(backup) => context
                    .store
                    .read(|db| save::needs_backup(db, backup.run, backup.file))?,
                None => false,
            };
            // A save that ended meanwhile removed it.
            let Some(stat) = files.stat(&path).ok().filter(|_| !is_needed) else {
                continue;
            };
            let place = backup
                .and_then(|backup| backup.original)
                .map(|original| path.with_file_name(original));
            // Never overwrites.
            let found = place.filter(|place| files.move_new(&path, place).is_ok());
            let stamp = Stamp::of(&stat);
            let Some(place) = found else {
                walk.seen.insert(path_key(&path.to_string_lossy()));
                let path = path.to_string_lossy();
                context.store.write(|db| {
                    let code = ErrorCode::OriginalLeft;
                    library::put_problem(db, &path, stamp, None, ProblemStage::Read, code)
                })?;
                continue;
            };
            tracing::warn!("an original got its name back");
            let extension = place.extension().unwrap_or_default().to_string_lossy();
            if PhotoFormat::from_extension(&extension).is_some() {
                walk.seen.insert(path_key(&place.to_string_lossy()));
                self.to_read.push(FoundFile { path: place, stamp });
            }
        }
        Ok(())
    }

    fn finish(&self, walk: &Walk, context: &Context) -> AppResult<()> {
        let gone: Vec<_> = self
            .known
            .iter()
            .filter(|(key, file)| {
                file.folder == walk.folder
                    && file.status != FileStatus::Missing
                    && !walk.saving.contains(&file.id)
                    && walk.is_gone(key)
            })
            .map(|(_, file)| file.id)
            .collect();
        let root = format!(
            "{}\\",
            path_key(&walk.root.to_string_lossy()).trim_end_matches('\\')
        );
        let repaired_or_gone = self.problems.keys().filter(|key| {
            key.starts_with(&root) && walk.is_gone(key) && !self.is_in_nested_folder(key, &root)
        });
        let now = now();
        context.store.write(|db| {
            library::set_present(db, &walk.back, true, now)?;
            library::set_present(db, &gone, false, now)?;
            for key in repaired_or_gone {
                library::clear_problem(db, key, ProblemStage::Read)?;
            }
            library::finish_scan(db, walk.folder, &walk.skipped)
        })?;
        Ok(())
    }

    /// Folders on the list inside other ones are looked through on their own.
    fn is_in_nested_folder(&self, key: &str, root: &str) -> bool {
        self.folder_keys
            .iter()
            .any(|folder| folder.len() >= root.len() && key.starts_with(&format!("{folder}\\")))
    }

    fn read_some(&mut self, context: &Context) -> AppResult<()> {
        let rest = self.to_read.len().saturating_sub(FILES);
        let files = &self.to_read[rest..];
        let paths: Vec<&Path> = files.iter().map(|file| file.path.as_path()).collect();
        let results = context.ports.metadata.read(&paths)?;
        let names = name_context();
        let arrivals = &mut self.arrivals;
        context.store.write(|db| {
            for (file, result) in files.iter().zip(results) {
                let path = file.path.to_string_lossy();
                match result {
                    Ok(metadata) => {
                        let places = context.ports.places.as_ref();
                        let place = places.zip(metadata.coordinates).and_then(|(p, at)| p.lookup(at));
                        let file = ReadFile {
                            path: path.into_owned(),
                            stamp: file.stamp,
                            metadata,
                            place,
                        };
                        library::put_file(db, &file, &names, arrivals)?;
                    }
                    // Deleted since the folder was looked through. The next scan notes it.
                    Err(error) if error.code == ErrorCode::FileMissing => {}
                    Err(error) if error.code.while_reading() == ReadProblem::Stop => {
                        return Err(error.into());
                    }
                    Err(error) => {
                        tracing::warn!(%error, "photo was not read");
                        arrivals.has_unread = true;
                        library::put_unreadable(db, &path, file.stamp, error.code, names.now)?;
                    }
                }
            }
            Ok(())
        })?;
        self.to_read.truncate(rest);
        Ok(())
    }
}

/// One folder being looked through.
struct Walk {
    folder: FolderId,
    root: PathBuf,
    /// `None` before the root was opened.
    open: Option<ReadDir>,
    waiting: Vec<PathBuf>,
    seen: HashSet<String>,
    /// Folders that could not be opened. Nothing is known about the files inside.
    unreadable: Vec<String>,
    /// Missing files that are there again.
    back: Vec<FileId>,
    /// Photos next to which a save left work files. For a moment such a photo exists only
    /// as its backup, so it does not count as gone.
    saving: HashSet<FileId>,
    /// Photos under the name that a save gives them for a moment.
    backups: Vec<PathBuf>,
    skipped: Skipped,
}

enum Walked {
    Partly,
    Completely,
    /// The folder itself is not there, for example on an unplugged drive (EX-11).
    Disconnected,
}

impl Walk {
    fn new(folder: FolderId, root: PathBuf) -> Self {
        Self {
            folder,
            root,
            open: None,
            waiting: Vec::new(),
            seen: HashSet::new(),
            unreadable: Vec::new(),
            back: Vec::new(),
            saving: HashSet::new(),
            backups: Vec::new(),
            skipped: Skipped::new(),
        }
    }

    fn look_at(&mut self, entries: usize, scan: &mut Scan, context: &Context) -> Walked {
        let mut open = match self.open.take() {
            Some(open) => open,
            None => match fs::read_dir(&self.root) {
                Ok(open) => open,
                Err(_) => return Walked::Disconnected,
            },
        };
        for _ in 0..entries {
            match open.next() {
                Some(Ok(entry)) => self.look_at_entry(&entry, scan, context),
                // The listing broke off, as when a drive is pulled out.
                Some(Err(_)) => return Walked::Disconnected,
                None => match self.next_folder() {
                    Some(next) => open = next,
                    None if self.root.is_dir() => return Walked::Completely,
                    None => return Walked::Disconnected,
                },
            }
        }
        self.open = Some(open);
        Walked::Partly
    }

    fn next_folder(&mut self) -> Option<ReadDir> {
        while let Some(path) = self.waiting.pop() {
            match fs::read_dir(&path) {
                Ok(open) => return Some(open),
                Err(error) => {
                    tracing::warn!(error = %AppError::io(&error), "folder was not opened");
                    self.unreadable
                        .push(format!("{}\\", path_key(&path.to_string_lossy())));
                    self.skip(SkipReason::UnreadableFolder, String::new());
                }
            }
        }
        None
    }

    fn look_at_entry(&mut self, entry: &fs::DirEntry, scan: &mut Scan, context: &Context) {
        let path = entry.path();
        let extension = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        // Names that are not valid Unicode cannot be stored as text.
        let (Some(text), Ok(kind)) = (path.to_str(), entry.file_type()) else {
            self.skip(SkipReason::UnreadableFile, extension);
            return;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_work_name(&name) {
            self.saving.extend(file_of_work_name(&name));
            if name.ends_with(".bak") {
                self.backups.push(path);
            }
            return;
        }
        // Links could lead in circles or show the same files twice.
        if kind.is_symlink() || is_ignored(&name) {
            return;
        }
        let key = path_key(text);
        if kind.is_dir() {
            if !scan.folder_keys.contains(&key) {
                self.waiting.push(path);
            }
            return;
        }
        if PhotoFormat::from_extension(&extension).is_none() {
            if !is_silent(&extension) {
                self.skip(SkipReason::Unsupported, extension);
            }
            return;
        }
        let known = scan.known.get(&key);
        self.seen.insert(key.clone());
        let stat = match context.ports.files.stat(&path) {
            Ok(stat) => stat,
            Err(error) => {
                tracing::warn!(%error, "photo was not looked at");
                // Deleted just now is not a problem.
                if error.code != ErrorCode::FileMissing {
                    self.skip(SkipReason::UnreadableFile, extension);
                }
                return;
            }
        };
        let stamp = Stamp::of(&stat);
        let problem = scan.problems.get(&key);
        if problem.is_some_and(|problem| problem.is_broken && problem.stamp == stamp) {
            return;
        }
        match known {
            Some(file) if file.stamp == stamp && (problem.is_none() || stat.cloud_only) => {
                if file.status != FileStatus::Present {
                    self.back.push(file.id);
                }
            }
            _ if stat.cloud_only => self.skip(SkipReason::CloudOnly, extension),
            _ => scan.to_read.push(FoundFile { path, stamp }),
        }
    }

    fn skip(&mut self, reason: SkipReason, extension: String) {
        *self.skipped.entry((reason, extension)).or_default() += 1;
    }

    fn is_gone(&self, key: &str) -> bool {
        !self.seen.contains(key) && !self.unreadable.iter().any(|folder| key.starts_with(folder))
    }
}
