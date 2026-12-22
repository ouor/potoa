//! llama-server as a child process, and its HTTP API.

mod decision;
mod draft;
mod model;
mod server;

use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{AssetId, AssetStore, DecisionSession, Device, DraftSession, ModelHost, ModelIdentity},
};

use server::Running;

pub struct LlamaHost {
    /// Asked at every start, because models can be downloaded while the app runs.
    assets: Arc<dyn AssetStore>,
    running: Running,
    /// The files were compared with their hashes, which takes seconds.
    checked: AtomicBool,
}

impl LlamaHost {
    pub fn new(assets: Arc<dyn AssetStore>) -> Self {
        Self {
            assets,
            running: Running::default(),
            checked: AtomicBool::new(false),
        }
    }

    fn path(&self, id: AssetId) -> AppResult<PathBuf> {
        self.assets
            .path(id)
            .ok_or_else(|| AppError::new(ErrorCode::ModelMissing, format!("{id:?}")))
    }

    /// A model that does not open may have been damaged on the disk. Then it is removed, so
    /// that it can be downloaded again.
    fn explain(&self, error: AppError, models: &[AssetId]) -> AppError {
        let was_ended = self.running.was_ended();
        if error.code != ErrorCode::ModelFailed || was_ended || self.checked.swap(true, Ordering::Relaxed) {
            return error;
        }
        for id in models {
            match self.assets.remove_if_damaged(*id) {
                // The check failing says nothing about the model.
                Ok(false) | Err(_) => {}
                Ok(true) => return AppError::new(ErrorCode::ModelMissing, format!("{id:?} was damaged")),
            }
        }
        error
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
            prompt_version: model::PROMPT_VERSION,
            image_side: model::IMAGE_SIDE,
            alone_per_together: model::ALONE_PER_TOGETHER,
        }
    }

    fn start_decision(&self, device: Device) -> AppResult<Box<dyn DecisionSession>> {
        let program = self.path(AssetId::LlamaServer)?;
        let model = self.path(AssetId::DecisionModel)?;
        let projector = self.path(AssetId::DecisionProjector)?;
        let session = decision::Decision::start(&self.running, &program, &model, &projector, device);
        let models = [AssetId::DecisionModel, AssetId::DecisionProjector];
        Ok(Box::new(session.map_err(|error| self.explain(error, &models))?))
    }

    fn start_draft(&self, device: Device) -> AppResult<Box<dyn DraftSession>> {
        let program = self.path(AssetId::LlamaServer)?;
        let model = self.path(AssetId::DraftModel)?;
        let session = draft::Draft::start(&self.running, &program, &model, device);
        Ok(Box::new(
            session.map_err(|error| self.explain(error, &[AssetId::DraftModel]))?,
        ))
    }

    fn stop_now(&self) {
        self.running.end();
    }
}
