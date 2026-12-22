//! Questions for the decision model, its answers, and which photos still lack them.

use std::collections::{BTreeMap, HashSet};

use potoa_core::{
    ErrorCode,
    ids::{JobId, PhotoId, RevisionId, TagId},
    photo::{Orientation, PhotoFormat},
};
use rusqlite::{OptionalExtension, Row, Transaction, params};

use crate::{
    StoreResult,
    convert::Db,
    library::Stamp,
    now_ms,
    tags::{self, Photos, TagRow},
};

/// Everything besides the question that can change an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setup {
    /// `tags` or `faces`.
    pub purpose: &'static str,
    pub model: String,
    pub runtime: String,
    pub image_side: u32,
    pub prompt_version: u32,
    pub question_set: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SetupId(pub u32);

pub fn add_setup(db: &Transaction<'_>, setup: &Setup) -> StoreResult<SetupId> {
    if let Some(id) = find_setup(db, setup)? {
        return Ok(id);
    }
    db.execute(
        "INSERT INTO analysis_setup
             (purpose, model, runtime, image_side, prompt_version, question_set)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            setup.purpose,
            setup.model,
            setup.runtime,
            setup.image_side,
            setup.prompt_version,
            setup.question_set
        ],
    )?;
    Ok(SetupId(db.last_insert_rowid() as u32))
}

/// `None` until the first question was asked with it.
pub fn find_setup(db: &Transaction<'_>, setup: &Setup) -> StoreResult<Option<SetupId>> {
    Ok(db
        .query_row(
            "SELECT id FROM analysis_setup WHERE purpose = ?1 AND model = ?2 AND runtime = ?3
                 AND image_side = ?4 AND prompt_version = ?5 AND question_set = ?6",
            params![
                setup.purpose,
                setup.model,
                setup.runtime,
                setup.image_side,
                setup.prompt_version,
                setup.question_set
            ],
            |row| row.get(0).map(SetupId),
        )
        .optional()?)
}

/// Milliseconds for one photo, measured on this PC.
pub fn speed(db: &Transaction<'_>, setup: SetupId) -> StoreResult<Option<f64>> {
    Ok(db.query_row(
        "SELECT photo_ms FROM analysis_setup WHERE id = ?1",
        [setup.0],
        |row| row.get(0),
    )?)
}

pub fn set_speed(db: &Transaction<'_>, setup: SetupId, photo_ms: f64) -> StoreResult<()> {
    db.execute(
        "UPDATE analysis_setup SET photo_ms = ?2 WHERE id = ?1",
        params![setup.0, photo_ms],
    )?;
    Ok(())
}

/// The first wording of a built-in tag, asked together with the other eight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuiltinRevision {
    pub key: String,
    pub revision: RevisionId,
}

pub fn builtin_revisions(db: &Transaction<'_>) -> StoreResult<Vec<BuiltinRevision>> {
    let mut rows = db.prepare_cached(
        "SELECT t.builtin_key, r.id FROM tag_revision r JOIN tag t ON t.id = r.tag_id
         WHERE r.builtin = 1 ORDER BY t.position",
    )?;
    let read = |row: &Row<'_>| {
        Ok(BuiltinRevision {
            key: row.get(0)?,
            revision: RevisionId(row.get(1)?),
        })
    };
    Ok(rows.query_map([], read)?.collect::<Result<_, _>>()?)
}

/// Tags whose current question is asked alone: made by the user, or edited.
pub fn separate_tags(db: &Transaction<'_>) -> StoreResult<Vec<TagRow>> {
    let mut tags = tags::list(db)?;
    tags.retain(|tag| !tag.builtin_question);
    Ok(tags)
}

/// Makes a draft a real tag.
pub fn confirm(db: &Transaction<'_>, tag: TagId) -> StoreResult<()> {
    db.execute(
        "UPDATE tag SET status = 'active' WHERE id = ?1 AND status = 'draft'",
        [tag.0],
    )?;
    Ok(())
}

/// New photos get the current question too from now on.
pub fn apply_to_everything(db: &Transaction<'_>, revision: RevisionId) -> StoreResult<()> {
    db.execute(
        "UPDATE tag_revision SET whole_library = 1 WHERE id = ?1",
        [revision.0],
    )?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Range {
    Everything,
    Trial,
    /// The photos fixed when the job was started.
    Job(JobId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueuedPhoto {
    pub photo: PhotoId,
    pub year: Option<i16>,
    pub month: Option<u8>,
}

/// Photos with a file that can be read now, newest first and those without a date last.
pub fn photos(db: &Transaction<'_>, range: Range) -> StoreResult<Vec<QueuedPhoto>> {
    let (within, job) = match range {
        Range::Everything => ("?1 = 0", 0),
        Range::Trial => ("?1 = 0 AND p.id IN (SELECT photo_id FROM trial_photo)", 0),
        Range::Job(job) => (
            "p.id IN (SELECT photo_id FROM job_photo WHERE job_id = ?1)",
            job.0,
        ),
    };
    let mut rows = db.prepare_cached(&format!(
        "SELECT p.id, CAST(strftime('%Y', p.date_start, 'unixepoch') AS INTEGER),
             iif(p.date_precision > 1, CAST(strftime('%m', p.date_start, 'unixepoch') AS INTEGER), NULL)
         FROM photo p
         WHERE p.visible = 1 AND {within}
             AND EXISTS (SELECT 1 FROM photo_file f JOIN folder d ON d.id = f.folder_id
                 WHERE f.photo_id = p.id AND {READABLE})
         ORDER BY p.date_start DESC, p.date_precision DESC, p.main_folder_key, p.main_name_key, p.id"
    ))?;
    let read = |row: &Row<'_>| {
        Ok(QueuedPhoto {
            photo: PhotoId(row.get(0)?),
            year: row.get(1)?,
            month: row.get(2)?,
        })
    };
    Ok(rows.query_map([job], read)?.collect::<Result<_, _>>()?)
}

const READABLE: &str = "f.status = 'present' AND d.active = 1 AND d.connected = 1";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoSource {
    pub path: String,
    /// The folder of the library it belongs to.
    pub folder: String,
    pub format: PhotoFormat,
    pub orientation: Orientation,
    /// As it was imported.
    pub stamp: Stamp,
}

/// Any readable file of the photo: they all hold the same image.
pub fn source(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Option<PhotoSource>> {
    let mut row = db.prepare_cached(&format!(
        "SELECT f.path, p.format, f.orientation, d.path, f.size, f.modified_ns
         FROM photo p JOIN photo_file f ON f.photo_id = p.id JOIN folder d ON d.id = f.folder_id
         WHERE p.id = ?1 AND {READABLE} ORDER BY f.path_key LIMIT 1"
    ))?;
    Ok(row
        .query_row([photo.0], |row| {
            Ok(PhotoSource {
                path: row.get(0)?,
                folder: row.get(3)?,
                format: row.get::<_, Db<PhotoFormat>>(1)?.0,
                orientation: Orientation::from_exif(row.get(2)?),
                stamp: Stamp {
                    size: row.get::<_, i64>(4)? as u64,
                    modified_ns: row.get(5)?,
                },
            })
        })
        .optional()?)
}

/// Photos with an answer or a failure. A failure is tried again only when somebody
/// removes it, see [`forget_failures`].
pub fn answered(db: &Transaction<'_>, revision: RevisionId, setup: SetupId) -> StoreResult<HashSet<PhotoId>> {
    let mut rows =
        db.prepare_cached("SELECT photo_id FROM ai_answer WHERE revision_id = ?1 AND setup_id = ?2")?;
    Ok(rows
        .query_map([revision.0, setup.0], |row| row.get(0).map(PhotoId))?
        .collect::<Result<_, _>>()?)
}

/// Screenshots and documents.
pub fn not_ordinary(db: &Transaction<'_>) -> StoreResult<HashSet<PhotoId>> {
    let mut rows = db.prepare_cached("SELECT photo_id FROM not_ordinary")?;
    Ok(rows
        .query_map([], |row| row.get(0).map(PhotoId))?
        .collect::<Result<_, _>>()?)
}

pub fn is_ordinary(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<bool> {
    let mut row = db.prepare_cached("SELECT 1 FROM not_ordinary WHERE photo_id = ?1")?;
    Ok(!row.exists([photo.0])?)
}

/// The answer to one question: probabilities by value key, or why there is none.
pub type Answer = Result<BTreeMap<String, f64>, ErrorCode>;

/// Stores the answers of one photo and brings its tag states up to date.
pub fn store_answers(
    db: &Transaction<'_>,
    photo: PhotoId,
    setup: SetupId,
    answers: &[(RevisionId, Answer)],
) -> StoreResult<()> {
    let mut insert = db.prepare_cached(
        "INSERT OR REPLACE INTO ai_answer (photo_id, revision_id, setup_id, probabilities, error, answered_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
    )?;
    for (revision, answer) in answers {
        let probabilities = answer.as_ref().ok().map(serde_json::to_string).transpose()?;
        let error = answer.as_ref().err().map(|code| code.name());
        insert.execute(params![
            photo.0,
            revision.0,
            setup.0,
            probabilities,
            error,
            now_ms()
        ])?;
    }
    tags::rebuild(db, Photos::Only(&[photo]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Decode,
    Analyze,
    Faces,
}

/// Puts the photo's files on the list of problem files.
pub fn report_problem(
    db: &Transaction<'_>,
    photo: PhotoId,
    stage: Stage,
    code: ErrorCode,
) -> StoreResult<()> {
    let stage = match stage {
        Stage::Decode => "decode",
        Stage::Analyze => "analyze",
        Stage::Faces => "faces",
    };
    db.execute(
        "INSERT OR REPLACE INTO file_problem (path_key, stage, path, photo_id, code, size, modified_ns, at)
         SELECT path_key, ?2, path, photo_id, ?3, size, modified_ns, ?4
         FROM photo_file WHERE photo_id = ?1 AND status = 'present'",
        params![photo.0, stage, code.name(), now_ms()],
    )?;
    Ok(())
}

/// Photos where the question of an enabled tag ended without an answer. Asked for with every
/// step of a job, so it only looks into the index.
pub fn count_failed(db: &Transaction<'_>) -> StoreResult<u32> {
    let mut row = db.prepare_cached(
        "SELECT count(DISTINCT s.photo_id)
         FROM tag t CROSS JOIN photo_tag s ON s.tag_id = t.id AND s.value_id IS NULL AND s.state = 'failed'
         JOIN photo p ON p.id = s.photo_id AND p.visible = 1
         WHERE t.enabled = 1 AND t.status = 'active'",
    )?;
    Ok(row.query_row([], |row| row.get(0))?)
}

/// Lets the next run try the photo again.
pub fn forget_failures(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<()> {
    db.execute(
        "DELETE FROM ai_answer WHERE photo_id = ?1 AND error IS NOT NULL",
        [photo.0],
    )?;
    // Where faces were found, nothing failed.
    db.execute(
        "DELETE FROM face_scan WHERE photo_id = ?1 AND photo_id NOT IN (SELECT photo_id FROM face)",
        [photo.0],
    )?;
    db.execute(
        "DELETE FROM file_problem WHERE photo_id = ?1 AND stage IN ('decode', 'analyze', 'faces')",
        [photo.0],
    )?;
    tags::rebuild(db, Photos::Only(&[photo]))
}
