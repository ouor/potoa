//! The engine on a temporary folder, with a scan that can be waited for.
#![allow(dead_code, clippy::unwrap_used)] // Every test file uses some of it.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use potoa_core::{
    ids::{FileId, PersonId, PhotoId},
    photo::Coordinates,
    ports::{FileSystem, MetadataTool, PlaceLookup, PlaceNames},
    search::{SearchQuery, TagValueRef},
};
use potoa_engine::{Engine, Event, EventSink, Ports, jobs::JobStatus, search::SearchResult};
use potoa_store::{
    Store, Transaction,
    library::path_key,
    save::{self, Written},
};
use potoa_testkit::{FakeDecoder, FakeDisk, FakeFaces, FakeModels, FakePower, FakeWorld};
use tempfile::TempDir;

/// Whether the window heard of any job.
#[derive(Default)]
pub struct Told(AtomicBool);

impl EventSink for Told {
    fn emit(&self, event: Event) {
        if matches!(event, Event::Jobs { overview } if !overview.jobs.is_empty()) {
            self.0.store(true, Ordering::SeqCst);
        }
    }
}

impl Told {
    pub fn take(&self) -> bool {
        self.0.swap(false, Ordering::SeqCst)
    }
}

struct Jeju;

impl PlaceLookup for Jeju {
    fn lookup(&self, _: Coordinates) -> Option<PlaceNames> {
        Some(PlaceNames {
            country_code: "KR".into(),
            country: "대한민국".into(),
            region: Some("제주특별자치도".into()),
            city: Some("서귀포시".into()),
        })
    }

    fn is_place(&self, text: &str) -> bool {
        text == "제주도"
    }
}

pub struct App {
    pub engine: Engine,
    ports: Ports,
    pub told: Arc<Told>,
    pub store: Arc<Store>,
    pub disk: FakeDisk,
    pub faces: FakeFaces,
    pub folder: TempDir,
}

impl App {
    /// With descriptions of photos in place of photos, see [`FakeDisk`].
    pub fn new() -> Self {
        let disk = FakeDisk::default();
        Self::with(
            Arc::new(disk.clone()),
            Arc::new(disk.clone()),
            Arc::new(Jeju),
            disk,
        )
    }

    pub fn with_real(
        files: Arc<dyn FileSystem>,
        metadata: Arc<dyn MetadataTool>,
        places: Arc<dyn PlaceLookup>,
    ) -> Self {
        Self::with(files, metadata, places, FakeDisk::default())
    }

    fn with(
        files: Arc<dyn FileSystem>,
        metadata: Arc<dyn MetadataTool>,
        places: Arc<dyn PlaceLookup>,
        disk: FakeDisk,
    ) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&folder.path().join("potoa.db")).unwrap());
        let faces = FakeFaces::default();
        let ports = Ports {
            files,
            copies: Arc::new(potoa_platform::WindowsFiles),
            power: Arc::new(FakePower::default()),
            metadata,
            decoder: Arc::new(FakeDecoder::default()),
            models: Arc::new(FakeModels::new([])),
            assets: Arc::new(FakeWorld),
            places: Some(places),
            faces: Some(Arc::new(faces.clone())),
        };
        let cache = folder.path().join("cache");
        let told = Arc::new(Told::default());
        let engine = Engine::new(store.clone(), ports.clone(), told.clone(), cache).unwrap();
        fs::create_dir(folder.path().join("photos")).unwrap();
        Self {
            engine,
            ports,
            told,
            store,
            disk,
            faces,
            folder,
        }
    }

    /// The app opened again, once this engine has stopped.
    pub fn next_start(&self) -> Engine {
        let cache = self.folder.path().join("cache");
        Engine::new(self.store.clone(), self.ports.clone(), self.told.clone(), cache).unwrap()
    }

    pub fn photos(&self) -> PathBuf {
        self.folder.path().join("photos")
    }

    pub fn file(&self, name: &str, text: &str) {
        let path = self.photos().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// The only photo with such a file.
    pub fn photo_at(&self, name: &str) -> PhotoId {
        self.at(name).1
    }

    fn at(&self, name: &str) -> (FileId, PhotoId) {
        let key = path_key(&self.photos().join(name).to_string_lossy());
        let sql = "SELECT id, photo_id FROM photo_file WHERE path_key = ?1";
        let find = |db: &Transaction<'_>| {
            Ok(db.query_row(sql, [key], |row| Ok((FileId(row.get(0)?), PhotoId(row.get(1)?))))?)
        };
        self.store.read(find).unwrap()
    }

    /// As if a save had put the words, and those with "#" as hashtags, into the file.
    pub fn put_written(&self, name: &str, words: &[&str]) {
        let words = words.iter().map(|&word| word.to_owned());
        let (hashtags, words) = words.partition(|word| word.starts_with('#'));
        let written = Written { words, hashtags };
        let (file, _) = self.at(name);
        self.store
            .write(|db| save::put_written(db, file, &written))
            .unwrap();
    }

    /// The words and hashtags in the file that only the app may remove.
    pub fn written(&self, name: &str) -> Vec<String> {
        let (file, _) = self.at(name);
        let written = self.store.read(|db| save::written(db, file)).unwrap();
        written.words.into_iter().chain(written.hashtags).collect()
    }

    /// Waits for the import and returns how many files were read.
    pub fn settle(&self) -> usize {
        let start = Instant::now();
        loop {
            let jobs = self.engine.get_jobs().unwrap().jobs;
            if jobs.is_empty() {
                return self.disk.take_read().len();
            }
            assert!(jobs.iter().all(|job| job.status != JobStatus::Paused), "{jobs:?}");
            assert!(start.elapsed() < Duration::from_secs(600), "{jobs:?}");
            thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn add(&self, folder: &Path) -> usize {
        self.engine.add_folder(folder.to_owned()).unwrap();
        self.settle()
    }

    /// As at the start of the app. Returns how many files were read.
    pub fn count(&self, sql: &str) -> u32 {
        self.store
            .read(|db| Ok(db.query_row(sql, [], |row| row.get(0))?))
            .unwrap()
    }

    pub fn look_for_changes(&self) -> usize {
        self.engine.look_for_changes().unwrap();
        let open = "SELECT count(*) FROM job WHERE ended_at IS NULL";
        let start = Instant::now();
        while self.count(open) > 0 {
            assert!(start.elapsed() < Duration::from_secs(60));
            thread::sleep(Duration::from_millis(5));
        }
        self.disk.take_read().len()
    }

    pub fn rescan(&self) -> usize {
        self.engine.rescan().unwrap();
        self.settle()
    }

    pub fn search(&self, query: &SearchQuery) -> SearchResult {
        self.engine.search_photos(query.clone()).unwrap()
    }

    pub fn all(&self) -> SearchResult {
        self.search(&SearchQuery::default())
    }

    /// A value of a built-in tag.
    pub fn value(&self, tag: &str, key: &str) -> TagValueRef {
        let tags = self.engine.list_tags().unwrap();
        let tag = tags.iter().find(|t| t.builtin.as_deref() == Some(tag)).unwrap();
        TagValueRef {
            tag: tag.id,
            value: tag.values.iter().find(|value| value.key == key).unwrap().id,
        }
    }

    /// A named person who is in the photos as the state says, as if faces had been found.
    /// A change of these photos derives the states again and forgets it.
    pub fn person(&self, name: &str, photos: &[PhotoId], state: &str) -> PersonId {
        self.store
            .write(|db| {
                db.execute("INSERT INTO person (name) VALUES (?1)", [name])?;
                let id = db.last_insert_rowid() as u32;
                for photo in photos {
                    db.execute(
                        "INSERT INTO photo_person (photo_id, person_id, state) VALUES (?1, ?2, ?3)",
                        (photo.0, id, state),
                    )?;
                }
                Ok(PersonId(id))
            })
            .unwrap()
    }

    /// Dated photos without files.
    pub fn many(&self, count: u32) {
        self.store
            .write(|db| {
                db.execute(
                    "WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
                     INSERT INTO photo (id, fingerprint, format, width, height, auto_date_start, auto_date_end,
                         auto_date_precision, auto_date_source, main_folder_key, main_name_key, ratio, created_at)
                     SELECT i, 'hash' || i, 'jpeg', 4000, 3000, 1400000000 + i * 20000, 1400000001 + i * 20000,
                         4, 'capture', 'c:', i, 1.3333, 0 FROM n",
                    [count],
                )?;
                Ok(())
            })
            .unwrap();
    }

    /// What the model says about the photo kind, as if a job had asked it.
    pub fn document(&self, photos: &[PhotoId], probability: f64) {
        let rest = 1.0 - probability;
        self.answer(
            "kind",
            photos,
            &format!(r#"{{"document":{probability},"photo":{rest}}}"#),
        );
    }

    /// The model does not know whether the photos were taken indoors or outdoors.
    pub fn unknown(&self, photos: &[PhotoId]) {
        self.answer("place", photos, r#"{"unknown":0.97,"outdoor":0.03}"#);
    }

    fn answer(&self, tag: &str, photos: &[PhotoId], probabilities: &str) {
        let tags = self.engine.list_tags().unwrap();
        let tag = tags
            .iter()
            .find(|t| t.builtin.as_deref() == Some(tag))
            .unwrap()
            .id;
        self.store
            .write(|db| {
                db.execute_batch(
                    "INSERT OR IGNORE INTO analysis_setup
                         (purpose, model, runtime, image_side, prompt_version, question_set)
                     VALUES ('tags', 'fake', 'fake', 512, 1, 'builtin:1')",
                )?;
                for photo in photos {
                    db.execute(
                        "INSERT OR REPLACE INTO ai_answer (photo_id, revision_id, setup_id, probabilities, answered_at)
                         SELECT ?1, t.current_revision_id, s.id, ?3, 0
                         FROM tag t, analysis_setup s WHERE t.id = ?2",
                        (photo.0, tag.0, probabilities),
                    )?;
                }
                potoa_store::tags::rebuild(db, potoa_store::tags::Photos::Only(photos))
            })
            .unwrap();
    }
}
