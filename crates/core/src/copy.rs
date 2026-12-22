//! Names for copies of photos and their folder (PRD OUT-2, OUT-4).

use crate::{
    date::{DatePrecision, PartialDate},
    ids::PhotoId,
    save::work_file_name,
    search::DateCondition,
};

/// UTF-16 units that Windows allows in a name.
const LONGEST: usize = 255;
/// For a name made from conditions, in characters. Longer ones are hard to read.
const LONGEST_SUGGESTION: usize = 60;

const UNFINISHED: &str = "copy-";

/// A folder named after the conditions of a search, as far as there is room. `None`: they
/// say nothing.
pub fn folder_name(words: impl IntoIterator<Item = String>) -> Option<String> {
    let mut name = String::new();
    for word in words.into_iter().filter_map(|word| clean_name(&word)) {
        if !name.is_empty() {
            if name.chars().count() + 1 + word.chars().count() > LONGEST_SUGGESTION {
                break;
            }
            name.push(' ');
        }
        name.push_str(&word);
    }
    clean_name(&name)
}

/// "2019년", "2019년 5월", "2019년~2020년".
pub fn date_words(condition: &DateCondition) -> String {
    match condition {
        DateCondition::Range { from, to } if from == to => date_text(*from),
        DateCondition::Range { from, to } => format!("{}~{}", date_text(*from), date_text(*to)),
        DateCondition::MonthUnknown { year } => format!("{year}년"),
        DateCondition::Unknown => "날짜 모름".to_owned(),
    }
}

fn date_text(date: PartialDate) -> String {
    let start = date.start();
    let (year, month, day) = (start.year(), start.month(), start.day());
    match date.precision() {
        DatePrecision::Year => format!("{year}년"),
        DatePrecision::Month => format!("{year}년 {month}월"),
        DatePrecision::Day | DatePrecision::Time => format!("{year}년 {month}월 {day}일"),
    }
}

/// `text` as Windows allows it for a file or folder. `None` when nothing is left.
pub fn clean_name(text: &str) -> Option<String> {
    let is_forbidden = |c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c);
    let spaced = text.replace(is_forbidden, " ");
    let joined = spaced.split_whitespace().collect::<Vec<_>>().join(" ");
    let short = shorten(&joined, LONGEST);
    // Windows drops these at the end without a word.
    let name = short.trim_end_matches(['.', ' ']);
    if name.is_empty() {
        return None;
    }
    Some(if is_reserved(name) {
        format!("_{}", shorten(name, LONGEST - 1))
    } else {
        name.to_owned()
    })
}

/// Names of devices, with any ending: "con", "COM1.txt".
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_uppercase();
    let has_number = |rest: &str| {
        let mut rest = rest.chars();
        rest.next().is_some_and(|c| "0123456789¹²³".contains(c)) && rest.next().is_none()
    };
    ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
        || ["COM", "LPT"]
            .iter()
            .any(|port| stem.strip_prefix(port).is_some_and(has_number))
}

/// The `n`th choice when a name is taken: "IMG (2).jpg". `ending` is ".jpg", or empty for a
/// folder.
pub fn numbered(stem: &str, ending: &str, n: u32) -> String {
    let ending = match n {
        0 | 1 => ending.to_owned(),
        n => format!(" ({n}){ending}"),
    };
    let room = LONGEST.saturating_sub(ending.encode_utf16().count());
    format!("{}{ending}", shorten(stem, room))
}

/// Name of a copy that is not finished. `mark` belongs to one run alone.
pub fn work_name(mark: &str, photo: PhotoId, part: usize) -> String {
    work_file_name(&format!("{UNFINISHED}{mark}-{}-{part}.tmp", photo.0))
}

pub fn is_unfinished(name: &str) -> bool {
    name.starts_with(&work_file_name(UNFINISHED))
}

/// Not a path, a stream or a way out of the folder.
pub fn is_plain_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['\\', '/', ':', '\0']) && name != "." && name != ".."
}

fn shorten(text: &str, units: usize) -> &str {
    let mut used = 0;
    let end = text.char_indices().find(|(_, c)| {
        used += c.len_utf16();
        used > units
    });
    end.map_or(text, |(at, _)| &text[..at])
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn cleaned(text: &str) -> String {
        clean_name(text).unwrap()
    }

    #[test]
    fn names_are_what_windows_allows() {
        assert_eq!(cleaned("바다 2019년"), "바다 2019년");
        assert_eq!(cleaned(" 사진 종류: 스크린샷 / <a>\t"), "사진 종류 스크린샷 a");
        assert_eq!(cleaned("끝. . ."), "끝");
        assert_eq!(cleaned("..\\..\\Windows"), ".. .. Windows");
        for name in ["con", "Nul.txt", "COM1", "lpt9.jpg", "COM¹", "aux ", "CON .a"] {
            assert!(cleaned(name).starts_with('_'), "{name}");
        }
        for name in ["conny", "COM", "COM10", "콘"] {
            assert_eq!(cleaned(name), name);
        }
        for nothing in ["", " . ", "???", "\u{1}"] {
            assert_eq!(clean_name(nothing), None);
        }
    }

    #[test]
    fn long_names_keep_their_number_and_ending() {
        assert_eq!(numbered("IMG_0001", ".jpg", 1), "IMG_0001.jpg");
        assert_eq!(numbered("IMG_0001", ".jpg", 2), "IMG_0001 (2).jpg");
        // Two units each.
        let long = "🎈".repeat(200);
        let name = numbered(&long, ".jpg", 12);
        assert!(name.ends_with("🎈 (12).jpg"));
        assert!((250..=255).contains(&name.encode_utf16().count()));
        assert!(cleaned(&long).encode_utf16().count() <= 255);
        assert!(cleaned(&format!("con.{long}")).encode_utf16().count() <= 255);
    }

    #[test]
    fn unfinished_copies_are_known_by_their_name() {
        let name = work_name("0f", PhotoId(12), 1);
        assert_eq!(name, ".potoa-copy-0f-12-1.tmp");
        assert!(is_unfinished(&name) && is_plain_name(&name));
        assert!(crate::save::is_work_name(&name));
        assert_eq!(crate::save::file_of_work_name(&name), None);
        assert!(!is_unfinished(".potoa-1-2.IMG.jpg.bak"));
        for path in ["", ".", "..", "a\\b", "a/b", "C:", "a.jpg:stream"] {
            assert!(!is_plain_name(path), "{path}");
        }
    }

    #[test]
    fn folders_are_named_after_the_search() {
        let date = |text: &str| -> PartialDate { text.parse().unwrap() };
        let range = |from, to| {
            date_words(&DateCondition::Range {
                from: date(from),
                to: date(to),
            })
        };
        assert_eq!(range("2019", "2019"), "2019년");
        assert_eq!(range("2019-05", "2020-01"), "2019년 5월~2020년 1월");
        assert_eq!(range("2019-05-03", "2019-05-03"), "2019년 5월 3일");
        let name = |words: &[&str]| folder_name(words.iter().map(|word| (*word).to_owned()));
        assert_eq!(name(&["바다", "2019년"]).unwrap(), "바다 2019년");
        assert_eq!(name(&["사진 종류: 문서"]).unwrap(), "사진 종류 문서");
        assert_eq!(name(&[]), None);
        let many = vec!["아주 긴 이름"; 30];
        assert!(name(&many).unwrap().chars().count() <= 60);
    }
}
