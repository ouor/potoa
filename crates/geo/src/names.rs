//! Which words are places, also in the short forms people use.

use std::collections::HashSet;

use crate::{korea, world::World};

/// Ends of official names, longest first: "제주특별자치도" is also "제주".
const ENDS: [&str; 15] = [
    "특별자치도",
    "특별자치시",
    "특별시",
    "광역시",
    "공화국",
    "제도",
    "도",
    "시",
    "군",
    "구",
    "현",
    "부",
    "성",
    "주",
    "섬",
];

const PROVINCES: [(&str, &str); 6] = [
    ("충청북도", "충북"),
    ("충청남도", "충남"),
    ("전라남도", "전남"),
    ("경상북도", "경북"),
    ("경상남도", "경남"),
    ("전북특별자치도", "전라북도"),
];

/// Everyday words that are places too. Someone who asks for "공주" wants a princess.
const ORDINARY_WORDS: [&str; 15] = [
    "고령", "공주", "구리", "남구", "동구", "북구", "사천", "상주", "서구", "양산", "이천", "장수", "중구",
    "진주", "화성",
];

/// Names of two letters outside Korea are too often ordinary words, like "나라" (Nara) or
/// "머리" (Moray). These are not.
const SHORT_FOREIGN_NAMES: [&str; 9] = [
    "교토", "뉴욕", "다낭", "도쿄", "발리", "방콕", "세부", "파리", "푸껫",
];

pub fn collect(korea: &korea::Data, world: &World) -> HashSet<String> {
    let mut names: HashSet<String> = ["한국", "남한", "북한"].map(str::to_owned).into();
    for (official, short) in PROVINCES {
        names.extend([official.to_owned(), short.to_owned()]);
    }
    for area in &korea.areas {
        for name in std::iter::once(&area.region).chain(&area.city) {
            add(&mut names, name);
            // "제주도", "서울시"
            for (end, short_end) in [
                ("특별자치도", "도"),
                ("특별자치시", "시"),
                ("특별시", "시"),
                ("광역시", "시"),
            ] {
                if let Some(short) = name.strip_suffix(end) {
                    names.insert(format!("{short}{short_end}"));
                }
            }
        }
    }
    names.retain(|name| name.chars().count() >= 2 && !ORDINARY_WORDS.contains(&name.as_str()));

    let mut foreign = HashSet::new();
    for region in world.regions() {
        names.insert(region.country_name.clone());
        if let Some(name) = &region.name {
            add(&mut foreign, name);
        }
    }
    foreign.retain(|name| name.chars().count() >= 3);
    names.extend(foreign);
    names.extend(SHORT_FOREIGN_NAMES.map(str::to_owned));
    names
}

fn add(names: &mut HashSet<String>, name: &str) {
    names.insert(name.to_owned());
    if let Some(short) = ENDS.iter().find_map(|end| name.strip_suffix(end)) {
        names.insert(short.trim().to_owned());
    }
}
