//! Files that hold something else than before: renamed, swapped, edited and replaced ones
//! (PRD EX-12).
//!
//! What the app knows about a photo belongs to its content and not to a path. Whether a new
//! image is an edit of the old one shows only when every file of the scan was read, because
//! the old one may turn up under another name. So [`put_file`] writes into [`Arrivals`] what
//! it saw and hands nothing on; [`settle`] does that at the end of the scan. When the app is
//! closed before, words count as the user's own and questions stay open: nothing wrong is
//! handed on. For the same reason nothing counts as an edit when a file could not be read.
//!
//! [`put_file`]: crate::library::put_file

use std::collections::BTreeMap;

use potoa_core::{
    date::PartialDate,
    ids::{FileId, PhotoId},
    save::WritableFields,
};
use rusqlite::{Transaction, params};

use crate::{
    StoreResult,
    save::{self, Written},
    tags::{self, Photos, not_found},
};

/// What one scan noticed so far.
#[derive(Debug, Default)]
pub struct Arrivals {
    /// Photos that are not at a path any more, with the words of the app in each such file.
    left: BTreeMap<PhotoId, Vec<Written>>,
    /// Known photos at a path where they were not before.
    came: BTreeMap<PhotoId, Vec<FileId>>,
    edits: Vec<Edit>,
    /// Some file could not be read and may hold any of the photos in `left`.
    pub has_unread: bool,
}

/// A file that looks like an edit of the photo it held.
#[derive(Debug)]
struct Edit {
    file: FileId,
    old: PhotoId,
    new: PhotoId,
    /// Of the app in the file, before the edit.
    words: Written,
}

/// What a path held until now.
pub(crate) struct Before {
    pub photo: PhotoId,
    /// Only when it is believable.
    pub captured: Option<PartialDate>,
    pub is_post: bool,
}

/// A known photo is at a path where no file was. `was_missing`: the row of the file is that
/// of another path, which is gone.
pub(crate) fn note_new_path(
    db: &Transaction<'_>,
    arrivals: &mut Arrivals,
    file: FileId,
    photo: PhotoId,
    was_missing: bool,
) -> StoreResult<()> {
    if was_missing {
        let words = save::written(db, file)?;
        arrivals.left.entry(photo).or_default().push(words);
    }
    arrivals.came.entry(photo).or_default().push(file);
    Ok(())
}

/// Another image is now in the file.
pub(crate) fn note_other_content(
    db: &Transaction<'_>,
    arrivals: &mut Arrivals,
    file: FileId,
    before: &Before,
    photo: PhotoId,
    captured: Option<PartialDate>,
    is_new_photo: bool,
) -> StoreResult<()> {
    let words = save::written(db, file)?;
    save::put_written(db, file, &Written::default())?;
    arrivals.left.entry(before.photo).or_default().push(words.clone());
    // A photo the library knows was moved here and is no edit.
    if !is_new_photo {
        arrivals.came.entry(photo).or_default().push(file);
        return Ok(());
    }
    let looks_like_an_edit = match (before.captured, captured) {
        (Some(before), Some(after)) if before != after => return Ok(()),
        (Some(_), Some(_)) => true,
        // The name, and with it the post, is the same because the path is.
        _ => before.is_post,
    };
    if looks_like_an_edit {
        arrivals.edits.push(Edit {
            file,
            old: before.photo,
            new: photo,
            words,
        });
    }
    // Only worth a question when there is something to take over.
    if has_decisions(db, before.photo)? {
        db.execute(
            "INSERT OR IGNORE INTO edit_question (old_photo_id, new_photo_id) VALUES (?1, ?2)",
            [before.photo.0, photo.0],
        )?;
    }
    Ok(())
}

/// Hands on what belongs to the photos, once all files of the scan were read.
pub fn settle(db: &Transaction<'_>, arrivals: &Arrivals) -> StoreResult<()> {
    for (photo, files) in &arrivals.came {
        let mut sources = arrivals.left.get(photo).cloned().unwrap_or_default();
        for missing in missing_files(db, *photo)? {
            sources.push(save::written(db, missing)?);
        }
        for file in files {
            give_words(db, *file, &sources)?;
        }
    }
    for edit in &arrivals.edits {
        // The old photo is under another name now, so this may be the next shot of a burst.
        // The question stays.
        if arrivals.has_unread || arrivals.came.contains_key(&edit.old) {
            continue;
        }
        give_words(db, edit.file, std::slice::from_ref(&edit.words))?;
        let answered = db.execute(
            "UPDATE edit_question SET answer = 'same'
             WHERE old_photo_id = ?1 AND new_photo_id = ?2 AND answer IS NULL",
            [edit.old.0, edit.new.0],
        )?;
        // No open question: nothing to take over, or the user was faster.
        if answered == 0 {
            continue;
        }
        take_over_decisions(db, edit.old, edit.new)?;
    }
    Ok(())
}

/// Marks words and hashtags in the file as written by the app, if they were in every file that the
/// photo may have come from. A word too few stays in the file for good; a word too many
/// would let the app remove one of the user's.
fn give_words(db: &Transaction<'_>, file: FileId, sources: &[Written]) -> StoreResult<()> {
    if sources.is_empty() {
        return Ok(());
    }
    let fields: String = db
        .prepare_cached("SELECT fields FROM photo_file WHERE id = ?1")?
        .query_row([file.0], |row| row.get(0))?;
    let fields: WritableFields = serde_json::from_str(&fields)?;
    let mut written = Written {
        words: fields.keywords(),
        hashtags: fields.hashtags(),
    };
    for source in sources {
        written.words.retain(|word| source.words.contains(word));
        written.hashtags.retain(|tag| source.hashtags.contains(tag));
    }
    save::put_written(db, file, &written)
}

fn missing_files(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Vec<FileId>> {
    let mut statement =
        db.prepare_cached("SELECT id FROM photo_file WHERE photo_id = ?1 AND status = 'missing'")?;
    let files = statement.query_map([photo.0], |row| row.get(0).map(FileId))?;
    Ok(files.collect::<Result<_, _>>()?)
}

fn has_decisions(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<bool> {
    Ok(db
        .prepare(
            "SELECT 1 FROM photo WHERE id = ?1 AND human_date_start IS NOT NULL
             UNION ALL SELECT 1 FROM human_answer WHERE photo_id = ?1
             UNION ALL SELECT 1 FROM human_person WHERE photo_id = ?1",
        )?
        .exists([photo.0])?)
}

/// Copies what people decided about `from`. Decisions that `to` has already stay. The old
/// photo keeps its own, because a copy of it may still exist.
fn take_over_decisions(db: &Transaction<'_>, from: PhotoId, to: PhotoId) -> StoreResult<()> {
    for sql in [
        "INSERT OR IGNORE INTO human_answer (photo_id, tag_id, value_id, decided_at)
         SELECT ?2, tag_id, value_id, decided_at FROM human_answer WHERE photo_id = ?1",
        "INSERT OR IGNORE INTO human_person (photo_id, person_id, present)
         SELECT ?2, person_id, present FROM human_person WHERE photo_id = ?1",
        "UPDATE photo SET human_date_start = o.human_date_start, human_date_end = o.human_date_end,
             human_date_precision = o.human_date_precision
         FROM photo o WHERE o.id = ?1 AND photo.id = ?2 AND photo.human_date_start IS NULL",
    ] {
        db.execute(sql, [from.0, to.0])?;
    }
    tags::rebuild(db, Photos::Only(&[to]))
}

/// Pairs of old and new photo that nobody answered yet.
pub fn questions(db: &Transaction<'_>) -> StoreResult<Vec<(PhotoId, PhotoId)>> {
    let mut statement = db.prepare(
        "SELECT q.old_photo_id, q.new_photo_id FROM edit_question q
         JOIN photo n ON n.id = q.new_photo_id AND n.visible = 1
         WHERE q.answer IS NULL ORDER BY 2",
    )?;
    let rows = statement.query_map([], |row| Ok((PhotoId(row.get(0)?), PhotoId(row.get(1)?))))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// `is_same: None` is "모르겠음": nothing moves, and the question does not come back.
pub fn answer(db: &Transaction<'_>, old: PhotoId, new: PhotoId, is_same: Option<bool>) -> StoreResult<()> {
    let answer = match is_same {
        Some(true) => "same",
        Some(false) => "different",
        None => "unknown",
    };
    let rows = db.execute(
        "UPDATE edit_question SET answer = ?3 WHERE old_photo_id = ?1 AND new_photo_id = ?2 AND answer IS NULL",
        params![old.0, new.0, answer],
    )?;
    if rows == 0 {
        return Err(not_found("question"));
    }
    if is_same == Some(true) {
        take_over_decisions(db, old, new)?;
    }
    Ok(())
}
