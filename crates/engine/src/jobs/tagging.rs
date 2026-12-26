//! Trials and tag jobs: each step asks the decision model about a few photos.

use std::{collections::HashMap, sync::Arc, thread, time::Instant};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{JobId, PhotoId, RevisionId},
    ports::RawAnswer,
    tag::TagKind,
};
use potoa_store::{
    analysis::{self as rows, Answer, Stage},
    trial,
};

use super::{
    JobKind, Progress, Step, Work,
    ahead::{Ahead, Picture, Read},
    models::{Asked, Reply},
    photo::{Skipped, Suspects, position},
    plan::{Plan, QuestionSet, Scope, range},
    speed::Speed,
};
use crate::Context;

/// Photos to have ready or in work for each one that is asked about.
const READY: usize = 3;

pub(crate) struct Tagging {
    context: Arc<Context>,
    job: JobId,
    kind: JobKind,
    scope: Scope,
    plan: Plan,
    /// One for each set of the plan.
    speeds: Vec<Speed>,
    /// The part of them for waiting for the photo.
    look_speed: Speed,
    ahead: Ahead,
    /// Photos near the head of the queue, ready for the model.
    pictures: HashMap<PhotoId, Picture>,
    suspects: Suspects<Failure>,
    skipped: Skipped,
    /// Why the last photo without an answer has none.
    last_problem: Option<ErrorCode>,
    insisted: bool,
}

struct Failure {
    photo: PhotoId,
    sets: Vec<usize>,
    code: ErrorCode,
}

impl Tagging {
    pub fn open(
        context: Arc<Context>,
        job: JobId,
        kind: JobKind,
        scope: &str,
        insisted: bool,
    ) -> AppResult<Self> {
        let scope: Scope = serde_json::from_str(scope)
            .map_err(|_| AppError::new(ErrorCode::Internal, "unreadable job scope"))?;
        let (plan, speeds) = Self::plan(&context, job, kind, &scope)?;
        Ok(Self {
            ahead: Ahead::new(context.clone()),
            context,
            job,
            kind,
            scope,
            plan,
            speeds,
            look_speed: Speed::new(None),
            pictures: HashMap::new(),
            suspects: Suspects::new(),
            skipped: Skipped::new(insisted),
            last_problem: None,
            insisted,
        })
    }

    fn plan(context: &Context, job: JobId, kind: JobKind, scope: &Scope) -> AppResult<(Plan, Vec<Speed>)> {
        let identity = context.ports.models.decision_identity();
        Ok(context.store.read(|db| {
            let sets = QuestionSet::load(db, &identity, scope.questions)?;
            let plan = Plan::new(db, sets, range(kind, job, scope))?;
            let speeds = plan.speeds(db)?.into_iter().map(Speed::new).collect();
            Ok((plan, speeds))
        })?)
    }

    /// A question that was edited or applied meanwhile changes what is left.
    fn follow_changes(&mut self) -> AppResult<()> {
        let identity = self.context.ports.models.decision_identity();
        let sets = self
            .context
            .store
            .read(|db| QuestionSet::load(db, &identity, self.scope.questions))?;
        if sets != self.plan.sets {
            (self.plan, self.speeds) = Self::plan(&self.context, self.job, self.kind, &self.scope)?;
            self.suspects.forget();
        }
        Ok(())
    }

    /// The next photos, each with the first set it lacks. A photo's kind may have become
    /// known since the plan was made.
    fn upcoming(&mut self, count: usize) -> AppResult<Vec<(PhotoId, usize)>> {
        let mut upcoming = Vec::new();
        while upcoming.len() < count
            && let Some(todo) = self.plan.queue.get_mut(upcoming.len())
        {
            let photo = todo.photo.photo;
            let Some(&set) = todo.sets.front() else {
                self.leave(photo);
                continue;
            };
            if self.plan.sets[set].ordinary_photos
                && !self.context.store.read(|db| rows::is_ordinary(db, photo))?
            {
                todo.sets.pop_front();
                continue;
            }
            upcoming.push((photo, set));
        }
        Ok(upcoming)
    }

    /// `false`: the file cannot be read now or never. Either way the photo is dealt with.
    fn has_picture(&mut self, photo: PhotoId) -> AppResult<bool> {
        if self.pictures.contains_key(&photo) {
            return Ok(true);
        }
        match self.ahead.take(photo)? {
            Read::Picture(picture) => {
                self.skipped.in_reach();
                self.look_speed.add(picture.waited);
                self.pictures.insert(photo, picture);
                return Ok(true);
            }
            Read::NotNow(code) => {
                self.last_problem = Some(code);
                self.leave(photo);
                self.skipped.add(photo, code)?;
            }
            Read::Broken(code) => {
                self.last_problem = Some(code);
                self.skipped.in_reach();
                let sets = self.leave(photo);
                self.store_failure(&Failure { photo, sets, code }, Stage::Decode)?;
            }
        }
        Ok(false)
    }

    /// Takes a photo off the queue and returns what it lacks.
    fn leave(&mut self, photo: PhotoId) -> Vec<usize> {
        // It is always near the head.
        let index = self.plan.queue.iter().position(|todo| todo.photo.photo == photo);
        index
            .and_then(|index| self.plan.queue.remove(index))
            .map_or_else(Vec::new, |todo| todo.sets.into())
    }

    fn answered(&mut self, photo: PhotoId, set: usize, answers: Vec<(RevisionId, Answer)>) -> AppResult<()> {
        for failure in self.suspects.acquit_model() {
            self.store_failure(&failure, Stage::Analyze)?;
        }
        let setup = &self.plan.sets[set].setup;
        let speed = self.speeds[set].measured();
        self.context.store.write(|db| {
            let setup = rows::add_setup(db, setup)?;
            if let Some(ms) = speed {
                rows::set_speed(db, setup, ms)?;
            }
            rows::store_answers(db, photo, setup, &answers)
        })?;
        let mut queue = self.plan.queue.iter_mut();
        if let Some(todo) = queue.find(|todo| todo.photo.photo == photo) {
            todo.sets.pop_front();
            if todo.sets.is_empty() {
                self.leave(photo);
            }
        }
        Ok(())
    }

    fn failed(&mut self, photo: PhotoId, code: ErrorCode) -> AppResult<()> {
        let sets = self.leave(photo);
        self.last_problem = Some(code);
        self.suspects.add(Failure { photo, sets, code }, code)
    }

    fn store_failure(&self, failure: &Failure, stage: Stage) -> AppResult<()> {
        Ok(self.context.store.write(|db| {
            for &index in &failure.sets {
                let set = &self.plan.sets[index];
                let setup = rows::add_setup(db, &set.setup)?;
                let answers: Vec<_> = set.revisions.iter().map(|r| (*r, Err(failure.code))).collect();
                rows::store_answers(db, failure.photo, setup, &answers)?;
            }
            rows::report_problem(db, failure.photo, stage, failure.code)
        })?)
    }

    /// Whether the model said something about any trial photo.
    fn has_answers(&self) -> AppResult<bool> {
        Ok(self.context.store.read(|db| {
            for set in &self.plan.sets {
                let setup = rows::find_setup(db, &set.setup)?;
                if let (Some(setup), Some(revision)) = (setup, set.revisions.first())
                    && !trial::answers(db, *revision, setup)?.is_empty()
                {
                    return Ok(true);
                }
            }
            Ok(false)
        })?)
    }

    fn finish(&mut self) -> AppResult<()> {
        let is_trial = self.kind == JobKind::Trial;
        for failure in self.suspects.at_the_end(self.insisted && !is_trial)? {
            self.store_failure(&failure, Stage::Analyze)?;
        }
        if is_trial
            && let Some(code) = self.last_problem
            && !self.has_answers()?
        {
            return Err(AppError::new(code, "a trial without an answer"));
        }
        Ok(self.context.store.write(|db| {
            for (set, speed) in self.plan.sets.iter().zip(&self.speeds) {
                let setup = rows::add_setup(db, &set.setup)?;
                if let Some(ms) = speed.any() {
                    rows::set_speed(db, setup, ms)?;
                }
                if is_trial {
                    trial::finish(db, &set.revisions, setup)?;
                }
            }
            Ok(())
        })?)
    }
}

impl Work for Tagging {
    fn prepare(&mut self) -> AppResult<()> {
        if self.plan.queue.is_empty() {
            return Ok(());
        }
        self.context.models.prepare()
    }

    fn step(&mut self, _wanted: &dyn Fn() -> bool) -> AppResult<Step> {
        self.follow_changes()?;
        let at_once = self.context.models.at_once();
        let upcoming = self.upcoming(read_ahead(at_once))?;
        if upcoming.is_empty() {
            self.finish()?;
            return Ok(Step::Finished);
        }
        let mut photos: Vec<_> = upcoming.iter().map(|(photo, _)| *photo).collect();
        self.pictures.retain(|photo, _| photos.contains(photo));
        photos.retain(|photo| !self.pictures.contains_key(photo));
        self.ahead.read(&photos);

        let mut now = Vec::new();
        for &(photo, set) in upcoming.iter().take(at_once) {
            if self.has_picture(photo)? {
                now.push((photo, set));
            }
        }
        if now.is_empty() {
            return Ok(Step::More);
        }
        let asked: Vec<_> = now
            .iter()
            .map(|(photo, set)| Asked {
                jpeg: &self.pictures[photo].jpeg,
                questions: &self.plan.sets[*set].questions,
            })
            .collect();
        let start = Instant::now();
        let replies = self.context.models.ask(&asked)?;
        let took = start.elapsed() / now.len() as u32;
        let is_smooth = replies.iter().all(|reply| {
            matches!(
                reply,
                Reply::Answers {
                    at_first_try: true,
                    ..
                }
            )
        });
        for ((photo, set), reply) in now.into_iter().zip(replies) {
            match reply {
                Reply::Answers { answers, .. } => {
                    if is_smooth {
                        self.speeds[set].add(took + self.pictures[&photo].waited);
                    }
                    let answers = by_revision(&self.plan.sets[set], answers)?;
                    self.answered(photo, set, answers)?;
                }
                Reply::Failed(code) => self.failed(photo, code)?,
            }
        }
        Ok(Step::More)
    }

    fn progress(&self) -> Progress {
        let speeds: Vec<_> = self.speeds.iter().map(Speed::measured).collect();
        Progress {
            left: Some(self.plan.queue.len() as u32),
            // The first trial says it from its 20th photo on (PRD RUN-13).
            seconds_left: self.plan.seconds(&speeds, self.look_speed.any().unwrap_or(0.0)),
            position: self.plan.queue.front().map(|todo| position(&todo.photo)),
            skipped: self.skipped.count(),
            files_changed: self.skipped.has_changed_files(),
            tag: self.plan.next_set().and_then(|set| set.tag),
        }
    }
}

/// How many photos to have ready or in work, those to ask about now included. Other programs
/// keep half of the CPU.
fn read_ahead(at_once: usize) -> usize {
    let cores = thread::available_parallelism().map_or(1, usize::from);
    (at_once * READY).min(cores / 2).max(at_once)
}

/// As stored: every value key with its probability.
fn by_revision(
    set: &QuestionSet,
    mut answers: std::collections::BTreeMap<String, RawAnswer>,
) -> AppResult<Vec<(RevisionId, Answer)>> {
    set.questions
        .iter()
        .zip(&set.revisions)
        .map(|(question, revision)| {
            let answer = match (question.kind, answers.remove(&question.key)) {
                (TagKind::YesNo, Some(RawAnswer::Yes(yes))) => {
                    [("true".to_owned(), yes), ("false".to_owned(), 1.0 - yes)].into()
                }
                (TagKind::Choice, Some(RawAnswer::Choice(values))) => values,
                _ => {
                    return Err(AppError::new(
                        ErrorCode::ModelFailed,
                        "an answer of the wrong kind",
                    ));
                }
            };
            Ok((*revision, Ok(answer)))
        })
        .collect()
}
