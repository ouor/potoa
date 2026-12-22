//! The 200 trial photos and starting the full run (PRD RUN-1 to 3, S6).

use potoa_core::{
    AppError, AppResult,
    ids::{JobId, PhotoId, TagId, ValueId},
    tag::TagState,
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::Engine;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TrialOverview {
    pub photos: u32,
    /// The built-in questions have been tried, so the full run may start.
    pub finished: bool,
    /// Most unsure first.
    pub tags: Vec<TrialTag>,
    /// Photos the full run still has to do, and how long that takes on this PC.
    pub remaining: u32,
    pub seconds: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TrialTag {
    pub tag: TagId,
    pub to_review: u32,
    /// Unsure, but left out of the review (REV-8).
    pub not_worth_reviewing: u32,
    /// For the whole library, if applied as it is.
    pub expected_reviews: u32,
    /// More than 20% unsure: suggest a better question.
    pub warn: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TrialResult {
    pub photos: Vec<TrialPhoto>,
    /// Against the previous question, after a second trial.
    pub comparison: Option<TrialComparison>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TrialPhoto {
    pub photo: PhotoId,
    pub state: TagState,
    pub value: Option<ValueId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TrialComparison {
    pub changed: u32,
    pub unsure_before: u32,
    pub unsure_after: u32,
    /// Photos the user answered. 0: nothing to compare with.
    pub answered: u32,
    pub right_before: u32,
    pub right_after: u32,
}

impl Engine {
    pub fn get_trial(&self) -> AppResult<TrialOverview> {
        Err(AppError::not_implemented("trial.get_trial"))
    }

    pub fn get_trial_result(&self, _tag: TagId) -> AppResult<TrialResult> {
        Err(AppError::not_implemented("trial.get_trial_result"))
    }

    /// `None` tries the built-in tags. A tag tries only that one, for edited and own tags.
    pub fn start_trial(&self, _tag: Option<TagId>) -> AppResult<JobId> {
        Err(AppError::not_implemented("trial.start_trial"))
    }

    /// Picks other photos. Answers of the user stay.
    pub fn redraw_trial(&self) -> AppResult<()> {
        Err(AppError::not_implemented("trial.redraw_trial"))
    }

    /// Built-in tags and tags applied to everything, for all photos.
    /// `TrialRequired` before the first trial.
    pub fn start_full_run(&self) -> AppResult<JobId> {
        Err(AppError::not_implemented("trial.start_full_run"))
    }
}
