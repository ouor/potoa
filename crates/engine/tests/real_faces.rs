//! Faces with the real models on public photos, and the time a big library takes. Run with
//! `cargo test --release -p potoa-engine --test real_faces -- --ignored --nocapture`.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod ai_app;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant, UNIX_EPOCH},
};

use potoa_assets::Assets;
use potoa_core::{
    faces::DIMENSIONS,
    ids::PhotoId,
    ports::{DetectedFace, FaceBox},
};
use potoa_engine::{
    Engine, Ports,
    library::PairAnswer,
    people::{FaceTarget, Group, NameOutcome, SeenGroup},
};
use potoa_faces::FaceModels;
use potoa_media::Decoder;
use potoa_platform::WindowsFiles;
use potoa_store::{Store, analysis, faces, jobs};
use potoa_testkit::{FakeModels, FakePower, FakeWorld};

use ai_app::{App, Events, add_photos};

fn local() -> PathBuf {
    std::env::var_os("POTOA_DEV_ASSETS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local"),
        PathBuf::from,
    )
}

fn sorted(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    paths
}

#[test]
#[ignore = "needs .local"]
fn photos_become_groups_of_people() {
    let folder = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(&folder.path().join("potoa.db")).unwrap());
    let people: Vec<Vec<PathBuf>> = sorted(&local().join("faces/lfw/lfw_funneled"))
        .iter()
        .filter(|path| path.is_dir())
        .map(|path| sorted(path))
        .filter(|photos| photos.len() >= 6)
        .take(40)
        .collect();
    let mut photos: Vec<PathBuf> = people.iter().flat_map(|p| p.iter().take(6).cloned()).collect();
    photos.extend(
        sorted(&local().join("photos/coco"))
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "jpg"))
            .take(100),
    );
    add_photos(&store, 1, photos.len() as u32);
    store
        .write(|db| {
            for (index, path) in photos.iter().enumerate() {
                let found = path.metadata().unwrap();
                let modified = found.modified().unwrap().duration_since(UNIX_EPOCH);
                db.execute(
                    "UPDATE photo_file SET path = ?2, size = ?3, modified_ns = ?4 WHERE id = ?1",
                    (
                        index as u32 + 1,
                        path.to_str(),
                        found.len() as i64,
                        modified.unwrap().as_nanos() as i64,
                    ),
                )?;
            }
            Ok(())
        })
        .unwrap();
    let models = FaceModels::load(&Assets::new(&local(), &local()).unwrap());
    let world = Arc::new(FakeWorld);
    let ports = Ports {
        files: Arc::new(WindowsFiles),
        copies: Arc::new(WindowsFiles),
        power: Arc::new(FakePower::default()),
        metadata: world.clone(),
        decoder: Arc::new(Decoder::new(Vec::new(), world.clone())),
        models: Arc::new(FakeModels::default()),
        assets: world,
        places: None,
        faces: Some(Arc::new(models.unwrap())),
    };
    let engine = Engine::new(
        store.clone(),
        ports,
        Arc::new(Events::default()),
        folder.path().join("cache"),
    )
    .unwrap();
    let start = Instant::now();
    engine.set_faces_enabled(true).unwrap();
    engine.start_faces().unwrap();
    while let Some(job) = engine.get_jobs().unwrap().jobs.first() {
        assert!(job.problem.is_none(), "{job:?}");
        std::thread::sleep(Duration::from_millis(20));
    }
    let overview = engine.get_people().unwrap();
    eprintln!(
        "{} photos in {:?}: {} groups, {} small ones, {} questions",
        photos.len(),
        start.elapsed(),
        overview.unnamed.len(),
        overview.hidden.len(),
        overview.questions
    );
    assert!((38..=44).contains(&overview.unnamed.len()));
}

/// Directions like those of real faces: the same pseudo random numbers every time.
struct Crowd(u64);

impl Crowd {
    fn random(&mut self) -> f32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 40) as f32 / (1_u64 << 24) as f32 - 0.5
    }

    fn person(&mut self) -> [f32; DIMENSIONS] {
        std::array::from_fn(|_| self.random())
    }

    fn face(&mut self, person: &[f32; DIMENSIONS]) -> DetectedFace {
        let mut vector = Box::new(person.map(|value| value + 0.9 * self.random()));
        let length = vector.iter().map(|v| v * v).sum::<f32>().sqrt();
        vector.iter_mut().for_each(|value| *value /= length);
        DetectedFace {
            area: FaceBox {
                left: 0.1,
                top: 0.1,
                width: 0.1,
                height: 0.1,
            },
            score: 0.9,
            vector,
        }
    }
}

/// 15,000 photos of a family of four, 200 friends and thousands of strangers.
#[test]
#[ignore = "takes long without optimization"]
fn a_big_library_stays_usable() {
    const PHOTOS: u32 = 15_000;
    let app = App::new(PHOTOS, FakeModels::default());
    let mut crowd = Crowd(7);
    let family: [_; 4] = std::array::from_fn(|_| crowd.person());
    let friends: Vec<_> = (0..200).map(|_| crowd.person()).collect();
    let setup = analysis::Setup {
        purpose: "faces",
        model: "fake".to_owned(),
        runtime: String::new(),
        image_side: 0,
        prompt_version: 0,
        question_set: "",
    };
    let count = app
        .store
        .write(|db| {
            let job = jobs::insert(db, "faces", "null", None)?;
            let setup = analysis::add_setup(db, &setup)?;
            let mut count = 0;
            for photo in 1..=PHOTOS {
                let at = photo as usize;
                let mut found = vec![crowd.face(&family[at % 4])];
                if at.is_multiple_of(5) {
                    found.push(crowd.face(&friends[at / 5 % 200]));
                }
                if at.is_multiple_of(4) {
                    let stranger = crowd.person();
                    found.push(crowd.face(&stranger));
                }
                count += found.len();
                faces::store_scan(db, job, PhotoId(photo), setup, &found)?;
            }
            jobs::set_status(db, job, "done", None)?;
            Ok(count)
        })
        .unwrap();
    let engine = app.engine();
    let time = |what: &str, start: Instant| eprintln!("{what}: {:?}", start.elapsed());

    let start = Instant::now();
    engine.set_faces_enabled(true).unwrap();
    engine.start_faces().unwrap();
    app.wait_at_most(Duration::from_secs(120), "groups", |app| app.jobs().is_empty());
    time(&format!("{count} faces grouped and stored"), start);
    let start = Instant::now();
    let overview = engine.get_people().unwrap();
    time("overview", start);
    eprintln!(
        "{} groups, {} small, {} questions",
        overview.unnamed.len(),
        overview.hidden.len(),
        overview.questions
    );

    let group = |index: usize| SeenGroup {
        group: Group::Cluster(overview.unnamed[index].id),
        faces: vec![overview.unnamed[index].cover],
    };
    let named = |person| SeenGroup {
        group: Group::Person(person),
        faces: vec![],
    };
    let start = Instant::now();
    let NameOutcome::Named { person, .. } = engine.name_group(group(0), "첫째".into()).unwrap() else {
        panic!("a free name");
    };
    time("name", start);
    let start = Instant::now();
    engine.merge_groups(vec![named(person), group(1)], None).unwrap();
    time("merge with a name", start);
    let start = Instant::now();
    engine.undo(None).unwrap();
    time("undo", start);
    let start = Instant::now();
    let faces = engine.get_group(Group::Person(person)).unwrap().faces;
    time("one person", start);
    let start = Instant::now();
    engine
        .move_faces(vec![faces[0].face], None, FaceTarget::NewGroup)
        .unwrap();
    time("move a face", start);
    let start = Instant::now();
    let question = engine.next_pair_question().unwrap();
    time("next question", start);
    if let Some(question) = question {
        let start = Instant::now();
        let sides = question.sides.map(|side| SeenGroup {
            group: Group::Cluster(side.cluster),
            faces: side.faces,
        });
        engine.answer_pair_question(sides, PairAnswer::Different).unwrap();
        time("answer", start);
    }
}
