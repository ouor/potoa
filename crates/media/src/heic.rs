use moxcms::ColorProfile;
use potoa_core::{AppError, AppResult, ErrorCode, ports::RgbImage};

use crate::{
    HeicDecoder,
    pixels::{Decoded, on_white, profile},
};

fn failed(what: &'static str) -> AppError {
    AppError::new(ErrorCode::FileCorrupt, what)
}

/// First choice: converts the colours itself and can read the small preview alone.
pub struct HeifOxide;

impl HeicDecoder for HeifOxide {
    fn decode(&self, bytes: &[u8], long_side: u32) -> AppResult<Decoded> {
        let preview = heif_oxide::decode_thumbnail(bytes, long_side).unwrap_or_default();
        let image = match preview {
            Some(preview) => preview,
            None => heif_oxide::decode_bytes(bytes).map_err(|_| failed("heif-oxide could not decode"))?,
        };
        Ok(Decoded {
            image: RgbImage {
                width: image.width,
                height: image.height,
                pixels: on_white(&image.to_rgba8()),
            },
            profile: None,
        })
    }
}

/// Second choice: opens more variants, such as 4:2:2, but leaves the colours to us.
pub struct HeicDecoderCrate;

impl HeicDecoder for HeicDecoderCrate {
    fn decode(&self, bytes: &[u8], _long_side: u32) -> AppResult<Decoded> {
        const DISPLAY_P3: u16 = 12;
        let decoded = heic_decoder::decode(bytes).map_err(|_| failed("heic-decoder could not decode"))?;
        let rgb = decoded
            .to_rgb8()
            .map_err(|_| failed("heic-decoder has no colours"))?;
        let color = decoded.color_info.as_ref();
        let wide = || {
            color
                .is_some_and(|color| color.color_primaries == DISPLAY_P3)
                .then(ColorProfile::new_display_p3)
        };
        Ok(Decoded {
            profile: profile(decoded.metadata.icc_profile.clone()).or_else(wide),
            image: RgbImage {
                width: rgb.width as u32,
                height: rgb.height as u32,
                pixels: rgb.data,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn garbage_is_an_error() {
        assert!(HeifOxide.decode(b"not a photo", 320).is_err());
        assert!(HeicDecoderCrate.decode(b"not a photo", 320).is_err());
    }
}
