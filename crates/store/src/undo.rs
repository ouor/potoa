//! What people did last, and taking it back as a whole (ARCHITECTURE.md 2).
//!
//! Every change of a person writes [`Before`] items in its own transaction with
//! [`record`]. New kinds of changes add a variant instead of an undo of their own. A
//! decision that cannot be taken back calls [`forget`] instead.

use potoa_core::{
    criteria::TagDefinition,
    date::PartialDate,
    ids::{ClusterId, FaceId, PersonId, PhotoId, RevisionId, TagId, ValueId},
    tag::Strictness,
};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    StoreResult,
    convert::{Db, Words},
    faces, now_ms, people, photos,
    review::ReviewSubmission,
    tags::{self, Photos},
};

/// One undoable step a person took. Shown in a toast with "취소".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    pub kind: ChangeKind,
    /// Photos, faces, groups or tags that changed. 0: nothing did, and there is nothing to undo.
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
    /// A tag was switched on or off.
    TagEnabled,
    Strictness,
    /// Other words for a tag: its question, criteria, name, scope or values.
    Question,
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
        (Self::TagEnabled, "tag_enabled"),
        (Self::Strictness, "strictness"),
        (Self::Question, "question"),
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
    Face {
        face: FaceId,
        cluster: Option<ClusterId>,
        by_human: bool,
    },
    Cluster {
        cluster: ClusterId,
        person: Option<PersonId>,
    },
    PersonName {
        person: PersonId,
        /// `None`: the change made this person.
        name: Option<String>,
    },
    PairAnswer {
        faces: (FaceId, FaceId),
        answer: Option<PairVerdict>,
    },
    TagEnabled {
        tag: TagId,
        enabled: bool,
    },
    Strictness {
        tag: TagId,
        strictness: Strictness,
    },
    Question {
        tag: TagId,
        revision: RevisionId,
        definition: TagDefinition,
    },
    /// What the review page sent, to show it again.
    ReviewPage(ReviewSubmission),
}

/// Why two groups are not asked about again. "같음" joins them instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PairVerdict {
    Different,
    Unknown,
}

impl Words for PairVerdict {
    const WORDS: &'static [(Self, &'static str)] =
        &[(Self::Different, "different"), (Self::Unknown, "unknown")];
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
            Before::Face {
                face,
                cluster,
                by_human,
            } => {
                db.prepare_cached("UPDATE face SET cluster_id = ?2, moved_by_human = ?3 WHERE id = ?1")?
                    .execute(params![face.0, cluster.map(|cluster| cluster.0), by_human])?;
            }
            Before::Cluster { cluster, person } => people::put_person(db, *cluster, *person)?,
            Before::PersonName { person, name } => people::put_name(db, *person, name.as_deref())?,
            Before::PairAnswer { faces, answer } => {
                people::put_answer(db, *faces, *answer)?;
            }
            Before::TagEnabled { tag, enabled } => tags::put_enabled(db, *tag, *enabled)?,
            Before::Strictness { tag, strictness } => tags::put_strictness(db, *tag, *strictness)?,
            Before::Question {
                tag,
                revision,
                definition,
            } => tags::put_question(db, *tag, *revision, definition)?,
            Before::ReviewPage(_) => {}
        }
    }
    tag_photos.sort_unstable();
    for group in tag_photos.chunk_by(|a, b| a.0 == b.0) {
        let photos: Vec<PhotoId> = group.iter().map(|(_, photo)| *photo).collect();
        tags::rebuild_tag(db, group[0].0, Photos::Only(&photos))?;
    }
    if matches!(
        change.kind,
        ChangeKind::Merge | ChangeKind::Split | ChangeKind::PairAnswer
    ) {
        faces::update_questions(db)?;
    }
    rebuild_people(db, &items)?;
    db.execute(
        "UPDATE change_batch SET undone_at = ?2 WHERE id = ?1",
        params![batch, now_ms()],
    )?;
    Ok(Some((change, items)))
}

/// Brings the people of all photos up to date that these items are about.
pub(crate) fn rebuild_people(db: &Transaction<'_>, items: &[Before]) -> StoreResult<()> {
    let mut photos = Vec::new();
    let mut clusters = Vec::new();
    let mut photo_of = db.prepare_cached("SELECT photo_id FROM face WHERE id = ?1")?;
    for item in items {
        match item {
            Before::Person { photo, .. } => photos.push(*photo),
            Before::Face { face, .. } => {
                photos.push(photo_of.query_row([face.0], |row| row.get(0).map(PhotoId))?);
            }
            Before::Cluster { cluster, .. } => clusters.push(*cluster),
            _ => {}
        }
    }
    photos.sort_unstable();
    photos.dedup();
    people::rebuild(db, Photos::Only(&photos))?;
    faces::rebuild_people(db, &clusters)
}

/// For a decision that cannot be taken back: the step before it must not be undone in its
/// place.
pub fn forget(db: &Transaction<'_>) -> StoreResult<()> {
    db.execute("DELETE FROM change_batch", [])?;
    Ok(())
}

/// Takes the last step off when it changed groups of faces. For when its items would not
/// fit any more: clusters were made again, or a person was forgotten.
pub(crate) fn forget_groups(db: &Transaction<'_>) -> StoreResult<()> {
    db.execute(
        "DELETE FROM change_batch WHERE kind IN ('merge', 'split', 'pair_answer')",
        [],
    )?;
    Ok(())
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
