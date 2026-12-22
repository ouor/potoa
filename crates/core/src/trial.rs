//! Choosing the fixed trial photos (PRD RUN-1).

use std::collections::HashMap;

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
pub fn sample(candidates: &[TrialCandidate], size: usize, seed: u64) -> Vec<PhotoId> {
    let mut left: Vec<(u64, &TrialCandidate)> = candidates
        .iter()
        .map(|candidate| (shuffle(seed, candidate.photo), candidate))
        .collect();
    let mut chosen = Chosen::default();
    let mut photos = Vec::new();
    while photos.len() < size {
        // The least represented photo is next; the shuffle decides between equals.
        let next = left
            .iter()
            .enumerate()
            .min_by_key(|(_, (random, candidate))| (chosen.crowding(candidate), *random, candidate.photo));
        let Some((index, _)) = next else { break };
        let (_, candidate) = left.swap_remove(index);
        chosen.add(candidate);
        photos.push(candidate.photo);
    }
    photos
}

/// How often each property is in the sample already.
#[derive(Default)]
struct Chosen<'a> {
    posts: HashMap<&'a str, usize>,
    origins: HashMap<Origin, usize>,
    accounts: HashMap<&'a str, usize>,
    folders: HashMap<&'a str, usize>,
    years: HashMap<Option<i16>, usize>,
}

impl<'a> Chosen<'a> {
    /// Compared in this order: a second photo of a post is the last resort, then origins
    /// are balanced, then everything else together.
    fn crowding(&self, candidate: &TrialCandidate) -> (usize, usize, usize) {
        let of = |counts: &HashMap<&str, usize>, key: Option<&String>| {
            key.and_then(|key| counts.get(key.as_str())).copied().unwrap_or(0)
        };
        (
            of(&self.posts, candidate.post_id.as_ref()),
            self.origins.get(&candidate.origin).copied().unwrap_or(0),
            of(&self.accounts, candidate.account.as_ref())
                + of(&self.folders, Some(&candidate.folder))
                + self.years.get(&candidate.year).copied().unwrap_or(0),
        )
    }

    fn add(&mut self, candidate: &'a TrialCandidate) {
        if let Some(post) = &candidate.post_id {
            *self.posts.entry(post).or_default() += 1;
        }
        if let Some(account) = &candidate.account {
            *self.accounts.entry(account).or_default() += 1;
        }
        *self.origins.entry(candidate.origin).or_default() += 1;
        *self.folders.entry(&candidate.folder).or_default() += 1;
        *self.years.entry(candidate.year).or_default() += 1;
    }
}

/// SplitMix64 of the seed and the id: random, but the same on every run.
fn shuffle(seed: u64, photo: PhotoId) -> u64 {
    let mut z = seed.wrapping_add(u64::from(photo.0).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// 3,000 photos of X in posts of three, few others, nearly all without a year.
    fn library() -> Vec<TrialCandidate> {
        (0..3_300_u32)
            .map(|id| {
                let x = id < 3_000;
                TrialCandidate {
                    photo: PhotoId(id),
                    origin: match id {
                        0..3_000 => Origin::X,
                        3_000..3_100 => Origin::Camera,
                        _ => Origin::Unknown,
                    },
                    folder: format!("folder {}", id % 7),
                    year: (id % 10 == 0).then_some(2015 + (id % 8) as i16),
                    post_id: x.then(|| (id / 3).to_string()),
                    // One account has nine photos of ten.
                    account: x.then(|| {
                        if id % 10 == 0 {
                            format!("a{}", id % 50)
                        } else {
                            "big".into()
                        }
                    }),
                }
            })
            .collect()
    }

    #[test]
    fn samples_are_spread_and_repeatable() {
        let library = library();
        let photos = sample(&library, TRIAL_SIZE, 1);
        assert_eq!(photos.iter().collect::<HashSet<_>>().len(), TRIAL_SIZE);
        assert_eq!(photos, sample(&library, TRIAL_SIZE, 1));
        assert_ne!(photos, sample(&library, TRIAL_SIZE, 2));

        let chosen: Vec<_> = photos.iter().map(|id| &library[id.0 as usize]).collect();
        let count = |test: &dyn Fn(&TrialCandidate) -> bool| chosen.iter().filter(|c| test(c)).count();
        assert_eq!(count(&|c| c.origin == Origin::X), 67);
        assert!(count(&|c| c.account.as_deref() == Some("big")) < 34);
        assert!(count(&|c| c.year.is_some()) > 50);
        let posts: Vec<_> = chosen.iter().filter_map(|c| c.post_id.as_ref()).collect();
        assert_eq!(posts.iter().collect::<HashSet<_>>().len(), posts.len());
    }

    #[test]
    fn a_small_library_is_used_whole() {
        let few = &library()[..9];
        assert_eq!(sample(few, TRIAL_SIZE, 1).len(), 9);
        assert!(sample(&[], TRIAL_SIZE, 1).is_empty());
    }
}
