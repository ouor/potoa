//! Copying photos out. The only place that opens originals for it, and only to read.

use std::{
    fs::{self, File, FileTimes, OpenOptions},
    io::{self, Write},
    os::windows::{
        ffi::OsStringExt,
        fs::{FileTimesExt, MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    ptr,
    time::{Duration, SystemTime},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    copy::{is_plain_name, is_unfinished},
    ports::{Copied, CopyError, CopyFiles, CopyFolder, FileStat, FileSystem, SyncService},
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS},
    Storage::CloudFilters::{
        CF_SYNC_ROOT_INFO_PROVIDER, CF_SYNC_ROOT_PROVIDER_INFO, CfGetSyncRootInfoByPath,
    },
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_NO_RECALL,
        FILE_FLAG_SEQUENTIAL_SCAN, FILE_SHARE_DELETE, FILE_SHARE_READ, GetFileInformationByHandle,
    },
    System::Com::CoTaskMemFree,
    UI::Shell::{FOLDERID_Desktop, SHGetKnownFolderPath},
};

use crate::files::{WindowsFiles, is_in_the_cloud, move_new, open_folder, read_all, sha256, stat_of, wide};

impl CopyFiles for WindowsFiles {
    fn stat(&self, path: &Path) -> AppResult<FileStat> {
        FileSystem::stat(self, path)
    }

    fn free_space(&self, folder: &Path) -> AppResult<u64> {
        FileSystem::free_space(self, folder)
    }

    fn desktop(&self) -> Option<PathBuf> {
        let mut text = ptr::null_mut();
        // SAFETY: the id is a constant, and `text` a place for the answer.
        let result = unsafe { SHGetKnownFolderPath(&FOLDERID_Desktop, 0, ptr::null_mut(), &raw mut text) };
        let path = (result == 0 && !text.is_null()).then(|| {
            // SAFETY: a successful call gives a string that ends with a zero.
            let units = unsafe {
                let length = (0..).take_while(|&at| *text.add(at) != 0).count();
                std::slice::from_raw_parts(text, length)
            };
            PathBuf::from(std::ffi::OsString::from_wide(units))
        });
        // SAFETY: the caller frees it, also after an error. Null is fine.
        unsafe { CoTaskMemFree(text.cast()) };
        path
    }

    fn sync_service(&self, folder: &Path) -> Option<SyncService> {
        // Also the end of a link: the place where the copies really land.
        let nearest = folder
            .ancestors()
            .find_map(|folder| fs::canonicalize(folder).ok())?;
        let name = sync_root(&nearest).ok()?;
        Some(SyncService { name })
    }

    fn is_inside(&self, folder: &Path, others: &[PathBuf]) -> AppResult<bool> {
        fs::metadata(folder).map_err(|e| AppError::io(&e))?;
        let real = real(folder);
        let own = key(&real);
        // Another name of a server, or a share of this PC, shows only by the ids.
        let own_ids: Vec<_> = real.ancestors().filter_map(identity).collect();
        Ok(others.iter().any(|other| {
            let other_key = key(&crate::copies::real(other));
            own == other_key
                || own.starts_with(&format!("{other_key}\\"))
                || identity(other).is_some_and(|id| own_ids.contains(&id))
        }))
    }

    fn make_folder(&self, parent: &Path, name: &str) -> AppResult<bool> {
        match fs::create_dir(inside(parent, name)?) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(false),
            made => made.map(|()| true).map_err(|e| AppError::io(&e)),
        }
    }

    fn remove_empty_folder(&self, folder: &Path) -> AppResult<()> {
        fs::remove_dir(folder).map_err(|e| AppError::io(&e))
    }

    fn show_folder(&self, folder: &Path) -> AppResult<()> {
        open_folder(folder)
    }

    fn open_folder(&self, folder: &Path) -> AppResult<Option<Box<dyn CopyFolder>>> {
        match fs::metadata(folder) {
            Ok(found) if found.is_dir() => Ok(Some(Box::new(Folder(folder.to_owned())))),
            Ok(_) => Ok(None),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(AppError::io(&error)),
        }
    }
}

struct Folder(PathBuf);

impl CopyFolder for Folder {
    fn copy_in(&self, source: &Path, name: &str) -> Result<Copied, CopyError> {
        let of_source = |e: io::Error| CopyError::Source(AppError::io(&e));
        let of_folder = |e: io::Error| CopyError::Folder(AppError::io(&e));
        if !is_unfinished(name) {
            return Err(CopyError::Folder(not_ours()));
        }
        let from = OpenOptions::new()
            .read(true)
            // Nobody writes to it while it is read.
            .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
            .custom_flags(FILE_FLAG_OPEN_NO_RECALL | FILE_FLAG_SEQUENTIAL_SCAN)
            .open(source)
            .map_err(of_source)?;
        let found = from.metadata().map_err(of_source)?;
        if is_in_the_cloud(found.file_attributes()) {
            let error = AppError::new(ErrorCode::FileCloudOnly, "to copy");
            return Err(CopyError::Source(error));
        }
        let source = stat_of(&found).map_err(of_source)?;

        let target = inside(&self.0, name).map_err(CopyError::Folder)?;
        let mut to = File::create_new(target).map_err(of_folder)?;
        let hash = read_all(from, of_source, |chunk| to.write_all(chunk).map_err(of_folder))?;
        let is_dated = set_dates(&to, &source);
        to.sync_all().map_err(of_folder)?;
        Ok(Copied {
            hash,
            source,
            is_dated,
        })
    }

    fn has(&self, name: &str) -> AppResult<bool> {
        let path = inside(&self.0, name)?;
        match fs::symlink_metadata(path) {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(AppError::io(&error)),
        }
    }

    fn sha256(&self, name: &str) -> AppResult<Option<String>> {
        if !self.has(name)? {
            return Ok(None);
        }
        sha256(&inside(&self.0, name)?).map(Some)
    }

    fn rename(&self, from: &str, to: &str) -> AppResult<bool> {
        if !is_unfinished(from) && !is_unfinished(to) {
            return Err(not_ours());
        }
        let Err(error) = move_new(&inside(&self.0, from)?, &inside(&self.0, to)?)? else {
            return Ok(true);
        };
        let is_taken = [ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS]
            .iter()
            .any(|&code| error.raw_os_error() == Some(code as i32));
        if is_taken {
            Ok(false)
        } else {
            Err(AppError::io(&error))
        }
    }

    fn remove_unfinished(&self, name: &str) -> AppResult<()> {
        if !is_unfinished(name) {
            return Err(not_ours());
        }
        match fs::remove_file(inside(&self.0, name)?) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(AppError::io(&error)),
            _ => Ok(()),
        }
    }
}

/// Whether `file` has the dates of `source` now. An original can have none, and FAT and exFAT
/// know only 1980 to 2107. One that cannot be written must not cost the other.
fn set_dates(file: &File, source: &FileStat) -> bool {
    /// FAT32 counts the changes in steps of two seconds.
    const COARSEST: Duration = Duration::from_secs(2);
    for one in [
        FileTimes::new().set_created(source.created),
        FileTimes::new().set_modified(source.modified),
    ] {
        // What counts is what the file says afterwards.
        let _ = file.set_times(one);
    }
    let is_near = |a: SystemTime, b: SystemTime| {
        let apart = a.duration_since(b).unwrap_or_else(|earlier| earlier.duration());
        apart <= COARSEST
    };
    file.metadata()
        .and_then(|found| stat_of(&found))
        .is_ok_and(|now| is_near(now.created, source.created) && is_near(now.modified, source.modified))
}

/// The name of the service that has registered `folder` or a parent of it with Windows. An
/// error is what Windows answers otherwise. Reads nothing in the folder.
fn sync_root(folder: &Path) -> Result<Option<String>, i32> {
    let path = wide(folder).map_err(|_| 0)?;
    let mut found = CF_SYNC_ROOT_PROVIDER_INFO::default();
    // SAFETY: a NUL-terminated string and a buffer of the size and kind that belongs to the
    // question. The length of the answer may be null.
    let result = unsafe {
        CfGetSyncRootInfoByPath(
            path.as_ptr(),
            CF_SYNC_ROOT_INFO_PROVIDER,
            (&raw mut found).cast(),
            size_of::<CF_SYNC_ROOT_PROVIDER_INFO>() as u32,
            ptr::null_mut(),
        )
    };
    if result < 0 {
        return Err(result);
    }
    Ok(service_name(&found.ProviderName))
}

/// Text in a field of a fixed size, which ends at the first zero.
fn service_name(field: &[u16]) -> Option<String> {
    let text = String::from_utf16_lossy(field.split(|&unit| unit == 0).next()?);
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn not_ours() -> AppError {
    AppError::new(ErrorCode::Internal, "not an unfinished copy")
}

/// Without links and other names. One out of reach, or on a drive that does not tell, keeps
/// the name it has.
fn real(folder: &Path) -> PathBuf {
    fs::canonicalize(folder)
        .or_else(|_| std::path::absolute(folder))
        .unwrap_or_else(|_| folder.to_owned())
}

/// A name with a "\", ".." or ":" would lead somewhere else.
fn inside(folder: &Path, name: &str) -> AppResult<PathBuf> {
    if !is_plain_name(name) {
        return Err(AppError::new(ErrorCode::Internal, "not a plain name"));
    }
    Ok(folder.join(name))
}

/// The same for all ways to write a path.
fn key(path: &Path) -> String {
    let text = path.to_string_lossy().to_lowercase();
    let text = match text.strip_prefix(r"\\?\unc\") {
        Some(share) => format!(r"\\{share}"),
        None => text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned(),
    };
    text.trim_end_matches('\\').to_owned()
}

/// Drive and number of a folder. `None` when it is out of reach or its drive has no numbers.
fn identity(folder: &Path) -> Option<(u32, u64)> {
    let open = OpenOptions::new()
        // Only its attributes, so that no right is missing.
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(folder)
        .ok()?;
    let mut found = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open and `found` a place for the answer.
    let ok = unsafe { GetFileInformationByHandle(open.as_raw_handle(), &raw mut found) };
    let number = u64::from(found.nFileIndexHigh) << 32 | u64::from(found.nFileIndexLow);
    (ok != 0 && number != 0).then_some((found.dwVolumeSerialNumber, number))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::process::Command;

    use super::*;

    const TEMP: &str = ".potoa-copy-0-1-0.tmp";

    fn inside(folder: &Path, other: &Path) -> bool {
        WindowsFiles.is_inside(folder, &[other.to_owned()]).unwrap()
    }

    #[test]
    fn a_folder_is_recognized_by_every_name() {
        let root = tempfile::tempdir().unwrap();
        let (photos, other) = (root.path().join("Photos"), root.path().join("Photos 2"));
        let deep = photos.join("a".repeat(120)).join("b".repeat(120)).join("바다");
        fs::create_dir_all(&deep).unwrap();
        fs::create_dir(&other).unwrap();
        assert!(deep.as_os_str().len() > 260);
        let link = root.path().join("link");
        let made = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([&link, &photos])
            .output();
        assert!(made.unwrap().status.success());
        let upper = PathBuf::from(photos.to_str().unwrap().to_uppercase());
        for folder in [
            &photos,
            &deep,
            &link,
            &upper,
            &photos.join("."),
            &other.join("../photos"),
        ] {
            assert!(inside(folder, &photos), "{folder:?}");
            // The registered one can be the link.
            assert!(inside(folder, &link), "{folder:?}");
        }
        for folder in [&other, root.path()] {
            assert!(!inside(folder, &photos), "{folder:?}");
            assert!(!inside(folder, Path::new(r"\\nobody.invalid\share")));
            assert!(!inside(folder, Path::new(r"Q:\not\there")));
        }
        let missing = WindowsFiles.is_inside(&root.path().join("none"), &[]);
        assert_eq!(missing.unwrap_err().code, ErrorCode::FileMissing);
    }

    #[test]
    fn nothing_is_overwritten_or_left_outside() {
        let root = tempfile::tempdir().unwrap();
        let photo = root.path().join("photo.jpg");
        fs::write(&photo, "a photo").unwrap();
        assert!(WindowsFiles.make_folder(root.path(), "out").unwrap());
        assert!(!WindowsFiles.make_folder(root.path(), "OUT").unwrap());
        assert!(WindowsFiles.make_folder(root.path(), "none").unwrap());
        WindowsFiles
            .remove_empty_folder(&root.path().join("none"))
            .unwrap();
        assert!(WindowsFiles.remove_empty_folder(root.path()).is_err());
        assert!(WindowsFiles.remove_empty_folder(&photo).is_err());
        assert!(!WindowsFiles.make_folder(root.path(), "photo.jpg").unwrap());
        assert!(WindowsFiles.make_folder(root.path(), r"..\up").is_err());
        let path = root.path().join("out");
        let folder = CopyFiles::open_folder(&WindowsFiles, &path).unwrap().unwrap();

        let hash = folder.copy_in(&photo, TEMP).unwrap();
        assert!(matches!(folder.copy_in(&photo, TEMP), Err(CopyError::Folder(_))));
        assert_eq!(folder.sha256(TEMP).unwrap(), Some(hash.hash));
        fs::write(path.join("a.jpg"), "mine").unwrap();
        assert!(!folder.rename(TEMP, "A.jpg").unwrap());
        assert!(folder.rename(TEMP, "b.jpg").unwrap());
        assert_eq!(fs::read(path.join("a.jpg")).unwrap(), b"mine");
        assert_eq!(folder.sha256(TEMP).unwrap(), None);

        // Only between its own files, and never by a path.
        assert!(folder.rename("a.jpg", "c.jpg").is_err());
        assert!(folder.rename(r"..\photo.jpg", TEMP).is_err());
        assert!(folder.remove_unfinished("a.jpg").is_err());
        assert!(folder.remove_unfinished(r".potoa-copy-\..\a.jpg").is_err());
        assert!(folder.copy_in(&photo, "c.jpg").is_err());
        assert!(matches!(
            folder.copy_in(&root.path().join("gone.jpg"), TEMP),
            Err(CopyError::Source(error)) if error.code == ErrorCode::FileMissing
        ));
        assert!(!folder.has(TEMP).unwrap());
        assert_eq!(fs::read(&photo).unwrap(), b"a photo");
    }

    #[test]
    fn a_photo_is_not_read_while_somebody_writes_to_it() {
        let root = tempfile::tempdir().unwrap();
        let photo = root.path().join("photo.jpg");
        fs::write(&photo, "a photo").unwrap();
        let folder = CopyFiles::open_folder(&WindowsFiles, root.path())
            .unwrap()
            .unwrap();
        let writer = File::options().append(true).open(&photo).unwrap();
        assert!(matches!(
            folder.copy_in(&photo, TEMP),
            Err(CopyError::Source(error)) if error.code == ErrorCode::FileInUse
        ));
        drop(writer);
        let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let times = FileTimes::new().set_created(old).set_modified(old);
        File::options()
            .write(true)
            .open(&photo)
            .unwrap()
            .set_times(times)
            .unwrap();
        folder.copy_in(&photo, TEMP).unwrap();
        let copy = fs::metadata(root.path().join(TEMP)).unwrap();
        assert_eq!((copy.created().unwrap(), copy.modified().unwrap()), (old, old));
    }

    #[test]
    fn dates_that_cannot_be_written_do_not_cost_the_copy() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("a.jpg");
        let file = File::create(&path).unwrap();
        let good = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        // 1601, which is how Windows says that there is no date.
        let none = SystemTime::UNIX_EPOCH - Duration::from_secs(11_644_473_600);
        let source = |created, modified| FileStat {
            size: 0,
            modified,
            created,
            read_only: false,
            cloud_only: false,
        };
        assert!(set_dates(&file, &source(good, good)));
        assert!(!set_dates(&file, &source(none, good + Duration::from_secs(60))));
        let now = file.metadata().unwrap().modified().unwrap();
        assert_eq!(now, good + Duration::from_secs(60));
        assert!(!set_dates(&file, &source(good, none)));
        // NTFS takes dates before 1980.
        assert!(set_dates(&file, &source(SystemTime::UNIX_EPOCH, good)));
    }

    #[test]
    fn a_folder_that_no_service_registered_is_not_known_to_be_uploaded() {
        let root = tempfile::tempdir().unwrap();
        for folder in [
            root.path(),
            &root.path().join("not/there"),
            Path::new(r"Q:\not\there"),
        ] {
            assert_eq!(WindowsFiles.sync_service(folder), None);
        }
        // "Not under a sync root", or "invalid function" on a drive without any. Not "not
        // found": Windows understands the form of the path.
        let real = fs::canonicalize(root.path()).unwrap();
        let error = sync_root(&real).unwrap_err() as u32;
        assert!([0x8007_0186, 0x8007_0001].contains(&error), "{error:x}");
        assert_eq!(sync_root(&real.join("none")).unwrap_err() as u32, 0x8007_0002);
        let field = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0; 4]).collect() };
        assert_eq!(service_name(&field("OneDrive")).as_deref(), Some("OneDrive"));
        assert_eq!(service_name(&field(" ")), None);
    }

    #[test]
    fn there_is_a_desktop() {
        assert!(WindowsFiles.desktop().unwrap().is_absolute());
    }
}
