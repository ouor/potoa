//! Photos to upright sRGB pixels and small JPEGs.

#[cfg(feature = "heic")]
mod heic;

use std::{path::Path, sync::Arc};

use potoa_core::{
    AppError, AppResult,
    photo::{Orientation, PhotoFormat},
    ports::{MetadataTool, PhotoDecoder, RgbImage},
};

/// Swappable, because the available HEIC decoders are young.
pub trait HeicDecoder: Send + Sync {
    /// Returns upright sRGB. EXIF orientation must not be applied again.
    fn decode(&self, bytes: &[u8]) -> AppResult<RgbImage>;
}

/// The decoders to try in order. Empty when built without the `heic` feature.
pub fn heic_decoders() -> Vec<Box<dyn HeicDecoder>> {
    #[cfg(feature = "heic")]
    return vec![Box::new(heic::HeifOxide), Box::new(heic::HeicDecoderCrate)];
    #[cfg(not(feature = "heic"))]
    Vec::new()
}

pub struct Decoder {
    _heic: Vec<Box<dyn HeicDecoder>>,
    /// Finds the JPEG inside RAW files.
    _metadata: Arc<dyn MetadataTool>,
}

impl Decoder {
    pub fn new(heic: Vec<Box<dyn HeicDecoder>>, metadata: Arc<dyn MetadataTool>) -> Self {
        Self {
            _heic: heic,
            _metadata: metadata,
        }
    }
}

impl PhotoDecoder for Decoder {
    fn decode(&self, _: &Path, _: PhotoFormat, _: Orientation, _: u32) -> AppResult<RgbImage> {
        Err(AppError::not_implemented("media.decode"))
    }

    fn encode_jpeg(&self, _: &RgbImage, _: u8) -> AppResult<Vec<u8>> {
        Err(AppError::not_implemented("media.encode_jpeg"))
    }
}
