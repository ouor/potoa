//! One photo with everything known about it, and dates set by people.

use potoa_core::{
    date::{DatePrecision, DateSource, PartialDate, PhotoDate},
    ids::{ClusterId, FaceId, FileId, PersonId, PhotoId, TagId, ValueId},
    photo::PhotoFormat,
    ports::FaceBox,
    save::WritableFields,
    search::PersonState,
    tag::TagState,
};
use rusqlite::{OptionalExtension, Transaction, params};

use crate::{
    StoreResult,
    convert::{DateColumns, Db, id_list, read_date, read_photo_date},
    people,
    save::Written,
    tags::{Photos, not_found},
    undo::{self, Before, Change, ChangeKind},
};

#[derive(Debug, Clone, PartialEq)]
pub struct PhotoRow {
    pub format: PhotoFormat,
    /// Upright.
    pub width: u32,
    pub height: u32,
    pub date: Option<PhotoDate>,
    pub automatic_date: Option<PhotoDate>,
    /// Country, region, city.
    pub place: Vec<String>,
}

pub fn get(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<PhotoRow> {
    let row = db
        .query_row(
            "SELECT p.format, p.width, p.height, p.ratio,
                 p.date_start, p.date_precision, p.date_source,
                 p.auto_date_start, p.auto_date_precision, p.auto_date_source,
                 country.name, region.name, city.name
             FROM photo p
             LEFT JOIN place country ON country.id = p.country_id
             LEFT JOIN place region ON region.id = p.region_id
             LEFT JOIN place city ON city.id = p.city_id
             WHERE p.id = ?1",
            [photo.0],
            |row| {
                let (width, height): (u32, u32) = (row.get(1)?, row.get(2)?);
                // Stored as in the file. `ratio` knows whether it is shown turned.
                let turned = (width > height) != (row.get::<_, f64>(3)? > 1.0) && width != height;
                let place: [Option<String>; 3] = [row.get(10)?, row.get(11)?, row.get(12)?];
                Ok(PhotoRow {
                    format: row.get::<_, Db<_>>(0)?.0,
                    width: if turned { height } else { width },
                    height: if turned { width } else { height },
                    date: read_photo_date(row.get(4)?, row.get(5)?, row.get(6)?),
                    automatic_date: read_photo_date(row.get(7)?, row.get(8)?, row.get(9)?),
                    place: place.into_iter().flatten().collect(),
                })
            },
        )
        .optional()?;
    row.ok_or_else(|| not_found("photo"))
}

#[derive(Debug, Clone, PartialEq)]
pub struct TagStateRow {
    pub tag: TagId,
    pub state: TagState,
    pub value: Option<ValueId>,
    pub probability: Option<f64>,
    pub outdated: bool,
}

/// The states of all enabled tags that are not drafts, in the order of the tag list.
pub fn tag_states(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Vec<TagStateRow>> {
    let mut statement = db.prepare(
        "SELECT t.id, s.state, s.value_id, ifnull(s.outdated, 0),
             (SELECT p.value FROM ai_answer a JOIN tag_revision r ON r.id = a.revision_id
                  JOIN tag_value v ON v.id = s.value_id
                  JOIN json_each(a.probabilities) p ON p.key = v.key
              WHERE a.photo_id = ?1 AND r.tag_id = t.id AND s.state IN ('auto', 'unsure')
              ORDER BY r.id = t.current_revision_id DESC, a.answered_at DESC, a.setup_id DESC LIMIT 1)
         FROM tag t LEFT JOIN photo_tag s ON s.tag_id = t.id AND s.photo_id = ?1
         WHERE t.enabled = 1 AND t.status = 'active' ORDER BY t.position",
    )?;
    let rows = statement.query_map([photo.0], |row| {
        Ok(TagStateRow {
            tag: TagId(row.get(0)?),
            state: row
                .get::<_, Option<Db<TagState>>>(1)?
                .map_or(TagState::NotAnalyzed, |state| state.0),
            value: row.get::<_, Option<u32>>(2)?.map(ValueId),
            outdated: row.get(3)?,
            probability: row.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, PartialEq)]
pub struct FaceRow {
    pub id: FaceId,
    pub cluster: Option<ClusterId>,
    pub person: Option<PersonId>,
    pub area: FaceBox,
}

/// From left to right.
pub fn faces(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Vec<FaceRow>> {
    let mut statement = db.prepare(
        "SELECT f.id, f.cluster_id, c.person_id, f.box_left, f.box_top, f.box_width, f.box_height
         FROM face f LEFT JOIN face_cluster c ON c.id = f.cluster_id
         WHERE f.photo_id = ?1 ORDER BY f.box_left, f.id",
    )?;
    let rows = statement.query_map([photo.0], |row| {
        Ok(FaceRow {
            id: FaceId(row.get(0)?),
            cluster: row.get::<_, Option<u32>>(1)?.map(ClusterId),
            person: row.get::<_, Option<u32>>(2)?.map(PersonId),
            area: FaceBox {
                left: row.get(3)?,
                top: row.get(4)?,
                width: row.get(5)?,
                height: row.get(6)?,
            },
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// People in the photo, by name. Those a person took out are not listed.
pub fn people(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Vec<(PersonId, String, PersonState)>> {
    let mut statement = db.prepare(
        "SELECT p.id, p.name, s.state FROM photo_person s JOIN person p ON p.id = s.person_id
         WHERE s.photo_id = ?1 AND s.state <> 'human_no' ORDER BY p.name",
    )?;
    let rows = statement.query_map([photo.0], |row| {
        Ok((PersonId(row.get(0)?), row.get(1)?, row.get::<_, Db<_>>(2)?.0))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn accounts(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Vec<String>> {
    let mut statement = db.prepare(
        "SELECT DISTINCT account FROM photo_file WHERE photo_id = ?1 AND account IS NOT NULL ORDER BY 1",
    )?;
    let rows = statement.query_map([photo.0], |row| row.get(0))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRow {
    pub id: FileId,
    pub path: String,
    pub present: bool,
    /// The folder was there at the last check.
    pub connected: bool,
    pub fields: WritableFields,
    pub written: Written,
}

/// Files of folders on the list, by path.
pub fn files(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Vec<FileRow>> {
    let mut statement = db.prepare(
        "SELECT f.id, f.path, f.status = 'present', d.connected, f.fields,
             (SELECT json_group_array(w.keyword) FROM written_keyword w WHERE w.file_id = f.id),
             (SELECT json_group_array(h.hashtag) FROM written_hashtag h WHERE h.file_id = f.id)
         FROM photo_file f JOIN folder d ON d.id = f.folder_id AND d.active = 1
         WHERE f.photo_id = ?1 ORDER BY f.path_key",
    )?;
    let rows = statement.query_and_then([photo.0], |row| -> StoreResult<FileRow> {
        Ok(FileRow {
            id: FileId(row.get(0)?),
            path: row.get(1)?,
            present: row.get(2)?,
            connected: row.get(3)?,
            fields: serde_json::from_str(&row.get::<_, String>(4)?)?,
            written: Written {
                words: serde_json::from_str(&row.get::<_, String>(5)?)?,
                hashtags: serde_json::from_str(&row.get::<_, String>(6)?)?,
            },
        })
    })?;
    rows.collect()
}

// Dates ---------------------------------------------------------------------

/// How many of the photos have a date from each source, and how many have none.
pub fn count_dates(db: &Transaction<'_>, photos: &[PhotoId]) -> StoreResult<Vec<(Option<DateSource>, u32)>> {
    let mut statement = db.prepare(
        "SELECT date_source, count(*) FROM photo
         WHERE id IN (SELECT value FROM json_each(?1)) GROUP BY 1",
    )?;
    let rows = statement.query_map([id_list(photos)], |row| {
        Ok((row.get::<_, Option<Db<DateSource>>>(0)?.map(|s| s.0), row.get(1)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Sets a human date, or goes back to the automatic one with `None`. Photos dated by
/// their capture time are left alone unless `include_captured`.
pub fn set_dates(
    db: &Transaction<'_>,
    photos: &[PhotoId],
    date: Option<PartialDate>,
    include_captured: bool,
) -> StoreResult<Change> {
    let mut before = Vec::new();
    for photo in photos {
        let row = db
            .prepare_cached(
                "SELECT human_date_start, human_date_precision, date_source FROM photo WHERE id = ?1",
            )?
            .query_row([photo.0], |row| {
                let source = row.get::<_, Option<Db<DateSource>>>(2)?.map(|s| s.0);
                Ok((read_date(row.get(0)?, row.get(1)?), source))
            })
            .optional()?;
        let (human, source) = row.ok_or_else(|| not_found("photo"))?;
        let skipped = source == Some(DateSource::Capture) && !include_captured;
        if human != date && !skipped {
            before.push(Before::Date { photo: *photo, human });
            put_date(db, *photo, date)?;
        }
    }
    undo::record(db, ChangeKind::Dates, before.len(), &before)
}

pub(crate) fn put_date(db: &Transaction<'_>, photo: PhotoId, date: Option<PartialDate>) -> StoreResult<()> {
    debug_assert!(date.is_none_or(|date| date.precision() != DatePrecision::Time));
    let columns = date.map(DateColumns::from);
    db.prepare_cached(
        "UPDATE photo SET human_date_start = ?2, human_date_end = ?3, human_date_precision = ?4 WHERE id = ?1",
    )?
    .execute(params![
        photo.0,
        columns.map(|c| c.start),
        columns.map(|c| c.end),
        columns.map(|c| c.precision)
    ])?;
    Ok(())
}

// People --------------------------------------------------------------------

/// Puts a person in or takes one out, or goes back to what the faces say with `None`.
pub fn set_person(
    db: &Transaction<'_>,
    photos: &[PhotoId],
    person: PersonId,
    present: Option<bool>,
) -> StoreResult<Change> {
    check_person(db, person)?;
    let mut before = Vec::new();
    for photo in photos {
        before.extend(decide_person(db, *photo, person, present)?);
    }
    people::rebuild(db, Photos::Only(photos))?;
    undo::record(db, ChangeKind::People, before.len(), &before)
}

/// Puts `to` where `from` is or may be. Other photos stay as they are.
pub fn replace_person(
    db: &Transaction<'_>,
    photos: &[PhotoId],
    from: PersonId,
    to: PersonId,
) -> StoreResult<Change> {
    check_person(db, from)?;
    check_person(db, to)?;
    let mut before = Vec::new();
    let mut changed = Vec::new();
    for photo in photos {
        let has_from = db
            .prepare_cached(
                "SELECT 1 FROM photo_person WHERE photo_id = ?1 AND person_id = ?2 AND state <> 'human_no'",
            )?
            .exists([photo.0, from.0])?;
        if has_from {
            before.extend(decide_person(db, *photo, from, Some(false))?);
            before.extend(decide_person(db, *photo, to, Some(true))?);
            changed.push(*photo);
        }
    }
    people::rebuild(db, Photos::Only(&changed))?;
    undo::record(db, ChangeKind::People, changed.len(), &before)
}

fn check_person(db: &Transaction<'_>, person: PersonId) -> StoreResult<()> {
    let known = db
        .prepare("SELECT 1 FROM person WHERE id = ?1")?
        .exists([person.0])?;
    if known { Ok(()) } else { Err(not_found("person")) }
}

/// The item to undo, or `None` when this was decided already. Does not rebuild.
pub(crate) fn decide_person(
    db: &Transaction<'_>,
    photo: PhotoId,
    person: PersonId,
    present: Option<bool>,
) -> StoreResult<Option<Before>> {
    let old = db
        .prepare_cached("SELECT present FROM human_person WHERE photo_id = ?1 AND person_id = ?2")?
        .query_row([photo.0, person.0], |row| row.get(0))
        .optional()?;
    if old == present {
        return Ok(None);
    }
    people::put_decision(db, photo, person, present)?;
    Ok(Some(Before::Person {
        photo,
        person,
        present: old,
    }))
}

/// First and last date of the photos that are dated by their capture time.
pub fn captured_range(
    db: &Transaction<'_>,
    photos: &[PhotoId],
) -> StoreResult<Option<(PartialDate, PartialDate)>> {
    let mut statement = db.prepare(
        "SELECT date_start, date_precision FROM photo
         WHERE date_source = 'capture' AND id IN (SELECT value FROM json_each(?1)) ORDER BY date_start",
    )?;
    let dates = statement
        .query_map([id_list(photos)], |row| Ok(read_date(row.get(0)?, row.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let dates: Vec<PartialDate> = dates.into_iter().flatten().collect();
    Ok(dates.first().copied().zip(dates.last().copied()))
}
