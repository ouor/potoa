//! Trials, tag jobs and drafts with a fake model: what happens, in which order, and what
//! is left in the database.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, ErrorCode, builtin,
    criteria::{TagDefinition, ValueDefinition},
    ids::{JobId, PhotoId, TagId},
    ports::{Device, RawAnswer},
    search::SearchQuery,
    tag::{TagKind, TagScope, TagState},
};
use potoa_engine::{
    Engine, Event, EventSink, Ports,
    jobs::{IdleState, Job, JobKind, JobStatus, ResumeMode},
    tags::{ApplyTarget, DraftOutcome, GuessAnswer},
};
use potoa_store::{Store, tags};
use potoa_testkit::{FakeDecoder, FakeModels, FakePower, FakeWorld, Reply, sure_answers};
use tempfile::TempDir;

const SOON: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Events(Mutex<Vec<Event>>);

impl EventSink for Events {
    fn emit(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }
}

impl Events {
    /// Every status a job had, without repeats.
    fn statuses(&self, kind: JobKind) -> Vec<JobStatus> {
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

struct App {
    folder: TempDir,
    store: Arc<Store>,
    models: FakeModels,
    decoder: FakeDecoder,
    power: FakePower,
    events: Arc<Events>,
    engine: Option<Engine>,
}

impl App {
    fn new(photos: u32, models: FakeModels) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(&folder.path().join("potoa.db")).unwrap());
        add_photos(&store, 1, photos);
        let mut app = Self {
            folder,
            store,
            models,
            decoder: FakeDecoder::default(),
            power: FakePower::default(),
            events: Arc::default(),
            engine: None,
        };
        app.start();
        app
    }

    /// Ends the engine, as when the app closes, and starts it again on the same data.
    fn start(&mut self) {
        self.engine = None;
        let world = FakeWorld;
        let ports = Ports {
            files: Arc::new(world.clone()),
            power: Arc::new(self.power.clone()),
            metadata: Arc::new(world.clone()),
            decoder: Arc::new(self.decoder.clone()),
            models: Arc::new(self.models.clone()),
            assets: Arc::new(world),
            places: None,
            faces: None,
        };
        let cache = self.folder.path().join("cache");
        self.engine = Some(Engine::new(self.store.clone(), ports, self.events.clone(), cache).unwrap());
    }

    fn engine(&self) -> &Engine {
        self.engine.as_ref().unwrap()
    }

    fn jobs(&self) -> Vec<Job> {
        self.engine().get_jobs().unwrap().jobs
    }

    fn wait(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(
                start.elapsed() < SOON,
                "waited too long for: {what}; jobs {:?}",
                self.jobs()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn wait_until_idle(&self) {
        self.wait("no jobs", |app| app.jobs().is_empty());
    }

    fn wait_until_paused(&self) -> Job {
        self.wait("a paused job", |app| {
            app.jobs()
                .first()
                .is_some_and(|job| job.status == JobStatus::Paused)
        });
        self.jobs()[0].clone()
    }

    fn create_tag(&self, definition: TagDefinition) -> TagId {
        self.store.write(|db| tags::create(db, &definition)).unwrap()
    }

    fn finish_trial(&self) {
        self.engine().start_trial(None).unwrap();
        self.wait_until_idle();
    }

    fn count(&self, sql: &str) -> u32 {
        self.store
            .read(|db| Ok(db.query_row(sql, [], |row| row.get(0))?))
            .unwrap()
    }

    /// Photos with an answer to the first built-in question.
    fn analyzed(&self) -> u32 {
        self.count("SELECT count(DISTINCT photo_id) FROM ai_answer WHERE probabilities IS NOT NULL")
    }

    fn failed(&self) -> u32 {
        self.count("SELECT count(DISTINCT photo_id) FROM ai_answer WHERE error IS NOT NULL")
    }
}

/// The photo with id n is `n.jpg`. Every second one has a date: the higher the newer.
fn add_photos(store: &Store, from: u32, count: u32) {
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
                     VALUES (?1, ?1, 1, 'C:\\photos\\' || ?1 || '.jpg', 'c:\\photos\\' || ?1 || '.jpg', 1, 1,
                         'present', '{}', '', 1, 'unknown')",
                    [id],
                )?;
            }
            Ok(())
        })
        .unwrap();
}

fn error(code: ErrorCode) -> AppError {
    AppError::new(code, "from the test")
}

fn builtin_answers() -> Reply {
    let questions: Vec<_> = builtin::TAGS.iter().map(Into::into).collect();
    Ok(sure_answers(&questions))
}

fn yes(probability: f64) -> Reply {
    Ok([("tag".to_owned(), RawAnswer::Yes(probability))].into())
}

fn bicycle() -> TagDefinition {
    let value = |label: &str, criterion: &str| ValueDefinition {
        label: label.to_owned(),
        criterion: criterion.to_owned(),
    };
    TagDefinition {
        name: "자전거".into(),
        kind: TagKind::YesNo,
        scope: TagScope::OrdinaryPhotos,
        question: "자전거 사진인가?".into(),
        values: vec![value("예", "자전거가 보임"), value("아니오", "해당하지 않음")],
    }
}

#[test]
fn a_trial_asks_the_nine_questions_once_and_opens_the_full_run() {
    let app = App::new(250, FakeModels::default());
    let too_early = app.engine().start_full_run().unwrap_err();
    assert_eq!(too_early.code, ErrorCode::TrialRequired);

    app.finish_trial();
    let trial = app.engine().get_trial().unwrap();
    assert_eq!((trial.photos, trial.finished, trial.remaining), (200, true, 50));
    assert!(trial.seconds.is_some(), "the trial measured the speed");
    assert_eq!(app.analyzed(), 200);
    assert_eq!(app.engine().get_jobs().unwrap().idle, IdleState::TrialDone);
    let asked = app.models.asked();
    assert!(asked.len() == 200 && asked.iter().all(|questions| questions.len() == 9));

    app.engine().start_full_run().unwrap();
    app.wait_until_idle();
    assert_eq!((app.analyzed(), app.models.asked().len()), (250, 250));
    assert_eq!(app.engine().get_jobs().unwrap().idle, IdleState::AllDone);
    // Loaded for each job, never twice at the same time, and gone afterwards.
    assert_eq!(app.models.started(), [Device::Gpu, Device::Gpu]);
    app.wait("the model to be unloaded", |app| app.models.loaded() == 0);
    assert_eq!(app.models.most_loaded(), 1);
    assert_eq!(app.power.held(), 0);
}

#[test]
fn a_full_run_starts_with_the_newest_and_ends_with_undated_photos() {
    let app = App::new(6, FakeModels::default());
    app.finish_trial();
    add_photos(&app.store, 7, 6);
    app.decoder.forget();
    app.engine().start_full_run().unwrap();
    app.wait_until_idle();
    let order: Vec<_> = app.decoder.decoded();
    assert_eq!(order, ["12.jpg", "10.jpg", "8.jpg", "11.jpg", "7.jpg", "9.jpg"]);
}

#[test]
fn a_paused_job_keeps_its_results_frees_the_model_and_goes_on() {
    let app = App::new(60, FakeModels::default().slow(Duration::from_millis(10)));
    let job = app.engine().start_trial(None).unwrap();
    app.wait("some answers", |app| app.analyzed() >= 5);
    assert_eq!(app.power.held(), 1);
    app.engine().pause_job(job).unwrap();
    let paused = app.wait_until_paused();
    app.wait("the model to be unloaded", |app| app.models.loaded() == 0);
    assert_eq!(app.power.held(), 0);
    let done = app.analyzed();
    assert_eq!((paused.done, paused.total), (done, Some(60)));
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(app.analyzed(), done, "nothing runs while paused");

    app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    app.wait_until_idle();
    assert_eq!((app.analyzed(), app.models.asked().len()), (60, 60));
    let statuses = app.events.statuses(JobKind::Trial);
    assert!(statuses.contains(&JobStatus::Preparing) && statuses.contains(&JobStatus::Running));
}

#[test]
fn after_a_restart_the_job_waits_for_the_user_and_repeats_nothing() {
    let mut app = App::new(60, FakeModels::default().slow(Duration::from_millis(10)));
    let job = app.engine().start_trial(None).unwrap();
    app.wait("some answers", |app| app.analyzed() >= 5);
    app.start();

    let done = app.analyzed();
    let waiting = &app.jobs()[0];
    assert_eq!((waiting.id, waiting.status), (job, JobStatus::Interrupted));
    assert_eq!((waiting.done, waiting.total), (done, Some(60)));
    let asked = app.models.asked().len();
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(app.models.asked().len(), asked, "the GPU is not used unasked");

    app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    app.wait_until_idle();
    assert_eq!((app.analyzed(), app.models.asked().len()), (60, 60));
}

#[test]
fn a_cancelled_job_is_gone_but_its_answers_stay() {
    let app = App::new(60, FakeModels::default().slow(Duration::from_millis(10)));
    let job = app.engine().start_trial(None).unwrap();
    app.wait("some answers", |app| app.analyzed() >= 3);
    app.engine().cancel_job(job).unwrap();
    assert!(app.jobs().is_empty());
    assert!(app.analyzed() >= 3);
    assert!(!app.engine().get_trial().unwrap().finished);
    assert_eq!(app.engine().pause_job(job).unwrap_err().code, ErrorCode::NotFound);
}

#[test]
fn a_silent_model_is_asked_again_then_restarted_then_the_photo_fails() {
    let late = || Err(error(ErrorCode::ModelTimeout));
    // The first photo works at the second try, the second one never.
    let models = FakeModels::new([late(), builtin_answers(), late(), late(), late()]);
    let app = App::new(4, models);
    app.finish_trial();
    assert_eq!((app.analyzed(), app.failed()), (3, 1));
    assert_eq!(app.models.asked().len(), 7);
    // At the start, before the last try, and for the photo after the failed one.
    assert_eq!(app.models.started().len(), 3);
    assert_eq!(
        app.count("SELECT count(*) FROM file_problem WHERE stage = 'analyze'"),
        1
    );
    assert!(app.engine().get_trial().unwrap().finished);

    // A failed photo is not tried again by itself.
    app.engine().start_full_run().unwrap();
    app.wait_until_idle();
    assert_eq!(app.models.asked().len(), 7);
}

#[test]
fn a_model_that_fails_every_photo_stops_the_job_and_blames_no_photo() {
    let app = App::new(
        20,
        FakeModels::new((0..15).map(|_| Err(error(ErrorCode::ModelFailed)))),
    );
    let job = app.engine().start_trial(None).unwrap();
    let paused = app.wait_until_paused();
    assert_eq!(paused.problem, Some(ErrorCode::ModelFailed));
    assert_eq!((app.failed(), app.models.asked().len()), (0, 15));

    app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    app.wait_until_idle();
    assert_eq!((app.analyzed(), app.failed()), (20, 0));
}

#[test]
fn little_gpu_memory_is_tried_once_with_less_and_then_left_to_the_user() {
    let full = || Err(error(ErrorCode::GpuOutOfMemory));
    // Too little at the start, and again at the third photo.
    let models = FakeModels::new([builtin_answers(), builtin_answers(), full()])
        .starts_with([Err(error(ErrorCode::GpuOutOfMemory))]);
    let app = App::new(5, models);
    let job = app.engine().start_trial(None).unwrap();
    let paused = app.wait_until_paused();
    assert_eq!(paused.problem, Some(ErrorCode::GpuOutOfMemory));
    assert_eq!(app.models.started(), [Device::Gpu, Device::GpuLowMemory]);
    assert_eq!((app.analyzed(), app.failed()), (2, 0), "finished photos are kept");

    app.engine().resume_job(job, ResumeMode::WithoutGpu).unwrap();
    app.wait_until_idle();
    assert_eq!(app.analyzed(), 5);
    assert_eq!(app.models.started().last(), Some(&Device::Cpu));
}

#[test]
fn memory_that_runs_out_during_a_request_gets_the_smaller_setting() {
    let app = App::new(3, FakeModels::new([Err(error(ErrorCode::GpuOutOfMemory))]));
    app.finish_trial();
    assert_eq!(app.analyzed(), 3);
    assert_eq!(app.models.started(), [Device::Gpu, Device::GpuLowMemory]);
}

#[test]
fn a_missing_model_pauses_the_job_with_the_reason() {
    let models = FakeModels::default().starts_with([Err(error(ErrorCode::ModelMissing))]);
    let app = App::new(3, models);
    app.engine().start_trial(None).unwrap();
    assert_eq!(app.wait_until_paused().problem, Some(ErrorCode::ModelMissing));
}

#[test]
fn broken_files_fail_for_good_and_missing_ones_stay_open() {
    let app = App::new(4, FakeModels::default());
    app.decoder.fail("1.jpg", ErrorCode::FileCorrupt);
    app.decoder.fail("2.jpg", ErrorCode::FileMissing);
    app.finish_trial();
    assert_eq!((app.analyzed(), app.failed()), (2, 1));
    assert_eq!(
        app.count("SELECT count(*) FROM file_problem WHERE stage = 'decode'"),
        1
    );
    assert_eq!(app.engine().get_trial().unwrap().remaining, 1);
}

#[test]
fn a_trial_goes_before_a_running_tag_job() {
    let app = App::new(230, FakeModels::default());
    app.finish_trial();
    let tag = app.create_tag(bicycle());
    add_photos(&app.store, 1000, 100);
    // From here on requests take time.
    let app = App {
        models: app.models.clone().slow(Duration::from_millis(5)),
        ..app
    };
    app.engine().start_full_run().unwrap();
    app.wait("the full run", |app| app.analyzed() > 205);
    app.engine().start_trial(Some(tag)).unwrap();
    app.wait("both jobs", |app| {
        let jobs = app.jobs();
        jobs.len() == 2 && jobs[0].kind == JobKind::Trial && jobs[1].status == JobStatus::Yielding
    });
    app.wait_until_idle();
    assert_eq!(app.count("SELECT count(*) FROM ai_answer"), 330 * 9 + 200);
    assert_eq!(app.models.most_loaded(), 1);
}

#[test]
fn a_tag_is_made_tried_improved_and_applied() {
    let app = App::new(230, FakeModels::default().drafts([Ok(bicycle()), Ok(bicycle())]));
    app.finish_trial();
    let engine = app.engine();
    let drafted = engine
        .draft_tag("자전거 타는 사진 따로 모아줘".into(), false)
        .unwrap();
    let DraftOutcome::Draft { definition } = drafted else {
        panic!("{drafted:?}");
    };
    let tag = app.create_tag(definition);
    assert_eq!(
        engine.apply_tag(tag, ApplyTarget::Everything).unwrap_err().code,
        ErrorCode::TrialRequired
    );

    // Two photos the model is not sure about; for the rest it says yes.
    app.models.reply([yes(0.79), yes(0.4)]);
    engine.start_trial(Some(tag)).unwrap();
    app.wait_until_idle();
    let questions = engine.list_tag_questions(tag).unwrap();
    assert_eq!(questions.len(), 2);
    let photo = questions[0].photo;
    engine
        .answer_tag_question(tag, questions[0].clone(), GuessAnswer::Wrong)
        .unwrap();
    engine
        .answer_tag_question(tag, questions[1].clone(), GuessAnswer::Unknown)
        .unwrap();
    assert_eq!(
        engine.list_tag_questions(tag).unwrap().len(),
        1,
        "answered ones are not asked again"
    );
    let result = engine.get_trial_result(tag).unwrap();
    let answered = result.photos.iter().find(|p| p.photo == photo).unwrap();
    assert_eq!(answered.state, TagState::Human);
    engine.suggest_revision(tag).unwrap();
    let feedback = &app.models.feedback()[0];
    assert_eq!(
        (
            feedback[0].model_answer.as_str(),
            feedback[0].human_answer.as_str()
        ),
        ("예", "아니오")
    );

    let better = TagDefinition {
        question: "자전거가 보이는가?".into(),
        ..bicycle()
    };
    app.store.write(|db| tags::update(db, tag, &better)).unwrap();
    app.models.reply([yes(0.05)]);
    engine.start_trial(Some(tag)).unwrap();
    app.wait_until_idle();
    let comparison = engine.get_trial_result(tag).unwrap().comparison.unwrap();
    assert_eq!((comparison.unsure_before, comparison.unsure_after), (2, 0));
    assert_eq!(comparison.answered, 1);

    let estimate = engine.estimate_apply(tag, ApplyTarget::Everything).unwrap();
    assert_eq!(estimate.photos, 30);
    assert!(estimate.seconds.is_some());
    engine.apply_tag(tag, ApplyTarget::Everything).unwrap();
    app.wait_until_idle();
    assert_eq!(
        engine
            .estimate_apply(tag, ApplyTarget::Everything)
            .unwrap()
            .photos,
        0
    );

    // Photos that come later get the tag too, together with the built-in ones.
    add_photos(&app.store, 1000, 3);
    engine.start_new_photos().unwrap();
    app.wait_until_idle();
    assert_eq!(
        app.count("SELECT count(*) FROM ai_answer WHERE photo_id >= 1000"),
        30
    );
}

#[test]
fn a_wrong_choice_is_put_on_hold_and_not_asked_again() {
    let app = App::new(2, FakeModels::default());
    app.finish_trial();
    let weather = TagDefinition {
        name: "날씨".into(),
        kind: TagKind::Choice,
        question: "날씨는?".into(),
        values: ["맑음", "비", "해당 없음"]
            .map(|label| ValueDefinition {
                label: label.into(),
                criterion: label.into(),
            })
            .into(),
        ..bicycle()
    };
    let tag = app.create_tag(weather);
    let unsure = [("맑음", 0.5), ("비", 0.4), ("해당 없음", 0.1)];
    let unsure = RawAnswer::Choice(unsure.map(|(key, p)| (key.to_owned(), p)).into());
    app.models.reply([Ok([("tag".to_owned(), unsure)].into())]);
    let engine = app.engine();
    engine.start_trial(Some(tag)).unwrap();
    app.wait_until_idle();
    let question = engine.list_tag_questions(tag).unwrap().remove(0);
    engine
        .answer_tag_question(tag, question, GuessAnswer::Wrong)
        .unwrap();
    assert_eq!(app.count("SELECT count(*) FROM review_hold"), 1);
    assert_eq!(app.count("SELECT count(*) FROM human_answer"), 0);
    assert!(engine.list_tag_questions(tag).unwrap().is_empty());
}

#[test]
fn a_tag_for_a_search_covers_only_the_photos_found_now() {
    let app = App::new(230, FakeModels::default());
    app.finish_trial();
    let engine = app.engine();
    let tag = app.create_tag(bicycle());
    engine.start_trial(Some(tag)).unwrap();
    app.wait_until_idle();
    let target = ApplyTarget::Search {
        query: SearchQuery::default(),
    };
    assert_eq!(engine.estimate_apply(tag, target.clone()).unwrap().photos, 30);
    engine.apply_tag(tag, target).unwrap();
    app.wait_until_idle();
    add_photos(&app.store, 1000, 3);
    engine.start_new_photos().unwrap();
    app.wait_until_idle();
    assert_eq!(
        app.count("SELECT count(*) FROM ai_answer WHERE photo_id >= 1000"),
        27
    );
}

#[test]
fn screenshots_are_not_asked_about_tags_for_ordinary_photos() {
    let mut screenshot = builtin_answers().unwrap();
    let kinds = [("photo", 0.02), ("screenshot", 0.97), ("document", 0.01)];
    screenshot.insert(
        "kind".into(),
        RawAnswer::Choice(kinds.map(|(key, p)| (key.to_owned(), p)).into()),
    );
    let app = App::new(5, FakeModels::new([Ok(screenshot)]));
    app.finish_trial();
    let tag = app.create_tag(bicycle());
    let asked = app.models.asked().len();
    app.engine().start_trial(Some(tag)).unwrap();
    app.wait_until_idle();
    assert_eq!(app.models.asked().len() - asked, 4);
}

#[test]
fn a_draft_does_not_wait_for_a_running_job() {
    let models = FakeModels::default()
        .slow(Duration::from_millis(10))
        .drafts([Ok(bicycle())]);
    let app = App::new(200, models);
    app.engine().start_trial(None).unwrap();
    app.wait("some answers", |app| app.analyzed() >= 3);
    app.engine()
        .draft_tag("자전거 타는 사진 모아줘".into(), false)
        .unwrap();
    assert!(app.analyzed() < 100);
    app.wait_until_idle();
    assert_eq!((app.analyzed(), app.models.most_loaded()), (200, 1));
}

#[test]
fn requests_for_other_features_never_reach_the_model() {
    let app = App::new(3, FakeModels::default());
    for (request, tag) in [("2023년 사진 모아줘", false), ("강아지 사진 모아줘", true)] {
        let outcome = app.engine().draft_tag(request.into(), false).unwrap();
        let DraftOutcome::Redirect {
            tag: found, query, ..
        } = outcome
        else {
            panic!("{request}: {outcome:?}");
        };
        assert_eq!((found.is_some(), query.is_some()), (tag, true), "{request}");
    }
    assert!(app.models.started().is_empty());
}

#[test]
fn stopping_everything_leaves_jobs_for_the_next_start() {
    let mut app = App::new(60, FakeModels::default().slow(Duration::from_millis(10)));
    app.engine().start_trial(None).unwrap();
    app.wait("some answers", |app| app.analyzed() >= 3);
    app.engine().stop_all().unwrap();
    assert_eq!((app.models.loaded(), app.power.held()), (0, 0));
    let too_late = app.engine().draft_tag("자전거 사진".into(), true).unwrap_err();
    assert_eq!(too_late.code, ErrorCode::Cancelled);
    app.start();
    assert_eq!(app.jobs()[0].status, JobStatus::Interrupted);
}

#[test]
fn other_trial_photos_replace_a_running_trial_and_keep_answers_of_the_user() {
    let app = App::new(400, FakeModels::default().slow(Duration::from_millis(5)));
    let job: JobId = app.engine().start_trial(None).unwrap();
    app.wait("some answers", |app| app.analyzed() >= 3);
    let before: Vec<PhotoId> = photos_of(&app, TagId(1));
    app.engine().redraw_trial().unwrap();
    assert!(app.jobs().iter().all(|open| open.id != job));
    assert_ne!(photos_of(&app, TagId(1)), before);
}

fn photos_of(app: &App, tag: TagId) -> Vec<PhotoId> {
    let result = app.engine().get_trial_result(tag).unwrap();
    result.photos.iter().map(|photo| photo.photo).collect()
}
