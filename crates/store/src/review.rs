//! The review box: unsure photos, samples of automatic answers and photos on hold
//! (PRD 4.6).

use std::collections::BTreeSet;

use potoa_core::{
    ids::{PhotoId, RevisionId, TagId, ValueId},
    review::{Candidate, SAMPLE_SIZE, order},
};
use rusqlite::{Transaction, params};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    StoreResult,
    convert::{id_list, read_date},
    search::DISPLAY_ORDER,
    tags::{self, Photos},
    undo::{self, Before, Change, ChangeKind},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ReviewList {
    Unsure,
    /// Random automatic answers, to check the AI.
    Sample,
    Held,
    /// Best guess is "none" or "unknown". Never counted as work (REV-8).
    NotWorthReviewing,
}

/// One question: "모두 바다가 맞나요?"
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewGroup {
    pub list: ReviewList,
    pub tag: TagId,
    pub value: ValueId,
    pub photos: u32,
    /// Up to four, for the list.
    pub preview: Vec<PhotoId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ReviewSubmission {
    pub list: ReviewList,
    pub tag: TagId,
    pub value: ValueId,
    /// Exactly the photos that were on screen. The rest is not touched.
    pub shown: Vec<PhotoId>,
    /// On the `Held` list these are the answered photos, and the others stay on hold.
    pub wrong: Vec<WrongPhoto>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct WrongPhoto {
    pub photo: PhotoId,
    /// `None` puts it on hold.
    pub value: Option<ValueId>,
}

impl ReviewList {
    const ALL: [Self; 4] = [Self::Unsure, Self::Sample, Self::Held, Self::NotWorthReviewing];

    /// Which [`ROWS`] are in the list. The roles are those that
    /// [`potoa_core::review::worth_reviewing`] leaves out.
    fn condition(self) -> &'static str {
        match self {
            Self::Unsure => "s.state = 'unsure' AND h.tag_id IS NULL AND v.role NOT IN ('none', 'unknown')",
            Self::NotWorthReviewing => {
                "s.state = 'unsure' AND h.tag_id IS NULL AND v.role IN ('none', 'unknown')"
            }
            Self::Held => "s.state = 'unsure' AND h.tag_id IS NOT NULL",
            Self::Sample => {
                "s.state = 'auto' AND EXISTS (SELECT 1 FROM review_sample r WHERE r.photo_id = p.id
                 AND r.tag_id = t.id AND r.revision_id = t.current_revision_id AND r.correct IS NULL)"
            }
        }
    }
}

const ROWS: &str = "FROM photo_tag s
    JOIN tag t ON t.id = s.tag_id AND t.enabled = 1 AND t.status = 'active'
    JOIN tag_value v ON v.id = s.value_id
    JOIN photo p ON p.id = s.photo_id AND p.visible = 1
    LEFT JOIN review_hold h ON h.photo_id = p.id AND h.tag_id = t.id";

/// What is left to review (PRD REV-10). Every screen that says so counts here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ToReview {
    /// All groups of the first list together: a photo counts once for each of its tags.
    pub tags: u32,
    pub photos: u32,
}

pub fn count_to_review(db: &Transaction<'_>, photos: Photos<'_>) -> StoreResult<ToReview> {
    let (only, ids) = match photos {
        Photos::All => ("", None),
        Photos::Only(ids) => (
            "AND p.id IN (SELECT value FROM json_each(?1))",
            Some(id_list(ids)),
        ),
    };
    let count = format!(
        "SELECT count(*), count(DISTINCT p.id) {ROWS} WHERE {} {only}",
        ReviewList::Unsure.condition()
    );
    let counts = db
        .prepare_cached(&count)?
        .query_row(rusqlite::params_from_iter(ids), |row| {
            Ok(ToReview {
                tags: row.get(0)?,
                photos: row.get(1)?,
            })
        })?;
    Ok(counts)
}

/// All lists, each with the most photos first.
pub fn groups(db: &Transaction<'_>) -> StoreResult<Vec<ReviewGroup>> {
    let mut groups: Vec<ReviewGroup> = Vec::new();
    for list in ReviewList::ALL {
        let mut statement = db.prepare(&format!(
            "SELECT tag, value, photos, photo FROM (
                 SELECT t.id AS tag, v.id AS value, p.id AS photo,
                     count(*) OVER (PARTITION BY v.id) AS photos,
                     row_number() OVER (PARTITION BY v.id ORDER BY {DISPLAY_ORDER}) AS place
                 {ROWS} WHERE {})
             WHERE place <= 4 ORDER BY photos DESC, value, place",
            list.condition()
        ))?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let (tag, value) = (TagId(row.get(0)?), ValueId(row.get(1)?));
            let photo = PhotoId(row.get(3)?);
            match groups.last_mut() {
                Some(group) if group.list == list && group.value == value => group.preview.push(photo),
                _ => groups.push(ReviewGroup {
                    list,
                    tag,
                    value,
                    photos: row.get(2)?,
                    preview: vec![photo],
                }),
            }
        }
    }
    Ok(groups)
}

/// The photos of one question, look-alikes next to each other.
pub fn page(db: &Transaction<'_>, list: ReviewList, tag: TagId, value: ValueId) -> StoreResult<Vec<PhotoId>> {
    let mut statement = db.prepare(&format!(
        "SELECT p.id, p.date_start, p.date_precision, p.main_folder_key, p.main_name_key,
             (SELECT f.post_id FROM photo_file f WHERE f.photo_id = p.id AND f.post_id IS NOT NULL LIMIT 1)
         {ROWS} WHERE t.id = ?1 AND v.id = ?2 AND {}",
        list.condition()
    ))?;
    let candidates = statement.query_map([tag.0, value.0], |row| {
        Ok(Candidate {
            photo: PhotoId(row.get(0)?),
            date: read_date(row.get(1)?, row.get(2)?),
            folder: row.get(3)?,
            file_name: row.get(4)?,
            post_id: row.get(5)?,
        })
    })?;
    Ok(order(candidates.collect::<Result<_, _>>()?))
}

/// Confirms the photos that were shown, except the wrong ones, as one undoable step.
/// Photos that left the list meanwhile are not touched.
pub fn submit(db: &Transaction<'_>, submission: &ReviewSubmission) -> StoreResult<Change> {
    let ReviewSubmission {
        list,
        tag,
        value,
        shown,
        wrong,
    } = submission;
    tags::check_value(db, *tag, *value)?;
    for answer in wrong.iter().filter_map(|wrong| wrong.value) {
        tags::check_value(db, *tag, answer)?;
    }
    let still_there: BTreeSet<PhotoId> = page(db, *list, *tag, *value)?.into_iter().collect();
    let shown: BTreeSet<PhotoId> = shown.iter().copied().collect();
    let photos: Vec<PhotoId> = shown.intersection(&still_there).copied().collect();

    let mut before = Vec::new();
    let mut changed = 0;
    for photo in &photos {
        let marked = wrong.iter().find(|wrong| wrong.photo == *photo);
        let answer = match marked {
            Some(wrong) => wrong.value,
            None if *list == ReviewList::Held => continue,
            None => Some(*value),
        };
        if *list == ReviewList::Sample {
            before.push(check_sample(db, *photo, *tag, marked.is_none())?);
        }
        let item = match answer {
            Some(_) => tags::answer_one(db, *photo, *tag, answer)?,
            None if matches!(list, ReviewList::Unsure | ReviewList::NotWorthReviewing) => {
                Some(tags::hold(db, *photo, *tag)?)
            }
            None => None,
        };
        changed += usize::from(item.is_some());
        before.extend(item);
    }
    if !before.is_empty() {
        before.push(Before::ReviewPage(submission.clone()));
    }
    tags::rebuild_tag(db, *tag, Photos::Only(&photos))?;
    undo::record(db, ChangeKind::Review, changed, &before)
}

// Samples -------------------------------------------------------------------

fn check_sample(db: &Transaction<'_>, photo: PhotoId, tag: TagId, correct: bool) -> StoreResult<Before> {
    let revision = db
        .prepare_cached(
            "UPDATE review_sample SET correct = ?3 WHERE photo_id = ?1 AND tag_id = ?2
             AND revision_id = (SELECT current_revision_id FROM tag WHERE id = ?2) RETURNING revision_id",
        )?
        .query_row(params![photo.0, tag.0, correct], |row| {
            Ok(RevisionId(row.get(0)?))
        })?;
    Ok(Before::SampleCheck {
        photo,
        tag,
        revision,
        correct: None,
    })
}

/// Fills the sample of every tag up to its size with random automatic answers to the
/// current question. A small library, or one still being analyzed, gives fewer.
pub fn draw_samples(db: &Transaction<'_>) -> StoreResult<()> {
    db.execute(
        "INSERT INTO review_sample (tag_id, photo_id, revision_id)
         SELECT tag, photo, revision FROM (
             SELECT t.id AS tag, p.id AS photo, t.current_revision_id AS revision,
                 row_number() OVER (PARTITION BY t.id ORDER BY random()) AS place,
                 (SELECT count(*) FROM review_sample r
                  WHERE r.tag_id = t.id AND r.revision_id = t.current_revision_id) AS drawn
             FROM tag t JOIN photo_tag s ON s.tag_id = t.id AND s.state = 'auto' AND s.outdated = 0
             JOIN photo p ON p.id = s.photo_id AND p.visible = 1
             WHERE t.enabled = 1 AND t.status = 'active'
               AND (SELECT count(*) FROM review_sample r
                    WHERE r.tag_id = t.id AND r.revision_id = t.current_revision_id) < ?1
               AND NOT EXISTS (SELECT 1 FROM review_sample r WHERE r.tag_id = t.id
                               AND r.revision_id = t.current_revision_id AND r.photo_id = p.id))
         WHERE place <= ?1 - drawn",
        [SAMPLE_SIZE as i64],
    )?;
    Ok(())
}

/// Checked and wrong photos, once nothing of the tag's sample is left to check.
pub fn sample_result(db: &Transaction<'_>, tag: TagId) -> StoreResult<Option<(u32, u32)>> {
    let left = db
        .prepare(&format!(
            "SELECT 1 {ROWS} WHERE t.id = ?1 AND {}",
            ReviewList::Sample.condition()
        ))?
        .exists([tag.0])?;
    if left {
        return Ok(None);
    }
    Ok(Some(db.query_row(
        "SELECT count(r.correct), count(iif(r.correct = 0, 1, NULL)) FROM review_sample r
         JOIN tag t ON t.id = r.tag_id AND t.current_revision_id = r.revision_id WHERE t.id = ?1",
        [tag.0],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?))
}
