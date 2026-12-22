//! The 200 trial photos and starting the full run (PRD RUN-1 to 3, S6).

use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{JobId, PhotoId, RevisionId, TagId, ValueId},
    review::worth_reviewing,
    tag::{AiOutcome, PassScore, Probabilities, StateInput, TagScope, TagState, resolve},
    trial::sample,
};
use potoa_store::{
    StoreResult, Transaction,
    analysis::{self, Range, SetupId},
    tags::{self, TagRow},
    trial,
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    Engine,
    jobs::{
        JobKind,
        plan::{Plan, Questions, Scope},
    },
};

const TRIAL_SIZE: usize = 200;
const UNSURE_WARNING_PERCENT: u32 = 20;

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
    /// Unsure and not answered. Like in the review, without those on hold (REV-10).
    pub to_review: u32,
    /// Unsure, but left out of the review (REV-8).
    pub not_worth_reviewing: u32,
    /// `to_review`, and as many of the other photos of the library as were unsure in the
    /// trial, if it is applied as it is.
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
    /// The AI says something else than with the previous question, whatever the user
    /// decided. The photos that `comparison.changed` counts.
    pub changed: bool,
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

/// What the model alone says about the trial photos, with one wording of a tag.
pub(crate) struct Judged {
    pub guesses: BTreeMap<PhotoId, Guess>,
    pub human: BTreeMap<PhotoId, ValueId>,
    /// The user said that the guess is wrong, but not what is right.
    pub held: HashSet<PhotoId>,
}

pub(crate) struct Guess {
    pub value: ValueId,
    pub probability: f64,
    pub sure: bool,
}

impl Judged {
    /// The current wording, or `None` when it was not tried yet.
    pub fn current(db: &Transaction<'_>, tag: &TagRow) -> StoreResult<Option<Self>> {
        let trials = trial::of_tag(db, tag.id)?;
        let current = trials.iter().find(|(revision, _)| *revision == tag.revision);
        current
            .map(|(revision, setup)| Self::load(db, tag, *revision, *setup))
            .transpose()
    }

    /// The wording tried before the current one.
    fn previous(db: &Transaction<'_>, tag: &TagRow) -> StoreResult<Option<Self>> {
        let trials = trial::of_tag(db, tag.id)?;
        let previous = trials.iter().find(|(revision, _)| *revision != tag.revision);
        previous
            .map(|(revision, setup)| Self::load(db, tag, *revision, *setup))
            .transpose()
    }

    fn load(db: &Transaction<'_>, tag: &TagRow, revision: RevisionId, setup: SetupId) -> StoreResult<Self> {
        let skipped = match tag.scope {
            TagScope::Everything => HashSet::new(),
            TagScope::OrdinaryPhotos => analysis::not_ordinary(db)?,
        };
        let pass = PassScore::of(tag.kind, tag.strictness);
        let guesses = trial::answers(db, revision, setup)?
            .into_iter()
            .filter(|(photo, _)| !skipped.contains(photo))
            .filter_map(|(photo, probabilities)| Some((photo, Guess::new(&probabilities, pass)?)))
            .collect();
        Ok(Self {
            guesses,
            human: trial::human_answers(db, tag.id)?,
            held: trial::held(db, tag.id)?,
        })
    }

    /// Photos with another guess than before.
    fn changed_from(&self, before: &Self) -> HashSet<PhotoId> {
        let is_new = |(photo, guess): &(&PhotoId, &Guess)| {
            let old = before.guesses.get(photo);
            old.is_some_and(|old| old.value != guess.value)
        };
        self.guesses
            .iter()
            .filter(is_new)
            .map(|(photo, _)| *photo)
            .collect()
    }

    fn unsure(&self) -> u32 {
        self.guesses.values().filter(|guess| !guess.sure).count() as u32
    }

    fn right(&self) -> u32 {
        let right = |(photo, value): &(&PhotoId, &ValueId)| {
            self.guesses
                .get(photo)
                .is_some_and(|guess| guess.value == **value)
        };
        self.human.iter().filter(right).count() as u32
    }

    fn summary(&self, tag: &TagRow, trial_photos: u32, library: u32) -> TrialTag {
        let useful = |value: ValueId| {
            tag.values
                .iter()
                .any(|known| known.id == value && worth_reviewing(known.role))
        };
        let unsure = || self.guesses.iter().filter(|(_, guess)| !guess.sure);
        let worth = unsure().filter(|(_, guess)| useful(guess.value)).count() as u32;
        let open =
            unsure().filter(|(photo, _)| !self.human.contains_key(photo) && !self.held.contains(photo));
        let (to_review, not_worth): (Vec<_>, Vec<_>) = open.partition(|(_, guess)| useful(guess.value));
        let to_review = to_review.len() as u32;
        let others = library.saturating_sub(trial_photos);
        TrialTag {
            tag: tag.id,
            to_review,
            not_worth_reviewing: not_worth.len() as u32,
            expected_reviews: to_review + share(worth, trial_photos, others),
            warn: worth * 100 > trial_photos * UNSURE_WARNING_PERCENT,
        }
    }
}

impl Guess {
    fn new(probabilities: &Probabilities, pass: PassScore) -> Option<Self> {
        let resolved = resolve(&StateInput {
            human: None,
            applies: true,
            ai: AiOutcome::Answered(probabilities),
            pass,
        });
        let value = resolved.value?;
        Some(Self {
            value,
            probability: *probabilities.0.get(&value)?,
            sure: resolved.state == TagState::Auto,
        })
    }
}

/// `part` of `whole`, for `all` photos.
fn share(part: u32, whole: u32, all: u32) -> u32 {
    (f64::from(part) / f64::from(whole.max(1)) * f64::from(all)).round() as u32
}

/// The full run may start: the built-in questions were tried.
pub(crate) fn is_ready(db: &Transaction<'_>) -> StoreResult<bool> {
    match analysis::builtin_revisions(db)?.first() {
        Some(tag) => trial::is_finished(db, tag.revision),
        None => Ok(false),
    }
}

impl Engine {
    pub fn get_trial(&self) -> AppResult<TrialOverview> {
        let identity = self.context.ports.models.decision_identity();
        let (photos, finished, mut tags, plan) = self.context.store.read(|db| {
            let photos = trial::photos(db)?.len() as u32;
            let library = analysis::photos(db, Range::Everything)?.len() as u32;
            let mut found = Vec::new();
            for tag in tags::list(db)?.iter().filter(|tag| tag.enabled) {
                if let Some(judged) = Judged::current(db, tag)? {
                    found.push(judged.summary(tag, photos, library));
                }
            }
            let plan = Plan::library(db, &identity)?;
            Ok((photos, is_ready(db)?, found, plan))
        })?;
        tags.sort_by_key(|tag| Reverse(tag.expected_reviews));
        let left = self.estimate(&plan)?;
        Ok(TrialOverview {
            photos,
            finished,
            tags,
            remaining: left.photos,
            seconds: left.seconds,
        })
    }

    pub fn get_trial_result(&self, tag: TagId) -> AppResult<TrialResult> {
        Ok(self.context.store.read(|db| {
            let tag = tags::get(db, tag)?;
            let trials = Judged::previous(db, &tag)?.zip(Judged::current(db, &tag)?);
            let changed = trials
                .as_ref()
                .map_or_else(HashSet::new, |(before, after)| after.changed_from(before));
            let photos = trial::states(db, tag.id)?
                .into_iter()
                .map(|(photo, state, value)| TrialPhoto {
                    photo,
                    state,
                    value,
                    changed: changed.contains(&photo),
                })
                .collect();
            Ok(TrialResult {
                photos,
                comparison: trials.map(|(before, after)| TrialComparison::new(&before, &after)),
            })
        })?)
    }

    /// `None` tries the built-in tags. A tag tries only that one, for edited and own tags.
    pub fn start_trial(&self, tag: Option<TagId>) -> AppResult<JobId> {
        if self.context.store.read(trial::photos)?.is_empty() {
            self.draw_trial()?;
        }
        let tag = tag
            .map(|tag| self.context.store.read(|db| tags::get(db, tag)))
            .transpose()?;
        let questions = match tag {
            Some(tag) if !tag.builtin_question => Questions::Tag {
                tag: tag.id,
                revision: tag.revision,
            },
            // Its question is one of the nine that are always asked together.
            _ => Questions::Builtin,
        };
        let scope = Scope {
            questions,
            fixed: false,
            search: None,
        };
        self.start_job(JobKind::Trial, &scope, None)
    }

    /// Picks other photos. Answers of the user stay.
    pub fn redraw_trial(&self) -> AppResult<()> {
        for job in self.jobs.jobs().iter().filter(|job| job.kind == JobKind::Trial) {
            self.jobs.cancel(job.id)?;
        }
        self.draw_trial()
    }

    /// Built-in tags and tags applied to everything, for all photos.
    /// `TrialRequired` before the first trial.
    pub fn start_full_run(&self) -> AppResult<JobId> {
        self.require_trial()?;
        let scope = Scope {
            questions: Questions::Library,
            fixed: false,
            search: None,
        };
        self.start_job(JobKind::Tags, &scope, None)
    }

    /// Analyzes the photos found since the last run: built-in tags and tags applied to
    /// everything. Only these photos, even if more arrive meanwhile. Also looks for faces.
    pub fn start_new_photos(&self) -> AppResult<JobId> {
        self.require_trial()?;
        let identity = self.context.ports.models.decision_identity();
        let plan = self.context.store.read(|db| Plan::library(db, &identity))?;
        let scope = Scope {
            questions: Questions::Library,
            fixed: true,
            search: None,
        };
        let job = self.start_job(JobKind::Tags, &scope, Some(&plan.photo_ids()))?;
        if self.context.lacks_faces()? {
            self.start_faces()?;
        }
        Ok(job)
    }

    fn require_trial(&self) -> AppResult<()> {
        if self.context.store.read(is_ready)? {
            Ok(())
        } else {
            Err(AppError::new(ErrorCode::TrialRequired, "no finished trial"))
        }
    }

    fn draw_trial(&self) -> AppResult<()> {
        let candidates = self.context.store.read(trial::candidates)?;
        if candidates.is_empty() {
            return Err(AppError::new(ErrorCode::NotFound, "no photos to try"));
        }
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |now| now.as_nanos() as u64);
        let photos = sample(&candidates, TRIAL_SIZE, seed);
        Ok(self.context.store.write(|db| trial::set_photos(db, &photos))?)
    }
}

impl TrialComparison {
    fn new(before: &Judged, after: &Judged) -> Self {
        Self {
            changed: after.changed_from(before).len() as u32,
            unsure_before: before.unsure(),
            unsure_after: after.unsure(),
            answered: after.human.len() as u32,
            right_before: before.right(),
            right_after: after.right(),
        }
    }
}
