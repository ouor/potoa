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
    ports::{CutOff, MetadataTool, PhotoDecoder, RgbImage},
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
        cut_off: CutOff,
    ) -> AppResult<RgbImage> {
        let bytes = match format {
            PhotoFormat::Raw => self.metadata.raw_preview(path)?,
            _ => fs::read(path).map_err(|e| AppError::io(&e))?,
        };
        no_panic(|| {
            check_size(size(&bytes, format)?)?;
            let is_jpeg = matches!(format, PhotoFormat::Jpeg | PhotoFormat::Raw);
            if is_jpeg && cut_off == CutOff::Refuse && !formats::jpeg_is_whole(&bytes) {
                return Err(AppError::new(ErrorCode::FileCorrupt, "the jpeg ends early"));
            }
            match format {
                PhotoFormat::Jpeg => formats::jpeg(&bytes, long_side)?.finish(orientation, long_side),
                PhotoFormat::Png | PhotoFormat::Webp => {
                    formats::png_or_webp(&bytes)?.finish(orientation, long_side)
                }
                PhotoFormat::Heic => self
                    .heic(&bytes, long_side)?
                    .finish(Orientation::NORMAL, long_side),
                PhotoFormat::Raw => {
                    let own = formats::jpeg_orientation(&bytes);
                    formats::jpeg(&bytes, long_side)?.finish(own.unwrap_or(orientation), long_side)
                }
            }
        })
    }

    fn shrink(&self, image: &RgbImage, long_side: u32) -> AppResult<RgbImage> {
        pixels::shrink(image.clone(), long_side)
    }

    fn encode_jpeg(&self, image: &RgbImage, quality: u8) -> AppResult<Vec<u8>> {
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, quality)
            .write_image(&image.pixels, image.width, image.height, ExtendedColorType::Rgb8)
            .map_err(|_| AppError::new(ErrorCode::Internal, "jpeg encoder"))?;
        Ok(jpeg)
    }
}

/// Room for every camera and for stitched panoramas: phones make photos of 200 million.
const MAX_PIXELS: usize = 300_000_000;

/// As the file declares it, without decoding.
fn size(bytes: &[u8], format: PhotoFormat) -> AppResult<(usize, usize)> {
    match format {
        PhotoFormat::Jpeg | PhotoFormat::Raw => formats::jpeg_size(bytes),
        PhotoFormat::Png | PhotoFormat::Webp => formats::png_or_webp_size(bytes),
        #[cfg(feature = "heic")]
        PhotoFormat::Heic => heic::size(bytes),
        #[cfg(not(feature = "heic"))]
        PhotoFormat::Heic => Err(AppError::new(ErrorCode::FormatUnsupported, "built without HEIC")),
    }
}

/// Decoders ask for the declared size at once. When the memory does not suffice, the
/// whole app ends, and [`no_panic`] cannot help.
fn check_size((width, height): (usize, usize)) -> AppResult<()> {
    match width.checked_mul(height) {
        Some(pixels) if pixels <= MAX_PIXELS => Ok(()),
        _ => Err(AppError::new(ErrorCode::FileCorrupt, "too many pixels")),
    }
}

/// Decoders are fed whatever is in the user's folders. A bug in one is that file's problem.
fn no_panic<T>(work: impl FnOnce() -> AppResult<T>) -> AppResult<T> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err(AppError::new(ErrorCode::FileCorrupt, "a decoder panicked")))
}

#[cfg(test)]
mod tests {
    use super::check_size;

    #[test]
    fn big_panoramas_are_photos_and_impossible_sizes_are_not() {
        for photo in [(16_320, 12_240), (65_000, 4_000), (12_288, 24_000)] {
            assert!(check_size(photo).is_ok(), "{photo:?}");
        }
        for lie in [(60_000, 60_000), (1_000_000, 1_000_000), (usize::MAX, 2)] {
            assert!(check_size(lie).is_err(), "{lie:?}");
        }
    }
}
