//! Finding photos. [`potoa_core::search::matches`] defines what a query means; a test
//! compares both on random libraries. Dates are judged by the core function itself.

use std::fmt::Write as _;

use potoa_core::{
    date::{DateSource, PhotoDate},
    ids::{FolderId, PersonId, PhotoId, PlaceId, TagId, ValueId},
    search::{DateMatch, MatchResult, SearchQuery, match_date},
    tag::{TagKind, ValueRole},
};
use rusqlite::{OptionalExtension, Transaction};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    StoreResult,
    convert::{Db, read_photo_date},
};

/// The one display order, as in the index `photo_order`.
pub(crate) const DISPLAY_ORDER: &str =
    "p.date_start DESC, p.date_precision DESC, p.main_folder_key, p.main_name_key, p.id";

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

/// A photo that fits the query, or would if more were known about it.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub photo: PhotoId,
    pub ratio: f32,
    pub date: Option<PhotoDate>,
    /// Never `No`.
    pub date_match: DateMatch,
    /// How the tag and person conditions fit. `None`: a tag of the query has no result
    /// here yet and everything else fits.
    pub result: Option<MatchResult>,
    /// The conditions that make `result` unsure.
    pub doubts: Vec<Doubt>,
    /// Only for photos without a date, which are grouped by it.
    pub folder_key: Option<String>,
}

impl Hit {
    /// Whether the photo is in the result of the query.
    pub fn is_shown(&self, query: &SearchQuery) -> bool {
        self.date_match == DateMatch::Yes && self.result.is_some_and(|result| query.unsure.shows(result))
    }
}

/// In display order.
pub fn find(db: &Transaction<'_>, query: &SearchQuery) -> StoreResult<Vec<Hit>> {
    let tags = query.wanted_tags();
    let mut sql = String::from(
        "SELECT p.id, p.ratio, p.date_start, p.date_precision, p.date_source,
             iif(p.date_start IS NULL, p.main_folder_key, NULL)",
    );
    let mut tables = String::from(" FROM photo p");
    for (index, (tag, values)) in tags.iter().enumerate() {
        let _ = write!(sql, ", {}", tag_rank(&format!("t{index}"), values));
        let _ = write!(
            tables,
            " LEFT JOIN photo_tag t{index} ON t{index}.photo_id = p.id AND t{index}.tag_id = {}",
            tag.0
        );
    }
    for (index, person) in query.people.iter().enumerate() {
        let _ = write!(
            sql,
            ", CASE h{index}.state WHEN 'human_yes' THEN 4 WHEN 'auto' THEN 3 WHEN 'unsure' THEN 2 ELSE 0 END"
        );
        let _ = write!(
            tables,
            " JOIN photo_person h{index} ON h{index}.photo_id = p.id AND h{index}.person_id = {}",
            person.0
        );
    }
    sql += &tables;
    sql += " WHERE p.visible = 1";
    if !query.places.is_empty() {
        let places = join_ids(query.places.iter().map(|place| place.0));
        let _ = write!(
            sql,
            " AND (p.city_id IN ({places}) OR p.region_id IN ({places}) OR p.country_id IN ({places}))"
        );
    }
    sql += " AND (?1 IS NULL OR p.id IN (SELECT photo_id FROM photo_file
             WHERE account IN (SELECT value FROM json_each(?1))))";
    let _ = write!(sql, " ORDER BY {DISPLAY_ORDER}");

    let accounts = (!query.accounts.is_empty())
        .then(|| serde_json::to_string(&query.accounts))
        .transpose()?;
    let conditions = tags.len() + query.people.len();
    let mut statement = db.prepare(&sql)?;
    let mut rows = statement.query([accounts])?;
    let mut hits = Vec::new();
    while let Some(row) = rows.next()? {
        let ranks = (0..conditions).map(|index| row.get::<_, Option<u8>>(6 + index));
        let ranks = ranks.collect::<Result<Vec<_>, _>>()?;
        if ranks.contains(&Some(0)) {
            continue;
        }
        let date = read_photo_date(row.get(2)?, row.get(3)?, row.get(4)?);
        let date_match = match_date(query, date);
        if date_match == DateMatch::No {
            continue;
        }
        let doubts = ranks.iter().enumerate().filter_map(|(index, rank)| {
            let rank = rank.filter(|rank| matches!(rank, 1 | 2))?;
            Some(match tags.get(index) {
                Some((tag, _)) => Doubt::Tag {
                    id: *tag,
                    says_unknown: rank == 1,
                },
                None => Doubt::Person {
                    id: query.people[index - tags.len()],
                },
            })
        });
        hits.push(Hit {
            photo: PhotoId(row.get(0)?),
            ratio: row.get(1)?,
            date,
            date_match,
            result: weakest(&ranks),
            doubts: doubts.collect(),
            folder_key: row.get(5)?,
        });
    }
    Ok(hits)
}

/// How many photos the query shows.
pub fn count(db: &Transaction<'_>, query: &SearchQuery) -> StoreResult<u32> {
    let hits = find(db, query)?;
    Ok(hits.iter().filter(|hit| hit.is_shown(query)).count() as u32)
}

/// `match_tag` of the core in SQL: 4 confirmed, 3 sure, 2 unsure, 1 unsure because the
/// answer is "don't know", 0 no, NULL no result yet.
fn tag_rank(table: &str, values: &[ValueId]) -> String {
    let wanted = join_ids(values.iter().map(|value| value.0));
    format!(
        "CASE
             WHEN {table}.state = 'human' THEN 4 * ({table}.value_id IN ({wanted}))
             WHEN {table}.state = 'auto' AND {table}.value_id IN ({wanted}) THEN 3
             WHEN {table}.state IN ('auto', 'unsure')
                 AND {table}.value_id IN (SELECT id FROM tag_value WHERE role = 'unknown') THEN 1
             WHEN {table}.state = 'unsure'
                 AND ({table}.value_id IN ({wanted}) OR ifnull({table}.runner_up_id IN ({wanted}), 0)) THEN 2
             WHEN {table}.state IS NOT NULL THEN 0
         END"
    )
}

fn weakest(ranks: &[Option<u8>]) -> Option<MatchResult> {
    let ranks: Option<Vec<u8>> = ranks.iter().copied().collect();
    Some(match ranks?.into_iter().min() {
        Some(4) => MatchResult::Confirmed,
        Some(1 | 2) => MatchResult::Unsure,
        _ => MatchResult::Sure,
    })
}

fn join_ids(ids: impl Iterator<Item = u32>) -> String {
    ids.map(|id| id.to_string()).collect::<Vec<_>>().join(",")
}

/// The registered folder of a photo's main file, and the path from there, starting with
/// the registered folder's own name.
pub fn main_folder(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Option<(FolderId, String)>> {
    let row = db
        .prepare_cached(
            "SELECT d.id, d.path, f.path FROM photo p
             JOIN photo_file f ON f.path_key = rtrim(p.main_folder_key, '\\') || '\\' || p.main_name_key
             JOIN folder d ON d.id = f.folder_id WHERE p.id = ?1",
        )?
        .query_row([photo.0], |row| {
            Ok((
                FolderId(row.get(0)?),
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .optional()?;
    Ok(row.map(|(id, folder, file)| {
        let folder = folder.trim_end_matches('\\');
        let own_name = folder.rfind('\\').map_or(0, |at| at + 1);
        let end = file.rfind('\\').unwrap_or(file.len());
        (id, file[own_name..end].to_owned())
    }))
}

// Things to suggest ---------------------------------------------------------

/// Something a query can ask for, with the photos of the whole library that have it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named<T> {
    pub id: T,
    pub name: String,
    pub photos: u32,
}

/// People with a name, most photos first.
pub fn people(db: &Transaction<'_>) -> StoreResult<Vec<Named<PersonId>>> {
    named(
        db,
        "SELECT h.id, h.name, count(p.id) FROM person h
         LEFT JOIN photo_person s ON s.person_id = h.id AND s.state IN ('auto', 'human_yes')
         LEFT JOIN photo p ON p.id = s.photo_id AND p.visible = 1
         GROUP BY h.id ORDER BY 3 DESC, h.name",
        PersonId,
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchableValue {
    pub tag: TagId,
    pub value: ValueId,
    pub tag_name: String,
    pub label: String,
    pub kind: TagKind,
    pub role: ValueRole,
    pub keyword: Option<String>,
    pub photos: u32,
}

/// Values of enabled tags that are not drafts, most photos first.
pub fn values(db: &Transaction<'_>) -> StoreResult<Vec<SearchableValue>> {
    let mut statement = db.prepare(
        "SELECT t.id, v.id, t.name, v.label, t.kind, v.role, v.keyword,
             (SELECT count(*) FROM photo_tag s JOIN photo p ON p.id = s.photo_id AND p.visible = 1
              WHERE s.tag_id = t.id AND s.value_id = v.id AND s.state IN ('auto', 'human')) AS photos
         FROM tag t JOIN tag_value v ON v.tag_id = t.id
         WHERE t.enabled = 1 AND t.status = 'active'
         ORDER BY photos DESC, t.position, v.position",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(SearchableValue {
            tag: TagId(row.get(0)?),
            value: ValueId(row.get(1)?),
            tag_name: row.get(2)?,
            label: row.get(3)?,
            kind: row.get::<_, Db<_>>(4)?.0,
            role: row.get::<_, Db<_>>(5)?.0,
            keyword: row.get(6)?,
            photos: row.get(7)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Places that photos have, most photos first. Cities come with the name of their region:
/// "제주특별자치도 서귀포시".
pub fn places(db: &Transaction<'_>) -> StoreResult<Vec<Named<PlaceId>>> {
    named(
        db,
        "SELECT a.id, iif(b.level = 'region', b.name || ' ', '') || a.name, count(*)
         FROM photo p JOIN place a ON a.id IN (p.country_id, p.region_id, p.city_id)
         LEFT JOIN place b ON b.id = a.parent_id
         WHERE p.visible = 1 GROUP BY a.id ORDER BY 3 DESC, 2",
        PlaceId,
    )
}

/// Source accounts of X, most photos first.
pub fn accounts(db: &Transaction<'_>) -> StoreResult<Vec<Named<()>>> {
    named(
        db,
        "SELECT 0, f.account, count(DISTINCT f.photo_id)
         FROM photo_file f JOIN photo p ON p.id = f.photo_id AND p.visible = 1
         WHERE f.account IS NOT NULL GROUP BY f.account ORDER BY 3 DESC, 2",
        |_| (),
    )
}

fn named<T>(db: &Transaction<'_>, sql: &str, id: impl Fn(u32) -> T) -> StoreResult<Vec<Named<T>>> {
    let mut statement = db.prepare(sql)?;
    let rows = statement.query_map([], |row| {
        Ok(Named {
            id: id(row.get(0)?),
            name: row.get(1)?,
            photos: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Visible photos by the source of their date; `None` for those without.
pub fn count_by_source(db: &Transaction<'_>) -> StoreResult<Vec<(Option<DateSource>, u32)>> {
    let mut statement =
        db.prepare("SELECT date_source, count(*) FROM photo WHERE visible = 1 GROUP BY 1 ORDER BY 1")?;
    let rows = statement.query_map([], |row| {
        Ok((row.get::<_, Option<Db<DateSource>>>(0)?.map(|s| s.0), row.get(1)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Years and months of visible photos, newest first. Photos known by their year alone
/// give month 0.
pub fn months(db: &Transaction<'_>) -> StoreResult<Vec<(i16, u8)>> {
    let mut statement = db.prepare(
        "SELECT DISTINCT CAST(strftime('%Y', date_start, 'unixepoch') AS INTEGER),
             iif(date_precision = 1, 0, CAST(strftime('%m', date_start, 'unixepoch') AS INTEGER))
         FROM photo WHERE visible = 1 AND date_start IS NOT NULL ORDER BY 1 DESC, 2 DESC",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}
