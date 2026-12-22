//! With the real ExifTool: `cargo test -p potoa-exiftool -- --ignored`.
//! Every file is a copy in a temporary folder. The samples of `external` stay outside the
//! repository because their rights are unclear.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, atomic::AtomicBool},
};

use potoa_assets::Assets;
use potoa_core::{
    AppResult, ErrorCode,
    photo::{ContentHash, PhotoFormat},
    ports::{AssetId, AssetInfo, AssetStore, MetadataTool},
    save::WritableFields,
};
use potoa_exiftool::ExifTool;
use potoa_testkit::all_tags;
use tempfile::TempDir;

fn assets() -> Arc<Assets> {
    let local = std::env::var_os("POTOA_DEV_ASSETS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local"),
        PathBuf::from,
    );
    Arc::new(Assets::new(&local, &local).unwrap())
}

fn tool() -> ExifTool {
    ExifTool::new(assets())
}

fn sample(name: &str) -> PathBuf {
    let local = assets().path(AssetId::ExifTool).unwrap();
    // .local/bin/exiftool/<version>/exiftool.exe
    let repository = local.ancestors().nth(5).unwrap();
    repository.join("external").join(name)
}

const IMAGES: &str = "exiftool_rs/data/valid/exiftool_images";

struct Copies {
    folder: TempDir,
}

impl Copies {
    fn new() -> Self {
        Self {
            folder: tempfile::tempdir().unwrap(),
        }
    }

    fn of(&self, name: &str) -> PathBuf {
        let from = sample(name);
        let to = self.folder.path().join(from.file_name().unwrap());
        fs::copy(from, &to).unwrap();
        to
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }
}

fn words(list: &[&str]) -> Option<Vec<String>> {
    Some(list.iter().map(|word| (*word).to_owned()).collect())
}

fn korean(format: PhotoFormat) -> WritableFields {
    let mut fields = WritableFields {
        xmp_subject: words(&["가족여행", "사람 2명", "007", "a;b, \\n #태그"]),
        xmp_description: Some("  제주 여행\n둘째 줄 \\ $x &amp; <b> #바다 ".to_owned()),
        ..Default::default()
    };
    if format == PhotoFormat::Jpeg {
        fields.iptc_keywords = words(&["가족여행", "사람 2명"]);
        fields.iptc_caption = Some("제주 여행 #바다".to_owned());
        fields.xp_keywords = Some("가족여행;사람 2명".to_owned());
    }
    fields
}

fn read(tool: &ExifTool, path: &Path) -> potoa_core::ports::FileMetadata {
    tool.read(&[path]).unwrap().remove(0).unwrap()
}

#[test]
#[ignore = "needs .local"]
fn one_bad_file_does_not_stop_the_others() {
    let copies = Copies::new();
    let gps = copies.of(&format!("{IMAGES}/GPS.jpg"));
    let text = copies.path("글.jpg");
    fs::write(&text, "not a photo").unwrap();
    let empty = copies.path("empty.jpg");
    fs::write(&empty, "").unwrap();
    let missing = copies.path("none.jpg");
    let results = tool().read(&[&missing, &text, &gps, &empty]).unwrap();

    let code = |index: usize| results[index].as_ref().unwrap_err().code;
    assert_eq!(code(0), ErrorCode::FileMissing);
    assert_eq!(code(1), ErrorCode::FormatUnsupported);
    assert_eq!(code(3), ErrorCode::FormatUnsupported);
    let photo = results[2].as_ref().unwrap();
    assert_eq!(photo.captured.unwrap().to_string(), "2002-07-13T15:58:28");
    let at = photo.coordinates.unwrap();
    assert!((at.latitude - 54.98966).abs() < 1e-4 && (at.longitude + 1.91416).abs() < 1e-4);
    assert_eq!(photo.fields.iptc_keywords, words(&["Communications"]));
}

#[test]
#[ignore = "needs .local"]
fn all_formats_have_a_fingerprint() {
    use PhotoFormat::*;
    let copies = Copies::new();
    let tool = tool();
    for (name, format, size) in [
        (
            "exiftool_rs/data/valid/exiftool_images/CanonRaw.cr2",
            Raw,
            (3456, 2304),
        ),
        (
            "exiftool_rs/data/valid/exiftool_images/CanonRaw.cr3",
            Raw,
            (6000, 4000),
        ),
        (
            "exiftool_rs/data/valid/exiftool_images/Nikon.nef",
            Raw,
            (3040, 2014),
        ),
        (
            "exiftool_rs/data/valid/exiftool_images/FujiFilm.raf",
            Raw,
            (4256, 1424),
        ),
        (
            "exiftool_rs/data/valid/exiftool_images/Panasonic.rw2",
            Raw,
            (3648, 2736),
        ),
        (
            "exiftool_rs/data/valid/exiftool_images/DNG.dng",
            Raw,
            (3516, 2328),
        ),
        ("exiftool_rs/data/valid/exiftool_images/PNG.png", Png, (16, 16)),
        ("exiftool_rs/data/valid/exiftool_images/RIFF.webp", Webp, (1, 1)),
        ("heif-oxide/testdata/libheif_1024.heic", Heic, (1024, 1024)),
        ("heif-oxide/testdata/libheif_grid.heic", Heic, (200, 136)),
    ] {
        let found = read(&tool, &copies.of(name)).fingerprint;
        assert_eq!(
            (found.format, found.width, found.height),
            (format, size.0, size.1),
            "{name}"
        );
        assert!(matches!(found.hash, ContentHash::ImageData(_)), "{name}");
    }
}

fn all_differences(before: &Path, after: &Path) -> Vec<String> {
    let program = assets().path(AssetId::ExifTool).unwrap();
    let tags = |path| all_tags(&program, path).remove(0);
    tags(before).differences(&tags(after))
}

/// The extension comes from the content, as the engine does it.
fn extension(format: PhotoFormat) -> &'static str {
    match format {
        PhotoFormat::Jpeg => "jpg",
        PhotoFormat::Heic => "heic",
        PhotoFormat::Png => "png",
        PhotoFormat::Webp => "webp",
        PhotoFormat::Raw => "raw",
    }
}

#[test]
#[ignore = "needs .local"]
fn writing_changes_only_our_fields_and_can_be_taken_back() {
    let copies = Copies::new();
    let tool = tool();
    let mut names: Vec<String> = fs::read_dir(sample(IMAGES))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| [".jpg", ".png", ".webp"].iter().any(|end| name.ends_with(end)))
        .map(|name| format!("{IMAGES}/{name}"))
        .collect();
    names.push("heif-oxide/testdata/libheif_grid.heic".to_owned());
    names.push("heif-oxide/testdata/libheif_1024.heic".to_owned());
    names.push("heif-oxide/testdata/libheif_10bit_alpha.heic".to_owned());
    let mut problems = Vec::new();
    let mut differences = 0;
    for name in &names {
        let file = copies.of(name);
        let Ok(photo) = tool.read(&[&file]).unwrap().remove(0) else {
            println!("not readable as a photo: {name}");
            continue;
        };
        let end = extension(photo.fingerprint.format);
        let (saved, restored) = (
            copies.path(&format!("saved.{end}")),
            copies.path(&format!("back.{end}")),
        );
        let original = fs::read(&file).unwrap();
        let fields = korean(photo.fingerprint.format);
        let (_, blocks) = tool.read_original(&file).unwrap();
        let result = tool
            .write_copy(&file, &saved, &fields, None)
            .and_then(|()| tool.verify_copy(&file, &saved, &fields, None))
            .and_then(|()| tool.write_copy(&saved, &restored, &photo.fields, blocks.as_ref()))
            .and_then(|()| tool.verify_copy(&saved, &restored, &photo.fields, blocks.as_ref()))
            .and_then(|()| tool.verify_copy(&file, &restored, &photo.fields, blocks.as_ref()));
        assert_eq!(fs::read(&file).unwrap(), original, "the source was touched");
        if result.is_ok() {
            for difference in all_differences(&file, &restored) {
                println!("{name}: {difference}");
                differences += 1;
            }
        }
        if let Err(error) = result {
            println!("{name}: {error}");
            let last_words = tool.last_words_for_test();
            assert_eq!(
                error.code,
                ErrorCode::FormatUnsupported,
                "{name}: {error}, last words: {last_words:?}"
            );
            problems.push(Path::new(name).file_name().unwrap().to_owned());
        }
        let _ = fs::remove_file(saved);
        let _ = fs::remove_file(restored);
    }
    assert_eq!(differences, 0, "after the restore");
    // They have two IPTC blocks and ExifTool changes both. Refusing them is right.
    problems.sort();
    assert_eq!(problems, ["AFCP.jpg", "ExifTool.jpg", "FotoStation.jpg"]);
}

/// The first metadata of a file can change its structure, and taking it back has to undo
/// that.
#[test]
#[ignore = "needs .local"]
fn photos_without_any_metadata_come_back_too() {
    const LOSSY: &[u8] = b"RIFF\x22\0\0\0WEBPVP8 \x16\0\0\0\x30\x01\0\x9D\x01\x2A\x01\0\x01\0\x0E\xC0\xFE\x25\xA4\0\x03p\0\0\0\0";
    const LOSSLESS: &[u8] =
        b"RIFF\x1A\0\0\0WEBPVP8L\x0D\0\0\0\x2F\0\0\0\x10\x07\x10\x11\x11\x88\x88\xFE\x07\0";
    let copies = Copies::new();
    let tool = tool();
    let program = assets().path(AssetId::ExifTool).unwrap();
    let mut files = Vec::new();
    for (name, bytes) in [("lossy.webp", LOSSY), ("lossless.webp", LOSSLESS)] {
        fs::write(copies.path(name), bytes).unwrap();
        files.push(copies.path(name));
    }
    for name in [
        "exiftool_rs/data/valid/exiftool_images/GPS.jpg",
        "exiftool_rs/data/valid/exiftool_images/PNG.png",
        "heif-oxide/testdata/libheif_1024.heic",
        "heif-oxide/testdata/libheif_grid.heic",
    ] {
        let file = copies.of(name);
        let done = Command::new(&program)
            .args(["-overwrite_original", "-All="])
            .arg(&file)
            .output()
            .unwrap();
        assert!(done.status.success(), "{name}");
        files.push(file);
    }
    for file in files {
        let end = file.extension().unwrap().to_str().unwrap();
        let photo = read(&tool, &file);
        assert_eq!(photo.fields, WritableFields::default());
        let (_, blocks) = tool.read_original(&file).unwrap();
        let only_words = WritableFields {
            xmp_subject: words(&["바다"]),
            ..Default::default()
        };
        for fields in [only_words, korean(photo.fingerprint.format)] {
            let what = format!("{}, {fields:?}", file.display());
            let (saved, restored) = (
                copies.path(&format!("saved.{end}")),
                copies.path(&format!("restored.{end}")),
            );
            tool.write_copy(&file, &saved, &fields, None).unwrap();
            tool.verify_copy(&file, &saved, &fields, None).expect(&what);
            tool.write_copy(&saved, &restored, &photo.fields, blocks.as_ref())
                .unwrap();
            tool.verify_copy(&saved, &restored, &photo.fields, blocks.as_ref())
                .expect(&what);
            assert_eq!(all_differences(&file, &restored), [""; 0], "{what}");
            fs::remove_file(saved).unwrap();
            fs::remove_file(restored).unwrap();
        }
    }
}

/// Motion photos have a video behind the picture. Phones find it from the end of the file.
#[test]
#[ignore = "needs .local"]
fn the_video_of_a_motion_photo_stays() {
    let copies = Copies::new();
    let tool = tool();
    let atom = |name: &[u8], content: &[u8]| {
        let size = (8 + content.len() as u32).to_be_bytes();
        [&size[..], name, content].concat()
    };
    let video = [
        atom(b"ftyp", b"mp42\0\0\0\0mp42"),
        atom(b"mdat", &[0xFF, 0xD8, 0xFF, 0xD9, 0].repeat(9000)),
    ]
    .concat();
    // As a Samsung phone does it: named blocks, then a list of them.
    let block = [b"\0\0\x30\x0A\x10\0\0\0MotionPhoto_Data", &video[..]].concat();
    let size = (block.len() as u32).to_le_bytes();
    let list = [b"SEFH\x6B\0\0\0\x01\0\0\0\0\0\x30\x0A", &size[..], &size].concat();
    let length = (list.len() as u32).to_le_bytes();
    let samsung = [&block[..], &list, &length, b"SEFT"].concat();

    let (jpeg, heic) = (
        format!("{IMAGES}/GPS.jpg"),
        "heif-oxide/testdata/libheif_1024.heic",
    );
    for (name, sample, attached) in [
        ("google.jpg", &*jpeg, &video),
        ("samsung.jpg", &jpeg, &samsung),
        ("two pictures.jpg", &jpeg, &fs::read(copies.of(&jpeg)).unwrap()),
        ("samsung.heic", heic, &atom(b"mpvd", &video)),
    ] {
        let file = copies.path(name);
        let original = [fs::read(copies.of(sample)).unwrap(), attached.clone()].concat();
        fs::write(&file, &original).unwrap();
        let photo = read(&tool, &file);
        let (before, blocks) = tool.read_original(&file).unwrap();
        let fields = korean(photo.fingerprint.format);
        let (saved, restored) = (
            copies.path(&format!("saved {name}")),
            copies.path(&format!("restored {name}")),
        );
        tool.write_copy(&file, &saved, &fields, None).unwrap();
        tool.verify_copy(&file, &saved, &fields, None).unwrap();
        tool.write_copy(&saved, &restored, &before, blocks.as_ref())
            .unwrap();
        tool.verify_copy(&saved, &restored, &before, blocks.as_ref())
            .unwrap();
        for copy in [&saved, &restored] {
            let bytes = fs::read(copy).unwrap();
            assert!(bytes.ends_with(attached), "{name}");

            // A copy without the end of it, or with another byte in it, is refused.
            let mut damaged = bytes.clone();
            let middle = bytes.len() - attached.len() / 2;
            damaged[middle] ^= 1;
            for wrong in [&damaged, &bytes[..bytes.len() - attached.len()]] {
                let path = copies.path(&format!("damaged {name}"));
                fs::write(&path, wrong).unwrap();
                let fields = tool.read_fields(copy).unwrap();
                let error = tool.verify_copy(&file, &path, &fields, None).unwrap_err();
                assert_eq!(error.code, ErrorCode::FormatUnsupported, "{name}: {error}");
            }
        }
    }
}

/// Virus scanners open every new file, and then it cannot be replaced for a moment.
#[test]
#[ignore = "needs .local"]
fn a_program_that_holds_new_files_does_no_harm() {
    use std::{os::windows::fs::OpenOptionsExt, sync::mpsc, thread, time::Duration};
    const SHARE_READ_AND_WRITE: u32 = 3;

    let copies = Copies::new();
    let tool = tool();
    let file = copies.of(&format!("{IMAGES}/IPTC.jpg"));
    let copy = copies.path("copy.jpg");
    let fields = korean(PhotoFormat::Jpeg);
    tool.read_fields(&file).unwrap(); // Starts the process, which is slow.
    let (finish, finished) = mpsc::channel::<()>();
    let scanner = thread::spawn({
        let copy = copy.clone();
        move || {
            let open = || {
                fs::File::options()
                    .read(true)
                    .share_mode(SHARE_READ_AND_WRITE)
                    .open(&copy)
            };
            let held = loop {
                if let Ok(file) = open() {
                    break file;
                }
                thread::sleep(Duration::from_millis(1));
            };
            let _ = finished.recv();
            drop(held);
        }
    });
    let result = tool.write_copy(&file, &copy, &fields, None);
    drop(finish);
    scanner.join().unwrap();
    result.unwrap();
    tool.verify_copy(&file, &copy, &fields, None).unwrap();
}

#[test]
#[ignore = "needs .local"]
fn a_wrong_extension_and_a_long_emoji_path_are_fine() {
    let copies = Copies::new();
    let tool = tool();
    let deep = copies.path(&"가".repeat(120)).join("나 😀 %d [1]".repeat(8));
    fs::create_dir_all(&deep).unwrap();
    let file = deep.join("사진 😀.jpg");
    fs::copy(sample(&format!("{IMAGES}/PNG.png")), &file).unwrap();
    assert_eq!(read(&tool, &file).fingerprint.format, PhotoFormat::Png);
    let (copy, fields) = (deep.join("x.tmp.png"), korean(PhotoFormat::Png));
    tool.write_copy(&file, &copy, &fields, None).unwrap();
    tool.verify_copy(&file, &copy, &fields, None).unwrap();
    assert_eq!(tool.read_fields(&copy).unwrap(), fields);
    assert_eq!(fs::read_dir(&deep).unwrap().count(), 2);
}

#[test]
#[ignore = "needs .local"]
fn damage_is_noticed() {
    let copies = Copies::new();
    let tool = tool();
    let file = copies.of(&format!("{IMAGES}/IPTC.jpg"));
    let fields = read(&tool, &file).fields;
    let other = copies.of(&format!("{IMAGES}/GPS.jpg"));
    let other_fields = read(&tool, &other).fields;
    assert!(
        tool.verify_copy(&file, &other, &other_fields, None).is_err(),
        "another image"
    );
    assert!(
        tool.verify_copy(&file, &file, &other_fields, None).is_err(),
        "other fields"
    );

    let program = assets().path(AssetId::ExifTool).unwrap();
    let stripped = copies.path("stripped.jpg");
    let done = Command::new(program)
        .args(["-IPTC:City=", "-o"])
        .args([&stripped, &file])
        .output()
        .unwrap();
    assert!(done.status.success());
    assert_eq!(read(&tool, &stripped).fields, fields);
    assert!(
        tool.verify_copy(&file, &stripped, &fields, None).is_err(),
        "a lost field"
    );
}

#[test]
#[ignore = "needs .local"]
fn old_iptc_texts_are_converted_or_left_alone() {
    let copies = Copies::new();
    let tool = tool();
    let program = assets().path(AssetId::ExifTool).unwrap();
    let make = |name: &str, arguments: &[&str]| {
        let file = copies.path(name);
        fs::copy(sample(&format!("{IMAGES}/IPTC.jpg")), &file).unwrap();
        let done = Command::new(&program)
            .args(["-overwrite_original", "-charset", "utf8"])
            .args(arguments)
            .arg(&file)
            .output()
            .unwrap();
        assert!(done.status.success());
        file
    };
    let fields = korean(PhotoFormat::Jpeg);
    let unknown = make("unknown.jpg", &["-IPTC:City=Z\u{fc}rich"]);
    let error = tool
        .write_copy(&unknown, &copies.path("a.tmp.jpg"), &fields, None)
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::FormatUnsupported);
    assert!(!copies.path("a.tmp.jpg").exists());

    let declared = make(
        "declared.jpg",
        &["-IPTC:CodedCharacterSet=ESC . A", "-IPTC:City=Z\u{fc}rich"],
    );
    let copy = copies.path("b.tmp.jpg");
    tool.write_copy(&declared, &copy, &fields, None).unwrap();
    tool.verify_copy(&declared, &copy, &fields, None).unwrap();
}

#[test]
#[ignore = "needs .local"]
fn sidecars_are_made_and_changed() {
    let copies = Copies::new();
    let tool = tool();
    let (new, next) = (copies.path("사진.xmp"), copies.path("next.xmp"));
    let mut fields = korean(PhotoFormat::Raw);
    tool.create_sidecar(&new, &fields).unwrap();
    assert_eq!(tool.read_fields(&new).unwrap(), fields);
    assert_eq!(
        tool.create_sidecar(&new, &fields).unwrap_err().code,
        ErrorCode::FileChanged
    );
    fields.xmp_subject = words(&["바다"]);
    fields.xmp_description = None;
    tool.write_copy(&new, &next, &fields, None).unwrap();
    tool.verify_copy(&new, &next, &fields, None).unwrap();
}

#[test]
#[ignore = "needs .local"]
fn raw_files_give_their_largest_jpeg() {
    let copies = Copies::new();
    let tool = tool();
    let preview = |name: &str| tool.raw_preview(&copies.of(&format!("{IMAGES}/{name}")));
    assert!(preview("FujiFilm.raf").unwrap().len() > 10_000);
    assert!(preview("Panasonic.rw2").unwrap().len() > 10_000);
    // The previews of the other samples were replaced by a few words of text.
    assert_eq!(
        preview("CanonRaw.cr3").unwrap_err().code,
        ErrorCode::FormatUnsupported
    );
}

#[test]
#[ignore = "needs .local"]
fn a_killed_process_is_started_again() {
    let copies = Copies::new();
    let file = copies.of(&format!("{IMAGES}/GPS.jpg"));
    let tool = tool();
    read(&tool, &file);
    tool.kill_for_test();
    read(&tool, &file);
}

/// In place of ExifTool, a program that ends at once.
struct Dying;

impl AssetStore for Dying {
    fn list(&self) -> Vec<AssetInfo> {
        Vec::new()
    }

    fn path(&self, _: AssetId) -> Option<PathBuf> {
        Some(r"C:\Windows\System32\where.exe".into())
    }

    fn folder(&self) -> &Path {
        Path::new("")
    }

    fn remove_if_damaged(&self, _: AssetId) -> AppResult<bool> {
        Ok(false)
    }

    fn received(&self, _: AssetId) -> u64 {
        0
    }

    fn download(&self, _: AssetId, _: &dyn Fn(u64), _: &AtomicBool) -> AppResult<()> {
        unreachable!()
    }

    fn import(&self, _: AssetId, _: PathBuf) -> AppResult<()> {
        unreachable!()
    }
}

#[test]
fn a_process_that_dies_is_no_damaged_photo() {
    let folder = tempfile::tempdir().unwrap();
    let photo = folder.path().join("private name.jpg");
    fs::write(&photo, "photo").unwrap();
    let tool = ExifTool::new(Arc::new(Dying));
    let fields = WritableFields {
        xmp_subject: Some(vec!["바다".to_owned()]),
        ..WritableFields::default()
    };
    for error in [
        tool.read_fields(&photo).unwrap_err(),
        tool.write_copy(&photo, &folder.path().join("copy.jpg"), &fields, None)
            .unwrap_err(),
    ] {
        assert_eq!(error.code, ErrorCode::Internal);
        assert!(
            error.detail.starts_with("exiftool stopped: exit code: 2"),
            "{error}"
        );
        assert!(!tool.last_words_for_test().is_empty());
    }
    assert_eq!(fs::read(&photo).unwrap(), b"photo");
}
