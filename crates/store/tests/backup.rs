use std::fs;

use potoa_core::ErrorCode;
use potoa_store::{Store, backup, settings};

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

    // Pages after the first: the file still looks like a database.
    let mut bytes = fs::read(&path).unwrap();
    bytes[8192..40_960].fill(0xAB);
    fs::write(&path, bytes).unwrap();
    let error: potoa_core::AppError = Store::open(&path).err().unwrap().into();
    assert_eq!(error.code, ErrorCode::DatabaseDamaged);

    backup::restore_at_next_start(&path).unwrap();
    let store = Store::open(&path).unwrap();
    assert_eq!(
        store.read(|db| settings::get::<i32>(db, "answer")).unwrap(),
        Some(42)
    );
    let damaged = fs::read_dir(folder.path())
        .unwrap()
        .filter(|entry| {
            entry
                .as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .contains("damaged")
        })
        .count();
    assert_eq!(damaged, 1);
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
