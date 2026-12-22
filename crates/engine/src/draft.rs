//! Making and improving a tag with the help of a model and the user's answers
//! (PRD TAG-4, 5, 8, S5).

use potoa_core::{AppError, AppResult, criteria::TagDefinition, ids::TagId};

use crate::{
    Engine,
    tags::{DraftOutcome, GuessAnswer, TagQuestion},
};

impl Engine {
    /// Checks the rules of `criteria::redirect` first, unless the user insists, and only
    /// then asks the draft model.
    pub fn draft_tag(&self, _request: String, _insist: bool) -> AppResult<DraftOutcome> {
        Err(AppError::not_implemented("tags.draft_tag"))
    }

    /// About ten, closest to the pass score first. Empty when the AI is sure everywhere.
    pub fn list_tag_questions(&self, _tag: TagId) -> AppResult<Vec<TagQuestion>> {
        Err(AppError::not_implemented("tags.list_tag_questions"))
    }

    pub fn answer_tag_question(
        &self,
        _tag: TagId,
        _question: TagQuestion,
        _answer: GuessAnswer,
    ) -> AppResult<()> {
        Err(AppError::not_implemented("tags.answer_tag_question"))
    }

    /// A proposal only. `update_tag` applies it.
    pub fn suggest_revision(&self, _tag: TagId) -> AppResult<TagDefinition> {
        Err(AppError::not_implemented("tags.suggest_revision"))
    }
}
