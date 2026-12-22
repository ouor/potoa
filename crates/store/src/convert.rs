//! How core types look in the database.

use jiff::{SignedDuration, civil::DateTime};
use potoa_core::{
    date::{DatePrecision, DateSource, PartialDate, PhotoDate},
    file_name::Origin,
    ids::PhotoId,
    photo::PhotoFormat,
    search::PersonState,
    tag::{Strictness, TagKind, TagScope, TagState, ValueRole},
};
use rusqlite::{
    ToSql,
    types::{FromSql, FromSqlError, FromSqlResult, ToSqlOutput, ValueRef},
};

/// A type with a fixed list of values, stored as text. The words are also in the CHECK
/// constraints of the schema.
pub(crate) trait Words: Copy + PartialEq + 'static {
    const WORDS: &'static [(Self, &'static str)];
}

/// Reads and writes [`Words`] in queries: `Db(TagKind::YesNo)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Db<T>(pub T);

impl<T: Words> ToSql for Db<T> {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        let word = T::WORDS.iter().find(|(value, _)| *value == self.0);
        word.map(|(_, word)| ToSqlOutput::from(*word))
            .ok_or_else(|| rusqlite::Error::ToSqlConversionFailure("a value without a word".into()))
    }
}

impl<T: Words> FromSql for Db<T> {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let text = value.as_str()?;
        let found = T::WORDS.iter().find(|(_, word)| *word == text);
        found
            .map(|(value, _)| Self(*value))
            .ok_or(FromSqlError::InvalidType)
    }
}

macro_rules! words {
    ($($type:ident { $($variant:ident = $word:literal),* $(,)? })*) => {$(
        impl Words for $type {
            const WORDS: &'static [(Self, &'static str)] = &[$((Self::$variant, $word)),*];
        }
    )*};
}

words! {
    DateSource { Human = "human", Capture = "capture", FileName = "file_name", Post = "post" }
    Origin { X = "x", KakaoTalk = "kakao_talk", Camera = "camera", Unknown = "unknown" }
    PersonState { Auto = "auto", Unsure = "unsure", HumanYes = "human_yes", HumanNo = "human_no" }
    Strictness { Strict = "strict", Normal = "normal", Loose = "loose" }
    TagKind { YesNo = "yes_no", Choice = "choice" }
    TagScope { Everything = "everything", OrdinaryPhotos = "ordinary_photos" }
    // `NotAnalyzed` is the absence of a row.
    TagState {
        Auto = "auto", Unsure = "unsure", Human = "human", NotApplicable = "not_applicable", Failed = "failed",
    }
    ValueRole { Normal = "normal", Yes = "yes", No = "no", None = "none", Unknown = "unknown" }
}

impl Words for PhotoFormat {
    const WORDS: &'static [(Self, &'static str)] = &[
        (Self::Jpeg, Self::Jpeg.name()),
        (Self::Heic, Self::Heic.name()),
        (Self::Png, Self::Png.name()),
        (Self::Webp, Self::Webp.name()),
        (Self::Raw, Self::Raw.name()),
    ];
}

/// The columns `*_start`, `*_end` and `*_precision` of a date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct DateColumns {
    pub start: i64,
    pub end: i64,
    pub precision: i64,
}

impl From<PartialDate> for DateColumns {
    fn from(date: PartialDate) -> Self {
        Self {
            start: to_seconds(date.start()),
            end: to_seconds(date.end()),
            precision: match date.precision() {
                DatePrecision::Year => 1,
                DatePrecision::Month => 2,
                DatePrecision::Day => 3,
                DatePrecision::Time => 4,
            },
        }
    }
}

/// `None` when the columns are empty.
pub(crate) fn read_date(start: Option<i64>, precision: Option<i64>) -> Option<PartialDate> {
    let precision = match precision? {
        1 => DatePrecision::Year,
        2 => DatePrecision::Month,
        3 => DatePrecision::Day,
        _ => DatePrecision::Time,
    };
    let start = DateTime::constant(1970, 1, 1, 0, 0, 0, 0).checked_add(SignedDuration::from_secs(start?));
    PartialDate::new(start.ok()?, precision).ok()
}

pub(crate) fn read_photo_date(
    start: Option<i64>,
    precision: Option<i64>,
    source: Option<Db<DateSource>>,
) -> Option<PhotoDate> {
    Some(PhotoDate {
        value: read_date(start, precision)?,
        source: source?.0,
    })
}

fn to_seconds(at: DateTime) -> i64 {
    at.duration_since(DateTime::constant(1970, 1, 1, 0, 0, 0, 0))
        .as_secs()
}

/// For `IN (SELECT value FROM json_each(?))`, because SQLite has no list parameters.
pub(crate) fn id_list(photos: &[PhotoId]) -> String {
    let ids: Vec<String> = photos.iter().map(|photo| photo.0.to_string()).collect();
    format!("[{}]", ids.join(","))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_come_back_as_they_were() {
        for text in ["1903", "1969-12", "2023-05-01", "2023-05-01T12:30:45"] {
            let date: PartialDate = text.parse().unwrap();
            let columns = DateColumns::from(date);
            assert!(columns.start < columns.end);
            assert_eq!(
                read_date(Some(columns.start), Some(columns.precision)),
                Some(date)
            );
        }
        assert_eq!(
            DateColumns::from("1970-01-02".parse::<PartialDate>().unwrap()).start,
            86_400
        );
    }
}
