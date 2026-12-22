//! Finds faces in photos nobody has looked at, then groups them (PRD PPL-1).

use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    faces::{GroupingScores, group},
    ids::{JobId, PhotoId},
    ports::{DetectedFace, FaceAnalyzer},
};
use potoa_store::{
    analysis::{self as rows, QueuedPhoto, Setup, Stage},
    faces,
};

use super::{
    Position, Progress, Step, Work,
    photo::{Look, Skipped, Suspects, look, position},
    speed::Speed,
};
use crate::Context;

/// Long side of the photo in which faces are searched.
const IMAGE_SIDE: u32 = 1280;
/// Most of the time goes into decoding, and each big photo needs over 100 MB meanwhile.
const PHOTOS_AT_ONCE: usize = 3;

pub(crate) struct FindFaces {
    context: Arc<Context>,
    job: JobId,
    queue: VecDeque<QueuedPhoto>,
    skipped: Skipped,
    speed: Speed,
    suspects: Suspects<(PhotoId, ErrorCode)>,
    insisted: bool,
}

impl FindFaces {
    pub fn open(context: Arc<Context>, job: JobId, insisted: bool) -> AppResult<Self> {
        let (queue, speed) = context.store.read(|db| {
            let setup = context.ports.faces.as_deref().map(setup);
            let known = setup.map(|setup| rows::find_setup(db, &setup)).transpose()?;
            let speed = known.flatten().map(|setup| rows::speed(db, setup)).transpose()?;
            Ok((faces::not_scanned(db)?, speed.flatten()))
        })?;
        Ok(Self {
            context,
            job,
            queue: queue.into(),
            skipped: Skipped::new(insisted),
            speed: Speed::new(speed),
            suspects: Suspects::new(),
            insisted,
        })
    }

    fn models(&self) -> AppResult<Arc<dyn FaceAnalyzer>> {
        let missing = || AppError::new(ErrorCode::ModelMissing, "face models");
        self.context.ports.faces.clone().ok_or_else(missing)
    }

    fn look_at(&mut self, photos: &[QueuedPhoto]) -> AppResult<()> {
        let models = self.models()?;
        let context = &self.context;
        let start = Instant::now();
        let results: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = photos
                .iter()
                .map(|photo| scope.spawn(|| find(context, &*models, photo.photo)))
                .collect();
            let broken = |_| Err(AppError::new(ErrorCode::Internal, "a face thread ended"));
            threads
                .into_iter()
                .map(|thread| thread.join().unwrap_or_else(broken))
                .collect()
        });
        let took = start.elapsed();
        for (photo, found) in photos.iter().zip(results) {
            self.store(photo.photo, found?, took / photos.len() as u32)?;
            self.queue.pop_front();
        }
        Ok(())
    }

    fn store(&mut self, photo: PhotoId, found: Found, took: Duration) -> AppResult<()> {
        if !matches!(found, Found::NotNow(_)) {
            self.skipped.in_reach();
        }
        match found {
            Found::Faces(faces) => {
                for (photo, code) in self.suspects.acquit_model() {
                    self.store_scan(photo, &[], Some((Stage::Faces, code)))?;
                }
                self.speed.add(took);
                self.store_scan(photo, &faces, None)
            }
            Found::NotNow(code) => self.skipped.add(photo, code),
            Found::Broken(code) => self.store_scan(photo, &[], Some((Stage::Decode, code))),
            Found::Failed(code) => self.suspects.add((photo, code), code),
        }
    }

    fn store_scan(
        &self,
        photo: PhotoId,
        faces: &[DetectedFace],
        problem: Option<(Stage, ErrorCode)>,
    ) -> AppResult<()> {
        let speed = self.speed.measured();
        let setup = setup(&*self.models()?);
        Ok(self.context.store.write(|db| {
            let setup = rows::add_setup(db, &setup)?;
            if !faces::store_scan(db, self.job, photo, setup, faces)? {
                return Ok(());
            }
            if let Some(ms) = speed {
                rows::set_speed(db, setup, ms)?;
            }
            match problem {
                Some((stage, code)) => rows::report_problem(db, photo, stage, code),
                None => Ok(()),
            }
        })?)
    }

    fn group(&self) -> AppResult<Step> {
        let store = &self.context.store;
        let free = store.read(faces::free_faces)?;
        // Can take a minute in a big library, so outside of any transaction.
        let groups = group(free.faces.clone(), &free.apart, GroupingScores::default().join);
        let stored = store.write(|db| faces::put_groups(db, &free, groups))?;
        Ok(if stored { Step::Finished } else { Step::More })
    }
}

impl Work for FindFaces {
    fn prepare(&mut self) -> AppResult<()> {
        let model = self.models()?.models();
        if self
            .context
            .store
            .read(|db| faces::scanned_with_others(db, &model))?
        {
            // A release with other models has to offer a new start (`delete_faces`).
            return Err(AppError::new(ErrorCode::ModelFailed, "faces of other models"));
        }
        Ok(())
    }

    fn step(&mut self) -> AppResult<Step> {
        if self.queue.is_empty() {
            for (photo, code) in self.suspects.at_the_end(self.insisted)? {
                self.store_scan(photo, &[], Some((Stage::Faces, code)))?;
            }
            // An import may have found more photos meanwhile.
            let mut photos = self.context.store.read(faces::not_scanned)?;
            photos.retain(|photo| !self.skipped.contains(photo.photo));
            self.queue = photos.into();
        }
        let photos: Vec<_> = self.queue.iter().take(PHOTOS_AT_ONCE).copied().collect();
        if photos.is_empty() {
            return self.group();
        }
        // What somebody is waiting to see comes first.
        self.context.pictures.let_pass();
        self.look_at(&photos)?;
        Ok(Step::More)
    }

    fn progress(&self) -> Progress {
        let left = self.queue.len() as u32;
        let ms = self.speed.measured();
        Progress {
            left: Some(left),
            // Nothing says how long the grouping takes.
            seconds_left: ms
                .filter(|_| left > 0)
                .map(|ms| (ms * f64::from(left) / 1000.0).ceil() as u32),
            position: Some(self.queue.front().map_or(Position::Grouping, position)),
            skipped: self.skipped.count(),
            files_changed: self.skipped.has_changed_files(),
            tag: None,
        }
    }
}

enum Found {
    Faces(Vec<DetectedFace>),
    /// The file may be back at the next run, so the photo stays unanalyzed.
    NotNow(ErrorCode),
    Broken(ErrorCode),
    /// By the model.
    Failed(ErrorCode),
}

fn find(context: &Context, models: &dyn FaceAnalyzer, photo: PhotoId) -> AppResult<Found> {
    let image = match look(context, photo, IMAGE_SIDE)? {
        Look::Photo(image) => image,
        Look::NotNow(code) => return Ok(Found::NotNow(code)),
        Look::Broken(code) => return Ok(Found::Broken(code)),
    };
    // Once more, in case it was a moment without memory.
    let faces = models.analyze(&image).or_else(|_| models.analyze(&image));
    Ok(match faces {
        Ok(faces) => Found::Faces(faces),
        Err(error) => {
            tracing::warn!(%error, photo = photo.0, "no faces from the model");
            Found::Failed(error.code)
        }
    })
}

fn setup(models: &dyn FaceAnalyzer) -> Setup {
    Setup {
        purpose: "faces",
        model: models.models(),
        runtime: "onnxruntime-cpu".to_owned(),
        image_side: IMAGE_SIDE,
        prompt_version: 0,
        question_set: "",
    }
}
