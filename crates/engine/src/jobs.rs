//! What runs in the background (PRD RUN-5 to 10, S11). Scheduling: ARCHITECTURE.md 5.

use potoa_core::{AppError, AppResult, ErrorCode, ids::JobId};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::Engine;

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
