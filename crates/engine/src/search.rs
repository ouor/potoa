//! Finding photos (PRD 4.5, DESIGN S2).

use std::{cmp::Reverse, collections::BTreeMap, sync::Arc};

use potoa_core::{
    AppError, AppResult, ErrorCode,
    date::{DatePrecision, DateSource, PartialDate},
    ids::{FolderId, PersonId, PhotoId, PlaceId, TagId, ValueId},
    ports::PlaceLookup,
    search::{DateCondition, DateMatch, MatchResult, SearchQuery, TagValueRef},
    tag::ValueRole,
};
use potoa_store::{
    StoreResult, Transaction, library,
    search::{self, Hit, SearchableValue},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::{Engine, library::SourceCount};

pub use potoa_store::search::Doubt;

/// Everything the grid needs to lay itself out, in display order. Columns instead of
/// objects keep 15,000 photos small.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub photos: Vec<PhotoId>,
    /// Width divided by height, upright. Same order as `photos`.
    #[specta(type = Vec<Number>)]
    pub ratios: Vec<f32>,
    /// Dates as numbers, in the same order: 20230501, 20230500 without a day, 20230000
    /// without a month, 0 for unknown.
    pub days: Vec<u32>,
    /// In order; their counts add up to `photos`.
    pub sections: Vec<Section>,
    /// Members of `photos` with a mark. Without a tag or person condition both are empty.
    pub unsure: Vec<PhotoId>,
    /// What is unsure about each photo of `unsure`, in the same order. Never empty.
    pub doubts: Vec<Vec<Doubt>>,
    pub confirmed: Vec<PhotoId>,
    /// Placed by a post date.
    pub posted: Vec<PhotoId>,

    pub sure_count: u32,
    /// Counted even when the query hides them.
    pub unsure_count: u32,
    /// For the date source row, ignoring `date_sources` of the query.
    pub date_sources: Vec<SourceCount>,
    /// Photos without a result yet for a tag in the query.
    pub not_analyzed: u32,
    /// Match everything but the date, which is unknown.
    pub undated: u32,
    /// Match everything, but only their year is known.
    pub less_precise: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Section {
    pub kind: SectionKind,
    pub count: u32,
}

/// Newest month first, "month unknown" at the end of its year, then folders of photos
/// without a date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SectionKind {
    Month {
        year: i16,
        month: u8,
    },
    MonthUnknown {
        year: i16,
    },
    #[serde(rename_all = "camelCase")]
    UndatedFolder {
        folder: FolderId,
        /// From the registered folder, with that folder's own name first.
        relative_path: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Suggestions {
    /// Best match first, so the first one is what Enter should add. The UI groups them by
    /// kind. Without text: people, then tags, then dates.
    pub items: Vec<Suggestion>,
    /// The text is a place name, but no photo has a place (PRD EX-24).
    pub no_places: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub target: SuggestionTarget,
    pub label: String,
    /// Results when it is added to the current query.
    pub photos: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum SuggestionTarget {
    Person { id: PersonId },
    Value { value: TagValueRef },
    Date { from: PartialDate, to: PartialDate },
    Place { id: PlaceId },
    Account { name: String },
}

/// One chip of the query, for "빼고 보기". Values of one tag leave together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Condition {
    Person { id: PersonId },
    Tag { id: TagId },
    Dates,
    Places,
    Accounts,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Relaxation {
    pub without: Condition,
    pub photos: u32,
}

/// Labels for the chips of a query, also for queries restored from a save run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct QueryLabels {
    pub people: Vec<(PersonId, String)>,
    pub values: Vec<(ValueId, String)>,
    pub places: Vec<(PlaceId, String)>,
}

/// Suggestions of each kind, and of all kinds together (DESIGN S2).
const PER_KIND: usize = 5;
const IN_TOTAL: usize = 12;

impl Engine {
    /// An empty query gives the whole library.
    pub fn search_photos(&self, query: SearchQuery) -> AppResult<SearchResult> {
        self.read(|db| {
            let hits = search::find(db, &query)?;
            let mut result = SearchResult::default();
            let mut by_source = BTreeMap::new();
            for hit in &hits {
                let Some(fits) = hit.result else {
                    result.not_analyzed += u32::from(hit.date_match == DateMatch::Yes);
                    continue;
                };
                let in_mode = query.unsure.shows(fits);
                match hit.date_match {
                    DateMatch::Yes if fits == MatchResult::Unsure => result.unsure_count += 1,
                    DateMatch::Yes => result.sure_count += 1,
                    DateMatch::LessPrecise if in_mode => result.less_precise += 1,
                    DateMatch::Undated if in_mode => result.undated += 1,
                    _ => {}
                }
                if let (DateMatch::Yes | DateMatch::OtherSource, true, Some(date)) =
                    (hit.date_match, in_mode, hit.date)
                {
                    *by_source.entry(date.source).or_default() += 1;
                }
            }
            result.date_sources = by_source
                .into_iter()
                .map(|(source, photos)| SourceCount { source, photos })
                .collect();

            let shown: Vec<&Hit> = hits.iter().filter(|hit| hit.is_shown(&query)).collect();
            let with = |condition: fn(&Hit) -> bool| {
                let marked = shown.iter().filter(|hit| condition(hit));
                marked.map(|hit| hit.photo).collect()
            };
            result.unsure = with(|hit| hit.result == Some(MatchResult::Unsure));
            let unsure = shown.iter().filter(|hit| hit.result == Some(MatchResult::Unsure));
            result.doubts = unsure.map(|hit| hit.doubts.clone()).collect();
            result.confirmed = with(|hit| hit.result == Some(MatchResult::Confirmed));
            result.posted = with(|hit| hit.date.is_some_and(|date| date.source == DateSource::Post));
            for section in shown.chunk_by(|a, b| section_key(a) == section_key(b)) {
                result.sections.push(Section {
                    kind: section_kind(db, section[0])?,
                    count: section.len() as u32,
                });
            }
            result.photos = shown.iter().map(|hit| hit.photo).collect();
            result.ratios = shown.iter().map(|hit| hit.ratio).collect();
            result.days = shown
                .iter()
                .map(|hit| hit.date.map_or(0, |date| day_number(date.value)))
                .collect();
            Ok(result)
        })
    }

    /// Empty text gives the usual starting points. What the query has already is left out.
    pub fn suggest(&self, text: String, query: SearchQuery) -> AppResult<Suggestions> {
        self.read(|db| {
            let text = simplify(&text);
            let targets = [
                people(db, &text)?,
                values(db, &text)?,
                dates(db, &text)?,
                places(db, &text)?,
                accounts(db, &text)?,
            ];
            let mut ranked = Vec::new();
            for kind in targets {
                let new = kind.into_iter().filter_map(|found| {
                    let query = with_target(&query, &found.target)?;
                    Some((found, query))
                });
                for (Found { fit, target, label }, query) in new.take(PER_KIND) {
                    let photos = search::count(db, &query)?;
                    let suggestion = Suggestion {
                        target,
                        label,
                        photos,
                    };
                    ranked.push((fit, suggestion));
                }
            }
            if !text.is_empty() {
                ranked.sort_by_key(|(fit, suggestion)| (*fit, Reverse(suggestion.photos)));
            }
            let items = ranked
                .into_iter()
                .take(IN_TOTAL)
                .map(|(_, suggestion)| suggestion);
            let items = items.collect();
            let is_place = |places: &Arc<dyn PlaceLookup>| places.is_place(&text);
            let no_places = !text.is_empty()
                && self.context.ports.places.as_ref().is_some_and(is_place)
                && library::count_with_place(db)? == 0;
            Ok(Suggestions { items, no_places })
        })
    }

    /// Most photos first. For queries without a result.
    pub fn relax_query(&self, query: SearchQuery) -> AppResult<Vec<Relaxation>> {
        self.read(|db| {
            let mut relaxations = Vec::new();
            for (without, query) in relaxed(&query) {
                let photos = search::count(db, &query)?;
                relaxations.push(Relaxation { without, photos });
            }
            relaxations.sort_by_key(|relaxation| Reverse(relaxation.photos));
            Ok(relaxations)
        })
    }

    /// Without what is gone or switched off: such a condition finds nothing the user
    /// could understand, so the UI drops it.
    pub fn describe_query(&self, query: SearchQuery) -> AppResult<QueryLabels> {
        self.read(|db| {
            let people = search::people(db)?.into_iter();
            let values = search::values(db)?.into_iter();
            let places = search::places(db)?.into_iter();
            Ok(QueryLabels {
                people: people
                    .filter(|person| query.people.contains(&person.id))
                    .map(|person| (person.id, person.name))
                    .collect(),
                values: values
                    .filter(|value| query.values.contains(&reference(value)))
                    .map(|value| (value.value, value_label(&value)))
                    .collect(),
                places: places
                    .filter(|place| query.places.contains(&place.id))
                    .map(|place| (place.id, place.name))
                    .collect(),
            })
        })
    }
}

// Sections ------------------------------------------------------------------

/// Photos next to each other with the same key form a section.
fn section_key(hit: &Hit) -> (Option<(i16, u8)>, Option<&str>) {
    (
        hit.date.map(|date| month_of(date.value)),
        hit.folder_key.as_deref(),
    )
}

/// Month 0: unknown.
fn month_of(date: PartialDate) -> (i16, u8) {
    let start = date.start();
    let month = match date.precision() {
        DatePrecision::Year => 0,
        _ => start.month() as u8,
    };
    (start.year(), month)
}

/// See [`SearchResult::days`].
fn day_number(date: PartialDate) -> u32 {
    let (year, month) = month_of(date);
    let day = match date.precision() {
        DatePrecision::Year | DatePrecision::Month => 0,
        DatePrecision::Day | DatePrecision::Time => date.start().day(),
    };
    year.unsigned_abs() as u32 * 10_000 + u32::from(month) * 100 + u32::from(day.unsigned_abs())
}

fn section_kind(db: &Transaction<'_>, first: &Hit) -> StoreResult<SectionKind> {
    Ok(match first.date.map(|date| month_of(date.value)) {
        Some((year, 0)) => SectionKind::MonthUnknown { year },
        Some((year, month)) => SectionKind::Month { year, month },
        None => {
            let (folder, relative_path) = search::main_folder(db, first.photo)?
                .ok_or_else(|| AppError::new(ErrorCode::Internal, "a visible photo without a main file"))?;
            SectionKind::UndatedFolder {
                folder,
                relative_path,
            }
        }
    })
}

// Suggestions ---------------------------------------------------------------

/// How well a name fits the text, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Same,
    Start,
    Part,
    /// Only the name of the tag fits, not the value: "실내" of "실내·실외" for "실외".
    TagName,
}

impl Fit {
    /// `text` is simplified already.
    fn of(name: &str, text: &str) -> Option<Self> {
        let name = simplify(name);
        if name == text {
            Some(Self::Same)
        } else if name.starts_with(text) {
            Some(Self::Start)
        } else {
            name.contains(text).then_some(Self::Part)
        }
    }
}

struct Found {
    fit: Fit,
    target: SuggestionTarget,
    label: String,
}

/// Every kind comes best first and unlimited.
type Targets = Vec<Found>;

/// The store gives most photos first, which stays the order within a fit.
fn best_first(found: impl Iterator<Item = Found>) -> Targets {
    let mut found: Vec<_> = found.collect();
    found.sort_by_key(|found| found.fit);
    found
}

fn people(db: &Transaction<'_>, text: &str) -> StoreResult<Targets> {
    let people = search::people(db)?;
    let found = people
        .into_iter()
        .filter(|person| !text.is_empty() || person.photos > 0)
        .filter_map(|person| {
            Some(Found {
                fit: Fit::of(&person.name, text)?,
                target: SuggestionTarget::Person { id: person.id },
                label: person.name,
            })
        });
    Ok(best_first(found))
}

fn values(db: &Transaction<'_>, text: &str) -> StoreResult<Targets> {
    let values = search::values(db)?;
    let found = values
        .into_iter()
        // "예" is what a yes/no tag is searched for. The chip can switch to "아니오".
        .filter(|value| value.role != ValueRole::No)
        .filter(|value| !text.is_empty() || (value.keyword.is_some() && value.photos > 0))
        .filter_map(|value| {
            Some(Found {
                fit: value_fit(&value, text)?,
                target: SuggestionTarget::Value {
                    value: reference(&value),
                },
                label: value_label(&value),
            })
        });
    Ok(best_first(found))
}

fn value_fit(value: &SearchableValue, text: &str) -> Option<Fit> {
    if value.role == ValueRole::Yes {
        return Fit::of(&value.tag_name, text);
    }
    let keyword = value
        .keyword
        .as_deref()
        .and_then(|keyword| Fit::of(keyword, text));
    let own = keyword.into_iter().chain(Fit::of(&value.label, text)).min();
    own.or_else(|| Fit::of(&value.tag_name, text).map(|_| Fit::TagName))
}

fn dates(db: &Transaction<'_>, text: &str) -> StoreResult<Targets> {
    let months = search::months(db)?;
    let mut years: Vec<i16> = months.iter().map(|(year, _)| *year).collect();
    years.dedup();
    let years = years.into_iter().map(|year| (year, 0));
    if text.is_empty() {
        return Ok(years.filter_map(|(year, _)| date_target(year, 0)).collect());
    }
    let candidates = years.chain(months.into_iter().filter(|(_, month)| *month > 0));
    Ok(candidates
        .filter(|(year, month)| {
            let spellings = match month {
                0 => vec![format!("{year}년")],
                _ => vec![
                    format!("{year}년{month}월"),
                    format!("{year}-{month:02}"),
                    format!("{year}-{month}"),
                    format!("{year}.{month}"),
                    format!("{month}월"),
                ],
            };
            spellings.iter().any(|spelling| spelling.starts_with(text))
        })
        .filter_map(|(year, month)| date_target(year, month))
        .collect())
}

fn date_target(year: i16, month: u8) -> Option<Found> {
    let (date, label) = match month {
        0 => (format!("{year:04}"), format!("{year}년")),
        _ => (format!("{year:04}-{month:02}"), format!("{year}년 {month}월")),
    };
    let date: PartialDate = date.parse().ok()?;
    Some(Found {
        fit: Fit::Start,
        target: SuggestionTarget::Date { from: date, to: date },
        label,
    })
}

fn places(db: &Transaction<'_>, text: &str) -> StoreResult<Targets> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let places = search::places(db)?;
    let found = places.into_iter().filter_map(|place| {
        Some(Found {
            fit: place
                .name
                .split(' ')
                .filter_map(|name| place_fit(name, text))
                .min()?,
            target: SuggestionTarget::Place { id: place.id },
            label: place.name,
        })
    });
    Ok(best_first(found))
}

/// Whether a listed place (see [`search::places`]) starts with the name. Cities do not
/// count for the region in front of them.
pub(crate) fn is_place_named(place: &str, name: &str) -> bool {
    let last = place.split(' ').next_back();
    last.and_then(|last| place_fit(last, &simplify(name)))
        .is_some_and(|fit| fit <= Fit::Start)
}

/// Names that people still use for provinces that changed.
const OLD_PROVINCES: [(&str, &str); 3] = [
    ("전북특별자치도", "전라북도"),
    ("전남광주통합특별시", "전라남도"),
    ("전남광주통합특별시", "광주광역시"),
];

/// By its name of today or an old one.
fn place_fit(name: &str, text: &str) -> Option<Fit> {
    let old = OLD_PROVINCES.iter().filter(|(today, _)| *today == name);
    let names = old.map(|(_, old)| *old).chain([name]);
    names.filter_map(|name| place_name_fit(name, text)).min()
}

/// Also in short: "제주" and "제주도" for "제주특별자치도", "경북" for "경상북도".
fn place_name_fit(name: &str, text: &str) -> Option<Fit> {
    let simple = simplify(name);
    let stem = text
        .strip_suffix(['도', '시'])
        .filter(|stem| stem.chars().count() >= 2);
    let letters: Vec<char> = simple.chars().collect();
    let is_abbreviated = matches!(letters[..], [first, _, third, '도'] if text == format!("{first}{third}"));
    let is_short = is_abbreviated || stem.is_some_and(|stem| simple.starts_with(stem));
    Fit::of(name, text)
        .into_iter()
        .chain(is_short.then_some(Fit::Start))
        .min()
}

fn accounts(db: &Transaction<'_>, text: &str) -> StoreResult<Targets> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    let accounts = search::accounts(db)?.into_iter();
    let found = accounts.filter_map(|account| {
        Some(Found {
            fit: Fit::of(&account.name, text)?,
            target: SuggestionTarget::Account {
                name: account.name.clone(),
            },
            label: account.name,
        })
    });
    Ok(best_first(found))
}

/// People leave out spaces, and capitals mean nothing.
fn simplify(text: &str) -> String {
    text.split_whitespace().collect::<String>().to_lowercase()
}

fn reference(value: &SearchableValue) -> TagValueRef {
    TagValueRef {
        tag: value.tag,
        value: value.value,
    }
}

fn value_label(value: &SearchableValue) -> String {
    match (&value.keyword, value.role) {
        (_, ValueRole::Yes) => value.tag_name.clone(),
        (Some(keyword), _) => keyword.clone(),
        (None, _) => format!("{}: {}", value.tag_name, value.label),
    }
}

/// `None` when the query has it already.
fn with_target(query: &SearchQuery, target: &SuggestionTarget) -> Option<SearchQuery> {
    fn add<T: PartialEq>(list: &mut Vec<T>, item: T) -> bool {
        let is_new = !list.contains(&item);
        list.push(item);
        is_new
    }
    let mut query = query.clone();
    let is_new = match target.clone() {
        SuggestionTarget::Person { id } => add(&mut query.people, id),
        SuggestionTarget::Value { value } => add(&mut query.values, value),
        SuggestionTarget::Date { from, to } => add(&mut query.dates, DateCondition::Range { from, to }),
        SuggestionTarget::Place { id } => add(&mut query.places, id),
        SuggestionTarget::Account { name } => add(&mut query.accounts, name),
    };
    is_new.then_some(query)
}

/// The query without each of its conditions.
fn relaxed(query: &SearchQuery) -> Vec<(Condition, SearchQuery)> {
    let mut relaxed = Vec::new();
    let mut without = |condition: Condition, remove: &dyn Fn(&mut SearchQuery)| {
        let mut query = query.clone();
        remove(&mut query);
        relaxed.push((condition, query));
    };
    for person in &query.people {
        without(Condition::Person { id: *person }, &|query| {
            query.people.retain(|id| id != person);
        });
    }
    for (tag, _) in query.wanted_tags() {
        without(Condition::Tag { id: tag }, &|query| {
            query.values.retain(|value| value.tag != tag)
        });
    }
    if !query.places.is_empty() {
        without(Condition::Places, &|query| query.places.clear());
    }
    if !query.accounts.is_empty() {
        without(Condition::Accounts, &|query| query.accounts.clear());
    }
    if !query.dates.is_empty() || !query.date_sources.is_empty() {
        without(Condition::Dates, &|query| {
            query.dates.clear();
            query.date_sources.clear();
        });
    }
    relaxed
}

#[cfg(test)]
mod tests {
    use super::{Fit, place_fit};

    #[test]
    fn places_are_found_by_their_short_names() {
        for (name, text) in [
            ("제주특별자치도", "제주"),
            ("제주특별자치도", "제주도"),
            ("서울특별시", "서울시"),
            ("경상북도", "경북"),
            ("서귀포시", "서귀포"),
            ("전북특별자치도", "전북"),
            ("전남광주통합특별시", "전남"),
            ("전남광주통합특별시", "광주"),
            ("광주시", "광주"),
        ] {
            assert_eq!(place_fit(name, text), Some(Fit::Start), "{text}");
        }
        assert!(place_fit("경상북도", "경남").is_none());
        assert!(place_fit("제주특별자치도", "도시").is_none());
    }
}
