//! Use cases of the app, without Tauri.
//!
//! Each module holds the data types and `impl Engine` methods of one area. The methods
//! are the contract with the UI: `src-tauri` exposes them one to one and the TypeScript
//! types are made from them. They may block, so callers use a worker thread.

pub mod events;
pub mod jobs;
pub mod library;
pub mod models;
pub mod people;
pub mod photos;
pub mod pictures;
pub mod review;
pub mod save;
pub mod search;
pub mod system;
pub mod tags;
pub mod trial;

use std::{path::PathBuf, sync::Arc};

use potoa_core::ports::{
    AssetStore, FaceAnalyzer, FileSystem, MetadataTool, ModelHost, PhotoDecoder, PlaceLookup, Power,
};
use potoa_store::Store;

pub use events::{Event, EventSink};

/// The outside world, chosen by `src-tauri` or by a test.
#[derive(Clone)]
pub struct Ports {
    pub files: Arc<dyn FileSystem>,
    pub power: Arc<dyn Power>,
    pub metadata: Arc<dyn MetadataTool>,
    pub decoder: Arc<dyn PhotoDecoder>,
    pub models: Arc<dyn ModelHost>,
    pub assets: Arc<dyn AssetStore>,
    /// `None` while its files are missing; everything else still works (PRD EX-6).
    pub places: Option<Arc<dyn PlaceLookup>>,
    pub faces: Option<Arc<dyn FaceAnalyzer>>,
}

pub struct Engine {
    pub(crate) _store: Arc<Store>,
    pub(crate) _ports: Ports,
    pub(crate) _events: Arc<dyn EventSink>,
    /// Small pictures. May be deleted at any time.
    pub(crate) _cache: PathBuf,
}

impl Engine {
    pub fn new(store: Arc<Store>, ports: Ports, events: Arc<dyn EventSink>, cache: PathBuf) -> Self {
        Self {
            _store: store,
            _ports: ports,
            _events: events,
            _cache: cache,
        }
    }
}

/// One undoable step a person took. Shown in a toast with "취소".
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: ChangeKind,
    /// Photos, faces or groups that changed.
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Tags,
    People,
    Dates,
    Review,
    Merge,
    Split,
    PairAnswer,
}
