//! The nine tags every library starts with (PRD 4.3).
//!
//! They are always asked together, in this order and with these words, because questions
//! in one request influence each other. All nine answers are stored whether the tag is on
//! or off. `tools/model-bench/builtin-questions.json` holds the measured wording; a test
//! keeps both equal. Any change here needs a new [`QUESTION_SET`]:
//! without it, photos that have answers are not asked again.
//!
//! Libraries get the tags they lack when they are opened, but the wording and values of
//! the tags they have stay as they were. The first change to an existing tag has to bring
//! code that updates them; until then the screen would show the old question.

use crate::tag::{TagKind, TagScope, ValueRole};

/// Stored with every answer to these questions.
pub const QUESTION_SET: &str = "builtin:1";
/// Stored with answers to a question that was asked alone.
pub const SINGLE: &str = "single";
/// Decides which other tags apply, so it cannot be turned off.
pub const PHOTO_KIND: &str = "kind";

pub struct BuiltinTag {
    /// Also the question's key in the request.
    pub key: &'static str,
    pub name: &'static str,
    pub kind: TagKind,
    pub scope: TagScope,
    pub enabled: bool,
    pub question: &'static str,
    pub values: &'static [BuiltinValue],
}

pub struct BuiltinValue {
    pub key: &'static str,
    pub label: &'static str,
    pub role: ValueRole,
    /// Written to files. `None`: never written (PRD SAVE-3).
    pub keyword: Option<&'static str>,
    /// `None`: the question alone is asked.
    pub criterion: Option<&'static str>,
}

pub const TAGS: &[BuiltinTag] = &[
    BuiltinTag {
        key: PHOTO_KIND,
        name: "사진 종류",
        kind: TagKind::Choice,
        scope: TagScope::Everything,
        enabled: true,
        question: "이 이미지는 어떤 종류인가?",
        values: &[
            unwritten("photo", "일반 사진", ValueRole::Normal, "카메라로 찍은 일반 사진"),
            written(
                "screenshot",
                "스크린샷",
                "스크린샷",
                "휴대폰이나 컴퓨터 화면 캡처",
            ),
            written(
                "document",
                "문서·영수증",
                "문서·영수증",
                "문서나 영수증을 찍거나 스캔한 것",
            ),
        ],
    },
    choice(
        "people",
        "사람 수",
        true,
        "사진에 보이는 사람은 몇 명인가?",
        &[
            unwritten("0", "없음", ValueRole::None, "사람이 없음"),
            written("1", "1명", "사람 1명", "한 명"),
            written("2", "2명", "사람 2명", "두 명"),
            written("many", "여러 명", "사람 여러 명", "세 명 이상"),
        ],
    ),
    choice(
        "place",
        "실내·실외",
        true,
        "사진을 찍은 곳은 실내인가 실외인가?",
        &[
            written("indoor", "실내", "실내", "실내"),
            written("outdoor", "실외", "실외", "실외"),
            unwritten("unknown", "모르겠음", ValueRole::Unknown, "모르겠음"),
        ],
    ),
    yes_no("food", "음식", true, "음식이 보이는가?", &yes_no_values("음식")),
    yes_no(
        "pet",
        "반려동물",
        false,
        "개나 고양이가 보이는가?",
        &yes_no_values("반려동물"),
    ),
    choice(
        "venue",
        "장소 종류",
        true,
        "사진을 찍은 장소의 종류는 무엇인가?",
        &[
            written("home", "집", "집", "집 안"),
            written("restaurant", "식당", "식당", "식당이나 카페"),
            written("sea", "바다", "바다", "바다나 해변"),
            written("mountain", "산", "산", "산이나 숲"),
            written("city", "도심", "도심", "도심의 거리나 건물"),
            unwritten("none", "해당 없음", ValueRole::None, "해당 없음"),
        ],
    ),
    yes_no(
        "selfie",
        "셀카",
        false,
        "셀카인가?",
        &[
            yes(
                "셀카",
                Some("찍힌 사람이 휴대폰을 직접 들고 자신을 찍음. 거울 셀카 포함"),
            ),
            no(Some("다른 사람이 찍어 준 사진이거나 사람이 없음")),
        ],
    ),
    choice(
        "event",
        "행사",
        false,
        "어떤 행사의 사진인가?",
        &[
            written("birthday", "생일", "생일", "생일"),
            written("wedding", "결혼식", "결혼식", "결혼식"),
            written("graduation", "졸업식", "졸업식", "졸업식"),
            unwritten("none", "해당 없음", ValueRole::None, "해당 없음"),
        ],
    ),
    yes_no(
        "poor",
        "흔들리거나 어두운 사진",
        false,
        "사진이 흔들렸거나 너무 어두운가?",
        &yes_no_values("흔들리거나 어두움"),
    ),
];

const fn choice(
    key: &'static str,
    name: &'static str,
    enabled: bool,
    question: &'static str,
    values: &'static [BuiltinValue],
) -> BuiltinTag {
    let scope = TagScope::OrdinaryPhotos;
    BuiltinTag {
        key,
        name,
        kind: TagKind::Choice,
        scope,
        enabled,
        question,
        values,
    }
}

const fn yes_no(
    key: &'static str,
    name: &'static str,
    enabled: bool,
    question: &'static str,
    values: &'static [BuiltinValue],
) -> BuiltinTag {
    let scope = TagScope::OrdinaryPhotos;
    BuiltinTag {
        key,
        name,
        kind: TagKind::YesNo,
        scope,
        enabled,
        question,
        values,
    }
}

const fn yes_no_values(keyword: &'static str) -> [BuiltinValue; 2] {
    [yes(keyword, None), no(None)]
}

const fn yes(keyword: &'static str, criterion: Option<&'static str>) -> BuiltinValue {
    BuiltinValue {
        key: "true",
        label: "예",
        role: ValueRole::Yes,
        keyword: Some(keyword),
        criterion,
    }
}

const fn no(criterion: Option<&'static str>) -> BuiltinValue {
    BuiltinValue {
        key: "false",
        label: "아니오",
        role: ValueRole::No,
        keyword: None,
        criterion,
    }
}

const fn written(
    key: &'static str,
    label: &'static str,
    keyword: &'static str,
    criterion: &'static str,
) -> BuiltinValue {
    let (keyword, criterion) = (Some(keyword), Some(criterion));
    BuiltinValue {
        key,
        label,
        role: ValueRole::Normal,
        keyword,
        criterion,
    }
}

const fn unwritten(
    key: &'static str,
    label: &'static str,
    role: ValueRole,
    criterion: &'static str,
) -> BuiltinValue {
    BuiltinValue {
        key,
        label,
        role,
        keyword: None,
        criterion: Some(criterion),
    }
}
