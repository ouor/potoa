//! The import with the real ExifTool on copies of the public photos in `.local/photos/coco`:
//! `cargo test -p potoa-engine --test real_files -- --ignored --nocapture`.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod library_app;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::Instant,
};

use library_app::App;
use potoa_assets::Assets;
use potoa_core::{
    ports::{AssetId, AssetStore, MetadataTool},
    save::WritableFields,
};
use potoa_exiftool::ExifTool;
use potoa_geo::Places;
use potoa_platform::WindowsFiles;

fn local() -> PathBuf {
    let shared = std::env::var_os("POTOA_DEV_ASSETS").map(PathBuf::from);
    shared.unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.local")))
}

fn asset(id: AssetId) -> PathBuf {
    Assets::new(&local(), &local()).unwrap().path(id).unwrap()
}

fn real_app(tool: Arc<ExifTool>) -> App {
    let places = Places::open(&asset(AssetId::PlaceData)).unwrap();
    App::with_real(Arc::new(WindowsFiles), tool, Arc::new(places))
}

fn originals(folder: &Path) -> Vec<PathBuf> {
    let paths = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let mut photos: Vec<_> = paths
        .filter(|path| path.extension().is_some_and(|extension| extension == "jpg"))
        .collect();
    photos.sort();
    photos
}

/// What ExifTool writes, the latitude and longitude, the date in the app and its place.
type Case = (
    &'static [&'static str],
    Option<(f64, f64)>,
    Option<&'static str>,
    &'static [&'static str],
);

/// Like cameras do: a number without a sign, and the half of the earth.
fn gps((latitude, longitude): (f64, f64)) -> [String; 4] {
    let half = |number: f64, plus: char, minus: char| if number < 0.0 { minus } else { plus };
    [
        format!("-EXIF:GPSLatitude={}", latitude.abs()),
        format!("-EXIF:GPSLatitudeRef={}", half(latitude, 'N', 'S')),
        format!("-EXIF:GPSLongitude={}", longitude.abs()),
        format!("-EXIF:GPSLongitudeRef={}", half(longitude, 'E', 'W')),
    ]
}

/// What cameras of the world write. The date in the app is the one on the camera's clock,
/// whatever the time zone says.
#[test]
#[ignore = "needs ExifTool, place data and the photos in .local"]
fn dates_and_places_of_cameras_around_the_world() {
    let cases: &[Case] = &[
        (
            &[
                "-DateTimeOriginal=2023:05:01 10:00:00",
                "-OffsetTimeOriginal=+09:00",
            ],
            Some((37.5796, 126.9770)),
            Some("2023-05-01T10:00:00"),
            &["대한민국", "서울특별시", "종로구"],
        ),
        // Minutes before midnight, already the next day in Korea and in UTC.
        (
            &[
                "-DateTimeOriginal=2019:12:31 23:30:00",
                "-OffsetTimeOriginal=-05:00",
            ],
            Some((40.7580, -73.9855)),
            Some("2019-12-31T23:30:00"),
            &["미국", "뉴욕주", "맨해튼"],
        ),
        // Minutes after midnight, still the day before in UTC. South.
        (
            &[
                "-DateTimeOriginal=2020:01:01 00:10:00",
                "-OffsetTimeOriginal=+11:00",
            ],
            Some((-33.8568, 151.2153)),
            Some("2020-01-01T00:10:00"),
            &["호주", "뉴사우스웨일스", "시드니"],
        ),
        // South and west.
        (
            &[
                "-DateTimeOriginal=2018:02:10 15:00:00",
                "-OffsetTimeOriginal=-03:00",
            ],
            Some((-22.9519, -43.2105)),
            Some("2018-02-10T15:00:00"),
            &["브라질", "리우데자네이루"],
        ),
        (
            &[
                "-DateTimeOriginal=2017:07:07 07:07:07",
                "-OffsetTimeOriginal=-10:00",
            ],
            Some((21.2766, -157.8278)),
            Some("2017-07-07T07:07:07"),
            &["미국", "하와이", "호놀룰루"],
        ),
        // 45 minutes, and close to the date line.
        (
            &[
                "-DateTimeOriginal=2016:10:10 10:10:10",
                "-OffsetTimeOriginal=+05:45",
            ],
            Some((27.7172, 85.3240)),
            Some("2016-10-10T10:10:10"),
            &["네팔"],
        ),
        (
            &[
                "-DateTimeOriginal=2015:01:02 03:04:05",
                "-OffsetTimeOriginal=+12:00",
            ],
            Some((-17.8, 178.0)),
            Some("2015-01-02T03:04:05"),
            &["피지"],
        ),
        // No time zone, and a GPS time in UTC that must not win.
        (
            &[
                "-DateTimeOriginal=2014:03:01 08:00:00",
                "-GPSDateStamp=2014:02:28",
                "-GPSTimeStamp=23:00:00",
            ],
            Some((35.1587, 129.1604)),
            Some("2014-03-01T08:00:00"),
            &["대한민국", "부산광역시", "해운대구"],
        ),
        (
            &["-CreateDate=2013:06:01 12:00:00"],
            None,
            Some("2013-06-01T12:00:00"),
            &[],
        ),
        // From an editor that writes XMP only.
        (
            &[
                "-XMP-exif:DateTimeOriginal=2012:08:15 09:00:00+02:00",
                "-XMP:GPSLatitude=-33.9249",
                "-XMP:GPSLongitude=18.4241",
            ],
            None,
            Some("2012-08-15T09:00:00"),
            &["남아프리카공화국", "웨스턴케이프", "케이프타운"],
        ),
        // A camera whose clock was never set, without a fix.
        (
            &["-DateTimeOriginal=0000:00:00 00:00:00"],
            Some((0.0, 0.0)),
            None,
            &[],
        ),
        (&["-DateTimeOriginal=2090:01:01 00:00:00"], None, None, &[]),
        (&["-ModifyDate=2011:01:01 00:00:00"], None, None, &[]),
    ];
    let app = real_app(Arc::new(ExifTool::new(Arc::new(
        Assets::new(&local(), &local()).unwrap(),
    ))));
    for (index, photo) in originals(&local().join("photos/coco"))
        .iter()
        .take(cases.len())
        .enumerate()
    {
        // Without digits, which could be read as a date.
        let letter = char::from(b'a' + index as u8);
        let copy = app.photos().join(format!("{letter}.jpg"));
        fs::copy(photo, &copy).unwrap();
        let written = Command::new(asset(AssetId::ExifTool))
            .args(["-overwrite_original", "-q", "-n"])
            .args(cases[index].0)
            .args(cases[index].1.map(gps).into_iter().flatten())
            .arg(&copy)
            .status()
            .unwrap();
        assert!(written.success(), "{letter}");
    }
    app.add(&app.photos());
    let mut found = 0;
    for photo in app.all().photos {
        let detail = app.engine.get_photo(photo).unwrap();
        let path = Path::new(&detail.files[0].path);
        let letter = path.file_stem().unwrap().to_str().unwrap().as_bytes()[0];
        let (written, at, date, place) = cases[usize::from(letter - b'a')];
        let shown = detail.date.map(|date| date.value.to_string());
        println!("{written:?} {at:?}: {shown:?} {:?}", detail.place);
        assert_eq!(shown.as_deref(), date, "{written:?}");
        assert!(
            detail.place.join(" ").starts_with(&place.join(" ")),
            "{:?}",
            detail.place
        );
        assert_eq!(detail.place.is_empty(), place.is_empty());
        found += 1;
    }
    assert_eq!(found, cases.len());
}

/// `POTOA_PHOTOS` can name a folder with other originals, `POTOA_COUNT` another number.
#[test]
#[ignore = "takes a minute; needs ExifTool and the photos in .local"]
fn how_long_an_import_takes() {
    let folder = std::env::var_os("POTOA_PHOTOS").map_or_else(|| local().join("photos/coco"), PathBuf::from);
    let count = std::env::var("POTOA_COUNT").map_or(1_500, |count| count.parse().unwrap());
    let app = real_app(Arc::new(ExifTool::new(Arc::new(
        Assets::new(&local(), &local()).unwrap(),
    ))));
    let originals = originals(&folder);
    let mut bytes = 0;
    for index in 0..count {
        let mut photo = fs::read(&originals[index % originals.len()]).unwrap();
        // Other image data, so that no photo is a copy of another. The import never decodes.
        // FF starts a marker, so the digits must not follow one.
        let digits = format!("{index:08}");
        let middle = photo.len() / 2;
        let plain = photo[middle..]
            .windows(9)
            .position(|bytes| !bytes.contains(&0xFF));
        let at = middle + plain.unwrap() + 1;
        photo[at..at + 8].copy_from_slice(digits.as_bytes());
        bytes += photo.len();
        let month = app.photos().join(format!("folder {}", index % 40));
        fs::create_dir_all(&month).unwrap();
        fs::write(month.join(format!("photo {index}.jpg")), photo).unwrap();
    }
    for what in ["first import", "second look"] {
        let start = Instant::now();
        if what == "first import" {
            app.add(&app.photos());
        } else {
            app.rescan();
        }
        let took = start.elapsed();
        println!(
            "{what} of {count} photos with {} KB each: {took:?}, {:?} for one, {:.1} minutes for 15,000",
            bytes / count / 1000,
            took / count as u32,
            took.as_secs_f64() / count as f64 * 15_000.0 / 60.0,
        );
    }
    assert_eq!(app.engine.list_problem_files().unwrap(), []);
    assert_eq!(app.all().photos.len(), count);
}

#[test]
#[ignore = "needs ExifTool and the photos in .local"]
fn real_photos_come_in_once_and_keep_their_identity() {
    let tool = Arc::new(ExifTool::new(Arc::new(Assets::new(&local(), &local()).unwrap())));
    let app = real_app(tool.clone());
    let originals = originals(&local().join("photos/coco"));
    let copied = originals.len();
    for path in &originals {
        fs::copy(path, app.photos().join(path.file_name().unwrap())).unwrap();
    }
    let time = |what: &str, work: &dyn Fn()| {
        let start = Instant::now();
        work();
        println!("{what}: {:?}", start.elapsed());
    };
    time(&format!("import of {copied} photos"), &|| {
        app.add(&app.photos());
    });
    assert_eq!(app.engine.list_problem_files().unwrap(), []);
    let photos = app.all().photos;
    assert_eq!(photos.len(), copied);
    time("second look", &|| {
        app.rescan();
    });

    // Another program writes a keyword into one photo and renames another.
    let path = |index: usize| {
        let detail = app.engine.get_photo(photos[index]).unwrap();
        assert!(detail.width > 1 && detail.height > 1);
        PathBuf::from(&detail.files[0].path)
    };
    let (tagged, renamed) = (path(0), path(1));
    let fields = WritableFields {
        xmp_subject: Some(vec!["바다".to_owned()]),
        ..WritableFields::default()
    };
    let copy = app.folder.path().join("copy.jpg");
    tool.write_copy(&tagged, &copy, &fields, None).unwrap();
    fs::rename(&copy, &tagged).unwrap();
    fs::rename(&renamed, app.photos().join("다른 이름.jpg")).unwrap();
    time("two changes", &|| {
        app.rescan();
    });
    let mut after = app.all().photos;
    let mut before = photos.clone();
    after.sort_unstable();
    before.sort_unstable();
    assert_eq!(after, before);
    let detail = app.engine.get_photo(photos[0]).unwrap();
    assert_eq!(detail.files[0].original_keywords, ["바다"]);
    let detail = app.engine.get_photo(photos[1]).unwrap();
    assert!(detail.files[0].path.ends_with("다른 이름.jpg"));
}
