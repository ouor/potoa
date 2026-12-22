//! What people did last, and taking it back as a whole (ARCHITECTURE.md 2).
//!
//! Every change of a person writes [`Before`] items in its own transaction with
//! [`record`]. New kinds of changes add a variant instead of an undo of their own.

use potoa_core::{
    date::PartialDate,
    ids::{PersonId, PhotoId, RevisionId, TagId, ValueId},
};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    StoreResult,
    convert::{Db, Words},
    now_ms, people, photos,
    review::ReviewSubmission,
    tags::{self, Photos},
};

/// One undoable step a person took. Shown in a toast with "취소".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: ChangeKind,
    /// Photos, faces or groups that changed. 0: nothing did, and there is nothing to undo.
    pub count: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Tags,
    People,
    Dates,
    Review,
    Merge,
    Split,
    PairAnswer,
}

impl Words for ChangeKind {
    const WORDS: &'static [(Self, &'static str)] = &[
        (Self::Tags, "tags"),
        (Self::People, "people"),
        (Self::Dates, "dates"),
        (Self::Review, "review"),
        (Self::Merge, "merge"),
        (Self::Split, "split"),
        (Self::PairAnswer, "pair_answer"),
    ];
}

/// One row as it was. Undo puts it back and rebuilds what is derived from it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Before {
    Tag {
        photo: PhotoId,
        tag: TagId,
        /// With the moment of the decision.
        answer: Option<(ValueId, i64)>,
        held: bool,
    },
    Date {
        photo: PhotoId,
        human: Option<PartialDate>,
    },
    Person {
        photo: PhotoId,
        person: PersonId,
        present: Option<bool>,
    },
    SampleCheck {
        photo: PhotoId,
        tag: TagId,
        revision: RevisionId,
        correct: Option<bool>,
    },
    /// What the review page sent, to show it again.
    ReviewPage(ReviewSubmission),
}

/// `count` is what the user sees. Without items nothing changed, and the step before
/// stays the one to undo.
pub fn record(db: &Transaction<'_>, kind: ChangeKind, count: usize, items: &[Before]) -> StoreResult<Change> {
    let change = Change {
        kind,
        count: count as u32,
    };
    if items.is_empty() {
        return Ok(change);
    }
    db.execute(
        "INSERT INTO change_batch (kind, count, at) VALUES (?1, ?2, ?3)",
        params![Db(kind), change.count, now_ms()],
    )?;
    let batch = db.last_insert_rowid();
    // Only one step can be taken back, so older ones are useless.
    db.execute("DELETE FROM change_batch WHERE id < ?1", [batch])?;
    let mut insert = db.prepare("INSERT INTO change_item (batch_id, seq, before) VALUES (?1, ?2, ?3)")?;
    for (seq, item) in items.iter().enumerate() {
        insert.execute(params![batch, seq as i64, serde_json::to_string(item)?])?;
    }
    Ok(change)
}

/// The step that [`undo`] would take back.
pub fn last(db: &Transaction<'_>) -> StoreResult<Option<Change>> {
    Ok(last_batch(db)?.map(|(_, change)| change))
}

/// Takes the last step back and returns it with the restored items. `None`: there is no
/// step, or it was taken back already.
pub fn undo(db: &Transaction<'_>) -> StoreResult<Option<(Change, Vec<Before>)>> {
    let Some((batch, change)) = last_batch(db)? else {
        return Ok(None);
    };
    let items = db
        .prepare("SELECT before FROM change_item WHERE batch_id = ?1 ORDER BY seq DESC")?
        .query_and_then([batch], |row| -> StoreResult<Before> {
            Ok(serde_json::from_str(&row.get::<_, String>(0)?)?)
        })?
        .collect::<StoreResult<Vec<_>>>()?;
    let mut tag_photos = Vec::new();
    let mut person_photos = Vec::new();
    for item in &items {
        match item {
            Before::Tag {
                photo,
                tag,
                answer,
                held,
            } => {
                tags::put_answer(db, *photo, *tag, *answer, *held)?;
                tag_photos.push((*tag, *photo));
            }
            Before::Date { photo, human } => photos::put_date(db, *photo, *human)?,
            Before::Person {
                photo,
                person,
                present,
            } => {
                people::put_decision(db, *photo, *person, *present)?;
                person_photos.push(*photo);
            }
            Before::SampleCheck {
                photo,
                tag,
                revision,
                correct,
            } => {
                db.prepare_cached(
                    "UPDATE review_sample SET correct = ?4
                     WHERE photo_id = ?1 AND tag_id = ?2 AND revision_id = ?3",
                )?
                .execute(params![photo.0, tag.0, revision.0, correct])?;
            }
            Before::ReviewPage(_) => {}
        }
    }
    tag_photos.sort_unstable();
    for group in tag_photos.chunk_by(|a, b| a.0 == b.0) {
        let photos: Vec<PhotoId> = group.iter().map(|(_, photo)| *photo).collect();
        tags::rebuild_tag(db, group[0].0, Photos::Only(&photos))?;
    }
    people::rebuild(db, Photos::Only(&person_photos))?;
    db.execute(
        "UPDATE change_batch SET undone_at = ?2 WHERE id = ?1",
        params![batch, now_ms()],
    )?;
    Ok(Some((change, items)))
}

fn last_batch(db: &Transaction<'_>) -> StoreResult<Option<(i64, Change)>> {
    let batch = db
        .query_row(
            "SELECT id, kind, count FROM change_batch WHERE undone_at IS NULL ORDER BY id DESC LIMIT 1",
            [],
            |row| {
                let change = Change {
                    kind: row.get::<_, Db<ChangeKind>>(1)?.0,
                    count: row.get(2)?,
                };
                Ok((row.get(0)?, change))
            },
        )
        .optional()?;
    Ok(batch)
}
