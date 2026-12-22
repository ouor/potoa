//! Which photos a tag is asked about (PRD TAG-6, TAG-11).

use potoa_core::{
    AppError, AppResult,
    ids::{JobId, TagId},
};

use crate::{
    Engine,
    tags::{ApplyEstimate, ApplyTarget},
};

impl Engine {
    pub fn estimate_apply(&self, _tag: TagId, _target: ApplyTarget) -> AppResult<ApplyEstimate> {
        Err(AppError::not_implemented("tags.estimate_apply"))
    }

    /// For tags that are asked separately. Also turns a draft into a real tag.
    pub fn apply_tag(&self, _tag: TagId, _target: ApplyTarget) -> AppResult<JobId> {
        Err(AppError::not_implemented("tags.apply_tag"))
    }

    /// Keeps the tag for the trial photos, to be applied later.
    pub fn confirm_tag(&self, _tag: TagId) -> AppResult<()> {
        Err(AppError::not_implemented("tags.confirm_tag"))
    }
}
