//! Which words belong in which file, and what a save did to each file, step by step.

use std::collections::{BTreeSet, HashMap};

use potoa_core::{
    AppError, ErrorCode,
    ids::{FileId, JobId, PhotoId, SaveRunId},
    photo::PhotoFormat,
    save::{JpegBlocks, SaveOptions, WritableFields},
};
use rusqlite::{OptionalExtension, Row, Transaction, params};
use serde::{Deserialize, Serialize, de::Error as _};
use serde_json::Value;

use crate::{
    StoreError, StoreResult,
    convert::{Db, Words, id_list},
    library::{FileStatus, Stamp},
    now_ms,
    tags::not_found,
};

// What to write -------------------------------------------------------------

/// The words each photo should have in its files. Photos without any are left out.
pub fn wanted_words(
    db: &Transaction<'_>,
    photos: &[PhotoId],
    options: SaveOptions,
) -> StoreResult<HashMap<PhotoId, BTreeSet<String>>> {
    let mut statement = db.prepare(
        "SELECT s.photo_id, v.keyword FROM photo_tag s
             JOIN tag t ON t.id = s.tag_id AND t.enabled = 1 AND t.status = 'active'
             JOIN tag_value v ON v.id = s.value_id AND v.keyword IS NOT NULL
         WHERE s.photo_id IN (SELECT value FROM json_each(?1))
             AND (s.state = 'human' OR s.state = 'auto' AND NOT ?2)
         UNION ALL
         SELECT s.photo_id, p.name FROM photo_person s JOIN person p ON p.id = s.person_id
         WHERE ?3 AND s.photo_id IN (SELECT value FROM json_each(?1))
             AND (s.state = 'human_yes' OR s.state = 'auto' AND NOT ?2)",
    )?;
    let mut rows = statement.query(params![
        id_list(photos),
        options.human_only,
        options.include_people
    ])?;
    let mut words: HashMap<PhotoId, BTreeSet<String>> = HashMap::new();
    while let Some(row) = rows.next()? {
        words.entry(PhotoId(row.get(0)?)).or_default().insert(row.get(1)?);
    }
    Ok(words)
}

/// What the tags with the value `word` say about the photo now, for example "바다" where
/// "산" was corrected.
pub fn values_instead(db: &Transaction<'_>, photo: PhotoId, word: &str) -> StoreResult<BTreeSet<String>> {
    let mut statement = db.prepare_cached(
        "SELECT now.keyword FROM tag_value old
             JOIN photo_tag s ON s.tag_id = old.tag_id AND s.photo_id = ?1 AND s.state IN ('human', 'auto')
             JOIN tag_value now ON now.id = s.value_id
         WHERE old.keyword = ?2 AND now.keyword IS NOT NULL AND now.keyword <> ?2",
    )?;
    let words = statement.query_map(params![photo.0, word], |row| row.get(0))?;
    Ok(words.collect::<Result<_, _>>()?)
}

/// What the app wrote into a file. Only this may be removed again.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Written {
    pub words: BTreeSet<String>,
    /// At the end of the description.
    pub hashtags: BTreeSet<String>,
}

/// A file of a photo, as the last scan or save left it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavableFile {
    pub id: FileId,
    pub photo: PhotoId,
    pub format: PhotoFormat,
    pub path: String,
    pub stamp: Stamp,
    /// Why it cannot be written, as far as is known without looking.
    pub problem: Option<ErrorCode>,
    pub fields: WritableFields,
    pub written: Written,
}

/// Files in folders on the list, by path.
pub fn files(db: &Transaction<'_>, photos: &[PhotoId]) -> StoreResult<Vec<SavableFile>> {
    let mut statement = db.prepare(
        "SELECT f.id, f.photo_id, p.format, f.path, f.size, f.modified_ns, d.connected, f.status, f.fields,
             (SELECT json_group_array(w.keyword) FROM written_keyword w WHERE w.file_id = f.id),
             EXISTS (SELECT 1 FROM save_item i WHERE i.file_id = f.id AND i.step = 'skipped'
                 AND i.code = 'formatUnsupported' AND json_extract(i.before, '$.modified_ns') = f.modified_ns),
             (SELECT json_group_array(h.hashtag) FROM written_hashtag h WHERE h.file_id = f.id)
         FROM photo_file f JOIN photo p ON p.id = f.photo_id
             JOIN folder d ON d.id = f.folder_id AND d.active = 1
         WHERE f.photo_id IN (SELECT value FROM json_each(?1)) ORDER BY f.path_key",
    )?;
    let rows = statement.query_and_then([id_list(photos)], |row| -> StoreResult<SavableFile> {
        let problem = match row.get::<_, Db<FileStatus>>(7)?.0 {
            _ if !row.get::<_, bool>(6)? => Some(ErrorCode::FolderDisconnected),
            FileStatus::Missing => Some(ErrorCode::FileMissing),
            FileStatus::Unreadable => Some(ErrorCode::FileCorrupt),
            // An earlier save found out, and the file is still the same.
            FileStatus::Present => row.get::<_, bool>(10)?.then_some(ErrorCode::FormatUnsupported),
        };
        Ok(SavableFile {
            id: FileId(row.get(0)?),
            photo: PhotoId(row.get(1)?),
            format: row.get::<_, Db<_>>(2)?.0,
            path: row.get(3)?,
            stamp: Stamp {
                size: row.get::<_, i64>(4)? as u64,
                modified_ns: row.get(5)?,
            },
            problem,
            fields: serde_json::from_str(&row.get::<_, String>(8)?)?,
            written: Written {
                words: serde_json::from_str(&row.get::<_, String>(9)?)?,
                hashtags: serde_json::from_str(&row.get::<_, String>(11)?)?,
            },
        })
    })?;
    rows.collect()
}

pub fn all_photos(db: &Transaction<'_>) -> StoreResult<Vec<PhotoId>> {
    let mut statement = db.prepare("SELECT id FROM photo WHERE visible = 1")?;
    let ids = statement.query_map([], |row| Ok(PhotoId(row.get(0)?)))?;
    Ok(ids.collect::<Result<_, _>>()?)
}

/// Photos about which a save says less than the user may expect.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LeftOut {
    pub unsure: u32,
    pub not_analyzed: u32,
    pub human_dates: u32,
}

pub fn count_left_out(db: &Transaction<'_>, photos: &[PhotoId]) -> StoreResult<LeftOut> {
    let counts = db.query_row(
        "WITH chosen AS (SELECT value AS id FROM json_each(?1)),
              shown AS (SELECT id FROM tag WHERE enabled = 1 AND status = 'active')
         SELECT
             (SELECT count(DISTINCT photo_id) FROM photo_tag
              WHERE photo_id IN chosen AND tag_id IN shown AND state = 'unsure'),
             (SELECT count(*) FROM chosen WHERE EXISTS (SELECT 1 FROM shown WHERE NOT EXISTS
                 (SELECT 1 FROM photo_tag s WHERE s.photo_id = chosen.id AND s.tag_id = shown.id))),
             (SELECT count(*) FROM photo WHERE id IN chosen AND human_date_start IS NOT NULL)",
        [id_list(photos)],
        |row| {
            Ok(LeftOut {
                unsure: row.get(0)?,
                not_analyzed: row.get(1)?,
                human_dates: row.get(2)?,
            })
        },
    )?;
    Ok(counts)
}

// Runs ----------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    Running,
    /// The app ended in the middle.
    Interrupted,
    /// Finished, or given up by the user.
    Done,
    Restoring,
    RestoreInterrupted,
    /// As far as the files could be reached.
    Restored,
}

impl Words for RunStatus {
    const WORDS: &'static [(Self, &'static str)] = &[
        (Self::Running, "running"),
        (Self::Interrupted, "interrupted"),
        (Self::Done, "done"),
        (Self::Restoring, "restoring"),
        (Self::RestoreInterrupted, "restore_interrupted"),
        (Self::Restored, "restored"),
    ];
}

/// `Replacing` and `Restoring` are written before the file is touched. Everything else
/// says what is true on the disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Planned,
    Replacing,
    Saved,
    /// With a code: cannot be written. Without: the file already said it all.
    Skipped,
    Failed,
    Restoring,
    Restored,
    RestoreSkipped,
}

impl Words for Step {
    const WORDS: &'static [(Self, &'static str)] = &[
        (Self::Planned, "planned"),
        (Self::Replacing, "replacing"),
        (Self::Saved, "saved"),
        (Self::Skipped, "skipped"),
        (Self::Failed, "failed"),
        (Self::Restoring, "restoring"),
        (Self::Restored, "restored"),
        (Self::RestoreSkipped, "restore_skipped"),
    ];
}

/// A file as it was before the save. Stored as JSON and read with [`Before::parse`]:
/// restoring removes what is `None` here, so "not recorded" must never become `None`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Before {
    pub fields: WritableFields,
    /// `None`: not a JPEG, or saved before the app recorded them.
    #[serde(default)]
    pub blocks: Option<JpegBlocks>,
    pub written: BTreeSet<String>,
    /// None were recorded before the app kept them apart: then they stay in the file.
    #[serde(default)]
    pub hashtags: BTreeSet<String>,
    /// `None`: a sidecar that did not exist.
    pub hash: Option<String>,
    pub modified_ns: i64,
}

impl Before {
    /// Fails when a field is missing that this version knows and that has no safe meaning
    /// without a value. A migration has to fill it.
    fn parse(json: &str) -> StoreResult<Self> {
        let value: Value = serde_json::from_str(json)?;
        let known = Self {
            blocks: Some(JpegBlocks::default()),
            ..Self::default()
        };
        if is_missing_something(&value, &serde_json::to_value(known)?) {
            return Err(StoreError::Json(serde_json::Error::custom(
                "a field was not recorded",
            )));
        }
        Ok(serde_json::from_value(value)?)
    }
}

fn is_missing_something(value: &Value, known: &Value) -> bool {
    let (Value::Object(value), Value::Object(known)) = (value, known) else {
        return false;
    };
    known.iter().any(|(name, known)| match value.get(name) {
        Some(value) => is_missing_something(value, known),
        None => !["blocks", "hashtags"].contains(&name.as_str()),
    })
}

/// Stored as JSON. Without `wanted` or `written` a record says nothing, so only the last
/// field has a default.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct After {
    /// What the user saw and agreed to. The rest follows from it and the file.
    pub wanted: BTreeSet<String>,
    pub fields: WritableFields,
    pub written: BTreeSet<String>,
    #[serde(default)]
    pub hashtags: BTreeSet<String>,
    #[serde(default)]
    pub caption_too_long: bool,
}

/// What a run does with one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub run: SaveRunId,
    pub file: FileId,
    pub format: PhotoFormat,
    /// The photo, or the `.xmp` next to a RAW.
    pub path: String,
    pub step: Step,
    pub code: Option<ErrorCode>,
    pub before: Before,
    pub after: After,
    /// Of the file the save wrote.
    pub saved_hash: Option<String>,
    /// Of the file the restore wrote. `None` when it removes a sidecar.
    pub restored_hash: Option<String>,
}

/// An [`Item`] whose record is damaged or from another version of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable {
    pub run: SaveRunId,
    pub file: FileId,
    pub path: String,
    pub step: Step,
}

pub type Found = Result<Item, Unreadable>;

impl Item {
    /// The app made this `.xmp`, so taking the save back removes it.
    pub fn is_new_file(&self) -> bool {
        self.before.hash.is_none()
    }
}

/// `options` and `target` are kept for the history as the engine wrote them.
pub fn start(
    db: &Transaction<'_>,
    options: SaveOptions,
    target: &str,
    files: &[(FileId, String, After)],
) -> StoreResult<SaveRunId> {
    db.execute(
        "INSERT INTO save_run (options, target, status, started_at) VALUES (?1, ?2, 'running', ?3)",
        params![serde_json::to_string(&options)?, target, now_ms()],
    )?;
    let run = SaveRunId(db.last_insert_rowid() as u32);
    let mut statement = db.prepare(
        "INSERT INTO save_item (run_id, file_id, target_path, step, before, after)
         VALUES (?1, ?2, ?3, 'planned', ?4, ?5)",
    )?;
    let before = serde_json::to_string(&Before::default())?;
    for (file, path, after) in files {
        statement.execute(params![
            run.0,
            file.0,
            path,
            before,
            serde_json::to_string(after)?
        ])?;
    }
    Ok(run)
}

/// Forgets a run that never began.
pub fn discard(db: &Transaction<'_>, run: SaveRunId) -> StoreResult<()> {
    db.execute("DELETE FROM save_item WHERE run_id = ?1", [run.0])?;
    db.execute("DELETE FROM save_run WHERE id = ?1", [run.0])?;
    Ok(())
}

pub fn set_status(db: &Transaction<'_>, run: SaveRunId, status: RunStatus) -> StoreResult<()> {
    let ended = matches!(status, RunStatus::Done | RunStatus::Restored).then(now_ms);
    db.execute(
        "UPDATE save_run SET status = ?2, ended_at = ?3 WHERE id = ?1",
        params![run.0, Db(status), ended],
    )?;
    Ok(())
}

pub fn options(db: &Transaction<'_>, run: SaveRunId) -> StoreResult<SaveOptions> {
    let options = db
        .query_row("SELECT options FROM save_run WHERE id = ?1", [run.0], |row| {
            row.get::<_, String>(0)
        })
        .optional()?;
    serde_json::from_str(&options.ok_or_else(|| not_found("run"))?)
        .map_err(|_| AppError::new(ErrorCode::RecordUnreadable, "options of a save").into())
}

/// At the start of the app nothing works on a run. One whose job was cancelled is over.
pub fn interrupt_all(db: &Transaction<'_>) -> StoreResult<()> {
    end_cancelled(db)?;
    db.execute(
        "UPDATE save_run SET status = iif(status = 'running', 'interrupted', 'restore_interrupted')
         WHERE status IN ('running', 'restoring')",
        [],
    )?;
    Ok(())
}

/// Jobs are cancelled without asking the run.
pub fn end_cancelled(db: &Transaction<'_>) -> StoreResult<()> {
    db.execute(
        "UPDATE save_run SET status = 'done', ended_at = ?1
         WHERE status IN ('running', 'interrupted', 'restoring', 'restore_interrupted')
             AND id NOT IN (SELECT json_extract(scope, '$.run') FROM job
                 WHERE kind IN ('save', 'restore') AND ended_at IS NULL)",
        [now_ms()],
    )?;
    Ok(())
}

/// The job that works on the run or was interrupted while it did.
pub fn open_job(db: &Transaction<'_>, run: SaveRunId) -> StoreResult<Option<JobId>> {
    let sql = "SELECT id FROM job WHERE kind IN ('save', 'restore') AND ended_at IS NULL
         AND json_extract(scope, '$.run') = ?1";
    Ok(db
        .query_row(sql, [run.0], |row| row.get(0).map(JobId))
        .optional()?)
}

/// About the file itself, so that every other try ends the same way.
const FINAL: [ErrorCode; 3] = [
    ErrorCode::FormatUnsupported,
    ErrorCode::FileCorrupt,
    ErrorCode::RecordUnreadable,
];

/// Files that failed or could not be written get another chance if it can help.
pub fn plan_again(db: &Transaction<'_>, run: SaveRunId) -> StoreResult<usize> {
    let [a, b, c] = FINAL.map(ErrorCode::name);
    Ok(db.execute(
        "UPDATE save_item SET step = 'planned', code = NULL
         WHERE run_id = ?1 AND step IN ('failed', 'skipped') AND code NOT IN (?2, ?3, ?4)",
        params![run.0, a, b, c],
    )?)
}

// Items ---------------------------------------------------------------------

const ITEM: &str = "SELECT i.run_id, i.file_id, p.format, i.target_path, f.path, i.step, i.code, i.before,
         i.after, i.saved_hash, i.restored_hash
     FROM save_item i JOIN photo_file f ON f.id = i.file_id JOIN photo p ON p.id = f.photo_id";

fn read_item(row: &Row<'_>) -> StoreResult<Found> {
    let format = row.get::<_, Db<PhotoFormat>>(2)?.0;
    let step = row.get::<_, Db<Step>>(5)?.0;
    // Between steps a photo may be renamed. In the middle of one the old place counts, and
    // a sidecar stays where it is.
    let fixed = matches!(step, Step::Replacing | Step::Restoring) || format == PhotoFormat::Raw;
    let (run, file) = (SaveRunId(row.get(0)?), FileId(row.get(1)?));
    let path: String = row.get(if fixed { 3 } else { 4 })?;
    let before = Before::parse(&row.get::<_, String>(7)?);
    let after = serde_json::from_str(&row.get::<_, String>(8)?);
    let (Ok(before), Ok(after)) = (before, after) else {
        return Ok(Err(Unreadable {
            run,
            file,
            path,
            step,
        }));
    };
    Ok(Ok(Item {
        run,
        file,
        format,
        path,
        step,
        code: row
            .get::<_, Option<String>>(6)?
            .and_then(|code| ErrorCode::from_name(&code)),
        before,
        after,
        saved_hash: row.get(9)?,
        restored_hash: row.get(10)?,
    }))
}

/// The next files of the run in this step, after the file `after`.
pub fn next(
    db: &Transaction<'_>,
    run: SaveRunId,
    step: Step,
    after: FileId,
    most: usize,
) -> StoreResult<Vec<Found>> {
    let sql =
        format!("{ITEM} WHERE i.run_id = ?1 AND i.file_id > ?2 AND i.step = ?3 ORDER BY i.file_id LIMIT ?4");
    let mut statement = db.prepare_cached(&sql)?;
    let rows = statement.query_and_then(params![run.0, after.0, Db(step), most as i64], read_item)?;
    rows.collect()
}

pub fn count(db: &Transaction<'_>, run: SaveRunId, step: Step) -> StoreResult<u32> {
    let sql = "SELECT count(*) FROM save_item WHERE run_id = ?1 AND step = ?2";
    Ok(db.query_row(sql, params![run.0, Db(step)], |row| row.get(0))?)
}

/// Files that were being replaced when the app ended.
pub fn unfinished(db: &Transaction<'_>) -> StoreResult<Vec<Found>> {
    let mut statement = db.prepare(&format!("{ITEM} WHERE i.step IN ('replacing', 'restoring')"))?;
    let rows = statement.query_and_then([], read_item)?;
    rows.collect()
}

pub fn put(db: &Transaction<'_>, item: &Item) -> StoreResult<()> {
    db.prepare_cached(
        "UPDATE save_item SET target_path = ?3, step = ?4, code = ?5, before = ?6, after = ?7,
             saved_hash = ?8, restored_hash = ?9
         WHERE run_id = ?1 AND file_id = ?2",
    )?
    .execute(params![
        item.run.0,
        item.file.0,
        item.path,
        Db(item.step),
        item.code.map(ErrorCode::name),
        serde_json::to_string(&item.before)?,
        serde_json::to_string(&item.after)?,
        item.saved_hash,
        item.restored_hash,
    ])?;
    Ok(())
}

/// Whether a save may still need the backup of a file. Not after going back to an older
/// copy of the database, for example.
pub fn needs_backup(db: &Transaction<'_>, run: SaveRunId, file: FileId) -> StoreResult<bool> {
    Ok(db
        .prepare_cached(
            "SELECT 1 FROM save_run WHERE status IN ('running', 'restoring')
             UNION ALL SELECT 1 FROM save_item
             WHERE run_id = ?1 AND file_id = ?2 AND step IN ('replacing', 'restoring')",
        )?
        .exists([run.0, file.0])?)
}

/// Leaves the file of an unreadable record out of its run.
pub fn give_up(db: &Transaction<'_>, item: &Unreadable) -> StoreResult<()> {
    let step = match item.step {
        Step::Planned | Step::Replacing => Step::Failed,
        _ => Step::RestoreSkipped,
    };
    db.execute(
        "UPDATE save_item SET step = ?3, code = ?4 WHERE run_id = ?1 AND file_id = ?2",
        params![
            item.run.0,
            item.file.0,
            Db(step),
            ErrorCode::RecordUnreadable.name()
        ],
    )?;
    Ok(())
}

/// Remembers what a file now holds. `stamp` spares the next scan from reading it again.
pub fn put_content(
    db: &Transaction<'_>,
    item: &Item,
    fields: &WritableFields,
    written: &Written,
    stamp: Option<Stamp>,
) -> StoreResult<()> {
    put_written(db, item.file, written)?;
    // The row of a RAW describes the RAW, not its sidecar.
    if let Some(stamp) = stamp.filter(|_| item.format != PhotoFormat::Raw) {
        db.execute(
            "UPDATE photo_file SET fields = ?2, size = ?3, modified_ns = ?4 WHERE id = ?1",
            params![
                item.file.0,
                serde_json::to_string(fields)?,
                stamp.size as i64,
                stamp.modified_ns
            ],
        )?;
    }
    Ok(())
}

pub fn put_written(db: &Transaction<'_>, file: FileId, written: &Written) -> StoreResult<()> {
    for (table, column, list) in [
        ("written_keyword", "keyword", &written.words),
        ("written_hashtag", "hashtag", &written.hashtags),
    ] {
        db.prepare_cached(&format!("DELETE FROM {table} WHERE file_id = ?1"))?
            .execute([file.0])?;
        let sql = format!("INSERT INTO {table} (file_id, {column}) VALUES (?1, ?2)");
        let mut statement = db.prepare_cached(&sql)?;
        for text in list {
            statement.execute(params![file.0, text])?;
        }
    }
    Ok(())
}

pub fn written(db: &Transaction<'_>, file: FileId) -> StoreResult<Written> {
    let list = |sql: &str| -> StoreResult<BTreeSet<String>> {
        let mut statement = db.prepare_cached(sql)?;
        let list = statement.query_map([file.0], |row| row.get(0))?;
        Ok(list.collect::<Result<_, _>>()?)
    };
    Ok(Written {
        words: list("SELECT keyword FROM written_keyword WHERE file_id = ?1")?,
        hashtags: list("SELECT hashtag FROM written_hashtag WHERE file_id = ?1")?,
    })
}

/// Taking back a save writes the older content again, with other bytes. The save before
/// it, if the file still was as that one left it, has to know them to be taken back too.
pub fn hand_down_hash(db: &Transaction<'_>, item: &Item) -> StoreResult<()> {
    db.execute(
        "UPDATE save_item SET saved_hash = ?1
         WHERE file_id = ?2 AND run_id < ?3 AND step = 'saved' AND saved_hash = ?4",
        params![item.restored_hash, item.file.0, item.run.0, item.before.hash],
    )?;
    Ok(())
}

/// Whether a later save of this file still has to be taken back.
pub fn is_saved_later(db: &Transaction<'_>, item: &Item) -> StoreResult<bool> {
    let sql = "SELECT 1 FROM save_item WHERE file_id = ?1 AND run_id > ?2 AND step IN ('saved', 'restoring')";
    Ok(db.prepare_cached(sql)?.exists(params![item.file.0, item.run.0])?)
}

/// The last save that each file of the photo still shows, and how it was made.
pub fn last_saves(
    db: &Transaction<'_>,
    photo: PhotoId,
) -> StoreResult<HashMap<FileId, (SaveOptions, After)>> {
    let mut statement = db.prepare_cached(
        "SELECT i.file_id, r.options, i.after
         FROM save_item i JOIN save_run r ON r.id = i.run_id JOIN photo_file f ON f.id = i.file_id
         WHERE f.photo_id = ?1 AND i.step IN ('saved', 'restoring', 'restore_skipped')
         ORDER BY i.run_id",
    )?;
    let rows = statement.query_and_then([photo.0], |row| -> StoreResult<_> {
        let options = serde_json::from_str(&row.get::<_, String>(1)?);
        let after = serde_json::from_str(&row.get::<_, String>(2)?);
        Ok((FileId(row.get(0)?), options.ok().zip(after.ok())))
    })?;
    let mut last = HashMap::new();
    for row in rows {
        let (file, save) = row?;
        // Nothing is said about a file whose last record is unreadable.
        match save {
            Some(save) => last.insert(file, save),
            None => last.remove(&file),
        };
    }
    Ok(last)
}

// History -------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunRow {
    pub id: SaveRunId,
    pub started_at: i64,
    /// When the status became `Done` or `Restored`.
    pub ended_at: Option<i64>,
    /// `None`: unreadable.
    pub options: Option<SaveOptions>,
    pub target: String,
    pub status: RunStatus,
    pub planned: u32,
    /// Files the run wrote, even if that was taken back later.
    pub saved: u32,
    pub restored: u32,
    /// Files of the run that still are as it left them.
    pub in_effect: u32,
    pub captions_too_long: u32,
    /// Files the run did not come to.
    pub not_reached: u32,
    pub problems: Vec<Problem>,
}

impl RunRow {
    /// Files that [`plan_again`] and the job after it would try.
    pub fn retryable(&self) -> u32 {
        let again = |problem: &&Problem| {
            let is_open = matches!(problem.step, Step::Failed | Step::Skipped | Step::Replacing);
            is_open && !FINAL.contains(&problem.code)
        };
        self.not_reached + self.problems.iter().filter(again).count() as u32
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub file: FileId,
    pub path: String,
    pub step: Step,
    pub code: ErrorCode,
}

/// Newest first.
pub fn runs(db: &Transaction<'_>) -> StoreResult<Vec<RunRow>> {
    let mut statement = db.prepare(
        "SELECT r.id, r.started_at, r.options, r.target, r.status, count(i.file_id),
             total(i.step IN ('saved', 'restoring', 'restored', 'restore_skipped')
                 OR i.step = 'skipped' AND i.code IS NULL),
             total(i.step = 'restored'), total(i.step IN ('saved', 'restoring')),
             total(i.step = 'saved' AND json_extract(i.after, '$.caption_too_long')),
             r.ended_at, total(i.step = 'planned')
         FROM save_run r LEFT JOIN save_item i ON i.run_id = r.id
         GROUP BY r.id ORDER BY r.id DESC",
    )?;
    let mut problems = db.prepare(
        "SELECT target_path, step, code, file_id FROM save_item
         WHERE run_id = ?1 AND code IS NOT NULL ORDER BY target_path",
    )?;
    let rows = statement.query_and_then([], |row| -> StoreResult<RunRow> {
        let id = SaveRunId(row.get(0)?);
        let count = |column| row.get::<_, f64>(column).map(|count| count as u32);
        let problems = problems.query_map([id.0], |row| {
            Ok(Problem {
                file: FileId(row.get(3)?),
                path: row.get(0)?,
                step: row.get::<_, Db<Step>>(1)?.0,
                code: ErrorCode::from_name(&row.get::<_, String>(2)?).unwrap_or(ErrorCode::Internal),
            })
        })?;
        Ok(RunRow {
            id,
            started_at: row.get(1)?,
            ended_at: row.get(10)?,
            options: serde_json::from_str(&row.get::<_, String>(2)?).ok(),
            target: row.get(3)?,
            status: row.get::<_, Db<_>>(4)?.0,
            planned: row.get(5)?,
            saved: count(6)?,
            restored: count(7)?,
            in_effect: count(8)?,
            captions_too_long: count(9)?,
            not_reached: count(11)?,
            problems: problems.collect::<Result<_, _>>()?,
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELDS: &str = r#"{"xmp_subject":["바다"],"iptc_keywords":null,"xp_keywords":"바다","xmp_description":"제주","iptc_caption":null}"#;

    /// Records of older versions have to stay readable: restoring depends on them.
    #[test]
    fn stored_records_stay_readable() {
        let words = BTreeSet::from(["바다".to_owned()]);
        let hashtags = BTreeSet::from(["#바다".to_owned()]);
        let fields = WritableFields {
            xmp_subject: Some(vec!["바다".to_owned()]),
            xp_keywords: Some("바다".to_owned()),
            xmp_description: Some("제주".to_owned()),
            ..WritableFields::default()
        };
        let before = Before {
            fields: fields.clone(),
            blocks: Some(JpegBlocks {
                iptc: Some("base64:HAI=".to_owned()),
                iptc_digest: None,
                has_broken_xmp: true,
            }),
            written: words.clone(),
            hashtags: hashtags.clone(),
            hash: Some("ab".to_owned()),
            modified_ns: -5,
        };
        let stored = format!(
            r##"{{"fields":{FIELDS},"blocks":{{"iptc":"base64:HAI=","iptc_digest":null,"has_broken_xmp":true}},"written":["바다"],"hashtags":["#바다"],"hash":"ab","modified_ns":-5}}"##
        );
        assert_eq!(serde_json::to_string(&before).unwrap(), stored);
        assert_eq!(Before::parse(&stored).unwrap(), before);
        // Before the app recorded blocks and hashtags.
        let old = format!(r#"{{"fields":{FIELDS},"written":["바다"],"hash":"ab","modified_ns":-5}}"#);
        let expected = Before {
            blocks: None,
            hashtags: BTreeSet::new(),
            ..before
        };
        assert_eq!(Before::parse(&old).unwrap(), expected);

        let after = After {
            wanted: words.clone(),
            fields,
            written: words,
            hashtags,
            caption_too_long: true,
        };
        let stored = format!(
            r##"{{"wanted":["바다"],"fields":{FIELDS},"written":["바다"],"hashtags":["#바다"],"caption_too_long":true}}"##
        );
        assert_eq!(serde_json::to_string(&after).unwrap(), stored);
        assert_eq!(serde_json::from_str::<After>(&stored).unwrap(), after);
    }

    /// `None` means "was not in the file", and restoring would remove the field.
    #[test]
    fn a_field_that_was_not_recorded_is_not_taken_for_missing() {
        for name in ["iptc_caption", "xmp_subject"] {
            let stored = serde_json::to_value(Before::default()).unwrap();
            assert!(Before::parse(&stored.to_string()).is_ok());
            let mut old = stored.clone();
            old["fields"].as_object_mut().unwrap().remove(name);
            assert!(Before::parse(&old.to_string()).is_err(), "{name}");
        }
        assert!(Before::parse("damaged").is_err());
    }
}
