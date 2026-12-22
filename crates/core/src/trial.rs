//! Choosing the fixed trial photos (PRD RUN-1).

use crate::{file_name::Origin, ids::PhotoId};

pub const TRIAL_SIZE: usize = 200;

#[derive(Debug, Clone)]
pub struct TrialCandidate {
    pub photo: PhotoId,
    pub origin: Origin,
    pub folder: String,
    pub year: Option<i16>,
    pub post_id: Option<String>,
    pub account: Option<String>,
}

/// Spreads the sample over origins, folders, years and accounts, with one photo per post
/// while others are left. The same seed and candidates give the same sample.
pub fn sample(_candidates: &[TrialCandidate], _size: usize, _seed: u64) -> Vec<PhotoId> {
    todo!("implemented in core track A")
}
