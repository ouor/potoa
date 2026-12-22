//! Builds the engine with the real adapters.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use potoa_assets::Assets;
use potoa_core::{
    AppError, AppResult, ErrorCode,
    ports::{AssetId, AssetStore, FaceAnalyzer, PlaceLookup},
};
use potoa_engine::{Engine, Event, EventSink, Ports};
use potoa_exiftool::ExifTool;
use potoa_faces::FaceModels;
use potoa_geo::Places;
use potoa_llama::LlamaHost;
use potoa_media::Decoder;
use potoa_platform::{WindowsFiles, WindowsPower};
use potoa_store::Store;
use tauri::{AppHandle, Manager};
use tauri_specta::Event as _;

use crate::{commands::AppEvent, log};

/// The folder that an environment variable names. Release builds ignore all of them, and
/// `tools/release.ps1` checks that their names are not even in the program.
fn dev_folder(variable: &str) -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os(variable).map(PathBuf::from)
    } else {
        None
    }
}

/// `POTOA_DEV_DATA`: another data folder for a second app that runs beside the first one,
/// for tests.
pub fn dev_data() -> Option<PathBuf> {
    dev_folder("POTOA_DEV_DATA")
}

/// Debug builds take the `test` folder of the repository as the first photo folder, without
/// a dialog. `POTOA_DEV_PHOTOS` names another one.
pub fn dev_photos() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let folder = dev_folder("POTOA_DEV_PHOTOS")
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name("test"));
    folder.is_dir().then_some(folder)
}

pub struct Folders {
    /// Database, cache, logs and browser profile.
    pub data: PathBuf,
    /// Programs and small models of the installer.
    bundled: PathBuf,
    /// Models the user downloaded.
    downloaded: PathBuf,
}

impl Folders {
    /// A debug build keeps everything in `.local` of the repository, away from an
    /// installed app. `POTOA_DEV_ASSETS` lets another checkout share the programs and
    /// models, but never the data.
    pub fn of(app: &AppHandle) -> tauri::Result<Self> {
        let folders = if cfg!(debug_assertions) {
            let local = Path::new(env!("CARGO_MANIFEST_DIR")).with_file_name(".local");
            let assets = dev_folder("POTOA_DEV_ASSETS").unwrap_or_else(|| local.clone());
            Self {
                data: dev_data().unwrap_or_else(|| local.join("dev-data")),
                bundled: assets.clone(),
                downloaded: assets,
            }
        } else {
            let data = app.path().app_local_data_dir()?;
            Self {
                bundled: app.path().resource_dir()?,
                downloaded: data.clone(),
                data,
            }
        };
        fs::create_dir_all(&folders.data)?;
        Ok(folders)
    }
}

pub struct Backend {
    /// The error when the database could not be opened. Every command then returns it,
    /// and the UI offers the backup.
    engine: AppResult<Arc<Engine>>,
    pub database: PathBuf,
    pub logs: PathBuf,
}

impl Backend {
    pub fn start(app: &AppHandle, folders: &Folders) -> Self {
        let database = folders.data.join("potoa.db");
        let engine = build(app, folders, &database).map(Arc::new);
        if let Err(error) = &engine {
            tracing::error!(%error, "engine did not start");
        }
        if let Ok(engine) = engine.clone() {
            std::thread::spawn(move || {
                if let Err(error) = engine.back_up() {
                    tracing::warn!(%error, "no backup today");
                }
                if let Err(error) = engine.look_for_changes() {
                    tracing::warn!(%error, "no look for changes");
                }
            });
        }
        Self {
            engine,
            database,
            logs: log::folder(&folders.data),
        }
    }

    pub fn engine(&self) -> AppResult<Arc<Engine>> {
        self.engine.clone()
    }

    pub fn is_working(&self) -> bool {
        self.engine()
            .and_then(|engine| engine.get_jobs())
            .is_ok_and(|overview| overview.is_working())
    }
}

struct Emitter(AppHandle);

impl EventSink for Emitter {
    fn emit(&self, event: Event) {
        if let Err(error) = AppEvent(event).emit(&self.0) {
            tracing::warn!(%error, "event was not delivered");
        }
    }
}

fn build(app: &AppHandle, folders: &Folders, database: &Path) -> AppResult<Engine> {
    let store = Arc::new(Store::open(database).map_err(AppError::from)?);
    let assets = Arc::new(Assets::new(&folders.bundled, &folders.downloaded)?);
    let metadata = Arc::new(ExifTool::new(assets.clone()));
    let ports = Ports {
        files: Arc::new(WindowsFiles),
        copies: Arc::new(WindowsFiles),
        power: Arc::new(WindowsPower),
        metadata: metadata.clone(),
        decoder: Arc::new(Decoder::new(potoa_media::heic_decoders(), metadata)),
        models: Arc::new(LlamaHost::new(assets.clone())),
        places: optional("places", places(&*assets)),
        faces: optional("faces", faces(&*assets)),
        assets,
    };
    Engine::new(
        store,
        ports,
        Arc::new(Emitter(app.clone())),
        folders.data.join("cache"),
    )
}

fn places(assets: &dyn AssetStore) -> AppResult<Arc<dyn PlaceLookup>> {
    Ok(Arc::new(Places::open(&installed(assets, AssetId::PlaceData)?)?))
}

fn faces(assets: &dyn AssetStore) -> AppResult<Arc<dyn FaceAnalyzer>> {
    Ok(Arc::new(FaceModels::load(assets)?))
}

fn installed(assets: &dyn AssetStore, id: AssetId) -> AppResult<PathBuf> {
    assets
        .path(id)
        .ok_or_else(|| AppError::new(ErrorCode::ModelMissing, format!("{id:?}")))
}

fn optional<T>(what: &str, part: AppResult<T>) -> Option<T> {
    part.inspect_err(|error| tracing::warn!(%error, what, "not available"))
        .ok()
}
