//! Tag settings (PRD 4.3, S4). Applying a tag is in `apply`, making one with the help of
//! a model in `draft`.

use potoa_core::{
    AppError, AppResult,
    builtin::PHOTO_KIND,
    criteria::{self, TagDefinition, problem},
    ids::{PhotoId, RevisionId, TagId, ValueId},
    redirect::Redirect,
    search::SearchQuery,
    tag::{Strictness, TagKind, TagScope, ValueRole},
};
use potoa_store::{
    StoreResult, Transaction, jobs,
    settings::{self, Stored},
    tags::{self, TagRow},
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    Change, Engine,
    jobs::{
        JobKind,
        plan::{Questions, Scope},
    },
};

pub use potoa_store::tags::TagCounts;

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
    /// The searches the current question was applied to, newest first. For
    /// [`Applied::Selection`].
    pub applied_to: Vec<SearchQuery>,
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

/// A tag that was not created yet, so that nothing is lost when the user leaves (PRD S5).
/// Stored: a new field needs `#[serde(default)]`, and a test keeps the form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct UnfinishedTag {
    pub request: String,
    /// As far as it was written. Not checked.
    pub definition: Option<TagDefinition>,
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

const UNFINISHED_TAG: &str = "unfinishedTag";

impl Engine {
    pub fn list_tags(&self) -> AppResult<Vec<Tag>> {
        self.read(|db| tags::list(db)?.into_iter().map(|row| describe(db, row)).collect())
    }

    /// Never starts the AI: built-in answers are there already.
    pub fn set_tag_enabled(&self, tag: TagId, enabled: bool) -> AppResult<Change> {
        self.change(|db| {
            if !enabled && is_photo_kind(&tags::get(db, tag)?) {
                return Err(AppError::invalid("tag", problem::FIXED).into());
            }
            tags::set_enabled(db, tag, enabled)
        })
    }

    pub fn preview_strictness(&self, tag: TagId, strictness: Strictness) -> AppResult<StrictnessPreview> {
        self.read(|db| {
            Ok(StrictnessPreview {
                now: tags::counts(db, tag)?,
                then: tags::preview_strictness(db, tag, strictness)?,
            })
        })
    }

    pub fn set_strictness(&self, tag: TagId, strictness: Strictness) -> AppResult<Change> {
        self.change(|db| tags::set_strictness(db, tag, strictness))
    }

    /// Old results stay, marked as outdated. A wording used before gets its old results
    /// back. The kind never changes, and a built-in tag also keeps its name, scope and values.
    /// `undo` takes it back.
    pub fn update_tag(&self, tag: TagId, definition: TagDefinition) -> AppResult<Tag> {
        self.change(|db| {
            let current = tags::get(db, tag)?;
            if definition.kind != current.kind {
                return Err(AppError::invalid("kind", problem::FIXED).into());
            }
            if current.builtin_key.is_some() {
                tags::reword(db, tag, &checked_rewording(definition, &current)?)?;
            } else {
                let taken = tags::taken_words(db, Some(tag))?;
                tags::update(db, tag, &criteria::validate(definition, &taken)?)?;
            }
            describe(db, tags::get(db, tag)?)
        })
    }

    /// Only for built-in tags.
    pub fn reset_tag(&self, tag: TagId) -> AppResult<Change> {
        self.change(|db| tags::reset(db, tag))
    }

    pub fn get_unfinished_tag(&self) -> AppResult<Option<UnfinishedTag>> {
        Ok(match self.read(|db| settings::get(db, UNFINISHED_TAG))? {
            Stored::Value(tag) => tag,
            Stored::Nothing => None,
            Stored::Unreadable => {
                tracing::warn!("the unfinished tag is unreadable");
                None
            }
        })
    }

    /// Replaces the one before. `None` forgets it, and so does [`Self::create_tag`].
    pub fn keep_unfinished_tag(&self, tag: Option<UnfinishedTag>) -> AppResult<()> {
        let store = &self.context.store;
        Ok(store.write(|db| settings::set(db, UNFINISHED_TAG, &tag))?)
    }

    /// As a draft. The trial and `apply_tags` or `confirm_tags` come next.
    pub fn create_tag(&self, definition: TagDefinition) -> AppResult<Tag> {
        self.change_for_good(|db| {
            let definition = criteria::validate(definition, &tags::taken_words(db, None)?)?;
            let tag = tags::create(db, &definition)?;
            settings::set(db, UNFINISHED_TAG, &None::<UnfinishedTag>)?;
            describe(db, tags::get(db, tag)?)
        })
    }

    /// Only tags the user made. Ask first: `counts.confirmed` answers go too.
    pub fn delete_tag(&self, tag: TagId) -> AppResult<()> {
        self.change_for_good(|db| {
            if tags::get(db, tag)?.builtin_key.is_some() {
                return Err(AppError::invalid("tag", problem::FIXED).into());
            }
            tags::delete(db, tag)
        })
    }
}

fn is_photo_kind(tag: &TagRow) -> bool {
    tag.builtin_key.as_deref() == Some(PHOTO_KIND)
}

fn describe(db: &Transaction<'_>, row: TagRow) -> StoreResult<Tag> {
    let applied_to = if row.whole_library {
        Vec::new()
    } else {
        searches(db, row.revision)?
    };
    let applied = match applied_to.is_empty() {
        _ if row.whole_library => Applied::Everything,
        true => Applied::Later,
        false => Applied::Selection,
    };
    Ok(Tag {
        id: row.id,
        always_on: is_photo_kind(&row),
        edited: row.builtin_key.is_some() && !row.builtin_question,
        builtin: row.builtin_key,
        name: row.name,
        kind: row.kind,
        scope: row.scope,
        values: row
            .values
            .into_iter()
            .map(|value| TagValue {
                id: value.id,
                key: value.key,
                label: value.label,
                role: value.role,
                criterion: value.criterion,
                keyword: value.keyword,
            })
            .collect(),
        question: row.question,
        draft: row.draft,
        enabled: row.enabled,
        strictness: row.strictness,
        counts: tags::counts(db, row.id)?,
        applied,
        applied_to,
    })
}

/// The searches a question was applied to, newest first.
fn searches(db: &Transaction<'_>, wanted: RevisionId) -> StoreResult<Vec<SearchQuery>> {
    let mut searches = Vec::new();
    for scope in jobs::scopes(db, &JobKind::Tags.name())? {
        let Ok(scope) = serde_json::from_str::<Scope>(&scope) else {
            tracing::warn!("the scope of an old job is unreadable");
            continue;
        };
        let is_wanted = matches!(scope.questions, Questions::Tag { revision, .. } if revision == wanted);
        if let Some(query) = scope.search.filter(|_| is_wanted)
            && !searches.contains(&query)
        {
            searches.push(query);
        }
    }
    Ok(searches)
}

/// The words of built-in tags have meanings elsewhere, so only the question and the
/// criteria may be new.
fn checked_rewording(mut definition: TagDefinition, current: &TagRow) -> AppResult<TagDefinition> {
    let labels = current.values.iter().map(|value| value.label.as_str());
    let has_same_values = definition.kind == TagKind::YesNo && definition.values.is_empty()
        || definition
            .values
            .iter()
            .map(|value| value.label.as_str())
            .eq(labels);
    if definition.name != current.name || definition.scope != current.scope || !has_same_values {
        return Err(AppError::invalid("values", problem::FIXED));
    }
    definition.question = criteria::checked_text("question", &definition.question)?;
    for (index, value) in definition.values.iter_mut().enumerate() {
        // Some built-in values never had a criterion.
        if !value.criterion.trim().is_empty() {
            value.criterion = criteria::checked_text(format!("values.{index}"), &value.criterion)?;
        }
    }
    Ok(definition)
}
