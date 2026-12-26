//! The whole way from a file to a tag with the real models:
//! `cargo test -p potoa-engine --test real_ai -- --ignored --nocapture --test-threads 1`.
//! The photos are public ones from COCO, and only read.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::{Duration, Instant, UNIX_EPOCH},
};

use potoa_assets::Assets;
use potoa_engine::{
    Engine, Event, EventSink, Ports,
    jobs::{JobStatus, ResumeMode},
    tags::DraftOutcome,
};
use potoa_llama::LlamaHost;
use potoa_media::Decoder;
use potoa_platform::{WindowsFiles, WindowsPower};
use potoa_store::Store;
use potoa_testkit::FakeWorld;
use tempfile::TempDir;

struct Ignored;

impl EventSink for Ignored {
    fn emit(&self, _: Event) {}
}

struct App {
    engine: Engine,
    store: Arc<Store>,
    _folder: TempDir,
}

fn local() -> PathBuf {
    std::env::var_os("POTOA_DEV_ASSETS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local"),
        PathBuf::from,
    )
}

impl App {
    fn new(photos: usize) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&folder.path().join("potoa.db")).unwrap());
        add_photos(&store, photos);
        let assets = Arc::new(Assets::new(&local(), &local()).unwrap());
        let world = Arc::new(FakeWorld);
        let ports = Ports {
            files: Arc::new(WindowsFiles),
            copies: Arc::new(WindowsFiles),
            power: Arc::new(WindowsPower),
            metadata: world.clone(),
            decoder: Arc::new(Decoder::new(Vec::new(), world)),
            models: Arc::new(LlamaHost::new(assets.clone())),
            assets,
            places: None,
            faces: None,
        };
        let cache = folder.path().join("cache");
        Self {
            engine: Engine::new(store.clone(), ports, Arc::new(Ignored), cache).unwrap(),
            store,
            _folder: folder,
        }
    }

    fn count(&self, condition: &str) -> u32 {
        let sql = format!("SELECT count(DISTINCT photo_id) FROM ai_answer WHERE {condition}");
        self.store
            .read(|db| Ok(db.query_row(&sql, [], |row| row.get(0))?))
            .unwrap()
    }

    fn answered(&self) -> u32 {
        self.count("probabilities IS NOT NULL")
    }

    fn wait(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < Duration::from_secs(300),
                "waited too long for {what}"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_until_idle(&self) {
        self.wait("the job", |app| {
            let jobs = app.engine.get_jobs().unwrap().jobs;
            assert!(jobs.iter().all(|job| job.problem.is_none()), "{jobs:?}");
            jobs.is_empty()
        });
    }
}

fn add_photos(store: &Store, count: usize) {
    let folder = std::env::var_os("POTOA_SPEED_PHOTOS");
    let folder = folder.map_or_else(|| local().join("photos/coco"), PathBuf::from);
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jpg"))
        .collect();
    files.sort();
    store
        .write(|db| {
            db.execute(
                "INSERT INTO folder (id, path, path_key) VALUES (1, 'coco', 'coco')",
                [],
            )?;
            for (id, path) in files.iter().take(count).enumerate() {
                let id = id as u32 + 1;
                let found = path.metadata().unwrap();
                let modified = found.modified().unwrap().duration_since(UNIX_EPOCH);
                let modified = modified.unwrap().as_nanos() as i64;
                let path = path.to_string_lossy();
                db.execute(
                    "INSERT INTO photo (id, fingerprint, format, width, height, main_folder_key,
                         main_name_key, ratio, created_at)
                     VALUES (?1, ?1, 'jpeg', 640, 480, 'coco', ?1, 1.3, 0)",
                    [id],
                )?;
                db.execute(
                    "INSERT INTO photo_file (photo_id, folder_id, path, path_key, size, modified_ns, status,
                         fields, parsed_name, rules_version, origin)
                     VALUES (?1, 1, ?2, ?2, ?3, ?4, 'present', '{}', '', 1, 'unknown')",
                    (id, path, found.len() as i64, modified),
                )?;
            }
            Ok(())
        })
        .unwrap();
}

/// Process ids of the servers this test started.
fn servers() -> Vec<String> {
    let query = format!(
        "(Get-CimInstance Win32_Process -Filter \"Name='llama-server.exe' AND ParentProcessId={}\").ProcessId",
        std::process::id()
    );
    let output = Command::new("pwsh")
        .args(["-NoProfile", "-Command", &query])
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    text.split_whitespace().map(str::to_owned).collect()
}

#[test]
#[ignore = "needs .local"]
fn a_trial_survives_a_pause_and_the_death_of_the_server() {
    let app = App::new(100);
    let start = Instant::now();
    let job = app.engine.start_trial(None).unwrap();
    app.wait("answers", |app| app.answered() >= 20);
    println!("20 photos after {:?}", start.elapsed());

    let start = Instant::now();
    app.engine.pause_job(job).unwrap();
    app.wait("the pause", |app| {
        app.engine.get_jobs().unwrap().jobs[0].status == JobStatus::Paused
    });
    println!("paused after {:?}", start.elapsed());
    app.wait("the end of the server", |_| servers().is_empty());
    println!("server gone after {:?}", start.elapsed());

    let before = app.answered();
    app.engine.resume_job(job, ResumeMode::Normal).unwrap();
    app.wait("more answers", |app| app.answered() >= before + 10);
    let server = servers();
    assert_eq!(server.len(), 1);
    let killed = Command::new("taskkill")
        .args(["/F", "/PID", &server[0]])
        .output()
        .unwrap();
    assert!(killed.status.success());
    app.wait_until_idle();
    assert_eq!((app.answered(), app.count("error IS NOT NULL")), (100, 0));
    app.wait("the end of the server", |_| servers().is_empty());
    let ms: f64 = app
        .store
        .read(|db| Ok(db.query_row("SELECT photo_ms FROM analysis_setup", [], |row| row.get(0))?))
        .unwrap();
    println!("{ms:.0} ms for each photo");
}

#[test]
#[ignore = "needs .local"]
fn a_draft_is_made_during_a_trial() {
    let app = App::new(60);
    app.engine.start_trial(None).unwrap();
    app.wait("answers", |app| app.answered() >= 5);
    let start = Instant::now();
    let outcome = app
        .engine
        .draft_tag("자전거 타는 사진 따로 모아줘".into(), false)
        .unwrap();
    println!("draft after {:?}: {outcome:?}", start.elapsed());
    assert!(matches!(outcome, DraftOutcome::Draft { .. }));
    app.wait_until_idle();
    assert_eq!(app.answered(), 60);
}

#[test]
#[ignore = "needs .local"]
fn the_cpu_can_do_it_too() {
    let app = App::new(2);
    let job = app.engine.start_trial(None).unwrap();
    app.engine.pause_job(job).unwrap();
    app.wait("the pause", |app| {
        app.engine.get_jobs().unwrap().jobs[0].status == JobStatus::Paused
    });
    app.engine.resume_job(job, ResumeMode::WithoutGpu).unwrap();
    let start = Instant::now();
    app.wait_until_idle();
    assert_eq!(app.answered(), 2);
    println!("2 photos on the CPU after {:?}", start.elapsed());
}

/// Not a check: prints the speed. `POTOA_SPEED_PHOTOS` names another folder of JPEGs.
#[test]
#[ignore = "needs .local"]
fn how_fast_it_is() {
    let app = App::new(200);
    app.engine.start_trial(None).unwrap();
    app.wait("answers", |app| app.answered() >= 20);
    let (start, before) = (Instant::now(), app.answered());
    app.wait_until_idle();
    let took = start.elapsed() / (app.answered() - before);
    println!("{took:?} for each photo");
}
