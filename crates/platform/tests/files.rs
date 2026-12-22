use std::{fs, os::windows::fs::OpenOptionsExt, time::Duration};

use potoa_core::{ErrorCode, ports::FileSystem};
use potoa_platform::WindowsFiles;

#[test]
fn replacing_keeps_the_creation_time_and_the_old_file() {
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
    assert_eq!(fs::read_to_string(&backup).unwrap(), "old");
    assert_eq!(fs::read_dir(&deep).unwrap().count(), 2);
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

#[test]
fn stat_sees_size_times_and_attributes() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("사진.jpg");
    fs::write(&file, "12345").unwrap();
    let set = |attribute: &str| {
        let done = std::process::Command::new("attrib")
            .arg(attribute)
            .arg(&file)
            .status();
        assert!(done.unwrap().success());
        WindowsFiles.stat(&file).unwrap()
    };
    let plain = WindowsFiles.stat(&file).unwrap();
    assert_eq!((plain.size, plain.read_only, plain.cloud_only), (5, false, false));
    assert_eq!(plain.modified, fs::metadata(&file).unwrap().modified().unwrap());
    assert!(set("+R").read_only);
    assert!(!set("-R").read_only);
    // The attribute of files that are not on this PC. Real placeholders need OneDrive.
    assert!(set("+O").cloud_only);

    let code = |path: &std::path::Path| WindowsFiles.stat(path).unwrap_err().code;
    assert_eq!(code(&folder.path().join("none.jpg")), ErrorCode::FileMissing);
    assert_eq!(code(folder.path()), ErrorCode::FileMissing);
}

#[test]
fn hashes_and_free_space() {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("a");
    fs::write(&file, "abc").unwrap();
    assert_eq!(
        WindowsFiles.sha256(&file).unwrap(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(WindowsFiles.free_space(folder.path()).unwrap() > 0);
    assert!(WindowsFiles.free_space(&folder.path().join("none")).is_err());
}

#[test]
fn the_pc_can_be_kept_awake() {
    use potoa_core::ports::Power;
    let guard = potoa_platform::WindowsPower.stay_awake().unwrap();
    std::thread::spawn(move || drop(guard)).join().unwrap();
}
