//! The one loaded model, and what happens when it does not answer (PRD RUN-9, EX-14 to 16).

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{DecisionSession, Device, DraftSession, ModelHost, Question, RawAnswer},
};

const GPU_LIMIT: Duration = Duration::from_secs(60);
const CPU_LIMIT: Duration = Duration::from_secs(600);

/// Long side of the photo in pixels. It changes answers, so it is stored with them.
pub(crate) const IMAGE_SIDE: u32 = 1024;

pub(crate) struct Models {
    host: Arc<dyn ModelHost>,
    /// Used by the AI lane only, so nobody waits for this lock during a request.
    loaded: Mutex<Loaded>,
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

/// An error next to this means that the model itself cannot go on.
pub(crate) enum Reply {
    Answers {
        answers: BTreeMap<String, RawAnswer>,
        /// `None` when it took more than one try, which says nothing about the speed.
        took: Option<Duration>,
    },
    /// Only this photo failed, after all tries.
    Failed(ErrorCode),
}

impl Models {
    pub fn new(host: Arc<dyn ModelHost>) -> Self {
        Self {
            host,
            loaded: Mutex::default(),
        }
    }

    /// Chosen by the job that starts. Drafts use what the last job used.
    pub fn use_gpu(&self, allowed: bool) {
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

    /// Asks again after an error, and once more after a restart.
    pub fn ask(&self, jpeg: &[u8], questions: &[Question]) -> AppResult<Reply> {
        const TRIES: usize = 3;
        let mut loaded = self.lock();
        let mut failures = 0;
        loop {
            let limit = loaded.limit();
            let session = self.decision(&mut loaded)?;
            let start = Instant::now();
            match session.ask(jpeg, questions, limit) {
                Ok(answers) => {
                    let took = (failures == 0).then(|| start.elapsed());
                    return Ok(Reply::Answers { answers, took });
                }
                Err(error) if error.code == ErrorCode::GpuOutOfMemory => {
                    loaded.session = Session::None;
                    if loaded.low_memory {
                        return Err(error);
                    }
                    loaded.low_memory = true;
                }
                Err(error) => {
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
    pub fn draft<T>(
        &self,
        work: impl FnOnce(&mut dyn DraftSession, Duration) -> AppResult<T>,
    ) -> AppResult<T> {
        let mut loaded = self.lock();
        if !matches!(loaded.session, Session::Draft(_)) {
            loaded.session = Session::None;
            let session = self.load(&mut loaded, |device| self.host.start_draft(device))?;
            loaded.session = Session::Draft(session);
        }
        let limit = loaded.limit();
        match &mut loaded.session {
            Session::Draft(session) => work(&mut **session, limit),
            _ => Err(not_loaded()),
        }
    }

    fn decision<'a>(&self, loaded: &'a mut Loaded) -> AppResult<&'a mut dyn DecisionSession> {
        if !matches!(loaded.session, Session::Decision(_)) {
            loaded.session = Session::None;
            let session = self.load(loaded, |device| self.host.start_decision(device))?;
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

fn not_loaded() -> AppError {
    AppError::new(ErrorCode::Internal, "the model is not loaded")
}
