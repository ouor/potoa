//! With real files in a temporary folder and the real ExifTool.
#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
    },
    thread,
    time::{Duration, SystemTime},
};

use potoa_core::{
    photo::{Orientation, PhotoFormat},
    ports::{AssetId, FileMetadata, FileStat, FileSystem, MetadataTool, RgbImage},
    save::{JpegBlocks, WritableFields},
};

use super::{work::FileWork, *};
use potoa_store::library::path_key;
use potoa_testkit::{PhotoTags, all_tags};

use crate::{
    Ports,
    jobs::{self, Work as _},
    photos::FileSaveState,
    testing,
};

const NOTHING: SaveOptions = SaveOptions {
    human_only: false,
    google_description: false,
    include_people: false,
};

const TAG: &str = "
    INSERT INTO tag (id, name, kind, scope, status, enabled, strictness, position)
        VALUES (900, 'test', 'choice', 'everything', 'active', 1, 'normal', 900);
    INSERT INTO tag_value (id, tag_id, key, label, role, keyword, position)
        VALUES (901, 900, 'sea', '바다', 'normal', '바다', 0),
               (902, 900, 'mountain', '산', 'normal', '산', 1);";

struct Library {
    folder: PathBuf,
    engine: Engine,
}

impl Library {
    /// Photos 1 (two files) and 2 (a RAW), each with the words of `words`.
    fn new(folder: &Path) -> Self {
        let ports = testing::ports();
        let image = RgbImage {
            width: 64,
            height: 48,
            pixels: (0..64 * 48 * 3).map(|n| (n * 7 % 251) as u8).collect(),
        };
        let jpeg = ports.decoder.encode_jpeg(&image, 90).unwrap();
        fs::write(folder.join("plain.jpg"), &jpeg).unwrap();
        let before = WritableFields {
            xmp_subject: Some(vec!["가족여행".to_owned()]),
            xmp_description: Some("제주 여행".to_owned()),
            ..Default::default()
        };
        let metadata = &ports.metadata;
        metadata
            .write_copy(
                &folder.join("plain.jpg"),
                &folder.join("tagged 사진.jpg"),
                &before,
                None,
            )
            .unwrap();
        fs::write(folder.join("raw.cr2"), "not read by the app").unwrap();
        for name in ["plain.jpg", "tagged 사진.jpg"] {
            let file = fs::File::options().write(true).open(folder.join(name)).unwrap();
            let old = SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000);
            file.set_modified(old).unwrap();
        }

        let library = Self {
            folder: folder.to_owned(),
            engine: testing::engine(folder, ports),
        };
        library.sql(&format!(
            "INSERT INTO folder (id, path, path_key) VALUES (1, '{0}', '{1}');
             INSERT INTO photo (id, fingerprint, format, width, height, main_folder_key, main_name_key, ratio, created_at)
                 VALUES (1, 'a', 'jpeg', 64, 48, '', '', 1, 0), (2, 'b', 'raw', 1, 1, '', '', 1, 0);",
            folder.display(),
            path_key(folder.to_str().unwrap()),
        ));
        library.sql(TAG);
        for (id, photo, name) in [(1, 1, "plain.jpg"), (2, 1, "tagged 사진.jpg"), (3, 2, "raw.cr2")] {
            let path = folder.join(name);
            // Size 0: not as in the database, so the preview has to read it.
            library.sql(&format!(
                "INSERT INTO photo_file (id, photo_id, folder_id, path, path_key, size, modified_ns, status,
                     fields, parsed_name, rules_version, origin)
                 VALUES ({id}, {photo}, 1, '{0}', '{2}', 0, 0, 'present',
                     '{1}', '', 0, 'unknown')",
                path.display(),
                serde_json::to_string(&WritableFields::default()).unwrap(),
                path_key(path.to_str().unwrap()),
            ));
        }
        library.answer(901);
        library
    }

    /// The next start of the app.
    fn open(folder: &Path, ports: Ports) -> Self {
        Self {
            folder: folder.to_owned(),
            engine: testing::engine(folder, ports),
        }
    }

    fn sql(&self, sql: &str) {
        let store = &self.engine.context.store;
        store.write(|db| Ok(db.execute_batch(sql)?)).unwrap();
    }

    fn answer(&self, value: u32) {
        self.sql(&format!(
            "INSERT OR REPLACE INTO photo_tag (photo_id, tag_id, state, value_id)
             VALUES (1, 900, 'auto', {value}), (2, 900, 'human', {value})"
        ));
    }

    /// What `start_save` does, without a scheduler.
    fn begin(&self, options: SaveOptions) -> SaveRunId {
        let plan = plan::make(&self.engine.context, &SaveTarget::AllChanges, options).unwrap();
        let files = plan.files.into_iter();
        let files: Vec<_> = files.map(|file| (file.file, file.path, file.after)).collect();
        let target = serde_json::to_string(&SaveTarget::AllChanges).unwrap();
        let store = &self.engine.context.store;
        store
            .write(|db| rows::start(db, options, &target, &files))
            .unwrap()
    }

    fn work(&self, kind: JobKind, run: SaveRunId) {
        let mut work = FileWork::open(&self.engine.context, kind, Scope { run }).unwrap();
        work.prepare().unwrap();
        while work.step(&|| true).unwrap() == jobs::Step::More {}
        assert_eq!(work.progress().left, Some(0));
    }

    fn save(&self, options: SaveOptions) -> SaveRunId {
        let run = self.begin(options);
        self.work(JobKind::Save, run);
        run
    }

    fn run(&self, run: SaveRunId) -> SaveRun {
        let mut runs = self.engine.list_save_runs().unwrap().into_iter();
        runs.find(|found| found.id == run).unwrap()
    }

    /// Of all three files.
    fn states(&self) -> Vec<FileSaveState> {
        let photos = [PhotoId(1), PhotoId(2)].map(|photo| self.engine.get_photo(photo).unwrap());
        let files = photos.iter().flat_map(|photo| &photo.files);
        files.map(|file| file.saved).collect()
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.join(name)
    }

    fn fields(&self, name: &str) -> WritableFields {
        let metadata = &self.engine.context.ports.metadata;
        metadata.read_fields(&self.path(name)).unwrap()
    }

    fn words(&self, name: &str) -> Vec<String> {
        self.fields(name).xmp_subject.unwrap_or_default()
    }

    fn pixels(&self, name: &str) -> RgbImage {
        let decoder = &self.engine.context.ports.decoder;
        decoder
            .decode(
                &self.path(name),
                PhotoFormat::Jpeg,
                Orientation::NORMAL,
                100,
                potoa_core::ports::CutOff::Show,
            )
            .unwrap()
    }

    fn dates(&self, name: &str) -> (SystemTime, SystemTime) {
        let found = fs::metadata(self.path(name)).unwrap();
        (found.created().unwrap(), found.modified().unwrap())
    }

    fn photos(&self) -> BTreeSet<String> {
        let entries = fs::read_dir(&self.folder).unwrap();
        let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
        names
            .filter(|name| !name.starts_with("test.db") && !["cache", "backups"].contains(&name.as_str()))
            .collect()
    }
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

const JPEGS: [&str; 2] = ["plain.jpg", "tagged 사진.jpg"];
const FILES: [&str; 3] = ["plain.jpg", "raw.cr2", "tagged 사진.jpg"];

#[test]
#[ignore = "needs .local"]
fn undo_after_a_save_takes_back_the_decision_and_not_the_files() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path());
    let engine = &library.engine;
    let decide = || {
        let date = "2020".parse().unwrap();
        engine.set_dates(vec![PhotoId(1)], date, true).unwrap()
    };
    let decision = decide();
    let run = library.save(NOTHING);
    assert_eq!(engine.get_last_change().unwrap(), Some(decision.clone()));
    assert_eq!(engine.undo(None).unwrap(), decision);
    assert_eq!(
        library.words("plain.jpg"),
        ["바다"],
        "files change only by a save"
    );
    assert!(engine.undo(None).is_err(), "a save is taken back in its own list");

    let decision = decide();
    library.work(JobKind::Restore, run);
    assert_eq!(library.run(run).status, SaveStatus::Restored);
    assert_eq!(engine.get_last_change().unwrap(), Some(decision));
}

#[test]
#[ignore = "needs .local"]
fn saves_add_only_our_words_and_are_taken_back_one_by_one() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path());
    let state = |name| (library.fields(name), library.pixels(name), library.dates(name));
    let original = JPEGS.map(state);
    let raw = fs::read(library.path("raw.cr2")).unwrap();

    let preview = library
        .engine
        .preview_save(SaveTarget::AllChanges, NOTHING)
        .unwrap();
    assert_eq!((preview.photos, preview.files, preview.blocked), (2, 3, vec![]));
    assert_eq!(preview.sidecars, 1, "for the RAW");
    assert_eq!((&*preview.added[0].keyword, preview.added[0].files), ("바다", 3));
    assert!(JPEGS.map(state) == original, "a preview writes nothing");

    let first = library.save(NOTHING);
    assert_eq!(library.words("plain.jpg"), ["바다"]);
    assert_eq!(library.words("tagged 사진.jpg"), ["가족여행", "바다"]);
    assert_eq!(library.words("raw.xmp"), ["바다"]);
    let after_first = JPEGS.map(state);
    for (before, after) in original.iter().zip(&after_first) {
        assert_eq!(after.0.xmp_description, before.0.xmp_description);
        assert!(after.1 == before.1, "pixels stay");
        assert_eq!(after.2, before.2, "dates stay");
    }
    let again = library
        .engine
        .preview_save(SaveTarget::AllChanges, NOTHING)
        .unwrap();
    assert_eq!(again.files, 0);

    assert_eq!(library.states(), [FileSaveState::Saved; 3]);
    library.answer(902);
    assert_eq!(library.states(), [FileSaveState::ChangedSince; 3]);
    let preview = library
        .engine
        .preview_save(SaveTarget::AllChanges, NOTHING)
        .unwrap();
    let count = |keyword: &str, files| KeywordCount {
        keyword: keyword.to_owned(),
        files,
    };
    let removed = RemovedKeyword {
        keyword: "바다".to_owned(),
        files: 3,
        replaced_by: vec![count("산", 3)],
    };
    assert_eq!(preview.removed, [removed]);
    // Only photo 2 was answered by a person. The others lose the word without a new one.
    let human_only = SaveOptions {
        human_only: true,
        ..NOTHING
    };
    let preview = library
        .engine
        .preview_save(SaveTarget::AllChanges, human_only)
        .unwrap();
    assert_eq!(
        (preview.removed[0].files, &*preview.removed[0].replaced_by),
        (3, &[count("산", 1)][..])
    );
    let google = SaveOptions {
        google_description: true,
        ..NOTHING
    };
    let second = library.save(google);
    let tagged = library.fields("tagged 사진.jpg");
    assert_eq!(tagged.xmp_subject.unwrap(), ["가족여행", "산"]);
    assert_eq!(tagged.xmp_description.unwrap(), "제주 여행 #산");
    assert_eq!(library.words("raw.xmp"), ["산"]);

    assert!(library.run(second).can_restore && !library.run(first).can_restore);
    library.work(JobKind::Restore, second);
    assert_eq!(library.run(second).status, SaveStatus::Restored);
    assert!(library.run(second).restored_at.is_some() && library.run(first).restored_at.is_none());
    assert!(library.run(first).can_restore);
    assert!(JPEGS.map(state) == after_first);
    assert_eq!(
        library.states(),
        [FileSaveState::ChangedSince; 3],
        "the first words"
    );
    library.work(JobKind::Restore, first);
    assert_eq!(library.states(), [FileSaveState::NotSaved; 3]);
    let run = library.run(first);
    assert_eq!(
        (run.planned, run.saved, run.restored, run.restore_waiting),
        (3, 3, 3, 0)
    );
    assert!(JPEGS.map(state) == original);
    assert_eq!(library.photos(), set(&FILES));
    assert_eq!(fs::read(library.path("raw.cr2")).unwrap(), raw);
    let preview = library
        .engine
        .preview_save(SaveTarget::AllChanges, NOTHING)
        .unwrap();
    assert_eq!((preview.files, preview.removed), (3, vec![]), "unsaved again");
}

#[test]
#[ignore = "needs .local"]
fn files_of_others_and_missing_files_are_left_alone() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path());
    let run = library.save(NOTHING);
    // One changed by another program, one away for now, and a sidecar changed too.
    let (changed, away) = (library.path("plain.jpg"), library.path("tagged 사진.jpg"));
    let mut bytes = fs::read(&changed).unwrap();
    bytes.push(0);
    fs::write(&changed, &bytes).unwrap();
    fs::rename(&away, library.path("away")).unwrap();
    let sidecar = fs::read_to_string(library.path("raw.xmp")).unwrap() + "\n";
    fs::write(library.path("raw.xmp"), &sidecar).unwrap();

    library.work(JobKind::Restore, run);
    let result = library.run(run);
    assert_eq!((result.restored, result.restore_waiting), (0, 1));
    let codes: Vec<_> = result.restore_skipped.iter().map(|file| file.code).collect();
    assert_eq!(codes, [ErrorCode::FileChanged; 2]);
    assert_eq!(fs::read(&changed).unwrap(), bytes);
    assert_eq!(fs::read_to_string(library.path("raw.xmp")).unwrap(), sidecar);

    fs::rename(library.path("away"), &away).unwrap();
    library.work(JobKind::Restore, run);
    assert_eq!(library.run(run).restore_waiting, 0);
    assert_eq!(library.words("tagged 사진.jpg"), ["가족여행"]);
}

#[test]
#[ignore = "needs .local"]
fn a_file_that_waits_to_be_taken_back_says_what_is_missing() {
    let folder = tempfile::tempdir().unwrap();
    let photos = folder.path().join("photos");
    fs::create_dir(&photos).unwrap();
    let library = Library::new(&photos);
    let run = library.save(NOTHING);
    let blocked = || {
        library.work(JobKind::Restore, run);
        let result = library.run(run);
        assert_eq!(result.restore_waiting as usize, result.restore_blocked.len());
        let files = result.restore_blocked.iter();
        files
            .map(|file| (file.file.unwrap().0, file.code))
            .collect::<Vec<_>>()
    };
    let place = |path: &str| {
        library.sql(&format!(
            "UPDATE photo_file SET path = '{path}', path_key = 'elsewhere' WHERE id = 1"
        ));
    };
    let plain = library.path("plain.jpg");

    fs::rename(&plain, library.path("away")).unwrap();
    assert_eq!(blocked(), [(1, ErrorCode::FileMissing)]);
    place(&library.path("gone/plain.jpg").display().to_string());
    assert_eq!(blocked(), [(1, ErrorCode::FolderMissing)]);
    let no_drive = ('D'..='Z').find(|letter| !Path::new(&format!("{letter}:\\")).exists());
    place(&format!("{}:\\photos\\plain.jpg", no_drive.unwrap()));
    assert_eq!(blocked(), [(1, ErrorCode::FolderDisconnected)]);

    place(&plain.display().to_string());
    fs::rename(library.path("away"), &plain).unwrap();
    assert_eq!(blocked(), []);
    assert_eq!(library.words("plain.jpg"), Vec::<String>::new());
}

#[test]
#[ignore = "needs .local"]
fn files_that_cannot_be_written_are_reported_and_tried_again() {
    use std::os::windows::fs::OpenOptionsExt;

    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path());
    let read_only = library.path("plain.jpg");
    let lock = |on: bool| {
        let mut permissions = fs::metadata(&read_only).unwrap().permissions();
        permissions.set_readonly(on);
        fs::set_permissions(&read_only, permissions).unwrap();
    };
    lock(true);
    let preview = library
        .engine
        .preview_save(SaveTarget::AllChanges, NOTHING)
        .unwrap();
    let blocked = BlockedFile {
        file: Some(FileId(1)),
        path: read_only.to_str().unwrap().to_owned(),
        code: ErrorCode::FileReadOnly,
    };
    assert_eq!((preview.files, preview.blocked), (2, vec![blocked.clone()]));
    lock(false);

    let run = library.begin(NOTHING);
    lock(true);
    let used = library.path("tagged 사진.jpg");
    let before = fs::read(&used).unwrap();
    // Readable for others, but not to be replaced.
    let user = fs::File::options().read(true).share_mode(1).open(&used).unwrap();
    library.work(JobKind::Save, run);
    let result = library.run(run);
    assert_eq!((result.saved, result.skipped), (1, vec![blocked]));
    assert_eq!(
        (result.failed.len(), result.failed[0].code),
        (1, ErrorCode::FileInUse)
    );
    assert_eq!(fs::read(&used).unwrap(), before);
    assert_eq!(library.photos(), set(&[&FILES[..], &["raw.xmp"]].concat()));

    drop(user);
    lock(false);
    let store = &library.engine.context.store;
    store.write(|db| rows::plan_again(db, run)).unwrap();
    library.work(JobKind::Save, run);
    let result = library.run(run);
    assert_eq!((result.saved, result.failed, result.skipped), (3, vec![], vec![]));
    assert_eq!(library.words("plain.jpg"), ["바다"]);
}

#[test]
#[ignore = "needs .local"]
fn the_commands_lead_through_a_save_and_an_interruption() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path());
    let engine = &library.engine;
    let preview = || engine.preview_save(SaveTarget::AllChanges, NOTHING).unwrap();
    let wait_for = |library: &Library, status| {
        while library.engine.list_save_runs().unwrap()[0].status != status {
            thread::sleep(Duration::from_millis(20));
        }
    };

    let old = preview();
    library.answer(902);
    let stale = engine.start_save(old.id).unwrap_err();
    assert_eq!(stale.code, ErrorCode::Stale, "the words changed");
    engine.start_save(preview().id).unwrap();
    wait_for(&library, SaveStatus::Done);
    let run = engine.list_save_runs().unwrap().remove(0);
    assert_eq!((run.planned, run.saved, run.can_restore), (3, 3, true));
    assert_eq!(run.retryable, 0);
    assert_eq!(engine.retry_save(run.id).unwrap_err().code, ErrorCode::Stale);
    assert_eq!(engine.start_save(old.id).unwrap_err().code, ErrorCode::Stale);
    engine.restore_save(run.id).unwrap();
    wait_for(&library, SaveStatus::Restored);
    assert_eq!(library.words("plain.jpg"), Vec::<String>::new());

    // As if the app had ended after the first file of another save.
    for choice in [
        InterruptedChoice::Continue,
        InterruptedChoice::Restore,
        InterruptedChoice::Leave,
    ] {
        let library = Library::open(folder.path(), testing::ports());
        let run = library.begin(NOTHING);
        let mut work = FileWork::open(&library.engine.context, JobKind::Save, Scope { run }).unwrap();
        work.per_step = 1;
        work.prepare().unwrap();
        work.step(&|| true).unwrap();
        library.sql(&format!(
            "INSERT INTO job (kind, status, scope, created_at) VALUES ('save', 'running', '{{\"run\":{}}}', 0)",
            run.0
        ));
        drop((work, library));

        let library = Library::open(folder.path(), testing::ports());
        let engine = &library.engine;
        assert_eq!(library.run(run).status, SaveStatus::Interrupted);
        let preview = engine.preview_save(SaveTarget::AllChanges, NOTHING).unwrap();
        assert_eq!(engine.start_save(preview.id).unwrap_err().code, ErrorCode::Stale);
        engine.resolve_interrupted_save(run, choice).unwrap();
        let (status, saved, restored) = match choice {
            InterruptedChoice::Continue => (SaveStatus::Done, 3, 0),
            InterruptedChoice::Restore => (SaveStatus::Restored, 1, 1),
            InterruptedChoice::Leave => (SaveStatus::Done, 1, 0),
        };
        wait_for(&library, status);
        let result = library.run(run);
        assert_eq!((result.saved, result.restored), (saved, restored), "{choice:?}");
        // Back to the start for the next choice.
        if result.can_restore {
            engine.restore_save(run).unwrap();
            wait_for(&library, SaveStatus::Restored);
        }
        assert_eq!(library.words("tagged 사진.jpg"), ["가족여행"]);
    }
}

#[test]
#[ignore = "needs .local"]
fn a_cancelled_job_ends_its_save() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path());
    let run = library.begin(NOTHING);
    library.sql(&format!(
        "INSERT INTO job (id, kind, status, scope, created_at) VALUES (77, 'save', 'running', '{{\"run\":{}}}', 0)",
        run.0
    ));
    drop(library);
    let library = Library::open(folder.path(), testing::ports());
    assert_eq!(library.run(run).status, SaveStatus::Interrupted);
    library.engine.cancel_job(potoa_core::ids::JobId(77)).unwrap();
    assert_eq!(library.run(run).status, SaveStatus::Done);
    let preview = library.engine.preview_save(SaveTarget::AllChanges, NOTHING);
    let job = library.engine.start_save(preview.unwrap().id);
    assert!(job.is_ok());
}

#[test]
#[ignore = "needs .local"]
fn real_photos_from_import_to_restore() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::open(folder.path(), testing::ports());
    let engine = &library.engine;
    let photos = folder.path().join("photos");
    fs::create_dir(&photos).unwrap();
    let coco = fs::read_dir(testing::dev_assets().join("photos/coco")).unwrap();
    let coco = coco.map(|entry| entry.unwrap().path());
    let mut count = 0;
    for path in coco.filter(|path| path.extension().is_some_and(|end| end == "jpg")) {
        fs::copy(&path, photos.join(path.file_name().unwrap())).unwrap();
        count += 1;
    }
    let program = testing::ports().assets.path(AssetId::ExifTool).unwrap();
    let dump = || all_tags(&program, &photos);
    let untouched = dump();
    let imported = || {
        while engine
            .get_jobs()
            .unwrap()
            .jobs
            .iter()
            .any(|job| job.kind == JobKind::Import)
        {
            thread::sleep(Duration::from_millis(20));
        }
    };
    let timed = |what: &str, status: SaveStatus, start: &dyn Fn()| {
        let clock = std::time::Instant::now();
        start();
        while engine.list_save_runs().unwrap()[0].status != status {
            thread::sleep(Duration::from_millis(20));
        }
        println!("{what}: {:?}", clock.elapsed());
    };
    let rows = || -> Vec<(u32, u32, String, String)> {
        let sql = "SELECT id, photo_id, status, fields FROM photo_file ORDER BY id";
        let store = &engine.context.store;
        store
            .read(|db| {
                let mut statement = db.prepare(sql)?;
                let rows = statement
                    .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)))?;
                Ok(rows.collect::<Result<_, _>>()?)
            })
            .unwrap()
    };
    let contents = || -> Vec<_> {
        let metadata = &engine.context.ports.metadata;
        let mut paths: Vec<_> = fs::read_dir(&photos)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        paths.sort();
        let paths: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        let read = metadata.read(&paths).unwrap().into_iter();
        read.map(|file| file.unwrap())
            .map(|file| (file.fingerprint, file.fields, file.captured))
            .collect()
    };

    engine.add_folder(photos.clone()).unwrap();
    imported();
    let original = (rows(), contents());
    assert_eq!(original.0.len(), count);
    library.sql(TAG);
    library.sql(
        "INSERT INTO photo_tag (photo_id, tag_id, state, value_id) SELECT id, 900, 'auto', 901 FROM photo",
    );
    let clock = std::time::Instant::now();
    let preview = engine.preview_save(SaveTarget::AllChanges, NOTHING).unwrap();
    println!("preview: {:?}", clock.elapsed());
    assert_eq!((preview.files as usize, preview.blocked), (count, vec![]));
    timed("save", SaveStatus::Done, &|| {
        engine.start_save(preview.id).unwrap();
    });
    let run = engine.list_save_runs().unwrap().remove(0);
    assert_eq!(
        (run.saved as usize, run.skipped, run.failed),
        (count, vec![], vec![])
    );
    let saved = (rows(), contents());
    for (before, after) in original.1.iter().zip(&saved.1) {
        assert_eq!((&before.0, &before.2), (&after.0, &after.2));
        assert!(after.1.keywords().contains("바다"));
    }
    let is_old = |tags: &PhotoTags| tags.has_warning("IPTCDigest is not current. XMP may be out of sync");
    for (before, after) in untouched.iter().zip(dump()) {
        assert_eq!(is_old(before), is_old(&after), "{}", before.file);
    }

    // The next look finds the same photos and nothing new.
    engine.rescan().unwrap();
    imported();
    assert_eq!(rows(), saved.0);
    let again = engine.preview_save(SaveTarget::AllChanges, NOTHING).unwrap();
    assert_eq!((again.files, again.blocked), (0, vec![]));

    timed("restore", SaveStatus::Restored, &|| {
        engine.restore_save(run.id).unwrap();
    });
    assert_eq!(engine.list_save_runs().unwrap()[0].restored, run.saved);
    assert_eq!((rows(), contents()), original);
    assert_eq!(
        fs::read_dir(&photos).unwrap().count(),
        count,
        "no work files stay"
    );
    let restored = dump();
    let pairs = untouched.iter().zip(&restored);
    let differences: Vec<_> = pairs
        .flat_map(|(before, after)| before.differences(after))
        .collect();
    assert_eq!(differences, [""; 0]);
}

// Records ---------------------------------------------------------------------

#[test]
fn stored_targets_stay_readable() {
    for (target, stored) in [
        (SaveTarget::AllChanges, r#"{"type":"allChanges"}"#),
        (
            SaveTarget::Photos {
                photos: vec![PhotoId(3)],
            },
            r#"{"type":"photos","photos":[3]}"#,
        ),
    ] {
        assert_eq!(serde_json::from_str::<SaveTarget>(stored).unwrap(), target);
    }
}

#[test]
#[ignore = "needs .local"]
fn unreadable_records_do_not_stop_the_app() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path());
    library.save(NOTHING);
    library.answer(902);
    let second = library.save(NOTHING);
    let saved = fs::read(library.path("plain.jpg")).unwrap();
    // The app ended while it took a file back, and the record is from another version.
    library.sql(
        "UPDATE save_run SET target = 'damaged' WHERE id = 1;
         UPDATE save_item SET step = 'restoring', before = '{}' WHERE run_id = 2 AND file_id = 1;
         UPDATE save_run SET target = '{\"type\":\"new\"}', status = 'restoring' WHERE id = 2;
         INSERT INTO job (kind, status, scope, created_at) VALUES ('restore', 'running', '{\"run\":2}', 0);",
    );
    drop(library);

    let library = Library::open(folder.path(), testing::ports());
    let runs = library.engine.list_save_runs().unwrap();
    assert_eq!(
        runs.iter().map(|run| run.id).collect::<Vec<_>>(),
        [second],
        "the first is over"
    );
    assert_eq!(runs[0].status, SaveStatus::Interrupted);
    let lost: Vec<_> = runs[0]
        .restore_skipped
        .iter()
        .map(|file| (file.file, file.code))
        .collect();
    assert_eq!(lost, [(Some(FileId(1)), ErrorCode::RecordUnreadable)]);
    assert!(
        fs::read(library.path("plain.jpg")).unwrap() == saved,
        "left alone"
    );
    let details = library.engine.get_photo(PhotoId(1)).unwrap();
    assert_eq!(details.files.len(), 2);

    // The others can still be taken back.
    library.work(JobKind::Restore, second);
    assert_eq!(library.run(second).restored, 2);
    assert_eq!(library.words("tagged 사진.jpg"), ["가족여행", "바다"]);
}

// Trouble on the way ----------------------------------------------------------

/// The real file tools, watched and disturbed by a test.
struct Disturbed {
    files: Arc<dyn FileSystem>,
    metadata: Arc<dyn MetadataTool>,
    /// How often ExifTool still dies while it copies a file with this in its name.
    deaths: AtomicU32,
    dies_for: &'static str,
    is_full: AtomicBool,
    /// Saves can be written but not taken back.
    keeps_words: AtomicBool,
    /// When another program changes every file it finds.
    edit: Mutex<Option<Edit>>,
    looks: Mutex<Vec<&'static str>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Edit {
    /// It has the file open first, so that the swap has to wait.
    WhileWaiting,
    /// After the last look at the file.
    BeforeTheSwap,
}

const EDIT: &[u8] = b"changed by an editor";

fn edit(path: &Path) {
    use std::io::Write;
    let mut file = fs::File::options().append(true).open(path).unwrap();
    file.write_all(EDIT).unwrap();
}

impl Disturbed {
    fn disturb(&self, path: &Path, act: impl FnOnce() -> AppResult<()>) -> AppResult<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let is_edited = fs::read(path).unwrap().ends_with(EDIT);
        let edits = self.edit.lock().unwrap().filter(|_| !is_edited);
        if edits == Some(Edit::BeforeTheSwap) {
            edit(path);
        }
        let holds = edits == Some(Edit::WhileWaiting);
        let user = holds.then(|| fs::File::options().read(true).share_mode(1).open(path).unwrap());
        let result = act();
        if user.is_some() {
            assert_eq!(result.as_ref().unwrap_err().code, ErrorCode::FileInUse);
            drop(user);
            edit(path);
        }
        result
    }

    fn new(dies_for: &'static str, deaths: u32) -> (Arc<Self>, Ports) {
        let real = testing::ports();
        let disturbed = Arc::new(Self {
            files: real.files.clone(),
            metadata: real.metadata.clone(),
            deaths: AtomicU32::new(deaths),
            dies_for,
            is_full: AtomicBool::new(false),
            keeps_words: AtomicBool::new(false),
            edit: Mutex::default(),
            looks: Mutex::default(),
        });
        let ports = Ports {
            files: disturbed.clone(),
            metadata: disturbed.clone(),
            ..real
        };
        (disturbed, ports)
    }
}

impl FileSystem for Disturbed {
    fn stat(&self, path: &Path) -> AppResult<FileStat> {
        self.looks.lock().unwrap().push("stat");
        self.files.stat(path)
    }
    fn replace(&self, original: &Path, replacement: &Path, backup: &Path) -> AppResult<()> {
        self.disturb(original, || self.files.replace(original, replacement, backup))
    }
    fn move_new(&self, from: &Path, to: &Path) -> AppResult<()> {
        // Time for a scan that did not wait to look into the folder.
        thread::sleep(Duration::from_millis(500));
        // Only a sidecar is moved away. Other moves are of files the app made.
        if from.ends_with("raw.xmp") {
            self.disturb(from, || self.files.move_new(from, to))?;
        } else {
            self.files.move_new(from, to)?;
        }
        self.looks.lock().unwrap().push("renamed back");
        Ok(())
    }
    fn flush(&self, path: &Path) -> AppResult<()> {
        self.files.flush(path)
    }
    fn sha256(&self, path: &Path) -> AppResult<String> {
        self.files.sha256(path)
    }
    fn free_space(&self, folder: &Path) -> AppResult<u64> {
        if self.is_full.load(SeqCst) {
            return Ok(0);
        }
        self.files.free_space(folder)
    }
    fn show_in_explorer(&self, path: &Path) -> AppResult<()> {
        self.files.show_in_explorer(path)
    }
}

impl MetadataTool for Disturbed {
    fn read(&self, paths: &[&Path]) -> AppResult<Vec<AppResult<FileMetadata>>> {
        self.metadata.read(paths)
    }
    fn read_fields(&self, path: &Path) -> AppResult<WritableFields> {
        self.metadata.read_fields(path)
    }
    fn read_original(&self, path: &Path) -> AppResult<(WritableFields, Option<JpegBlocks>)> {
        self.metadata.read_original(path)
    }
    fn write_copy(
        &self,
        source: &Path,
        target: &Path,
        fields: &WritableFields,
        blocks: Option<&JpegBlocks>,
    ) -> AppResult<()> {
        let one_less = |deaths: u32| deaths.checked_sub(1);
        let is_meant = source.to_str().unwrap().contains(self.dies_for);
        if is_meant && self.deaths.fetch_update(SeqCst, SeqCst, one_less).is_ok() {
            let bytes = fs::read(source).unwrap();
            fs::write(target, &bytes[..bytes.len() / 2]).unwrap();
            return Err(AppError::new(
                ErrorCode::Internal,
                "exiftool stopped: exit code: 1",
            ));
        }
        self.metadata.write_copy(source, target, fields, blocks)
    }
    fn verify_copy(
        &self,
        source: &Path,
        copy: &Path,
        fields: &WritableFields,
        blocks: Option<&JpegBlocks>,
    ) -> AppResult<()> {
        if self.keeps_words.load(SeqCst) && copy.to_str().unwrap().contains(".back.") {
            return Err(AppError::new(ErrorCode::FormatUnsupported, "test"));
        }
        self.metadata.verify_copy(source, copy, fields, blocks)
    }
    fn create_sidecar(&self, target: &Path, fields: &WritableFields) -> AppResult<()> {
        self.metadata.create_sidecar(target, fields)
    }
    fn raw_preview(&self, path: &Path) -> AppResult<Vec<u8>> {
        self.metadata.raw_preview(path)
    }
}

#[test]
#[ignore = "needs .local"]
fn a_dying_exiftool_costs_at_most_one_file() {
    let folder = tempfile::tempdir().unwrap();
    drop(Library::new(folder.path()));
    let (disturbed, ports) = Disturbed::new("tagged", u32::MAX);
    let library = Library::open(folder.path(), ports);
    let file = library.path("tagged 사진.jpg");
    let original = (fs::read(&file).unwrap(), library.dates("tagged 사진.jpg"));

    let run = library.save(NOTHING);
    let result = library.run(run);
    assert_eq!((result.saved, result.skipped), (2, vec![]));
    let failed: Vec<_> = result
        .failed
        .iter()
        .map(|file| (&*file.path, file.code))
        .collect();
    assert_eq!(failed, [(file.to_str().unwrap(), ErrorCode::Internal)]);
    assert_eq!(result.retryable, 1);
    // What is wrong with the file itself does not change by trying again.
    library.sql("UPDATE save_item SET code = 'formatUnsupported' WHERE step = 'failed'");
    assert_eq!(library.run(run).retryable, 0);
    library.sql("UPDATE save_item SET code = 'internal' WHERE step = 'failed'");
    assert!((fs::read(&file).unwrap(), library.dates("tagged 사진.jpg")) == original);
    assert_eq!(library.photos(), set(&[&FILES[..], &["raw.xmp"]].concat()));

    // It works again after dying twice more.
    disturbed.deaths.store(2, SeqCst);
    library.engine.retry_save(run).unwrap();
    while library.run(run).status != SaveStatus::Done {
        thread::sleep(Duration::from_millis(20));
    }
    let result = library.run(run);
    assert_eq!((result.saved, result.failed), (3, vec![]));
    assert_eq!(disturbed.deaths.load(SeqCst), 0);
    assert_eq!(library.words("tagged 사진.jpg"), ["가족여행", "바다"]);

    // The same while taking it back: it waits, and goes on later.
    disturbed.deaths.store(u32::MAX, SeqCst);
    let saved = fs::read(&file).unwrap();
    library.work(JobKind::Restore, run);
    let result = library.run(run);
    assert_eq!((result.restored, result.restore_waiting), (2, 1));
    assert!(fs::read(&file).unwrap() == saved);
    disturbed.deaths.store(0, SeqCst);
    library.work(JobKind::Restore, run);
    assert_eq!(library.run(run).restore_waiting, 0);
    assert_eq!(library.words("tagged 사진.jpg"), ["가족여행"]);
}

#[test]
#[ignore = "needs .local"]
fn what_another_program_writes_meanwhile_stays() {
    let kinds = [Edit::WhileWaiting, Edit::BeforeTheSwap];
    for (kind, restoring) in kinds.into_iter().flat_map(|kind| [(kind, false), (kind, true)]) {
        let what = format!("{kind:?}, restoring: {restoring}");
        let folder = tempfile::tempdir().unwrap();
        drop(Library::new(folder.path()));
        let (disturbed, ports) = Disturbed::new("", 0);
        let library = Library::open(folder.path(), ports);
        // There is nothing yet that a new sidecar could replace.
        let names = if restoring {
            library.save(NOTHING);
            &["plain.jpg", "raw.xmp", "tagged 사진.jpg"][..]
        } else {
            &JPEGS
        };
        let read = || names.iter().map(|name| fs::read(library.path(name)).unwrap());
        let edited: Vec<_> = read().map(|old| [&old[..], EDIT].concat()).collect();

        *disturbed.edit.lock().unwrap() = Some(kind);
        let run = if restoring {
            library.work(JobKind::Restore, SaveRunId(1));
            SaveRunId(1)
        } else {
            library.save(NOTHING)
        };
        assert!(read().eq(edited), "{what}");
        let result = library.run(run);
        let problems = if restoring {
            result.restore_skipped
        } else {
            result.failed
        };
        let codes: Vec<_> = problems.iter().map(|file| file.code).collect();
        assert_eq!(codes, vec![ErrorCode::FileChanged; names.len()], "{what}");
        assert_eq!(
            library.photos(),
            set(&[&FILES[..], &["raw.xmp"]].concat()),
            "{what}"
        );
    }
}

#[test]
#[ignore = "needs .local"]
fn a_file_that_could_not_be_taken_back_is_not_written() {
    let folder = tempfile::tempdir().unwrap();
    drop(Library::new(folder.path()));
    let (disturbed, ports) = Disturbed::new("", 0);
    let library = Library::open(folder.path(), ports);
    let read = |name: &str| fs::read(library.path(name)).unwrap();
    let original = JPEGS.map(read);
    disturbed.keeps_words.store(true, SeqCst);
    let run = library.save(NOTHING);
    let result = library.run(run);
    let codes: Vec<_> = result.skipped.iter().map(|file| file.code).collect();
    assert_eq!((result.saved, codes), (1, vec![ErrorCode::FormatUnsupported; 2]));
    assert_eq!(result.retryable, 0);
    assert!(JPEGS.map(read) == original);
    assert_eq!(library.photos(), set(&[&FILES[..], &["raw.xmp"]].concat()));
}

#[test]
#[ignore = "needs .local"]
fn a_full_drive_stops_the_save_until_there_is_room() {
    let folder = tempfile::tempdir().unwrap();
    drop(Library::new(folder.path()));
    let (disturbed, ports) = Disturbed::new("", 0);
    let library = Library::open(folder.path(), ports);
    disturbed.is_full.store(true, SeqCst);
    let run = library.begin(NOTHING);
    let mut work = FileWork::open(&library.engine.context, JobKind::Save, Scope { run }).unwrap();
    work.prepare().unwrap();
    let error = work.step(&|| true).unwrap_err();
    assert_eq!(error.code, ErrorCode::DiskFull);
    assert!(error.shortage.unwrap().missing.is_some());
    let result = library.run(run);
    assert_eq!((result.saved, result.failed, result.skipped), (0, vec![], vec![]));
    assert_eq!(library.photos(), set(&FILES));
    library.sql("UPDATE save_run SET status = 'done'");
    assert_eq!(library.run(run).retryable, 3, "not reached");

    disturbed.is_full.store(false, SeqCst);
    library.work(JobKind::Save, run);
    assert_eq!(library.run(run).saved, 3);
}

#[test]
#[ignore = "needs .local"]
fn a_half_replaced_photo_is_back_before_the_folders_are_scanned() {
    let folder = tempfile::tempdir().unwrap();
    let library = Library::new(folder.path());
    library.begin(NOTHING);
    drop(library);
    run_and_kill(folder.path(), "save", "in the middle of the swap");
    // Either of the two that were written at the same time.
    assert!(JPEGS.iter().any(|name| !folder.path().join(name).exists()));
    // An import was open too, and goes on by itself at the next start.
    let store = potoa_store::Store::open(&folder.path().join("test.db")).unwrap();
    let import = "INSERT INTO job (kind, status, scope, created_at) VALUES ('import', 'running', '{\"folder\":null}', 0)";
    store.write(|db| Ok(db.execute_batch(import)?)).unwrap();
    drop(store);

    let (disturbed, ports) = Disturbed::new("", 0);
    let library = Library::open(folder.path(), ports);
    while !library
        .engine
        .get_jobs()
        .unwrap()
        .jobs
        .iter()
        .all(|job| job.kind != JobKind::Import)
    {
        thread::sleep(Duration::from_millis(20));
    }
    let looks = disturbed.looks.lock().unwrap().clone();
    assert_eq!(looks[0], "renamed back", "{looks:?}");
    assert!(looks[1..].contains(&"stat"), "the scan has run");
    let present = "SELECT count(*) FROM photo_file WHERE path LIKE '%.jpg' AND status = 'present'";
    let store = &library.engine.context.store;
    let present: u32 = store
        .read(|db| Ok(db.query_row(present, [], |row| row.get(0))?))
        .unwrap();
    assert_eq!(present, 2);
}

// Crashes -------------------------------------------------------------------

/// Real tools that stop the process for good at one point.
struct Stopping {
    files: Arc<dyn FileSystem>,
    metadata: Arc<dyn MetadataTool>,
    folder: PathBuf,
    at: String,
}

impl Stopping {
    fn point(&self, name: &str) {
        if self.at == name {
            fs::write(self.folder.join("cache"), name).unwrap();
            loop {
                thread::sleep(Duration::from_secs(1));
            }
        }
    }
}

impl FileSystem for Stopping {
    fn stat(&self, path: &Path) -> AppResult<FileStat> {
        self.files.stat(path)
    }
    fn replace(&self, original: &Path, replacement: &Path, backup: &Path) -> AppResult<()> {
        self.point("before the swap");
        if self.at == "in the middle of the swap" {
            fs::rename(original, backup).unwrap();
        }
        self.point("in the middle of the swap");
        let is_first = !fs::read(replacement).unwrap().ends_with(EDIT);
        if is_first && self.at.starts_with("edited") {
            edit(original);
        }
        if !is_first && self.at == "edited, while it is put back" {
            fs::rename(original, backup).unwrap();
        }
        self.point("edited, while it is put back");
        self.files.replace(original, replacement, backup)?;
        self.point("after the swap");
        self.point("edited, after the swap");
        if !is_first {
            self.point("edited, after it is put back");
        }
        Ok(())
    }
    fn move_new(&self, from: &Path, to: &Path) -> AppResult<()> {
        self.point("before the sidecar is there");
        self.files.move_new(from, to)?;
        self.point("after the sidecar is there");
        Ok(())
    }
    fn flush(&self, path: &Path) -> AppResult<()> {
        self.files.flush(path)?;
        self.point("after the flush");
        Ok(())
    }
    fn sha256(&self, path: &Path) -> AppResult<String> {
        let hash = self.files.sha256(path)?;
        if path.extension().is_some_and(|end| end == "bak") {
            self.point("before the backup is removed");
        }
        Ok(hash)
    }
    fn free_space(&self, folder: &Path) -> AppResult<u64> {
        self.files.free_space(folder)
    }
    fn show_in_explorer(&self, _: &Path) -> AppResult<()> {
        Err(AppError::not_implemented("test"))
    }
}

impl MetadataTool for Stopping {
    fn read(&self, paths: &[&Path]) -> AppResult<Vec<AppResult<FileMetadata>>> {
        self.metadata.read(paths)
    }
    fn read_fields(&self, path: &Path) -> AppResult<WritableFields> {
        self.metadata.read_fields(path)
    }
    fn read_original(&self, path: &Path) -> AppResult<(WritableFields, Option<JpegBlocks>)> {
        self.metadata.read_original(path)
    }
    fn write_copy(
        &self,
        source: &Path,
        target: &Path,
        fields: &WritableFields,
        blocks: Option<&JpegBlocks>,
    ) -> AppResult<()> {
        self.metadata.write_copy(source, target, fields, blocks)?;
        if self.at == "after the copy" {
            // What ExifTool leaves when it is killed.
            let mut inner = target.as_os_str().to_owned();
            inner.push("_exiftool_tmp");
            fs::write(inner, "half").unwrap();
        }
        self.point("after the copy");
        Ok(())
    }
    fn verify_copy(
        &self,
        source: &Path,
        copy: &Path,
        fields: &WritableFields,
        blocks: Option<&JpegBlocks>,
    ) -> AppResult<()> {
        self.metadata.verify_copy(source, copy, fields, blocks)?;
        self.point("after the check");
        if copy.to_str().unwrap().contains(".back.") {
            self.point("after the trial");
        }
        Ok(())
    }
    fn create_sidecar(&self, target: &Path, fields: &WritableFields) -> AppResult<()> {
        self.metadata.create_sidecar(target, fields)?;
        self.point("after the sidecar is written");
        Ok(())
    }
    fn raw_preview(&self, path: &Path) -> AppResult<Vec<u8>> {
        self.metadata.raw_preview(path)
    }
}

const FOLDER: &str = "POTOA_TEST_FOLDER";
const STOP: &str = "POTOA_TEST_STOP";
const KIND: &str = "POTOA_TEST_KIND";

/// Not a test: the process that the next test kills.
#[test]
#[ignore = "run by another test"]
fn victim() {
    let Some(folder) = std::env::var_os(FOLDER).map(PathBuf::from) else {
        return;
    };
    let real = testing::ports();
    let stopping = Arc::new(Stopping {
        files: real.files.clone(),
        metadata: real.metadata.clone(),
        folder: folder.clone(),
        at: std::env::var(STOP).unwrap(),
    });
    let ports = Ports {
        files: stopping.clone(),
        metadata: stopping,
        ..real
    };
    let library = Library::open(&folder, ports);
    let run = SaveRunId(1);
    let restoring = std::env::var(KIND).unwrap() == "restore";
    library.work(
        if restoring {
            JobKind::Restore
        } else {
            JobKind::Save
        },
        run,
    );
}

fn run_and_kill(folder: &Path, kind: &str, stop: &str) {
    let sign = folder.join("cache");
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "save::tests::victim", "--ignored"])
        .envs([(STOP, stop), (KIND, kind)])
        .env(FOLDER, folder)
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    while !sign.exists() {
        assert_eq!(child.try_wait().unwrap(), None, "{kind}: never came to {stop}");
        thread::sleep(Duration::from_millis(20));
    }
    child.kill().unwrap();
    child.wait().unwrap();
    fs::remove_file(sign).unwrap();
}

#[test]
#[ignore = "needs .local"]
fn a_crash_at_any_step_leaves_whole_files() {
    let both = [
        "after the copy",
        "after the check",
        "after the flush",
        "before the swap",
        "in the middle of the swap",
        "before the backup is removed",
        "after the swap",
    ];
    let only_saves = ["after the trial"];
    let sidecar = [
        "after the sidecar is written",
        "before the sidecar is there",
        "after the sidecar is there",
    ];
    let saves = both
        .iter()
        .chain(&only_saves)
        .chain(&sidecar)
        .map(|stop| ("save", *stop));
    // Taking back a new sidecar moves it away first.
    let restores = both.iter().chain(&sidecar[1..]).map(|stop| ("restore", *stop));
    for (kind, stop) in saves.chain(restores) {
        let what = format!("{kind} killed {stop}");
        let folder = tempfile::tempdir().unwrap();
        let library = Library::new(folder.path());
        let original = JPEGS.map(|name| (library.fields(name), library.pixels(name), library.dates(name)));
        let run = library.begin(NOTHING);
        if kind == "restore" {
            library.work(JobKind::Save, run);
        }
        let old = JPEGS.map(|name| library.fields(name));
        drop(library);

        run_and_kill(folder.path(), kind, stop);

        // The next start puts everything right before anything else happens.
        let library = Library::open(folder.path(), testing::ports());
        let mut allowed = set(&FILES);
        if library.path("raw.xmp").exists() {
            allowed.insert("raw.xmp".to_owned());
        }
        assert_eq!(library.photos(), allowed, "{what}");
        for (index, name) in JPEGS.into_iter().enumerate() {
            let words = library.words(name);
            let is_new = words.contains(&"바다".to_owned()) == (kind == "save");
            assert!(library.fields(name) == old[index] || is_new, "{what}: {words:?}");
            assert!(library.pixels(name) == original[index].1, "{what}");
            assert_eq!(library.dates(name), original[index].2, "{what}");
        }

        if kind == "save" {
            library.work(JobKind::Save, run);
            let result = library.run(run);
            assert_eq!(
                (result.saved, result.failed, result.skipped),
                (3, vec![], vec![]),
                "{what}"
            );
            assert_eq!(library.words("tagged 사진.jpg"), ["가족여행", "바다"], "{what}");
            assert_eq!(library.words("raw.xmp"), ["바다"], "{what}");
        }
        library.work(JobKind::Restore, run);
        assert_eq!(library.run(run).restored, 3, "{what}");
        let end = JPEGS.map(|name| (library.fields(name), library.pixels(name), library.dates(name)));
        assert!(end == original, "{what}");
        assert_eq!(library.photos(), set(&FILES), "{what}");
    }
}

/// Another program changed each file right before it was replaced.
#[test]
#[ignore = "needs .local"]
fn a_crash_does_not_lose_what_another_program_wrote() {
    let stops = [
        "edited, after the swap",
        "edited, while it is put back",
        "edited, after it is put back",
    ];
    for (kind, stop) in stops.iter().flat_map(|stop| [("save", stop), ("restore", stop)]) {
        let what = format!("{kind} killed {stop}");
        let folder = tempfile::tempdir().unwrap();
        let library = Library::new(folder.path());
        let run = library.begin(NOTHING);
        if kind == "restore" {
            library.work(JobKind::Save, run);
        }
        let read = |name: &&str| fs::read(folder.path().join(name)).unwrap();
        let old = JPEGS.each_ref().map(read);
        drop(library);

        run_and_kill(folder.path(), kind, stop);

        let library = Library::open(folder.path(), testing::ports());
        let now = JPEGS.each_ref().map(read);
        assert!(now.iter().any(|bytes| bytes.ends_with(EDIT)), "{what}");
        for (old, now) in old.iter().zip(&now) {
            assert!(now == old || *now == [&old[..], EDIT].concat(), "{what}");
        }
        let left = library
            .photos()
            .into_iter()
            .filter(|name| name.starts_with(".potoa"));
        assert_eq!(left.count(), 0, "{what}");
    }
}
