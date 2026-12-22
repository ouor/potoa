//! llama-server as a child process, and its HTTP API.

use std::sync::Arc;

use potoa_core::{
    AppError, AppResult,
    ports::{AssetStore, DecisionSession, DecisionSettings, Device, DraftSession, ModelHost},
};

/// Raise when the shape of requests changes: old answers then count as outdated.
pub const PROMPT_VERSION: u32 = 1;

pub struct LlamaHost {
    /// Asked at every start, because models can be downloaded while the app runs.
    _assets: Arc<dyn AssetStore>,
}

impl LlamaHost {
    pub fn new(assets: Arc<dyn AssetStore>) -> Self {
        Self { _assets: assets }
    }
}

impl ModelHost for LlamaHost {
    fn start_decision(&self, _: Device, _: DecisionSettings) -> AppResult<Box<dyn DecisionSession>> {
        Err(AppError::not_implemented("llama.start_decision"))
    }

    fn start_draft(&self, _: Device) -> AppResult<Box<dyn DraftSession>> {
        Err(AppError::not_implemented("llama.start_draft"))
    }
}
