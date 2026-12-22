//! What runs in the background (PRD RUN-5 to 10, S11). Scheduling: ARCHITECTURE.md 5.
#![allow(dead_code)] // Until the scheduler calls it.

use std::sync::Arc;

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{JobId, PhotoId},
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Context, Engine};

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
    fn step(&mut self) -> AppResult<Step>;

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
}

/// Only reads the database: also used to show the progress of a job that is not running.
/// `scope` is what the job was started with, as JSON.
pub(crate) fn open(
    _context: &Arc<Context>,
    _job: JobId,
    kind: JobKind,
    _scope: &str,
) -> AppResult<Box<dyn Work>> {
    match kind {
        JobKind::Import => Err(AppError::not_implemented("jobs.import")),
        JobKind::Trial => Err(AppError::not_implemented("jobs.trial")),
        JobKind::Tags => Err(AppError::not_implemented("jobs.tags")),
        JobKind::Faces => Err(AppError::not_implemented("jobs.faces")),
        JobKind::Save => Err(AppError::not_implemented("jobs.save")),
        JobKind::Restore => Err(AppError::not_implemented("jobs.restore")),
    }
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
    pub position: Option<Position>,
}

/// "지금은 2024년 9월 사진을 보고 있어요"
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Position {
    Month { year: i16, month: Option<u8> },
    Undated,
}

/// The status bar in one value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct JobsOverview {
    /// Most important first: save, trial, tags, faces, import. The bar shows the first.
    pub jobs: Vec<Job>,
    /// What to say when nothing runs.
    pub idle: IdleState,
    pub photos: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum IdleState {
    NoFolder,
    Imported,
    TrialDone,
    AllDone,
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

impl Engine {
    /// Queues a job. While the same kind with the same scope is open, that job goes on
    /// instead. `photos` fixes the set of photos in `job_photo`.
    pub(crate) fn start_job(
        &self,
        _kind: JobKind,
        _scope: &impl Serialize,
        _photos: Option<&[PhotoId]>,
    ) -> AppResult<JobId> {
        Err(AppError::not_implemented("jobs.start_job"))
    }

    pub fn get_jobs(&self) -> AppResult<JobsOverview> {
        Err(AppError::not_implemented("jobs.get_jobs"))
    }

    /// Returns at once. The request in flight still finishes and is kept.
    pub fn pause_job(&self, _job: JobId) -> AppResult<()> {
        Err(AppError::not_implemented("jobs.pause_job"))
    }

    pub fn resume_job(&self, _job: JobId, _mode: ResumeMode) -> AppResult<()> {
        Err(AppError::not_implemented("jobs.resume_job"))
    }

    pub fn cancel_job(&self, _job: JobId) -> AppResult<()> {
        Err(AppError::not_implemented("jobs.cancel_job"))
    }

    /// Finds and groups faces in all photos that lack it.
    pub fn start_faces(&self) -> AppResult<JobId> {
        Err(AppError::not_implemented("jobs.start_faces"))
    }

    /// Analyzes the photos found since the last run: built-in tags and tags applied to
    /// everything. Only these photos, even if more arrive meanwhile.
    pub fn start_new_photos(&self) -> AppResult<JobId> {
        Err(AppError::not_implemented("jobs.start_new_photos"))
    }

    /// Pauses everything and waits for requests in flight, before the window closes.
    pub fn stop_all(&self) -> AppResult<()> {
        Err(AppError::not_implemented("jobs.stop_all"))
    }
}
