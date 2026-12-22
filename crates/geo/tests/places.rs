//! With the real data: `cargo test -p potoa-geo -- --ignored`.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

use std::path::{Path, PathBuf};

use potoa_assets::Assets;
use potoa_core::{
    photo::Coordinates,
    ports::{AssetId, AssetStore, PlaceLookup},
};
use potoa_geo::Places;

fn places() -> Places {
    let local = std::env::var_os("POTOA_DEV_ASSETS").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.local"),
        PathBuf::from,
    );
    let data = Assets::new(&local, &local).unwrap().path(AssetId::PlaceData);
    Places::open(&data.unwrap()).unwrap()
}

/// Every line: what it is, coordinates, and what the name starts with.
const SAMPLES: &str = include_str!("samples.txt");

#[test]
#[ignore = "needs .local"]
fn coordinates_have_korean_names() {
    let places = places();
    let mut wrong = Vec::new();
    for line in SAMPLES.lines() {
        let [what, at, expected] = line.split('|').collect::<Vec<_>>()[..] else {
            panic!("{line}");
        };
        let (latitude, longitude) = at.split_once(',').unwrap();
        let at = Coordinates {
            latitude: latitude.parse().unwrap(),
            longitude: longitude.parse().unwrap(),
        };
        let found = places.lookup(at).unwrap();
        let parts = [Some(found.country), found.region, found.city];
        let text = parts.into_iter().flatten().collect::<Vec<_>>().join(" ");
        println!("{what}: {text}");
        if !text.starts_with(expected) {
            wrong.push(format!("{what}: {text}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    for (latitude, longitude) in [(30.0, -40.0), (0.0, 0.0), (36.0, 124.0)] {
        assert_eq!(
            places.lookup(Coordinates { latitude, longitude }),
            None,
            "in the sea"
        );
    }
}

#[test]
#[ignore = "needs .local"]
fn words_that_are_places() {
    let places = places();
    for word in [
        "제주",
        "제주도",
        "서울",
        "서울시",
        "서울특별시",
        "강원도",
        "경남",
        "경상남도",
        "부산",
        "해운대",
        "해운대구",
        "수원",
        "전라북도",
        "전라남도",
        "광주",
        "교토",
        "피렌체",
        "한국",
        "일본",
        "도쿄",
        "오사카",
        "파리",
        "하와이",
        "캘리포니아",
        "베트남",
    ] {
        assert!(places.is_place(word), "{word}");
    }
    for word in [
        "",
        "바다",
        "공주",
        "진주",
        "나라",
        "머리",
        "우리",
        "음식",
        "강아지",
        "도",
        "산",
        "마당",
        "꽃",
    ] {
        assert!(!places.is_place(word), "{word}");
    }
}

#[test]
#[ignore = "needs .local; prints the time"]
fn fifteen_thousand_lookups_are_quick() {
    let start = std::time::Instant::now();
    let places = places();
    println!("open {:?}", start.elapsed());
    for (what, latitude, longitude) in [
        ("Korea", 35.5, 127.5),
        ("Japan", 35.0, 139.0),
        ("France", 48.0, 2.3),
        ("Alaska", 61.0, -150.0),
        ("Atlantic", 30.0, -40.0),
    ] {
        let start = std::time::Instant::now();
        for index in 0..1_000 {
            let step = f64::from(index % 150) / 100.0;
            places.lookup(Coordinates {
                latitude: latitude + step,
                longitude,
            });
        }
        println!("{what}: {:?} for one photo", start.elapsed() / 1_000);
    }
}
