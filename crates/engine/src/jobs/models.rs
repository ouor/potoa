//! The one loaded model, and what happens when it does not answer (PRD RUN-9, EX-14 to 16).

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{DecisionSession, Device, DraftSession, ModelHost, Question, RawAnswer},
};

const GPU_LIMIT: Duration = Duration::from_secs(60);
const CPU_LIMIT: Duration = Duration::from_secs(600);

pub(crate) struct Models {
    host: Arc<dyn ModelHost>,
    /// Used by the AI lane only, so nobody waits for this lock during a request.
    loaded: Mutex<Loaded>,
    /// Until the next job or draft starts.
    interrupted: AtomicBool,
}

#[derive(Default)]
struct Loaded {
    session: Session,
    /// The user chose to go on slowly.
    without_gpu: bool,
    /// The normal setting ran out of memory. Forgotten when the model is unloaded.
    low_memory: bool,
}

impl Loaded {
    fn limit(&self) -> Duration {
        if self.without_gpu { CPU_LIMIT } else { GPU_LIMIT }
    }
}

#[derive(Default)]
enum Session {
    #[default]
    None,
    Decision(Box<dyn DecisionSession>),
    Draft(Box<dyn DraftSession>),
}

/// A photo and what to ask about it.
pub(crate) struct Asked<'a> {
    pub jpeg: &'a [u8],
    pub questions: &'a [Question],
}

type Answers = AppResult<BTreeMap<String, RawAnswer>>;

/// An error next to this means that the model itself cannot go on.
pub(crate) enum Reply {
    Answers {
        answers: BTreeMap<String, RawAnswer>,
        /// Otherwise the time it took says nothing about the speed.
        at_first_try: bool,
    },
    /// Only this photo failed, after all tries.
    Failed(ErrorCode),
}

impl Models {
    pub fn new(host: Arc<dyn ModelHost>) -> Self {
        Self {
            host,
            loaded: Mutex::default(),
            interrupted: AtomicBool::new(false),
        }
    }

    /// Ends the request or start that is under way with `Cancelled`.
    pub fn interrupt(&self) {
        self.interrupted.store(true, Ordering::SeqCst);
        self.host.stop_now();
    }

    /// An error of a model that we ended ourselves says nothing.
    fn unless_interrupted(&self, error: AppError) -> AppError {
        if self.interrupted.load(Ordering::SeqCst) {
            return AppError::new(ErrorCode::Cancelled, "interrupted");
        }
        error
    }

    /// Chosen by the job that starts. Drafts use what the last job used.
    pub fn use_gpu(&self, allowed: bool) {
        self.interrupted.store(false, Ordering::SeqCst);
        let mut loaded = self.lock();
        if loaded.without_gpu == allowed {
            *loaded = Loaded {
                without_gpu: !allowed,
                ..Loaded::default()
            };
        }
    }

    pub fn unload(&self) {
        let mut loaded = self.lock();
        loaded.session = Session::None;
        loaded.low_memory = false;
    }

    /// Loads the decision model unless it is there already.
    pub fn prepare(&self) -> AppResult<()> {
        self.decision(&mut self.lock()).map(|_| ())
    }

    /// How many photos to ask about at the same time.
    pub fn at_once(&self) -> usize {
        match &self.lock().session {
            Session::Decision(session) => session.at_once().max(1),
            _ => 1,
        }
    }

    /// Asks about all of them at the same time. The replies have the same order.
    pub fn ask(&self, asked: &[Asked]) -> AppResult<Vec<Reply>> {
        let mut loaded = self.lock();
        let limit = loaded.limit();
        let first = together(self.decision_again(&mut loaded)?, asked, limit);
        let mut failed = false;
        asked
            .iter()
            .zip(first)
            .map(|(asked, first)| {
                // What fails one request often fails the others with it, for example when
                // the server ends. Only the first error counts, the others ask again.
                let counts = first.is_ok() || !std::mem::replace(&mut failed, true);
                self.insist(&mut loaded, asked, counts.then_some(first))
            })
            .collect()
    }

    /// Asks again after an error, and once more after a restart. `first`: the result of the
    /// first try.
    fn insist(&self, loaded: &mut Loaded, asked: &Asked, mut first: Option<Answers>) -> AppResult<Reply> {
        const TRIES: usize = 3;
        let mut failures = 0;
        loop {
            let result = match first.take() {
                Some(result) => result,
                None => {
                    let limit = loaded.limit();
                    let session = self.decision_again(loaded)?;
                    session.ask(asked.jpeg, asked.questions, limit)
                }
            };
            match result {
                Ok(answers) => {
                    let at_first_try = failures == 0;
                    return Ok(Reply::Answers {
                        answers,
                        at_first_try,
                    });
                }
                Err(error) if error.code == ErrorCode::GpuOutOfMemory => {
                    loaded.session = Session::None;
                    if loaded.low_memory {
                        return Err(error);
                    }
                    loaded.low_memory = true;
                }
                // Neither another try nor another photo makes it shorter.
                Err(error) if error.code == ErrorCode::QuestionTooLong => return Err(error),
                Err(error) => {
                    let error = self.unless_interrupted(error);
                    if error.code == ErrorCode::Cancelled {
                        loaded.session = Session::None;
                        return Err(error);
                    }
                    failures += 1;
                    tracing::warn!(%error, failures, "no answer from the model");
                    if failures == TRIES {
                        // The next photo starts with a fresh server.
                        loaded.session = Session::None;
                        return Ok(Reply::Failed(error.code));
                    }
                    if failures == TRIES - 1 {
                        loaded.session = Session::None;
                    }
                }
            }
        }
    }

    /// Uses the draft model. The decision model has to leave the GPU for it.
    pub fn draft<T>(&self, work: impl Fn(&mut dyn DraftSession, Duration) -> AppResult<T>) -> AppResult<T> {
        self.interrupted.store(false, Ordering::SeqCst);
        let mut loaded = self.lock();
        let mut result = self.draft_once(&mut loaded, &work);
        let is_full =
            |result: &AppResult<T>| matches!(result, Err(error) if error.code == ErrorCode::GpuOutOfMemory);
        if is_full(&result) && !loaded.low_memory {
            loaded.session = Session::None;
            loaded.low_memory = true;
            result = self.draft_once(&mut loaded, &work);
        }
        result.map_err(|error| self.unless_interrupted(error))
    }

    fn draft_once<T>(
        &self,
        loaded: &mut Loaded,
        work: impl Fn(&mut dyn DraftSession, Duration) -> AppResult<T>,
    ) -> AppResult<T> {
        if !matches!(loaded.session, Session::Draft(_)) {
            loaded.session = Session::None;
            let session = self.load(loaded, |device| self.host.start_draft(device))?;
            loaded.session = Session::Draft(session);
        }
        let limit = loaded.limit();
        match &mut loaded.session {
            Session::Draft(session) => work(&mut **session, limit),
            _ => Err(not_loaded()),
        }
    }

    /// In the middle of a job. A start can fail for a moment, for example while another
    /// program fills the GPU or its driver restarts.
    fn decision_again<'a>(&self, loaded: &'a mut Loaded) -> AppResult<&'a mut dyn DecisionSession> {
        const PAUSES: [Duration; 3] = [
            Duration::from_secs(1),
            Duration::from_secs(5),
            Duration::from_secs(15),
        ];
        for pause in PAUSES {
            match self.decision(loaded) {
                Ok(_) => break,
                Err(error) if matches!(error.code, ErrorCode::ModelMissing | ErrorCode::Cancelled) => {
                    return Err(error);
                }
                Err(error) => {
                    tracing::warn!(%error, "the model did not start again");
                    self.wait(pause)?;
                    // It may have been the moment that was short of memory.
                    loaded.low_memory = false;
                }
            }
        }
        self.decision(loaded)
    }

    fn wait(&self, pause: Duration) -> AppResult<()> {
        let start = Instant::now();
        while start.elapsed() < pause {
            if self.interrupted.load(Ordering::SeqCst) {
                return Err(AppError::new(ErrorCode::Cancelled, "interrupted"));
            }
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    fn decision<'a>(&self, loaded: &'a mut Loaded) -> AppResult<&'a mut dyn DecisionSession> {
        if !matches!(loaded.session, Session::Decision(_)) {
            loaded.session = Session::None;
            let session = self
                .load(loaded, |device| self.host.start_decision(device))
                .map_err(|error| self.unless_interrupted(error))?;
            loaded.session = Session::Decision(session);
        }
        match &mut loaded.session {
            Session::Decision(session) => Ok(&mut **session),
            _ => Err(not_loaded()),
        }
    }

    /// One more try with less memory. Never changes to the CPU by itself.
    fn load<T>(&self, loaded: &mut Loaded, start: impl Fn(Device) -> AppResult<T>) -> AppResult<T> {
        if loaded.without_gpu {
            return start(Device::Cpu);
        }
        if !loaded.low_memory {
            match start(Device::Gpu) {
                Err(error) if error.code == ErrorCode::GpuOutOfMemory => loaded.low_memory = true,
                result => return result,
            }
        }
        start(Device::GpuLowMemory)
    }

    fn lock(&self) -> MutexGuard<'_, Loaded> {
        self.loaded.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn together(session: &dyn DecisionSession, asked: &[Asked], limit: Duration) -> Vec<Answers> {
    let ask = |asked: &Asked| session.ask(asked.jpeg, asked.questions, limit);
    if let [alone] = asked {
        return vec![ask(alone)];
    }
    thread::scope(|scope| {
        let threads: Vec<_> = asked.iter().map(|asked| scope.spawn(|| ask(asked))).collect();
        let broken = |_| Err(AppError::new(ErrorCode::Internal, "an asking thread ended"));
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap_or_else(broken))
            .collect()
    })
}

fn not_loaded() -> AppError {
    AppError::new(ErrorCode::Internal, "the model is not loaded")
}
