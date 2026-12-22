use std::{fs, os::windows::fs::OpenOptionsExt, time::Duration};

use potoa_core::{ErrorCode, ports::FileSystem};
use potoa_platform::WindowsFiles;

#[test]
fn replacing_keeps_the_creation_time_and_leaves_no_files() {
    let folder = tempfile::tempdir().unwrap();
    // Longer than MAX_PATH, with Korean names.
    let deep = folder.path().join("가".repeat(120)).join("나".repeat(120));
    fs::create_dir_all(&deep).unwrap();
    let [original, new, backup] = ["사진.jpg", "new.tmp", "old.bak"].map(|name| deep.join(name));
    fs::write(&original, "old").unwrap();
    let created = fs::metadata(&original).unwrap().created().unwrap();
    std::thread::sleep(Duration::from_millis(50));
    fs::write(&new, "new").unwrap();

    WindowsFiles.replace(&original, &new, &backup).unwrap();

    assert_eq!(fs::read_to_string(&original).unwrap(), "new");
    assert_eq!(fs::metadata(&original).unwrap().created().unwrap(), created);
    assert_eq!(fs::read_dir(&deep).unwrap().count(), 1);
}

#[test]
fn a_file_in_use_stays_as_it_was() {
    const SHARE_READ: u32 = 1;
    let folder = tempfile::tempdir().unwrap();
    let [original, new, backup] = ["a.jpg", "a.tmp", "a.bak"].map(|name| folder.path().join(name));
    fs::write(&original, "old").unwrap();
    fs::write(&new, "new").unwrap();
    let busy = fs::OpenOptions::new()
        .read(true)
        .share_mode(SHARE_READ)
        .open(&original)
        .unwrap();
    let error = WindowsFiles.replace(&original, &new, &backup).unwrap_err();
    drop(busy);
    assert_eq!(error.code, ErrorCode::FileInUse);
    assert_eq!(fs::read_to_string(&original).unwrap(), "old");
}

#[test]
fn moving_never_overwrites() {
    let folder = tempfile::tempdir().unwrap();
    let [from, to] = ["a", "b"].map(|name| folder.path().join(name));
    fs::write(&from, "a").unwrap();
    fs::write(&to, "b").unwrap();
    assert!(WindowsFiles.move_new(&from, &to).is_err());
    assert_eq!(fs::read_to_string(&to).unwrap(), "b");
}
