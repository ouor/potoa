//! Use cases of the app, without Tauri.
//!
//! Each module holds the data types and `impl Engine` methods of one area. The methods
//! are the contract with the UI: `src-tauri` exposes them one to one and the TypeScript
//! types are made from them. They may block, so callers use a worker thread.

mod apply;
pub mod copy;
mod draft;
pub mod events;
mod held;
mod import;
pub mod jobs;
pub mod library;
pub mod models;
pub mod people;
pub mod photos;
pub mod pictures;
pub mod review;
pub mod save;
pub mod search;
mod shown;
pub mod system;
pub mod tags;
#[cfg(test)]
mod testing;
pub mod trial;

use std::{path::PathBuf, sync::Arc};

use jiff::{Timestamp, civil::DateTime, tz::TimeZone};
use potoa_core::{
    AppResult,
    ports::{
        AssetStore, CopyFiles, FaceAnalyzer, FileSystem, MetadataTool, ModelHost, PhotoDecoder, PlaceLookup,
        Power,
    },
};
use potoa_store::{Store, StoreResult, Transaction, undo};

use crate::{
    jobs::{Models, Scheduler},
    shown::LastShown,
};

pub use events::{Event, EventSink};
pub use potoa_store::undo::{Change, ChangeKind};

/// The outside world, chosen by `src-tauri` or by a test.
#[derive(Clone)]
pub struct Ports {
    pub files: Arc<dyn FileSystem>,
    pub copies: Arc<dyn CopyFiles>,
    pub power: Arc<dyn Power>,
    pub metadata: Arc<dyn MetadataTool>,
    pub decoder: Arc<dyn PhotoDecoder>,
    pub models: Arc<dyn ModelHost>,
    pub assets: Arc<dyn AssetStore>,
    /// `None` while its files are missing; everything else still works (PRD EX-6).
    pub places: Option<Arc<dyn PlaceLookup>>,
    pub faces: Option<Arc<dyn FaceAnalyzer>>,
}

/// The time on the clock of this PC, which dates of photos are compared with.
pub(crate) fn now() -> DateTime {
    TimeZone::system().to_datetime(Timestamp::now())
}

/// What commands and background work both use.
pub(crate) struct Context {
    pub store: Arc<Store>,
    pub ports: Ports,
    pub events: Arc<dyn EventSink>,
    pub downloads: models::Downloads,
    pub save_preview: LastShown<save::Shown>,
    pub copy_preview: LastShown<copy::Shown>,
    /// Small pictures. May be deleted at any time.
    pub cache: PathBuf,
    pub pictures: pictures::Line,
    pub models: Models,
    pub unanalyzed: jobs::Unanalyzed,
}

pub struct Engine {
    pub(crate) context: Arc<Context>,
    pub(crate) jobs: Scheduler,
}

impl Engine {
    pub fn new(
        store: Arc<Store>,
        ports: Ports,
        events: Arc<dyn EventSink>,
        cache: PathBuf,
    ) -> AppResult<Self> {
        let models = Models::new(ports.models.clone());
        let context = Arc::new(Context {
            store,
            ports,
            events,
            downloads: models::Downloads::default(),
            save_preview: LastShown::default(),
            copy_preview: LastShown::default(),
            cache,
            pictures: pictures::Line::default(),
            models,
            unanalyzed: jobs::Unanalyzed::default(),
        });
        // First of all: until then a photo may exist only under its backup name, and a scan
        // would think it is gone.
        save::work::recover(&context)?;
        copy::work::recover(&context)?;
        let jobs = Scheduler::new(context.clone())?;
        Ok(Self { context, jobs })
    }

    fn read<T>(&self, f: impl FnOnce(&Transaction<'_>) -> StoreResult<T>) -> AppResult<T> {
        Ok(self.context.store.read(f)?)
    }

    /// For commands that change what the UI shows of the library. What a person decides here
    /// is recorded for `undo`, or goes through [`Self::change_for_good`].
    fn change<T>(&self, f: impl FnOnce(&Transaction<'_>) -> StoreResult<T>) -> AppResult<T> {
        let result = self.context.store.write(f)?;
        self.context.unanalyzed.forget();
        self.context.events.emit(Event::LibraryChanged);
        Ok(result)
    }

    /// For decisions that `undo` cannot take back. It must not take back the one before
    /// in their place.
    fn change_for_good<T>(&self, f: impl FnOnce(&Transaction<'_>) -> StoreResult<T>) -> AppResult<T> {
        self.change(|db| {
            let result = f(db)?;
            undo::forget(db)?;
            Ok(result)
        })
    }
}
