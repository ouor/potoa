//! The trial photos and what the model said about them (PRD RUN-1 to 3).

use std::collections::{BTreeMap, HashSet};

use potoa_core::{
    file_name::Origin,
    ids::{PhotoId, RevisionId, TagId, ValueId},
    tag::{Probabilities, TagKind, TagState},
    trial::TrialCandidate,
};
use rusqlite::{Row, Transaction, params};

use crate::{
    StoreResult,
    analysis::SetupId,
    convert::Db,
    now_ms,
    tags::{self, Photos, TagRow},
    undo::{self, ChangeKind},
};

/// In the order they were drawn.
pub fn photos(db: &Transaction<'_>) -> StoreResult<Vec<PhotoId>> {
    let mut rows = db.prepare_cached("SELECT photo_id FROM trial_photo ORDER BY position")?;
    Ok(rows
        .query_map([], |row| row.get(0).map(PhotoId))?
        .collect::<Result<_, _>>()?)
}

pub fn set_photos(db: &Transaction<'_>, photos: &[PhotoId]) -> StoreResult<()> {
    db.execute("DELETE FROM trial_photo", [])?;
    let mut insert = db.prepare("INSERT INTO trial_photo (photo_id, position) VALUES (?1, ?2)")?;
    for (position, photo) in photos.iter().enumerate() {
        insert.execute(params![photo.0, position as u32])?;
    }
    Ok(())
}

/// All photos that can be read now.
pub fn candidates(db: &Transaction<'_>) -> StoreResult<Vec<TrialCandidate>> {
    let mut rows = db.prepare(
        "SELECT p.id, f.origin, p.main_folder_key, CAST(strftime('%Y', p.date_start, 'unixepoch') AS INTEGER),
             f.post_id, f.account
         FROM photo p JOIN photo_file f ON f.id =
             (SELECT f.id FROM photo_file f JOIN folder d ON d.id = f.folder_id
              WHERE f.photo_id = p.id AND f.status = 'present' AND d.active = 1 AND d.connected = 1
              ORDER BY f.path_key LIMIT 1)
         WHERE p.visible = 1 ORDER BY p.id",
    )?;
    let read = |row: &Row<'_>| {
        Ok(TrialCandidate {
            photo: PhotoId(row.get(0)?),
            origin: row.get::<_, Db<Origin>>(1)?.0,
            folder: row.get(2)?,
            year: row.get(3)?,
            post_id: row.get(4)?,
            account: row.get(5)?,
        })
    };
    Ok(rows.query_map([], read)?.collect::<Result<_, _>>()?)
}

/// The question was tried on the trial photos.
pub fn finish(db: &Transaction<'_>, revisions: &[RevisionId], setup: SetupId) -> StoreResult<()> {
    let mut insert = db.prepare(
        "INSERT OR REPLACE INTO trial_result (revision_id, setup_id, finished_at) VALUES (?1, ?2, ?3)",
    )?;
    for revision in revisions {
        insert.execute(params![revision.0, setup.0, now_ms()])?;
    }
    Ok(())
}

/// Whether the revision was ever tried, with any model.
pub fn is_finished(db: &Transaction<'_>, revision: RevisionId) -> StoreResult<bool> {
    Ok(db.query_row(
        "SELECT EXISTS (SELECT 1 FROM trial_result WHERE revision_id = ?1)",
        [revision.0],
        |row| row.get(0),
    )?)
}

/// The newest trials of a tag: the last one for each wording, newest first.
pub fn of_tag(db: &Transaction<'_>, tag: TagId) -> StoreResult<Vec<(RevisionId, SetupId)>> {
    let mut rows = db.prepare(
        "SELECT t.revision_id, t.setup_id, max(t.finished_at) AS at
         FROM trial_result t JOIN tag_revision r ON r.id = t.revision_id
         WHERE r.tag_id = ?1 GROUP BY t.revision_id ORDER BY at DESC, t.revision_id DESC",
    )?;
    let read = |row: &Row<'_>| Ok((RevisionId(row.get(0)?), SetupId(row.get(1)?)));
    Ok(rows.query_map([tag.0], read)?.collect::<Result<_, _>>()?)
}

/// What the model said about the trial photos. Photos without an answer are left out.
pub fn answers(
    db: &Transaction<'_>,
    revision: RevisionId,
    setup: SetupId,
) -> StoreResult<BTreeMap<PhotoId, Probabilities>> {
    let mut rows = db.prepare(
        "SELECT a.photo_id, v.id, p.value
         FROM trial_photo t JOIN ai_answer a ON a.photo_id = t.photo_id
         JOIN tag_revision r ON r.id = a.revision_id
         JOIN json_each(a.probabilities) p JOIN tag_value v ON v.tag_id = r.tag_id AND v.key = p.key
         WHERE a.revision_id = ?1 AND a.setup_id = ?2 AND a.probabilities IS NOT NULL",
    )?;
    let mut answers: BTreeMap<_, Probabilities> = BTreeMap::new();
    let mut found = rows.query([revision.0, setup.0])?;
    while let Some(row) = found.next()? {
        let photo = answers
            .entry(PhotoId(row.get(0)?))
            .or_insert_with(|| Probabilities(BTreeMap::new()));
        photo.0.insert(ValueId(row.get(1)?), row.get(2)?);
    }
    Ok(answers)
}

/// What the user said about the trial photos.
pub fn human_answers(db: &Transaction<'_>, tag: TagId) -> StoreResult<BTreeMap<PhotoId, ValueId>> {
    let mut rows = db.prepare(
        "SELECT h.photo_id, h.value_id FROM human_answer h JOIN trial_photo t ON t.photo_id = h.photo_id
         WHERE h.tag_id = ?1",
    )?;
    let read = |row: &Row<'_>| Ok((PhotoId(row.get(0)?), ValueId(row.get(1)?)));
    Ok(rows.query_map([tag.0], read)?.collect::<Result<_, _>>()?)
}

/// Photos the user marked as wrong without saying what is right.
pub fn held(db: &Transaction<'_>, tag: TagId) -> StoreResult<HashSet<PhotoId>> {
    let mut rows = db.prepare(
        "SELECT h.photo_id FROM review_hold h JOIN trial_photo t ON t.photo_id = h.photo_id WHERE h.tag_id = ?1",
    )?;
    Ok(rows
        .query_map([tag.0], |row| row.get(0).map(PhotoId))?
        .collect::<Result<_, _>>()?)
}

/// The states to show, in the order of [`photos`]. Photos without a state are not analyzed.
pub fn states(db: &Transaction<'_>, tag: TagId) -> StoreResult<Vec<(PhotoId, TagState, Option<ValueId>)>> {
    let mut rows = db.prepare(
        "SELECT t.photo_id, s.state, s.value_id FROM trial_photo t
         LEFT JOIN photo_tag s ON s.photo_id = t.photo_id AND s.tag_id = ?1 ORDER BY t.position",
    )?;
    let read = |row: &Row<'_>| {
        let state = row.get::<_, Option<Db<TagState>>>(1)?;
        Ok((
            PhotoId(row.get(0)?),
            state.map_or(TagState::NotAnalyzed, |state| state.0),
            row.get::<_, Option<u32>>(2)?.map(ValueId),
        ))
    };
    Ok(rows.query_map([tag.0], read)?.collect::<Result<_, _>>()?)
}

/// What the user says about a guess of the model, as one undoable step like in the review.
pub fn judge_guess(
    db: &Transaction<'_>,
    photo: PhotoId,
    tag: &TagRow,
    guess: ValueId,
    right: bool,
) -> StoreResult<()> {
    tags::check_value(db, tag.id, guess)?;
    let answer = match tag.kind {
        _ if right => Some(guess),
        TagKind::YesNo => tag.values.iter().map(|value| value.id).find(|id| *id != guess),
        // Nobody said which of the others is right.
        TagKind::Choice => None,
    };
    let before = match answer {
        Some(_) => tags::answer_one(db, photo, tag.id, answer)?,
        None => Some(tags::hold(db, photo, tag.id)?),
    };
    tags::rebuild_tag(db, tag.id, Photos::Only(&[photo]))?;
    let before: Vec<_> = before.into_iter().collect();
    undo::record(db, ChangeKind::Review, before.len(), &before)?;
    Ok(())
}
