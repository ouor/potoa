//! Review pages and automatic-answer samples (PRD 4.6).

use std::collections::HashMap;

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

/// Keeps look-alikes together: same post, then near in time, then folder and name. Newest
/// first and photos without a date last, like everywhere else.
pub fn order(mut candidates: Vec<Candidate>) -> Vec<PhotoId> {
    candidates.sort_by(|a, b| {
        let newest_first = b.date.map(|d| d.start()).cmp(&a.date.map(|d| d.start()));
        newest_first
            .then_with(|| a.folder.cmp(&b.folder))
            .then_with(|| a.file_name.cmp(&b.file_name))
            .then_with(|| a.photo.cmp(&b.photo))
    });
    let mut posts: HashMap<&str, Vec<PhotoId>> = HashMap::new();
    for candidate in &candidates {
        if let Some(post) = &candidate.post_id {
            posts.entry(post).or_default().push(candidate.photo);
        }
    }
    // A post appears whole where its first photo is.
    candidates
        .iter()
        .flat_map(|candidate| match &candidate.post_id {
            Some(post) => posts.remove(post.as_str()).unwrap_or_default(),
            None => vec![candidate.photo],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn photos_of_one_post_stay_together() {
        let candidate = |photo, post: Option<&str>, date: Option<&str>, name: &str| Candidate {
            photo: PhotoId(photo),
            post_id: post.map(str::to_owned),
            date: date.map(|d| d.parse().unwrap()),
            folder: "a".to_owned(),
            file_name: name.to_owned(),
        };
        let ordered = order(vec![
            candidate(1, None, None, "b"),
            candidate(2, None, None, "a"),
            candidate(3, Some("7"), Some("2023-05-01"), "c"),
            candidate(4, None, Some("2023-04-01"), "d"),
            candidate(5, Some("7"), None, "e"),
            candidate(6, None, Some("2024"), "f"),
        ]);
        assert_eq!(ordered, [6, 3, 5, 4, 2, 1].map(PhotoId));
    }
}
