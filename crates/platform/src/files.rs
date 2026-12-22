use std::{fs, io, os::windows::ffi::OsStrExt, path::Path, ptr};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{FileStat, FileSystem},
};
use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW, ReplaceFileW};

pub struct WindowsFiles;

impl FileSystem for WindowsFiles {
    fn stat(&self, _path: &Path) -> AppResult<FileStat> {
        Err(AppError::not_implemented("files.stat"))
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
        check(ok)?;
        fs::remove_file(backup).map_err(|e| file_error(&e))
    }

    fn move_new(&self, from: &Path, to: &Path) -> AppResult<()> {
        let (from, to) = (wide(from)?, wide(to)?);
        // SAFETY: two NUL-terminated strings that outlive the call.
        check(unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), MOVEFILE_WRITE_THROUGH) })
    }

    fn flush(&self, path: &Path) -> AppResult<()> {
        let file = fs::OpenOptions::new()
            .write(true)
            .open(path)
            .map_err(|e| file_error(&e))?;
        file.sync_all().map_err(|e| file_error(&e))
    }

    fn free_space(&self, _folder: &Path) -> AppResult<u64> {
        Err(AppError::not_implemented("files.free_space"))
    }

    fn show_in_explorer(&self, _path: &Path) -> AppResult<()> {
        Err(AppError::not_implemented("files.show_in_explorer"))
    }
}

/// `\\?\` form, so paths over 260 characters work without a system setting.
fn wide(path: &Path) -> AppResult<Vec<u16>> {
    let full = std::path::absolute(path).map_err(|e| file_error(&e))?;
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
        Err(file_error(&io::Error::last_os_error()))
    } else {
        Ok(())
    }
}

fn file_error(error: &io::Error) -> AppError {
    const SHARING_VIOLATION: i32 = 32;
    const LOCK_VIOLATION: i32 = 33;
    let code = match (error.raw_os_error(), error.kind()) {
        (Some(SHARING_VIOLATION | LOCK_VIOLATION), _) => ErrorCode::FileInUse,
        (_, io::ErrorKind::NotFound) => ErrorCode::FileMissing,
        (_, io::ErrorKind::PermissionDenied) => ErrorCode::FileReadOnly,
        (_, io::ErrorKind::StorageFull) => ErrorCode::DiskFull,
        _ => ErrorCode::Internal,
    };
    // The number only: messages of the system can contain the path.
    AppError::new(code, format!("os error {:?}", error.raw_os_error()))
}
