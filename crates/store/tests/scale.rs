//! 15,000 photos with 20 tags: the schema answers within one second (PRD SRCH-1).
//!
//! `cargo test -p potoa-store --test scale -- --nocapture` prints the times.

use std::time::{Duration, Instant};

use potoa_core::file_name::Origin;
use potoa_store::{Store, StoreResult};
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

    let searches = [
        ("whole library in display order", "SELECT id, ratio FROM photo WHERE visible = 1 ORDER BY {order}"),
        (
            "two tags, one with two values, with unsure ones",
            "SELECT id, ratio FROM photo p WHERE visible = 1
             AND EXISTS (SELECT 1 FROM photo_tag t WHERE t.photo_id = p.id AND t.tag_id = 1
                 AND (t.value_id IN (1, 2) OR (t.state = 'unsure' AND t.runner_up_id IN (1, 2))))
             AND EXISTS (SELECT 1 FROM photo_tag t WHERE t.photo_id = p.id AND t.tag_id = 2
                 AND t.value_id = 13)
             ORDER BY {order}",
        ),
        (
            "tag, year and account",
            "SELECT id, ratio FROM photo p WHERE visible = 1
             AND date_start >= 1577836800 AND date_end <= 1609459200
             AND EXISTS (SELECT 1 FROM photo_tag t WHERE t.photo_id = p.id AND t.tag_id = 3 AND t.value_id = 21)
             AND EXISTS (SELECT 1 FROM photo_file f WHERE f.photo_id = p.id AND f.account LIKE 'account_1%')
             ORDER BY {order}",
        ),
        (
            "photos of every value within a search, for suggestions",
            "SELECT o.value_id, count(*) FROM photo_tag t JOIN photo p ON p.id = t.photo_id AND p.visible = 1
             JOIN photo_tag o ON o.photo_id = t.photo_id AND o.state <> 'unsure'
             WHERE t.tag_id = 1 AND t.value_id = 1 GROUP BY o.value_id",
        ),
    ];
    for (name, sql) in searches {
        let sql = sql.replace(
            "{order}",
            "date_start DESC, date_precision DESC, main_folder_key, main_name_key, id",
        );
        let start = Instant::now();
        let rows = store.read(|db| count_rows(db, &sql)).unwrap();
        let took = start.elapsed();
        println!("{name}: {rows} rows in {took:?}");
        assert!(rows > 0, "{name} found nothing, so it measures nothing");
        assert!(took < LIMIT, "{name} took {took:?}");
    }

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

fn count_rows(db: &Transaction<'_>, sql: &str) -> StoreResult<usize> {
    let mut statement = db.prepare(sql)?;
    let mut rows = statement.query([])?;
    let mut count = 0;
    while let Some(row) = rows.next()? {
        std::hint::black_box(row.get::<_, i64>(0)?);
        count += 1;
    }
    Ok(count)
}

fn fill(db: &Transaction<'_>) -> StoreResult<()> {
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
            let state = if unsure { "unsure" } else { "auto" };
            tags.execute(params![id, tag as i64, state, guess, unsure.then_some(second)])?;
        }
    }
    Ok(())
}
