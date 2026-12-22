//! The same measurements as `tools/model-bench/face_bench.py` and `child_faces.py`, on the
//! same public photos.
//! `cargo test --release -p potoa-faces -- --ignored --nocapture`

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

use potoa_assets::Assets;
use potoa_core::{
    faces::{Embedding, GroupingScores, group},
    ids::FaceId,
    ports::{DetectedFace, FaceAnalyzer, RgbImage},
};
use potoa_faces::FaceModels;

const FEWEST_PHOTOS: usize = 4;
const MOST_PHOTOS: usize = 8;
const PEOPLE: usize = 200;

fn assets() -> PathBuf {
    std::env::var_os("POTOA_DEV_ASSETS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local"),
        PathBuf::from,
    )
}

fn sorted(folder: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    paths.sort();
    paths
}

fn open(path: &Path) -> RgbImage {
    let image = image::open(path).unwrap().into_rgb8();
    RgbImage {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    }
}

fn from_centre(face: &DetectedFace) -> f32 {
    let area = face.area;
    (area.left + area.width / 2.0 - 0.5).hypot(area.top + area.height / 2.0 - 0.5)
}

fn models() -> FaceModels {
    FaceModels::load(&Assets::new(&assets(), &assets()).unwrap()).unwrap()
}

#[test]
#[ignore = "needs .local"]
fn groups_are_as_good_as_with_opencv() {
    let models = models();
    let mut people: Vec<Vec<PathBuf>> = sorted(&assets().join("faces/lfw/lfw_funneled"))
        .iter()
        .filter(|path| path.is_dir())
        .map(|path| sorted(path))
        .filter(|photos| photos.len() >= FEWEST_PHOTOS)
        .collect();
    let every = (people.len() / PEOPLE).max(1);
    people = people.into_iter().step_by(every).take(PEOPLE).collect();

    let (mut found, mut person_of, mut missed) = (Vec::new(), Vec::new(), 0);
    let start = Instant::now();
    for (person, photos) in people.iter().enumerate() {
        for photo in photos.iter().take(MOST_PHOTOS) {
            let faces = models.analyze(&open(photo)).unwrap();
            let middle = faces
                .into_iter()
                .min_by(|a, b| from_centre(a).total_cmp(&from_centre(b)));
            let Some(face) = middle else {
                missed += 1;
                continue;
            };
            found.push((FaceId(found.len() as u32), Embedding::telling(face.vector)));
            person_of.push(person);
        }
    }
    let each = start.elapsed() / found.len() as u32;
    eprintln!(
        "{} faces of {} people, {missed} missed, {each:?} each",
        found.len(),
        people.len()
    );

    let pairs = |size: usize| size * (size - 1) / 2;
    let size_of = |person| person_of.iter().filter(|other| **other == person).count();
    let same: usize = (0..people.len())
        .map(|person| pairs(size_of(person).max(1)))
        .sum();
    let chosen = GroupingScores::default().join;
    for join in [chosen - 0.05, chosen, chosen + 0.05] {
        let groups = group(found.clone(), &[], join, &|| true).unwrap();
        let (mut joined, mut right) = (0, 0);
        for group in &groups {
            joined += pairs(group.len());
            for (index, a) in group.iter().enumerate() {
                let person = person_of[a.0 as usize];
                right += group[index + 1..]
                    .iter()
                    .filter(|b| person_of[b.0 as usize] == person)
                    .count();
            }
        }
        let (precision, recall) = (right as f64 / joined as f64, right as f64 / same as f64);
        eprintln!(
            "{join}: {} groups, precision {precision:.4}, recall {recall:.4}",
            groups.len()
        );
        if join == chosen {
            assert!(precision > 0.99 && recall > 0.94);
        }
    }
}

/// Nearly every photo shows another child; some 40 faces are of one that was seen before.
#[test]
#[ignore = "needs .local"]
fn children_are_not_mixed_up() {
    let models = models();
    let photos = sorted(&assets().join("photos/coco-kids"));
    let (mut found, mut apart) = (Vec::new(), Vec::new());
    for photo in photos
        .iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "jpg"))
    {
        let first = found.len() as u32;
        for face in models.analyze(&open(photo)).unwrap() {
            let id = found.len() as u32;
            apart.extend((first..id).map(|other| (FaceId(other), FaceId(id))));
            found.push((FaceId(id), Embedding::telling(face.vector)));
        }
    }
    let faces = found.len();
    let groups = group(found, &apart, GroupingScores::default().join, &|| true).unwrap();
    let biggest = groups.iter().map(Vec::len).max().unwrap();
    eprintln!("{faces} faces in {} groups, up to {biggest} in one", groups.len());
    assert!(faces > 800 && faces - groups.len() < faces / 10 && biggest < 8);
}

/// Stored with every scan: another name for the same files would stop all face jobs.
#[test]
#[ignore = "needs .local"]
fn the_models_keep_their_name() {
    assert_eq!(models().models(), "yunet-2026may+sface-2021dec");
}
