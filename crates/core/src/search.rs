//! Search conditions and how they combine (PRD SRCH-2 to SRCH-5).
//!
//! The rules live here as data plus a reference matcher. The store answers the same
//! query in SQL; a test runs both on random libraries and compares them.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    date::{DatePrecision, DateSource, PartialDate, PhotoDate},
    ids::{PersonId, PlaceId, TagId, ValueId},
    tag::{Resolved, TagState},
};

/// Different kinds must all match. Within a kind any match is enough, except people:
/// all of them must be in the photo.
///
/// Also stored with jobs and saves. A new field needs `#[serde(default)]`, or old rows can
/// no longer be read; a test keeps their form.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SearchQuery {
    pub people: Vec<PersonId>,
    /// Values of the same tag are alternatives.
    pub values: Vec<TagValueRef>,
    pub dates: Vec<DateCondition>,
    /// Narrows by where the date came from. Empty: any source.
    pub date_sources: Vec<DateSource>,
    pub places: Vec<PlaceId>,
    pub accounts: Vec<String>,
    pub unsure: UnsureMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagValueRef {
    pub tag: TagId,
    pub value: ValueId,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum UnsureMode {
    #[default]
    Hide,
    Include,
    Only,
}

impl UnsureMode {
    pub fn shows(self, result: MatchResult) -> bool {
        match self {
            Self::Hide => result >= MatchResult::Sure,
            Self::Include => result >= MatchResult::Unsure,
            Self::Only => result == MatchResult::Unsure,
        }
    }
}

/// A photo matches a range when its own whole range lies inside. One known only as "2023"
/// is in 2023 but not in 2023-05; there it is counted as less precise instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DateCondition {
    /// Both ends inclusive, at their own precision: 2023 to 2023-05 ends with May.
    Range {
        from: PartialDate,
        to: PartialDate,
    },
    /// Photos known by this year alone.
    MonthUnknown {
        year: i16,
    },
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PersonState {
    Auto,
    Unsure,
    HumanYes,
    HumanNo,
}

/// Everything the matcher needs to know about one photo.
#[derive(Debug, Clone, Default)]
pub struct PhotoFacts {
    pub date: Option<PhotoDate>,
    /// Country, region and city are separate places; a photo lists all that apply.
    pub places: Vec<PlaceId>,
    pub accounts: Vec<String>,
    pub tags: Vec<TagFacts>,
    pub people: Vec<(PersonId, PersonState)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TagFacts {
    pub tag: TagId,
    pub resolved: Resolved,
    /// The role of `resolved.value` is `Unknown` ("모르겠음").
    pub says_unknown: bool,
}

/// From worst to best. A photo is as good as its weakest condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MatchResult {
    No,
    /// At least one condition matches only through an unsure state.
    Unsure,
    Sure,
    /// Every tag and person condition was decided by a person, and there is one.
    Confirmed,
}

/// Does not look at [`SearchQuery::unsure`]: ask [`UnsureMode::shows`] with the result.
pub fn matches(query: &SearchQuery, photo: &PhotoFacts) -> MatchResult {
    let place = query.places.is_empty() || query.places.iter().any(|p| photo.places.contains(p));
    let account = query.accounts.is_empty() || query.accounts.iter().any(|a| photo.accounts.contains(a));
    if !place || !account || match_date(query, photo.date) != DateMatch::Yes {
        return MatchResult::No;
    }
    let people = query.people.iter().map(|person| match_person(*person, photo));
    let tags = query
        .wanted_tags()
        .into_iter()
        .map(|(tag, values)| match_tag(tag, &values, photo));
    people.chain(tags).min().unwrap_or(MatchResult::Sure)
}

impl SearchQuery {
    /// The tags of the query, each with its alternatives, in order of first use.
    pub fn wanted_tags(&self) -> Vec<(TagId, Vec<ValueId>)> {
        let mut tags: Vec<(TagId, Vec<ValueId>)> = Vec::new();
        for wanted in &self.values {
            match tags.iter_mut().find(|(tag, _)| *tag == wanted.tag) {
                Some((_, values)) => values.push(wanted.value),
                None => tags.push((wanted.tag, vec![wanted.value])),
            }
        }
        tags
    }
}

fn match_person(person: PersonId, photo: &PhotoFacts) -> MatchResult {
    match photo.people.iter().find(|(id, _)| *id == person) {
        Some((_, PersonState::HumanYes)) => MatchResult::Confirmed,
        Some((_, PersonState::Auto)) => MatchResult::Sure,
        Some((_, PersonState::Unsure)) => MatchResult::Unsure,
        Some((_, PersonState::HumanNo)) | None => MatchResult::No,
    }
}

fn match_tag(tag: TagId, wanted: &[ValueId], photo: &PhotoFacts) -> MatchResult {
    let Some(facts) = photo.tags.iter().find(|facts| facts.tag == tag) else {
        return MatchResult::No;
    };
    let is_wanted = |value: Option<ValueId>| value.is_some_and(|value| wanted.contains(&value));
    let Resolved {
        state,
        value,
        runner_up,
    } = facts.resolved;
    match state {
        TagState::Human if is_wanted(value) => MatchResult::Confirmed,
        TagState::Auto if is_wanted(value) => MatchResult::Sure,
        // PRD chapter 5, rules 3 and 4: "don't know" is a candidate for every value.
        TagState::Auto if facts.says_unknown => MatchResult::Unsure,
        TagState::Unsure if is_wanted(value) || is_wanted(runner_up) || facts.says_unknown => {
            MatchResult::Unsure
        }
        _ => MatchResult::No,
    }
}

/// How the date conditions, including the source, see one photo. The store uses this too,
/// so there is no second version of these rules in SQL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateMatch {
    Yes,
    /// Inside a wanted range, but from a source the query leaves out.
    OtherSource,
    /// Overlaps a wanted range but is too coarse to lie inside it.
    LessPrecise,
    /// No date is known, but one is asked for.
    Undated,
    No,
}

pub fn match_date(query: &SearchQuery, date: Option<PhotoDate>) -> DateMatch {
    let conditions = &query.dates;
    let Some(date) = date else {
        let wanted = conditions.is_empty() || conditions.contains(&DateCondition::Unknown);
        return if wanted && query.date_sources.is_empty() {
            DateMatch::Yes
        } else {
            DateMatch::Undated
        };
    };
    let (start, end) = (date.value.start(), date.value.end());
    let mut result = if conditions.is_empty() {
        DateMatch::Yes
    } else {
        DateMatch::No
    };
    for condition in conditions {
        match condition {
            DateCondition::Range { from, to } if start >= from.start() && end <= to.end() => {
                result = DateMatch::Yes;
            }
            DateCondition::Range { from, to }
                if start < to.end() && end > from.start() && result == DateMatch::No =>
            {
                result = DateMatch::LessPrecise;
            }
            DateCondition::MonthUnknown { year }
                if date.value.precision() == DatePrecision::Year && start.year() == *year =>
            {
                result = DateMatch::Yes;
            }
            _ => {}
        }
    }
    let source_fits = query.date_sources.is_empty() || query.date_sources.contains(&date.source);
    match result {
        DateMatch::Yes if !source_fits => DateMatch::OtherSource,
        DateMatch::LessPrecise if !source_fits => DateMatch::No,
        other => other,
    }
}
