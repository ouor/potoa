//! Photos that are read ahead, so that the GPU does not wait for the disk and the CPU.

use std::{
    collections::HashMap,
    sync::Arc,
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use potoa_core::{AppError, AppResult, ErrorCode, ids::PhotoId};

use super::photo::{Look, look};
use crate::Context;

const JPEG_QUALITY: u8 = 90;

/// A photo as the model gets it.
pub(super) struct Picture {
    pub jpeg: Vec<u8>,
    /// How long the job had to wait for it.
    pub waited: Duration,
}

pub(super) enum Read {
    Picture(Picture),
    NotNow(ErrorCode),
    Broken(ErrorCode),
}

type Reading = JoinHandle<AppResult<Look<Vec<u8>>>>;

/// Dropping it waits for the photos that are being read: a save that comes next must find
/// no file open.
pub(super) struct Ahead {
    context: Arc<Context>,
    reading: HashMap<PhotoId, Reading>,
}

impl Ahead {
    pub fn new(context: Arc<Context>) -> Self {
        Self {
            context,
            reading: HashMap::new(),
        }
    }

    /// Reads these from now on, one thread for each, and forgets all others.
    pub fn read(&mut self, photos: &[PhotoId]) {
        let others: Vec<_> = self
            .reading
            .extract_if(|photo, _| !photos.contains(photo))
            .collect();
        wait_for(others.into_iter().map(|(_, reading)| reading));
        for &photo in photos {
            let context = &self.context;
            self.reading.entry(photo).or_insert_with(|| {
                let context = context.clone();
                thread::spawn(move || picture(&context, photo))
            });
        }
    }

    pub fn take(&mut self, photo: PhotoId) -> AppResult<Read> {
        let start = Instant::now();
        let look = match self.reading.remove(&photo) {
            Some(reading) => reading
                .join()
                .unwrap_or_else(|_| Err(AppError::new(ErrorCode::Internal, "a reading thread ended"))),
            None => picture(&self.context, photo),
        }?;
        Ok(match look {
            Look::Photo(jpeg) => Read::Picture(Picture {
                jpeg,
                waited: start.elapsed(),
            }),
            Look::NotNow(code) => Read::NotNow(code),
            Look::Broken(code) => Read::Broken(code),
        })
    }
}

impl Drop for Ahead {
    fn drop(&mut self) {
        wait_for(self.reading.drain().map(|(_, reading)| reading));
    }
}

/// Nobody needs these results any more, not even a panic.
fn wait_for(reading: impl Iterator<Item = Reading>) {
    reading.for_each(|reading| drop(reading.join()));
}

fn picture(context: &Context, photo: PhotoId) -> AppResult<Look<Vec<u8>>> {
    let side = context.ports.models.decision_identity().image_side;
    Ok(match look(context, photo, side)? {
        Look::Photo(image) => Look::Photo(context.ports.decoder.encode_jpeg(&image, JPEG_QUALITY)?),
        Look::NotNow(code) => Look::NotNow(code),
        Look::Broken(code) => Look::Broken(code),
    })
}
