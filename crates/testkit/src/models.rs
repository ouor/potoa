use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    criteria::TagDefinition,
    ports::{DecisionSession, Device, DraftSession, Feedback, ModelHost, ModelIdentity, Question, RawAnswer},
    tag::TagKind,
};

pub type Reply = AppResult<BTreeMap<String, RawAnswer>>;

/// Answers with the given replies in order, across restarts, and records what happened.
/// After the last one every question gets a sure answer: yes, or the first option.
#[derive(Clone, Default)]
pub struct FakeModels(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    replies: VecDeque<Reply>,
    starts: VecDeque<AppResult<()>>,
    drafts: VecDeque<AppResult<TagDefinition>>,
    delay: Duration,
    /// 0 stands for 1.
    at_once: usize,
    asked: Vec<Vec<Question>>,
    feedback: Vec<Vec<Feedback>>,
    started: Vec<Device>,
    loaded: usize,
    most_loaded: usize,
    /// How often [`ModelHost::stop_now`] was called.
    stops: usize,
}

impl FakeModels {
    pub fn new(replies: impl IntoIterator<Item = Reply>) -> Self {
        let models = Self::default();
        models.state().replies.extend(replies);
        models
    }

    /// Results of the next starts. Later starts succeed.
    pub fn starts_with(self, results: impl IntoIterator<Item = AppResult<()>>) -> Self {
        self.state().starts.extend(results);
        self
    }

    /// Replies of the draft model, for drafts and revisions.
    pub fn drafts(self, replies: impl IntoIterator<Item = AppResult<TagDefinition>>) -> Self {
        self.state().drafts.extend(replies);
        self
    }

    /// How long each request takes.
    pub fn slow(self, delay: Duration) -> Self {
        self.state().delay = delay;
        self
    }

    /// How many photos to ask about at the same time. Which of them gets which reply is open.
    pub fn at_once(self, photos: usize) -> Self {
        self.state().at_once = photos;
        self
    }

    /// Adds replies while the engine runs.
    pub fn reply(&self, replies: impl IntoIterator<Item = Reply>) {
        self.state().replies.extend(replies);
    }

    pub fn asked(&self) -> Vec<Vec<Question>> {
        self.state().asked.clone()
    }

    pub fn feedback(&self) -> Vec<Vec<Feedback>> {
        self.state().feedback.clone()
    }

    /// The device of every start, also of the failed ones.
    pub fn started(&self) -> Vec<Device> {
        self.state().started.clone()
    }

    pub fn loaded(&self) -> usize {
        self.state().loaded
    }

    /// The most models that were loaded at the same time.
    pub fn most_loaded(&self) -> usize {
        self.state().most_loaded
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start(&self, device: Device) -> AppResult<Loaded> {
        let mut state = self.state();
        state.started.push(device);
        state.starts.pop_front().unwrap_or(Ok(()))?;
        state.loaded += 1;
        state.most_loaded = state.most_loaded.max(state.loaded);
        Ok(Loaded(self.clone()))
    }
}

impl ModelHost for FakeModels {
    fn decision_identity(&self) -> ModelIdentity {
        ModelIdentity {
            model: "fake".into(),
            runtime: "fake".into(),
            prompt_version: 1,
            image_side: 1024,
            alone_per_together: 0.86,
        }
    }

    fn start_decision(&self, device: Device) -> AppResult<Box<dyn DecisionSession>> {
        Ok(Box::new(self.start(device)?))
    }

    fn start_draft(&self, device: Device) -> AppResult<Box<dyn DraftSession>> {
        Ok(Box::new(self.start(device)?))
    }

    fn stop_now(&self) {
        self.state().stops += 1;
    }
}

struct Loaded(FakeModels);

impl Drop for Loaded {
    fn drop(&mut self) {
        self.0.state().loaded -= 1;
    }
}

impl DecisionSession for Loaded {
    fn at_once(&self) -> usize {
        self.0.state().at_once.max(1)
    }

    fn ask(&self, _: &[u8], questions: &[Question], _: Duration) -> Reply {
        let state = self.0.state();
        let (delay, stops) = (state.delay, state.stops);
        drop(state);
        let start = Instant::now();
        while start.elapsed() < delay {
            if self.0.state().stops > stops {
                return Err(AppError::new(ErrorCode::ModelFailed, "ended"));
            }
            std::thread::sleep(Duration::from_millis(2).min(delay));
        }
        let mut state = self.0.state();
        state.asked.push(questions.to_vec());
        state
            .replies
            .pop_front()
            .unwrap_or_else(|| Ok(sure_answers(questions)))
    }
}

impl DraftSession for Loaded {
    fn draft(&mut self, _: &str, _: Duration) -> AppResult<TagDefinition> {
        self.0
            .state()
            .drafts
            .pop_front()
            .expect("the test gave enough drafts")
    }

    fn revise(&mut self, _: &TagDefinition, feedback: &[Feedback], _: Duration) -> AppResult<TagDefinition> {
        let mut state = self.0.state();
        state.feedback.push(feedback.to_vec());
        state.drafts.pop_front().expect("the test gave enough drafts")
    }
}

/// Yes, or the first option, with 0.9.
pub fn sure_answers(questions: &[Question]) -> BTreeMap<String, RawAnswer> {
    let answer = |question: &Question| match question.kind {
        TagKind::YesNo => RawAnswer::Yes(0.9),
        TagKind::Choice => {
            let rest = 0.1 / question.options.len().max(2).saturating_sub(1) as f64;
            let options = question.options.iter().enumerate();
            RawAnswer::Choice(
                options
                    .map(|(index, (key, _))| (key.clone(), if index == 0 { 0.9 } else { rest }))
                    .collect(),
            )
        }
    };
    questions
        .iter()
        .map(|question| (question.key.clone(), answer(question)))
        .collect()
}
