//! The review box (PRD 4.6, S9).

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{PhotoId, TagId, ValueId},
};
use potoa_store::{
    review,
    undo::{self, Before, ChangeKind},
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::Engine;

pub use potoa_store::review::{ReviewGroup, ReviewList, ReviewSubmission, WrongPhoto};

/// More are too many to look at closely (PRD REV-2).
const MAX_PAGE: usize = 30;
/// This many wrong photos in a sample of thirty mean that the AI is not good enough.
const WARN_FROM: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPage {
    /// Look-alikes stay together. The UI shows all of them without scrolling.
    pub photos: Vec<PhotoId>,
    pub remaining: u32,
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
        // Not a change the UI has to hear about: samples belong to this list alone.
        self.context.store.write(review::draw_samples)?;
        self.read(review::groups)
    }

    /// `size` is what fits on the screen, at most 30. The `Held` list comes as a whole.
    pub fn get_review_page(
        &self,
        list: ReviewList,
        tag: TagId,
        value: ValueId,
        size: u32,
    ) -> AppResult<ReviewPage> {
        let mut photos = self.read(|db| review::page(db, list, tag, value))?;
        let remaining = photos.len() as u32;
        if list != ReviewList::Held {
            photos.truncate((size as usize).clamp(1, MAX_PAGE));
        }
        Ok(ReviewPage { photos, remaining })
    }

    /// Photos answered elsewhere since the page was shown are left alone.
    pub fn submit_review(&self, submission: ReviewSubmission) -> AppResult<ReviewOutcome> {
        let ReviewSubmission { list, tag, value, .. } = submission;
        self.change(|db| {
            review::submit(db, &submission)?;
            let sample = match list {
                ReviewList::Sample => review::sample_result(db, tag)?,
                _ => None,
            };
            Ok(ReviewOutcome {
                remaining: review::page(db, list, tag, value)?.len() as u32,
                sample: sample.map(|(checked, wrong)| SampleResult {
                    checked,
                    wrong,
                    warn: wrong >= WARN_FROM,
                }),
            })
        })
    }

    /// Takes back the last submission and returns it, so the page can be shown as it was.
    /// `Stale` when the last change was something else.
    pub fn undo_review(&self) -> AppResult<ReviewSubmission> {
        self.change(|db| {
            let is_review = undo::last(db)?.is_some_and(|change| change.kind == ChangeKind::Review);
            let undone = if is_review { undo::undo(db)? } else { None };
            let items = undone.map(|(_, items)| items).unwrap_or_default();
            let submission = items.into_iter().find_map(|item| match item {
                Before::ReviewPage(submission) => Some(submission),
                _ => None,
            });
            Ok(submission.ok_or_else(|| AppError::new(ErrorCode::Stale, "the last change is no review"))?)
        })
    }
}
