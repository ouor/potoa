//! Writing tags into files and taking it back (PRD 4.7, S10). Steps: ARCHITECTURE.md 6.

mod plan;
pub(crate) mod work;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Mutex, MutexGuard, PoisonError},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ids::{FileId, JobId, PhotoId, SavePreviewId, SaveRunId},
    save::SaveOptions,
    search::SearchQuery,
};
use potoa_store::save::{self as rows, RunRow, RunStatus, Step};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::{Engine, jobs::JobKind};

use self::{plan::Plan, work::Scope};

/// Also stored with every save (`save_run.target`). A test keeps old ones readable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SaveTarget {
    AllChanges,
    Search { query: SearchQuery },
    Photos { photos: Vec<PhotoId> },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SavePreview {
    /// Saving needs this id, so that only what was shown gets written.
    pub id: SavePreviewId,
    pub photos: u32,
    pub files: u32,
    /// Part of `files`: the `.xmp` beside a RAW, which itself stays as it is.
    pub sidecars: u32,
    pub added: Vec<KeywordCount>,
    pub removed: Vec<RemovedKeyword>,
    pub blocked: Vec<BlockedFile>,
    /// Tags that are left out until they are reviewed, counted as in the review (PRD
    /// REV-10), and the photos that have them.
    pub to_review: u32,
    pub unsure: u32,
    pub not_analyzed: u32,
    pub human_dates: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct KeywordCount {
    pub keyword: String,
    pub files: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RemovedKeyword {
    pub keyword: String,
    pub files: u32,
    /// What the same tag writes into these files instead. Files without anything instead
    /// are not in it: the tag no longer fits, is off, or was left out by the options.
    pub replaced_by: Vec<KeywordCount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct BlockedFile {
    /// To show it in Explorer, like that of a `ProblemFile`. Always set.
    pub file: Option<FileId>,
    pub path: String,
    pub code: ErrorCode,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveRun {
    pub id: SaveRunId,
    /// UTC milliseconds.
    #[specta(type = Number)]
    pub started_at: i64,
    pub options: SaveOptions,
    /// What was chosen, to show it like a search.
    pub target: SaveTarget,
    pub status: SaveStatus,
    pub planned: u32,
    pub saved: u32,
    pub skipped: Vec<BlockedFile>,
    pub failed: Vec<BlockedFile>,
    /// Files that `retry_save` would try: not reached, or stopped by something that can
    /// pass. 0 when this run cannot be tried again.
    pub retryable: u32,
    /// JPEGs whose description is too long for IPTC, so that only XMP has the new one.
    pub long_descriptions: u32,
    pub restored: u32,
    /// UTC milliseconds. Only with the status `Restored`.
    #[specta(type = Option<Number>)]
    pub restored_at: Option<i64>,
    /// Changed by another program, so left as they are.
    pub restore_skipped: Vec<BlockedFile>,
    /// Not reachable yet; `restore_save` tries them again.
    pub restore_waiting: u32,
    /// Those of them that were tried, and why it did not work.
    pub restore_blocked: Vec<BlockedFile>,
    /// The newest run that is not restored yet.
    pub can_restore: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum SaveStatus {
    Running,
    /// The app ended while saving or restoring. Ask what to do before anything else.
    Interrupted,
    Done,
    Restoring,
    Restored,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum InterruptedChoice {
    Continue,
    Restore,
    Leave,
}

/// The last preview. Only one is on the screen at a time.
#[derive(Default)]
pub(crate) struct LastPreview(Mutex<Option<Shown>>);

#[derive(Clone)]
struct Shown {
    id: SavePreviewId,
    target: SaveTarget,
    options: SaveOptions,
    plan: Plan,
}

impl LastPreview {
    fn lock(&self) -> MutexGuard<'_, Option<Shown>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Engine {
    /// Reads the files and writes nothing.
    pub fn preview_save(&self, target: SaveTarget, options: SaveOptions) -> AppResult<SavePreview> {
        let plan = plan::make(&self.context, &target, options)?;
        let mut last = self.context.save_preview.lock();
        let id = SavePreviewId(last.as_ref().map_or(1, |shown| shown.id.0 + 1));
        let photos: BTreeSet<_> = plan.files.iter().map(|file| file.photo).collect();
        let preview = SavePreview {
            id,
            photos: photos.len() as u32,
            files: plan.files.len() as u32,
            sidecars: plan.files.iter().filter(|file| file.is_sidecar).count() as u32,
            added: count_keywords(plan.files.iter().flat_map(|file| &file.added)),
            removed: self.explain_removed(&plan)?,
            blocked: plan.blocked.clone(),
            to_review: plan.left_out.to_review.tags,
            unsure: plan.left_out.to_review.photos,
            not_analyzed: plan.left_out.not_analyzed,
            human_dates: plan.left_out.human_dates,
        };
        *last = Some(Shown {
            id,
            target,
            options,
            plan,
        });
        Ok(preview)
    }

    /// Writes what the preview showed. `Stale` when something changed for one of its files,
    /// or while another save is not finished.
    pub fn start_save(&self, preview: SavePreviewId) -> AppResult<JobId> {
        let store = &self.context.store;
        let shown = self.context.save_preview.lock().clone();
        let shown = shown.filter(|shown| shown.id == preview).ok_or_else(changed)?;
        if shown.plan.files.is_empty() {
            return Err(AppError::invalid("preview", "nothing to save"));
        }
        // A running analysis may add files meanwhile. They wait for the next save.
        let now = plan::make(&self.context, &shown.target, shown.options)?.files;
        let now: HashMap<_, _> = now.iter().map(|file| (file.file, file)).collect();
        if shown
            .plan
            .files
            .iter()
            .any(|file| now.get(&file.file) != Some(&file))
        {
            return Err(changed());
        }
        let files = shown.plan.files.into_iter();
        let files: Vec<_> = files.map(|file| (file.file, file.path, file.after)).collect();
        let target = serde_json::to_string(&shown.target)
            .map_err(|_| AppError::new(ErrorCode::Internal, "target as JSON"))?;
        let run = store.write(|db| {
            if rows::runs(db)?.iter().any(|run| is_open(run.status)) {
                return Err(changed().into());
            }
            rows::start(db, shown.options, &target, &files)
        })?;
        *self.context.save_preview.lock() = None;
        self.start_job(JobKind::Save, &Scope { run }, None)
            .inspect_err(|_| {
                let _ = store.write(|db| rows::discard(db, run));
            })
    }

    /// Tries the `retryable` files again. Only for the newest run: an older one would undo
    /// what came after it.
    pub fn retry_save(&self, run: SaveRunId) -> AppResult<JobId> {
        self.context.store.write(|db| {
            let newest = rows::runs(db)?.into_iter().next().ok_or_else(changed)?;
            if newest.id != run || newest.status != RunStatus::Done || newest.retryable() == 0 {
                return Err(changed().into());
            }
            rows::plan_again(db, run)?;
            rows::set_status(db, run, RunStatus::Running)
        })?;
        self.start_or_end(JobKind::Save, run)
    }

    /// Newest first.
    pub fn list_save_runs(&self) -> AppResult<Vec<SaveRun>> {
        let runs = self.runs()?;
        let restorable = restorable(&runs);
        let newest = runs.first().map(|run| run.id);
        Ok(runs
            .into_iter()
            .filter_map(|run| {
                let can_restore = Some(run.id) == restorable;
                let can_retry = Some(run.id) == newest && run.status == RunStatus::Done;
                describe(run, can_restore, can_retry)
            })
            .collect())
    }

    /// For the run with `can_restore`, and for restored ones with files still waiting.
    pub fn restore_save(&self, run: SaveRunId) -> AppResult<JobId> {
        let is_waiting =
            |row: &RunRow| row.id == run && row.status == RunStatus::Restored && row.in_effect > 0;
        self.context.store.write(|db| {
            let runs = rows::runs(db)?;
            let is_busy = runs.iter().any(|row| is_open(row.status));
            if is_busy || restorable(&runs) != Some(run) && !runs.iter().any(is_waiting) {
                return Err(changed().into());
            }
            rows::set_status(db, run, RunStatus::Restoring)
        })?;
        self.start_or_end(JobKind::Restore, run)
    }

    pub fn resolve_interrupted_save(&self, run: SaveRunId, choice: InterruptedChoice) -> AppResult<()> {
        let runs = self.runs()?;
        let status = runs.iter().find(|row| row.id == run).map(|row| row.status);
        let kind = match status {
            Some(RunStatus::Interrupted) => JobKind::Save,
            Some(RunStatus::RestoreInterrupted) => JobKind::Restore,
            _ => return Err(changed()),
        };
        if choice == InterruptedChoice::Continue {
            // The interrupted job has the same scope and goes on.
            return self.start_job(kind, &Scope { run }, None).map(drop);
        }
        let store = &self.context.store;
        if let Some(job) = store.read(|db| rows::open_job(db, run))? {
            self.cancel_job(job)?;
        }
        store.write(|db| rows::set_status(db, run, RunStatus::Done))?;
        // Nothing was written yet: nothing to take back.
        if choice == InterruptedChoice::Restore && restorable(&self.runs()?) == Some(run) {
            self.restore_save(run)?;
        }
        Ok(())
    }

    fn explain_removed(&self, plan: &Plan) -> AppResult<Vec<RemovedKeyword>> {
        let mut replaced: BTreeMap<&String, Vec<String>> = BTreeMap::new();
        self.context.store.read(|db| {
            for file in &plan.files {
                for word in &file.removed {
                    let instead = rows::values_instead(db, file.photo, word)?;
                    let written = instead
                        .into_iter()
                        .filter(|word| file.after.wanted.contains(word));
                    replaced.entry(word).or_default().extend(written);
                }
            }
            Ok(())
        })?;
        let removed = count_keywords(plan.files.iter().flat_map(|file| &file.removed));
        let explain = |removed: KeywordCount| RemovedKeyword {
            replaced_by: count_keywords(replaced.get(&removed.keyword).into_iter().flatten()),
            keyword: removed.keyword,
            files: removed.files,
        };
        Ok(removed.into_iter().map(explain).collect())
    }

    fn runs(&self) -> AppResult<Vec<RunRow>> {
        Ok(self.context.store.read(rows::runs)?)
    }

    fn start_or_end(&self, kind: JobKind, run: SaveRunId) -> AppResult<JobId> {
        self.start_job(kind, &Scope { run }, None).inspect_err(|_| {
            let _ = self
                .context
                .store
                .write(|db| rows::set_status(db, run, RunStatus::Done));
        })
    }
}

fn changed() -> AppError {
    AppError::new(ErrorCode::Stale, "the save changed")
}

fn is_open(status: RunStatus) -> bool {
    !matches!(status, RunStatus::Done | RunStatus::Restored)
}

/// The newest run with something in the files, unless it is still being worked on.
fn restorable(runs: &[RunRow]) -> Option<SaveRunId> {
    let newest = runs
        .iter()
        .find(|run| is_open(run.status) || run.status == RunStatus::Done && run.in_effect > 0)?;
    (newest.status == RunStatus::Done).then_some(newest.id)
}

/// `None`: over, and what was chosen is unreadable. A run that still needs a decision or has
/// files with unreadable records is shown even so, as a save of everything.
fn describe(run: RunRow, can_restore: bool, can_retry: bool) -> Option<SaveRun> {
    let is_lost = |problem: &rows::Problem| problem.code == ErrorCode::RecordUnreadable;
    let must_show = is_open(run.status) || can_restore || run.problems.iter().any(is_lost);
    let chosen = run.options.zip(serde_json::from_str(&run.target).ok());
    if chosen.is_none() {
        tracing::warn!(run = run.id.0, must_show, "the record of a save is unreadable");
    }
    let everything = (SaveOptions::default(), SaveTarget::AllChanges);
    let (options, target) = chosen.or(must_show.then_some(everything))?;
    let problems = |wanted: fn(Step) -> bool| -> Vec<BlockedFile> {
        let fitting = run.problems.iter().filter(|problem| wanted(problem.step));
        fitting
            .map(|problem| BlockedFile {
                file: Some(problem.file),
                path: problem.path.clone(),
                code: problem.code,
            })
            .collect()
    };
    Some(SaveRun {
        id: run.id,
        started_at: run.started_at,
        options,
        target,
        status: match run.status {
            RunStatus::Running => SaveStatus::Running,
            RunStatus::Interrupted | RunStatus::RestoreInterrupted => SaveStatus::Interrupted,
            RunStatus::Done => SaveStatus::Done,
            RunStatus::Restoring => SaveStatus::Restoring,
            RunStatus::Restored => SaveStatus::Restored,
        },
        planned: run.planned,
        saved: run.saved,
        skipped: problems(|step| step == Step::Skipped),
        failed: problems(|step| matches!(step, Step::Failed | Step::Replacing)),
        retryable: if can_retry { run.retryable() } else { 0 },
        long_descriptions: run.captions_too_long,
        restored: run.restored,
        restored_at: run.ended_at.filter(|_| run.status == RunStatus::Restored),
        restore_skipped: problems(|step| step == Step::RestoreSkipped),
        restore_blocked: match run.status {
            RunStatus::Restored => problems(|step| step == Step::Saved),
            _ => Vec::new(),
        },
        restore_waiting: match run.status {
            RunStatus::Restoring | RunStatus::RestoreInterrupted | RunStatus::Restored => run.in_effect,
            _ => 0,
        },
        can_restore,
    })
}

/// Most used first.
fn count_keywords<'a>(words: impl Iterator<Item = &'a String>) -> Vec<KeywordCount> {
    let mut counts = BTreeMap::new();
    for word in words {
        *counts.entry(word).or_insert(0) += 1;
    }
    let mut counts: Vec<_> = counts
        .into_iter()
        .map(|(keyword, files)| KeywordCount {
            keyword: keyword.clone(),
            files,
        })
        .collect();
    counts.sort_by_key(|count| std::cmp::Reverse(count.files));
    counts
}

#[cfg(test)]
mod tests;
