//! Definitions people write: names, values and questions (PRD TAG-2, 7, 8, 9, PPL-2).

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    AppResult,
    tag::{TagKind, TagScope},
};

pub const MAX_NAME_CHARS: usize = 20;
/// IPTC keywords hold 64 bytes.
pub const MAX_NAME_BYTES: usize = 64;
pub const FORBIDDEN_IN_NAMES: [char; 2] = [',', ';'];

/// An editable tag definition, drafted by a model or typed by a person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagDefinition {
    pub name: String,
    pub kind: TagKind,
    pub scope: TagScope,
    pub question: String,
    /// A yes/no tag has none, or two criteria: what counts as yes and as no.
    pub values: Vec<ValueDefinition>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ValueDefinition {
    pub label: String,
    pub criterion: String,
}

/// Where a request belongs instead of becoming a tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Redirect {
    PlaceSearch,
    People,
    DateSearch,
    ExistingTag,
}

/// Checks names against each other and `taken`, and adds "해당 없음" when it is missing.
pub fn validate(_definition: TagDefinition, _taken: &[String]) -> AppResult<TagDefinition> {
    todo!("implemented in core track A")
}

/// What the library knows, for [`redirect`].
pub struct RedirectContext<'a> {
    pub people: &'a [String],
    /// Answers from the offline place data.
    pub is_place: &'a dyn Fn(&str) -> bool,
    /// Built-in tags that exist, by key. Their synonyms ("강아지") are listed next to the rules.
    pub builtin_tags: &'a [&'a str],
}

/// Recognizes requests for a date, place, person or built-in tag by rules alone: date
/// words, place names, people and family words, tag synonyms. The draft model could not
/// tell these apart (SPIKE.md), so it is asked only when this returns `None`.
pub fn redirect(_request: &str, _context: &RedirectContext<'_>) -> Option<Redirect> {
    todo!("implemented in core track A")
}
