//! 15,000 photos with 20 tags: the schema answers within one second (PRD SRCH-1).
//!
//! `cargo test -p potoa-store --test scale -- --nocapture` prints the times.

use std::time::{Duration, Instant};

use potoa_core::{
    file_name::Origin,
    ids::{TagId, ValueId},
    search::{DateCondition, SearchQuery, TagValueRef, UnsureMode},
};
use potoa_store::{Store, StoreResult, analysis, people, review, search, tags::Photos};
use potoa_testkit::{Rng, library};
use rusqlite::{Transaction, params};

const PHOTOS: usize = 15_000;
const TAGS: u64 = 20;
const VALUES: u64 = 10;
const LIMIT: Duration = Duration::from_secs(1);

#[test]
fn typical_searches_stay_within_a_second() {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("potoa.db")).unwrap();
    store.write(fill).unwrap();

    let value = |tag: u32, value: u32| TagValueRef {
        tag: TagId(tag),
        value: ValueId((tag - 1) * VALUES as u32 + value),
    };
    let year = DateCondition::Range {
        from: "2020".parse().unwrap(),
        to: "2020".parse().unwrap(),
    };
    let searches = [
        ("whole library", SearchQuery::default()),
        (
            "two tags, one with two values, with unsure ones",
            SearchQuery {
                values: vec![value(1, 1), value(1, 2), value(2, 3)],
                unsure: UnsureMode::Include,
                ..SearchQuery::default()
            },
        ),
        (
            "tag, year and accounts",
            SearchQuery {
                values: vec![value(3, 1), value(3, 2), value(3, 3)],
                dates: vec![year],
                accounts: (0..100).map(|n| format!("account_{n}")).collect(),
                ..SearchQuery::default()
            },
        ),
    ];
    for (name, query) in searches {
        let start = Instant::now();
        let hits = store.read(|db| search::find(db, &query)).unwrap();
        let took = start.elapsed();
        let shown = hits.iter().filter(|hit| hit.is_shown(&query)).count();
        println!("{name}: {shown} photos in {took:?}");
        assert!(shown > 0, "{name} found nothing, so it measures nothing");
        assert!(took < LIMIT, "{name} took {took:?}");
    }
    let start = Instant::now();
    store.read(search::values).unwrap();
    println!("photos of every value, for suggestions: {:?}", start.elapsed());
    assert!(start.elapsed() < LIMIT);

    // The menu shows these after every change.
    let start = Instant::now();
    let to_review = store.read(|db| review::count_to_review(db, Photos::All)).unwrap();
    println!("{to_review:?} in {:?}", start.elapsed());
    assert!(to_review.tags > 0 && start.elapsed() < LIMIT);
    let start = Instant::now();
    let unnamed = store.read(|db| people::count_unnamed(db, 3)).unwrap();
    let questions = store.read(people::open_questions).unwrap().len();
    println!(
        "{unnamed} groups and {questions} questions in {:?}",
        start.elapsed()
    );
    assert!(unnamed > 0 && questions > 0 && start.elapsed() < LIMIT);

    // The status bar asks for it every second while a job runs.
    let start = Instant::now();
    let failed = store.read(analysis::count_failed).unwrap();
    println!("{failed} failed photos in {:?}", start.elapsed());
    assert!(failed > 0 && start.elapsed() < LIMIT);

    // A new strictness rewrites the state of one tag on every photo.
    let start = Instant::now();
    store
        .write(|db| {
            let mut update =
                db.prepare("UPDATE photo_tag SET state = 'auto' WHERE photo_id = ?1 AND tag_id = 1")?;
            for id in 1..=PHOTOS as i64 {
                update.execute([id])?;
            }
            Ok(())
        })
        .unwrap();
    println!("rewrite one tag: {:?}", start.elapsed());
    assert!(start.elapsed() < LIMIT);
}

fn fill(db: &Transaction<'_>) -> StoreResult<()> {
    // Twenty tags with known ids instead of the built-in ones.
    db.execute("DELETE FROM tag", [])?;
    db.execute(
        "INSERT INTO folder (id, path, path_key) VALUES (1, 'C:\\photos', 'c:\\photos')",
        [],
    )?;
    for tag in 1..=TAGS {
        db.execute(
            "INSERT INTO tag (id, name, kind, scope, status, enabled, strictness, position)
             VALUES (?1, ?1, 'choice', 'everything', 'active', 1, 'normal', ?1)",
            [tag as i64],
        )?;
        for value in 1..=VALUES {
            db.execute(
                "INSERT INTO tag_value (id, tag_id, key, label, role, position) VALUES (?1, ?2, ?3, ?3, 'normal', ?3)",
                [((tag - 1) * VALUES + value) as i64, tag as i64, value as i64],
            )?;
        }
    }

    // A face in every photo, five for each of 3,000 people.
    db.execute_batch(
        "PRAGMA defer_foreign_keys = ON;
         INSERT INTO analysis_setup (id, purpose, model, runtime, image_side, prompt_version, question_set)
             VALUES (1, 'faces', '', '', 1, 0, '');
         WITH RECURSIVE n (i) AS (SELECT 0 UNION ALL SELECT i + 1 FROM n WHERE i < 2999)
             INSERT INTO face_cluster (id) SELECT i FROM n;
         WITH RECURSIVE n (i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 15000)
             INSERT INTO face (photo_id, setup_id, cluster_id, box_left, box_top, box_width, box_height, score,
                 embedding)
             SELECT i, 1, i % 3000, 0, 0, 0.1, 0.1, 1, zeroblob(512) FROM n;
         INSERT INTO face_question SELECT id, id + 1, 0.5 FROM face_cluster WHERE id < 200;",
    )?;
    let mut rng = Rng::new(7);
    let mut photos = db.prepare(
        "INSERT INTO photo (id, fingerprint, format, width, height, auto_date_start, auto_date_end,
             auto_date_precision, auto_date_source, main_folder_key, main_name_key, ratio, created_at)
         VALUES (?1, ?2, 'jpeg', 4000, 3000, ?3, ?3 + 1, iif(?3 IS NULL, NULL, 4), ?4, ?5, ?6, ?7, 0)",
    )?;
    let mut files = db.prepare(
        "INSERT INTO photo_file (photo_id, folder_id, path, path_key, size, modified_ns, status, fields,
             parsed_name, rules_version, origin, account)
         VALUES (?1, 1, ?2, ?2, 1, 1, 'present', '{}', ?3, 1, ?4, ?5)",
    )?;
    let mut tags = db.prepare(
        "INSERT INTO photo_tag (photo_id, tag_id, state, value_id, runner_up_id) VALUES (?1, ?2, ?3, ?4, ?5)",
    )?;
    for (id, photo) in (1_i64..).zip(library(PHOTOS, 7)) {
        let x = photo.origin == Origin::X;
        let source = photo.date.map(|_| if x { "post" } else { "capture" });
        photos.execute(params![
            id,
            photo.hash,
            photo.date,
            source,
            photo.folder,
            photo.file_name,
            photo.ratio
        ])?;
        let path = format!("{}\\{}", photo.folder, photo.file_name);
        files.execute(params![
            id,
            path,
            photo.file_name,
            if x { "x" } else { "unknown" },
            photo.account
        ])?;
        for tag in 1..=TAGS {
            let mut value = || ((tag - 1) * VALUES + 1 + rng.next(VALUES)) as i64;
            let (guess, second) = (value(), value());
            let unsure = rng.next(8) == 0;
            // As when the file of every fifteenth photo is broken: no tag has an answer.
            if id % 15 == 0 {
                tags.execute(params![id, tag as i64, "failed", None::<i64>, None::<i64>])?;
                continue;
            }
            let state = if unsure { "unsure" } else { "auto" };
            tags.execute(params![id, tag as i64, state, guess, unsure.then_some(second)])?;
        }
    }
    Ok(())
}
