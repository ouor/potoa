//! Trials and tag jobs: one request to the decision model per step.

use std::{
    path::Path,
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
    JobKind, Position, Progress, Step, Work,
    models::{Reply, SETTINGS},
    plan::{Plan, QuestionSet, Scope, range},
};
use crate::Context;

const JPEG_QUALITY: u8 = 90;
/// So many failures in a row are not the photos' fault.
const FAILURES_TO_STOP: usize = 5;
/// Photos to time before a speed counts, and at most how far the average looks back.
const SPEED_FROM: u32 = 20;
const SPEED_WINDOW: u32 = 200;

pub(crate) struct Tagging {
    context: Arc<Context>,
    job: JobId,
    kind: JobKind,
    scope: Scope,
    plan: Plan,
    /// One for each set of the plan.
    speeds: Vec<Speed>,
    /// The photo at the head of the queue, ready for the model.
    picture: Option<Picture>,
    /// Failed photos since the last answer. Stored once an answer shows that the model is
    /// well, so a broken model does not mark good photos as failed.
    suspects: Vec<Failure>,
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
    pub fn open(context: Arc<Context>, job: JobId, kind: JobKind, scope: &str) -> AppResult<Self> {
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
            picture: None,
            suspects: Vec::new(),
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
            self.suspects.clear();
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
            match read_picture(&self.context, photo) {
                Ok(jpeg) => {
                    self.picture = Some(Picture {
                        photo,
                        jpeg,
                        took: start.elapsed(),
                    });
                }
                Err(error) => self.picture_failed(photo, error)?,
            }
        }
        Ok(self.picture.as_ref())
    }

    fn picture_failed(&mut self, photo: PhotoId, error: AppError) -> AppResult<()> {
        use ErrorCode::*;
        let sets = self.leave_photo();
        match error.code {
            FileCorrupt | FormatUnsupported => self.store_failure(
                &Failure {
                    photo,
                    sets,
                    code: error.code,
                },
                Stage::Decode,
            ),
            // The file may be back at the next run, so the photo stays unanalyzed.
            FileMissing | FileInUse | FileReadOnly | FileCloudOnly | FileChanged | FolderDisconnected => {
                tracing::warn!(photo = photo.0, code = ?error.code, "photo skipped for now");
                Ok(())
            }
            _ => Err(error),
        }
    }

    /// Takes the first photo off the queue and returns what it lacks.
    fn leave_photo(&mut self) -> Vec<usize> {
        self.plan
            .queue
            .pop_front()
            .map_or_else(Vec::new, |todo| todo.sets.into())
    }

    fn answered(&mut self, photo: PhotoId, set: usize, answers: Vec<(RevisionId, Answer)>) -> AppResult<()> {
        for failure in std::mem::take(&mut self.suspects) {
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
        self.suspects.push(Failure { photo, sets, code });
        if self.suspects.len() >= FAILURES_TO_STOP {
            return Err(AppError::new(code, "too many failures in a row"));
        }
        Ok(())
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

    fn finish(&mut self) -> AppResult<()> {
        for failure in std::mem::take(&mut self.suspects) {
            self.store_failure(&failure, Stage::Analyze)?;
        }
        Ok(self.context.store.write(|db| {
            for (set, speed) in self.plan.sets.iter().zip(&self.speeds) {
                let setup = rows::add_setup(db, &set.setup)?;
                if let Some(ms) = speed.any() {
                    rows::set_speed(db, setup, ms)?;
                }
                if self.kind == JobKind::Trial {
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
                .then(|| self.plan.seconds(&speeds))
                .flatten(),
            position: self.plan.queue.front().map(|todo| match todo.photo.year {
                Some(year) => Position::Month {
                    year,
                    month: todo.photo.month,
                },
                None => Position::Undated,
            }),
        }
    }
}

fn read_picture(context: &Context, photo: PhotoId) -> AppResult<Vec<u8>> {
    let source = context.store.read(|db| rows::source(db, photo))?;
    let source = source.ok_or_else(|| AppError::new(ErrorCode::FileMissing, "no readable file"))?;
    let path = Path::new(&source.path);
    // Opening a file that is only in the cloud would download it.
    if context.ports.files.stat(path)?.cloud_only {
        return Err(AppError::new(ErrorCode::FileCloudOnly, "photo"));
    }
    let decoder = &context.ports.decoder;
    let image = decoder.decode(path, source.format, source.orientation, SETTINGS.image_side)?;
    decoder.encode_jpeg(&image, JPEG_QUALITY)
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

/// Milliseconds per photo: the average of this run once it is long enough, before that
/// what an earlier run measured.
struct Speed {
    before: Option<f64>,
    photos: u32,
    average: f64,
}

impl Speed {
    fn new(before: Option<f64>) -> Self {
        Self {
            before,
            photos: 0,
            average: 0.0,
        }
    }

    fn add(&mut self, took: Duration) {
        self.photos += 1;
        let weight = f64::from(self.photos.min(SPEED_WINDOW));
        self.average += (took.as_secs_f64() * 1000.0 - self.average) / weight;
    }

    fn measured(&self) -> Option<f64> {
        if self.photos >= SPEED_FROM {
            Some(self.average)
        } else {
            self.before
        }
    }

    /// For small libraries: better a few photos than nothing.
    fn any(&self) -> Option<f64> {
        self.measured().or((self.photos > 0).then_some(self.average))
    }
}
