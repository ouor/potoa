//! Decides which job runs when, on two worker threads (ARCHITECTURE.md 5).

use std::{
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use potoa_core::{AppError, AppResult, DiskShortage, ErrorCode, ids::JobId};
use potoa_store::{StoreResult, Transaction, jobs as rows, save};

use super::{
    Job, JobKind, JobStatus, NewJob, Position, Progress, ResumeMode, SkippedPhotos, Step, Work, is_quiet,
    open, read_scope,
};
use crate::{Context, Event, import::ImportScope};

const JOBS_EVENT_EVERY: Duration = Duration::from_millis(250);
const LIBRARY_EVENT_EVERY: Duration = Duration::from_secs(1);
/// Leaving the app must not wait for a slow CPU request. Every step survives a kill.
const STOP_LIMIT: Duration = Duration::from_secs(20);
/// Most requests end within this. After it the model is ended, for whoever waits.
const GRACE: Duration = Duration::from_secs(3);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lane {
    /// The only thread that uses the models.
    Ai,
    Cpu,
}

const LANES: [Lane; 2] = [Lane::Ai, Lane::Cpu];

impl JobKind {
    fn lane(self) -> Lane {
        match self {
            Self::Trial | Self::Tags => Lane::Ai,
            Self::Import | Self::Faces | Self::Save | Self::Restore | Self::Copy => Lane::Cpu,
        }
    }

    /// Saving and restoring change files, so nothing else runs meanwhile.
    fn is_exclusive(self) -> bool {
        matches!(self, Self::Save | Self::Restore)
    }

    /// The trial is what the user waits for, so the others leave the PC to it. Copying needs
    /// little, and somebody waits for that too.
    fn waits_for_trial(self) -> bool {
        matches!(self, Self::Import | Self::Faces)
    }

    /// Its results show in the library.
    fn changes_library(self) -> bool {
        self != Self::Copy
    }

    /// It adds photos or answers, see [`super::Unanalyzed`].
    pub(super) fn changes_what_is_left(self) -> bool {
        matches!(self, Self::Import | Self::Trial | Self::Tags)
    }

    /// Lower runs first and is shown first.
    fn rank(self) -> u8 {
        match self {
            Self::Save | Self::Restore => 0,
            Self::Copy => 1,
            Self::Trial => 2,
            Self::Tags => 3,
            Self::Faces => 4,
            Self::Import => 5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wish {
    Run,
    Pause,
    /// Was open when the app ended.
    Interrupted,
}

struct Entry {
    id: JobId,
    kind: JobKind,
    scope: String,
    quiet: bool,
    wish: Wish,
    mode: ResumeMode,
    /// Has run since the app or the user started it, so a wait means giving way.
    started: bool,
    total: Option<u32>,
    progress: Progress,
    problem: Option<ErrorCode>,
    shortage: Option<DiskShortage>,
    /// The user let it go on after such a problem.
    insisted: bool,
    /// Asked for again while it ran. It may have passed what is new, so it runs once more.
    again: bool,
}

impl Entry {
    /// Nobody has to know about it, at least so far.
    fn is_hidden(&self) -> bool {
        self.quiet && self.problem.is_none() && self.total.unwrap_or(0) == 0
    }

    fn go_on(&mut self, mode: ResumeMode) {
        self.wish = Wish::Run;
        self.mode = mode;
        self.started = false;
        self.insisted = self.problem.is_some();
        self.problem = None;
        self.shortage = None;
    }
}

/// What a lane has open. It stays open between steps.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Running {
    job: JobId,
    preparing: bool,
}

type Request = Box<dyn FnOnce() + Send>;

struct State {
    jobs: Vec<Entry>,
    running: [Option<Running>; 2],
    /// Short work of a waiting person for the AI lane, ahead of every job.
    requests: VecDeque<Request>,
    skipped: Vec<SkippedPhotos>,
    /// An import was started for changed files. It may not get them read, so it is not
    /// started again before the user starts something.
    looked_at_changes: bool,
    closing: bool,
    /// The AI lane did something since the models were unloaded.
    model_used: bool,
    jobs_event: Option<Instant>,
    library_event: Option<Instant>,
}

struct Shared {
    context: Arc<Context>,
    state: Mutex<State>,
    changed: Condvar,
}

/// Dropping it stops the lanes after their current step.
pub(crate) struct Scheduler {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

impl Scheduler {
    /// Jobs left open by the last run wait for the user. Only imports go on by themselves:
    /// they merely look at the folders.
    pub fn new(context: Arc<Context>) -> AppResult<Self> {
        let jobs = recover(&context)?;
        let shared = Arc::new(Shared {
            context,
            state: Mutex::new(State {
                jobs,
                running: [None; 2],
                requests: VecDeque::new(),
                skipped: Vec::new(),
                looked_at_changes: false,
                closing: false,
                model_used: false,
                jobs_event: None,
                library_event: None,
            }),
            changed: Condvar::new(),
        });
        let threads = LANES
            .into_iter()
            .map(|lane| {
                let shared = shared.clone();
                thread::Builder::new()
                    .name(format!("{lane:?} jobs"))
                    .spawn(move || run_lane(&shared, lane))
                    .map_err(|e| AppError::new(ErrorCode::Internal, format!("thread: {:?}", e.kind())))
            })
            .collect::<AppResult<_>>()?;
        Ok(Self { shared, threads })
    }

    /// Starts the jobs and makes `change` together, or neither. A job that is open for the
    /// same scope goes on instead of a second one.
    pub fn start_with(
        &self,
        kind: JobKind,
        jobs: Vec<NewJob>,
        change: impl FnOnce(&Transaction<'_>) -> StoreResult<()>,
    ) -> AppResult<Vec<JobId>> {
        self.shared.lock().looked_at_changes = false;
        self.shared.start_with(kind, jobs, change)
    }

    pub fn pause(&self, job: JobId) -> AppResult<()> {
        self.shared.pause(job, None, None)?;
        self.hurry(job);
        Ok(())
    }

    /// Does not let a slow or dead model hold up a pause.
    fn hurry(&self, job: JobId) {
        let shared = self.shared.clone();
        if !shared.waits_for(job) {
            return;
        }
        thread::spawn(move || {
            thread::sleep(GRACE);
            // Again and again, because a server could be just about to start.
            while shared.waits_for(job) {
                shared.context.models.interrupt();
                thread::sleep(Duration::from_millis(100));
            }
        });
    }

    pub fn resume(&self, job: JobId, mode: ResumeMode) -> AppResult<()> {
        self.shared.resume(job, mode)
    }

    /// The job is gone at once; a step in flight still stores its result.
    pub fn cancel(&self, job: JobId) -> AppResult<()> {
        let mut state = self.shared.lock();
        let kind = state.entry(job).ok_or_else(over)?.kind;
        self.shared.context.store.write(|db| {
            rows::set_status(db, job, "cancelled", None)?;
            if matches!(kind, JobKind::Save | JobKind::Restore) {
                save::end_cancelled(db)?;
            }
            Ok(())
        })?;
        state.jobs.retain(|entry| entry.id != job);
        drop(state);
        self.hurry(job);
        self.shared.announce_jobs(true);
        Ok(())
    }

    /// Runs `work` on the AI lane between two steps and waits for its result.
    pub fn on_ai_lane<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> AppResult<T> + Send + 'static,
    ) -> AppResult<T> {
        let stopped = || AppError::new(ErrorCode::Cancelled, "the AI lane stopped");
        let (send, receive) = mpsc::channel();
        let mut state = self.shared.lock();
        if state.closing {
            return Err(stopped());
        }
        state.requests.push_back(Box::new(move || {
            // Nobody listens any more only when the caller panicked.
            let _ = send.send(work());
        }));
        drop(state);
        self.shared.changed.notify_all();
        receive.recv().unwrap_or_else(|_| Err(stopped()))
    }

    /// Ends all lanes and waits for the steps in flight. Open jobs stay open in the
    /// database, so the next start finds them interrupted.
    pub fn stop(&self) {
        self.shared.close();
        let start = Instant::now();
        while self.threads.iter().any(|thread| !thread.is_finished()) && start.elapsed() < STOP_LIMIT {
            if start.elapsed() > GRACE {
                self.shared.context.models.interrupt();
            }
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Whether an import of all folders runs or waits for its turn, shown or not. One that is
    /// paused or covers a single folder says nothing about the others.
    pub fn looks_everywhere(&self) -> bool {
        self.shared.lock().jobs.iter().any(|job| {
            job.kind == JobKind::Import
                && job.wish == Wish::Run
                && read_scope::<ImportScope>(&job.scope).is_ok_and(|scope| scope.folder.is_none())
        })
    }

    pub fn jobs(&self) -> Vec<Job> {
        self.shared.lock().overview()
    }

    pub fn overview(&self) -> (Vec<Job>, Vec<SkippedPhotos>) {
        let state = self.shared.lock();
        (state.overview(), state.skipped.clone())
    }
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        self.stop();
        for thread in self.threads.drain(..) {
            // A lane catches the panics of its work, so there is nothing to pass on.
            let _ = thread.join();
        }
    }
}

fn over() -> AppError {
    AppError::new(ErrorCode::NotFound, "the job is over")
}

fn recover(context: &Arc<Context>) -> AppResult<Vec<Entry>> {
    let open_rows = context.store.read(rows::list_open)?;
    let mut jobs = Vec::new();
    for row in open_rows {
        // A new kind needs no migration, so an older version of the app can meet one.
        let Some(kind) = JobKind::from_name(&row.kind) else {
            tracing::warn!(job = row.id.0, "a job of an unknown kind is left alone");
            continue;
        };
        let wish = match row.status.as_str() {
            "paused" => Wish::Pause,
            _ if kind == JobKind::Import => Wish::Run,
            _ => Wish::Interrupted,
        };
        if wish == Wish::Interrupted {
            context
                .store
                .write(|db| rows::set_status(db, row.id, "interrupted", None))?;
        }
        let progress = open(context, row.id, kind, &row.scope, false)
            .map(|work| work.progress())
            .unwrap_or_default();
        jobs.push(Entry {
            id: row.id,
            kind,
            quiet: is_quiet(kind, &row.scope),
            scope: row.scope,
            wish,
            mode: ResumeMode::Normal,
            started: false,
            total: row.total,
            progress,
            problem: row.pause_code.as_deref().and_then(ErrorCode::from_name),
            shortage: None,
            insisted: false,
            again: false,
        });
    }
    Ok(jobs)
}

impl State {
    fn entry(&mut self, job: JobId) -> Option<&mut Entry> {
        self.jobs.iter_mut().find(|entry| entry.id == job)
    }

    /// The job this lane should do a step of now.
    fn choose(&self, lane: Lane) -> Option<JobId> {
        let waiting = || self.jobs.iter().filter(|job| job.wish == Wish::Run);
        let job = waiting()
            .filter(|job| job.kind.lane() == lane)
            .min_by_key(|job| (job.kind.rank(), job.id))?;
        let blocked = match lane {
            Lane::Ai => waiting().any(|other| other.kind.is_exclusive()) || self.exclusive_is_running(),
            Lane::Cpu if job.kind.is_exclusive() => self.running[Lane::Ai as usize].is_some(),
            Lane::Cpu => job.kind.waits_for_trial() && waiting().any(|other| other.kind == JobKind::Trial),
        };
        (!blocked).then_some(job.id)
    }

    /// Also true for one that was just cancelled but is still at its last step.
    fn exclusive_is_running(&self) -> bool {
        self.running[Lane::Cpu as usize].is_some_and(|running| {
            self.jobs
                .iter()
                .find(|job| job.id == running.job)
                .is_none_or(|job| job.kind.is_exclusive())
        })
    }

    fn overview(&self) -> Vec<Job> {
        let mut jobs: Vec<_> = self
            .jobs
            .iter()
            .filter(|entry| !entry.is_hidden())
            .map(|entry| self.describe(entry))
            .collect();
        jobs.sort_by_key(|job| (job.kind.rank(), job.id));
        jobs
    }

    fn describe(&self, entry: &Entry) -> Job {
        let running = self
            .running
            .iter()
            .flatten()
            .find(|running| running.job == entry.id);
        let status = match (entry.wish, running) {
            (Wish::Interrupted, _) => JobStatus::Interrupted,
            (Wish::Pause, Some(_)) => JobStatus::Pausing,
            (Wish::Pause, None) => JobStatus::Paused,
            (Wish::Run, Some(running)) if running.preparing => JobStatus::Preparing,
            (Wish::Run, Some(_)) => JobStatus::Running,
            (Wish::Run, None) if entry.started => JobStatus::Yielding,
            (Wish::Run, None) => JobStatus::Queued,
        };
        let done = entry.total.zip(entry.progress.left);
        Job {
            id: entry.id,
            kind: entry.kind,
            status,
            done: done.map_or(0, |(total, left)| total.saturating_sub(left)),
            total: entry.total,
            seconds_left: entry.progress.seconds_left,
            problem: entry.problem,
            shortage: entry.shortage.clone(),
            problem_tag: entry
                .progress
                .tag
                .filter(|_| entry.problem == Some(ErrorCode::QuestionTooLong)),
            position: entry.progress.position,
            skipped: entry.progress.skipped,
        }
    }
}

struct Chosen {
    job: JobId,
    kind: JobKind,
    scope: String,
    mode: ResumeMode,
    insisted: bool,
}

enum Turn {
    Close,
    Request(Request),
    Job(Chosen),
    /// The open job is no longer the one to run.
    LetGo,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn close(&self) {
        let mut state = self.lock();
        state.closing = true;
        // Whoever waits for one is told by the closed channel.
        state.requests.clear();
        drop(state);
        self.changed.notify_all();
    }

    /// Nobody wants this job to run, but the AI lane is still at it.
    fn waits_for(&self, job: JobId) -> bool {
        let mut state = self.lock();
        let runs = state.running[Lane::Ai as usize].is_some_and(|running| running.job == job);
        runs && state.entry(job).is_none_or(|entry| entry.wish != Wish::Run)
    }

    fn next(&self, lane: Lane) -> Turn {
        let mut state = self.lock();
        loop {
            if state.closing {
                state.running[lane as usize] = None;
                return Turn::Close;
            }
            if lane == Lane::Ai
                && let Some(request) = state.requests.pop_front()
            {
                state.model_used = true;
                return Turn::Request(request);
            }
            let chosen = state.choose(lane);
            let open = state.running[lane as usize].map(|running| running.job);
            if open.is_some() && open != chosen {
                return Turn::LetGo;
            }
            state.model_used |= chosen.is_some() && lane == Lane::Ai;
            if let Some(entry) = chosen.and_then(|id| state.entry(id)) {
                return Turn::Job(Chosen {
                    job: entry.id,
                    kind: entry.kind,
                    scope: entry.scope.clone(),
                    mode: entry.mode,
                    insisted: entry.insisted,
                });
            }
            // A job that only gives way will need the model again soon.
            let gives_way = state
                .jobs
                .iter()
                .any(|job| job.wish == Wish::Run && job.kind.lane() == Lane::Ai);
            if lane == Lane::Ai && !gives_way && state.model_used {
                state.model_used = false;
                // Ending the server takes a moment, and commands need the state.
                drop(state);
                self.context.models.unload();
                state = self.lock();
                continue;
            }
            state = self.changed.wait(state).unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The step in flight may go on.
    fn wants(&self, lane: Lane, job: JobId) -> bool {
        let state = self.lock();
        !state.closing && state.choose(lane) == Some(job)
    }

    fn is_grouping(&self, job: JobId) -> bool {
        let mut state = self.lock();
        let position = state.entry(job).and_then(|entry| entry.progress.position);
        position == Some(Position::Grouping)
    }

    fn is_hidden(&self, job: JobId) -> bool {
        self.lock().entry(job).is_some_and(|entry| entry.is_hidden())
    }

    fn set_running(&self, lane: Lane, running: Option<Running>) {
        let mut state = self.lock();
        state.running[lane as usize] = running;
        if let Some(entry) = running.and_then(|running| state.entry(running.job)) {
            entry.started = true;
        }
        drop(state);
        self.announce_jobs(true);
    }

    fn set_progress(&self, job: JobId, progress: Progress) -> AppResult<()> {
        let mut state = self.lock();
        let Some(entry) = state.entry(job) else {
            return Ok(());
        };
        entry.progress = progress;
        if let Some(left) = progress.left
            && entry.total.is_none_or(|total| total < left)
        {
            entry.total = Some(left);
            self.context.store.write(|db| rows::set_total(db, job, left))?;
        }
        Ok(())
    }

    /// Pauses because of an error.
    fn stop(&self, job: JobId, error: AppError) -> AppResult<()> {
        // Work on other drives says itself which one is full.
        let ours = (error.code == ErrorCode::DiskFull).then(|| DiskShortage::at(&self.context.cache, None));
        self.pause(job, Some(error.code), error.shortage.or(ours))
    }

    fn pause(&self, job: JobId, problem: Option<ErrorCode>, shortage: Option<DiskShortage>) -> AppResult<()> {
        let mut state = self.lock();
        let entry = state.entry(job).ok_or_else(over)?;
        entry.wish = Wish::Pause;
        entry.problem = problem;
        entry.shortage = shortage;
        // First in memory: with a full disk the job must stop all the same.
        let code = problem.map(ErrorCode::name);
        let stored = self
            .context
            .store
            .write(|db| rows::set_status(db, job, "paused", code.as_deref()));
        drop(state);
        self.announce_jobs(true);
        Ok(stored?)
    }

    fn start_with(
        &self,
        kind: JobKind,
        jobs: Vec<NewJob>,
        change: impl FnOnce(&Transaction<'_>) -> StoreResult<()>,
    ) -> AppResult<Vec<JobId>> {
        let mut state = self.lock();
        let ids = self.context.store.write(|db| {
            change(db)?;
            let mut ids = Vec::new();
            for job in &jobs {
                let same =
                    |open: &&Entry| job.photos.is_none() && open.kind == kind && open.scope == job.scope;
                ids.push(match state.jobs.iter().find(same) {
                    Some(open) => {
                        if open.wish != Wish::Run {
                            rows::set_status(db, open.id, "queued", None)?;
                        }
                        open.id
                    }
                    None => rows::insert(db, &kind.name(), &job.scope, job.photos.as_deref())?,
                });
            }
            Ok(ids)
        })?;
        state.skipped.retain(|skipped| skipped.kind != kind);
        for (job, &id) in jobs.into_iter().zip(&ids) {
            match state.entry(id) {
                Some(open) if open.wish != Wish::Run => open.go_on(ResumeMode::Normal),
                Some(open) => open.again = open.started,
                None => state.jobs.push(Entry {
                    id,
                    kind,
                    quiet: is_quiet(kind, &job.scope),
                    scope: job.scope,
                    wish: Wish::Run,
                    mode: ResumeMode::Normal,
                    started: false,
                    total: None,
                    progress: Progress::default(),
                    problem: None,
                    shortage: None,
                    insisted: false,
                    again: false,
                }),
            }
        }
        drop(state);
        self.announce_jobs(true);
        Ok(ids)
    }

    fn resume(&self, job: JobId, mode: ResumeMode) -> AppResult<()> {
        let mut state = self.lock();
        let entry = state.entry(job).ok_or_else(over)?;
        if entry.wish != Wish::Run {
            self.context
                .store
                .write(|db| rows::set_status(db, job, "queued", None))?;
            entry.go_on(mode);
        }
        drop(state);
        self.announce_jobs(true);
        Ok(())
    }

    /// Unless the user cancelled it during its last step.
    fn finish(&self, job: JobId, kind: JobKind) -> AppResult<()> {
        // The app does not start such work by itself just because it was opened (PRD IMP-8).
        let was_asked_for = self.lock().entry(job).is_some_and(|entry| !entry.quiet);
        if kind == JobKind::Import && was_asked_for && self.context.looks_for_faces_after_import()? {
            // Before the import is gone, so that the app never looks idle in between.
            self.follow_with_faces(job)?;
        }
        let mut state = self.lock();
        let Some(entry) = state.entry(job) else {
            return Ok(());
        };
        let Progress {
            skipped,
            files_changed,
            ..
        } = entry.progress;
        if std::mem::take(&mut entry.again) {
            entry.started = false;
        } else {
            self.context
                .store
                .write(|db| rows::set_status(db, job, "done", None))?;
            // Also after an import that nobody saw.
            self.context.unanalyzed.forget();
            state.jobs.retain(|entry| entry.id != job);
            state.skipped.retain(|old| old.kind != kind);
            if skipped > 0 {
                state.skipped.push(SkippedPhotos {
                    kind,
                    photos: skipped,
                });
            }
        }
        let import = files_changed && !std::mem::replace(&mut state.looked_at_changes, files_changed);
        drop(state);
        if import {
            let everywhere = NewJob::new(
                &ImportScope {
                    folder: None,
                    quiet: false,
                },
                None,
            )?;
            self.start_with(JobKind::Import, vec![everywhere], |_| Ok(()))?;
        }
        Ok(())
    }

    /// A search for faces that the user paused stays paused.
    fn follow_with_faces(&self, import: JobId) -> AppResult<()> {
        let mut state = self.lock();
        let is_open = state.entry(import).is_some();
        let is_paused = |job: &Entry| job.kind == JobKind::Faces && job.wish != Wish::Run;
        let is_paused = state.jobs.iter().any(is_paused);
        drop(state);
        if is_open && !is_paused {
            self.start_with(JobKind::Faces, vec![NewJob::new(&(), None)?], |_| Ok(()))?;
        }
        Ok(())
    }

    /// Shows the jobs and wakes the other lane. `now`: more than the numbers changed.
    fn announce_jobs(&self, now: bool) {
        self.changed.notify_all();
        let mut state = self.lock();
        if !now && state.jobs_event.is_some_and(|at| at.elapsed() < JOBS_EVENT_EVERY) {
            return;
        }
        state.jobs_event = Some(Instant::now());
        let overview = (state.overview(), state.skipped.clone());
        drop(state);
        match self.context.describe_jobs(overview) {
            Ok(overview) => self.context.events.emit(Event::Jobs { overview }),
            Err(error) => tracing::warn!(%error, "no job overview"),
        }
    }

    fn announce_results(&self, kind: JobKind, now: bool) {
        if !kind.changes_library() {
            return;
        }
        let mut state = self.lock();
        if now
            || state
                .library_event
                .is_none_or(|at| at.elapsed() >= LIBRARY_EVENT_EVERY)
        {
            state.library_event = Some(Instant::now());
            drop(state);
            self.context.events.emit(Event::LibraryChanged);
        }
    }
}

/// A job that a lane has open, with the guard that keeps the PC awake.
struct Opened {
    work: Box<dyn Work>,
    _awake: Option<Box<dyn Send>>,
}

fn run_lane(shared: &Shared, lane: Lane) {
    let mut opened: Option<Opened> = None;
    loop {
        match shared.next(lane) {
            Turn::Close => {
                if lane == Lane::Ai {
                    shared.context.models.unload();
                }
                return;
            }
            Turn::Request(request) => {
                if catch_unwind(AssertUnwindSafe(request)).is_err() {
                    tracing::error!("a request on the AI lane panicked");
                }
            }
            Turn::LetGo => {
                opened = None;
                shared.set_running(lane, None);
            }
            Turn::Job(chosen) => {
                let Chosen { job, kind, .. } = chosen;
                let step = AssertUnwindSafe(|| advance(shared, lane, &mut opened, &chosen));
                let result = catch_unwind(step)
                    .unwrap_or_else(|_| Err(AppError::new(ErrorCode::Internal, "a job panicked")));
                let result = match result {
                    Ok(Step::More) if shared.is_hidden(job) => continue,
                    Ok(Step::More) => {
                        // The next step takes long, so nothing else would tell of it.
                        shared.announce_jobs(shared.is_grouping(job));
                        shared.announce_results(kind, false);
                        continue;
                    }
                    Ok(Step::Finished) => shared.finish(job, kind),
                    // Whoever interrupted the model has said already what comes next.
                    Err(error) if error.code == ErrorCode::Cancelled => Ok(()),
                    Err(error) => {
                        tracing::warn!(%error, ?kind, "a job paused by itself");
                        // Gone when the user cancelled it meanwhile.
                        shared.stop(job, error).or(Ok(()))
                    }
                };
                if let Err(error) = result {
                    tracing::error!(%error, "a job could not be closed");
                    let _ = shared.stop(job, error);
                }
                opened = None;
                shared.set_running(lane, None);
                shared.announce_results(kind, true);
            }
        }
    }
}

fn advance(shared: &Shared, lane: Lane, opened: &mut Option<Opened>, chosen: &Chosen) -> AppResult<Step> {
    let job = chosen.job;
    let running = |preparing| Some(Running { job, preparing });
    let current = match opened {
        Some(current) => current,
        None => {
            shared.set_running(lane, running(lane == Lane::Ai));
            if lane == Lane::Ai {
                shared.context.models.use_gpu(chosen.mode == ResumeMode::Normal);
            }
            let mut work = open(&shared.context, job, chosen.kind, &chosen.scope, chosen.insisted)?;
            shared.set_progress(job, work.progress())?;
            let awake = shared.context.ports.power.stay_awake();
            let awake = awake
                .inspect_err(|error| tracing::warn!(%error, "the PC may fall asleep"))
                .ok();
            work.prepare()?;
            shared.set_running(lane, running(false));
            opened.insert(Opened { work, _awake: awake })
        }
    };
    let step = current.work.step(&|| shared.wants(lane, job));
    // Also after an error: it says what the job stopped at.
    shared.set_progress(job, current.work.progress())?;
    step
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(kinds: &[JobKind]) -> State {
        let jobs = kinds.iter().enumerate().map(|(index, &kind)| Entry {
            id: JobId(index as u32),
            kind,
            scope: String::new(),
            quiet: false,
            wish: Wish::Run,
            mode: ResumeMode::Normal,
            started: false,
            total: None,
            progress: Progress::default(),
            problem: None,
            shortage: None,
            insisted: false,
            again: false,
        });
        State {
            jobs: jobs.collect(),
            running: [None; 2],
            requests: VecDeque::new(),
            skipped: Vec::new(),
            looked_at_changes: false,
            closing: false,
            model_used: false,
            jobs_event: None,
            library_event: None,
        }
    }

    /// The kinds that the AI and the CPU lane would work on.
    fn chosen(state: &State) -> [Option<JobKind>; 2] {
        LANES.map(|lane| {
            let job = state.choose(lane)?;
            state
                .jobs
                .iter()
                .find(|entry| entry.id == job)
                .map(|entry| entry.kind)
        })
    }

    fn run(state: &mut State, lane: Lane, job: u32) {
        state.running[lane as usize] = Some(Running {
            job: JobId(job),
            preparing: false,
        });
    }

    #[test]
    fn faces_and_imports_wait_for_a_trial_but_not_for_tags() {
        use JobKind::*;
        assert_eq!(chosen(&state(&[Import, Faces, Tags])), [Some(Tags), Some(Faces)]);
        assert_eq!(chosen(&state(&[Import, Faces, Tags, Trial])), [Some(Trial), None]);
        let mut paused = state(&[Faces, Trial]);
        paused.jobs[1].wish = Wish::Pause;
        assert_eq!(chosen(&paused), [None, Some(Faces)]);
    }

    #[test]
    fn a_copy_runs_beside_the_ai_but_never_beside_a_save() {
        use JobKind::*;
        assert_eq!(
            chosen(&state(&[Import, Faces, Trial, Copy])),
            [Some(Trial), Some(Copy)]
        );
        for exclusive in [Save, Restore] {
            assert_eq!(chosen(&state(&[Copy, exclusive])), [None, Some(exclusive)]);
        }
    }

    #[test]
    fn a_save_waits_for_the_step_of_the_ai_and_then_runs_alone() {
        use JobKind::*;
        let mut state = state(&[Tags, Import, Save]);
        run(&mut state, Lane::Ai, 0);
        assert_eq!(chosen(&state), [None, None]);
        state.running[Lane::Ai as usize] = None;
        assert_eq!(chosen(&state), [None, Some(Save)]);
        // Cancelled, but still at its last file.
        run(&mut state, Lane::Cpu, 2);
        state.jobs.pop();
        assert_eq!(chosen(&state), [None, Some(Import)]);
    }
}
