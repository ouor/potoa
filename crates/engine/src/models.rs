//! Model files (PRD SET-1, SET-2).

use std::{
    cell::Cell,
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, AppResult, DiskShortage, ErrorCode,
    ports::{AssetId, AssetInfo},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::{Context, Engine, Event};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub info: AssetInfo,
    pub state: ModelState,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ModelState {
    Missing,
    Downloading {
        #[specta(type = Number)]
        received: u64,
    },
    /// Partly there. Downloading again continues.
    Stopped {
        #[specta(type = Number)]
        received: u64,
        /// `DownloadFailed`, `DiskFull`, `ChecksumMismatch`, or `None` when cancelled.
        problem: Option<ErrorCode>,
        /// For `DiskFull`: what is missing now for all downloads that stopped because of it.
        shortage: Option<DiskShortage>,
    },
    Ready,
}

/// The downloads of this start. What is on the disk is not repeated here.
#[derive(Default)]
pub(crate) struct Downloads {
    state: Mutex<State>,
    cancelled: AtomicBool,
}

#[derive(Default)]
struct State {
    /// A thread is working on the queue.
    running: bool,
    current: Option<(AssetId, u64)>,
    queue: VecDeque<AssetId>,
    problems: HashMap<AssetId, ErrorCode>,
}

impl Downloads {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next one, or the end of the thread.
    fn next(&self, received: impl Fn(AssetId) -> u64) -> Option<AssetId> {
        let mut state = self.lock();
        state.current = state.queue.pop_front().map(|id| (id, received(id)));
        state.running = state.current.is_some();
        self.cancelled.store(false, Ordering::Relaxed);
        state.current.map(|(id, _)| id)
    }
}

impl Engine {
    /// Only what the user has to download.
    pub fn list_models(&self) -> AppResult<Vec<Model>> {
        let assets = &self.context.ports.assets;
        let models = self.downloadable();
        let downloads = self.context.downloads.lock();
        let left = models
            .iter()
            .filter(|info| downloads.problems.get(&info.id) == Some(&ErrorCode::DiskFull))
            .map(|info| info.bytes.saturating_sub(assets.received(info.id)))
            .sum();
        let shortage = if left > 0 { self.shortage(left)? } else { None };
        let state = |id| {
            let received = assets.received(id);
            let problem = downloads.problems.get(&id).copied();
            match downloads.current {
                _ if assets.path(id).is_some() => ModelState::Ready,
                Some((current, received)) if current == id => ModelState::Downloading { received },
                _ if downloads.queue.contains(&id) => ModelState::Downloading { received },
                _ if received > 0 || problem.is_some() => ModelState::Stopped {
                    received,
                    problem,
                    shortage: shortage.clone().filter(|_| problem == Some(ErrorCode::DiskFull)),
                },
                _ => ModelState::Missing,
            }
        };
        Ok(models
            .into_iter()
            .map(|info| Model {
                state: state(info.id),
                info,
            })
            .collect())
    }

    /// Call only after the user agreed to the licenses on screen. This is the only thing
    /// in the app that uses the internet. Returns at once; `Download` and `ModelsChanged`
    /// tell the rest. `DiskFull` when there is no room for all of them.
    pub fn download_models(&self, models: Vec<AssetId>) -> AppResult<()> {
        let context = &self.context;
        let assets = &context.ports.assets;
        let known = self.downloadable();
        let mut needed = 0;
        let mut wanted = Vec::new();
        for id in models {
            let info = known.iter().find(|info| info.id == id);
            let info = info.ok_or_else(|| AppError::invalid("models", "not a download"))?;
            if assets.path(id).is_none() && !wanted.contains(&id) {
                needed += info.bytes.saturating_sub(assets.received(id));
                wanted.push(id);
            }
        }
        if wanted.is_empty() {
            return Ok(());
        }
        if let Some(shortage) = self.shortage(needed)? {
            return Err(AppError::disk_full(shortage, "models"));
        }

        let mut state = context.downloads.lock();
        for id in wanted {
            let current = state.current.is_some_and(|(current, _)| current == id)
                && !context.downloads.cancelled.load(Ordering::Relaxed);
            if !current && !state.queue.contains(&id) {
                state.problems.remove(&id);
                state.queue.push_back(id);
            }
        }
        if !state.running {
            state.running = true;
            let context = context.clone();
            thread::spawn(move || work(&context));
        }
        Ok(())
    }

    /// What has arrived stays, and the next download continues it.
    pub fn cancel_downloads(&self) -> AppResult<()> {
        let mut state = self.context.downloads.lock();
        state.queue.clear();
        self.context.downloads.cancelled.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Finds out from its size and hash which model the file is. `ChecksumMismatch` when
    /// it is none of them. Copies gigabytes, so it can take a minute.
    pub fn import_model(&self, file: PathBuf) -> AppResult<AssetId> {
        let context = &self.context;
        let size = context.ports.files.stat(&file)?.size;
        let fitting = self.downloadable().into_iter().filter(|info| info.bytes == size);
        for info in fitting {
            match context.ports.assets.import(info.id, file.clone()) {
                Err(error) if error.code == ErrorCode::ChecksumMismatch => {}
                Err(error) => return Err(error),
                Ok(()) => {
                    context.downloads.lock().problems.remove(&info.id);
                    context.events.emit(Event::ModelsChanged);
                    return Ok(info.id);
                }
            }
        }
        Err(AppError::new(
            ErrorCode::ChecksumMismatch,
            "not one of the models",
        ))
    }

    /// What the drive of the models lacks for so many bytes more.
    fn shortage(&self, needed: u64) -> AppResult<Option<DiskShortage>> {
        let folder = self.context.ports.assets.folder();
        // It may not be there before the first download.
        let existing = folder.ancestors().find(|folder| folder.is_dir());
        let free = self.context.ports.files.free_space(existing.unwrap_or(folder))?;
        Ok((needed > free).then(|| DiskShortage::at(folder, Some(needed - free))))
    }

    fn downloadable(&self) -> Vec<AssetInfo> {
        let mut assets = self.context.ports.assets.list();
        assets.retain(|info| info.downloaded);
        assets
    }
}

/// Downloads the queue one by one on its own thread.
fn work(context: &Context) {
    let (assets, downloads) = (&context.ports.assets, &context.downloads);
    // Sleeping breaks the connection. Without the guard it only takes longer.
    let _awake = context.ports.power.stay_awake().ok();
    while let Some(id) = downloads.next(|id| assets.received(id)) {
        context.events.emit(Event::ModelsChanged);
        let told = Cell::new(None::<Instant>);
        let progress = |received| {
            if told.get().is_none_or(|at| at.elapsed() >= BETWEEN_EVENTS) {
                told.set(Some(Instant::now()));
                downloads.lock().current = Some((id, received));
                context.events.emit(Event::Download { asset: id, received });
            }
        };
        let result = assets.download(id, &progress, &downloads.cancelled);
        let mut state = downloads.lock();
        if let Err(error) = result
            && error.code != ErrorCode::Cancelled
        {
            tracing::warn!(?id, code = ?error.code, detail = error.detail, "download failed");
            state.problems.insert(id, error.code);
            // These would stop the others too.
            if matches!(error.code, ErrorCode::DownloadFailed | ErrorCode::DiskFull) {
                let others: Vec<_> = state.queue.drain(..).collect();
                state
                    .problems
                    .extend(others.into_iter().map(|id| (id, error.code)));
            }
        }
        state.current = None;
        drop(state);
        context.events.emit(Event::ModelsChanged);
    }
}

const BETWEEN_EVENTS: Duration = Duration::from_millis(250);

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

    use std::{
        path::Path,
        sync::{Arc, Condvar},
    };

    use potoa_core::ports::AssetStore;

    use super::*;
    use crate::testing;

    const MODELS: [AssetId; 2] = [AssetId::DecisionModel, AssetId::DraftModel];

    /// Downloads wait until the test opens the gate.
    struct Gated {
        folder: PathBuf,
        done: Mutex<Vec<AssetId>>,
        open: Mutex<bool>,
        opened: Condvar,
        problem: Option<ErrorCode>,
        bytes: u64,
    }

    impl AssetStore for Gated {
        fn list(&self) -> Vec<AssetInfo> {
            let info = |id, downloaded| AssetInfo {
                id,
                name: String::new(),
                version: String::new(),
                source: String::new(),
                license: String::new(),
                bytes: self.bytes,
                downloaded,
            };
            vec![
                info(AssetId::ExifTool, false),
                info(MODELS[0], true),
                info(MODELS[1], true),
            ]
        }
        fn path(&self, id: AssetId) -> Option<PathBuf> {
            self.done.lock().unwrap().contains(&id).then(PathBuf::new)
        }
        fn folder(&self) -> &Path {
            &self.folder
        }
        fn remove_if_damaged(&self, _: AssetId) -> AppResult<bool> {
            Ok(false)
        }

        fn received(&self, _: AssetId) -> u64 {
            0
        }
        fn download(&self, id: AssetId, progress: &dyn Fn(u64), cancelled: &AtomicBool) -> AppResult<()> {
            progress(5);
            let open = self.open.lock().unwrap();
            drop(self.opened.wait_while(open, |open| !*open).unwrap());
            if cancelled.load(Ordering::Relaxed) {
                return Err(AppError::new(ErrorCode::Cancelled, "test"));
            }
            if let Some(code) = self.problem {
                return Err(AppError::new(code, "test"));
            }
            self.done.lock().unwrap().push(id);
            Ok(())
        }
        fn import(&self, id: AssetId, _: PathBuf) -> AppResult<()> {
            if id != MODELS[1] {
                return Err(AppError::new(ErrorCode::ChecksumMismatch, "test"));
            }
            self.done.lock().unwrap().push(id);
            Ok(())
        }
    }

    struct Test {
        engine: Engine,
        assets: Arc<Gated>,
        folder: tempfile::TempDir,
    }

    fn start(problem: Option<ErrorCode>) -> Test {
        start_with(problem, 10)
    }

    fn start_with(problem: Option<ErrorCode>, bytes: u64) -> Test {
        let folder = tempfile::tempdir().unwrap();
        let assets = Arc::new(Gated {
            folder: folder.path().join("models"),
            done: Mutex::default(),
            open: Mutex::new(false),
            opened: Condvar::new(),
            problem,
            bytes,
        });
        let mut ports = testing::ports();
        ports.assets = assets.clone();
        Test {
            engine: testing::engine(folder.path(), ports),
            assets,
            folder,
        }
    }

    impl Test {
        fn states(&self) -> Vec<ModelState> {
            let models = self.engine.list_models().unwrap();
            models.into_iter().map(|model| model.state).collect()
        }

        fn finish(&self) {
            *self.assets.open.lock().unwrap() = true;
            self.assets.opened.notify_all();
            while self.engine.context.downloads.lock().running {
                thread::sleep(Duration::from_millis(5));
            }
        }

        fn wait_for_the_first(&self) {
            while self.states()[0] != (ModelState::Downloading { received: 5 }) {
                thread::sleep(Duration::from_millis(5));
            }
        }
    }

    #[test]
    fn a_download_leaves_the_last_decision_to_undo() {
        for problem in [None, Some(ErrorCode::DownloadFailed)] {
            let test = start(problem);
            test.engine.create_person("첫째".into()).unwrap();
            let decision = test.engine.get_last_change().unwrap();
            test.engine.download_models(MODELS.to_vec()).unwrap();
            test.finish();
            assert_eq!(test.engine.get_last_change().unwrap(), decision);
            test.engine.undo(None).unwrap();
            assert_eq!(test.engine.get_people().unwrap().people, []);
        }
    }

    #[test]
    fn models_are_downloaded_one_after_another() {
        let test = start(None);
        assert_eq!(test.states(), [ModelState::Missing, ModelState::Missing]);
        test.engine.download_models(MODELS.to_vec()).unwrap();
        test.wait_for_the_first();
        assert_eq!(test.states()[1], ModelState::Downloading { received: 0 });
        // Asking twice changes nothing.
        test.engine.download_models(MODELS.to_vec()).unwrap();
        test.finish();
        assert_eq!(test.states(), [ModelState::Ready, ModelState::Ready]);
        assert_eq!(*test.assets.done.lock().unwrap(), MODELS);
    }

    #[test]
    fn a_problem_stops_the_queue_and_cancelling_is_no_problem() {
        let test = start(Some(ErrorCode::DownloadFailed));
        test.engine.download_models(MODELS.to_vec()).unwrap();
        test.finish();
        let failed = ModelState::Stopped {
            received: 0,
            problem: Some(ErrorCode::DownloadFailed),
            shortage: None,
        };
        assert_eq!(test.states(), [failed.clone(), failed]);

        *test.assets.open.lock().unwrap() = false;
        test.engine.download_models(MODELS.to_vec()).unwrap();
        test.wait_for_the_first();
        test.engine.cancel_downloads().unwrap();
        test.finish();
        assert_eq!(test.states(), [ModelState::Missing, ModelState::Missing]);
    }

    #[test]
    fn missing_room_is_told() {
        const PIB: u64 = 1 << 50;
        let test = start_with(None, PIB);
        let error = test.engine.download_models(MODELS.to_vec()).unwrap_err();
        assert_eq!(error.code, ErrorCode::DiskFull);
        let shortage = error.shortage.unwrap();
        assert!(shortage.drive.is_some());
        assert!((PIB..2 * PIB).contains(&shortage.missing.unwrap()));
        assert_eq!(test.states()[0], ModelState::Missing);
    }

    #[test]
    fn files_are_recognized() {
        let test = start(None);
        let file = test.folder.path().join("model");
        let import = || test.engine.import_model(file.clone());
        std::fs::write(&file, "short").unwrap();
        assert_eq!(import().unwrap_err().code, ErrorCode::ChecksumMismatch);
        std::fs::write(&file, "ten bytes!").unwrap();
        assert_eq!(import().unwrap(), MODELS[1]);
        assert_eq!(test.states()[1], ModelState::Ready);
        let error = test.engine.download_models(vec![AssetId::ExifTool]).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
    }
}
