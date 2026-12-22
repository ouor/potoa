//! YuNet finds faces, SFace describes them. Both run on the CPU.
//!
//! The numbers around the models follow OpenCV's `FaceDetectorYN` and `FaceRecognizerSF`:
//! the grouping scores were measured with those (SPIKE.md).

mod align;
mod detect;

use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use ort::{environment::Environment, session::Session, value::TensorRef};
use potoa_core::{
    AppError, AppResult, ErrorCode,
    faces::DIMENSIONS,
    ports::{AssetId, AssetStore, DetectedFace, FaceAnalyzer, FaceBox, RgbImage},
};

/// Smaller faces say too little about who it is.
const SMALLEST: f32 = 32.0;
/// More make single photos faster, but the PC is not ours alone.
const THREADS: usize = 4;

pub struct FaceModels {
    names: String,
    sessions: Mutex<Sessions>,
    _environment: Environment,
}

struct Sessions {
    detector: Session,
    recognizer: Session,
}

impl FaceModels {
    pub fn load(assets: &dyn AssetStore) -> AppResult<Self> {
        let path = |id: AssetId| -> AppResult<PathBuf> {
            let missing = || AppError::new(ErrorCode::ModelMissing, format!("{id:?}"));
            assets.path(id).ok_or_else(missing)
        };
        // With the full path, because a bare name could load another program's copy.
        let environment = ort::init_from(path(AssetId::OnnxRuntime)?)
            .map_err(|_| AppError::new(ErrorCode::ModelMissing, "onnxruntime.dll did not load"))?
            .with_telemetry(false)
            .build()
            .map_err(|_| failed("environment"))?;
        let open = |model: &Path| {
            Session::builder(&environment)
                .map_err(|_| failed("session"))?
                .with_intra_threads(THREADS)
                .map_err(|_| failed("threads"))?
                // Waiting threads would keep the cores busy between photos.
                .with_intra_op_spinning(false)
                .map_err(|_| failed("threads"))?
                .commit_from_file(model)
                .map_err(|_| failed("model file"))
        };
        Ok(Self {
            names: names(assets),
            sessions: Mutex::new(Sessions {
                detector: open(&path(AssetId::FaceDetector)?)?,
                recognizer: open(&path(AssetId::FaceRecognizer)?)?,
            }),
            _environment: environment,
        })
    }
}

/// "yunet-2026may+sface-2021dec"
fn names(assets: &dyn AssetStore) -> String {
    let list = assets.list();
    let models = [AssetId::FaceDetector, AssetId::FaceRecognizer];
    let infos = models
        .iter()
        .filter_map(|id| list.iter().find(|info| info.id == *id));
    let names: Vec<_> = infos
        .map(|info| format!("{}-{}", info.name.to_lowercase(), info.version))
        .collect();
    names.join("+")
}

impl FaceAnalyzer for FaceModels {
    fn models(&self) -> String {
        self.names.clone()
    }

    fn analyze(&self, photo: &RgbImage) -> AppResult<Vec<DetectedFace>> {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let (width, height) = (photo.width as f32, photo.height as f32);
        let mut faces = detect::faces(&mut sessions.detector, photo)?;
        faces.retain(|face| face.width.min(face.height) >= SMALLEST);
        faces
            .into_iter()
            .map(|face| {
                Ok(DetectedFace {
                    area: FaceBox {
                        left: face.left / width,
                        top: face.top / height,
                        width: face.width / width,
                        height: face.height / height,
                    },
                    score: face.score,
                    vector: describe(&mut sessions.recognizer, &align::crop(photo, &face.points))?,
                })
            })
            .collect()
    }
}

fn describe(recognizer: &mut Session, crop: &[f32]) -> AppResult<Box<[f32; DIMENSIONS]>> {
    let side = align::SIDE as i64;
    let input = TensorRef::from_array_view(([1, 3, side, side], crop)).map_err(|_| failed("face input"))?;
    let outputs = recognizer
        .run(ort::inputs!["data" => input])
        .map_err(|_| failed("recognizer"))?;
    let (_, values) = outputs["fc1"]
        .try_extract_tensor::<f32>()
        .map_err(|_| failed("recognizer output"))?;
    let mut vector: Box<[f32; DIMENSIONS]> = values
        .to_vec()
        .into_boxed_slice()
        .try_into()
        .map_err(|_| failed("face vector"))?;
    let length = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if !length.is_normal() {
        return Err(failed("face vector"));
    }
    vector.iter_mut().for_each(|value| *value /= length);
    Ok(vector)
}

pub(crate) fn failed(what: &str) -> AppError {
    AppError::new(ErrorCode::ModelFailed, format!("face models: {what}"))
}
