use std::path::{Path, PathBuf};

use crate::{AppError, AppResult, ports::FileStat};

/// All that copying photos out can do to the disk (PRD OUT-3). Whatever a caller passes,
/// nothing here changes, moves or deletes a photo: files are read through paths, and written
/// only by name inside a [`CopyFolder`].
pub trait CopyFiles: Send + Sync {
    /// Reads attributes only, so it never downloads a cloud file.
    fn stat(&self, path: &Path) -> AppResult<FileStat>;
    fn free_space(&self, folder: &Path) -> AppResult<u64>;
    /// `None` when Windows does not tell.
    fn desktop(&self) -> Option<PathBuf>;
    /// Who uploads what is put into `folder`, as far as Windows knows. For one that is not
    /// there, its nearest parent counts. `None` is no promise: some services upload without
    /// telling Windows.
    fn sync_service(&self, folder: &Path) -> Option<SyncService>;
    /// Whether `folder` is one of `others` or inside one, wherever links, other names of a
    /// drive and the like may lead. `folder` has to exist; `others` may be out of reach.
    fn is_inside(&self, folder: &Path, others: &[PathBuf]) -> AppResult<bool>;
    /// `false`: there is something with this name already.
    fn make_folder(&self, parent: &Path, name: &str) -> AppResult<bool>;
    /// Takes back [`Self::make_folder`]. Windows refuses it when anything is inside.
    fn remove_empty_folder(&self, folder: &Path) -> AppResult<()>;
    fn show_folder(&self, folder: &Path) -> AppResult<()>;
    /// `None`: it is not there.
    fn open_folder(&self, folder: &Path) -> AppResult<Option<Box<dyn CopyFolder>>>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncService {
    /// "OneDrive". `None`: it has not told its name.
    pub name: Option<String>,
}

/// A folder the app made for copies. All names are plain names in it.
pub trait CopyFolder: Send + Sync {
    /// Reads `source` into a new unfinished copy and gives it the same dates, as far
    /// as they can be written. Writes it through to the disk. Fails if `name` exists, and
    /// never downloads a cloud file. Other programs cannot write to `source` meanwhile.
    fn copy_in(&self, source: &Path, name: &str) -> Result<Copied, CopyError>;
    /// Whether there is anything with this name.
    fn has(&self, name: &str) -> AppResult<bool>;
    /// `None`: there is no such file.
    fn sha256(&self, name: &str) -> AppResult<Option<String>>;
    /// Between an unfinished copy and its final name. Windows itself refuses a name that is
    /// taken, so there is no gap between looking and doing. `false`: `to` is taken.
    fn rename(&self, from: &str, to: &str) -> AppResult<bool>;
    /// Only an unfinished copy, by its name. Fine when it is gone.
    fn remove_unfinished(&self, name: &str) -> AppResult<()>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copied {
    /// SHA-256 of what was read.
    pub hash: String,
    /// The source as it was while it was read.
    pub source: FileStat,
    /// The copy has the dates of the source, as exactly as its drive can write them. Some
    /// dates cannot be written at all, which is no reason to do without the copy.
    pub is_dated: bool,
}

#[derive(Debug)]
pub enum CopyError {
    /// About this photo alone.
    Source(AppError),
    /// About the folder: the other photos would fail too.
    Folder(AppError),
}
