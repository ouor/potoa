//! What a file name says about where a photo came from (PRD "날짜와 출처 규칙").
//!
//! One rule per origin, narrowest first. A rule matches the whole name or nothing: dates
//! are never searched for inside a name.

use jiff::{
    Timestamp,
    civil::{Date, DateTime, Time},
    tz::TimeZone,
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::date::{DatePrecision, DateSource, PartialDate, PhotoDate, is_plausible};

/// Raise when a rule is added or changed. Files parsed with an older version are parsed
/// again from their stored names, without reading the originals.
pub const RULES_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    X,
    KakaoTalk,
    Camera,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameFacts {
    pub origin: Origin,
    pub date: Option<PhotoDate>,
    /// Not a person: never offered as a name and never written to files.
    pub account: Option<String>,
    /// Groups photos of one post, for trial sampling and review order.
    pub post_id: Option<String>,
}

pub struct NameContext {
    /// Turns the UTC time of a post into the PC's calendar.
    pub time_zone: TimeZone,
    /// Later dates are rejected.
    pub now: DateTime,
}

/// `None` means "not my format"; the next rule is tried.
pub type NameRule = fn(stem: &str, context: &NameContext) -> Option<NameFacts>;

/// Tried in order. Append new origins here and raise [`RULES_VERSION`].
pub const RULES: &[NameRule] = &[x_post, kakao_talk, camera];

/// `stem` is the file name without its extension.
pub fn parse(stem: &str, context: &NameContext) -> NameFacts {
    RULES
        .iter()
        .find_map(|rule| rule(stem, context))
        .unwrap_or(facts(Origin::Unknown, None))
}

/// `account-1234567890123456789-01`. The date is hidden in the post number; digits that
/// look like a date inside it mean nothing.
fn x_post(stem: &str, context: &NameContext) -> Option<NameFacts> {
    const X_EPOCH_MS: i64 = 1_288_834_974_657;

    let mut parts = stem.split('-');
    let (account, post, index) = (parts.next()?, parts.next()?, parts.next()?);
    let is_account = !account.is_empty() && account.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if parts.next().is_some() || !is_account || !is_digits(post, 19) || !is_digits(index, 2) {
        return None;
    }
    let milliseconds = (post.parse::<u64>().ok()? >> 22) as i64 + X_EPOCH_MS;
    let posted = Timestamp::from_millisecond(milliseconds)
        .ok()
        .map(|at| context.time_zone.to_datetime(at));
    let date = posted.and_then(|at| dated(at, DatePrecision::Time, DateSource::Post, context));
    Some(NameFacts {
        account: Some(account.to_owned()),
        post_id: Some(post.to_owned()),
        ..facts(Origin::X, date)
    })
}

/// `KakaoTalk_YYYYMMDD_...`
fn kakao_talk(stem: &str, context: &NameContext) -> Option<NameFacts> {
    let (day, rest) = stem.strip_prefix("KakaoTalk_")?.split_once('_')?;
    if !is_digits(day, 8) || rest.is_empty() {
        return None;
    }
    let date = calendar_day(day).and_then(|day| {
        dated(
            day.at(0, 0, 0, 0),
            DatePrecision::Day,
            DateSource::FileName,
            context,
        )
    });
    Some(facts(Origin::KakaoTalk, date))
}

/// `YYYYMMDD_HHMMSS`, also after `IMG_` or `PXL_`, and `Screenshot_YYYYMMDD-HHMMSS`. A
/// copy mark such as `_1` or `(1)` may follow.
fn camera(stem: &str, context: &NameContext) -> Option<NameFacts> {
    let (rest, separator) = match stem.strip_prefix("Screenshot_") {
        Some(rest) => (rest, '-'),
        None => (
            stem.strip_prefix("IMG_")
                .or_else(|| stem.strip_prefix("PXL_"))
                .unwrap_or(stem),
            '_',
        ),
    };
    let (day, rest) = rest.split_once(separator)?;
    let (time, mark) = rest.split_at_checked(6)?;
    if !is_digits(day, 8) || !is_digits(time, 6) || !is_copy_mark(mark) {
        return None;
    }
    let date = calendar_day(day).zip(clock_time(time)).and_then(|(day, time)| {
        dated(
            day.to_datetime(time),
            DatePrecision::Time,
            DateSource::FileName,
            context,
        )
    });
    Some(facts(Origin::Camera, date))
}

fn facts(origin: Origin, date: Option<PhotoDate>) -> NameFacts {
    NameFacts {
        origin,
        date,
        account: None,
        post_id: None,
    }
}

fn dated(
    at: DateTime,
    precision: DatePrecision,
    source: DateSource,
    context: &NameContext,
) -> Option<PhotoDate> {
    let value = PartialDate::new(at, precision).ok()?;
    is_plausible(value, context.now).then_some(PhotoDate { value, source })
}

fn is_digits(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|b| b.is_ascii_digit())
}

/// Nothing, `_1`, `(1)` or ` (1)`, with up to three digits.
fn is_copy_mark(text: &str) -> bool {
    let number = text.strip_prefix('_').or_else(|| {
        text.trim_start_matches(' ')
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(')'))
    });
    text.is_empty() || number.is_some_and(|n| (1..=3).contains(&n.len()) && is_digits(n, n.len()))
}

/// `YYYYMMDD`, already known to be eight digits.
fn calendar_day(digits: &str) -> Option<Date> {
    let year = digits[..4].parse().ok()?;
    let month = digits[4..6].parse().ok()?;
    Date::new(year, month, digits[6..].parse().ok()?).ok()
}

/// `HHMMSS`, already known to be six digits.
fn clock_time(digits: &str) -> Option<Time> {
    let hour = digits[..2].parse().ok()?;
    let minute = digits[2..4].parse().ok()?;
    Time::new(hour, minute, digits[4..].parse().ok()?, 0).ok()
}
