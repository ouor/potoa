//! News for the UI. Events say what changed, not the new data: the UI asks again.

use potoa_core::ports::AssetId;
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::jobs::JobsOverview;

#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    /// At most four times a second, and at every change of step. Carries its data because
    /// the status bar shows it at once.
    Jobs { overview: JobsOverview },
    /// Photos, dates, tags or people changed. At most once a second during a job.
    LibraryChanged,
    Download {
        asset: AssetId,
        #[specta(type = Number)]
        received: u64,
    },
    /// Installed models changed.
    ModelsChanged,
    /// The user closed the window during a job. Ask, then call `quit` or do nothing.
    CloseRequested,
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: Event);
}
