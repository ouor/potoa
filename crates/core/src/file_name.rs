//! What a file name says about where a photo came from (PRD "날짜와 출처 규칙").
//!
//! One rule per origin, narrowest first. A rule matches the whole name or nothing: dates
//! are never searched for inside a name.

use jiff::{civil::DateTime, tz::TimeZone};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::date::PhotoDate;

/// Raise when a rule is added or changed. Files parsed with an older version are parsed
/// again from their stored names, without reading the originals.
pub const RULES_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    X,
    KakaoTalk,
    Camera,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameFacts {
    pub origin: Origin,
    pub date: Option<PhotoDate>,
    /// Not a person: never offered as a name and never written to files.
    pub account: Option<String>,
    /// Groups photos of one post, for trial sampling and review order.
    pub post_id: Option<String>,
}

pub struct NameContext {
    /// Turns the UTC time of a post into the PC's calendar.
    pub time_zone: TimeZone,
    /// Later dates are rejected.
    pub now: DateTime,
}

/// `None` means "not my format"; the next rule is tried.
pub type NameRule = fn(stem: &str, context: &NameContext) -> Option<NameFacts>;

/// Tried in order. Append new origins here and raise [`RULES_VERSION`].
pub const RULES: &[NameRule] = &[];

/// `stem` is the file name without its extension.
pub fn parse(stem: &str, context: &NameContext) -> NameFacts {
    RULES
        .iter()
        .find_map(|rule| rule(stem, context))
        .unwrap_or(NameFacts {
            origin: Origin::Unknown,
            date: None,
            account: None,
            post_id: None,
        })
}
