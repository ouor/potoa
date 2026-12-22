#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{fs, path::Path, sync::Arc};

use image::{Rgb, RgbImage as Picture, Rgba, RgbaImage};
use potoa_core::{
    AppError, AppResult, ErrorCode,
    photo::{Orientation, PhotoFormat},
    ports::{CutOff, FileMetadata, MetadataTool, PhotoDecoder, RgbImage},
    save::{JpegBlocks, WritableFields},
};
use potoa_media::{Decoder, heic_decoders};

/// A RAW file of these tests is just its preview.
struct Previews;

impl MetadataTool for Previews {
    fn read(&self, _: &[&Path]) -> AppResult<Vec<AppResult<FileMetadata>>> {
        Err(AppError::not_implemented("test"))
    }
    fn read_fields(&self, _: &Path) -> AppResult<WritableFields> {
        Err(AppError::not_implemented("test"))
    }
    fn read_original(&self, _: &Path) -> AppResult<(WritableFields, Option<JpegBlocks>)> {
        Err(AppError::not_implemented("test"))
    }

    fn write_copy(&self, _: &Path, _: &Path, _: &WritableFields, _: Option<&JpegBlocks>) -> AppResult<()> {
        Err(AppError::not_implemented("test"))
    }
    fn verify_copy(&self, _: &Path, _: &Path, _: &WritableFields, _: Option<&JpegBlocks>) -> AppResult<()> {
        Err(AppError::not_implemented("test"))
    }
    fn create_sidecar(&self, _: &Path, _: &WritableFields) -> AppResult<()> {
        Err(AppError::not_implemented("test"))
    }
    fn raw_preview(&self, path: &Path) -> AppResult<Vec<u8>> {
        fs::read(path).map_err(|e| AppError::io(&e))
    }
}

fn decoder() -> Decoder {
    Decoder::new(heic_decoders(), Arc::new(Previews))
}

/// Red on the left, blue on the right, 1600 x 800.
fn red_and_blue() -> Picture {
    Picture::from_fn(1600, 800, |x, _| {
        Rgb(if x < 800 { [250, 0, 0] } else { [0, 0, 250] })
    })
}

fn pixel(image: &RgbImage, x: u32, y: u32) -> [u8; 3] {
    let start = ((y * image.width + x) * 3) as usize;
    image.pixels[start..start + 3].try_into().unwrap()
}

fn is_red(color: [u8; 3]) -> bool {
    color[0] > 230 && color[2] < 20
}

fn is_blue(color: [u8; 3]) -> bool {
    color[2] > 230 && color[0] < 20
}

#[test]
fn every_simple_format_is_shrunk_and_turned() {
    let folder = tempfile::tempdir().unwrap();
    for (name, format) in [
        ("a.jpg", PhotoFormat::Jpeg),
        ("a.png", PhotoFormat::Png),
        ("a.webp", PhotoFormat::Webp),
        // The preview has no orientation of its own, so the one of the RAW file counts.
        ("raw.jpg", PhotoFormat::Raw),
    ] {
        let path = folder.path().join(name);
        red_and_blue().save(&path).unwrap();
        for long_side in [320, 1024, 5000] {
            let image = decoder()
                .decode(&path, format, Orientation::NORMAL, long_side, CutOff::Refuse)
                .unwrap();
            let long = long_side.min(1600);
            assert_eq!((image.width, image.height), (long, long / 2), "{name}");
            assert!(is_red(pixel(&image, 5, 5)) && is_blue(pixel(&image, long - 5, 5)));
        }
        let turned = decoder()
            .decode(&path, format, Orientation::from_exif(6), 320, CutOff::Refuse)
            .unwrap();
        assert_eq!((turned.width, turned.height), (160, 320), "{name}");
        assert!(is_red(pixel(&turned, 5, 5)) && is_blue(pixel(&turned, 5, 315)));
    }
}

#[test]
fn transparent_photos_are_shown_on_white() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.png");
    RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0]))
        .save(&path)
        .unwrap();
    let image = decoder()
        .decode(&path, PhotoFormat::Png, Orientation::NORMAL, 320, CutOff::Refuse)
        .unwrap();
    assert_eq!(pixel(&image, 5, 5), [255, 255, 255]);
}

#[test]
fn damaged_files_are_errors_and_never_a_crash() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a");
    let code = |format| {
        let result = decoder().decode(&path, format, Orientation::NORMAL, 320, CutOff::Refuse);
        result.err().map(|error| error.code)
    };
    assert_eq!(code(PhotoFormat::Jpeg), Some(ErrorCode::FileMissing));
    let formats = [
        PhotoFormat::Jpeg,
        PhotoFormat::Png,
        PhotoFormat::Webp,
        PhotoFormat::Heic,
    ];
    for format in formats {
        for content in [&b""[..], b"not a photo", &[0xFF, 0xD8, 0xFF, 0xE0, 0, 16]] {
            fs::write(&path, content).unwrap();
            assert_eq!(code(format), Some(ErrorCode::FileCorrupt), "{format:?}");
        }
    }
    // Bytes changed at random places: any answer will do, but there has to be one.
    for (name, format) in [
        ("b.jpg", PhotoFormat::Jpeg),
        ("b.png", PhotoFormat::Png),
        ("b.webp", PhotoFormat::Webp),
    ] {
        let good = folder.path().join(name);
        red_and_blue().save(&good).unwrap();
        let good = fs::read(good).unwrap();
        for seed in 0..40_usize {
            let mut bad = good.clone();
            for step in 0..8 {
                let at = (seed * 7919 + step * 104_729) % bad.len();
                bad[at] ^= 0x55;
            }
            bad.truncate(good.len() - seed * good.len() / 60);
            fs::write(&path, bad).unwrap();
            let _ = code(format);
        }
    }
}

/// Decoding these would ask for terabytes, which ends the whole program.
#[test]
fn a_file_that_lies_about_its_size_is_damaged() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.png");
    red_and_blue().save(&path).unwrap();
    let mut png = fs::read(&path).unwrap();
    png[16..20].copy_from_slice(&1_000_000_u32.to_be_bytes());
    png[20..24].copy_from_slice(&1_000_000_u32.to_be_bytes());
    let sum = crc32(&png[12..29]);
    png[29..33].copy_from_slice(&sum.to_be_bytes());
    fs::write(&path, png).unwrap();

    let jpeg_path = folder.path().join("a.jpg");
    red_and_blue().save(&jpeg_path).unwrap();
    let mut jpeg = fs::read(&jpeg_path).unwrap();
    let frame = jpeg.windows(2).position(|pair| pair == [0xFF, 0xC0]).unwrap();
    jpeg[frame + 5..frame + 9].copy_from_slice(&[0xEA, 0x60, 0xEA, 0x60]);
    fs::write(&jpeg_path, jpeg).unwrap();

    for (path, format) in [
        (&path, PhotoFormat::Png),
        (&jpeg_path, PhotoFormat::Jpeg),
        (&jpeg_path, PhotoFormat::Raw),
    ] {
        let error = decoder()
            .decode(path, format, Orientation::NORMAL, 1024, CutOff::Refuse)
            .err()
            .unwrap();
        assert_eq!(
            (error.code, error.detail.as_str()),
            (ErrorCode::FileCorrupt, "too many pixels")
        );
    }
}

/// As PNG files need it after a change.
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |sum, byte| {
        (0..8).fold(sum ^ u32::from(*byte), |sum, _| {
            (sum >> 1) ^ (0xEDB8_8320 * (sum & 1))
        })
    })
}

/// As after an interrupted copy. The decoder fills the rest with grey.
#[test]
fn a_jpeg_that_ends_early_is_shown_but_not_analyzed() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("a.jpg");
    red_and_blue().save(&path).unwrap();
    let whole = fs::read(&path).unwrap();
    // With a preview inside, which has an end marker of its own.
    let mut inside = vec![0xFF, 0xD8, 0xFF, 0xE1, 0, 6, 1, 1, 0xFF, 0xD9];
    inside.extend_from_slice(&whole[2..]);
    for jpeg in [whole, inside] {
        for percent in [30, 80, 100] {
            fs::write(&path, &jpeg[..jpeg.len() * percent / 100]).unwrap();
            let decode =
                |cut_off| decoder().decode(&path, PhotoFormat::Jpeg, Orientation::NORMAL, 320, cut_off);
            assert!(decode(CutOff::Show).is_ok(), "{percent}");
            assert_eq!(decode(CutOff::Refuse).is_ok(), percent == 100, "{percent}");
        }
    }
}

#[test]
fn small_jpegs_come_out() {
    let image = RgbImage {
        width: 4,
        height: 2,
        pixels: vec![128; 24],
    };
    let jpeg = decoder().encode_jpeg(&image, 85).unwrap();
    assert_eq!(image::load_from_memory(&jpeg).unwrap().width(), 4);
}

/// The public samples of heif-oxide, outside the repository.
#[test]
#[ignore = "needs external"]
fn heic_samples_open_with_both_decoders() {
    let assets = std::env::var_os("POTOA_DEV_ASSETS").expect("the .local folder of the main checkout");
    let samples = Path::new(&assets).with_file_name("external/heif-oxide/testdata");
    for name in [
        "libheif_grid.heic",
        "libheif_1024.heic",
        "libheif_10bit_alpha.heic",
        "flat_red_64.heic",
    ] {
        let mut sizes = Vec::new();
        for one in heic_decoders() {
            let decoder = Decoder::new(vec![one], Arc::new(Previews));
            let start = std::time::Instant::now();
            let image = decoder
                .decode(
                    &samples.join(name),
                    PhotoFormat::Heic,
                    Orientation::from_exif(6),
                    320,
                    CutOff::Refuse,
                )
                .unwrap();
            println!(
                "{name} {}x{} {:?} {:?}",
                image.width,
                image.height,
                pixel(&image, 9, 9),
                start.elapsed()
            );
            sizes.push((image.width, image.height));
        }
        assert_eq!(sizes[0], sizes[1], "{name}");
    }
}

/// Times for real photos: `POTOA_PHOTOS` is a folder with public JPEGs.
#[test]
#[ignore = "prints times"]
fn time_tiles() {
    let folder = std::env::var_os("POTOA_PHOTOS").expect("a folder");
    let paths: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .take(200)
        .collect();
    for long_side in [320, 1024] {
        let start = std::time::Instant::now();
        for path in &paths {
            let image = decoder()
                .decode(
                    path,
                    PhotoFormat::Jpeg,
                    Orientation::NORMAL,
                    long_side,
                    CutOff::Refuse,
                )
                .unwrap();
            decoder().encode_jpeg(&image, 85).unwrap();
        }
        println!("{long_side}: {:?} each", start.elapsed() / paths.len() as u32);
    }
}
