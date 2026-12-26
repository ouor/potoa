//! What runs in the background (PRD RUN-5 to 10, S11). Scheduling: ARCHITECTURE.md 5.

mod ahead;
mod faces;
mod models;
mod photo;
pub(crate) mod plan;
mod scheduler;
mod speed;
mod tagging;

use std::{
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Instant,
};

use potoa_core::{
    AppError, AppResult, DiskShortage, ErrorCode,
    ids::{JobId, PhotoId, TagId},
    ports::ModelIdentity,
};
use potoa_store::jobs as rows;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use specta::Type;

use self::{faces::FindFaces, tagging::Tagging};
use crate::{
    Context, Engine,
    copy::work::CopyWork,
    import::{Import, ImportScope},
    save::work::FileWork,
    trial::is_ready,
};

pub(crate) use models::Models;
pub(crate) use scheduler::Scheduler;

/// A background job as the scheduler sees it: something that does the next bit.
///
/// [`open`] makes it from the stored scope whenever the job starts, resumes or gets its
/// turn back, and the scheduler drops it when the job pauses or gives way. So it finds
/// out from the database what is left, and stores the result of a step before returning.
/// Pausing, priorities, events and keeping the PC awake are the scheduler's business.
pub(crate) trait Work: Send {
    /// Slow preparations that do not count as work, such as loading a model. Called once,
    /// before the first step.
    fn prepare(&mut self) -> AppResult<()> {
        Ok(())
    }

    /// Does at most 20 photos or one model request. Problems of a single photo are stored
    /// with the photo. An error pauses the whole job and is shown as its problem.
    ///
    /// A step that can take many seconds asks `wanted` meanwhile. When the job has to pause,
    /// give way or end, it returns [`Step::More`] without a result.
    fn step(&mut self, wanted: &dyn Fn() -> bool) -> AppResult<Step>;

    fn progress(&self) -> Progress;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    More,
    Finished,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Progress {
    /// Photos or files still to do. `None` while counting. The scheduler remembers how
    /// many there were at the start.
    pub left: Option<u32>,
    pub seconds_left: Option<u32>,
    pub position: Option<Position>,
    /// Photos that could not be read now. The next run tries them again.
    pub skipped: u32,
    /// Some of their files are other ones than those that were imported.
    pub files_changed: bool,
    /// The tag whose question comes next, if that is asked alone.
    pub tag: Option<TagId>,
}

/// In seconds, for work on files one after the other.
pub(crate) fn time_left(started: Instant, done: u32, left: u32) -> Option<u32> {
    // The first files say little about the speed.
    (done >= 10).then(|| {
        let each = started.elapsed().as_secs_f64() / f64::from(done);
        (each * f64::from(left)).ceil() as u32
    })
}

/// Only reads the database: also used to show the progress of a job that is not running.
/// `scope` is what the job was started with, as JSON. `insisted`: the user went on after
/// the job had paused by itself.
pub(crate) fn open(
    context: &Arc<Context>,
    job: JobId,
    kind: JobKind,
    scope: &str,
    insisted: bool,
) -> AppResult<Box<dyn Work>> {
    match kind {
        JobKind::Import => Ok(Box::new(Import::new(context.clone(), read_scope(scope)?))),
        JobKind::Trial | JobKind::Tags => Ok(Box::new(Tagging::open(
            context.clone(),
            job,
            kind,
            scope,
            insisted,
        )?)),
        JobKind::Faces => Ok(Box::new(FindFaces::open(context.clone(), job, insisted)?)),
        JobKind::Save | JobKind::Restore => Ok(Box::new(FileWork::open(context, kind, read_scope(scope)?)?)),
        JobKind::Copy => Ok(Box::new(CopyWork::open(context, read_scope(scope)?)?)),
    }
}

/// An import that nobody asked for. It stays unseen until it finds something to read.
pub(crate) fn is_quiet(kind: JobKind, scope: &str) -> bool {
    kind == JobKind::Import && read_scope::<ImportScope>(scope).is_ok_and(|scope| scope.quiet)
}

fn read_scope<T: DeserializeOwned>(scope: &str) -> AppResult<T> {
    serde_json::from_str(scope).map_err(|_| AppError::new(ErrorCode::Internal, "stored job scope"))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    Import,
    Trial,
    Tags,
    Faces,
    Save,
    Restore,
    /// Photos into a folder outside of the library.
    Copy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum JobStatus {
    Queued,
    /// The model is starting. This time does not count for estimates.
    Preparing,
    Running,
    /// Finishing the request in flight.
    Pausing,
    Paused,
    /// Waits for a more urgent job and continues by itself.
    Yielding,
    /// The app ended during the job. Runs again only when the user says so.
    Interrupted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Job {
    pub id: JobId,
    pub kind: JobKind,
    pub status: JobStatus,
    pub done: u32,
    /// `None` while still counting.
    pub total: Option<u32>,
    /// From the speed measured on this PC. `None` before a trial has finished.
    pub seconds_left: Option<u32>,
    /// Why the app paused by itself.
    pub problem: Option<ErrorCode>,
    /// For `DiskFull`. Not known any more after the app was started again.
    pub shortage: Option<DiskShortage>,
    /// For `QuestionTooLong`: the tag to change. `None` when that is not known.
    pub problem_tag: Option<TagId>,
    pub position: Option<Position>,
    /// Photos passed over so far because their files could not be read: missing, in use,
    /// only in the cloud, or on a drive that is gone.
    pub skipped: u32,
}

/// What a finished job had to pass over. The next run tries these photos again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SkippedPhotos {
    pub kind: JobKind,
    pub photos: u32,
}

/// "지금은 2024년 9월 사진을 보고 있어요"
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Position {
    Month {
        year: i16,
        month: Option<u8>,
    },
    Undated,
    /// All photos are looked at: the same faces are put together, in one go.
    Grouping,
}

/// The status bar in one value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JobsOverview {
    /// Most important first: save, copy, trial, tags, faces, import. The bar shows the first.
    pub jobs: Vec<Job>,
    /// What to say when nothing runs.
    pub idle: IdleState,
    /// Photos to analyze, for `PhotosLeft`. Otherwise 0.
    pub left: u32,
    /// The analysis of all photos has nothing left to do. `None` while an import, a trial or
    /// an analysis is open: they change that all the time.
    pub is_analyzed: Option<bool>,
    pub photos: u32,
    /// Part of `photos`: the analysis of an enabled tag failed. Neither photos that were
    /// passed over nor files that never became a photo.
    pub failed: u32,
    /// From the last finished job of each kind since the app started, until the next one
    /// starts. Kinds that passed over nothing are left out.
    pub skipped: Vec<SkippedPhotos>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum IdleState {
    NoFolder,
    Imported,
    /// The library was never analyzed as a whole.
    TrialDone,
    /// It was, and there is more to do since: new photos, or some that were passed over.
    PhotosLeft,
    AllDone,
}

impl JobKind {
    /// As in the database and in the contract. Never change one: `potoa-store` looks for
    /// some of them.
    pub(crate) fn name(self) -> String {
        match serde_json::to_value(self) {
            Ok(serde_json::Value::String(name)) => name,
            _ => unreachable!("a kind is written as its name"),
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        serde_json::from_value(name.into()).ok()
    }
}

/// How many photos the analysis of the library has left, as last counted. Counting goes
/// through all photos and answers, and a running job shows itself several times a second.
#[derive(Default)]
pub(crate) struct Unanalyzed(Mutex<(u64, Option<LastCount>)>);

#[derive(Clone)]
struct LastCount {
    left: u32,
    /// What it was counted for. Changes of these are not told to [`Unanalyzed::forget`].
    photos: u32,
    identity: ModelIdentity,
}

impl Unanalyzed {
    /// After every change of the user and every job.
    pub fn forget(&self) {
        let mut state = self.lock();
        *state = (state.0 + 1, None);
    }

    fn last(&self) -> (u64, Option<LastCount>) {
        self.lock().clone()
    }

    fn keep(&self, version: u64, count: LastCount) {
        let mut state = self.lock();
        if state.0 == version {
            state.1 = Some(count);
        }
    }

    fn lock(&self) -> MutexGuard<'_, (u64, Option<LastCount>)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl JobsOverview {
    /// Whether closing the window would stop something.
    pub fn is_working(&self) -> bool {
        use JobStatus::*;
        self.jobs
            .iter()
            .any(|job| matches!(job.status, Queued | Preparing | Running | Pausing | Yielding))
    }
}

/// How to go on after the app paused by itself (PRD EX-14, 15).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ResumeMode {
    Normal,
    WithoutGpu,
}

impl Context {
    /// Whether there is something to do for a face job and the user wants it.
    pub(crate) fn lacks_faces(&self) -> AppResult<bool> {
        Ok(self.ports.faces.is_some()
            && self.may_look_for_faces()?
            && !self.store.read(potoa_store::faces::not_scanned)?.is_empty())
    }

    /// Once the first photos are done, new ones wait until the user asks (PRD IMP-8).
    fn looks_for_faces_after_import(&self) -> AppResult<bool> {
        Ok(!self.store.read(is_ready)? && self.lacks_faces()?)
    }

    pub(crate) fn describe_jobs(
        &self,
        (jobs, skipped): (Vec<Job>, Vec<SkippedPhotos>),
    ) -> AppResult<JobsOverview> {
        let identity = self.ports.models.decision_identity();
        // Before reading, so that a change meanwhile makes the new count an old one.
        let (version, last) = self.unanalyzed.last();
        Ok(self.store.read(|db| {
            let state = rows::library_state(db)?;
            let is_ready = is_ready(db)?;
            let left = if !is_ready {
                None
            } else if jobs.iter().any(|job| job.kind.changes_what_is_left()) {
                self.unanalyzed.forget();
                None
            } else {
                let last = last.filter(|last| {
                    !jobs.is_empty() && last.photos == state.photos && last.identity == identity
                });
                Some(match last {
                    Some(last) => last.left,
                    None => {
                        let left = plan::Plan::library(db, &identity)?.queue.len() as u32;
                        self.unanalyzed.keep(
                            version,
                            LastCount {
                                left,
                                photos: state.photos,
                                identity: identity.clone(),
                            },
                        );
                        left
                    }
                })
            };
            let idle = if !state.has_folder {
                IdleState::NoFolder
            } else if !is_ready {
                IdleState::Imported
            } else if !jobs.is_empty() {
                IdleState::TrialDone
            } else if left == Some(0) {
                IdleState::AllDone
            } else if plan::was_library_analyzed(db)? {
                IdleState::PhotosLeft
            } else {
                IdleState::TrialDone
            };
            Ok(JobsOverview {
                jobs,
                idle,
                left: left.filter(|_| idle == IdleState::PhotosLeft).unwrap_or(0),
                is_analyzed: if is_ready {
                    left.map(|left| left == 0)
                } else {
                    Some(false)
                },
                photos: state.photos,
                failed: potoa_store::analysis::count_failed(db)?,
                skipped,
            })
        })?)
    }
}

pub(crate) struct NewJob {
    scope: String,
    /// Only these, whatever comes in later.
    photos: Option<Vec<PhotoId>>,
}

impl NewJob {
    pub fn new(scope: &impl Serialize, photos: Option<Vec<PhotoId>>) -> AppResult<Self> {
        let scope =
            serde_json::to_string(scope).map_err(|_| AppError::new(ErrorCode::Internal, "job scope"))?;
        Ok(Self { scope, photos })
    }
}

impl Engine {
    /// Queues a job. While the same kind with the same scope is open, that job goes on
    /// instead. `photos` fixes the set of photos in `job_photo`. Writes to the database, so
    /// never call it inside a transaction.
    pub(crate) fn start_job(
        &self,
        kind: JobKind,
        scope: &impl Serialize,
        photos: Option<&[PhotoId]>,
    ) -> AppResult<JobId> {
        let job = NewJob::new(scope, photos.map(<[_]>::to_vec))?;
        let ids = self.jobs.start_with(kind, vec![job], |_| Ok(()))?;
        Ok(ids[0])
    }

    pub fn get_jobs(&self) -> AppResult<JobsOverview> {
        self.context.describe_jobs(self.jobs.overview())
    }

    /// Returns at once. The request in flight still finishes and is kept.
    pub fn pause_job(&self, job: JobId) -> AppResult<()> {
        self.jobs.pause(job)
    }

    pub fn resume_job(&self, job: JobId, mode: ResumeMode) -> AppResult<()> {
        self.jobs.resume(job, mode)
    }

    pub fn cancel_job(&self, job: JobId) -> AppResult<()> {
        self.jobs.cancel(job)
    }

    /// Finds and groups faces in all photos that lack it. Before the first trial this
    /// starts by itself after an import, and later together with [`Engine::start_new_photos`].
    /// Only after [`Engine::set_faces_enabled`].
    pub fn start_faces(&self) -> AppResult<JobId> {
        if !self.context.may_look_for_faces()? {
            return Err(AppError::invalid("facesEnabled", "no yes"));
        }
        self.start_job(JobKind::Faces, &(), None)
    }

    /// Ends the work of this run and waits for requests in flight, before the window
    /// closes. Open jobs are found again as interrupted at the next start.
    pub fn stop_all(&self) -> AppResult<()> {
        self.jobs.stop();
        Ok(())
    }
}
