#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{fs, path::Path};

use potoa_core::ErrorCode;
use potoa_store::{Store, backup, settings};

fn damage(path: &Path) {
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
    assert_eq!(store.read(|db| settings::get::<i32>(db, "answer")).unwrap(), None);
    assert_eq!(kept(folder.path()), 1);
    store.write(|db| settings::set(db, "answer", &7)).unwrap();
    drop(store);

    // Only once.
    let store = Store::open(&path).unwrap();
    assert_eq!(
        store.read(|db| settings::get::<i32>(db, "answer")).unwrap(),
        Some(7)
    );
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
    backup::make_if_due(&store).unwrap();
    assert_eq!(backup::list(&path).unwrap().len(), 1, "one a day");
    drop(store);

    damage(&path);

    backup::restore_at_next_start(&path).unwrap();
    let store = Store::open(&path).unwrap();
    assert_eq!(
        store.read(|db| settings::get::<i32>(db, "answer")).unwrap(),
        Some(42)
    );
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
    fs::create_dir(folder.path().join("backups")).unwrap();
    for made_at in 1..=4 {
        fs::write(folder.path().join(format!("backups/potoa-{made_at}.db")), "").unwrap();
    }
    backup::make_if_due(&store).unwrap();
    let kept = backup::list(&path).unwrap();
    assert_eq!(kept.len(), 3);
    assert_eq!((kept[1].made_at, kept[2].made_at), (4, 3));
}
