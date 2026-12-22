//! Acceptance examples from the PRD. Remove `#[ignore]` with the implementation.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::collections::{BTreeMap, BTreeSet};

use jiff::{civil::date, tz::TimeZone};
use potoa_core::{
    date::{DateSource, PartialDate, PhotoDate, choose_automatic},
    file_name::{NameContext, NameFacts, Origin, parse},
    ids::ValueId,
    photo::PhotoFormat,
    save::{SaveInput, WritableFields, plan},
    tag::{AiOutcome, PassScores, Probabilities, StateInput, Strictness, TagKind, TagState, resolve},
};

fn name(stem: &str) -> NameFacts {
    let time_zone = TimeZone::fixed(jiff::tz::offset(9));
    parse(
        stem,
        &NameContext {
            time_zone,
            now: date(2026, 12, 22).at(0, 0, 0, 0),
        },
    )
}

fn day(facts: &NameFacts) -> Option<String> {
    facts.date.map(|d| d.value.to_string().chars().take(10).collect())
}

fn dated(text: &str, source: DateSource) -> PhotoDate {
    PhotoDate {
        value: text.parse().unwrap(),
        source,
    }
}

#[test]
fn partial_dates_cover_a_range_and_round_trip() {
    for text in ["2023", "2023-05", "2023-05-01", "2023-05-01T12:30:45"] {
        assert_eq!(text.parse::<PartialDate>().unwrap().to_string(), text);
    }
    let may: PartialDate = "2023-05".parse().unwrap();
    assert_eq!(may.start(), date(2023, 5, 1).at(0, 0, 0, 0));
    assert_eq!(may.end(), date(2023, 6, 1).at(0, 0, 0, 0));
    for wrong in [
        "",
        "2023-02-30",
        "2023-13",
        "23-05-01",
        "2023/05/01",
        "2023-05-01 12:30:45",
    ] {
        assert!(wrong.parse::<PartialDate>().is_err(), "{wrong}");
    }
}

#[test]
#[ignore = "track A"]
fn x_post_ids_give_the_post_date_and_account() {
    let facts = name("sample_-2120230501345678901-01");
    assert_eq!(facts.origin, Origin::X);
    assert_eq!(day(&facts).as_deref(), Some("2026-11-11"));
    assert_eq!(facts.date.unwrap().source, DateSource::Post);
    assert_eq!(facts.account.as_deref(), Some("sample_"));
}

#[test]
#[ignore = "track A"]
fn known_names_are_read_whole_and_others_are_not_guessed() {
    for stem in [
        "KakaoTalk_20230501_123045678",
        "IMG_20230501_123045",
        "PXL_20230501_123045(1)",
    ] {
        assert_eq!(day(&name(stem)).as_deref(), Some("2023-05-01"), "{stem}");
    }
    for stem in ["IMG_1234", "DSC01234", "photo20230501999", "KakaoTalk_20230231_1"] {
        assert_eq!(day(&name(stem)), None, "{stem}");
    }
}

#[test]
#[ignore = "track A"]
fn automatic_dates_prefer_evidence_then_the_earliest() {
    let capture = dated("2022-01-01T00:00:00", DateSource::Capture);
    let early = dated("2020-01-01", DateSource::FileName);
    let late = dated("2021-01-01", DateSource::FileName);
    let post = dated("2019-01-01", DateSource::Post);
    assert_eq!(choose_automatic(&[post, late, early, capture]), Some(capture));
    assert_eq!(choose_automatic(&[post, late, early]), Some(early));
    assert_eq!(choose_automatic(&[]), None);
}

#[test]
#[ignore = "track A"]
fn a_human_answer_always_wins() {
    let (yes, no) = (ValueId(1), ValueId(2));
    let sure_yes = Probabilities(BTreeMap::from([(yes, 0.99), (no, 0.01)]));
    let scores = PassScores::of(TagKind::YesNo, Strictness::Normal);
    let state = |human, applies| {
        resolve(&StateInput {
            human,
            applies,
            ai: AiOutcome::Answered(&sure_yes),
            scores,
        })
    };
    assert_eq!(state(None, true).state, TagState::Auto);
    assert_eq!(state(None, false).state, TagState::NotApplicable);
    for applies in [true, false] {
        let decided = state(Some(no), applies);
        assert_eq!((decided.state, decided.value), (TagState::Human, Some(no)));
    }
}

#[test]
#[ignore = "track A"]
fn saving_removes_only_what_the_app_wrote() {
    let words = |list: &[&str]| list.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    let set = |list: &[&str]| words(list).into_iter().collect::<BTreeSet<_>>();
    let current = WritableFields {
        xmp_subject: Some(words(&["가족여행", "산"])),
        ..Default::default()
    };
    let input = SaveInput {
        format: PhotoFormat::Png,
        current: &current,
        written_by_app: &set(&["산"]),
        wanted: &set(&["바다"]),
        google_description: false,
    };
    let result = plan(&input).unwrap();
    assert_eq!(result.target.xmp_subject, Some(words(&["가족여행", "바다"])));
    assert_eq!(
        (result.removed, result.owned_after),
        (words(&["산"]), set(&["바다"]))
    );
    assert_eq!(result.target.iptc_keywords, None, "PNG has no IPTC keywords");
}
