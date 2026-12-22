//! The engine with fake models on made up photos, for tests of background work.
#![allow(dead_code, clippy::unwrap_used)] // Every test file uses some of it.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use potoa_core::{AppError, ErrorCode, criteria::TagDefinition, ids::TagId};
use potoa_engine::{
    Engine, Event, EventSink, Ports,
    jobs::{Job, JobKind, JobStatus, Position},
};
use potoa_store::{Store, tags};
use potoa_testkit::{FakeDecoder, FakeFaces, FakeModels, FakePower, FakeWorld};
use tempfile::TempDir;

const SOON: Duration = Duration::from_secs(20);

#[derive(Default)]
pub struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn emit(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

impl Events {
    pub fn positions(&self) -> Vec<Position> {
        let events = self.0.lock().unwrap();
        let jobs = events.iter().filter_map(|event| match event {
            Event::Jobs { overview } => Some(&overview.jobs),
            _ => None,
        });
        jobs.flatten().filter_map(|job| job.position).collect()
    }

    /// Every status a job had, without repeats.
    pub fn statuses(&self, kind: JobKind) -> Vec<JobStatus> {
        let events = self.0.lock().unwrap();
        let mut statuses: Vec<_> = events
            .iter()
            .filter_map(|event| match event {
                Event::Jobs { overview } => overview.jobs.iter().find(|job| job.kind == kind),
                _ => None,
            })
            .map(|job| job.status)
            .collect();
        statuses.dedup();
        statuses
    }
}

pub struct App {
    pub folder: TempDir,
    pub store: Arc<Store>,
    pub models: FakeModels,
    pub decoder: FakeDecoder,
    pub faces: FakeFaces,
    pub power: FakePower,
    pub events: Arc<Events>,
    pub engine: Option<Engine>,
}

impl App {
    pub fn new(photos: u32, models: FakeModels) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&folder.path().join("potoa.db")).unwrap());
        add_photos(&store, 1, photos);
        let mut app = Self {
            folder,
            store,
            models,
            decoder: FakeDecoder::default(),
            faces: FakeFaces::default(),
            power: FakePower::default(),
            events: Arc::default(),
            engine: None,
        };
        app.start();
        app
    }

    /// Ends the engine, as when the app closes, and starts it again on the same data.
    pub fn start(&mut self) {
        self.engine = None;
        let world = FakeWorld;
        let ports = Ports {
            files: Arc::new(world.clone()),
            copies: Arc::new(potoa_platform::WindowsFiles),
            power: Arc::new(self.power.clone()),
            metadata: Arc::new(world.clone()),
            decoder: Arc::new(self.decoder.clone()),
            models: Arc::new(self.models.clone()),
            assets: Arc::new(world),
            places: None,
            faces: Some(Arc::new(self.faces.clone())),
        };
        let cache = self.folder.path().join("cache");
        self.engine = Some(Engine::new(self.store.clone(), ports, self.events.clone(), cache).unwrap());
    }

    pub fn engine(&self) -> &Engine {
        self.engine.as_ref().unwrap()
    }

    pub fn jobs(&self) -> Vec<Job> {
        self.engine().get_jobs().unwrap().jobs
    }

    pub fn wait(&self, what: &str, done: impl Fn(&Self) -> bool) {
        self.wait_at_most(SOON, what, done);
    }

    pub fn wait_at_most(&self, limit: Duration, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < limit,
                "waited too long for: {what}; jobs {:?}",
                self.jobs()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn wait_until_idle(&self) {
        self.wait("no jobs", |app| app.jobs().is_empty());
    }

    pub fn wait_until_paused(&self) -> Job {
        self.wait("a paused job", |app| {
            app.jobs()
                .first()
                .is_some_and(|job| job.status == JobStatus::Paused)
        });
        self.jobs()[0].clone()
    }

    pub fn create_tag(&self, definition: TagDefinition) -> TagId {
        self.store.write(|db| tags::create(db, &definition)).unwrap()
    }

    pub fn finish_trial(&self) {
        self.engine().start_trial(None).unwrap();
        self.wait_until_idle();
    }

    pub fn count(&self, sql: &str) -> u32 {
        self.store
            .read(|db| Ok(db.query_row(sql, [], |row| row.get(0))?))
            .unwrap()
    }

    /// Photos with an answer to the first built-in question.
    pub fn analyzed(&self) -> u32 {
        self.count("SELECT count(DISTINCT photo_id) FROM ai_answer WHERE probabilities IS NOT NULL")
    }

    pub fn failed(&self) -> u32 {
        self.count("SELECT count(DISTINCT photo_id) FROM ai_answer WHERE error IS NOT NULL")
    }
}

/// The photo with id n is `n.jpg`. Every second one has a date: the higher the newer.
pub fn add_photos(store: &Store, from: u32, count: u32) {
    store
        .write(|db| {
            db.execute(
                "INSERT OR IGNORE INTO folder (id, path, path_key) VALUES (1, 'C:\\photos', 'c:\\photos')",
                [],
            )?;
            for id in from..from + count {
                db.execute(
                    "INSERT INTO photo (id, fingerprint, format, width, height, auto_date_start, auto_date_end,
                         auto_date_precision, auto_date_source, main_folder_key, main_name_key, ratio, created_at)
                     SELECT ?1, 'photo ' || ?1, 'jpeg', 4, 3, d, d + 86400, iif(d IS NULL, NULL, 3),
                         iif(d IS NULL, NULL, 'capture'), 'c:\\photos', ?1 || '.jpg', 1.3, 0
                     FROM (SELECT iif(?1 % 2 = 0, 1600000000 + ?1 * 86400, NULL) AS d)",
                    [id],
                )?;
                db.execute(
                    "INSERT INTO photo_file (id, photo_id, folder_id, path, path_key, size, modified_ns, status,
                         fields, parsed_name, rules_version, origin)
                     VALUES (?1, ?1, 1, 'C:\\photos\\' || ?1 || '.jpg', 'c:\\photos\\' || ?1 || '.jpg', 1, 0,
                         'present', '{}', '', 1, 'unknown')",
                    [id],
                )?;
            }
            Ok(())
        })
        .unwrap();
}

pub fn error(code: ErrorCode) -> AppError {
    AppError::new(code, "from the test")
}
