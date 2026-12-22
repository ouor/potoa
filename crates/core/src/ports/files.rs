use std::{path::Path, time::SystemTime};

use crate::AppResult;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStat {
    pub size: u64,
    pub modified: SystemTime,
    pub created: SystemTime,
    pub read_only: bool,
    /// OneDrive placeholder: opening it would start a download.
    pub cloud_only: bool,
}

pub trait FileSystem: Send + Sync {
    /// Reads attributes only, so it never downloads a cloud file.
    fn stat(&self, path: &Path) -> AppResult<FileStat>;
    /// Puts `replacement` in place of `original`, keeping the creation time, attributes and
    /// permissions of `original`, which is then called `backup`. All three share one folder.
    ///
    /// If this is interrupted, `original` may exist only under the name `backup`: recovery
    /// must look there before anything else.
    fn replace(&self, original: &Path, replacement: &Path, backup: &Path) -> AppResult<()>;
    /// Renames on the same volume. Fails if `to` exists.
    fn move_new(&self, from: &Path, to: &Path) -> AppResult<()>;
    /// Forces file contents to the disk before a replace.
    fn flush(&self, path: &Path) -> AppResult<()>;
    /// SHA-256 of the whole file as lower-case hex.
    fn sha256(&self, path: &Path) -> AppResult<String>;
    fn free_space(&self, folder: &Path) -> AppResult<u64>;
    fn show_in_explorer(&self, path: &Path) -> AppResult<()>;
}

pub trait Power: Send + Sync {
    /// Keeps the PC awake until the guard is dropped.
    fn stay_awake(&self) -> AppResult<Box<dyn Send>>;
}
