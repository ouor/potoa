//! Deciding what to write into a file (PRD 4.7). Writing itself is the engine's job.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::photo::PhotoFormat;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveOptions {
    pub human_only: bool,
    pub google_description: bool,
    pub include_people: bool,
}

/// The fields the app may change, exactly as read. `None`: the field does not exist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritableFields {
    pub xmp_subject: Option<Vec<String>>,
    pub iptc_keywords: Option<Vec<String>>,
    /// One semicolon-separated string in the file.
    pub xp_keywords: Option<String>,
    pub xmp_description: Option<String>,
    pub iptc_caption: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SaveInput<'a> {
    pub format: PhotoFormat,
    pub current: &'a WritableFields,
    /// Keywords the app added to this file earlier. Only these may be removed.
    pub written_by_app: &'a BTreeSet<String>,
    /// Labels to have in the file now, already filtered by state and options.
    pub wanted: &'a BTreeSet<String>,
    pub google_description: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePlan {
    pub target: WritableFields,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Becomes `written_by_app` after a successful write. Words that were there before
    /// the app came are never part of it.
    pub owned_after: BTreeSet<String>,
    /// The IPTC caption would pass 2,000 bytes, so only XMP gets the description.
    pub caption_too_long: bool,
}

/// `None` when the file already says what it should.
pub fn plan(_input: &SaveInput<'_>) -> Option<SavePlan> {
    todo!("implemented in core track A")
}
