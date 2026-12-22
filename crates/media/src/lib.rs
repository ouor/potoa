//! Photos to upright sRGB pixels and small JPEGs.

mod formats;
#[cfg(feature = "heic")]
mod heic;
mod pixels;

use std::{
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::Arc,
};

use image::{ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};
use potoa_core::{
    AppError, AppResult, ErrorCode,
    photo::{Orientation, PhotoFormat},
    ports::{MetadataTool, PhotoDecoder, RgbImage},
};

pub use pixels::Decoded;

/// Swappable, because the available HEIC decoders are young.
pub trait HeicDecoder: Send + Sync {
    /// Returns an upright image: the rotation inside a HEIC is applied already and the
    /// EXIF orientation must not be. A smaller version inside the file will do if it is
    /// at least `long_side` pixels long.
    fn decode(&self, bytes: &[u8], long_side: u32) -> AppResult<Decoded>;
}

/// The decoders to try in order. Empty when built without the `heic` feature.
pub fn heic_decoders() -> Vec<Box<dyn HeicDecoder>> {
    #[cfg(feature = "heic")]
    return vec![Box::new(heic::HeifOxide), Box::new(heic::HeicDecoderCrate)];
    #[cfg(not(feature = "heic"))]
    Vec::new()
}

pub struct Decoder {
    heic: Vec<Box<dyn HeicDecoder>>,
    /// Finds the JPEG inside RAW files.
    metadata: Arc<dyn MetadataTool>,
}

impl Decoder {
    pub fn new(heic: Vec<Box<dyn HeicDecoder>>, metadata: Arc<dyn MetadataTool>) -> Self {
        Self { heic, metadata }
    }

    fn heic(&self, bytes: &[u8], long_side: u32) -> AppResult<Decoded> {
        let mut result = Err(AppError::new(ErrorCode::FormatUnsupported, "built without HEIC"));
        for decoder in &self.heic {
            result = no_panic(|| decoder.decode(bytes, long_side));
            if result.is_ok() {
                break;
            }
        }
        result
    }
}

impl PhotoDecoder for Decoder {
    fn decode(
        &self,
        path: &Path,
        format: PhotoFormat,
        orientation: Orientation,
        long_side: u32,
    ) -> AppResult<RgbImage> {
        let read = || fs::read(path).map_err(|e| AppError::io(&e));
        no_panic(|| match format {
            PhotoFormat::Jpeg => formats::jpeg(&read()?, long_side)?.finish(orientation, long_side),
            PhotoFormat::Png | PhotoFormat::Webp => {
                formats::png_or_webp(&read()?)?.finish(orientation, long_side)
            }
            PhotoFormat::Heic => self
                .heic(&read()?, long_side)?
                .finish(Orientation::NORMAL, long_side),
            PhotoFormat::Raw => {
                let preview = self.metadata.raw_preview(path)?;
                let own = formats::jpeg_orientation(&preview);
                formats::jpeg(&preview, long_side)?.finish(own.unwrap_or(orientation), long_side)
            }
        })
    }

    fn encode_jpeg(&self, image: &RgbImage, quality: u8) -> AppResult<Vec<u8>> {
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, quality)
            .write_image(&image.pixels, image.width, image.height, ExtendedColorType::Rgb8)
            .map_err(|_| AppError::new(ErrorCode::Internal, "jpeg encoder"))?;
        Ok(jpeg)
    }
}

/// Decoders are fed whatever is in the user's folders. A bug in one is that file's problem.
fn no_panic<T>(work: impl FnOnce() -> AppResult<T>) -> AppResult<T> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(AppError::new(ErrorCode::FileCorrupt, "a decoder panicked")))
}
