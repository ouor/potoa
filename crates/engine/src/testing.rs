//! An engine on a real folder with the real file tools, for tests inside this crate.
#![allow(clippy::unwrap_used)]

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use potoa_assets::Assets;
use potoa_exiftool::ExifTool;
use potoa_media::{Decoder, heic_decoders};
use potoa_platform::{WindowsFiles, WindowsPower};
use potoa_store::Store;
use potoa_testkit::FakeModels;

use crate::{Engine, Event, EventSink, Ports};

struct Silence;

impl EventSink for Silence {
    fn emit(&self, _: Event) {}
}

/// Where the development programs are. Only tests that are ignored by default need them.
pub fn dev_assets() -> PathBuf {
    std::env::var_os("POTOA_DEV_ASSETS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local"),
        PathBuf::from,
    )
}

pub fn ports() -> Ports {
    let assets = Arc::new(Assets::new(&dev_assets(), &dev_assets()).unwrap());
    let metadata = Arc::new(ExifTool::new(assets.clone()));
    Ports {
        files: Arc::new(WindowsFiles),
        copies: Arc::new(WindowsFiles),
        power: Arc::new(WindowsPower),
        decoder: Arc::new(Decoder::new(heic_decoders(), metadata.clone())),
        metadata,
        models: Arc::new(FakeModels::new([])),
        assets,
        places: None,
        faces: None,
    }
}

/// Opened again in the same folder, it is the next start of the app.
pub fn engine(folder: &Path, ports: Ports) -> Engine {
    let store = Arc::new(Store::open(&folder.join("test.db")).unwrap());
    Engine::new(store, ports, Arc::new(Silence), folder.join("cache")).unwrap()
}
