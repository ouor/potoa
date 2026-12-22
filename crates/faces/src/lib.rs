//! YuNet finds faces, SFace describes them. Both run on the CPU.

use std::path::Path;

use ort::{environment::Environment, session::Session};
use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{DetectedFace, FaceAnalyzer, RgbImage},
};

pub struct FaceModels {
    _detector: Session,
    _recognizer: Session,
    _environment: Environment,
}

impl FaceModels {
    /// `runtime` is the full path of our `onnxruntime.dll`: a bare name could load
    /// another program's copy.
    pub fn load(runtime: &Path, detector: &Path, recognizer: &Path) -> AppResult<Self> {
        let environment = ort::init_from(runtime)
            .map_err(|_| AppError::new(ErrorCode::ModelMissing, "onnxruntime.dll did not load"))?
            .with_telemetry(false)
            .build()
            .map_err(|_| failed("environment"))?;
        let open = |model: &Path| {
            Session::builder(&environment)
                .and_then(|mut builder| builder.commit_from_file(model))
                .map_err(|_| failed("model file"))
        };
        Ok(Self {
            _detector: open(detector)?,
            _recognizer: open(recognizer)?,
            _environment: environment,
        })
    }
}

impl FaceAnalyzer for FaceModels {
    fn analyze(&self, _: &RgbImage) -> AppResult<Vec<DetectedFace>> {
        Err(AppError::not_implemented("faces.analyze"))
    }
}

fn failed(what: &str) -> AppError {
    AppError::new(ErrorCode::ModelFailed, format!("face models: {what}"))
}
