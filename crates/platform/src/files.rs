use std::{
    fs,
    io::{self, Read},
    os::windows::{ffi::OsStrExt, fs::MetadataExt, process::CommandExt},
    path::{Path, PathBuf},
    process::Command,
    ptr,
    sync::mpsc,
    thread,
    time::Duration,
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{FileStat, FileSystem},
};
use sha2::{Digest, Sha256};
use windows_sys::Win32::{
    Storage::FileSystem::{
        FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_READONLY, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS,
        FILE_ATTRIBUTE_RECALL_ON_OPEN, GetDiskFreeSpaceExW, MOVEFILE_WRITE_THROUGH, MoveFileExW,
        ReplaceFileW,
    },
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems},
};

const EXPLORER_LIMIT: Duration = Duration::from_secs(5);

pub struct WindowsFiles;

impl FileSystem for WindowsFiles {
    fn stat(&self, path: &Path) -> AppResult<FileStat> {
        let error = |e| AppError::io(&e);
        // Asks for no access to the content, so nothing is downloaded.
        let found = fs::metadata(path).map_err(error)?;
        if !found.is_file() {
            return Err(AppError::new(ErrorCode::FileMissing, "not a file"));
        }
        stat_of(&found).map_err(error)
    }

    fn replace(&self, original: &Path, replacement: &Path, backup: &Path) -> AppResult<()> {
        let (to, from, spare) = (wide(original)?, wide(replacement)?, wide(backup)?);
        // SAFETY: three NUL-terminated strings that outlive the call; the last two
        // arguments are reserved and must be null.
        let ok = unsafe {
            ReplaceFileW(
                to.as_ptr(),
                from.as_ptr(),
                spare.as_ptr(),
                0,
                ptr::null(),
                ptr::null(),
            )
        };
        check(ok)
    }

    fn move_new(&self, from: &Path, to: &Path) -> AppResult<()> {
        move_new(from, to)?.map_err(|e| AppError::io(&e))
    }

    fn flush(&self, path: &Path) -> AppResult<()> {
        let file = fs::OpenOptions::new()
            .write(true)
            .open(path)
            .map_err(|e| AppError::io(&e))?;
        file.sync_all().map_err(|e| AppError::io(&e))
    }

    fn sha256(&self, path: &Path) -> AppResult<String> {
        sha256(path)
    }

    fn free_space(&self, folder: &Path) -> AppResult<u64> {
        let folder = wide(folder)?;
        let mut free = 0;
        // SAFETY: a NUL-terminated string and a number that outlive the call; the other two
        // results may be null.
        check(unsafe {
            GetDiskFreeSpaceExW(folder.as_ptr(), &raw mut free, ptr::null_mut(), ptr::null_mut())
        })?;
        Ok(free)
    }

    fn show_in_explorer(&self, path: &Path) -> AppResult<()> {
        self.stat(path)?;
        // Its command line is slower, and sometimes only opens the folder.
        select_file(path).or_else(|_| select_by_command(path))
    }
}

/// Shows what is in a folder.
pub fn open_folder(folder: &Path) -> AppResult<()> {
    if !folder.is_dir() {
        return Err(AppError::new(ErrorCode::NotFound, "folder"));
    }
    explore(&format!("\"{}\"", folder.display()))
}

/// Opens the folder of the file, or its open window, with the file selected.
fn select_file(path: &Path) -> AppResult<()> {
    // The shell does not know the form of `wide`.
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    let (send, receive) = mpsc::channel();
    // COM keeps its state per thread, so this one is its own and can be left behind: a
    // drive that does not answer must not hold up the window.
    thread::spawn(move || {
        let _ = send.send(select_on_this_thread(&path));
    });
    match receive.recv_timeout(EXPLORER_LIMIT) {
        Ok(selected) => selected,
        // It may still come, and a second window would only confuse.
        Err(_) => Ok(()),
    }
}

fn select_on_this_thread(path: &[u16]) -> AppResult<()> {
    let failed =
        |what: &str, result: i32| AppError::new(ErrorCode::Internal, format!("{what} failed: {result:#x}"));
    // SAFETY: a new thread without COM; the reserved argument must be null.
    let started = unsafe { CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32) };
    if started < 0 {
        return Err(failed("COM", started));
    }
    // SAFETY: a NUL-terminated string that outlives the call.
    let item = unsafe { ILCreateFromPathW(path.as_ptr()) };
    let result = if item.is_null() {
        Err(failed("the path", 0))
    } else {
        // SAFETY: the item is valid until it is freed right after. Without a list of
        // children the call opens the parent folder and selects the item.
        let opened = unsafe { SHOpenFolderAndSelectItems(item, 0, ptr::null(), 0) };
        // SAFETY: made above, and not used after.
        unsafe { ILFree(item) };
        if opened < 0 {
            Err(failed("Explorer", opened))
        } else {
            Ok(())
        }
    };
    // SAFETY: balances the call above on the same thread.
    unsafe { CoUninitialize() };
    result
}

fn select_by_command(path: &Path) -> AppResult<()> {
    explore(&format!("/select,\"{}\"", path.display()))
}

/// Explorer reads its command line in its own way. A path has no quotes.
fn explore(arguments: &str) -> AppResult<()> {
    let windows = std::env::var_os("SystemRoot").map_or(PathBuf::from(r"C:\Windows"), PathBuf::from);
    Command::new(windows.join("explorer.exe"))
        .raw_arg(arguments)
        .spawn()
        .map_err(|e| AppError::io(&e))?;
    Ok(())
}

pub fn sha256(path: &Path) -> AppResult<String> {
    let file = fs::File::open(path).map_err(|e| AppError::io(&e))?;
    read_all(file, |e| AppError::io(&e), |_| Ok(()))
}

/// Passes on everything in `file` and returns its SHA-256.
pub(crate) fn read_all<E>(
    mut file: fs::File,
    failed: impl Fn(io::Error) -> E,
    mut pass_on: impl FnMut(&[u8]) -> Result<(), E>,
) -> Result<String, E> {
    let mut hash = Sha256::new();
    let mut chunk = vec![0; 1024 * 1024];
    loop {
        let length = file.read(&mut chunk).map_err(&failed)?;
        if length == 0 {
            break;
        }
        hash.update(&chunk[..length]);
        pass_on(&chunk[..length])?;
    }
    Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect())
}

pub(crate) fn stat_of(found: &fs::Metadata) -> io::Result<FileStat> {
    let attributes = found.file_attributes();
    Ok(FileStat {
        size: found.len(),
        modified: found.modified()?,
        created: found.created()?,
        read_only: attributes & FILE_ATTRIBUTE_READONLY != 0,
        cloud_only: is_in_the_cloud(attributes),
    })
}

/// Reading such a file would download it.
pub(crate) fn is_in_the_cloud(attributes: u32) -> bool {
    const IN_THE_CLOUD: u32 =
        FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN | FILE_ATTRIBUTE_OFFLINE;
    attributes & IN_THE_CLOUD != 0
}

/// Windows refuses a name that is taken, because the flag to replace is not there. The
/// inner error is what it said.
pub(crate) fn move_new(from: &Path, to: &Path) -> AppResult<io::Result<()>> {
    let (from, to) = (wide(from)?, wide(to)?);
    // SAFETY: two NUL-terminated strings that outlive the call.
    let ok = unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) };
    Ok(if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    })
}

/// `\\?\` form, so paths over 260 characters work without a system setting.
pub(crate) fn wide(path: &Path) -> AppResult<Vec<u16>> {
    let full = std::path::absolute(path).map_err(|e| AppError::io(&e))?;
    let text: Vec<u16> = full.as_os_str().encode_wide().collect();
    if text.contains(&0) {
        return Err(AppError::new(ErrorCode::InvalidInput, "NUL in a path"));
    }
    let starts_with = |prefix: &str| text.starts_with(&prefix.encode_utf16().collect::<Vec<_>>());
    let (prefix, rest) = if starts_with(r"\\?\") {
        ("", &text[..])
    } else if starts_with(r"\\") {
        (r"\\?\UNC\", &text[2..])
    } else {
        (r"\\?\", &text[..])
    };
    Ok(prefix
        .encode_utf16()
        .chain(rest.iter().copied())
        .chain([0])
        .collect())
}

fn check(ok: i32) -> AppResult<()> {
    if ok == 0 {
        Err(AppError::io(&io::Error::last_os_error()))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // What does open a window is not tested here: it would get in the way of whoever is
    // using the PC.
    #[test]
    fn a_file_that_is_gone_is_not_shown() {
        let folder = tempfile::tempdir().unwrap();
        let gone = folder.path().join("gone.jpg");
        assert!(select_file(&gone).is_err());
        assert_eq!(
            WindowsFiles.show_in_explorer(&gone).unwrap_err().code,
            ErrorCode::FileMissing
        );
    }
}
