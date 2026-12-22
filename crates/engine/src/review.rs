//! The review box (PRD 4.6, S9).

use potoa_core::{
    AppError, AppResult,
    ids::{PhotoId, TagId, ValueId},
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::Engine;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ReviewList {
    Unsure,
    /// Random automatic answers, to check the AI.
    Sample,
    Held,
    /// Best guess is "none" or "unknown". Never counted as work (REV-8).
    NotWorthReviewing,
}

/// One question: "모두 바다가 맞나요?"
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewGroup {
    pub list: ReviewList,
    pub tag: TagId,
    pub value: ValueId,
    pub photos: u32,
    /// Up to four, for the list.
    pub preview: Vec<PhotoId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPage {
    /// Look-alikes stay together. The UI shows all of them without scrolling.
    pub photos: Vec<PhotoId>,
    pub remaining: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSubmission {
    pub list: ReviewList,
    pub tag: TagId,
    pub value: ValueId,
    /// Exactly the photos that were on screen. The rest is not touched.
    pub shown: Vec<PhotoId>,
    pub wrong: Vec<WrongPhoto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WrongPhoto {
    pub photo: PhotoId,
    /// `None` puts it on hold.
    pub value: Option<ValueId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewOutcome {
    pub remaining: u32,
    /// Set when the last page of a tag's sample was submitted.
    pub sample: Option<SampleResult>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SampleResult {
    pub checked: u32,
    pub wrong: u32,
    /// Suggest stricter scores or a better question. Nothing changes by itself.
    pub warn: bool,
}

impl Engine {
    /// Most photos first, all lists.
    pub fn list_review_groups(&self) -> AppResult<Vec<ReviewGroup>> {
        Err(AppError::not_implemented("review.list_review_groups"))
    }

    /// `size` is what fits on the screen, at most 30.
    pub fn get_review_page(
        &self,
        _list: ReviewList,
        _tag: TagId,
        _value: ValueId,
        _size: u32,
    ) -> AppResult<ReviewPage> {
        Err(AppError::not_implemented("review.get_review_page"))
    }

    /// Photos answered elsewhere since the page was shown are left alone.
    pub fn submit_review(&self, _submission: ReviewSubmission) -> AppResult<ReviewOutcome> {
        Err(AppError::not_implemented("review.submit_review"))
    }

    /// Takes back the last submission and returns it, so the page can be shown as it was.
    pub fn undo_review(&self) -> AppResult<ReviewSubmission> {
        Err(AppError::not_implemented("review.undo_review"))
    }
}
