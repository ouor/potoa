#![allow(clippy::unwrap_used)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File, FileTimes},
    os::windows::fs::{FileTimesExt, OpenOptionsExt},
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant, SystemTime},
};

use potoa_core::{
    date::PartialDate,
    ports::{Copied, CopyError, CopyFiles, CopyFolder, FileStat, FileSystem, SyncService},
    search::{DateCondition, UnsureMode},
};
use potoa_platform::WindowsFiles;
use potoa_store::library::{Stamp, path_key};

use super::{
    work::{CopyWork, Scope},
    *,
};
use crate::{
    Ports,
    jobs::{JobStatus, ResumeMode, Step, Work as _},
    testing,
};

/// Called with the point that is reached, the folder of the copies and the name there.
type Hook = dyn Fn(&str, &Path, &str) -> AppResult<()> + Send + Sync;

/// The real disk, with something that happens at certain points.
#[derive(Clone)]
struct Disturbed {
    hook: Arc<Hook>,
    free: Option<u64>,
    service: Option<SyncService>,
    /// A photo whose dates cannot be written.
    undated: Option<&'static str>,
}

impl CopyFiles for Disturbed {
    fn stat(&self, path: &Path) -> AppResult<FileStat> {
        CopyFiles::stat(&WindowsFiles, path)
    }
    fn free_space(&self, folder: &Path) -> AppResult<u64> {
        self.free
            .map_or_else(|| CopyFiles::free_space(&WindowsFiles, folder), Ok)
    }
    fn desktop(&self) -> Option<PathBuf> {
        None
    }
    fn sync_service(&self, _: &Path) -> Option<SyncService> {
        self.service.clone()
    }
    fn is_inside(&self, folder: &Path, others: &[PathBuf]) -> AppResult<bool> {
        WindowsFiles.is_inside(folder, others)
    }
    fn make_folder(&self, parent: &Path, name: &str) -> AppResult<bool> {
        WindowsFiles.make_folder(parent, name)
    }
    fn remove_empty_folder(&self, folder: &Path) -> AppResult<()> {
        WindowsFiles.remove_empty_folder(folder)
    }
    fn show_folder(&self, _: &Path) -> AppResult<()> {
        Ok(())
    }
    fn open_folder(&self, folder: &Path) -> AppResult<Option<Box<dyn CopyFolder>>> {
        let real = WindowsFiles.open_folder(folder)?;
        Ok(real.map(|real| -> Box<dyn CopyFolder> {
            Box::new(DisturbedFolder {
                real,
                path: folder.to_owned(),
                hook: self.hook.clone(),
                undated: self.undated,
            })
        }))
    }
}

struct DisturbedFolder {
    real: Box<dyn CopyFolder>,
    path: PathBuf,
    hook: Arc<Hook>,
    undated: Option<&'static str>,
}

impl CopyFolder for DisturbedFolder {
    fn copy_in(&self, source: &Path, name: &str) -> Result<Copied, CopyError> {
        (self.hook)("copy", &self.path, name).map_err(CopyError::Folder)?;
        let mut copied = self.real.copy_in(source, name)?;
        copied.is_dated &= self.undated.is_none_or(|undated| !source.ends_with(undated));
        (self.hook)("copied", &self.path, name).map_err(CopyError::Folder)?;
        Ok(copied)
    }
    fn has(&self, name: &str) -> AppResult<bool> {
        self.real.has(name)
    }
    fn sha256(&self, name: &str) -> AppResult<Option<String>> {
        self.real.sha256(name)
    }
    fn rename(&self, from: &str, to: &str) -> AppResult<bool> {
        (self.hook)("rename", &self.path, to)?;
        let done = self.real.rename(from, to)?;
        (self.hook)("renamed", &self.path, to)?;
        Ok(done)
    }
    fn remove_unfinished(&self, name: &str) -> AppResult<()> {
        self.real.remove_unfinished(name)
    }
}

fn disturbed(hook: impl Fn(&str, &Path, &str) -> AppResult<()> + Send + Sync + 'static) -> Disturbed {
    Disturbed {
        hook: Arc::new(hook),
        free: None,
        service: None,
        undated: None,
    }
}

fn ports(copies: Disturbed) -> Ports {
    Ports {
        copies: Arc::new(copies),
        ..testing::ports()
    }
}

fn calm() -> Ports {
    ports(disturbed(|_, _, _| Ok(())))
}

/// Everything about a file that must stay as it is.
type Look = (String, SystemTime, SystemTime, bool);

fn look(path: &Path) -> Look {
    let found = CopyFiles::stat(&WindowsFiles, path).unwrap();
    let hash = FileSystem::sha256(&WindowsFiles, path).unwrap();
    (hash, found.created, found.modified, found.read_only)
}

fn names_in(folder: &Path) -> BTreeSet<String> {
    let entries = fs::read_dir(folder).unwrap();
    entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// `photos` is registered, `out` is for the copies.
struct Library {
    root: PathBuf,
    engine: Engine,
}

impl Library {
    fn open(root: &Path, ports: Ports) -> Self {
        Self {
            root: root.to_owned(),
            engine: testing::engine(root, ports),
        }
    }

    /// Photo 1 is `files[0]` and so on. What follows a "+" is another file of that photo.
    fn new(root: &Path, ports: Ports, files: &[&str]) -> Self {
        fs::create_dir_all(root.join("photos")).unwrap();
        fs::create_dir(root.join("out")).unwrap();
        let library = Self::open(root, ports);
        library.register(1, "photos");
        let mut file = 0;
        for (index, names) in files.iter().enumerate() {
            let photo = index as u32 + 1;
            let main = path_key(library.photo(names.split('+').next().unwrap()).to_str().unwrap());
            let (folder_key, name_key) = main.rsplit_once('\\').unwrap();
            let format = if names.contains(".cr2") { "raw" } else { "jpeg" };
            library.sql(&format!(
                "INSERT INTO photo (id, fingerprint, format, width, height, main_folder_key, main_name_key,
                     ratio, created_at, visible)
                 VALUES ({photo}, '{photo}', '{format}', 64, 48, '{folder_key}', '{name_key}', 1, 0, 1)"
            ));
            for name in names.split('+') {
                file += 1;
                let path = library.photo(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                library.write(name, &format!("photo {photo} "));
                let stamp = library.stamp(name);
                let text = path.to_str().unwrap();
                library.sql(&format!(
                    "INSERT INTO photo_file (id, photo_id, folder_id, path, path_key, size, modified_ns, status,
                         fields, parsed_name, rules_version, origin)
                     VALUES ({file}, {photo}, 1, '{text}', '{}', {}, {}, 'present', '{{}}', '', 0, 'unknown')",
                    path_key(text),
                    stamp.size,
                    stamp.modified_ns,
                ));
            }
        }
        library
    }

    fn register(&self, id: u32, name: &str) {
        let path = self.root.join(name);
        let text = path.to_str().unwrap();
        self.sql(&format!(
            "INSERT INTO folder (id, path, path_key) VALUES ({id}, '{text}', '{}')",
            path_key(text)
        ));
    }

    fn sql(&self, sql: &str) {
        let store = &self.engine.context.store;
        store.write(|db| Ok(db.execute_batch(sql)?)).unwrap();
    }

    fn photo(&self, name: &str) -> PathBuf {
        self.root.join("photos").join(name)
    }

    fn out(&self) -> PathBuf {
        self.root.join("out")
    }

    fn stamp(&self, name: &str) -> Stamp {
        Stamp::of(&CopyFiles::stat(&WindowsFiles, &self.photo(name)).unwrap())
    }

    /// With old dates and more content than fits into one read.
    fn write(&self, name: &str, text: &str) {
        let path = self.photo(name);
        fs::write(&path, text.repeat(200_000)).unwrap();
        let day = |n: u64| SystemTime::UNIX_EPOCH + Duration::from_secs(1_500_000_000 + n * 86_400);
        let times = FileTimes::new().set_created(day(1)).set_modified(day(0));
        let file = File::options().write(true).open(&path).unwrap();
        file.set_times(times).unwrap();
    }

    fn chosen(&self) -> CopyTarget {
        let store = &self.engine.context.store;
        CopyTarget {
            query: SearchQuery::default(),
            photos: store.read(potoa_store::save::all_photos).unwrap(),
        }
    }

    fn preview(&self, name: &str) -> CopyPreview {
        let place = self.out().to_str().unwrap().to_owned();
        self.engine
            .preview_copy(self.chosen(), Some(place), Some(name.to_owned()))
            .unwrap()
    }

    /// What `start_copy` does, without a scheduler.
    fn begin(&self) -> CopyRunId {
        let folder = self.out().join("new");
        fs::create_dir(&folder).unwrap();
        let photos = self.chosen().photos;
        let store = &self.engine.context.store;
        store
            .write(|db| rows::start(db, folder.to_str().unwrap(), "0123456789abcdef", None, &photos))
            .unwrap()
    }

    fn work(&self, run: CopyRunId) -> AppResult<()> {
        let mut work = CopyWork::open(&self.engine.context, Scope { run })?;
        work.prepare()?;
        while work.step(&|| true)? == Step::More {}
        assert_eq!(work.progress().left, Some(0));
        Ok(())
    }

    fn run(&self) -> CopyRun {
        self.engine.list_copy_runs().unwrap().remove(0)
    }

    fn wait(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < Duration::from_secs(20), "never {what}");
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn codes(&self) -> Vec<(u32, ErrorCode)> {
        let failed = self.run().failed.into_iter();
        failed.map(|failed| (failed.photo.0, failed.code)).collect()
    }
}

#[test]
fn copies_are_like_the_originals_which_stay_as_they_are() {
    let root = tempfile::tempdir().unwrap();
    let files = [
        "a/IMG.jpg",
        "b/img.JPG",
        "a/DSC.cr2",
        "b/DSC.cr2",
        "c/바다 🌊.jpg+c/copy.jpg",
        "c/no ending",
    ];
    let library = Library::new(root.path(), calm(), &files);
    library.write("a/DSC.xmp", "first");
    library.write("b/DSC.xmp", "second");
    let mut read_only = fs::metadata(library.photo("a/IMG.jpg")).unwrap().permissions();
    read_only.set_readonly(true);
    fs::set_permissions(library.photo("a/IMG.jpg"), read_only).unwrap();
    let pairs = [
        ("a/IMG.jpg", "IMG.jpg"),
        ("b/img.JPG", "img (2).JPG"),
        ("a/DSC.cr2", "DSC.cr2"),
        ("a/DSC.xmp", "DSC.xmp"),
        ("b/DSC.cr2", "DSC (2).cr2"),
        ("b/DSC.xmp", "DSC (2).xmp"),
        ("c/copy.jpg", "copy.jpg"),
        ("c/no ending", "no ending"),
    ];
    let before = pairs.map(|(photo, _)| look(&library.photo(photo)));

    let preview = library.preview("바다: 2019년?");
    assert_eq!((preview.photos, preview.bytes), (6, 9_600_000));
    assert_eq!((preview.name.as_str(), preview.problem), ("바다 2019년", None));
    assert!(names_in(&library.out()).is_empty());
    library.engine.start_copy(preview.id).unwrap();
    library.wait("finished", |library| !library.run().is_open);

    let folder = library.out().join("바다 2019년");
    assert_eq!(names_in(&folder), set(&pairs.map(|(_, copy)| copy)));
    for ((photo, copy), before) in pairs.iter().zip(&before) {
        assert_eq!(&look(&library.photo(photo)), before, "{photo} changed");
        let copy_look = look(&folder.join(copy));
        assert_eq!(
            (&copy_look.0, copy_look.1, copy_look.2),
            (&before.0, before.1, before.2)
        );
    }
    let run = library.run();
    assert_eq!(run.folder, folder.to_str().unwrap());
    assert_eq!((run.photos, run.copied, run.retryable), (6, 6, 0));
    let again = library.engine.retry_copy(run.id).unwrap_err();
    assert_eq!(again.code, ErrorCode::Stale);
}

#[test]
fn a_folder_that_is_there_is_never_used() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::new(root.path(), calm(), &["a.jpg"]);
    fs::write(library.out().join("바다"), "a file").unwrap();
    let preview = library.preview("바다");
    assert_eq!(preview.name, "바다 (2)");
    // Between the preview and the start.
    fs::create_dir(library.out().join("바다 (2)")).unwrap();
    library.engine.start_copy(preview.id).unwrap();
    assert_eq!(
        library.engine.start_copy(preview.id).unwrap_err().code,
        ErrorCode::Stale
    );
    library.wait("finished", |library| !library.run().is_open);
    assert_eq!(names_in(&library.out().join("바다 (3)")), set(&["a.jpg"]));
    assert!(names_in(&library.out().join("바다 (2)")).is_empty());
    // The next one is suggested there too.
    let next = library.engine.preview_copy(library.chosen(), None, None).unwrap();
    assert_eq!(Path::new(&next.place), library.out());
    assert_eq!(next.name, format!("포토아 사진 {}", now().date()));
}

#[test]
fn a_folder_that_is_uploaded_says_so_and_still_takes_copies() {
    let root = tempfile::tempdir().unwrap();
    for (n, name) in [Some("OneDrive".to_owned()), None].into_iter().enumerate() {
        let root = root.path().join(n.to_string());
        let synced = Disturbed {
            service: Some(SyncService { name: name.clone() }),
            ..disturbed(|_, _, _| Ok(()))
        };
        let library = Library::new(&root, ports(synced), &["a.jpg"]);
        let preview = library.preview("new");
        let uploads = Some(CopyUploads { service: name });
        assert_eq!(preview.uploads, uploads);
        assert_eq!(preview.problem, None);
        library.engine.start_copy(preview.id).unwrap();
        library.wait("finished", |library| !library.run().is_open);
        assert_eq!(library.run().copied, 1);
        drop(library);
        // Also when the app was opened again since, whatever Windows says then.
        assert_eq!(Library::open(&root, calm()).run().uploads, uploads);
    }
    let library = Library::open(&root.path().join("0"), calm());
    let preview = library.preview("new");
    assert_eq!(preview.uploads, None);
    library.engine.start_copy(preview.id).unwrap();
    assert_eq!(library.run().uploads, None);
}

#[test]
fn what_is_copied_and_how_it_is_called_comes_from_the_search() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::new(root.path(), calm(), &["a.jpg", "b.jpg", "c.jpg"]);
    library.sql(
        "INSERT INTO tag (id, name, kind, scope, status, enabled, strictness, position)
             VALUES (900, 'test', 'choice', 'everything', 'active', 1, 'normal', 900);
         INSERT INTO tag_value (id, tag_id, key, label, role, keyword, position)
             VALUES (901, 900, 'sea', '바다', 'normal', '바다', 0);
         INSERT INTO photo_tag (photo_id, tag_id, state, value_id)
             VALUES (1, 900, 'human', 901), (2, 900, 'unsure', 901);",
    );
    let place = library.out().to_str().unwrap().to_owned();
    let preview = |query: &SearchQuery, photos: &[u32]| {
        let target = CopyTarget {
            query: query.clone(),
            photos: photos.iter().map(|&photo| PhotoId(photo)).collect(),
        };
        library.engine.preview_copy(target, Some(place.clone()), None)
    };
    let mut query = SearchQuery {
        values: vec![potoa_core::search::TagValueRef {
            tag: potoa_core::ids::TagId(900),
            value: potoa_core::ids::ValueId(901),
        }],
        ..SearchQuery::default()
    };
    let sure = preview(&query, &[1]).unwrap();
    assert_eq!((sure.photos, sure.unsure, sure.name.as_str()), (1, 0, "바다"));
    query.unsure = UnsureMode::Include;
    let both = preview(&query, &[1, 2]).unwrap();
    assert_eq!((both.photos, both.unsure), (2, 1));
    let one = preview(&query, &[2, 2, 77]).unwrap();
    assert_eq!((one.photos, one.unsure), (1, 1));
    let year: PartialDate = "2019".parse().unwrap();
    query.dates = vec![DateCondition::Range { from: year, to: year }];
    let dated = preview(&query, &[1]).unwrap();
    assert_eq!(dated.name, "바다 2019년");
    // The search alone chooses nothing, although it finds something.
    for nothing in [&[][..], &[77]] {
        assert_eq!(
            preview(&query, nothing).unwrap_err().field.as_deref(),
            Some("photos")
        );
    }
}

#[test]
fn photos_out_of_reach_are_passed_over_and_can_be_tried_again() {
    let root = tempfile::tempdir().unwrap();
    let files = [
        "gone.jpg",
        "cloud.jpg",
        "held.jpg",
        "gone too.jpg+other.jpg",
        "good.jpg",
        "usb.jpg",
    ];
    let library = Library::new(root.path(), calm(), &files);
    let moved = library.photo("moved.jpg");
    fs::rename(library.photo("gone.jpg"), &moved).unwrap();
    fs::remove_file(library.photo("gone too.jpg")).unwrap();
    let attrib = |change: &str| {
        let done = Command::new("attrib")
            .arg(change)
            .arg(library.photo("cloud.jpg"))
            .output();
        assert!(done.unwrap().stdout.is_empty());
    };
    attrib("+O");
    library.register(2, "drive");
    library.sql("UPDATE photo_file SET folder_id = 2 WHERE photo_id = 6");
    fs::remove_file(library.photo("usb.jpg")).unwrap();
    let held = File::options()
        .read(true)
        .share_mode(0)
        .open(library.photo("held.jpg"))
        .unwrap();

    let run = library.begin();
    library.work(run).unwrap();
    use ErrorCode::*;
    let mut codes = library.codes();
    codes.sort_by_key(|(photo, _)| *photo);
    assert_eq!(
        codes,
        [
            (1, FileMissing),
            (2, FileCloudOnly),
            (3, FileInUse),
            (6, FolderDisconnected)
        ]
    );
    let folder = library.out().join("new");
    assert_eq!(names_in(&folder), set(&["other.jpg", "good.jpg"]));
    let first = look(&folder.join("good.jpg"));
    let failed = library.run();
    assert_eq!((failed.copied, failed.retryable), (2, 4));
    assert!(
        failed
            .failed
            .iter()
            .all(|one| one.path.is_some() && one.file.is_some())
    );

    drop(held);
    attrib("-O");
    fs::rename(&moved, library.photo("gone.jpg")).unwrap();
    library.engine.retry_copy(run).unwrap();
    library.wait("finished", |library| !library.run().is_open);
    assert_eq!(library.codes(), [(6, FolderDisconnected)]);
    let all = ["other.jpg", "good.jpg", "gone.jpg", "cloud.jpg", "held.jpg"];
    assert_eq!(names_in(&folder), set(&all));
    assert_eq!(look(&folder.join("good.jpg")), first);
}

#[test]
fn another_photo_under_the_same_name_is_not_copied_unseen() {
    let root = tempfile::tempdir().unwrap();
    let files = ["swapped.jpg", "good.jpg", "tagged.jpg"];
    let library = Library::new(root.path(), calm(), &files);
    let changed = library.photo("swapped.jpg");
    fs::write(&changed, "another picture").unwrap();
    // What a save of tags leaves: another content, which the app knows.
    library.write("tagged.jpg", "with tags ");
    let known = library.stamp("tagged.jpg");
    library.sql(&format!(
        "UPDATE photo_file SET size = {}, modified_ns = {} WHERE photo_id = 3",
        known.size, known.modified_ns
    ));

    library.engine.start_copy(library.preview("new").id).unwrap();
    library.wait("finished", |library| !library.run().is_open);
    assert_eq!(library.codes(), [(1, ErrorCode::FileChanged)]);
    let folder = library.out().join("new");
    assert_eq!(names_in(&folder), set(&["good.jpg", "tagged.jpg"]));
    // The folders are looked through, so that the user sees what it is now.
    let store = &library.engine.context.store;
    let imports = "SELECT count(*) FROM job WHERE kind = 'import'";
    let count = || store.read(|db| Ok(db.query_row(imports, [], |row| row.get::<_, u32>(0))?));
    library.wait("looked", |_| count().unwrap() == 1);
}

#[test]
fn one_photo_with_impossible_dates_does_not_hold_up_the_others() {
    let root = tempfile::tempdir().unwrap();
    let undated = Disturbed {
        undated: Some("a.jpg"),
        ..disturbed(|_, _, _| Ok(()))
    };
    let library = Library::new(root.path(), ports(undated), &["a.jpg", "b.jpg"]);
    let run = library.begin();
    library.work(run).unwrap();
    assert_eq!(names_in(&library.out().join("new")), set(&["a.jpg", "b.jpg"]));
    let run = library.run();
    assert_eq!((run.copied, run.undated, run.failed.len()), (2, 1, 0));
}

#[test]
fn a_strange_error_is_the_problem_of_one_photo_until_it_happens_again_and_again() {
    let root = tempfile::tempdir().unwrap();
    let files: Vec<_> = (1..=12).map(|n| format!("{n}.jpg")).collect();
    let files: Vec<_> = files.iter().map(String::as_str).collect();
    let strange = |photos: &'static [u32]| {
        disturbed(move |point, folder, name| {
            let is_one = |photo: &u32| name.ends_with(&format!("-{photo}-0.tmp"));
            if point == "copy" && photos.iter().any(is_one) {
                fs::write(folder.join(name), "half").unwrap();
                return Err(AppError::new(ErrorCode::Internal, "test"));
            }
            Ok(())
        })
    };
    let library = Library::new(root.path(), ports(strange(&[1, 3, 4])), &files);
    let run = library.begin();
    library.work(run).unwrap();
    assert_eq!(
        library.codes(),
        [1, 3, 4].map(|photo| (photo, ErrorCode::Internal))
    );
    assert_eq!(names_in(&library.out().join("new")).len(), 9);
    drop(library);

    let library = Library::open(root.path(), ports(strange(&[2, 3, 4, 5, 6, 7, 8])));
    fs::rename(library.out().join("new"), library.out().join("old")).unwrap();
    let run = library.begin();
    assert_eq!(library.work(run).unwrap_err().code, ErrorCode::Internal);
    assert_eq!((library.run().copied, library.run().failed.len()), (1, 5));
    assert_eq!(names_in(&library.out().join("new")), set(&["1.jpg"]));
}

#[test]
fn a_copy_that_cannot_be_recorded_leaves_no_folder() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::new(root.path(), calm(), &["a.jpg"]);
    for table in ["copy_item", "job"] {
        library.sql(&format!(
            "CREATE TRIGGER broken BEFORE INSERT ON {table} BEGIN SELECT RAISE(ABORT, 'test'); END"
        ));
        let preview = library.preview("new");
        assert_eq!(preview.name, "new", "{table}");
        library.engine.start_copy(preview.id).unwrap_err();
        assert!(names_in(&library.out()).is_empty(), "{table}");
        assert!(library.engine.list_copy_runs().unwrap().is_empty());
        library.sql("DROP TRIGGER broken");
    }
}

#[test]
fn a_full_drive_stops_before_the_start_or_in_the_middle() {
    let root = tempfile::tempdir().unwrap();
    let little = Disturbed {
        free: Some(SPARE + 3_199_999),
        ..disturbed(|_, _, _| Ok(()))
    };
    let library = Library::new(root.path(), ports(little), &["a.jpg", "b.jpg"]);
    let preview = library.preview("new");
    assert_eq!(preview.problem, Some(ErrorCode::DiskFull));
    let error = library.engine.start_copy(preview.id).unwrap_err();
    assert_eq!(error.shortage.unwrap().missing, Some(1));
    // Still the one on the screen.
    let again = library.engine.start_copy(preview.id).unwrap_err();
    assert_eq!(again.code, ErrorCode::DiskFull);
    assert!(names_in(&library.out()).is_empty());
    drop(library);

    let copied = AtomicUsize::new(0);
    let full = disturbed(move |point, folder, name| {
        if point == "copy" && copied.fetch_add(1, Ordering::Relaxed) == 1 {
            fs::write(folder.join(name), "half").unwrap();
            return Err(AppError::new(ErrorCode::DiskFull, "test"));
        }
        Ok(())
    });
    let library = Library::open(root.path(), ports(full));
    let run = library.begin();
    let error = library.work(run).unwrap_err();
    assert_eq!(
        (error.code, error.shortage.is_some()),
        (ErrorCode::DiskFull, true)
    );
    let folder = library.out().join("new");
    assert_eq!(names_in(&folder), set(&["a.jpg"]));
    assert_eq!((library.run().copied, library.run().failed.len()), (1, 0));
    library.work(run).unwrap();
    assert_eq!(names_in(&folder), set(&["a.jpg", "b.jpg"]));
}

#[test]
fn a_folder_that_goes_away_gets_the_rest_when_it_is_back() {
    let root = tempfile::tempdir().unwrap();
    let away = root.path().join("away");
    let copied = AtomicUsize::new(0);
    let unplugged = disturbed({
        let away = away.clone();
        move |point, folder, _| {
            // The first photo has its name, the second one is still unfinished.
            if point == "copied" && copied.fetch_add(1, Ordering::Relaxed) == 1 {
                fs::rename(folder, &away).unwrap();
            }
            Ok(())
        }
    });
    let library = Library::new(root.path(), ports(unplugged), &["a.jpg", "b.jpg", "c.jpg"]);
    let run = library.begin();
    let folder = library.out().join("new");
    assert_eq!(library.work(run).unwrap_err().code, ErrorCode::FolderDisconnected);
    assert_eq!(library.work(run).unwrap_err().code, ErrorCode::FolderDisconnected);
    assert!(!folder.exists());
    assert_eq!(names_in(&away).len(), 2);
    fs::rename(&away, &folder).unwrap();
    library.work(run).unwrap();
    assert_eq!(names_in(&folder), set(&["a.jpg", "b.jpg", "c.jpg"]));
    assert_eq!(library.run().copied, 3);
}

/// Takes away the right to make files and folders until it is dropped.
struct Locked(PathBuf);

impl Locked {
    fn new(folder: &Path) -> Self {
        let locked = Self(folder.to_owned());
        locked.icacls(&["/deny", "*S-1-1-0:(WD,AD)"]);
        locked
    }
    fn icacls(&self, change: &[&str]) {
        let done = Command::new("icacls").arg(&self.0).args(change).output().unwrap();
        assert!(done.status.success());
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        self.icacls(&["/remove:d", "*S-1-1-0"]);
    }
}

#[test]
fn a_folder_without_the_right_to_write_says_so() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::new(root.path(), calm(), &["a.jpg"]);
    let locked = Locked::new(&library.out());
    let preview = library.preview("new");
    let error = library.engine.start_copy(preview.id).unwrap_err();
    assert_eq!(error.code, ErrorCode::FolderReadOnly);
    drop(locked);

    let run = library.begin();
    let folder = library.out().join("new");
    let locked = Locked::new(&folder);
    assert_eq!(library.work(run).unwrap_err().code, ErrorCode::FolderReadOnly);
    drop(locked);
    library.work(run).unwrap();
    assert_eq!(names_in(&folder), set(&["a.jpg"]));
}

#[test]
fn copies_never_go_into_the_library() {
    let root = tempfile::tempdir().unwrap();
    let library = Library::new(root.path(), calm(), &["sub/a.jpg"]);
    let link = root.path().join("link");
    let made = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(&link)
        .arg(library.photo("sub"))
        .output();
    assert!(made.unwrap().status.success());
    let photos = library.photo("");
    let upper = photos.to_str().unwrap().to_uppercase();
    for place in [upper.as_str(), link.to_str().unwrap()] {
        let place = Some(place.to_owned());
        let preview = library
            .engine
            .preview_copy(library.chosen(), place, None)
            .unwrap();
        assert_eq!(preview.problem, Some(ErrorCode::FolderInLibrary));
        let error = library.engine.start_copy(preview.id).unwrap_err();
        assert_eq!(error.code, ErrorCode::FolderInLibrary);
    }
    assert_eq!(names_in(&library.photo("sub")), set(&["a.jpg"]));
    // Registered while the copy was paused.
    let run = library.begin();
    library.register(2, "out");
    assert_eq!(library.work(run).unwrap_err().code, ErrorCode::FolderInLibrary);
    assert!(names_in(&library.out().join("new")).is_empty());

    let nowhere = Some(root.path().join("nowhere").to_str().unwrap().to_owned());
    let preview = library
        .engine
        .preview_copy(library.chosen(), nowhere, None)
        .unwrap();
    assert_eq!(preview.problem, Some(ErrorCode::FolderDisconnected));
}

#[test]
fn a_name_that_somebody_takes_first_is_left_alone() {
    let root = tempfile::tempdir().unwrap();
    // Just before Windows is asked for the name, after the look whether it is free.
    let taken = disturbed(|point, folder, name| {
        if point == "rename" && ["a.jpg", "DSC.xmp"].contains(&name) {
            fs::write(folder.join(name), "somebody's").unwrap();
        }
        Ok(())
    });
    let library = Library::new(root.path(), ports(taken), &["a.jpg", "DSC.cr2"]);
    library.write("DSC.xmp", "words");
    let run = library.begin();
    library.work(run).unwrap();
    let folder = library.out().join("new");
    let all = ["a.jpg", "a (2).jpg", "DSC.xmp", "DSC (2).cr2", "DSC (2).xmp"];
    assert_eq!(names_in(&folder), set(&all));
    for name in ["a.jpg", "DSC.xmp"] {
        assert_eq!(fs::read_to_string(folder.join(name)).unwrap(), "somebody's");
    }
    assert_eq!(look(&folder.join("a (2).jpg")).0, look(&library.photo("a.jpg")).0);
}

#[test]
fn a_cancelled_copy_keeps_what_is_finished_and_nothing_else() {
    let root = tempfile::tempdir().unwrap();
    let slow = disturbed(|point, _, _| {
        if point == "copied" {
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    });
    let files: Vec<_> = (0..40).map(|n| format!("{n}.jpg")).collect();
    let files: Vec<_> = files.iter().map(String::as_str).collect();
    let library = Library::new(root.path(), ports(slow), &files);
    let job = library.engine.start_copy(library.preview("new").id).unwrap();
    library.wait("in the middle", |library| library.run().copied >= 3);
    library.engine.cancel_job(job).unwrap();
    assert!(!library.run().is_open);
    // The photo in flight still gets finished.
    library.engine.stop_all().unwrap();
    let run = library.run();
    assert!((3..40).contains(&run.copied));
    assert_eq!(run.retryable, 40 - run.copied);
    let names = names_in(&library.out().join("new"));
    assert_eq!(names.len(), run.copied as usize);
    assert!(names.iter().all(|name| name.ends_with(".jpg")));
}

const FOLDER: &str = "POTOA_TEST_FOLDER";
const STOP: &str = "POTOA_TEST_STOP";

/// Not a test: the process that the next test kills.
#[test]
#[ignore = "run by another test"]
fn victim() {
    let Some(root) = std::env::var_os(FOLDER).map(PathBuf::from) else {
        return;
    };
    let stop = std::env::var(STOP).unwrap();
    let sign = root.join("sign");
    let hook = disturbed(move |point, folder, name| {
        if format!("{point} {name}") == stop {
            if point == "copy" {
                fs::write(folder.join(name), "half").unwrap();
            }
            fs::write(&sign, "").unwrap();
            thread::sleep(Duration::from_secs(60));
        }
        Ok(())
    });
    let library = Library::open(&root, ports(hook));
    library.work(CopyRunId(1)).unwrap();
}

#[test]
fn a_crash_at_any_step_leaves_nothing_half_done() {
    let temp = |photo: u32, part| format!(".potoa-copy-0123456789abcdef-{photo}-{part}.tmp");
    let stops = [
        (format!("copy {}", temp(1, 0)), 0),
        (format!("copied {}", temp(1, 0)), 0),
        ("rename a.jpg".to_owned(), 0),
        ("renamed a.jpg".to_owned(), 1),
        (format!("copy {}", temp(2, 1)), 1),
        ("rename DSC (2).cr2".to_owned(), 1),
        // The photo has its name, its words not yet.
        ("renamed DSC (2).cr2".to_owned(), 1),
        ("renamed DSC (2).xmp".to_owned(), 2),
    ];
    for (stop, copied) in stops {
        let root = tempfile::tempdir().unwrap();
        let library = Library::new(root.path(), calm(), &["a.jpg", "DSC.cr2"]);
        library.write("DSC.xmp", "words");
        library.begin();
        let folder = library.out().join("new");
        // Of the user, with names that would be next.
        fs::write(folder.join("DSC.cr2"), "mine").unwrap();
        fs::write(folder.join(".potoa-copy-notes.tmp"), "mine").unwrap();
        let mine = set(&["DSC.cr2", ".potoa-copy-notes.tmp"]);
        drop(library);

        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "copy::tests::victim", "--ignored"])
            .env(STOP, &stop)
            .env(FOLDER, root.path())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let start = Instant::now();
        while !root.path().join("sign").exists() {
            assert!(start.elapsed() < Duration::from_secs(30), "never came to {stop}");
            thread::sleep(Duration::from_millis(10));
        }
        child.kill().unwrap();
        child.wait().unwrap();

        // Only the start of the app.
        let library = Library::open(root.path(), calm());
        let run = library.run();
        assert_eq!(run.copied, copied, "{stop}");
        let finished: &[&str] = match copied {
            0 => &[],
            1 => &["a.jpg"],
            _ => &["a.jpg", "DSC (2).cr2", "DSC (2).xmp"],
        };
        let expected: BTreeSet<_> = set(finished).union(&mine).cloned().collect();
        assert_eq!(names_in(&folder), expected, "{stop}");
        library.work(run.id).unwrap();
        let all = set(&["a.jpg", "DSC (2).cr2", "DSC (2).xmp"]);
        assert_eq!(names_in(&folder), all.union(&mine).cloned().collect(), "{stop}");
        assert_eq!(fs::read_to_string(folder.join("DSC.cr2")).unwrap(), "mine");
        for (photo, copy) in [
            ("a.jpg", "a.jpg"),
            ("DSC.cr2", "DSC (2).cr2"),
            ("DSC.xmp", "DSC (2).xmp"),
        ] {
            assert_eq!(look(&library.photo(photo)), look(&folder.join(copy)), "{stop}");
        }
    }
}

#[test]
fn a_copy_waits_for_the_user_after_the_app_was_closed() {
    let root = tempfile::tempdir().unwrap();
    let slow = disturbed(|_, _, _| {
        thread::sleep(Duration::from_millis(20));
        Ok(())
    });
    let files: Vec<_> = (0..20).map(|n| format!("{n}.jpg")).collect();
    let files: Vec<_> = files.iter().map(String::as_str).collect();
    let library = Library::new(root.path(), ports(slow), &files);
    let job = library.engine.start_copy(library.preview("new").id).unwrap();
    library.wait("begun", |library| library.run().copied > 0);
    drop(library);

    let library = Library::open(root.path(), calm());
    let copied = library.run().copied;
    assert!(copied < 20);
    assert_eq!(
        library.engine.get_jobs().unwrap().jobs[0].status,
        JobStatus::Interrupted
    );
    thread::sleep(Duration::from_millis(200));
    assert_eq!(library.run().copied, copied);
    library.engine.resume_job(job, ResumeMode::Normal).unwrap();
    library.wait("finished", |library| !library.run().is_open);
    assert_eq!(library.run().copied, 20);
    assert_eq!(names_in(&library.out().join("new")).len(), 20);
}

/// `cargo test --release -p potoa-engine --lib how_long_copies_take -- --ignored --nocapture`
#[test]
#[ignore = "measures with photos/coco"]
fn how_long_copies_take() {
    let photos = testing::dev_assets().join("photos/coco");
    let mut paths: Vec<_> = fs::read_dir(photos)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|end| end == "jpg"))
        .collect();
    paths.sort();
    paths.truncate(300);
    assert_eq!(paths.len(), 300);
    let root = tempfile::tempdir().unwrap();
    let names: Vec<_> = (0..300).map(|n| format!("{n}.jpg")).collect();
    let names: Vec<_> = names.iter().map(String::as_str).collect();
    let library = Library::new(root.path(), calm(), &names);
    let mut bytes = 0;
    let mut before = BTreeMap::new();
    for (name, path) in names.iter().zip(&paths) {
        bytes += fs::copy(path, library.photo(name)).unwrap();
        before.insert(*name, look(&library.photo(name)));
    }
    let run = library.begin();
    let start = Instant::now();
    library.work(run).unwrap();
    println!("300 photos, {} MB: {:?}", bytes / 1_000_000, start.elapsed());
    assert_eq!(library.run().copied, 300);
    for (name, before) in before {
        assert_eq!(look(&library.photo(name)), before);
        assert_eq!(look(&library.out().join("new").join(name)), before);
    }
}
