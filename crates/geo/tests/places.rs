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

#[test]
#[ignore = "needs .local"]
fn coordinates_have_korean_names() {
    let places = places();
    for (what, latitude, longitude, expected) in [
        ("경복궁", 37.5796, 126.9770, "대한민국/서울특별시/종로구"),
        ("해운대 해변", 35.1587, 129.1604, "대한민국/부산광역시/해운대구"),
        (
            "성산일출봉",
            33.4581,
            126.9425,
            "대한민국/제주특별자치도/서귀포시",
        ),
        ("한라수목원", 33.4700, 126.4930, "대한민국/제주특별자치도/제주시"),
        ("정부세종청사", 36.5040, 127.2650, "대한민국/세종특별자치시/-"),
        ("경포해변", 37.8056, 128.9080, "대한민국/강원특별자치도/강릉시"),
        (
            "전주한옥마을",
            35.8150,
            127.1530,
            "대한민국/전북특별자치도/전주시",
        ),
        ("독도", 37.2412, 131.8671, "대한민국/경상북도/울릉군"),
        ("인천공항", 37.4602, 126.4407, "대한민국/인천광역시/중구"),
        ("쓰시마", 34.2040, 129.2880, "일본/나가사키현/-"),
        ("평양", 39.0194, 125.7381, "북한/평양직할시/-"),
        ("도쿄 타워", 35.6586, 139.7454, "일본/도쿄도/-"),
        ("에펠탑", 48.8584, 2.2945, "프랑스/파리/-"),
        ("타임스 스퀘어", 40.7580, -73.9855, "미국/뉴욕/-"),
        ("오페라 하우스", -33.8568, 151.2153, "호주/뉴사우스웨일스/-"),
        ("피지", -17.8000, 178.0000, "피지"),
        ("타이베이", 25.0339, 121.5645, "대만"),
        ("싱가포르", 1.2868, 103.8545, "싱가포르"),
    ] {
        let at = Coordinates { latitude, longitude };
        let found = places.lookup(at).unwrap();
        let part = |name: Option<String>| name.unwrap_or("-".to_owned());
        let text = format!("{}/{}/{}", found.country, part(found.region), part(found.city));
        println!("{what}: {} {text}", found.country_code);
        assert!(text.starts_with(expected), "{what}: {text}");
    }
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
    let start = std::time::Instant::now();
    for index in 0..15_000 {
        let step = f64::from(index % 150) / 100.0;
        let at = if index % 3 == 0 {
            Coordinates {
                latitude: 35.0 + step,
                longitude: 139.0,
            }
        } else {
            Coordinates {
                latitude: 35.5 + step,
                longitude: 127.5,
            }
        };
        places.lookup(at);
    }
    println!("lookups {:?}", start.elapsed());
}
