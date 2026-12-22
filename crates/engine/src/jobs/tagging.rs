//! Trials and tag jobs: one request to the decision model per step.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{JobId, PhotoId, RevisionId},
    ports::RawAnswer,
    tag::TagKind,
};
use potoa_store::{
    analysis::{self as rows, Answer, QueuedPhoto, Stage},
    trial,
};

use super::{
    JobKind, Progress, Step, Work,
    models::Reply,
    photo::{Look, Skipped, Suspects, look, position},
    plan::{Plan, QuestionSet, Scope, range},
    speed::Speed,
};
use crate::Context;

const JPEG_QUALITY: u8 = 90;

pub(crate) struct Tagging {
    context: Arc<Context>,
    job: JobId,
    kind: JobKind,
    scope: Scope,
    plan: Plan,
    /// One for each set of the plan.
    speeds: Vec<Speed>,
    /// The part of them for reading the photo.
    look_speed: Speed,
    /// The photo at the head of the queue, ready for the model.
    picture: Option<Picture>,
    suspects: Suspects<Failure>,
    skipped: Skipped,
    /// Why the last photo without an answer has none.
    last_problem: Option<ErrorCode>,
    insisted: bool,
}

struct Picture {
    photo: PhotoId,
    jpeg: Vec<u8>,
    took: Duration,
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
            context,
            job,
            kind,
            scope,
            plan,
            speeds,
            look_speed: Speed::new(None),
            picture: None,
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

    /// The next photo and set. The photo's kind may have become known since the plan was made.
    fn next(&mut self) -> AppResult<Option<(QueuedPhoto, usize)>> {
        while let Some(todo) = self.plan.queue.front_mut() {
            let Some(&set) = todo.sets.front() else {
                self.plan.queue.pop_front();
                continue;
            };
            let photo = todo.photo;
            if self.plan.sets[set].ordinary_photos
                && !self.context.store.read(|db| rows::is_ordinary(db, photo.photo))?
            {
                todo.sets.pop_front();
                continue;
            }
            return Ok(Some((photo, set)));
        }
        Ok(None)
    }

    /// `None`: the file cannot be read now or never. Either way the photo is dealt with.
    fn picture(&mut self, photo: PhotoId) -> AppResult<Option<&Picture>> {
        if self.picture.as_ref().is_none_or(|picture| picture.photo != photo) {
            self.picture = None;
            let start = Instant::now();
            let side = self.context.ports.models.decision_identity().image_side;
            match look(&self.context, photo, side)? {
                Look::Photo(image) => {
                    self.skipped.in_reach();
                    let jpeg = self.context.ports.decoder.encode_jpeg(&image, JPEG_QUALITY)?;
                    let took = start.elapsed();
                    self.look_speed.add(took);
                    self.picture = Some(Picture { photo, jpeg, took });
                }
                Look::NotNow(code) => {
                    self.last_problem = Some(code);
                    self.leave_photo();
                    self.skipped.add(photo, code)?;
                }
                Look::Broken(code) => {
                    self.last_problem = Some(code);
                    self.skipped.in_reach();
                    let sets = self.leave_photo();
                    self.store_failure(&Failure { photo, sets, code }, Stage::Decode)?;
                }
            }
        }
        Ok(self.picture.as_ref())
    }

    /// Takes the first photo off the queue and returns what it lacks.
    fn leave_photo(&mut self) -> Vec<usize> {
        self.plan
            .queue
            .pop_front()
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
        if let Some(todo) = self.plan.queue.front_mut() {
            todo.sets.pop_front();
            if todo.sets.is_empty() {
                self.plan.queue.pop_front();
            }
        }
        Ok(())
    }

    fn failed(&mut self, photo: PhotoId, code: ErrorCode) -> AppResult<()> {
        let sets = self.leave_photo();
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

    fn step(&mut self) -> AppResult<Step> {
        self.follow_changes()?;
        let Some((queued, set)) = self.next()? else {
            self.finish()?;
            return Ok(Step::Finished);
        };
        let photo = queued.photo;
        if self.picture(photo)?.is_none() {
            return Ok(Step::More);
        }
        let Some(picture) = &self.picture else {
            return Ok(Step::More);
        };
        let reply = self
            .context
            .models
            .ask(&picture.jpeg, &self.plan.sets[set].questions)?;
        match reply {
            Reply::Answers { answers, took } => {
                if let Some(took) = took {
                    self.speeds[set].add(took + picture.took);
                }
                let answers = by_revision(&self.plan.sets[set], answers)?;
                self.answered(photo, set, answers)?;
            }
            Reply::Failed(code) => self.failed(photo, code)?,
        }
        Ok(Step::More)
    }

    fn progress(&self) -> Progress {
        let speeds: Vec<_> = self.speeds.iter().map(Speed::measured).collect();
        Progress {
            left: Some(self.plan.queue.len() as u32),
            // The trial is what measures the speed.
            seconds_left: (self.kind != JobKind::Trial)
                .then(|| self.plan.seconds(&speeds, self.look_speed.any().unwrap_or(0.0)))
                .flatten(),
            position: self.plan.queue.front().map(|todo| position(&todo.photo)),
            skipped: self.skipped.count(),
            files_changed: self.skipped.has_changed_files(),
            tag: self.plan.next_set().and_then(|set| set.tag),
        }
    }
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
