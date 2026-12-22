use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};

use potoa_core::{
    AppError, AppResult,
    ports::{DecisionSession, DecisionSettings, Device, DraftSession, ModelHost, Question, RawAnswer},
};

pub type Reply = AppResult<BTreeMap<String, RawAnswer>>;

/// Answers with the given replies in order, across restarts, and records what happened.
#[derive(Clone)]
pub struct FakeModels(Arc<Mutex<State>>);

struct State {
    replies: VecDeque<Reply>,
    asked: Vec<Vec<Question>>,
    starts: usize,
}

impl FakeModels {
    pub fn new(replies: impl IntoIterator<Item = Reply>) -> Self {
        Self(Arc::new(Mutex::new(State {
            replies: replies.into_iter().collect(),
            asked: Vec::new(),
            starts: 0,
        })))
    }

    pub fn asked(&self) -> Vec<Vec<Question>> {
        self.state().asked.clone()
    }

    pub fn starts(&self) -> usize {
        self.state().starts
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().expect("a test panicked while it used the fake")
    }
}

impl ModelHost for FakeModels {
    fn start_decision(&self, _: Device, _: DecisionSettings) -> AppResult<Box<dyn DecisionSession>> {
        self.state().starts += 1;
        Ok(Box::new(self.clone()))
    }

    fn start_draft(&self, _: Device) -> AppResult<Box<dyn DraftSession>> {
        Err(AppError::not_implemented("testkit.draft"))
    }
}

impl DecisionSession for FakeModels {
    fn ask(&mut self, _: &[u8], questions: &[Question], _: Duration) -> Reply {
        let mut state = self.state();
        state.asked.push(questions.to_vec());
        state.replies.pop_front().expect("the test gave enough replies")
    }
}
