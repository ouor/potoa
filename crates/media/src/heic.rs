use potoa_core::{AppError, AppResult, ErrorCode, ports::RgbImage};

use crate::HeicDecoder;

/// First choice: converts Display P3 to sRGB.
pub struct HeifOxide;

impl HeicDecoder for HeifOxide {
    fn decode(&self, bytes: &[u8]) -> AppResult<RgbImage> {
        let image = heif_oxide::decode_bytes(bytes)
            .map_err(|_| AppError::new(ErrorCode::FileCorrupt, "heif-oxide could not decode"))?;
        let mut pixels = image.to_rgba8();
        drop_alpha(&mut pixels);
        Ok(RgbImage {
            width: image.width,
            height: image.height,
            pixels,
        })
    }
}

/// Second choice: opens more variants (4:2:2) but needs its colours converted.
pub struct HeicDecoderCrate;

impl HeicDecoder for HeicDecoderCrate {
    fn decode(&self, _bytes: &[u8]) -> AppResult<RgbImage> {
        Err(AppError::not_implemented("media.heic_decoder"))
    }
}

fn drop_alpha(rgba: &mut Vec<u8>) {
    let mut index = 0;
    rgba.retain(|_| {
        index += 1;
        index % 4 != 0
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alpha_is_dropped() {
        let mut pixels = vec![1, 2, 3, 255, 4, 5, 6, 255];
        drop_alpha(&mut pixels);
        assert_eq!(pixels, [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(HeifOxide.decode(b"not a photo").is_err());
    }
}
