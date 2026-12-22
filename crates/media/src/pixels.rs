//! Shrinking, colours and turning. Works on tightly packed 8-bit RGB.

use fast_image_resize::{FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer, images};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use potoa_core::{AppError, AppResult, ErrorCode, photo::Orientation, ports::RgbImage};

const RGB: usize = 3;

/// What a file decoder gives: not turned, in the colours of `profile`.
pub struct Decoded {
    pub image: RgbImage,
    /// `None`: sRGB, which is also what other programs assume.
    pub profile: Option<ColorProfile>,
}

impl Decoded {
    /// Shrinks first, so that the other steps have less to do.
    pub fn finish(self, orientation: Orientation, long_side: u32) -> AppResult<RgbImage> {
        let mut image = shrink(self.image, long_side)?;
        if let Some(profile) = self.profile {
            to_srgb(&mut image, &profile);
        }
        Ok(turn(image, orientation))
    }
}

/// A damaged profile, or one for other than RGB pixels, is ignored.
pub fn profile(icc: Option<Vec<u8>>) -> Option<ColorProfile> {
    ColorProfile::new_from_slice(&icc?)
        .ok()
        .filter(|profile| profile.color_space == DataColorSpace::Rgb)
}

fn to_srgb(image: &mut RgbImage, profile: &ColorProfile) {
    let srgb = ColorProfile::new_srgb();
    let options = TransformOptions::default();
    let Ok(transform) = profile.create_transform_8bit(Layout::Rgb, &srgb, Layout::Rgb, options) else {
        return;
    };
    let mut converted = vec![0; image.pixels.len()];
    if transform.transform(&image.pixels, &mut converted).is_ok() {
        image.pixels = converted;
    }
}

/// The size with at most `long_side` pixels on the longer side, never larger than before.
fn fit(width: u32, height: u32, long_side: u32) -> (u32, u32) {
    let long = width.max(height);
    if long <= long_side {
        return (width, height);
    }
    let scale = |side: u32| {
        let scaled = (f64::from(side) * f64::from(long_side) / f64::from(long)).round();
        (scaled as u32).max(1)
    };
    (scale(width), scale(height))
}

pub fn shrink(image: RgbImage, long_side: u32) -> AppResult<RgbImage> {
    let (width, height) = fit(image.width, image.height, long_side);
    if (width, height) == (image.width, image.height) {
        return Ok(image);
    }
    let failed = |_| AppError::new(ErrorCode::Internal, "resize");
    let source = images::Image::from_vec_u8(image.width, image.height, image.pixels, PixelType::U8x3)
        .map_err(|_| AppError::new(ErrorCode::FileCorrupt, "pixel count"))?;
    let mut target = images::Image::new(width, height, PixelType::U8x3);
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Lanczos3));
    Resizer::new()
        .resize(&source, &mut target, &options)
        .map_err(failed)?;
    Ok(RgbImage {
        width,
        height,
        pixels: target.into_vec(),
    })
}

/// Undoes the way the camera was held. EXIF values 1 to 8.
fn turn(image: RgbImage, orientation: Orientation) -> RgbImage {
    let (width, height) = (image.width as usize, image.height as usize);
    let (right, bottom) = (width - 1, height - 1);
    // Where the pixel at (x, y) of the result comes from.
    let origin: fn(usize, usize, usize, usize) -> (usize, usize) = match orientation.exif() {
        2 => |x, y, right, _| (right - x, y),
        3 => |x, y, right, bottom| (right - x, bottom - y),
        4 => |x, y, _, bottom| (x, bottom - y),
        5 => |x, y, _, _| (y, x),
        6 => |x, y, _, bottom| (y, bottom - x),
        7 => |x, y, right, bottom| (right - y, bottom - x),
        8 => |x, y, right, _| (right - y, x),
        _ => return image,
    };
    let (new_width, new_height) = if orientation.exif() >= 5 {
        (height, width)
    } else {
        (width, height)
    };
    let mut pixels = Vec::with_capacity(image.pixels.len());
    for y in 0..new_height {
        for x in 0..new_width {
            let (from_x, from_y) = origin(x, y, right, bottom);
            let start = (from_y * width + from_x) * RGB;
            pixels.extend_from_slice(&image.pixels[start..start + RGB]);
        }
    }
    RgbImage {
        width: new_width as u32,
        height: new_height as u32,
        pixels,
    }
}

/// Transparent parts become white, as on paper.
pub fn on_white(rgba: &[u8]) -> Vec<u8> {
    let blend = |color: u8, alpha: u8| {
        let (color, alpha) = (u32::from(color), u32::from(alpha));
        ((color * alpha + 255 * (255 - alpha) + 127) / 255) as u8
    };
    rgba.chunks_exact(4)
        .flat_map(|pixel| [0, 1, 2].map(|channel| blend(pixel[channel], pixel[3])))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 3 x 2 pixels named by their red value: 1 2 3 / 4 5 6.
    fn numbered() -> RgbImage {
        RgbImage {
            width: 3,
            height: 2,
            pixels: (1..=6).flat_map(|n| [n, 0, 0]).collect(),
        }
    }

    #[test]
    fn all_eight_orientations() {
        let expected: [(u16, u32, [u8; 6]); 8] = [
            (1, 3, [1, 2, 3, 4, 5, 6]),
            (2, 3, [3, 2, 1, 6, 5, 4]),
            (3, 3, [6, 5, 4, 3, 2, 1]),
            (4, 3, [4, 5, 6, 1, 2, 3]),
            (5, 2, [1, 4, 2, 5, 3, 6]),
            (6, 2, [4, 1, 5, 2, 6, 3]),
            (7, 2, [6, 3, 5, 2, 4, 1]),
            (8, 2, [3, 6, 2, 5, 1, 4]),
        ];
        for (exif, width, reds) in expected {
            let turned = turn(numbered(), Orientation::from_exif(exif));
            let found: Vec<u8> = turned.pixels.iter().step_by(3).copied().collect();
            assert_eq!((turned.width, turned.height), (width, 6 / width), "{exif}");
            assert_eq!(found, reds, "{exif}");
        }
    }

    #[test]
    fn sizes_shrink_and_never_grow() {
        assert_eq!(fit(4000, 3000, 320), (320, 240));
        assert_eq!(fit(3000, 4000, 320), (240, 320));
        assert_eq!(fit(100, 50, 320), (100, 50));
        assert_eq!(fit(10_000, 3, 320), (320, 1));
    }

    #[test]
    fn transparency_becomes_white() {
        assert_eq!(
            on_white(&[0, 0, 0, 0, 10, 20, 30, 255]),
            [255, 255, 255, 10, 20, 30]
        );
    }

    #[test]
    fn wide_colours_are_converted() {
        let mut image = RgbImage {
            width: 1,
            height: 1,
            pixels: vec![200, 100, 100],
        };
        to_srgb(&mut image, &ColorProfile::new_display_p3());
        assert!(image.pixels[0] > 205, "{:?}", image.pixels);
    }
}
