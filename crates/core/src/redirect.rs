//! Requests that belong to another feature instead of a new tag (PRD TAG-4, TAG-8).
//!
//! The draft model could not tell these apart (SPIKE.md), so it is asked only when
//! [`redirect`] returns `None`.

use serde::{Deserialize, Serialize};
use specta::Type;

use crate::date::PartialDate;

/// Where a request belongs instead of becoming a tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Redirect {
    PlaceSearch,
    People,
    DateSearch,
    ExistingTag,
}

/// A [`Redirect`] with what the request said, to prepare the search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destination {
    /// The name as typed, without particles.
    Place(String),
    /// A name, or a family word nobody has as a name yet.
    Person(String),
    /// `None` for relative words such as "작년".
    Date(Option<PartialDate>),
    /// Keys of [`crate::builtin::TAGS`]. The value is set when the request names one.
    BuiltinTag {
        tag: &'static str,
        value: Option<&'static str>,
    },
}

impl Destination {
    pub fn kind(&self) -> Redirect {
        match self {
            Self::Place(_) => Redirect::PlaceSearch,
            Self::Person(_) => Redirect::People,
            Self::Date(_) => Redirect::DateSearch,
            Self::BuiltinTag { .. } => Redirect::ExistingTag,
        }
    }
}

/// What the library knows.
pub struct RedirectContext<'a> {
    pub people: &'a [String],
    /// Answers from the offline place data.
    pub is_place: &'a dyn Fn(&str) -> bool,
}

/// Recognizes a request that asks for nothing but dates, places, people or a built-in tag.
///
/// Every word has to be understood. "첫째 사진" goes to people, but "첫째가 자전거 타는
/// 사진" also asks for something only a new tag can find, so it returns `None`.
pub fn redirect(request: &str, context: &RedirectContext<'_>) -> Option<Destination> {
    let mut found = Vec::new();
    let mut season = false;
    for word in words(request) {
        match understand(word, context)? {
            Word::Filler => {}
            Word::Season => season = true,
            Word::Asks(destination) => found.push(destination),
        }
    }
    let date = join_dates(&found);
    // Seasons alone can be seen in a photo. Next to a date they only narrow it.
    if season && date.is_none() {
        return None;
    }
    // A mix is a search too. Its most specific part leads.
    let first = |kind| found.iter().find(|d| d.kind() == kind).cloned();
    first(Redirect::People)
        .or_else(|| first(Redirect::PlaceSearch))
        .or(date)
        .or_else(|| first(Redirect::ExistingTag))
}

enum Word {
    Filler,
    Season,
    Asks(Destination),
}

fn words(request: &str) -> impl Iterator<Item = &str> {
    request
        .split(|c: char| c.is_whitespace() || ",.!?~'\"‘’“”()".contains(c))
        .filter(|word| !word.is_empty())
}

/// `None`: something to look for in the photo.
fn understand(word: &str, context: &RedirectContext<'_>) -> Option<Word> {
    // The word as it is comes first: "바다" must not lose its last syllable to a particle.
    let shorter = PARTICLES
        .iter()
        .filter_map(|particle| word.strip_suffix(particle));
    std::iter::once(word)
        .chain(shorter)
        .filter(|stem| !stem.is_empty())
        .find_map(|stem| understand_stem(stem, context))
}

fn understand_stem(stem: &str, context: &RedirectContext<'_>) -> Option<Word> {
    let is_person = context.people.iter().any(|name| name == stem) || FAMILY.contains(&stem);
    if is_person {
        Some(Word::Asks(Destination::Person(stem.to_owned())))
    } else if FILLERS.contains(&stem) {
        Some(Word::Filler)
    } else if SEASONS.contains(&stem) {
        Some(Word::Season)
    } else if let Some(date) = date_word(stem) {
        Some(Word::Asks(Destination::Date(date)))
    } else if let Some((tag, value, _)) = SYNONYMS.iter().find(|(_, _, words)| words.contains(&stem)) {
        let (tag, value) = (*tag, *value);
        Some(Word::Asks(Destination::BuiltinTag { tag, value }))
    } else {
        (context.is_place)(stem).then(|| Word::Asks(Destination::Place(stem.to_owned())))
    }
}

/// "2023년", "5월" and "1일" in a row are one date.
fn join_dates(found: &[Destination]) -> Option<Destination> {
    let dates: Vec<_> = found
        .iter()
        .filter_map(|d| match d {
            Destination::Date(date) => Some(*date),
            _ => None,
        })
        .collect();
    match dates[..] {
        [] => None,
        [only] => Some(Destination::Date(only)),
        // Several dates, or parts that say little alone: the user picks in the search.
        _ => Some(Destination::Date(None)),
    }
}

/// The outer `None` means that it is not a date at all.
fn date_word(word: &str) -> Option<Option<PartialDate>> {
    if RELATIVE_DATES.contains(&word) {
        return Some(None);
    }
    let mut rest = word;
    let mut parts: [Option<u16>; 3] = [None; 3];
    while !rest.is_empty() {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let number = rest[..digits].parse().ok()?;
        rest = &rest[digits..];
        let unit = ["년", "월", "일"].iter().position(|unit| rest.starts_with(unit));
        match unit {
            Some(unit) => {
                parts[unit] = Some(number);
                rest = &rest["년".len()..];
                rest = rest.strip_prefix('도').unwrap_or(rest);
            }
            // A bare number is a year only when it looks like one.
            None if rest.is_empty() && (1900..2100).contains(&number) => parts[0] = Some(number),
            None => return None,
        }
    }
    let [year, month, day] = parts;
    let year = year.map(|year| if year < 100 { 2000 + year } else { year });
    let text = match (year, month, day) {
        (Some(year), None, None) => format!("{year:04}"),
        (Some(year), Some(month), None) => format!("{year:04}-{month:02}"),
        (Some(year), Some(month), Some(day)) => format!("{year:04}-{month:02}-{day:02}"),
        _ => return Some(None),
    };
    Some(text.parse().ok())
}

/// Longest first, so that "에서" is not read as "서".
const PARTICLES: &[&str] = &[
    "에서만",
    "에서",
    "이랑",
    "하고",
    "들만",
    "들이",
    "들을",
    "까지",
    "부터",
    "에",
    "의",
    "을",
    "를",
    "이",
    "가",
    "은",
    "는",
    "와",
    "과",
    "랑",
    "도",
    "만",
    "들",
    "로",
];

/// Words around a request that say nothing about what is in the photo.
const FILLERS: &[&str] = &[
    "사진",
    "사진첩",
    "것",
    "거",
    "걸",
    "모아줘",
    "모아",
    "모아서",
    "모아주세요",
    "모으기",
    "따로",
    "찾아줘",
    "찾아",
    "찾기",
    "찾아주세요",
    "보여줘",
    "보여",
    "보여주세요",
    "보고",
    "볼래",
    "싶어",
    "싶어요",
    "골라줘",
    "골라",
    "정리해줘",
    "정리",
    "분류해줘",
    "만들어줘",
    "태그",
    "줘",
    "주세요",
    "해줘",
    "좀",
    "다",
    "전부",
    "모두",
    "모든",
    "전체",
    "나온",
    "나오는",
    "나와",
    "있는",
    "보이는",
    "찍힌",
    "찍은",
    "찍었던",
    "갔던",
    "간",
    "갔을",
    "때",
    "여행",
    "여행사진",
    "우리",
    "우리집",
];

const SEASONS: &[&str] = &["봄", "여름", "가을", "겨울", "여름방학", "겨울방학"];

const RELATIVE_DATES: &[&str] = &[
    "올해",
    "작년",
    "재작년",
    "지난해",
    "이번달",
    "지난달",
    "저번달",
    "오늘",
    "어제",
    "그제",
    "그저께",
];

const FAMILY: &[&str] = &[
    "첫째",
    "둘째",
    "셋째",
    "넷째",
    "막내",
    "엄마",
    "아빠",
    "어머니",
    "아버지",
    "할머니",
    "할아버지",
    "외할머니",
    "외할아버지",
    "아들",
    "딸",
    "남편",
    "아내",
    "와이프",
    "형",
    "누나",
    "언니",
    "오빠",
    "동생",
    "이모",
    "이모부",
    "고모",
    "고모부",
    "삼촌",
    "외삼촌",
    "조카",
    "손자",
    "손녀",
    "사촌",
];

/// Tag key, value key, words for it.
type Synonyms = (&'static str, Option<&'static str>, &'static [&'static str]);

const SYNONYMS: &[Synonyms] = &[
    (
        "kind",
        Some("screenshot"),
        &["스크린샷", "스샷", "캡처", "캡쳐", "화면캡처", "화면캡쳐"],
    ),
    (
        "kind",
        Some("document"),
        &["문서", "영수증", "서류", "문서·영수증"],
    ),
    ("people", None, &["사람", "인원"]),
    ("people", Some("1"), &["독사진"]),
    ("people", Some("many"), &["단체", "단체사진", "단체샷"]),
    ("place", Some("indoor"), &["실내"]),
    ("place", Some("outdoor"), &["실외", "야외"]),
    (
        "food",
        Some("true"),
        &["음식", "음식사진", "먹을거", "요리", "밥"],
    ),
    (
        "pet",
        Some("true"),
        &[
            "반려동물",
            "애완동물",
            "강아지",
            "고양이",
            "개",
            "멍멍이",
            "댕댕이",
            "냥이",
            "야옹이",
            "반려견",
            "반려묘",
            "애완견",
        ],
    ),
    ("venue", Some("home"), &["집"]),
    (
        "venue",
        Some("restaurant"),
        &["식당", "카페", "레스토랑", "음식점", "맛집"],
    ),
    ("venue", Some("sea"), &["바다", "해변", "바닷가", "해수욕장"]),
    ("venue", Some("mountain"), &["산", "숲", "등산"]),
    ("venue", Some("city"), &["도심", "도시", "시내"]),
    ("selfie", Some("true"), &["셀카", "셀피", "셀프카메라"]),
    (
        "event",
        Some("birthday"),
        &["생일", "생일파티", "생일잔치", "돌잔치"],
    ),
    ("event", Some("wedding"), &["결혼식", "웨딩", "예식"]),
    ("event", Some("graduation"), &["졸업식", "졸업", "졸업사진"]),
    (
        "poor",
        Some("true"),
        &["흔들린", "흔들리거나", "어두운", "흐릿한"],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin;

    fn ask(request: &str) -> Option<Destination> {
        redirect(
            request,
            &RedirectContext {
                people: &["김하늘".to_owned()],
                is_place: &|name| ["제주도", "부산", "서울"].contains(&name),
            },
        )
    }

    #[test]
    fn dates_places_people_and_builtin_tags_are_recognized() {
        for (request, kind) in [
            ("제주도 사진 모아줘", Redirect::PlaceSearch),
            ("제주도에서 찍은 사진 모아줘", Redirect::PlaceSearch),
            ("부산 사진", Redirect::PlaceSearch),
            ("2023년 사진 모아줘", Redirect::DateSearch),
            ("작년 여름에 찍은 것들", Redirect::DateSearch),
            ("첫째 사진 모아줘", Redirect::People),
            ("엄마 나온 사진", Redirect::People),
            ("김하늘이 나온 사진만", Redirect::People),
            ("강아지 사진", Redirect::ExistingTag),
            ("바다에서 찍은 사진", Redirect::ExistingTag),
            ("첫째랑 2023년 제주도", Redirect::People),
        ] {
            assert_eq!(ask(request).map(|d| d.kind()), Some(kind), "{request}");
        }
    }

    /// The requests of `tools/model-bench/draft_bench.py` that are real tags.
    #[test]
    fn visible_things_become_tags() {
        for request in [
            "자전거 타는 사진 따로 모아줘",
            "꽃 사진만 따로 보고 싶어",
            "눈 오는 날 찍은 사진",
            "책이나 메모가 찍힌 사진",
            "안경 쓴 사람 나온 거",
            "야경 사진 찾아줘",
            "자동차가 크게 나온 사진",
            "웃고 있는 사진만",
            "흑백 사진 골라줘",
            "한복 입은 사진",
            "날씨별로 나눠줘. 맑음, 흐림, 비, 눈",
            "계절별로 봄 여름 가을 겨울 나눠줘",
            "얼굴만 나온 건지 상반신인지 전신인지 구분해줘",
            "아침, 낮, 저녁, 밤으로 분류",
            "가을 사진",
            "첫째가 자전거 타는 사진",
            "",
        ] {
            assert_eq!(ask(request), None, "{request}");
        }
    }

    #[test]
    fn a_full_date_is_read_and_a_vague_one_is_not_guessed() {
        let date = |text: &str| Some(Destination::Date(Some(text.parse().unwrap())));
        assert_eq!(ask("2023년 사진"), date("2023"));
        assert_eq!(ask("2023 사진"), date("2023"));
        assert_eq!(ask("23년도 사진"), date("2023"));
        assert_eq!(ask("2023년5월 사진"), date("2023-05"));
        assert_eq!(ask("5월 사진"), Some(Destination::Date(None)));
        assert_eq!(ask("2022년이랑 2023년"), Some(Destination::Date(None)));
    }

    #[test]
    fn synonyms_name_existing_tags_and_values() {
        for (tag, value, _) in SYNONYMS {
            let builtin = builtin::TAGS.iter().find(|t| t.key == *tag).expect(tag);
            assert!(value.is_none_or(|key| builtin.values.iter().any(|v| v.key == key)));
        }
    }
}
