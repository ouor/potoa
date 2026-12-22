//! Dates that are known only as far as their evidence goes.

use std::{fmt, str::FromStr};

use jiff::{ToSpan, civil::DateTime};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum DatePrecision {
    Year,
    Month,
    Day,
    Time,
}

/// Where a date came from. Never call `Post` a capture date.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum DateSource {
    Human,
    Capture,
    FileName,
    Post,
}

/// A local calendar date with its precision: `2023`, `2023-05`, `2023-05-01` or
/// `2023-05-01T12:30:45`. That text is also its form in JSON.
///
/// It stands for the whole half-open range `[start, end)`, never for one instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartialDate {
    start: DateTime,
    precision: DatePrecision,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("not a calendar date")]
pub struct InvalidDate;

impl PartialDate {
    /// Drops the parts of `at` that are finer than `precision`.
    pub fn new(at: DateTime, precision: DatePrecision) -> Result<Self, InvalidDate> {
        let (month, day) = match precision {
            DatePrecision::Year => (1, 1),
            DatePrecision::Month => (at.month(), 1),
            DatePrecision::Day | DatePrecision::Time => (at.month(), at.day()),
        };
        let (h, m, s) = match precision {
            DatePrecision::Time => (at.hour(), at.minute(), at.second()),
            _ => (0, 0, 0),
        };
        let start = DateTime::new(at.year(), month, day, h, m, s, 0).map_err(|_| InvalidDate)?;
        let date = Self { start, precision };
        date.checked_end().map(|_| date)
    }

    pub fn precision(&self) -> DatePrecision {
        self.precision
    }

    pub fn start(&self) -> DateTime {
        self.start
    }

    /// First moment after the range.
    pub fn end(&self) -> DateTime {
        // `new` refuses dates whose end is not representable.
        self.checked_end().unwrap_or(DateTime::MAX)
    }

    /// Whether this whole range lies inside `other`.
    pub fn is_within(&self, other: &Self) -> bool {
        self.start >= other.start && self.end() <= other.end()
    }

    fn checked_end(&self) -> Result<DateTime, InvalidDate> {
        let span = match self.precision {
            DatePrecision::Year => 1.year(),
            DatePrecision::Month => 1.month(),
            DatePrecision::Day => 1.day(),
            DatePrecision::Time => 1.second(),
        };
        self.start.checked_add(span).map_err(|_| InvalidDate)
    }
}

impl fmt::Display for PartialDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let pattern = match self.precision {
            DatePrecision::Year => "%Y",
            DatePrecision::Month => "%Y-%m",
            DatePrecision::Day => "%Y-%m-%d",
            DatePrecision::Time => "%Y-%m-%dT%H:%M:%S",
        };
        write!(f, "{}", self.start.strftime(pattern))
    }
}

impl FromStr for PartialDate {
    type Err = InvalidDate;

    fn from_str(text: &str) -> Result<Self, InvalidDate> {
        let (precision, full) = match text.len() {
            4 => (DatePrecision::Year, format!("{text}-01-01T00:00:00")),
            7 => (DatePrecision::Month, format!("{text}-01T00:00:00")),
            10 => (DatePrecision::Day, format!("{text}T00:00:00")),
            19 => (DatePrecision::Time, text.to_owned()),
            _ => return Err(InvalidDate),
        };
        let date = Self::new(full.parse().map_err(|_| InvalidDate)?, precision)?;
        // Only the canonical spelling is accepted.
        if date.to_string() == text {
            Ok(date)
        } else {
            Err(InvalidDate)
        }
    }
}

impl Serialize for PartialDate {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for PartialDate {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?.parse().map_err(serde::de::Error::custom)
    }
}

impl Type for PartialDate {
    fn definition(types: &mut specta::Types) -> specta::datatype::DataType {
        <String as Type>::definition(types)
    }
}

/// The date a photo is shown, sorted and searched by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoDate {
    pub value: PartialDate,
    pub source: DateSource,
}

/// Whether the date can be true: not before 1900 and not later than now (PRD IMP-4, 10).
pub fn is_plausible(date: PartialDate, now: DateTime) -> bool {
    date.start().year() >= 1900 && date.start() <= now
}

/// Picks the automatic date from the evidence of all files of one photo (PRD IMP-4).
///
/// Capture beats file name beats post. Within one source, a range that contains a finer
/// one gives way to it, then the earliest start wins. Human dates are not automatic
/// evidence and are ignored here.
pub fn choose_automatic(evidence: &[PhotoDate]) -> Option<PhotoDate> {
    [DateSource::Capture, DateSource::FileName, DateSource::Post]
        .into_iter()
        .find_map(|source| {
            let values = || evidence.iter().filter(|d| d.source == source).map(|d| d.value);
            values()
                .filter(|wide| !values().any(|fine| fine != *wide && fine.is_within(wide)))
                .min_by_key(PartialDate::start)
                .map(|value| PhotoDate { value, source })
        })
}
