//! The SQL search finds exactly what `potoa_core::search::matches` describes.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod common;

use common::{Library, choice, file, open, place, put_answer};
use potoa_core::{
    date::{DateSource, PartialDate},
    ids::{PersonId, PhotoId, PlaceId, TagId, ValueId},
    search::{
        DateCondition, MatchResult, PersonState, PhotoFacts, SearchQuery, TagFacts, TagValueRef, UnsureMode,
        matches,
    },
    tag::{Resolved, TagState},
};
use potoa_store::{
    library, photos,
    search::{self, Hit},
    tags::{self, Photos},
};
use potoa_testkit::Rng;

const PHOTOS: u64 = 300;
const QUERIES: usize = 1000;

#[test]
fn sql_and_core_agree_on_random_libraries() {
    for seed in 1..=3 {
        let mut rng = Rng::new(seed);
        let library = open();
        let tags = fill(&library, &mut rng);
        let facts = facts(&library, &tags);
        let places: Vec<PlaceId> = library.read(search::places).iter().map(|p| p.id).collect();
        let mut shown = 0;
        for number in 0..QUERIES {
            let query = random_query(&mut rng, &tags, &places);
            let hits = library.read(|db| search::find(db, &query));
            let mut found: Vec<PhotoId> = hits
                .iter()
                .filter(|h| h.is_shown(&query))
                .map(|h| h.photo)
                .collect();
            found.sort_unstable();
            let expected: Vec<PhotoId> = facts
                .iter()
                .filter(|(_, facts)| query.unsure.shows(matches(&query, facts)))
                .map(|(photo, _)| *photo)
                .collect();
            assert_eq!(found, expected, "seed {seed}, query {number}: {query:?}");
            check_results(&query, &hits, &facts);
            shown += found.len();
        }
        assert!(shown > QUERIES, "too few hits to mean anything: {shown}");
    }
}

/// Also how sure a match is, which the UI counts.
fn check_results(query: &SearchQuery, hits: &[Hit], facts: &[(PhotoId, PhotoFacts)]) {
    for hit in hits {
        let (_, facts) = facts.iter().find(|(photo, _)| *photo == hit.photo).unwrap();
        let expected = matches(query, facts);
        if hit.date_match == potoa_core::search::DateMatch::Yes && hit.result.is_some() {
            assert_eq!(hit.result, Some(expected), "{query:?}");
        } else {
            assert_eq!(expected, MatchResult::No, "{query:?}");
        }
    }
}

#[test]
fn hits_come_in_display_order_and_hidden_photos_do_not() {
    let library = open();
    let folder = library.add_folder("C:\\p");
    let dated = |name: &str, date: Option<&str>| {
        let mut file = file(&format!("C:\\p\\{name}.jpg"), name);
        file.metadata.captured = date.map(|date| date.parse().unwrap());
        library.put(file)
    };
    let undated_b = dated("b", None);
    let undated_a = dated("a", None);
    let year = dated("c", Some("2023"));
    let january = dated("d", Some("2023-01"));
    let day = dated("e", Some("2023-01-01"));
    let newer = dated("f", Some("2024-02-01T10:00:00"));

    let all = SearchQuery::default();
    let photos = |hits: Vec<Hit>| hits.into_iter().map(|hit| hit.photo).collect::<Vec<_>>();
    let found = photos(library.read(|db| search::find(db, &all)));
    assert_eq!(found, [newer, day, january, year, undated_a, undated_b]);

    library.write(|db| library::remove_folder(db, folder, common::NOW));
    assert_eq!(library.read(|db| search::count(db, &all)), 0);
    library.add_folder("c:\\P\\");
    assert_eq!(library.read(|db| search::count(db, &all)), 6);
}

fn fill(library: &Library, rng: &mut Rng) -> Vec<tags::TagRow> {
    library.add_folder("C:\\p");
    let mut photos = Vec::new();
    for id in 0..PHOTOS {
        // Post numbers of random moments since 2010. Some lie in the future.
        let name = match rng.next(3) {
            0 => format!(
                "account{}-{}-01",
                rng.next(4),
                1_000_000_000_000_000_000 + rng.next(1 << 60)
            ),
            _ => format!("{id}"),
        };
        let mut file = file(&format!("C:\\p\\{id}\\{name}.jpg"), &format!("{id}"));
        file.metadata.captured = (rng.next(2) == 0).then(|| random_date(rng));
        if rng.next(3) == 0 {
            file.metadata.coordinates = Some(potoa_core::photo::Coordinates {
                latitude: 1.0,
                longitude: 1.0,
            });
            let region = rng.next(3);
            file.place = Some(place(
                "KRorea",
                &format!("region {region}"),
                &format!("city {}", rng.next(2)),
            ));
        }
        let photo = library.put(file);
        if rng.next(8) == 0 {
            let date = random_date(rng);
            let date = PartialDate::new(date.start(), potoa_core::date::DatePrecision::Day).unwrap();
            library.write(|db| photos::set_dates(db, &[photo], Some(date), true));
        }
        photos.push(photo);
    }
    library.write(|db| {
        for person in 1..=3 {
            db.execute(
                "INSERT INTO person (id, name) VALUES (?1, 'person ' || ?1)",
                [person],
            )?;
        }
        let mut tags = Vec::new();
        for name in ["하나", "둘", "셋"] {
            let labels = [
                format!("{name}가"),
                format!("{name}나"),
                format!("{name}다"),
                "모르겠음".to_owned(),
            ];
            let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
            let tag = tags::create(db, &choice(name, &labels))?;
            db.execute("UPDATE tag SET status = 'active' WHERE id = ?1", [tag.0])?;
            tags.push(tags::get(db, tag)?);
        }
        let kind = tags::list(db)?.remove(0);
        for photo in &photos {
            let kinds = [[0.9, 0.1], [0.1, 0.9], [0.5, 0.5]][rng.next(3) as usize];
            put_answer(
                db,
                *photo,
                kind.id,
                &[("photo", kinds[0]), ("document", kinds[1])],
            )?;
            for tag in &tags {
                if rng.next(8) == 0 {
                    continue;
                }
                let scores: Vec<u64> = tag.values.iter().map(|_| 1 + rng.next(20).pow(2)).collect();
                let sum: u64 = scores.iter().sum();
                let answer: Vec<(&str, f64)> = tag
                    .values
                    .iter()
                    .zip(scores)
                    .map(|(value, score)| (value.key.as_str(), score as f64 / sum as f64))
                    .collect();
                put_answer(db, *photo, tag.id, &answer)?;
                if rng.next(6) == 0 {
                    let value = tag.values[rng.next(4) as usize].id;
                    db.execute(
                        "INSERT INTO human_answer VALUES (?1, ?2, ?3, 0)",
                        [photo.0, tag.id.0, value.0],
                    )?;
                }
            }
        }
        tags::rebuild(db, Photos::All)?;
        // After the rebuild, which knows no unsure people without faces.
        for photo in &photos {
            for person in 1..=3_u32 {
                let states = ["auto", "unsure", "human_yes", "human_no"];
                if let Some(state) = states.get(rng.next(6) as usize) {
                    db.execute(
                        "INSERT INTO photo_person VALUES (?1, ?2, ?3)",
                        (photo.0, person, state),
                    )?;
                }
            }
        }
        Ok(tags)
    })
}

/// What the database holds about every photo, read without the search.
fn facts(library: &Library, tags: &[tags::TagRow]) -> Vec<(PhotoId, PhotoFacts)> {
    library.read(|db| {
        let mut all = Vec::new();
        for id in 1..=PHOTOS as u32 {
            let photo = PhotoId(id);
            let mut facts = PhotoFacts {
                date: photos::get(db, photo)?.date,
                accounts: photos::accounts(db, photo)?,
                ..PhotoFacts::default()
            };
            let places: [Option<u32>; 3] = db.query_row(
                "SELECT country_id, region_id, city_id FROM photo WHERE id = ?1",
                [id],
                |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]),
            )?;
            facts.places = places.into_iter().flatten().map(PlaceId).collect();
            let mut people = db.prepare("SELECT person_id, state FROM photo_person WHERE photo_id = ?1")?;
            let mut rows = people.query([id])?;
            while let Some(row) = rows.next()? {
                let state = match row.get::<_, String>(1)?.as_str() {
                    "auto" => PersonState::Auto,
                    "unsure" => PersonState::Unsure,
                    "human_yes" => PersonState::HumanYes,
                    _ => PersonState::HumanNo,
                };
                facts.people.push((PersonId(row.get(0)?), state));
            }
            let mut states = db
                .prepare("SELECT tag_id, state, value_id, runner_up_id FROM photo_tag WHERE photo_id = ?1")?;
            let mut rows = states.query([id])?;
            while let Some(row) = rows.next()? {
                let tag = TagId(row.get(0)?);
                let value = row.get::<_, Option<u32>>(2)?.map(ValueId);
                let Some(definition) = tags.iter().find(|definition| definition.id == tag) else {
                    continue;
                };
                facts.tags.push(TagFacts {
                    tag,
                    resolved: Resolved {
                        state: match row.get::<_, String>(1)?.as_str() {
                            "auto" => TagState::Auto,
                            "unsure" => TagState::Unsure,
                            "human" => TagState::Human,
                            "failed" => TagState::Failed,
                            _ => TagState::NotApplicable,
                        },
                        value,
                        runner_up: row.get::<_, Option<u32>>(3)?.map(ValueId),
                    },
                    says_unknown: value == Some(definition.values[3].id),
                });
            }
            all.push((photo, facts));
        }
        Ok(all)
    })
}

fn random_date(rng: &mut Rng) -> PartialDate {
    let (year, month, day) = (2021 + rng.next(3), 1 + rng.next(12), 1 + rng.next(28));
    let text = match rng.next(4) {
        0 => format!("{year}"),
        1 => format!("{year}-{month:02}"),
        2 => format!("{year}-{month:02}-{day:02}"),
        _ => format!("{year}-{month:02}-{day:02}T12:00:00"),
    };
    text.parse().unwrap()
}

fn random_query(rng: &mut Rng, tags: &[tags::TagRow], places: &[PlaceId]) -> SearchQuery {
    let mut query = SearchQuery {
        unsure: [UnsureMode::Hide, UnsureMode::Include, UnsureMode::Only][rng.next(3) as usize],
        ..SearchQuery::default()
    };
    for _ in 0..rng.next(4) {
        let tag = &tags[rng.next(3) as usize];
        query.values.push(TagValueRef {
            tag: tag.id,
            value: tag.values[rng.next(4) as usize].id,
        });
    }
    for _ in 0..rng.next(3).saturating_sub(1) + rng.next(2) {
        query.people.push(PersonId(1 + rng.next(3) as u32));
    }
    for _ in 0..rng.next(3) {
        query.dates.push(match rng.next(5) {
            0 => DateCondition::Unknown,
            1 => DateCondition::MonthUnknown {
                year: 2021 + rng.next(3) as i16,
            },
            _ => {
                let (a, b) = (random_date(rng), random_date(rng));
                let (from, to) = if a.start() <= b.start() { (a, b) } else { (b, a) };
                DateCondition::Range { from, to }
            }
        });
    }
    if rng.next(5) == 0 {
        let sources = [
            DateSource::Human,
            DateSource::Capture,
            DateSource::FileName,
            DateSource::Post,
        ];
        query.date_sources.push(sources[rng.next(4) as usize]);
        query.date_sources.push(sources[rng.next(4) as usize]);
    }
    if rng.next(4) == 0 {
        query.places.push(places[rng.next(places.len() as u64) as usize]);
    }
    if rng.next(5) == 0 {
        query.accounts.push(format!("account{}", rng.next(4)));
    }
    query
}
