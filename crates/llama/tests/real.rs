//! With the real llama-server and models: `cargo test -p potoa-llama -- --ignored --nocapture`.
//! The photos are public ones from COCO.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

use potoa_assets::Assets;
use potoa_core::{
    ErrorCode, builtin,
    criteria::{MAX_CRITERION_CHARS, MAX_QUESTION_CHARS},
    ports::{Device, ModelHost, Question, RawAnswer},
    tag::TagKind,
};
use potoa_llama::LlamaHost;

const LIMIT: Duration = Duration::from_secs(60);

fn local() -> PathBuf {
    std::env::var_os("POTOA_DEV_ASSETS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local"),
        PathBuf::from,
    )
}

fn host() -> LlamaHost {
    LlamaHost::new(Arc::new(Assets::new(&local(), &local()).unwrap()))
}

fn photos(count: usize) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<_> = fs::read_dir(local().join("photos/coco"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jpg"))
        .collect();
    files.sort();
    files
        .iter()
        .take(count)
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read(path).unwrap())
        })
        .collect()
}

fn builtin_questions() -> Vec<Question> {
    builtin::TAGS.iter().map(Question::from).collect()
}

/// Set `ANSWERS` to a file to compare the probabilities with another client.
#[test]
#[ignore = "needs .local"]
fn every_built_in_question_gets_a_probability() {
    let start = Instant::now();
    let mut model = host().start_decision(Device::Gpu).unwrap();
    println!("ready after {:?}", start.elapsed());
    let mut all = BTreeMap::new();
    let start = Instant::now();
    let photos = photos(20);
    for (name, jpeg) in &photos {
        let answers = model.ask(jpeg, &builtin_questions(), LIMIT).unwrap();
        for answer in answers.values() {
            let sum = match answer {
                RawAnswer::Yes(yes) => checked(*yes),
                RawAnswer::Choice(values) => values.values().copied().map(checked).sum(),
            };
            assert!(sum < 1.001, "{sum}");
        }
        let plain: BTreeMap<_, _> = answers
            .into_iter()
            .map(|(key, answer)| match answer {
                RawAnswer::Yes(yes) => (key, BTreeMap::from([("true".to_owned(), yes)])),
                RawAnswer::Choice(values) => (key, values),
            })
            .collect();
        all.insert(name.clone(), plain);
    }
    println!("{:?} for each photo", start.elapsed() / photos.len() as u32);
    if let Some(file) = std::env::var_os("ANSWERS") {
        fs::write(file, serde_json::to_string(&all).unwrap()).unwrap();
    }
}

fn checked(probability: f64) -> f64 {
    assert!((0.0..=1.0).contains(&probability), "{probability}");
    probability
}

#[test]
#[ignore = "needs .local"]
fn a_request_that_takes_too_long_leaves_the_session_usable() {
    let mut model = host().start_decision(Device::Gpu).unwrap();
    let (_, jpeg) = &photos(1)[0];
    let late = model
        .ask(jpeg, &builtin_questions(), Duration::from_millis(5))
        .unwrap_err();
    assert_eq!(late.code, ErrorCode::ModelTimeout);
    assert!(model.ask(jpeg, &builtin_questions(), LIMIT).is_ok());
}

#[test]
#[ignore = "needs .local"]
fn less_memory_gives_the_same_answers() {
    let (_, jpeg) = &photos(1)[0];
    let ask = |device| {
        let mut model = host().start_decision(device).unwrap();
        match model.ask(jpeg, &builtin_questions(), LIMIT).unwrap()["food"] {
            RawAnswer::Yes(yes) => yes,
            RawAnswer::Choice(_) => panic!("not a yes/no question"),
        }
    };
    let difference = ask(Device::Gpu) - ask(Device::GpuLowMemory);
    assert!(difference.abs() < 0.05, "{difference}");
}

#[test]
#[ignore = "needs .local"]
fn drafts_have_the_asked_form() {
    let mut model = host().start_draft(Device::Gpu).unwrap();
    let bicycle = model.draft("자전거 타는 사진 따로 모아줘", LIMIT).unwrap();
    assert_eq!((bicycle.kind, bicycle.values.len()), (TagKind::YesNo, 2));
    let weather = model.draft("날씨별로 나눠줘. 맑음, 흐림, 비, 눈", LIMIT).unwrap();
    assert_eq!((weather.kind, weather.values.len()), (TagKind::Choice, 4));
}

/// A square photo takes the most tokens.
#[test]
#[ignore = "needs .local"]
fn the_longest_question_fits_and_a_longer_one_is_named() {
    let mut model = host().start_decision(Device::Gpu).unwrap();
    let mut photo = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_fn(1024, 1024, |x, y| image::Rgb([x as u8, y as u8, (x ^ y) as u8]))
        .write_to(&mut photo, image::ImageFormat::Jpeg)
        .unwrap();
    let mut ask = |chars: usize| {
        // Ordinary Korean, about 0.9 tokens for each character.
        let text: String = "하늘과 바다가 함께 보이는 넓은 풍경 사진, "
            .chars()
            .cycle()
            .take(chars)
            .collect();
        let options = (0..9).map(|n| (n.to_string(), text.clone())).collect();
        let question = Question {
            key: "tag".into(),
            kind: TagKind::Choice,
            instructions: text.clone(),
            options,
        };
        model.ask(photo.get_ref(), &[question], LIMIT)
    };
    assert!(ask(MAX_QUESTION_CHARS / 10).is_ok());
    assert_eq!(
        ask(MAX_CRITERION_CHARS).unwrap_err().code,
        ErrorCode::QuestionTooLong
    );
}
