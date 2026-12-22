//! Acceptance examples from the PRD. Remove `#[ignore]` with the implementation.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::collections::{BTreeMap, BTreeSet};

use jiff::{civil::date, tz::TimeZone};
use potoa_core::{
    date::{DateSource, PartialDate, PhotoDate, choose_automatic},
    file_name::{NameContext, NameFacts, Origin, parse},
    ids::{PersonId, TagId, ValueId},
    photo::PhotoFormat,
    save::{SaveInput, WritableFields, plan},
    search::{
        DateCondition, DateMatch, MatchResult, PersonState, PhotoFacts, SearchQuery, TagFacts, TagValueRef,
        match_date, matches,
    },
    tag::{
        AiOutcome, PassScore, Probabilities, Resolved, StateInput, Strictness, TagKind, TagState, resolve,
    },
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
fn x_post_ids_give_the_post_date_and_account() {
    let facts = name("sample_-2120230501345678901-01");
    assert_eq!(facts.origin, Origin::X);
    assert_eq!(day(&facts).as_deref(), Some("2026-11-11"));
    assert_eq!(facts.date.unwrap().source, DateSource::Post);
    assert_eq!(facts.account.as_deref(), Some("sample_"));
}

#[test]
fn known_names_are_read_whole_and_others_are_not_guessed() {
    for stem in [
        "KakaoTalk_20230501_123045678",
        "IMG_20230501_123045",
        "PXL_20230501_123045(1)",
    ] {
        assert_eq!(day(&name(stem)).as_deref(), Some("2023-05-01"), "{stem}");
    }
    for stem in [
        "IMG_1234",
        "DSC01234",
        "photo20230501999",
        "KakaoTalk_20230231_1",
        "IMG_20230501_123045_extra",
        "IMG_20230501_996045",
        "20270101_000000",
        "18991231_000000",
    ] {
        assert_eq!(day(&name(stem)), None, "{stem}");
    }
}

#[test]
fn a_post_from_the_future_keeps_its_account_and_gets_no_other_date() {
    let facts = name("sample_-9120230501345678901-01");
    assert_eq!((facts.origin, facts.date), (Origin::X, None));
    assert_eq!(facts.account.as_deref(), Some("sample_"));
}

#[test]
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
fn a_human_answer_always_wins() {
    let (yes, no) = (ValueId(1), ValueId(2));
    let sure_yes = Probabilities(BTreeMap::from([(yes, 0.99), (no, 0.01)]));
    let pass = PassScore::of(TagKind::YesNo, Strictness::Normal);
    let state = |human, applies| {
        resolve(&StateInput {
            human,
            applies,
            ai: AiOutcome::Answered(&sure_yes),
            pass,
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
        hashtags_by_app: &set(&[]),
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

fn auto(tag: u32, value: u32) -> TagFacts {
    TagFacts {
        tag: TagId(tag),
        resolved: Resolved {
            state: TagState::Auto,
            value: Some(ValueId(value)),
            runner_up: None,
        },
        says_unknown: false,
    }
}

/// "첫째+둘째+바다+산+2023"
#[test]
fn people_must_all_match_and_values_of_a_tag_are_alternatives() {
    let [first, second] = [PersonId(1), PersonId(2)];
    let [sea, mountain, home] = [1, 2, 3];
    let year: PartialDate = "2023".parse().unwrap();
    let wanted = |value| TagValueRef {
        tag: TagId(1),
        value: ValueId(value),
    };
    let query = SearchQuery {
        people: vec![first, second],
        values: vec![wanted(sea), wanted(mountain)],
        dates: vec![DateCondition::Range { from: year, to: year }],
        ..Default::default()
    };
    let photo = PhotoFacts {
        date: Some(dated("2023-07-01", DateSource::Post)),
        tags: vec![auto(1, mountain)],
        people: vec![(first, PersonState::Auto), (second, PersonState::HumanYes)],
        ..Default::default()
    };
    assert_eq!(matches(&query, &photo), MatchResult::Sure);
    let alone = PhotoFacts {
        people: vec![(first, PersonState::Auto)],
        ..photo.clone()
    };
    let at_home = PhotoFacts {
        tags: vec![auto(1, home)],
        ..photo.clone()
    };
    let undated = PhotoFacts { date: None, ..photo };
    for other in [alone, at_home, undated] {
        assert_eq!(matches(&query, &other), MatchResult::No);
    }
}

#[test]
fn a_photo_known_by_its_year_is_in_the_year_but_not_in_a_month() {
    let range = |from: &str, to: &str| SearchQuery {
        dates: vec![DateCondition::Range {
            from: from.parse().unwrap(),
            to: to.parse().unwrap(),
        }],
        ..Default::default()
    };
    let photo = Some(dated("2023", DateSource::Human));
    assert_eq!(match_date(&range("2023", "2023"), photo), DateMatch::Yes);
    assert_eq!(
        match_date(&range("2023-05", "2023-05"), photo),
        DateMatch::LessPrecise
    );
    assert_eq!(match_date(&range("2024", "2024"), photo), DateMatch::No);
    assert_eq!(match_date(&range("2023", "2023"), None), DateMatch::Undated);
}
