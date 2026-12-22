//! Review pages and automatic-answer samples (PRD 4.6).

use crate::{date::PartialDate, ids::PhotoId, tag::ValueRole};

pub const PAGE_SIZE: usize = 30;
pub const SAMPLE_SIZE: usize = 30;
/// This many wrong answers in a sample suggest stricter scores or a better question.
pub const SAMPLE_WARNING: usize = 3;
/// Above this unsure share the trial suggests rewriting the question.
pub const UNSURE_WARNING_PERCENT: u32 = 20;

/// Unsure photos whose best guess says nothing useful stay out of the review box (REV-8).
pub fn worth_reviewing(guess: ValueRole) -> bool {
    !matches!(guess, ValueRole::None | ValueRole::Unknown)
}

#[derive(Debug, Clone)]
pub struct Candidate {
    pub photo: PhotoId,
    pub post_id: Option<String>,
    pub date: Option<PartialDate>,
    pub folder: String,
    pub file_name: String,
}

/// Keeps look-alikes together: same post, then near in time, then folder and name.
pub fn order(_candidates: Vec<Candidate>) -> Vec<PhotoId> {
    todo!("implemented in core track A")
}
