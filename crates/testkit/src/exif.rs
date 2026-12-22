//! Comparing photo files with the real ExifTool, without any code of the app.

use std::{collections::BTreeMap, path::Path, process::Command};

use serde_json::Value;

/// All tags and warnings of a photo. A name can have several values.
#[derive(Debug)]
pub struct PhotoTags {
    pub file: String,
    tags: BTreeMap<String, Vec<Value>>,
}

const WARNING: &str = "ExifTool:Warning";

/// `photos` is a file or a folder. Left out: where the tags lie in the file, who wrote the
/// XMP last, and empty IPTC blocks.
pub fn all_tags(exiftool: &Path, photos: &Path) -> Vec<PhotoTags> {
    let done = Command::new(exiftool)
        .args(["-j", "-G1:4", "-a", "-b", "-n"])
        .args(["-All:All", "-IPTC", "--System:All"])
        .args(["-api", "RequestTags=IPTCDigest", "-fileOrder", "FileName"])
        .args(["-charset", "filename=UTF8"])
        .arg(photos)
        .output()
        .expect("exiftool runs");
    let files: Vec<BTreeMap<String, Value>> =
        serde_json::from_slice(&done.stdout).expect("exiftool answers with JSON");
    files.into_iter().map(photo_tags).collect()
}

fn photo_tags(found: BTreeMap<String, Value>) -> PhotoTags {
    const LEFT_OUT: [&str; 6] = [
        "Offset",
        "Offsets",
        "Start",
        "XMPToolkit",
        "HasExtendedXMP",
        "SourceFile",
    ];
    let has_empty_iptc = found.get("IPTC:IPTC").is_some_and(|block| block == "");
    let mut tags: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for (name, value) in &found {
        let is_empty_iptc =
            has_empty_iptc && ["IPTC:IPTC", "File:CurrentIPTCDigest"].contains(&name.as_str());
        if is_empty_iptc || LEFT_OUT.iter().any(|end| name.ends_with(end)) {
            continue;
        }
        // Which of two equal names is called "Copy1" depends on the order in the file.
        let parts = name.split(':').filter(|part| !part.starts_with("Copy"));
        tags.entry(parts.collect::<Vec<_>>().join(":"))
            .or_default()
            .push(value.clone());
    }
    tags.values_mut()
        .for_each(|values| values.sort_by_key(Value::to_string));
    PhotoTags {
        file: found["SourceFile"].to_string(),
        tags,
    }
}

impl PhotoTags {
    pub fn has_warning(&self, text: &str) -> bool {
        self.values(WARNING).iter().any(|warning| warning == text)
    }

    /// One line for each tag that is not the same in `after`. Warnings may disappear, because
    /// ExifTool writes some files in a better order.
    pub fn differences(&self, after: &Self) -> Vec<String> {
        let mut names: Vec<_> = self.tags.keys().chain(after.tags.keys()).collect();
        names.sort();
        names.dedup();
        let is_same = |name: &str| {
            let (old, new) = (self.values(name), after.values(name));
            old == new || name == WARNING && new.iter().all(|warning| old.contains(warning))
        };
        let line = |name: &String| {
            let (old, new) = (self.values(name), after.values(name));
            format!("{}: {name}: {old:?} -> {new:?}", self.file)
        };
        names
            .into_iter()
            .filter(|name| !is_same(name))
            .map(line)
            .collect()
    }

    fn values(&self, name: &str) -> &[Value] {
        self.tags.get(name).map_or(&[], Vec::as_slice)
    }
}
