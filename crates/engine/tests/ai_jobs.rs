//! Trials, tag jobs and drafts with a fake model: what happens, in which order, and what
//! is left in the database.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod ai_app;

use std::time::{Duration, Instant};

use potoa_core::{
    ErrorCode, builtin,
    criteria::{TagDefinition, ValueDefinition},
    ids::{JobId, PhotoId, TagId},
    ports::{Device, RawAnswer},
    search::SearchQuery,
    tag::{TagKind, TagScope, TagState},
};
use potoa_engine::{
    ChangeKind,
    jobs::{IdleState, JobKind, JobStatus, ResumeMode, SkippedPhotos},
    pictures::Picture,
    tags::{Applied, ApplyTarget, DraftOutcome, GuessAnswer, UnfinishedTag},
};
use potoa_store::{
    library::{self, ProblemStage, Stamp},
    tags,
};
use potoa_testkit::{FakeModels, Reply, sure_answers};

use ai_app::{App, add_photos, error};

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
    note_the_order(&app);
    app.engine().start_full_run().unwrap();
    app.wait_until_idle();
    assert_eq!(analyzed_in_order(&app), [12, 10, 8, 11, 7, 9]);

    // No search for faces and no window: the analysis alone leaves a picture of each photo.
    assert_eq!(app.count("SELECT count(*) FROM face_scan"), 0);
    app.decoder.forget();
    for photo in 1..=12 {
        app.engine().get_picture(Picture::Tile(PhotoId(photo))).unwrap();
    }
    assert!(app.decoder.decoded().is_empty());
}

#[test]
fn new_photos_do_not_bring_back_the_end_of_the_trial() {
    let app = App::new(6, FakeModels::default());
    app.finish_trial();
    add_photos(&app.store, 7, 6);
    let state = || {
        let overview = app.engine().get_jobs().unwrap();
        (overview.idle, overview.left)
    };
    assert_eq!(state(), (IdleState::TrialDone, 0), "never analyzed as a whole");
    let run = app.engine().start_full_run().unwrap();
    app.engine().cancel_job(run).unwrap();
    app.wait_until_idle();
    assert_eq!(state(), (IdleState::TrialDone, 0), "nor when it was cancelled");

    app.engine().start_full_run().unwrap();
    app.wait_until_idle();
    assert_eq!(state(), (IdleState::AllDone, 0));
    add_photos(&app.store, 13, 3);
    assert_eq!(state(), (IdleState::PhotosLeft, 3));
    app.engine().start_new_photos().unwrap();
    app.wait_until_idle();
    assert_eq!(state(), (IdleState::AllDone, 0));
}

#[test]
fn whether_all_is_analyzed_is_known_beside_another_job_without_counting_again() {
    let mut app = App::new(6, FakeModels::default().slow(Duration::from_millis(10)));
    let is_analyzed = |app: &App| app.engine().get_jobs().unwrap().is_analyzed;
    assert_eq!(is_analyzed(&app), Some(false), "before the trial");
    app.finish_trial();
    app.engine().start_full_run().unwrap();
    app.wait_until_idle();
    assert_eq!(is_analyzed(&app), Some(true));

    // A copy that waits for the user stays open.
    let sql = |sql: &str| app.store.write(|db| Ok(db.execute_batch(sql)?)).unwrap();
    sql(r#"INSERT INTO job (kind, status, scope, created_at) VALUES ('copy', 'paused', '{"run":1}', 0)"#);
    app.start();
    let open: Vec<_> = app.jobs().iter().map(|job| (job.kind, job.status)).collect();
    assert_eq!(open, [(JobKind::Copy, JobStatus::Paused)]);
    assert_eq!(is_analyzed(&app), Some(true));
    let sql = |sql: &str| app.store.write(|db| Ok(db.execute_batch(sql)?)).unwrap();
    // Nothing in the app does that. It shows that the answers are not counted again,
    sql("DELETE FROM ai_answer WHERE photo_id = 1");
    assert_eq!(is_analyzed(&app), Some(true));
    // until the user changes something,
    app.engine().create_tag(bicycle()).unwrap();
    assert_eq!(is_analyzed(&app), Some(false));

    // or a job may have.
    app.engine().start_new_photos().unwrap();
    assert_eq!(is_analyzed(&app), None);
    app.wait("the answers", |app| app.jobs().len() == 1);
    assert_eq!(is_analyzed(&app), Some(true));
    add_photos(&app.store, 7, 1);
    assert_eq!(is_analyzed(&app), Some(false), "new photos");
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

/// Call it before the first answer that [`analyzed_in_order`] should tell.
fn note_the_order(app: &App) {
    let sql = "CREATE TABLE noted (id INTEGER PRIMARY KEY, photo_id INTEGER UNIQUE);
        CREATE TRIGGER note AFTER INSERT ON ai_answer
        WHEN new.photo_id NOT IN (SELECT photo_id FROM noted)
        BEGIN INSERT INTO noted (photo_id) VALUES (new.photo_id); END;";
    app.store.write(|db| Ok(db.execute_batch(sql)?)).unwrap();
}

fn analyzed_in_order(app: &App) -> Vec<u32> {
    app.store
        .read(|db| {
            let mut rows = db.prepare("SELECT photo_id FROM noted ORDER BY id")?;
            let photos = rows.query_map([], |row| row.get(0))?;
            Ok(photos.collect::<Result<_, _>>()?)
        })
        .unwrap()
}

#[test]
fn photos_asked_about_at_the_same_time_are_each_analyzed_once_and_in_order() {
    let one_by_one = App::new(50, FakeModels::default());
    note_the_order(&one_by_one);
    one_by_one.finish_trial();
    let app = App::new(
        50,
        FakeModels::default().at_once(3).slow(Duration::from_millis(5)),
    );
    for photo in [7, 20] {
        app.decoder.fail(&format!("{photo}.jpg"), ErrorCode::FileCorrupt);
    }
    note_the_order(&app);
    app.finish_trial();
    assert_eq!((app.analyzed(), app.failed()), (48, 2));
    assert_eq!(app.models.asked().len(), 48);
    assert_eq!(app.decoder.decoded().len(), 48, "each was read once");
    let mut expected = analyzed_in_order(&one_by_one);
    let mut order = analyzed_in_order(&app);
    for photos in [&mut expected, &mut order] {
        photos.retain(|photo| ![7, 20].contains(photo));
    }
    assert_eq!(order, expected);
}

#[test]
fn a_server_that_ends_during_several_requests_costs_no_photo() {
    for code in [ErrorCode::ModelFailed, ErrorCode::GpuOutOfMemory] {
        let failures = (0..3).map(|_| Err(error(code)));
        let app = App::new(10, FakeModels::new(failures).at_once(3));
        app.finish_trial();
        assert_eq!((app.analyzed(), app.failed()), (10, 0));
        // Three failed, and each of them was asked again.
        assert_eq!(app.models.asked().len(), 13);
        let small = app.models.started().contains(&Device::GpuLowMemory);
        assert_eq!(small, code == ErrorCode::GpuOutOfMemory);
        assert_eq!(app.models.most_loaded(), 1);
    }
}

#[test]
fn a_pause_during_several_requests_blames_nobody_and_repeats_nothing() {
    let models = FakeModels::default().at_once(3).slow(Duration::from_millis(20));
    let app = App::new(30, models);
    let job = app.engine().start_trial(None).unwrap();
    app.wait("a few answers", |app| app.analyzed() >= 6);
    app.engine().pause_job(job).unwrap();
    app.wait_until_paused();
    app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    app.wait_until_idle();
    assert_eq!((app.analyzed(), app.failed()), (30, 0));
    assert_eq!(app.models.asked().len(), 30);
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
fn a_full_disk_is_named() {
    let models = FakeModels::default().starts_with([Err(error(ErrorCode::DiskFull))]);
    let app = App::new(3, models);
    let job = app.engine().start_trial(None).unwrap();
    let paused = app.wait_until_paused();
    assert_eq!(paused.problem, Some(ErrorCode::DiskFull));
    assert!(paused.shortage.unwrap().drive.is_some());
    app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    app.wait_until_idle();
}

#[test]
fn a_question_that_is_too_long_names_its_tag_also_after_a_restart() {
    let too_long = || Err(error(ErrorCode::QuestionTooLong));
    let mut app = App::new(3, FakeModels::new([too_long()]));
    app.engine().start_trial(None).unwrap();
    let together = app.wait_until_paused();
    assert_eq!(together.problem, Some(ErrorCode::QuestionTooLong));
    assert_eq!(together.problem_tag, None, "nine tags were asked");
    assert_eq!(app.models.asked().len(), 1, "asking again does not help");
    app.finish_trial();

    let tag = app.create_tag(bicycle());
    app.models
        .reply([Ok([("tag".to_owned(), RawAnswer::Yes(0.9))].into()), too_long()]);
    let job = app.engine().start_trial(Some(tag)).unwrap();
    assert_eq!(app.wait_until_paused().problem_tag, Some(tag));
    app.start();
    assert_eq!(app.jobs()[0].problem_tag, Some(tag));
    app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    app.wait_until_idle();
}

#[test]
fn photos_whose_analysis_failed_are_counted_once() {
    let mut app = App::new(5, FakeModels::default());
    app.decoder.fail("4.jpg", ErrorCode::FileCorrupt);
    app.decoder.fail("2.jpg", ErrorCode::FileMissing);
    app.finish_trial();
    // A file that never became a photo.
    app.store
        .write(|db| {
            let (path, stamp) = (
                "C:\\photos\\x.jpg",
                Stamp {
                    size: 1,
                    modified_ns: 0,
                },
            );
            library::put_problem(db, path, stamp, None, ProblemStage::Read, ErrorCode::FileCorrupt)
        })
        .unwrap();
    let count = |app: &App| {
        let overview = app.engine().get_jobs().unwrap();
        (overview.photos, overview.failed)
    };
    assert_eq!(count(&app), (5, 1), "not the one that was passed over");
    app.start();
    assert_eq!(count(&app), (5, 1));

    let set_enabled = |enabled| {
        for tag in app.engine().list_tags().unwrap() {
            app.store
                .write(|db| tags::set_enabled(db, tag.id, enabled))
                .unwrap();
        }
    };
    set_enabled(false);
    assert_eq!(count(&app), (5, 0));
    set_enabled(true);
    assert_eq!(count(&app), (5, 1));
    app.store
        .write(|db| Ok(db.execute("UPDATE photo SET visible = 0 WHERE id = 4", [])?))
        .unwrap();
    assert_eq!(count(&app), (4, 0));
}

#[test]
fn an_unfinished_tag_waits_until_it_is_created() {
    let mut app = App::new(1, FakeModels::default());
    assert_eq!(app.engine().get_unfinished_tag().unwrap(), None);
    let unfinished = UnfinishedTag {
        request: "자전거 사진".into(),
        definition: Some(TagDefinition {
            name: String::new(),
            ..bicycle()
        }),
    };
    app.engine()
        .keep_unfinished_tag(Some(unfinished.clone()))
        .unwrap();
    app.start();
    assert_eq!(app.engine().get_unfinished_tag().unwrap(), Some(unfinished));
    app.engine().create_tag(bicycle()).unwrap();
    assert_eq!(app.engine().get_unfinished_tag().unwrap(), None);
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
        engine
            .apply_tags(vec![tag], ApplyTarget::Everything)
            .unwrap_err()
            .code,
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
    // The model gave the same words back.
    assert_eq!(engine.suggest_revision(tag).unwrap(), None);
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
    assert_eq!(engine.undo(None).unwrap().kind, ChangeKind::Question);
    app.store.write(|db| tags::update(db, tag, &better)).unwrap();
    app.models.reply([yes(0.05)]);
    engine.start_trial(Some(tag)).unwrap();
    app.wait_until_idle();
    let result = engine.get_trial_result(tag).unwrap();
    let comparison = result.comparison.unwrap();
    let changed: Vec<_> = result.photos.iter().filter(|photo| photo.changed).collect();
    assert_eq!((changed.len(), comparison.changed), (2, 2));
    assert_eq!((comparison.unsure_before, comparison.unsure_after), (2, 0));
    assert_eq!(comparison.answered, 1);

    let estimate = engine.estimate_apply(tag, ApplyTarget::Everything).unwrap();
    assert_eq!(estimate.photos, 30);
    assert!(estimate.seconds.is_some());
    // Trying is no decision, applying is one for good.
    let last = engine.get_last_change().unwrap();
    assert_eq!(last.unwrap().kind, ChangeKind::Question);
    engine.apply_tags(vec![tag], ApplyTarget::Everything).unwrap();
    assert_eq!(engine.get_last_change().unwrap(), None);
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
    // Nothing was asked alone yet, so this is a guess from the nine together.
    let edited = engine.estimate_apply(TagId(1), ApplyTarget::Everything).unwrap();
    assert_eq!(edited.photos, 230);
    assert!(edited.seconds.is_some());
    let tag = app.create_tag(bicycle());
    engine.start_trial(Some(tag)).unwrap();
    app.wait_until_idle();
    let query = SearchQuery::default();
    let target = ApplyTarget::Search { query: query.clone() };
    let applied = || {
        let tags = engine.list_tags().unwrap();
        let tag = tags.into_iter().find(|found| found.id == tag).unwrap();
        (tag.applied, tag.applied_to)
    };
    assert_eq!(applied(), (Applied::Later, vec![]));
    assert_eq!(engine.estimate_apply(tag, target.clone()).unwrap().photos, 30);
    engine.apply_tags(vec![tag], target).unwrap();
    app.wait_until_idle();
    assert_eq!(applied(), (Applied::Selection, vec![query]));
    add_photos(&app.store, 1000, 3);
    engine.start_new_photos().unwrap();
    app.wait_until_idle();
    assert_eq!(
        app.count("SELECT count(*) FROM ai_answer WHERE photo_id >= 1000"),
        27
    );
}

/// Photo 60 is the newest, so its job would start with it.
#[test]
fn one_unreadable_photo_never_stops_the_others() {
    let app = App::new(60, FakeModels::default());
    app.decoder.fail("60.jpg", ErrorCode::Internal);
    app.decoder.fail("59.jpg", ErrorCode::FileCorrupt);
    app.finish_trial();
    assert_eq!((app.analyzed(), app.failed()), (58, 1));
    app.engine().set_faces_enabled(true).unwrap();
    app.engine().start_faces().unwrap();
    app.wait_until_idle();
    assert_eq!(app.count("SELECT count(*) FROM face_scan"), 59);
}

#[test]
fn a_lost_drive_stops_the_job_until_the_user_goes_on_without_it() {
    for faces in [false, true] {
        let app = App::new(60, FakeModels::default());
        for photo in 41..=60 {
            app.decoder
                .fail(&format!("{photo}.jpg"), ErrorCode::FolderDisconnected);
        }
        let engine = app.engine();
        let job = if faces {
            engine.set_faces_enabled(true).unwrap();
            engine.start_faces()
        } else {
            engine.start_trial(None)
        };
        let job = job.unwrap();
        assert_eq!(
            app.wait_until_paused().problem,
            Some(ErrorCode::FolderDisconnected)
        );
        engine.resume_job(job, ResumeMode::Normal).unwrap();
        app.wait_until_idle();
        let done =
            "SELECT (SELECT count(DISTINCT photo_id) FROM ai_answer) + (SELECT count(*) FROM face_scan)";
        assert_eq!(app.count(done), 40);
    }
}

/// Deleted in the Explorer since the last import.
#[test]
fn missing_files_in_a_folder_that_is_there_stop_nothing() {
    let app = App::new(60, FakeModels::default());
    let folder = app.folder.path().to_str().unwrap();
    app.store
        .write(|db| Ok(db.execute("UPDATE folder SET path = ?1", [folder])?))
        .unwrap();
    for photo in 41..=60 {
        app.decoder.fail(&format!("{photo}.jpg"), ErrorCode::FileMissing);
    }
    app.finish_trial();
    assert_eq!((app.analyzed(), app.failed()), (40, 0));
}

#[test]
fn several_tags_are_applied_together_or_not_at_all() {
    let app = App::new(230, FakeModels::default());
    app.finish_trial();
    let engine = app.engine();
    let tags = ["하나", "둘", "셋"].map(|name| {
        app.create_tag(TagDefinition {
            name: name.into(),
            ..bicycle()
        })
    });
    for tag in &tags[..2] {
        engine.start_trial(Some(*tag)).unwrap();
        app.wait_until_idle();
    }
    let drafts = || engine.list_tags().unwrap().iter().filter(|tag| tag.draft).count();
    let query = SearchQuery::default();
    for target in [ApplyTarget::Everything, ApplyTarget::Search { query }] {
        let error = engine.apply_tags(tags.to_vec(), target).unwrap_err();
        assert_eq!(error.code, ErrorCode::TrialRequired);
    }
    // A built-in tag with its own wording.
    let error = engine.confirm_tags(vec![tags[0], TagId(1)]).unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
    assert_eq!((drafts(), app.jobs().len()), (3, 0));

    engine
        .apply_tags(vec![tags[0], tags[1], tags[0]], ApplyTarget::Everything)
        .unwrap();
    assert_eq!(app.count("SELECT count(*) FROM job WHERE kind = 'tags'"), 2);
    app.wait_until_idle();
    for tag in &tags[..2] {
        let left = engine.estimate_apply(*tag, ApplyTarget::Everything).unwrap();
        assert_eq!(left.photos, 0);
    }
    engine.confirm_tags(vec![tags[2]]).unwrap();
    assert_eq!(drafts(), 0);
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
    let counts = || {
        let tags = app.engine().list_tags().unwrap();
        let counts = tags.into_iter().find(|found| found.id == tag).unwrap().counts;
        (counts.not_applicable, counts.not_analyzed)
    };
    assert_eq!(counts(), (1, 4));

    // As an earlier version left it. The next start puts it right.
    app.store
        .write(|db| Ok(db.execute("DELETE FROM photo_tag WHERE state = 'not_applicable'", [])?))
        .unwrap();
    assert_eq!(counts(), (0, 5));
    potoa_store::Store::open(&app.folder.path().join("potoa.db")).unwrap();
    assert_eq!(counts(), (1, 4));

    app.engine().start_trial(Some(tag)).unwrap();
    app.wait_until_idle();
    assert_eq!(app.models.asked().len() - asked, 4);
    let result = app.engine().get_trial_result(tag).unwrap();
    let missing = |state| result.photos.iter().filter(|photo| photo.state == state).count();
    assert_eq!(
        (missing(TagState::NotApplicable), missing(TagState::NotAnalyzed)),
        (1, 0)
    );
    app.engine()
        .apply_tags(vec![tag], ApplyTarget::Everything)
        .unwrap();
    app.wait_until_idle();
    assert_eq!(counts(), (1, 0));

    // The user says that it is an ordinary photo after all.
    app.store
        .write(|db| {
            let kind = tags::get(db, TagId(1))?;
            let screenshot = "SELECT photo_id FROM not_ordinary";
            let photo = db.query_row(screenshot, [], |row| row.get(0).map(PhotoId))?;
            tags::answer(db, &[photo], kind.id, Some(kind.values[0].id))
        })
        .unwrap();
    assert_eq!(counts(), (0, 1));
    app.engine().start_new_photos().unwrap();
    app.wait_until_idle();
    assert_eq!((counts(), app.models.asked().len() - asked), ((0, 0), 5));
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

// When something goes wrong --------------------------------------------------

#[test]
fn a_model_that_never_works_is_named_even_with_few_photos() {
    let failures = (0..9).map(|_| Err(error(ErrorCode::ModelFailed)));
    let app = App::new(3, FakeModels::new(failures));
    let job = app.engine().start_trial(None).unwrap();
    assert_eq!(app.wait_until_paused().problem, Some(ErrorCode::ModelFailed));
    assert_eq!(app.failed(), 0);
    app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    app.wait_until_idle();
    assert_eq!(app.analyzed(), 3);
}

#[test]
fn a_trial_without_a_single_answer_is_not_finished() {
    let app = App::new(3, FakeModels::default());
    for photo in 1..=3 {
        app.decoder.fail(&format!("{photo}.jpg"), ErrorCode::FileInUse);
    }
    let job = app.engine().start_trial(None).unwrap();
    for _ in 0..2 {
        let paused = app.wait_until_paused();
        assert_eq!((paused.problem, paused.skipped), (Some(ErrorCode::FileInUse), 3));
        assert!(!app.engine().get_trial().unwrap().finished);
        app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    }
}

#[test]
fn a_model_that_does_not_come_back_at_once_gets_more_time() {
    let late = || Err(error(ErrorCode::ModelTimeout));
    let models =
        FakeModels::new([late(), late()]).starts_with([Ok(()), Err(error(ErrorCode::GpuUnavailable))]);
    let app = App::new(3, models);
    app.finish_trial();
    assert_eq!((app.analyzed(), app.failed()), (3, 0));
}

#[test]
fn a_model_that_hangs_does_not_hold_up_a_pause_or_the_end_of_the_app() {
    for closes in [false, true] {
        let mut app = App::new(3, FakeModels::default().slow(Duration::from_secs(60)));
        let job = app.engine().start_trial(None).unwrap();
        app.wait("a request", |app| app.jobs()[0].status == JobStatus::Running);
        let start = Instant::now();
        if closes {
            app.engine = None;
        } else {
            app.engine().pause_job(job).unwrap();
            app.wait("the model to end", |app| app.models.loaded() == 0);
            assert_eq!(app.jobs()[0].problem, None);
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        assert_eq!(app.failed(), 0);
    }
}

#[test]
fn photos_that_come_while_a_job_runs_are_done_when_it_is_asked_for_again() {
    let app = App::new(60, FakeModels::default().slow(Duration::from_millis(5)));
    app.finish_trial();
    add_photos(&app.store, 61, 30);
    app.engine().start_full_run().unwrap();
    app.wait("some answers", |app| app.analyzed() >= 65);
    add_photos(&app.store, 91, 2);
    app.engine().start_full_run().unwrap();
    assert_eq!(app.jobs().len(), 1);
    app.wait_until_idle();
    assert_eq!(app.analyzed(), 92);
}

#[test]
fn a_finished_job_says_how_many_photos_it_passed_over() {
    let app = App::new(5, FakeModels::default());
    app.decoder.fail("2.jpg", ErrorCode::FileInUse);
    app.decoder.fail("3.jpg", ErrorCode::FileCloudOnly);
    app.finish_trial();
    let skipped = app.engine().get_jobs().unwrap().skipped;
    assert_eq!(
        skipped,
        [SkippedPhotos {
            kind: JobKind::Trial,
            photos: 2
        }]
    );
    app.engine().start_full_run().unwrap();
    app.wait_until_idle();
    let kinds: Vec<_> = app
        .engine()
        .get_jobs()
        .unwrap()
        .skipped
        .iter()
        .map(|s| s.kind)
        .collect();
    assert_eq!(kinds, [JobKind::Trial, JobKind::Tags]);
}

#[test]
fn a_file_that_changed_since_the_import_is_imported_again_before_it_is_analyzed() {
    let app = App::new(5, FakeModels::default());
    app.store
        .write(|db| Ok(db.execute("UPDATE photo_file SET size = 2 WHERE id = 3", [])?))
        .unwrap();
    app.engine().start_trial(None).unwrap();
    app.wait("an import", |app| {
        !app.events.statuses(JobKind::Import).is_empty()
    });
    assert_eq!((app.analyzed(), app.failed()), (4, 0));
    assert!(!app.decoder.decoded().contains(&"3.jpg".to_owned()));
}

// What the user is told about time and work ----------------------------------

/// The example of PRD REV-10.
#[test]
fn a_trial_says_how_many_reviews_the_whole_library_brings() {
    let unsure = || {
        let mut answers = builtin_answers().unwrap();
        answers.insert("food".into(), RawAnswer::Yes(0.6));
        Ok(answers)
    };
    let app = App::new(277, FakeModels::new((0..4).map(|_| unsure())));
    app.finish_trial();
    let food = app.count("SELECT id FROM tag WHERE builtin_key = 'food'");
    let food = TagId(food);
    let trial = || {
        let tags = app.engine().get_trial().unwrap().tags;
        let tag = tags.into_iter().find(|trial| trial.tag == food).unwrap();
        (tag.to_review, tag.expected_reviews)
    };
    assert_eq!(app.engine().get_trial().unwrap().photos, 200);
    // 4 + 4/200 * 77
    assert_eq!(trial(), (4, 6));

    let result = app.engine().get_trial_result(food).unwrap();
    let mut open = result
        .photos
        .iter()
        .filter(|photo| photo.state == TagState::Unsure);
    let answered = open.next().unwrap();
    app.engine()
        .set_tag_value(vec![answered.photo], food, answered.value)
        .unwrap();
    // 3 + 4/200 * 77
    assert_eq!(trial(), (3, 5));
}

#[test]
fn a_trial_tells_the_time_from_the_20th_photo_and_keeps_what_it_did_when_it_is_left() {
    let app = App::new(300, FakeModels::default().slow(Duration::from_millis(10)));
    let job = app.engine().start_trial(None).unwrap();
    app.wait("10 answers", |app| app.analyzed() >= 10);
    app.engine().pause_job(job).unwrap();
    let paused = app.wait_until_paused();
    assert!(paused.done < 20);
    assert_eq!(paused.seconds_left, None);
    assert_eq!(app.engine().get_trial().unwrap().seconds, None);
    app.engine().resume_job(job, ResumeMode::Normal).unwrap();

    // Of this run: a pause starts the measurement again.
    app.wait("the time", |app| app.jobs()[0].seconds_left.is_some());
    assert!(app.jobs()[0].done < 60);
    let whole = app.engine().get_trial().unwrap().seconds.unwrap();
    assert!(whole >= app.jobs()[0].seconds_left.unwrap());

    app.engine().cancel_job(job).unwrap();
    app.wait("the lane", |app| app.models.loaded() == 0);
    let done = app.analyzed();
    assert_eq!(app.models.asked().len() as u32, done);
    app.finish_trial();
    app.engine().start_full_run().unwrap();
    app.wait_until_idle();
    assert_eq!((app.analyzed(), app.models.asked().len()), (300, 300));
}
