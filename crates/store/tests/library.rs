//! Files come, go, move and change; photos and decisions stay.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod common;

use common::{Library, NOW, file, names, open, value};
use potoa_core::{ErrorCode, date::DateSource, ids::PhotoId, search::SearchQuery};
use potoa_store::{
    edits,
    library::{self, ProblemStage, SkipReason, Stamp},
    photos, search, tags,
};

const X_NAME: &str = "account-1650000000000000000-01";

fn visible(library: &Library) -> u32 {
    library.read(|db| search::count(db, &SearchQuery::default()))
}

fn set_missing(library: &Library, path: &str) {
    library.write(|db| {
        let id = library::known_files(db)?[&library::path_key(path)].id;
        library::set_present(db, &[id], false, NOW)
    });
}

/// A photo with a human answer.
fn decided(library: &Library, photo: PhotoId) {
    let tag = library.tag("kind");
    library.write(|db| tags::answer(db, &[photo], tag.id, Some(value(&tag, "document"))));
}

fn is_decided(library: &Library, photo: PhotoId) -> bool {
    let states = library.read(|db| photos::tag_states(db, photo));
    states[0].state == potoa_core::tag::TagState::Human
}

#[test]
fn two_copies_are_one_photo() {
    let library = open();
    let folder = library.add_folder("C:\\p");
    let first = library.import("C:\\p\\b.jpg", "a");
    let second = library.import("C:\\p\\a.jpg", "a");
    assert_eq!(first, second);
    assert_eq!(library.read(|db| photos::files(db, first)).len(), 2);
    set_missing(&library, "C:\\p\\a.jpg");
    assert_eq!(visible(&library), 1);
    set_missing(&library, "C:\\p\\b.jpg");
    assert_eq!(visible(&library), 0);
    let counts = library.read(|db| library::folder_counts(db, folder));
    assert_eq!((counts.photos, counts.missing), (0, 2));
}

#[test]
fn a_renamed_file_keeps_what_its_old_name_said() {
    let library = open();
    library.add_folder("C:\\p");
    let photo = library.import(&format!("C:\\p\\{X_NAME}.jpg"), "a");
    let date = library.read(|db| photos::get(db, photo)).date;
    assert!(date.is_some());

    set_missing(&library, &format!("C:\\p\\{X_NAME}.jpg"));
    assert_eq!(library.import("C:\\p\\new\\holiday.jpg", "a"), photo);
    assert_eq!(library.read(|db| photos::get(db, photo)).date, date);
    assert_eq!(library.read(|db| photos::accounts(db, photo)), ["account"]);
    let files = library.read(|db| photos::files(db, photo));
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "C:\\p\\new\\holiday.jpg");
}

#[test]
fn an_edit_with_the_same_capture_time_keeps_decisions() {
    let library = open();
    library.add_folder("C:\\p");
    let mut before = file("C:\\p\\a.jpg", "a");
    before.metadata.captured = Some("2023-05-01T10:00:00".parse().unwrap());
    let old = library.put(before.clone());
    decided(&library, old);

    let mut edited = file("C:\\p\\a.jpg", "edited");
    edited.metadata.captured = before.metadata.captured;
    let new = library.put(edited);
    assert_ne!(new, old);
    assert!(is_decided(&library, new));
    assert_eq!(visible(&library), 1);
    assert_eq!(library.read(edits::questions), []);

    // Another moment: another photo.
    let mut other = file("C:\\p\\a.jpg", "other");
    other.metadata.captured = Some("2024-05-01T10:00:00".parse().unwrap());
    let other = library.put(other);
    assert!(!is_decided(&library, other));
    assert_eq!(library.read(edits::questions), []);
}

#[test]
fn an_edit_without_evidence_is_asked_about_once() {
    for (answer, moves) in [(Some(true), true), (Some(false), false), (None, false)] {
        let library = open();
        library.add_folder("C:\\p");
        let old = library.import("C:\\p\\a.jpg", "a");
        decided(&library, old);
        let new = library.import("C:\\p\\a.jpg", "edited");
        assert!(!is_decided(&library, new));
        assert_eq!(library.read(edits::questions), [(old, new)]);
        library.write(|db| edits::answer(db, old, new, answer));
        assert_eq!(library.read(edits::questions), []);
        assert_eq!(is_decided(&library, new), moves);
    }

    // The same post is the same photo. Without decisions there is nothing to ask.
    let library = open();
    library.add_folder("C:\\p");
    let path = format!("C:\\p\\{X_NAME}.jpg");
    let old = library.import(&path, "a");
    decided(&library, old);
    let new = library.import(&path, "edited");
    assert!(is_decided(&library, new));
    library.import("C:\\p\\b.jpg", "b");
    library.import("C:\\p\\b.jpg", "b edited");
    assert_eq!(library.read(edits::questions), []);
}

#[test]
fn files_belong_to_the_innermost_folder() {
    let library = open();
    let outer = library.add_folder("C:\\p");
    library.import("C:\\p\\trip\\a.jpg", "a");
    library.import("C:\\p\\trip 2\\b.jpg", "b");
    let inner = library.add_folder("C:\\p\\trip");
    let photos = |folder| library.read(|db| library::folder_counts(db, folder)).photos;
    assert_eq!((photos(outer), photos(inner)), (1, 1));

    library.write(|db| library::remove_folder(db, inner, NOW));
    assert_eq!((photos(outer), visible(&library)), (2, 2));
    library.write(|db| library::remove_folder(db, outer, NOW));
    assert_eq!(visible(&library), 0);
    library.add_folder("C:\\p\\trip");
    assert_eq!(visible(&library), 1);
}

#[test]
fn problems_are_kept_with_the_state_of_the_file() {
    let library = open();
    library.add_folder("C:\\p");
    let photo = library.import("C:\\p\\a.jpg", "a");
    let stamp = Stamp {
        size: 5,
        modified_ns: 6,
    };
    let unreadable = |code| library.write(|db| library::put_unreadable(db, "C:\\p\\a.jpg", stamp, code, NOW));
    unreadable(ErrorCode::FileInUse);
    assert_eq!(visible(&library), 1);
    unreadable(ErrorCode::FileCorrupt);
    assert_eq!(visible(&library), 0);
    let known = library.read(library::read_problems)["c:\\p\\a.jpg"];
    assert_eq!((known.stamp, known.is_broken), (stamp, true));
    let problems = library.read(library::problems);
    assert_eq!((problems.len(), problems[0].code), (1, ErrorCode::FileCorrupt));

    library.write(|db| {
        library::put_problem(
            db,
            "C:\\p\\a.jpg",
            stamp,
            Some(photo),
            ProblemStage::Decode,
            ErrorCode::FileCorrupt,
        )
    });
    assert_eq!(library.read(library::problems).len(), 1, "one line for each file");
    library.write(|db| library::forget_problems(db, &[]));
    assert_eq!(library.read(library::problems), []);
}

#[test]
fn impossible_dates_do_not_count() {
    let library = open();
    library.add_folder("C:\\p");
    for captured in ["2031-01-01T10:00:00", "2026-12-04", "1899-12-31T23:59:59"] {
        let mut wrong = file("C:\\p\\IMG_20230501_101010.jpg", captured);
        wrong.metadata.captured = Some(captured.parse().unwrap());
        let photo = library.put(wrong);
        let date = library.read(|db| photos::get(db, photo)).date.unwrap();
        assert_eq!(date.source, DateSource::FileName, "{captured}");
    }
    let mut old = file("C:\\p\\scan.jpg", "scan");
    old.metadata.captured = Some("1900-01-01".parse().unwrap());
    let photo = library.put(old);
    assert!(library.read(|db| photos::get(db, photo)).date.is_some());
}

#[test]
fn names_from_older_rules_are_parsed_again() {
    let library = open();
    library.add_folder("C:\\p");
    let photo = library.import(&format!("C:\\p\\{X_NAME}.jpg"), "a");
    library.write(|db| {
        db.execute("UPDATE photo_file SET rules_version = 0, account = NULL, name_date_start = NULL, name_date_precision = NULL, name_date_source = NULL", [])?;
        library::parse_old_names(db, &names())
    });
    assert_eq!(library.read(|db| photos::accounts(db, photo)), ["account"]);
}

#[test]
fn a_scan_replaces_the_skipped_counts() {
    let library = open();
    let folder = library.add_folder("C:\\p");
    library.write(|db| library::set_disconnected(db, folder));
    assert!(!library.read(library::folders)[0].connected);
    for files in [3, 5] {
        let skipped = [((SkipReason::Unsupported, "gif".to_owned()), files)].into();
        library.write(|db| library::finish_scan(db, folder, &skipped));
        assert_eq!(library.read(|db| library::skipped(db, folder)), skipped);
    }
    assert!(library.read(library::folders)[0].connected);
}
