//! Deciding what to write into a file (PRD 4.7). Writing itself is the engine's job.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    ids::{FileId, SaveRunId},
    photo::PhotoFormat,
};

const WORK_PREFIX: &str = ".potoa-";

/// A name that the import passes over.
pub fn work_file_name(rest: &str) -> String {
    format!("{WORK_PREFIX}{rest}")
}

/// Name of a copy that lies next to a photo while it is being saved. `ending` is like
/// "tmp.jpg".
pub fn work_name(run: SaveRunId, file: FileId, ending: &str) -> String {
    work_file_name(&format!("{}-{}.{ending}", run.0, file.0))
}

/// Name of the photo itself between two steps of a save. Says what it was called, for the
/// case that the database is lost meanwhile.
pub fn backup_name(run: SaveRunId, file: FileId, original: &str) -> String {
    /// UTF-16 units that Windows allows.
    const LONGEST: usize = 255;
    let name = work_name(run, file, &format!("{original}.bak"));
    if name.encode_utf16().count() <= LONGEST {
        name
    } else {
        work_name(run, file, "bak")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackupOf {
    pub run: SaveRunId,
    pub file: FileId,
    /// `None`: the name was too long to be kept.
    pub original: Option<String>,
}

/// What a [`backup_name`] says.
pub fn read_backup_name(name: &str) -> Option<BackupOf> {
    let (run, rest) = name
        .strip_prefix(WORK_PREFIX)?
        .strip_suffix(".bak")?
        .split_once('-')?;
    let (file, original) = match rest.split_once('.') {
        Some((file, original)) => (file, Some(original.to_owned())),
        None => (rest, None),
    };
    Some(BackupOf {
        run: SaveRunId(run.parse().ok()?),
        file: FileId(file.parse().ok()?),
        original,
    })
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

/// Also stored with every save (`save_run.options`), so a new field needs a value for the
/// old ones: what the app did before.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SaveOptions {
    pub human_only: bool,
    pub google_description: bool,
    pub include_people: bool,
}

/// The fields the app may change, exactly as read. `None`: the field does not exist. Also
/// stored to take a save back, where a field that was not recorded is not `None`: see
/// `Before` in the store.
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

    /// All words of the descriptions that start with "#".
    pub fn hashtags(&self) -> BTreeSet<String> {
        let texts = [&self.xmp_description, &self.iptc_caption];
        let words = texts
            .into_iter()
            .flatten()
            .flat_map(|text| text.split_whitespace());
        words
            .filter(|word| word.starts_with('#'))
            .map(str::to_owned)
            .collect()
    }
}

#[derive(Debug, Clone)]
pub struct SaveInput<'a> {
    pub format: PhotoFormat,
    pub current: &'a WritableFields,
    /// Keywords the app added to this file earlier. Only these may be removed.
    pub written_by_app: &'a BTreeSet<String>,
    /// Hashtags the app added to the description, like "#사람_2명". The same rule.
    pub hashtags_by_app: &'a BTreeSet<String>,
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
    /// Becomes `hashtags_by_app`.
    pub hashtags_after: BTreeSet<String>,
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
    let (xmp, iptc) = (
        current.xmp_description.as_deref(),
        current.iptc_caption.as_deref(),
    );
    // A new description starts with the other one, so that no program that reads only this
    // one shows less than before.
    let described = |text: Option<&str>, other: Option<&str>| {
        let old = text.or(other.filter(|_| input.google_description));
        describe(old, input).filter(|new| text.is_some() || Some(new.as_str()) != old)
    };
    target.xmp_description = described(xmp, iptc);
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
        let caption = described(iptc, xmp);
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
    let has = |text: Option<&str>, tag: &str| text.is_some_and(|text| has_word(text, tag));
    let new_texts = [target.xmp_description.clone(), target.iptc_caption.clone()];
    let hashtags_after = input
        .wanted
        .iter()
        .map(|word| hashtag(word))
        // One that was in either text before the app came is the user's in both.
        .filter(|tag| !has(xmp, tag) && !has(iptc, tag))
        .chain(input.hashtags_by_app.iter().cloned())
        .filter(|tag| new_texts.iter().any(|text| has(text.as_deref(), tag)))
        .collect();
    (target != *current).then(|| SavePlan {
        target,
        owned_after: kept.chain(added.iter().cloned()).collect(),
        hashtags_after,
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

fn hashtag(word: &str) -> String {
    format!("#{}", word.split_whitespace().collect::<Vec<_>>().join("_"))
}

fn has_word(text: &str, word: &str) -> bool {
    text.split_whitespace().any(|other| other == word)
}

/// The description with one hashtag for each wanted word at its end (PRD SAVE-6). Without
/// `google_description` only hashtags of words that leave the file are taken out.
fn describe(text: Option<&str>, input: &SaveInput<'_>) -> Option<String> {
    let wanted: BTreeSet<String> = input.wanted.iter().map(|word| hashtag(word)).collect();
    let mut ours = input.hashtags_by_app.clone();
    if !input.google_description {
        ours.retain(|tag| !wanted.contains(tag));
    }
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
        for tag in wanted {
            if !has_word(kept, &tag) {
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
        save_again(format, current, (owned, &set(&[])), wanted, google_description)
    }

    fn save_again(
        format: PhotoFormat,
        current: &WritableFields,
        (owned, hashtags): (&BTreeSet<String>, &BTreeSet<String>),
        wanted: &[&str],
        google_description: bool,
    ) -> Option<SavePlan> {
        plan(&SaveInput {
            format,
            current,
            written_by_app: owned,
            hashtags_by_app: hashtags,
            wanted: &set(wanted),
            google_description,
        })
    }

    #[test]
    fn stored_options_stay_readable() {
        let stored = r#"{"humanOnly":true,"googleDescription":false,"includePeople":true}"#;
        let options = SaveOptions {
            human_only: true,
            google_description: false,
            include_people: true,
        };
        assert_eq!(serde_json::to_string(&options).unwrap(), stored);
        assert_eq!(serde_json::from_str::<SaveOptions>(stored).unwrap(), options);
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
    fn backups_say_what_they_were_called() {
        let read = |original: Option<&str>| {
            Some(BackupOf {
                run: SaveRunId(7),
                file: FileId(1),
                original: original.map(str::to_owned),
            })
        };
        let name = |original| backup_name(SaveRunId(7), FileId(1), original);
        assert_eq!(name("바다 1.jpg"), ".potoa-7-1.바다 1.jpg.bak");
        assert_eq!(read_backup_name(&name("바다 1.jpg")), read(Some("바다 1.jpg")));
        assert_eq!(file_of_work_name(&name("바다 1.jpg")), Some(FileId(1)));
        assert_eq!(name(&"a".repeat(250)), ".potoa-7-1.bak");
        assert_eq!(read_backup_name(".potoa-7-1.bak"), read(None));
        for other in [".potoa-7-1.tmp.jpg", ".potoa-notes.bak", "photo.bak"] {
            assert_eq!(read_backup_name(other), None);
        }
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
        assert_eq!(first.hashtags_after, set(&["#바다", "#사람_2명"]));
        let (saved, owned) = (&first.target, (&first.owned_after, &first.hashtags_after));
        assert_eq!(
            save_again(PhotoFormat::Heic, saved, owned, &["바다", "사람 2명"], true),
            None
        );
        let changed = save_again(PhotoFormat::Heic, saved, owned, &["산", "사람 2명"], true).unwrap();
        assert_eq!(text(&changed), "제주 여행 #사람_2명 #산");
        assert_eq!(changed.hashtags_after, set(&["#사람_2명", "#산"]));
        // Switched off, a word that leaves the file does not stay behind as a hashtag.
        let off = save_again(PhotoFormat::Heic, saved, owned, &["바다"], false).unwrap();
        assert_eq!(text(&off), "제주 여행 #바다");
        assert_eq!(off.hashtags_after, set(&["#바다"]));
    }

    #[test]
    fn hashtags_of_the_user_stay() {
        let current = WritableFields {
            xmp_description: Some("좋은 날 #바다".into()),
            ..Default::default()
        };
        for google in [false, true] {
            let first = save(PhotoFormat::Png, &current, &set(&[]), &["바다"], google).unwrap();
            assert_eq!(first.target.xmp_description, current.xmp_description);
            assert_eq!(first.hashtags_after, set(&[]));
            let owned = (&first.owned_after, &first.hashtags_after);
            let next = save_again(PhotoFormat::Png, &first.target, owned, &[], google).unwrap();
            assert_eq!(next.target.xmp_subject, None);
            assert_eq!(next.target.xmp_description, current.xmp_description);
        }
    }

    #[test]
    fn a_new_description_starts_with_the_other_one() {
        let both = |plan: SavePlan| (plan.target.xmp_description, plan.target.iptc_caption);
        let caption = WritableFields {
            iptc_caption: Some("할머니 생신".into()),
            ..Default::default()
        };
        let text = Some("할머니 생신 #바다".to_owned());
        let plan = save(PhotoFormat::Jpeg, &caption, &set(&[]), &["바다"], true).unwrap();
        assert_eq!(both(plan), (text.clone(), text.clone()));
        // Nothing to add, nothing to copy.
        let tagged = WritableFields {
            iptc_caption: text.clone(),
            ..Default::default()
        };
        let plan = save(PhotoFormat::Jpeg, &tagged, &set(&[]), &["바다"], true).unwrap();
        assert_eq!(both(plan), (None, text));
        let plan = save(PhotoFormat::Jpeg, &caption, &set(&[]), &["바다"], false).unwrap();
        assert_eq!(both(plan), (None, caption.iptc_caption));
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
