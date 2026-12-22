//! Writing the fields of the app into a copy, and proving that nothing else changed.

use std::collections::BTreeMap;

use potoa_core::{
    AppError, AppResult, ErrorCode,
    photo::PhotoFormat,
    save::{JpegBlocks, WritableFields},
};

use serde_json::Value;

use crate::{
    read::iptc_block,
    tags::{
        CAPTION, CHARACTER_SET, CURRENT_DIGEST, DESCRIPTION, DIGEST, IPTC, KEYWORDS, SUBJECT, Tags,
        XP_KEYWORDS, binary,
    },
};

/// How the file says "UTF-8".
const UTF8: &str = "\u{1b}%G";

/// Assignments that turn the fields of `current`, and its `blocks` if there are any, into
/// the wanted ones. What is right already is not touched. Empty when there is nothing to
/// do. `current` was read with [`iptc_arguments`](crate::read::iptc_arguments).
pub fn assignments(
    current: &Tags,
    wanted: &WritableFields,
    blocks: Option<&JpegBlocks>,
) -> AppResult<Vec<Vec<u8>>> {
    let is_jpeg = current.format() == Some(PhotoFormat::Jpeg);
    if !is_jpeg && has_jpeg_fields(wanted) {
        return Err(AppError::new(
            ErrorCode::FormatUnsupported,
            "field of another format",
        ));
    }
    let mut arguments = Vec::new();
    let now = current.fields();
    let mut block = None;
    if let Some(blocks) = blocks {
        let now = iptc_block(current);
        if now.iptc != blocks.iptc {
            block = Some(match &blocks.iptc {
                Some(iptc) => {
                    let bytes = binary(iptc).unwrap_or_else(|| iptc.clone().into_bytes());
                    [b"-IPTC=", &bytes[..]].concat()
                }
                None => b"-IPTC:All=".to_vec(),
            });
        }
        if now.iptc_digest != blocks.iptc_digest {
            text(&mut arguments, DIGEST, &blocks.iptc_digest);
        }
    } else if now.iptc_keywords != wanted.iptc_keywords || now.iptc_caption != wanted.iptc_caption {
        arguments.extend(use_utf8(current)?);
        list(&mut arguments, KEYWORDS, &wanted.iptc_keywords);
        text(&mut arguments, CAPTION, &wanted.iptc_caption);
        if has_current_digest(current) {
            arguments.push(format!("-{DIGEST}=new"));
        }
    }
    if now.xmp_subject != wanted.xmp_subject {
        list(&mut arguments, SUBJECT, &wanted.xmp_subject);
    }
    if now.xmp_description != wanted.xmp_description {
        text(&mut arguments, DESCRIPTION, &wanted.xmp_description);
    }
    if now.xp_keywords != wanted.xp_keywords {
        text(&mut arguments, XP_KEYWORDS, &wanted.xp_keywords);
    }
    Ok(arguments
        .into_iter()
        .map(String::into_bytes)
        .chain(block)
        .collect())
}

pub fn has_jpeg_fields(fields: &WritableFields) -> bool {
    fields.iptc_keywords.is_some() || fields.iptc_caption.is_some() || fields.xp_keywords.is_some()
}

/// IPTC has one character set for all its texts, so old ones may need a conversion.
fn use_utf8(current: &Tags) -> AppResult<Vec<String>> {
    let set_utf8 = format!("-{CHARACTER_SET}=UTF8");
    let is_plain = |(name, value): (&String, &Value)| !name.starts_with("IPTC:") || is_ascii(value);
    match current.text(CHARACTER_SET) {
        Some(UTF8) => Ok(Vec::new()),
        _ if current
            .0
            .iter()
            .filter(|(name, _)| ![CHARACTER_SET, IPTC].contains(&name.as_str()))
            .all(is_plain) =>
        {
            Ok(vec![set_utf8])
        }
        Some(_) => Ok(vec![
            "-tagsFromFile".to_owned(),
            "@".to_owned(),
            "-IPTC:all".to_owned(),
            // The caller writes these two itself. Copies would be added to its list.
            format!("--{KEYWORDS}"),
            format!("--{CAPTION}"),
            set_utf8,
        ]),
        // A wrong guess would destroy the old texts for the programs that wrote them.
        None => Err(AppError::new(
            ErrorCode::FormatUnsupported,
            "IPTC without a character set",
        )),
    }
}

fn is_ascii(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().all(is_ascii),
        // Base64 stands for bytes that are no text.
        other => other
            .as_str()
            .is_none_or(|text| text.is_ascii() && binary(text).is_none()),
    }
}

fn list(arguments: &mut Vec<String>, tag: &str, wanted: &Option<Vec<String>>) {
    match wanted.as_deref() {
        None | Some([]) => arguments.push(format!("-{tag}=")),
        Some(items) => arguments.extend(items.iter().map(|item| assignment(tag, item))),
    }
}

fn text(arguments: &mut Vec<String>, tag: &str, wanted: &Option<String>) {
    arguments.push(match wanted.as_deref() {
        None => format!("-{tag}="),
        Some(value) => assignment(tag, value),
    });
}

fn assignment(tag: &str, value: &str) -> String {
    // Without the caret an empty value removes the tag.
    let equals = if value.is_empty() { "^=" } else { "=" };
    format!("-{tag}{equals}{value}")
}

/// The first tag of `source` that `copy` does not repeat, apart from the fields of the
/// app. Both come from a complete dump with binary values. The digest has its own check,
/// [`keeps_digest`], and the IPTC of a restored file is
/// compared as a whole.
pub fn first_loss(source: &Tags, copy: &Tags, is_restored: bool) -> Option<String> {
    let mut left = values_by_name(copy);
    let has_exif = left.keys().any(|name| name.starts_with("IFD0:"));
    let source = values_by_name(source);
    let fillers = exif_fillers(&source);
    let is_filler = |name: &str, values: &[&Value]| {
        let filler = fillers.iter().find(|(filler, _)| *filler == name);
        filler.is_some_and(|(_, usual)| values.iter().all(|value| value.as_str() == Some(usual)))
    };
    source
        .into_iter()
        .filter(|(name, _)| !(is_restored && name.starts_with("IPTC:")))
        .filter(|(name, values)| !may_change(name) && (has_exif || !is_filler(name, values)))
        .find(|(name, values)| {
            let found = left.entry(name.clone()).or_default();
            if REPEATED.contains(&name.as_str()) {
                return !values.iter().all(|value| found.contains(value));
            }
            // Every value has to be found once more, in any order.
            !values.iter().all(|value| {
                let at = found.iter().position(|other| other == value);
                at.map(|at| found.swap_remove(at)).is_some()
            })
        })
        .map(|(name, _)| name)
}

/// A WebP with metadata says its size twice, and one without only once.
const REPEATED: [&str; 2] = ["RIFF:ImageWidth", "RIFF:ImageHeight"];

/// Also when there is no IPTC block yet that it could contradict.
fn has_current_digest(tags: &Tags) -> bool {
    let Some(digest) = tags.text(DIGEST) else {
        return false;
    };
    tags.text(CURRENT_DIGEST).is_none_or(|current| current == digest)
}

/// A digest that was right has to be right again. Any other one is not the app's business.
pub fn keeps_digest(source: &Tags, copy: &Tags) -> bool {
    if has_current_digest(source) {
        has_current_digest(copy)
    } else {
        source.text(DIGEST) == copy.text(DIGEST)
    }
}

/// ExifTool adds these when XPKeywords is the first EXIF field of a file, and removes them
/// with it. Other values are the photo's own.
fn exif_fillers(source: &BTreeMap<String, Vec<&Value>>) -> [(&'static str, String); 4] {
    let jfif = |name: &str| source.get(name)?.first()?.as_str();
    let resolution = |name| jfif(name).unwrap_or("72").to_owned();
    // JFIF counts the units from 0, EXIF from 1.
    let unit = jfif("JFIF:ResolutionUnit").and_then(|unit| unit.parse::<u8>().ok());
    [
        ("IFD0:XResolution", resolution("JFIF:XResolution")),
        ("IFD0:YResolution", resolution("JFIF:YResolution")),
        (
            "IFD0:ResolutionUnit",
            (unit.unwrap_or(1).saturating_add(1)).to_string(),
        ),
        ("IFD0:YCbCrPositioning", "1".to_owned()),
    ]
}

/// "IFD0:Copy1:Make" and "IFD0:Make" are two values of one name. Which one is called the
/// copy depends on the other tags in the file.
fn values_by_name(tags: &Tags) -> BTreeMap<String, Vec<&Value>> {
    let mut values: BTreeMap<String, Vec<&Value>> = BTreeMap::new();
    for (name, value) in &tags.0 {
        let parts = name.split(':').filter(|part| !is_copy_number(part));
        values
            .entry(parts.collect::<Vec<_>>().join(":"))
            .or_default()
            .push(value);
    }
    values
}

fn is_copy_number(part: &str) -> bool {
    part.strip_prefix("Copy")
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Fields of the app, and values that describe the file's layout instead of the photo.
fn may_change(name: &str) -> bool {
    const FIELDS: [&str; 5] = [SUBJECT, DESCRIPTION, KEYWORDS, CAPTION, XP_KEYWORDS];
    const LAYOUT: [&str; 12] = [
        CHARACTER_SET,
        // Everything in it is compared by itself.
        IPTC,
        "IPTC:ApplicationRecordVersion",
        "XMP-x:XMPToolkit",
        "XMP-xmpNote:HasExtendedXMP",
        CURRENT_DIGEST,
        DIGEST,
        // Gone when XPKeywords was the only EXIF field.
        "File:ExifByteOrder",
        "File:FileType",
        "RIFF:WebP_Flags",
        "QuickTime:MediaDataSize",
        "QuickTime:MediaDataOffset",
    ];
    // Computed from the others.
    name.starts_with("Composite:")
        || FIELDS.contains(&name)
        || LAYOUT.contains(&name)
        || ["Offset", "Offsets", "Start"]
            .iter()
            .any(|end| name.ends_with(end))
}
