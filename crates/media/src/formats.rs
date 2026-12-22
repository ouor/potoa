//! Bytes of one format to pixels.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageReader, metadata::Orientation as ExifTurn};
use potoa_core::{AppError, AppResult, ErrorCode, photo::Orientation, ports::RgbImage};
use zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};
use zune_jpeg::{JpegDecoder, JpegScale};

use crate::pixels::{Decoded, on_white, profile};

fn corrupt(what: &'static str) -> AppError {
    AppError::new(ErrorCode::FileCorrupt, what)
}

pub fn jpeg_size(bytes: &[u8]) -> AppResult<(usize, usize)> {
    let mut decoder = jpeg_decoder(bytes);
    decoder.decode_headers().map_err(|_| corrupt("jpeg header"))?;
    decoder.dimensions().ok_or_else(|| corrupt("jpeg size"))
}

fn jpeg_decoder(bytes: &[u8]) -> JpegDecoder<ZCursor<&[u8]>> {
    let options = DecoderOptions::default()
        .set_max_width(usize::from(u16::MAX))
        .set_max_height(usize::from(u16::MAX))
        .jpeg_set_out_colorspace(ColorSpace::RGB);
    JpegDecoder::new_with_options(ZCursor::new(bytes), options)
}

/// JPEGs can be decoded at a fraction of their size, which is much faster. The result is
/// at least `long_side` pixels long if the photo is.
pub fn jpeg(bytes: &[u8], long_side: u32) -> AppResult<Decoded> {
    let mut decoder = jpeg_decoder(bytes);
    decoder.decode_headers().map_err(|_| corrupt("jpeg header"))?;
    let scale = [JpegScale::Eighth, JpegScale::Quarter, JpegScale::Half]
        .into_iter()
        .find(|scale| {
            decoder
                .scaled_dimensions(*scale)
                .is_some_and(|(width, height)| width.max(height) >= long_side as usize)
        });
    let ((width, height), pixels) = match scale {
        Some(scale) => {
            let size = decoder.scaled_dimensions(scale);
            let length = decoder.scaled_output_buffer_size(scale);
            let (size, length) = size.zip(length).ok_or_else(|| corrupt("jpeg size"))?;
            let mut pixels = vec![0; length];
            decoder
                .decode_scaled_into(scale, &mut pixels)
                .map_err(|_| corrupt("jpeg data"))?;
            (size, pixels)
        }
        None => {
            let pixels = decoder.decode().map_err(|_| corrupt("jpeg data"))?;
            (decoder.dimensions().ok_or_else(|| corrupt("jpeg size"))?, pixels)
        }
    };
    Ok(Decoded {
        image: RgbImage {
            width: width as u32,
            height: height as u32,
            pixels,
        },
        profile: profile(decoder.icc_profile()),
    })
}

/// Whether the end marker is there. Some old programs left it out; their photos count as
/// cut off too, because the difference does not show.
pub fn jpeg_is_whole(bytes: &[u8]) -> bool {
    const START_OF_SCAN: u8 = 0xDA;
    // Previews inside the segments before the picture have an end marker of their own.
    let mut at = 2;
    while let Some(&[0xFF, marker, high, low]) = bytes.get(at..at + 4) {
        if marker == 0xFF {
            at += 1;
            continue;
        }
        at += 2 + usize::from(u16::from_be_bytes([high, low]));
        if marker == START_OF_SCAN {
            // Never part of the picture data, where a zero follows each 0xFF.
            return bytes
                .get(at..)
                .is_some_and(|data| data.windows(2).any(|pair| pair == [0xFF, 0xD9]));
        }
    }
    false
}

/// The orientation a JPEG itself declares. Previews inside RAW files often have none.
pub fn jpeg_orientation(bytes: &[u8]) -> Option<Orientation> {
    let mut decoder = JpegDecoder::new(ZCursor::new(bytes));
    decoder.decode_headers().ok()?;
    let turn = ExifTurn::from_exif_chunk(decoder.exif()?)?;
    Some(Orientation::from_exif(u16::from(turn.to_exif())))
}

pub fn png_or_webp_size(bytes: &[u8]) -> AppResult<(usize, usize)> {
    let (width, height) = png_or_webp_reader(bytes)?
        .into_dimensions()
        .map_err(|_| corrupt("no image size"))?;
    Ok((width as usize, height as usize))
}

fn png_or_webp_reader(bytes: &[u8]) -> AppResult<ImageReader<Cursor<&[u8]>>> {
    ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| corrupt("no format"))
}

/// PNG and WebP. The first frame of an animation.
pub fn png_or_webp(bytes: &[u8]) -> AppResult<Decoded> {
    let failed = |_| corrupt("png or webp");
    let mut decoder = png_or_webp_reader(bytes)?.into_decoder().map_err(failed)?;
    let icc = decoder.icc_profile().unwrap_or_default();
    let image = DynamicImage::from_decoder(decoder).map_err(failed)?;
    let (width, height) = (image.width(), image.height());
    let pixels = if image.color().has_alpha() {
        on_white(&image.into_rgba8())
    } else {
        image.into_rgb8().into_raw()
    };
    Ok(Decoded {
        image: RgbImage {
            width,
            height,
            pixels,
        },
        profile: profile(icc),
    })
}
