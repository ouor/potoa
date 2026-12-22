//! Finding photos (PRD 4.5, DESIGN S2).

use potoa_core::{
    AppError, AppResult,
    date::PartialDate,
    ids::{FolderId, PersonId, PhotoId, PlaceId, TagId, ValueId},
    search::{SearchQuery, TagValueRef},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::{Engine, library::SourceCount};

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

/// One condition of the query that a photo fits only perhaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Doubt {
    #[serde(rename_all = "camelCase")]
    Tag {
        id: TagId,
        /// The best guess is "모르겠음", so the photo could be anything.
        says_unknown: bool,
    },
    Person {
        id: PersonId,
    },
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

/// Grouped in the order to show: people, tags, dates, places, accounts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Suggestions {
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

impl Engine {
    /// An empty query gives the whole library.
    pub fn search_photos(&self, _query: SearchQuery) -> AppResult<SearchResult> {
        Err(AppError::not_implemented("search.search_photos"))
    }

    /// Empty text gives the usual starting points.
    pub fn suggest(&self, _text: String, _query: SearchQuery) -> AppResult<Suggestions> {
        Err(AppError::not_implemented("search.suggest"))
    }

    /// Most photos first. For queries without a result.
    pub fn relax_query(&self, _query: SearchQuery) -> AppResult<Vec<Relaxation>> {
        Err(AppError::not_implemented("search.relax_query"))
    }

    pub fn describe_query(&self, _query: SearchQuery) -> AppResult<QueryLabels> {
        Err(AppError::not_implemented("search.describe_query"))
    }
}
