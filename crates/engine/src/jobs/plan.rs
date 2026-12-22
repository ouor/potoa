//! Which questions are asked about which photos, and how long that takes.

use std::collections::VecDeque;

use potoa_core::{
    builtin,
    ids::{JobId, PhotoId, RevisionId, TagId},
    ports::{ModelIdentity, Question},
    search::SearchQuery,
    tag::TagScope,
};
use potoa_store::{
    StoreResult, Transaction,
    analysis::{self as rows, QueuedPhoto, Range, Setup, SetupId},
    jobs,
    tags::TagRow,
};
use serde::{Deserialize, Serialize};

use super::JobKind;

/// What a trial or tag job was started for. Stored with the job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Scope {
    pub questions: Questions,
    /// Only the photos listed with the job.
    pub fixed: bool,
    /// The search that found them.
    #[serde(default)]
    pub search: Option<SearchQuery>,
}

/// Whether a run for all photos of that time ever came to its end.
pub(super) fn was_library_analyzed(db: &Transaction<'_>) -> StoreResult<bool> {
    let scopes = jobs::finished_scopes(db, &JobKind::Tags.name())?;
    let mut scopes = scopes.iter().filter_map(|scope| serde_json::from_str(scope).ok());
    Ok(scopes.any(|scope: Scope| scope.questions == Questions::Library))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum Questions {
    Builtin,
    /// The built-in ones and every tag that was applied to everything.
    Library,
    /// One tag that is asked alone. A newer wording makes the job pointless, so it ends.
    Tag {
        tag: TagId,
        revision: RevisionId,
    },
}

/// Questions of one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct QuestionSet {
    pub setup: Setup,
    pub questions: Vec<Question>,
    /// In the order of `questions`.
    pub revisions: Vec<RevisionId>,
    /// `None` for the built-in ones, which are asked together.
    pub tag: Option<TagId>,
    /// Not asked about screenshots and documents.
    pub ordinary_photos: bool,
}

impl QuestionSet {
    fn new(identity: &ModelIdentity, question_set: &'static str) -> Self {
        let ModelIdentity {
            model,
            runtime,
            prompt_version,
            image_side,
            ..
        } = identity.clone();
        Self {
            setup: Setup {
                purpose: "tags",
                model,
                runtime,
                image_side,
                prompt_version,
                question_set,
            },
            questions: Vec::new(),
            revisions: Vec::new(),
            tag: None,
            ordinary_photos: false,
        }
    }

    /// All nine, or nothing while the library has no built-in tags.
    pub fn builtin(db: &Transaction<'_>, identity: &ModelIdentity) -> StoreResult<Option<Self>> {
        let rows = rows::builtin_revisions(db)?;
        let mut set = Self::new(identity, builtin::QUESTION_SET);
        for tag in builtin::TAGS {
            let Some(row) = rows.iter().find(|row| row.key == tag.key) else {
                return Ok(None);
            };
            set.questions.push(Question::from(tag));
            set.revisions.push(row.revision);
        }
        Ok(Some(set))
    }

    pub fn separate(tag: &TagRow, identity: &ModelIdentity) -> Self {
        let question = Question {
            // The same for all tags, so the name of a tag cannot change its answers.
            key: "tag".to_owned(),
            kind: tag.kind,
            instructions: tag.question.clone(),
            options: tag
                .values
                .iter()
                .filter(|value| !value.criterion.is_empty())
                .map(|value| (value.key.clone(), value.criterion.clone()))
                .collect(),
        };
        Self {
            questions: vec![question],
            revisions: vec![tag.revision],
            tag: Some(tag.id),
            ordinary_photos: tag.scope == TagScope::OrdinaryPhotos,
            ..Self::new(identity, builtin::SINGLE)
        }
    }

    pub fn load(
        db: &Transaction<'_>,
        identity: &ModelIdentity,
        questions: Questions,
    ) -> StoreResult<Vec<Self>> {
        let mut sets = Vec::new();
        if matches!(questions, Questions::Builtin | Questions::Library) {
            sets.extend(Self::builtin(db, identity)?);
        }
        let wanted = |tag: &TagRow| match questions {
            Questions::Builtin => false,
            Questions::Library => tag.whole_library,
            Questions::Tag { revision, .. } => tag.revision == revision,
        };
        let separate = rows::separate_tags(db)?;
        sets.extend(
            separate
                .iter()
                .filter(|tag| wanted(tag))
                .map(|tag| Self::separate(tag, identity)),
        );
        Ok(sets)
    }

    pub fn setup_id(&self, db: &Transaction<'_>) -> StoreResult<Option<SetupId>> {
        rows::find_setup(db, &self.setup)
    }
}

/// A photo and the sets it still lacks, as indexes.
#[derive(Debug, Clone)]
pub(crate) struct Todo {
    pub photo: QueuedPhoto,
    pub sets: VecDeque<usize>,
}

#[derive(Debug)]
pub(crate) struct Plan {
    pub sets: Vec<QuestionSet>,
    pub queue: VecDeque<Todo>,
}

impl Plan {
    pub fn new(db: &Transaction<'_>, sets: Vec<QuestionSet>, range: Range) -> StoreResult<Self> {
        let mut queue: Vec<_> = rows::photos(db, range)?
            .into_iter()
            .map(|photo| Todo {
                photo,
                sets: VecDeque::new(),
            })
            .collect();
        let not_ordinary = rows::not_ordinary(db)?;
        for (index, set) in sets.iter().enumerate() {
            // The answers of a set are stored together, so one question speaks for all.
            let answered = match (set.setup_id(db)?, set.revisions.first()) {
                (Some(setup), Some(revision)) => rows::answered(db, *revision, setup)?,
                _ => Default::default(),
            };
            for todo in &mut queue {
                let photo = todo.photo.photo;
                let applies = !(set.ordinary_photos && not_ordinary.contains(&photo));
                if applies && !answered.contains(&photo) {
                    todo.sets.push_back(index);
                }
            }
        }
        queue.retain(|todo| !todo.sets.is_empty());
        Ok(Self {
            sets,
            queue: queue.into(),
        })
    }

    /// What a full run would do.
    pub fn library(db: &Transaction<'_>, identity: &ModelIdentity) -> StoreResult<Self> {
        let sets = QuestionSet::load(db, identity, Questions::Library)?;
        Self::new(db, sets, Range::Everything)
    }

    /// What the next request asks.
    pub fn next_set(&self) -> Option<&QuestionSet> {
        let set = *self.queue.front()?.sets.front()?;
        self.sets.get(set)
    }

    pub fn photo_ids(&self) -> Vec<PhotoId> {
        self.queue.iter().map(|todo| todo.photo.photo).collect()
    }

    /// The speed of each set as measured before. `None`: not measured yet.
    pub fn speeds(&self, db: &Transaction<'_>) -> StoreResult<Vec<Option<f64>>> {
        self.sets
            .iter()
            .map(|set| match set.setup_id(db)? {
                Some(setup) => rows::speed(db, setup),
                None => Ok(None),
            })
            .collect()
    }

    /// Like [`Self::speeds`], with a guess for tags asked alone before one was timed.
    pub fn expected_speeds(
        &self,
        db: &Transaction<'_>,
        identity: &ModelIdentity,
    ) -> StoreResult<Vec<Option<f64>>> {
        let together = QuestionSet::new(identity, builtin::QUESTION_SET);
        let alone = match together.setup_id(db)? {
            Some(setup) => rows::speed(db, setup)?.map(|ms| ms * identity.alone_per_together),
            None => None,
        };
        let speeds = self.speeds(db)?.into_iter().zip(&self.sets);
        Ok(speeds
            .map(|(speed, set)| speed.or(alone.filter(|_| set.setup.question_set == builtin::SINGLE)))
            .collect())
    }

    /// `None` when something that is still to do was never measured.
    /// `look_ms` is the part of each speed for reading the photo, which happens only once
    /// for all sets.
    pub fn seconds(&self, photo_ms: &[Option<f64>], look_ms: f64) -> Option<u32> {
        let mut ms = 0.0;
        for todo in &self.queue {
            for set in &todo.sets {
                ms += photo_ms[*set]?;
            }
            ms -= look_ms * todo.sets.len().saturating_sub(1) as f64;
        }
        Some((ms / 1000.0).ceil() as u32)
    }
}

pub(crate) fn range(kind: super::JobKind, job: JobId, scope: &Scope) -> Range {
    match kind {
        super::JobKind::Trial => Range::Trial,
        _ if scope.fixed => Range::Job(job),
        _ => Range::Everything,
    }
}
