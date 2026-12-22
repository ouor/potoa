//! Search conditions and how they combine (PRD SRCH-2 to SRCH-5).
//!
//! The rules live here as data plus a reference matcher. The store answers the same
//! query in SQL; a test runs both on random libraries and compares them.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    date::{DateSource, PartialDate, PhotoDate},
    ids::{PersonId, PlaceId, TagId, ValueId},
    tag::Resolved,
};

/// Different kinds must all match. Within a kind any match is enough, except people:
/// all of them must be in the photo.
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
    pub tags: Vec<(TagId, Resolved)>,
    pub people: Vec<(PersonId, PersonState)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchResult {
    No,
    /// Matches, but at least one condition only through an unsure state.
    Unsure,
    Sure,
}

pub fn matches(_query: &SearchQuery, _photo: &PhotoFacts) -> MatchResult {
    todo!("implemented in core track A")
}
