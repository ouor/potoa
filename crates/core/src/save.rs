//! Deciding what to write into a file (PRD 4.7). Writing itself is the engine's job.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    ids::{FileId, SaveRunId},
    photo::PhotoFormat,
};

const WORK_PREFIX: &str = ".potoa-";

/// Name of a copy or backup that lies next to a photo while it is being saved. `ending`
/// is "bak" or "tmp.jpg".
pub fn work_name(run: SaveRunId, file: FileId, ending: &str) -> String {
    format!("{WORK_PREFIX}{}-{}.{ending}", run.0, file.0)
}

/// Such a file is never a photo of its own.
pub fn is_work_name(name: &str) -> bool {
    name.starts_with(WORK_PREFIX)
}

/// The photo file that a [`work_name`] belongs to.
pub fn file_of_work_name(name: &str) -> Option<FileId> {
    let (_, rest) = name.strip_prefix(WORK_PREFIX)?.split_once('-')?;
    let (file, _) = rest.split_once('.')?;
    file.parse().ok().map(FileId)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveOptions {
    pub human_only: bool,
    pub google_description: bool,
    pub include_people: bool,
}

/// The fields the app may change, exactly as read. `None`: the field does not exist.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WritableFields {
    pub xmp_subject: Option<Vec<String>>,
    pub iptc_keywords: Option<Vec<String>>,
    /// One semicolon-separated string in the file.
    pub xp_keywords: Option<String>,
    pub xmp_description: Option<String>,
    pub iptc_caption: Option<String>,
}

/// What else a save changes in a JPEG and a restore puts back exactly. ExifTool adds
/// values of its own to an IPTC block and does not take them out again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JpegBlocks {
    /// The whole block as ExifTool gives it, normally in Base64.
    pub iptc: Option<String>,
    /// What Photoshop noted about it.
    pub iptc_digest: Option<String>,
    /// The XMP block has a name that few programs understand. The app repairs it.
    pub has_broken_xmp: bool,
}

impl WritableFields {
    /// All keywords, whichever fields they are in.
    pub fn keywords(&self) -> BTreeSet<String> {
        let xp = self.xp_keywords.as_deref().map(split_xp);
        let fields = [&self.xmp_subject, &self.iptc_keywords, &xp];
        fields.into_iter().flatten().flatten().cloned().collect()
    }
}

#[derive(Debug, Clone)]
pub struct SaveInput<'a> {
    pub format: PhotoFormat,
    pub current: &'a WritableFields,
    /// Keywords the app added to this file earlier. Only these may be removed.
    pub written_by_app: &'a BTreeSet<String>,
    /// Labels to have in the file now, already filtered by state and options.
    pub wanted: &'a BTreeSet<String>,
    pub google_description: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavePlan {
    pub target: WritableFields,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    /// Becomes `written_by_app` after a successful write. Words that were there before
    /// the app came are never part of it.
    pub owned_after: BTreeSet<String>,
    /// The IPTC caption would pass 2,000 bytes, so only XMP gets the description.
    pub caption_too_long: bool,
}

/// `None` when the file already says what it should.
pub fn plan(input: &SaveInput<'_>) -> Option<SavePlan> {
    let current = input.current;
    let jpeg = input.format == PhotoFormat::Jpeg;
    let xp = current.xp_keywords.as_deref().map(split_xp);
    let before = current.keywords();
    let stale: BTreeSet<&String> = input.written_by_app.difference(input.wanted).collect();

    let words = |field: &Option<Vec<String>>| -> Option<Vec<String>> {
        // A new field starts with the words of the others, so that no program that reads
        // only this one shows fewer tags than before.
        let old = field.clone().unwrap_or_else(|| before.iter().cloned().collect());
        // Some programs write a list with one empty word when they mean none.
        let mut words: Vec<String> = old
            .into_iter()
            .filter(|word| !stale.contains(word) && !word.is_empty())
            .collect();
        let missing: Vec<String> = input
            .wanted
            .iter()
            .filter(|word| !words.contains(word))
            .cloned()
            .collect();
        words.extend(missing);
        (!words.is_empty()).then_some(words)
    };

    let mut target = current.clone();
    target.xmp_subject = words(&current.xmp_subject);
    let mut caption_too_long = false;
    let described = |text: Option<&str>| describe(text, input, &stale);
    target.xmp_description = described(current.xmp_description.as_deref());
    if jpeg {
        target.iptc_keywords = words(&current.iptc_keywords).map(|mut words| {
            let old = current.iptc_keywords.iter().flatten().collect::<Vec<_>>();
            words.retain(|word| word.len() <= MAX_IPTC_KEYWORD_BYTES || old.contains(&word));
            words
        });
        target.iptc_keywords = target.iptc_keywords.filter(|words| !words.is_empty());
        let new_xp = words(&xp);
        if new_xp != xp {
            target.xp_keywords = new_xp.map(|words| words.join(";"));
        }
        let old_caption = match &current.iptc_caption {
            None if input.google_description => current.xmp_description.as_deref(),
            caption => caption.as_deref(),
        };
        let caption = described(old_caption);
        caption_too_long = caption != current.iptc_caption
            && caption
                .as_ref()
                .is_some_and(|text| text.len() > MAX_CAPTION_BYTES);
        if !caption_too_long {
            target.iptc_caption = caption;
        }
    }

    let added: Vec<String> = input
        .wanted
        .iter()
        .filter(|word| !before.contains(*word))
        .cloned()
        .collect();
    let kept = input.written_by_app.intersection(input.wanted).cloned();
    (target != *current).then(|| SavePlan {
        target,
        owned_after: kept.chain(added.iter().cloned()).collect(),
        added,
        removed: stale
            .into_iter()
            .filter(|word| before.contains(*word))
            .cloned()
            .collect(),
        caption_too_long,
    })
}

/// Longer ones would be cut, so they are only in the other two fields.
const MAX_IPTC_KEYWORD_BYTES: usize = 64;
const MAX_CAPTION_BYTES: usize = 2_000;

fn split_xp(text: &str) -> Vec<String> {
    let words = text.split(';').map(str::trim).filter(|word| !word.is_empty());
    words.map(str::to_owned).collect()
}

/// The description with one hashtag for each wanted word at its end (PRD SAVE-6). Without
/// `google_description` only hashtags of words that leave the file are taken out.
fn describe(text: Option<&str>, input: &SaveInput<'_>, stale: &BTreeSet<&String>) -> Option<String> {
    let hashtag = |word: &str| format!("#{}", word.split_whitespace().collect::<Vec<_>>().join("_"));
    let ours: BTreeSet<String> = if input.google_description {
        input.written_by_app.iter().map(|word| hashtag(word)).collect()
    } else {
        stale.iter().map(|word| hashtag(word)).collect()
    };
    let old = text.unwrap_or_default();
    // Only at the end, where the app puts them. The user's own words are never searched.
    let mut kept = old;
    while let Some(last) = kept
        .split_whitespace()
        .next_back()
        .filter(|last| ours.contains(*last))
    {
        kept = kept.trim_end().strip_suffix(last).unwrap_or_default();
    }
    let kept = if kept.len() == old.len() {
        old
    } else {
        kept.trim_end()
    };
    let mut result = kept.to_owned();
    if input.google_description {
        for tag in input.wanted.iter().map(|word| hashtag(word)) {
            if !kept.split_whitespace().any(|word| word == tag) {
                if !result.is_empty() {
                    result.push(' ');
                }
                result.push_str(&tag);
            }
        }
    }
    (text == Some(result.as_str()) || !result.is_empty()).then_some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(words: &[&str]) -> BTreeSet<String> {
        words.iter().map(|w| (*w).to_owned()).collect()
    }

    fn list(words: &[&str]) -> Option<Vec<String>> {
        Some(words.iter().map(|w| (*w).to_owned()).collect())
    }

    fn save(
        format: PhotoFormat,
        current: &WritableFields,
        owned: &BTreeSet<String>,
        wanted: &[&str],
        google_description: bool,
    ) -> Option<SavePlan> {
        plan(&SaveInput {
            format,
            current,
            written_by_app: owned,
            wanted: &set(wanted),
            google_description,
        })
    }

    #[test]
    fn work_files_name_their_photo() {
        let name = work_name(SaveRunId(12), FileId(345), "tmp.jpg");
        assert_eq!(name, ".potoa-12-345.tmp.jpg");
        assert!(is_work_name(&name));
        assert_eq!(file_of_work_name(&name), Some(FileId(345)));
        assert_eq!(file_of_work_name(".potoa-notes.txt"), None);
        assert!(!is_work_name("potoa-12-345.jpg"));
    }

    #[test]
    fn a_jpeg_gets_all_keyword_fields_and_a_second_save_changes_nothing() {
        let current = WritableFields {
            xmp_subject: list(&["가족여행"]),
            ..Default::default()
        };
        let first = save(
            PhotoFormat::Jpeg,
            &current,
            &set(&[]),
            &["바다", "사람 2명"],
            false,
        )
        .unwrap();
        let all = list(&["가족여행", "바다", "사람 2명"]);
        assert_eq!(
            (&first.target.xmp_subject, &first.target.iptc_keywords),
            (&all, &all)
        );
        assert_eq!(
            first.target.xp_keywords.as_deref(),
            Some("가족여행;바다;사람 2명")
        );
        assert_eq!(first.owned_after, set(&["바다", "사람 2명"]));
        assert_eq!(first.target.xmp_description, None);
        let again = save(
            PhotoFormat::Jpeg,
            &first.target,
            &first.owned_after,
            &["바다", "사람 2명"],
            false,
        );
        assert_eq!(again, None);
    }

    #[test]
    fn a_word_that_was_there_before_is_never_owned() {
        let current = WritableFields {
            xmp_subject: list(&["바다"]),
            ..Default::default()
        };
        let first = save(PhotoFormat::Png, &current, &set(&[]), &["바다", "음식"], false).unwrap();
        assert_eq!(
            (first.added, first.owned_after.clone()),
            (vec!["음식".into()], set(&["음식"]))
        );
        let cleared = save(PhotoFormat::Png, &first.target, &first.owned_after, &[], false).unwrap();
        assert_eq!(cleared.target.xmp_subject, list(&["바다"]));
    }

    #[test]
    fn hashtags_follow_the_description_once() {
        let current = WritableFields {
            xmp_description: Some("제주 여행".into()),
            ..Default::default()
        };
        let first = save(
            PhotoFormat::Heic,
            &current,
            &set(&[]),
            &["바다", "사람 2명"],
            true,
        )
        .unwrap();
        let text = |plan: &SavePlan| plan.target.xmp_description.clone().unwrap_or_default();
        assert_eq!(text(&first), "제주 여행 #바다 #사람_2명");
        let (saved, owned) = (&first.target, &first.owned_after);
        assert_eq!(
            save(PhotoFormat::Heic, saved, owned, &["바다", "사람 2명"], true),
            None
        );
        let changed = save(PhotoFormat::Heic, saved, owned, &["산", "사람 2명"], true).unwrap();
        assert_eq!(text(&changed), "제주 여행 #사람_2명 #산");
        // Switched off, a word that leaves the file does not stay behind as a hashtag.
        let off = save(PhotoFormat::Heic, saved, owned, &["바다"], false).unwrap();
        assert_eq!(text(&off), "제주 여행 #바다");
    }

    #[test]
    fn an_empty_word_is_no_word() {
        let current = WritableFields {
            xmp_subject: list(&[""]),
            ..Default::default()
        };
        let first = save(PhotoFormat::Jpeg, &current, &set(&[]), &["바다"], false).unwrap();
        let words = list(&["바다"]);
        assert_eq!(
            (first.target.xmp_subject, first.target.iptc_keywords),
            (words.clone(), words)
        );
    }

    #[test]
    fn a_long_keyword_is_not_cut() {
        let long = "가".repeat(22);
        let current = WritableFields::default();
        let first = save(PhotoFormat::Jpeg, &current, &set(&[]), &[&long], false).unwrap();
        assert_eq!(first.target.xmp_subject, list(&[&long]));
        assert_eq!(first.target.iptc_keywords, None);
        let again = save(
            PhotoFormat::Jpeg,
            &first.target,
            &first.owned_after,
            &[&long],
            false,
        );
        assert_eq!(again, None);
    }

    #[test]
    fn a_long_caption_is_not_cut() {
        let current = WritableFields {
            xmp_description: Some("가".repeat(700)),
            ..Default::default()
        };
        let result = save(PhotoFormat::Jpeg, &current, &set(&[]), &["바다"], true).unwrap();
        assert!(result.caption_too_long);
        assert_eq!(result.target.iptc_caption, None);
        assert!(result.target.xmp_description.unwrap().ends_with(" #바다"));
    }
}
