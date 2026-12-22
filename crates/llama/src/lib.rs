//! llama-server as a child process, and its HTTP API.

mod decision;
mod draft;
mod server;

use std::{path::PathBuf, sync::Arc};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{AssetId, AssetStore, DecisionSession, Device, DraftSession, ModelHost, ModelIdentity},
};

use server::Running;

/// Raise when the shape of requests changes: old answers then count as outdated.
pub const PROMPT_VERSION: u32 = 1;

pub struct LlamaHost {
    /// Asked at every start, because models can be downloaded while the app runs.
    assets: Arc<dyn AssetStore>,
    running: Running,
}

impl LlamaHost {
    pub fn new(assets: Arc<dyn AssetStore>) -> Self {
        Self {
            assets,
            running: Running::default(),
        }
    }

    fn path(&self, id: AssetId) -> AppResult<PathBuf> {
        self.assets
            .path(id)
            .ok_or_else(|| AppError::new(ErrorCode::ModelMissing, format!("{id:?}")))
    }

    /// Name and pinned version, which stand for one exact file.
    fn version(&self, id: AssetId) -> String {
        let assets = self.assets.list();
        let info = assets.iter().find(|info| info.id == id);
        info.map_or_else(String::new, |info| format!("{} {}", info.name, info.version))
    }
}

impl ModelHost for LlamaHost {
    fn decision_identity(&self) -> ModelIdentity {
        ModelIdentity {
            model: format!(
                "{} + {}",
                self.version(AssetId::DecisionModel),
                self.version(AssetId::DecisionProjector)
            ),
            runtime: self.version(AssetId::LlamaServer),
            prompt_version: PROMPT_VERSION,
        }
    }

    fn start_decision(&self, device: Device) -> AppResult<Box<dyn DecisionSession>> {
        let program = self.path(AssetId::LlamaServer)?;
        let model = self.path(AssetId::DecisionModel)?;
        let projector = self.path(AssetId::DecisionProjector)?;
        Ok(Box::new(decision::Decision::start(
            &self.running,
            &program,
            &model,
            &projector,
            device,
        )?))
    }

    fn start_draft(&self, device: Device) -> AppResult<Box<dyn DraftSession>> {
        let program = self.path(AssetId::LlamaServer)?;
        let model = self.path(AssetId::DraftModel)?;
        Ok(Box::new(draft::Draft::start(
            &self.running,
            &program,
            &model,
            device,
        )?))
    }

    fn stop_now(&self) {
        self.running.end();
    }
}
