//! Tag settings (PRD 4.3, S4). Applying a tag is in `apply`, making one with the help of
//! a model in `draft`.

use potoa_core::{
    AppError, AppResult,
    criteria::TagDefinition,
    ids::{PhotoId, TagId, ValueId},
    redirect::Redirect,
    search::SearchQuery,
    tag::{Strictness, TagKind, TagScope, ValueRole},
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::Engine;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Tag {
    pub id: TagId,
    /// Stable key of a built-in tag.
    pub builtin: Option<String>,
    pub name: String,
    pub kind: TagKind,
    pub scope: TagScope,
    pub values: Vec<TagValue>,
    pub question: String,
    /// The built-in wording was changed, so it is asked separately and takes longer.
    pub edited: bool,
    /// Being made: only trial photos have results.
    pub draft: bool,
    pub enabled: bool,
    /// The photo kind decides about other tags and stays on.
    pub always_on: bool,
    pub strictness: Strictness,
    pub counts: TagCounts,
    pub applied: Applied,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagValue {
    pub id: ValueId,
    /// Stable for built-in tags. The UI finds the ready-made review question with it.
    pub key: String,
    pub label: String,
    pub role: ValueRole,
    pub criterion: String,
    pub keyword: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagCounts {
    pub auto: u32,
    pub unsure: u32,
    pub confirmed: u32,
    pub not_applicable: u32,
    pub failed: u32,
    pub not_analyzed: u32,
    /// Part of `unsure`, without those whose best guess is "none" or "unknown" (REV-8).
    pub to_review: u32,
    /// Answered with an earlier question.
    pub outdated: u32,
}

/// Which photos get the current question (PRD TAG-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Applied {
    /// Trial photos only.
    Later,
    /// Once, to the photos of a search. New photos do not get it.
    Selection,
    /// All photos, also new ones.
    Everything,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ApplyTarget {
    Everything,
    /// The photos the query finds now; later matches are not added.
    Search {
        query: SearchQuery,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ApplyEstimate {
    /// Without photos that have an answer already.
    pub photos: u32,
    pub seconds: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StrictnessPreview {
    pub now: TagCounts,
    pub then: TagCounts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum DraftOutcome {
    Draft {
        definition: TagDefinition,
    },
    /// Another feature fits better. The user can insist.
    Redirect {
        to: Redirect,
        /// Photos that feature would show. 0 for a place when no photo has one.
        photos: u32,
        /// A ready search, when the request says enough.
        query: Option<SearchQuery>,
        tag: Option<TagId>,
    },
}

/// A photo near the pass score, to ask the user about (PRD TAG-5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagQuestion {
    pub photo: PhotoId,
    pub guess: ValueId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum GuessAnswer {
    Right,
    Wrong,
    Unknown,
}

impl Engine {
    pub fn list_tags(&self) -> AppResult<Vec<Tag>> {
        Err(AppError::not_implemented("tags.list_tags"))
    }

    /// Never starts the AI: built-in answers are there already.
    pub fn set_tag_enabled(&self, _tag: TagId, _enabled: bool) -> AppResult<()> {
        Err(AppError::not_implemented("tags.set_tag_enabled"))
    }

    pub fn preview_strictness(&self, _tag: TagId, _strictness: Strictness) -> AppResult<StrictnessPreview> {
        Err(AppError::not_implemented("tags.preview_strictness"))
    }

    pub fn set_strictness(&self, _tag: TagId, _strictness: Strictness) -> AppResult<()> {
        Err(AppError::not_implemented("tags.set_strictness"))
    }

    /// Changes the question and criteria. Old results stay, marked as outdated. A wording
    /// used before gets its old results back.
    pub fn update_tag(&self, _tag: TagId, _definition: TagDefinition) -> AppResult<Tag> {
        Err(AppError::not_implemented("tags.update_tag"))
    }

    pub fn reset_tag(&self, _tag: TagId) -> AppResult<Tag> {
        Err(AppError::not_implemented("tags.reset_tag"))
    }

    pub fn create_tag(&self, _definition: TagDefinition) -> AppResult<Tag> {
        Err(AppError::not_implemented("tags.create_tag"))
    }

    /// Only tags the user made. Ask first: `counts.confirmed` answers go too.
    pub fn delete_tag(&self, _tag: TagId) -> AppResult<()> {
        Err(AppError::not_implemented("tags.delete_tag"))
    }
}
