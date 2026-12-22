#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod common;

use std::{fs, path::Path};

use potoa_core::ErrorCode;
use potoa_store::{
    Store, backup,
    edits::Arrivals,
    library,
    settings::{self, Stored},
};

fn add_photo(store: &Store) {
    store
        .write(|db| {
            library::add_folder(db, r"C:\photos", common::NOW)?;
            let file = common::file(r"C:\photos\1.jpg", "1");
            library::put_file(db, &file, &common::names(), &mut Arrivals::default())
        })
        .unwrap();
}

fn answer(store: &Store) -> Stored<i32> {
    store.read(|db| settings::get(db, "answer")).unwrap()
}

fn damage(path: &Path) {
    // The log can hold all of the pages below: move them into the file.
    let database = rusqlite::Connection::open(path).unwrap();
    database
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))
        .unwrap();
    drop(database);
    // Pages after the first: the file still looks like a database.
    let mut bytes = fs::read(path).unwrap();
    bytes[8192..40_960].fill(0xAB);
    fs::write(path, bytes).unwrap();
    let error: potoa_core::AppError = Store::open(path).err().unwrap().into();
    assert_eq!(error.code, ErrorCode::DatabaseDamaged);
}

/// Damaged files that were set aside, without their logs.
fn kept(folder: &Path) -> usize {
    let names = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap());
    names
        .filter(|name| name.contains("damaged") && !name.contains("-wal") && !name.contains("-shm"))
        .count()
}

#[test]
fn a_damaged_database_without_a_backup_makes_room_for_a_new_one() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("potoa.db");
    let store = Store::open(&path).unwrap();
    store.write(|db| settings::set(db, "answer", &42)).unwrap();
    let refused = backup::start_new_at_next_start(&path).unwrap_err();
    assert_eq!(refused.code, ErrorCode::InvalidInput, "it works");
    drop(store);

    damage(&path);
    let damaged = fs::read(&path).unwrap();
    backup::start_new_at_next_start(&path).unwrap();
    assert_eq!(
        fs::read(&path).unwrap(),
        damaged,
        "nothing happens before the next start"
    );
    let store = Store::open(&path).unwrap();
    assert_eq!(answer(&store), Stored::Nothing);
    assert_eq!(kept(folder.path()), 1);
    store.write(|db| settings::set(db, "answer", &7)).unwrap();
    drop(store);

    // Only once.
    let store = Store::open(&path).unwrap();
    assert_eq!(answer(&store), Stored::Value(7));
    assert_eq!(kept(folder.path()), 1);
}

#[test]
fn a_file_that_is_no_database_can_be_replaced_too() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("potoa.db");
    fs::write(&path, "no database ".repeat(1000)).unwrap();
    assert!(Store::open(&path).is_err());
    backup::start_new_at_next_start(&path).unwrap();
    Store::open(&path).unwrap();
    assert_eq!(kept(folder.path()), 1);
}

#[test]
fn a_damaged_database_is_replaced_by_the_backup_and_kept() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("potoa.db");
    let store = Store::open(&path).unwrap();
    store.write(|db| settings::set(db, "answer", &42)).unwrap();
    backup::make_if_due(&store).unwrap();
    assert!(backup::list(&path).unwrap().is_empty(), "nothing worth a copy");
    add_photo(&store);
    backup::make_if_due(&store).unwrap();
    backup::make_if_due(&store).unwrap();
    assert_eq!(backup::list(&path).unwrap().len(), 1, "one a day");
    drop(store);

    damage(&path);

    backup::restore_at_next_start(&path).unwrap();
    let store = Store::open(&path).unwrap();
    assert_eq!(answer(&store), Stored::Value(42));
    assert_eq!(kept(folder.path()), 1);
    drop(store);
    Store::open(&path).unwrap();
}

#[test]
fn old_backups_go_and_none_means_nothing_to_restore() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("potoa.db");
    assert_eq!(
        backup::restore_at_next_start(&path).unwrap_err().code,
        ErrorCode::NotFound
    );
    let store = Store::open(&path).unwrap();
    add_photo(&store);
    fs::create_dir(folder.path().join("backups")).unwrap();
    const DAY: i64 = 24 * 60 * 60 * 1000;
    for made_at in [DAY, 2 * DAY, 3 * DAY, 4 * DAY] {
        fs::write(folder.path().join(format!("backups/potoa-{made_at}.db")), "").unwrap();
    }
    backup::make_if_due(&store).unwrap();
    let kept = backup::list(&path).unwrap();
    assert_eq!(kept.len(), 3);
    assert_eq!((kept[1].made_at, kept[2].made_at), (4 * DAY, 3 * DAY));
}

/// A library with one of each copy the app makes, all with logs.
fn with_copies(folder: &Path) -> (Store, Vec<String>) {
    let store = Store::open(&folder.join("potoa.db")).unwrap();
    fs::create_dir(folder.join("backups")).unwrap();
    let ours = [
        "potoa.before-v2.db",
        "potoa.before-v13.db-wal",
        "potoa.db.damaged-1700000000000",
        "potoa.db.damaged-1700000000000-wal",
        "potoa.db.damaged-1700000000000-shm",
        "potoa.db.restoring",
        "backups/potoa-1700000000000.db",
        // The clock was wrong when this was made.
        "backups/potoa-9900000000000.db",
        "backups/unfinished.tmp-journal",
    ];
    for name in ours {
        fs::write(folder.join(name), "faces").unwrap();
    }
    (store, ours.map(str::to_owned).to_vec())
}

#[test]
fn the_only_copy_is_the_new_one_and_files_of_others_stay() {
    let folder = tempfile::tempdir().unwrap();
    let (store, ours) = with_copies(folder.path());
    let others = [
        "potoa.before-v2.db.bak",
        "potoa.before-vacation.db",
        "potoa.db.damaged-",
        "potoa.db.damaged-1-copy",
        "potoa.db.damaged-+1",
        "my potoa.db.damaged-1",
        "backups/potoa-01.db",
        "backups/potoa-1 (2).db",
        "backups/notes.txt",
    ];
    for name in others {
        fs::write(folder.path().join(name), "not ours").unwrap();
    }
    fs::create_dir(folder.path().join("potoa.db.damaged-5")).unwrap();
    assert!(backup::has_damaged(&store).unwrap());
    assert!(backup::make_only(&store).unwrap().is_empty());
    assert!(!backup::has_damaged(&store).unwrap());
    for name in ours {
        assert!(!folder.path().join(&name).exists(), "{name}");
    }
    for name in others {
        assert!(folder.path().join(name).exists(), "{name}");
    }
    assert!(folder.path().join("potoa.db.damaged-5").exists());
    let backups = backup::list(&folder.path().join("potoa.db")).unwrap();
    assert_eq!(backups.len(), 1);
    assert_ne!(backups[0].made_at, 9_900_000_000_000);
}

#[cfg(windows)]
#[test]
fn a_copy_that_is_in_use_is_named_and_goes_the_next_time() {
    use std::os::windows::fs::OpenOptionsExt;

    let folder = tempfile::tempdir().unwrap();
    let (store, ours) = with_copies(folder.path());
    let held = folder.path().join(&ours[2]);
    let open = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&held)
        .unwrap();
    let left = backup::make_only(&store).unwrap();
    assert!(left.iter().eq([&held]), "{left:?}");
    assert!(!folder.path().join(&ours[0]).exists(), "the others are gone");
    drop(open);
    assert!(backup::make_only(&store).unwrap().is_empty());
    assert!(!held.exists());
}

#[test]
fn copies_after_saves_do_not_push_out_older_days() {
    const HOUR: i64 = 60 * 60 * 1000;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("potoa.db");
    let store = Store::open(&path).unwrap();
    backup::make_now(&store).unwrap();
    let now = backup::list(&path).unwrap()[0].made_at;
    let copy = |hours: i64| {
        folder
            .path()
            .join(format!("backups/potoa-{}.db", now - hours * HOUR))
    };
    // The last two are of one day, whatever the hour is now.
    let since_midnight = now % (24 * HOUR) / HOUR;
    let older = [since_midnight + 49, since_midnight + 2, since_midnight + 1];
    for hours in older {
        fs::copy(copy(0), copy(hours)).unwrap();
    }
    fs::remove_file(copy(0)).unwrap();
    for _ in 0..3 {
        // Two copies in one millisecond would be one.
        std::thread::sleep(std::time::Duration::from_millis(5));
        backup::make_now(&store).unwrap();
    }
    let ages: Vec<_> = backup::list(&path).unwrap();
    let ages: Vec<_> = ages.iter().map(|copy| (now - copy.made_at) / HOUR).collect();
    assert_eq!(ages, [0, older[2], older[0]]);
}

#[test]
fn the_newest_healthy_backup_is_used_and_without_one_nothing_moves() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("potoa.db");
    let store = Store::open(&path).unwrap();
    add_photo(&store);
    store.write(|db| settings::set(db, "answer", &42)).unwrap();
    backup::make_now(&store).unwrap();
    let good = backup::list(&path).unwrap()[0];
    let refused = backup::restore_at_next_start(&path).unwrap_err();
    assert_eq!(refused.code, ErrorCode::InvalidInput, "it works");
    drop(store);

    let file = |made_at: i64| folder.path().join(format!("backups/potoa-{made_at}.db"));
    let newer = good.made_at + 1000;
    let mut bytes = fs::read(file(good.made_at)).unwrap();
    bytes[8192..40_960].fill(0xAB);
    fs::write(file(newer), &bytes).unwrap();
    damage(&path);
    assert_eq!(backup::list(&path).unwrap().len(), 2);
    assert_eq!(backup::list_healthy(&path).unwrap(), [good]);
    backup::restore_at_next_start(&path).unwrap();
    let store = Store::open(&path).unwrap();
    assert_eq!(answer(&store), Stored::Value(42));
    assert_eq!(kept(folder.path()), 1);
    drop(store);

    // The last good one went bad after it was chosen.
    damage(&path);
    backup::restore_at_next_start(&path).unwrap();
    fs::write(file(good.made_at), &bytes).unwrap();
    let error: potoa_core::AppError = Store::open(&path).err().unwrap().into();
    assert_eq!(error.code, ErrorCode::DatabaseDamaged);
    assert_eq!(kept(folder.path()), 1, "the database is still in its place");
    let refused = backup::restore_at_next_start(&path).unwrap_err();
    assert_eq!(refused.code, ErrorCode::NotFound);
}

#[test]
fn a_database_of_a_newer_version_is_told_apart_and_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("potoa.db");
    drop(Store::open(&path).unwrap());
    let database = rusqlite::Connection::open(&path).unwrap();
    database.pragma_update(None, "user_version", 9999).unwrap();
    drop(database);
    let error: potoa_core::AppError = Store::open(&path).err().unwrap().into();
    assert_eq!(error.code, ErrorCode::DatabaseTooNew);
    let refused = backup::start_new_at_next_start(&path).unwrap_err();
    assert_eq!(refused.code, ErrorCode::InvalidInput, "it is not damaged");
}
