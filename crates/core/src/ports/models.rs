use std::{collections::BTreeMap, time::Duration};

use crate::{
    AppResult,
    builtin::{BuiltinTag, BuiltinValue},
    criteria::TagDefinition,
    tag::TagKind,
};

/// Model settings that change answers. Every answer is stored with them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DecisionSettings {
    /// Long side of the photo in pixels.
    pub image_side: u32,
}

impl Default for DecisionSettings {
    fn default() -> Self {
        Self { image_side: 1024 }
    }
}

/// One tag revision in the model's words. Keys are ours and come back in the answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub key: String,
    pub kind: TagKind,
    pub instructions: String,
    /// Value key to criterion, in order. A yes/no question may have none.
    pub options: Vec<(String, String)>,
}

impl From<&BuiltinTag> for Question {
    fn from(tag: &BuiltinTag) -> Self {
        let option = |value: &BuiltinValue| Some((value.key.to_owned(), value.criterion?.to_owned()));
        Self {
            key: tag.key.to_owned(),
            kind: tag.kind,
            instructions: tag.question.to_owned(),
            options: tag.values.iter().filter_map(option).collect(),
        }
    }
}

/// Uncalibrated for our photos, so it is stored and never shown as a promise.
#[derive(Debug, Clone, PartialEq)]
pub enum RawAnswer {
    Yes(f64),
    Choice(BTreeMap<String, f64>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Gpu,
    /// Fewer layers on the GPU, for the one retry after running out of memory.
    GpuLowMemory,
    Cpu,
}

/// A loaded model. Dropping it ends the process and frees the GPU.
pub trait DecisionSession: Send {
    /// Questions of one request influence each other. Callers send either exactly
    /// [`crate::builtin::TAGS`] in order, or a single question.
    ///
    /// `Err(ModelTimeout)` leaves the session usable for a retry.
    fn ask(
        &mut self,
        jpeg: &[u8],
        questions: &[Question],
        timeout: Duration,
    ) -> AppResult<BTreeMap<String, RawAnswer>>;
}

pub trait DraftSession: Send {
    fn draft(&mut self, request: &str, timeout: Duration) -> AppResult<TagDefinition>;
    /// A better question, given the answers a person marked right and wrong.
    fn revise(
        &mut self,
        definition: &TagDefinition,
        feedback: &[Feedback],
        timeout: Duration,
    ) -> AppResult<TagDefinition>;
}

/// One photo the user decided about.
#[derive(Debug, Clone, PartialEq)]
pub struct Feedback {
    pub model_answer: String,
    pub human_answer: String,
}

/// Which model answers. A change makes old answers outdated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelIdentity {
    /// Names and pinned versions, which stand for exact files.
    pub model: String,
    pub runtime: String,
    /// Raised when the shape of requests changes.
    pub prompt_version: u32,
}

/// Starts models. The engine's AI lane owns the only session, so there is never more
/// than one model on the GPU.
pub trait ModelHost: Send + Sync {
    fn decision_identity(&self) -> ModelIdentity;
    /// Returns after the warm-up request, which can take 20 seconds and more.
    fn start_decision(
        &self,
        device: Device,
        settings: DecisionSettings,
    ) -> AppResult<Box<dyn DecisionSession>>;
    fn start_draft(&self, device: Device) -> AppResult<Box<dyn DraftSession>>;
}
