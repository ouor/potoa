//! Commands of the library: folders, search, tags, dates and review, with fake files.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod library_app;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

use library_app::App;
use potoa_core::{
    ErrorCode,
    criteria::{TagDefinition, ValueDefinition},
    date::{DateSource, PartialDate},
    save::SaveOptions,
    search::{DateCondition, SearchQuery, UnsureMode},
    tag::{TagKind, TagScope, TagState},
};
use potoa_engine::{
    library::PairAnswer,
    people::FaceStage,
    review::{ReviewList, ReviewSubmission, WrongPhoto},
    save::SaveTarget,
    search::{Condition, Doubt, SectionKind, SuggestionTarget},
    system::Theme,
    tags::{Applied, DraftOutcome},
};

fn date(text: &str) -> PartialDate {
    text.parse().unwrap()
}

fn dates(from: &str, to: &str) -> SearchQuery {
    SearchQuery {
        dates: vec![DateCondition::Range {
            from: date(from),
            to: date(to),
        }],
        ..SearchQuery::default()
    }
}

#[test]
fn an_import_reads_photos_and_a_second_look_reads_nothing() {
    let app = App::new();
    app.file("a.jpg", "hash=a");
    app.file("sub/b.PNG", "hash=b");
    app.file("sub/copy of a.jpg", "hash=a");
    app.file("sub/clip.mp4", "");
    app.file("sub/desktop.ini", "");
    app.file(".potoa-1-2.tmp.jpg", "hash=c");
    app.file("away.jpg", "hash=d\ncloud");
    app.file("broken.jpg", "error=fileCorrupt");
    app.engine.back_up().unwrap();
    assert!(
        !app.folder.path().join("backups").exists(),
        "nothing worth a copy"
    );
    assert_eq!(app.add(&app.photos()), 4);
    let backups = fs::read_dir(app.folder.path().join("backups"));
    assert_eq!(backups.unwrap().count(), 1, "the first import is worth one");

    let folder = &app.engine.list_folders().unwrap()[0];
    assert_eq!((folder.photos, folder.missing, folder.cloud_only), (2, 0, 1));
    assert_eq!(folder.skipped.len(), 1);
    assert_eq!(
        (folder.skipped[0].extension.as_str(), folder.skipped[0].files),
        ("mp4", 1)
    );
    let problems = app.engine.list_problem_files().unwrap();
    assert_eq!((problems.len(), problems[0].code), (1, ErrorCode::FileCorrupt));
    assert_eq!(app.rescan(), 0);

    // A repaired file, and a broken one on request.
    app.engine.retry_problem_files(vec![]).unwrap();
    assert_eq!(app.settle(), 1);
    app.file("broken.jpg", "hash=repaired");
    assert_eq!(app.rescan(), 1);
    assert_eq!(app.engine.list_problem_files().unwrap(), []);
    assert_eq!(app.all().photos.len(), 3);
}

#[test]
fn a_photo_that_could_not_be_read_for_a_moment_comes_by_itself() {
    let app = App::new();
    app.file("in use.jpg", "error=fileInUse");
    app.file("slow.jpg", "hash=slow");
    app.add(&app.photos());
    assert_eq!(app.all().photos.len(), 1);

    // It changed, and the disk is too slow to read it: the photo stays.
    app.file("slow.jpg", "error=fileTimeout");
    assert_eq!(app.rescan(), 2);
    assert_eq!(app.all().photos.len(), 1);
    assert_eq!(app.engine.list_problem_files().unwrap().len(), 2);
    assert_eq!(app.rescan(), 2, "both are tried again");

    // The same file as before.
    let path = app.photos().join("in use.jpg");
    let time = fs::metadata(&path).unwrap().modified().unwrap();
    app.file("in use.jpg", "hash=1234567890");
    let file = fs::File::options().write(true).open(&path).unwrap();
    file.set_modified(time).unwrap();
    drop(file);
    app.file("slow.jpg", "hash=slow");
    assert_eq!(app.rescan(), 2);
    assert_eq!(app.engine.list_problem_files().unwrap(), []);
    assert_eq!(app.all().photos.len(), 2);
    assert_eq!(app.rescan(), 0);
}

#[test]
fn a_full_disk_stops_the_import_and_is_no_problem_of_the_photo() {
    let app = App::new();
    app.file("a.jpg", "error=diskFull");
    app.engine.add_folder(app.photos()).unwrap();
    let start = Instant::now();
    while app.engine.get_jobs().unwrap().jobs[0].problem != Some(ErrorCode::DiskFull) {
        assert!(start.elapsed() < Duration::from_secs(60));
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app.engine.list_problem_files().unwrap(), []);
}

#[test]
fn what_is_asked_for_during_an_import_is_not_forgotten() {
    let app = App::new();
    app.file("broken.jpg", "error=fileCorrupt");
    app.add(&app.photos());

    app.file("a.jpg", "hash=a");
    let held = app.disk.hold();
    app.engine.rescan().unwrap();
    let start = Instant::now();
    // The folders were looked through, and the first photo waits.
    while app.engine.get_jobs().unwrap().jobs[0].total.is_none() {
        assert!(start.elapsed() < Duration::from_secs(60));
        thread::sleep(Duration::from_millis(10));
    }
    app.file("b.jpg", "hash=b");
    app.engine.retry_problem_files(vec![]).unwrap();
    drop(held);
    assert_eq!(app.settle(), 3);
    assert_eq!(app.all().photos.len(), 2);
    assert_eq!(app.engine.list_problem_files().unwrap().len(), 1);
}

#[cfg(windows)]
#[test]
fn a_folder_that_cannot_be_opened_is_counted() {
    let app = App::new();
    app.file("secret/a.jpg", "hash=a");
    app.file("b.jpg", "hash=b");
    app.add(&app.photos());
    let secret = app.photos().join("secret");
    let everyone = |arguments: &[&str]| {
        let done = Command::new("icacls").arg(&secret).args(arguments).output();
        assert!(done.unwrap().status.success());
    };
    everyone(&["/deny", "*S-1-1-0:(RD)"]);
    app.rescan();
    everyone(&["/remove:d", "*S-1-1-0"]);
    let folder = &app.engine.list_folders().unwrap()[0];
    assert_eq!((folder.unreadable_folders, folder.unreadable_files), (1, 0));
    assert_eq!(app.all().photos.len(), 2, "nothing is known, so nothing is gone");
    app.rescan();
    assert_eq!(app.engine.list_folders().unwrap()[0].unreadable_folders, 0);
}

#[test]
fn an_original_that_a_lost_save_left_behind_is_not_forgotten() {
    let app = App::new();
    app.file("sub/.potoa-7-1.sea.jpg.bak", "hash=a");
    app.file("both.jpg", "hash=new");
    app.file(".potoa-7-2.both.jpg.bak", "hash=old");
    app.file(".potoa-7-3.bak", "hash=nameless");
    app.add(&app.photos());
    assert!(app.photos().join("sub/sea.jpg").is_file());
    app.photo_at("sub/sea.jpg");
    assert_eq!(app.all().photos.len(), 2);
    let problems = app.engine.list_problem_files().unwrap();
    assert_eq!(problems.len(), 2);
    assert!(problems.iter().all(|file| file.code == ErrorCode::OriginalLeft));

    // Only files on the list can be shown by their path.
    let path = |name: &str| app.photos().join(name);
    app.engine.show_problem_file(problems[0].path.clone()).unwrap();
    assert_eq!(app.disk.take_shown(), [Path::new(&problems[0].path)]);
    let other = path("sub/sea.jpg").to_str().unwrap().to_owned();
    let refused = app.engine.show_problem_file(other).unwrap_err();
    assert_eq!(
        (refused.code, app.disk.take_shown()),
        (ErrorCode::NotFound, vec![])
    );

    // The user looks at them: one becomes a photo again, one goes.
    fs::rename(path(".potoa-7-2.both.jpg.bak"), path("old.jpg")).unwrap();
    fs::remove_file(path(".potoa-7-3.bak")).unwrap();
    app.rescan();
    assert_eq!(app.all().photos.len(), 3);
    assert_eq!(app.engine.list_problem_files().unwrap(), []);
}

#[test]
fn moved_deleted_and_unplugged_files() {
    let app = App::new();
    for index in 0..45 {
        app.file(&format!("{index}.jpg"), &format!("hash={index}"));
    }
    app.add(&app.photos());
    let before = app.all().photos;
    assert_eq!(before.len(), 45);

    fs::create_dir(app.photos().join("trip")).unwrap();
    fs::rename(app.photos().join("1.jpg"), app.photos().join("trip/sea.jpg")).unwrap();
    fs::remove_file(app.photos().join("2.jpg")).unwrap();
    assert_eq!(app.rescan(), 1);
    let after = app.all().photos;
    assert_eq!(after.len(), 44);
    assert!(after.iter().all(|photo| before.contains(photo)));
    let folder = &app.engine.list_folders().unwrap()[0];
    assert_eq!((folder.photos, folder.missing), (44, 1));

    // In the middle of a save there is only the backup.
    let file = app.engine.get_photo(after[0]).unwrap().files.remove(0);
    let backup = app.photos().join(format!(".potoa-1-{}.bak", file.id.0));
    fs::rename(&file.path, &backup).unwrap();
    app.rescan();
    assert_eq!(app.all().photos.len(), 44);
    fs::rename(&backup, &file.path).unwrap();

    // The folder is away: everything stays as it was.
    let elsewhere = app.folder.path().join("unplugged");
    fs::rename(app.photos(), &elsewhere).unwrap();
    app.rescan();
    let folder = &app.engine.list_folders().unwrap()[0];
    assert_eq!((folder.connected, folder.photos), (false, 44));
    assert!(!app.engine.get_photo(after[0]).unwrap().files[0].available);
    fs::rename(&elsewhere, app.photos()).unwrap();
    assert_eq!(app.rescan(), 0);
    assert!(app.engine.list_folders().unwrap()[0].connected);
}

#[test]
fn the_start_finds_changes_and_says_nothing_without_any() {
    let app = App::new();
    assert_eq!(app.look_for_changes(), 0, "no folder yet");
    for name in ["a", "b", "c"] {
        app.file(&format!("{name}.jpg"), &format!("hash={name}"));
    }
    app.add(&app.photos());
    app.told.take();
    assert_eq!(app.look_for_changes(), 0);
    assert!(!app.told.take());

    // Something that needs no reading.
    fs::remove_file(app.photos().join("a.jpg")).unwrap();
    assert_eq!(app.look_for_changes(), 0);
    assert!(!app.told.take());
    assert_eq!(app.all().photos.len(), 2);

    fs::rename(app.photos().join("b.jpg"), app.photos().join("moved.jpg")).unwrap();
    app.file("new.jpg", "hash=new");
    let searches = "SELECT count(*) FROM job WHERE kind = 'faces'";
    let before = app.count(searches);
    assert_eq!(app.look_for_changes(), 2);
    assert_eq!(app.count(searches), before, "no AI before the user asks");
    app.told.take();
    assert_eq!(app.all().photos.len(), 3);

    let elsewhere = app.folder.path().join("unplugged");
    fs::rename(app.photos(), &elsewhere).unwrap();
    assert_eq!(app.look_for_changes(), 0);
    assert!(!app.told.take());
    assert_eq!(app.all().photos.len(), 3);
    assert!(!app.engine.list_folders().unwrap()[0].connected);
}

#[test]
fn the_start_looks_everywhere_although_one_folder_was_not_finished() {
    let app = App::new();
    let other = app.folder.path().join("other");
    fs::create_dir(&other).unwrap();
    app.file("a.jpg", "hash=a");
    app.add(&app.photos());
    app.add(&other);
    let folder = app.engine.list_folders().unwrap();
    let first = folder.iter().find(|folder| folder.photos == 1).unwrap().id;
    app.engine.stop_all().unwrap();
    for (status, scope) in [
        ("running", format!(r#"{{"folder":{}}}"#, first.0)),
        ("paused", format!(r#"{{"folder":{}}}"#, first.0)),
        ("paused", r#"{"folder":null,"quiet":false}"#.to_owned()),
    ] {
        let name = format!("{status}{}.jpg", scope.len());
        fs::write(other.join(&name), format!("hash={name}")).unwrap();
        let insert = "INSERT INTO job (kind, status, scope, created_at) VALUES ('import', ?1, ?2, 0)";
        app.store
            .write(|db| Ok(db.execute(insert, (status, &scope))?))
            .unwrap();
        let next = app.next_start();
        let photos = next.search_photos(SearchQuery::default()).unwrap().photos.len();
        next.look_for_changes().unwrap();
        let start = std::time::Instant::now();
        while next.search_photos(SearchQuery::default()).unwrap().photos.len() == photos {
            assert!(start.elapsed().as_secs() < 20, "{status} {scope}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        next.stop_all().unwrap();
        app.store
            .write(|db| Ok(db.execute("UPDATE job SET ended_at = 1, status = 'done'", [])?))
            .unwrap();
    }
}

/// A kind that is added later needs no migration, so this version may meet one.
#[test]
fn a_job_of_an_unknown_kind_does_not_keep_the_app_closed() {
    let app = App::new();
    app.engine.stop_all().unwrap();
    let insert =
        "INSERT INTO job (kind, status, scope, created_at) VALUES ('fromTheFuture', 'running', '{}', 0)";
    app.store.write(|db| Ok(db.execute(insert, [])?)).unwrap();
    let next = app.next_start();
    assert!(next.get_jobs().unwrap().jobs.is_empty());
    let left = "SELECT status FROM job WHERE ended_at IS NULL";
    let status: String = app
        .store
        .read(|db| Ok(db.query_row(left, [], |row| row.get(0))?))
        .unwrap();
    assert_eq!(status, "running");
}

#[test]
fn folders_inside_each_other_show_photos_once() {
    let app = App::new();
    app.file("a.jpg", "hash=a");
    app.file("trip/b.jpg", "hash=b");
    app.add(&app.photos());
    assert_eq!(app.add(&app.photos().join("trip")), 0);
    let folders = app.engine.list_folders().unwrap();
    assert_eq!((folders[0].photos, folders[1].photos), (1, 1));
    app.engine.remove_folder(folders[0].id).unwrap();
    assert_eq!(app.all().photos.len(), 1);

    let sections = app.all().sections;
    let SectionKind::UndatedFolder {
        folder,
        relative_path,
    } = &sections[0].kind
    else {
        panic!("{sections:?}");
    };
    assert_eq!((*folder, relative_path.as_str()), (folders[1].id, "trip"));

    let missing = app
        .engine
        .add_folder(app.folder.path().join("nothing"))
        .unwrap_err();
    assert_eq!(missing.code, ErrorCode::FolderDisconnected);
    let relative = app.engine.add_folder(PathBuf::from("photos")).unwrap_err();
    assert_eq!(relative.field.as_deref(), Some("path"));
}

#[test]
fn faces_wait_for_an_answer() {
    let app = App::new();
    app.faces.put(1, &[0.0]);
    app.faces.put(2, &[0.0]);
    app.file("1.jpg", "hash=1");
    app.add(&app.photos());
    app.file("2.jpg", "hash=2");
    app.rescan();
    let settings = app.engine.get_settings().unwrap();
    assert_eq!(settings.faces_enabled, None);
    let stage = || app.engine.get_people().unwrap().stage;
    let looked = || app.count("SELECT count(*) FROM face_scan");
    let answer = || app.engine.get_settings().unwrap().faces_enabled;
    assert_eq!((stage(), looked()), (FaceStage::NotStarted, 0));
    assert_eq!(
        app.engine.start_faces().unwrap_err().code,
        ErrorCode::InvalidInput
    );

    app.engine.set_faces_enabled(true).unwrap();
    app.engine.start_faces().unwrap();
    app.settle();
    assert_eq!((stage(), looked()), (FaceStage::Done, 2));
    let old = app.engine.get_settings().unwrap();

    app.engine.delete_faces(false).unwrap();
    assert_eq!((stage(), answer()), (FaceStage::NotStarted, None));
    // A window that has not read the settings again. Other settings are no answer.
    app.engine.update_settings(old).unwrap();
    app.file("3.jpg", "hash=3");
    app.rescan();
    assert_eq!((stage(), looked(), answer()), (FaceStage::NotStarted, 0, None));

    app.engine.set_faces_enabled(false).unwrap();
    app.engine.update_settings(settings).unwrap();
    app.engine.delete_faces(false).unwrap();
    assert_eq!((stage(), answer()), (FaceStage::Off, Some(false)));
}

#[test]
fn faces_follow_an_import() {
    let app = App::new();
    app.engine.set_faces_enabled(true).unwrap();
    app.faces.put(1, &[0.0]);
    app.file("1.jpg", "hash=1");
    app.add(&app.photos());
    let people = app.engine.get_people().unwrap();
    assert_eq!((people.stage, people.hidden.len()), (FaceStage::Done, 1));

    app.engine.set_faces_enabled(false).unwrap();
    app.faces.put(2, &[0.0]);
    app.file("2.jpg", "hash=2");
    app.rescan();
    assert_eq!(app.engine.get_people().unwrap().hidden[0].photos, 1);
}

#[test]
fn an_edited_photo_asks_before_it_takes_decisions_over() {
    let app = App::new();
    app.file("a.jpg", "hash=a");
    app.add(&app.photos());
    let document = app.value("kind", "document");
    let old = app.all().photos;
    app.engine
        .set_tag_value(old.clone(), document.tag, Some(document.value))
        .unwrap();
    app.file("a.jpg", "hash=edited");
    app.rescan();
    assert_eq!(app.engine.get_library_summary().unwrap().edit_questions, 1);
    let question = app.engine.list_edit_questions().unwrap().remove(0);
    assert_eq!(question.old_photo, old[0]);
    assert!(app.engine.get_last_change().unwrap().is_some());
    app.engine
        .answer_edit_question(question.clone(), PairAnswer::Same)
        .unwrap();
    assert_eq!(app.engine.get_last_change().unwrap(), None);
    let tags = app.engine.get_photo(question.new_photo).unwrap().tags;
    assert_eq!(
        (tags[0].state, tags[0].value),
        (TagState::Human, Some(document.value))
    );
    let again = app
        .engine
        .answer_edit_question(question, PairAnswer::Same)
        .unwrap_err();
    assert_eq!(again.code, ErrorCode::NotFound);
}

#[test]
fn sections_and_what_a_date_leaves_out() {
    let app = App::new();
    app.file("a.jpg", "hash=a\ncaptured=2023-05-01T10:00:00");
    app.file("b.jpg", "hash=b\ncaptured=2023-05-20T10:00:00\norientation=6");
    app.file("c.jpg", "hash=c");
    app.file("d.jpg", "hash=d");
    app.file("account-1080000000000000000-01.jpg", "hash=x");
    app.add(&app.photos());
    let undated = &app.all().photos[3..];
    assert_eq!(
        app.engine
            .set_dates(undated[..1].to_vec(), date("2023"), false)
            .unwrap()
            .count,
        1
    );

    let all = app.all();
    let kinds: Vec<_> = all.sections.iter().map(|s| (s.kind.clone(), s.count)).collect();
    let (year, month) = (2023, 5);
    assert_eq!(kinds[0], (SectionKind::Month { year, month }, 2));
    assert_eq!(kinds[1], (SectionKind::MonthUnknown { year }, 1));
    assert_eq!(kinds[2].1, 1, "the post");
    assert!(matches!(kinds[3], (SectionKind::UndatedFolder { .. }, 1)));
    assert_eq!(all.posted.len(), 1);
    assert_eq!(all.ratios[..2], [0.75, 400.0 / 300.0]);

    let may = app.search(&dates("2023-05", "2023-05"));
    assert_eq!((may.photos.len(), may.less_precise, may.undated), (2, 1, 1));
    let year = app.search(&dates("2023", "2023"));
    assert_eq!((year.photos.len(), year.less_precise), (3, 0));
    let sources: Vec<_> = year.date_sources.iter().map(|s| (s.source, s.photos)).collect();
    assert_eq!(sources, [(DateSource::Human, 1), (DateSource::Capture, 2)]);
    let narrowed = app.search(&SearchQuery {
        date_sources: vec![DateSource::Human],
        ..dates("2023", "2023")
    });
    assert_eq!((narrowed.photos.len(), narrowed.date_sources.len()), (1, 2));

    // Captured photos keep their date unless asked.
    let photos = all.photos;
    let selection = app.engine.describe_dates(photos.clone()).unwrap();
    assert_eq!((selection.sources.len(), selection.undated), (3, 1));
    let captured = selection.captured.unwrap();
    assert_eq!(
        (captured.first, captured.last),
        (date("2023-05-01T10:00:00"), date("2023-05-20T10:00:00"))
    );
    assert_eq!(
        (all.days[0], all.days[2], all.days[4]),
        (20_230_520, 20_230_000, 0)
    );
    assert_eq!(
        app.engine
            .set_dates(photos.clone(), date("2020-01"), false)
            .unwrap()
            .count,
        3
    );
    app.engine.undo(None).unwrap();
    assert_eq!(app.all().sections, all.sections);
    assert_eq!(app.engine.undo(None).unwrap_err().code, ErrorCode::NotFound);
    for wrong in ["2200", "2023-01-01T00:00:00"] {
        let error = app
            .engine
            .set_dates(photos.clone(), date(wrong), false)
            .unwrap_err();
        assert_eq!(error.field.as_deref(), Some("date"));
    }
}

#[test]
fn unsure_photos_are_counted_apart() {
    let app = App::new();
    for name in ["a", "b", "c", "d"] {
        app.file(&format!("{name}.jpg"), &format!("hash={name}"));
    }
    app.add(&app.photos());
    let photos = app.all().photos;
    app.document(&photos[..1], 0.95);
    app.document(&photos[1..2], 0.6);
    let document = app.value("kind", "document");
    app.engine
        .set_tag_value(photos[2..3].to_vec(), document.tag, Some(document.value))
        .unwrap();
    let mut query = SearchQuery {
        values: vec![document],
        ..SearchQuery::default()
    };
    let hidden = app.search(&query);
    assert_eq!(hidden.photos, [photos[0], photos[2]]);
    assert_eq!(
        (hidden.sure_count, hidden.unsure_count, hidden.not_analyzed),
        (2, 1, 1)
    );
    assert_eq!((hidden.confirmed, hidden.unsure), (vec![photos[2]], vec![]));
    query.unsure = UnsureMode::Include;
    let shown = app.search(&query);
    assert_eq!(shown.unsure, [photos[1]]);
    let kind = Doubt::Tag {
        id: document.tag,
        says_unknown: false,
    };
    assert_eq!(shown.doubts, [[kind]]);
    let first = app.person("첫째", &photos[..2], "unsure");
    query.people = vec![first];
    let person = Doubt::Person { id: first };
    assert_eq!(app.search(&query).doubts, [vec![person], vec![kind, person]]);
    query.people.clear();
    query.unsure = UnsureMode::Only;
    assert_eq!(app.search(&query).photos, [photos[1]]);
}

#[test]
fn an_answer_that_is_unknown_is_told_apart() {
    let app = App::new();
    app.file("a.jpg", "hash=a");
    app.add(&app.photos());
    app.unknown(&app.all().photos);
    let query = SearchQuery {
        values: vec![app.value("place", "outdoor")],
        unsure: UnsureMode::Include,
        ..SearchQuery::default()
    };
    let doubts = app.search(&query).doubts;
    assert!(
        matches!(
            doubts[0][..],
            [Doubt::Tag {
                says_unknown: true,
                ..
            }]
        ),
        "{doubts:?}"
    );
}

#[test]
fn a_person_is_replaced_in_one_step() {
    let app = App::new();
    for name in ["a", "b", "c"] {
        app.file(&format!("{name}.jpg"), &format!("hash={name}"));
    }
    app.add(&app.photos());
    let photos = app.all().photos;
    let first = app.person("첫째", &[], "auto");
    let second = app.person("둘째", &[], "auto");
    app.engine
        .set_person(photos[..2].to_vec(), first, Some(true))
        .unwrap();
    let people = |photo: usize| -> Vec<_> {
        let detail = app.engine.get_photo(photos[photo]).unwrap();
        detail.people.iter().map(|person| person.id).collect()
    };
    let change = app.engine.replace_person(photos.clone(), first, second).unwrap();
    assert_eq!(change.count, 2);
    assert_eq!(
        (people(0), people(1), people(2)),
        (vec![second], vec![second], vec![])
    );
    app.engine.undo(None).unwrap();
    assert_eq!(
        (people(0), people(1), people(2)),
        (vec![first], vec![first], vec![])
    );
    let same = app
        .engine
        .replace_person(photos.clone(), first, first)
        .unwrap_err();
    assert_eq!(same.field.as_deref(), Some("to"));

    let maybe = app.person("아마", &photos[2..], "unsure");
    let detail = app.engine.get_photo(photos[2]).unwrap();
    assert_eq!((detail.people.len(), detail.unsure_people[0].id), (0, maybe));
}

#[test]
fn the_best_match_is_suggested_first() {
    let app = App::new();
    let first = |text: &str| {
        app.engine
            .suggest(text.into(), SearchQuery::default())
            .unwrap()
            .items
    };
    let labels = |text: &str| -> Vec<_> { first(text).into_iter().map(|item| item.label).collect() };
    // "실내" is there only because its tag is called "실내·실외".
    assert_eq!(labels("실외")[..2], ["실외", "실내"]);
    app.person("모실외", &[], "auto");
    app.person("실외수", &[], "auto");
    assert_eq!(labels("실외")[..4], ["실외", "실외수", "모실외", "실내"]);
}

#[test]
fn a_large_result_stays_small() {
    let app = App::new();
    app.many(15_000);
    let photos = app.all().photos;
    app.document(&photos, 0.6);
    let query = SearchQuery {
        values: vec![app.value("kind", "document")],
        unsure: UnsureMode::Include,
        ..SearchQuery::default()
    };
    for (name, query) in [("whole library", SearchQuery::default()), ("all unsure", query)] {
        let start = std::time::Instant::now();
        let result = app.search(&query);
        let took = start.elapsed();
        let size = |value: serde_json::Result<String>| value.unwrap().len() / 1000;
        println!(
            "{name}: {took:?}, {} KB, days {} KB, doubts {} KB",
            size(serde_json::to_string(&result)),
            size(serde_json::to_string(&result.days)),
            size(serde_json::to_string(&result.doubts)),
        );
        assert_eq!(result.photos.len(), 15_000);
        assert!(took.as_secs() < 1, "{took:?}");
    }
}

#[test]
fn suggestions_labels_and_relaxed_queries() {
    let app = App::new();
    app.file("a.jpg", "hash=a\ncaptured=2023-05-01T10:00:00");
    app.file("account-1080000000000000000-01.jpg", "hash=x");
    app.add(&app.photos());
    let labels = |text: &str| -> Vec<(String, u32)> {
        let found = app.engine.suggest(text.into(), SearchQuery::default()).unwrap();
        found
            .items
            .into_iter()
            .map(|item| (item.label, item.photos))
            .collect()
    };
    assert_eq!(labels("2023"), [("2023년".into(), 1), ("2023년 5월".into(), 1)]);
    assert_eq!(labels("5월"), [("2023년 5월".into(), 1)]);
    assert_eq!(labels("ACC"), [("account".into(), 1)]);
    assert_eq!(labels("없는 말"), []);
    assert!(
        app.engine
            .suggest("제주도".into(), SearchQuery::default())
            .unwrap()
            .no_places
    );

    app.file("b.jpg", "hash=b\nat=33.2,126.5");
    app.rescan();
    let places = app
        .engine
        .suggest("제주도".into(), SearchQuery::default())
        .unwrap();
    assert!(!places.no_places);
    assert_eq!(places.items[0].label, "제주특별자치도");
    let SuggestionTarget::Place { id } = places.items[0].target else {
        panic!("{places:?}");
    };
    // Asking for a tag leads to the same place.
    let asked = app.engine.draft_tag("제주도 사진".into(), false).unwrap();
    let DraftOutcome::Redirect { photos, query, .. } = asked else {
        panic!("{asked:?}");
    };
    assert_eq!((photos, query.unwrap().places), (1, vec![id]));

    let document = app.value("kind", "document");
    let query = SearchQuery {
        values: vec![document],
        places: vec![id],
        ..dates("2023", "2023")
    };
    let described = app.engine.describe_query(query.clone()).unwrap();
    assert_eq!(described.values, [(document.value, "문서·영수증".to_owned())]);
    assert_eq!(described.places, [(id, "제주특별자치도".to_owned())]);
    let relaxed = app.engine.relax_query(query).unwrap();
    assert_eq!(relaxed.len(), 3);
    assert!(
        relaxed
            .iter()
            .any(|r| r.without == Condition::Tag { id: document.tag })
    );
}

#[test]
fn tags_are_made_changed_and_deleted() {
    let app = App::new();
    let tags = app.engine.list_tags().unwrap();
    assert_eq!(tags.len(), 9);
    assert!(tags[0].always_on && tags[0].applied == Applied::Everything);
    let refused = app.engine.set_tag_enabled(tags[0].id, false).unwrap_err();
    assert_eq!(refused.detail, "fixed");
    app.engine.set_tag_enabled(tags[1].id, false).unwrap();
    assert!(!app.engine.list_tags().unwrap()[1].enabled);

    let bicycle = TagDefinition {
        name: "자전거 타는 날".into(),
        kind: TagKind::YesNo,
        scope: TagScope::OrdinaryPhotos,
        question: "자전거를 타고 있는가?".into(),
        values: vec![],
    };
    let tag = app.engine.create_tag(bicycle.clone()).unwrap();
    assert!(tag.draft && tag.applied == Applied::Later);
    let keywords: Vec<_> = tag.values.iter().map(|value| value.keyword.as_deref()).collect();
    assert_eq!(keywords, [Some("자전거 타는 날"), None]);
    let twice = app.engine.create_tag(bicycle.clone()).unwrap_err();
    assert_eq!(
        (twice.field.as_deref(), twice.detail.as_str()),
        (Some("name"), "taken")
    );

    let changed = TagDefinition {
        question: "자전거가 보이는가?".into(),
        ..bicycle.clone()
    };
    assert_eq!(
        app.engine.update_tag(tag.id, changed.clone()).unwrap().question,
        changed.question
    );
    let other_kind = TagDefinition {
        kind: TagKind::Choice,
        ..bicycle
    };
    let refused = app.engine.update_tag(tag.id, other_kind).unwrap_err();
    assert_eq!(refused.field.as_deref(), Some("kind"));
    app.engine.delete_tag(tag.id).unwrap();
    assert_eq!(
        app.engine.delete_tag(tag.id).unwrap_err().code,
        ErrorCode::NotFound
    );
    assert_eq!(app.engine.delete_tag(tags[0].id).unwrap_err().detail, "fixed");
}

#[test]
fn a_built_in_question_can_be_changed_and_reset() {
    let app = App::new();
    let kind = app.engine.list_tags().unwrap().remove(0);
    let mut definition = TagDefinition {
        name: kind.name.clone(),
        kind: kind.kind,
        scope: kind.scope,
        question: " 무엇을 찍었나? ".into(),
        values: kind
            .values
            .iter()
            .map(|value| ValueDefinition {
                label: value.label.clone(),
                criterion: value.criterion.clone(),
            })
            .collect(),
    };
    let edited = app.engine.update_tag(kind.id, definition.clone()).unwrap();
    assert_eq!(
        (edited.edited, edited.question.as_str()),
        (true, "무엇을 찍었나?")
    );
    app.engine.reset_tag(kind.id).unwrap();
    assert_eq!(app.engine.list_tags().unwrap()[0], kind);
    definition.values.pop();
    assert_eq!(
        app.engine.update_tag(kind.id, definition).unwrap_err().detail,
        "fixed"
    );
}

#[test]
fn a_review_page_and_its_undo() {
    let app = App::new();
    for index in 0..35 {
        app.file(&format!("{index}.jpg"), &format!("hash={index}"));
    }
    app.add(&app.photos());
    app.document(&app.all().photos, 0.6);
    let to_review = || {
        app.engine
            .list_review_groups()
            .unwrap()
            .iter()
            .map(|group| group.photos)
            .sum::<u32>()
    };
    let groups = app.engine.list_review_groups().unwrap();
    assert_eq!((groups.len(), groups[0].photos, to_review()), (1, 35, 35));
    let (list, tag, value) = (ReviewList::Unsure, groups[0].tag, groups[0].value);
    let page = app.engine.get_review_page(list, tag, value, 100).unwrap();
    assert_eq!((page.photos.len(), page.remaining), (30, 35));
    let submission = ReviewSubmission {
        list,
        tag,
        value,
        shown: page.photos,
        wrong: vec![],
    };
    let outcome = app.engine.submit_review(submission.clone()).unwrap();
    assert_eq!((outcome.remaining, outcome.sample), (5, None));
    assert_eq!(to_review(), 5);
    assert_eq!(app.engine.undo_review().unwrap(), submission);
    assert_eq!(app.engine.undo_review().unwrap_err().code, ErrorCode::Stale);
    assert_eq!(app.engine.list_review_groups().unwrap()[0].photos, 35);
}

/// PRD REV-10
#[test]
fn every_screen_counts_the_same_tags_to_review() {
    let app = App::new();
    for index in 0..6 {
        app.file(&format!("{index}.jpg"), &format!("hash={index}"));
    }
    app.add(&app.photos());
    let photos = app.all().photos;
    app.document(&photos[..4], 0.6);
    app.unknown(&photos[3..]);
    let group = app.engine.list_review_groups().unwrap().remove(0);
    app.engine
        .submit_review(ReviewSubmission {
            list: group.list,
            tag: group.tag,
            value: group.value,
            shown: vec![photos[0]],
            wrong: vec![WrongPhoto {
                photo: photos[0],
                value: None,
            }],
        })
        .unwrap();
    let preview = |target| app.engine.preview_save(target, SaveOptions::default()).unwrap();
    let all = preview(SaveTarget::AllChanges);
    let tags = app.engine.list_tags().unwrap();
    let kind = tags.iter().find(|tag| tag.id == group.tag).unwrap();
    assert_eq!((all.to_review, all.unsure), (3, 3));
    let groups = app.engine.list_review_groups().unwrap();
    let unsure = groups.iter().filter(|group| group.list == ReviewList::Unsure);
    assert_eq!(unsure.map(|group| group.photos).sum::<u32>(), 3);
    assert_eq!((kind.counts.unsure, kind.counts.to_review), (4, 3));
    let then = app
        .engine
        .preview_strictness(kind.id, kind.strictness)
        .unwrap()
        .then;
    assert_eq!(then, kind.counts);

    let some = preview(SaveTarget::Photos {
        photos: vec![photos[0], photos[1], photos[4]],
    });
    assert_eq!((some.to_review, some.unsure), (1, 1));
}

#[test]
fn settings_stay_and_licenses_have_texts() {
    let app = App::new();
    let mut settings = app.engine.get_settings().unwrap();
    settings.theme = Theme::Dark;
    app.engine.update_settings(settings.clone()).unwrap();
    assert_eq!(app.engine.get_settings().unwrap(), settings);
    let licenses = app.engine.list_licenses().unwrap();
    assert!(licenses.iter().any(|license| license.name == "serde"));
    assert!(licenses.iter().all(|license| !license.text.is_empty()));
}
