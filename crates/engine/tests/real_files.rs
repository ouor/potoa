//! The import with the real ExifTool on copies of the public photos in `.local/photos/coco`:
//! `cargo test -p potoa-engine --test real_files -- --ignored --nocapture`.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod library_app;

use std::{fs, path::PathBuf, sync::Arc, time::Instant};

use library_app::App;
use potoa_assets::Assets;
use potoa_core::{ports::MetadataTool, save::WritableFields};
use potoa_exiftool::ExifTool;
use potoa_platform::WindowsFiles;

fn local() -> PathBuf {
    let shared = std::env::var_os("POTOA_DEV_ASSETS").map(PathBuf::from);
    shared.unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.local")))
}

#[test]
#[ignore = "needs ExifTool and the photos in .local"]
fn real_photos_come_in_once_and_keep_their_identity() {
    let tool = Arc::new(ExifTool::new(Arc::new(Assets::new(&local(), &local()).unwrap())));
    let app = App::with_real(Arc::new(WindowsFiles), tool.clone());
    let mut copied = 0;
    for entry in fs::read_dir(local().join("photos/coco")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|extension| extension == "jpg") {
            fs::copy(&path, app.photos().join(path.file_name().unwrap())).unwrap();
            copied += 1;
        }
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
    tool.write_copy(&tagged, &copy, &fields).unwrap();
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
