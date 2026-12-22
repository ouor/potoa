//! Folders, files and the photos inside them (PRD 4.1).
//!
//! A photo is image content; a file is a path that holds it. Everything a photo gets from
//! its files (visibility, main file, automatic date) is derived by [`refresh_photo`].

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    time::SystemTime,
};

use jiff::civil::DateTime;
use potoa_core::{
    ErrorCode, ReadProblem,
    date::{DateSource, PartialDate, PhotoDate, choose_automatic, is_plausible},
    file_name::{NameContext, NameFacts, RULES_VERSION, parse},
    ids::{FileId, FolderId, PhotoId},
    photo::{ContentHash, Coordinates, Fingerprint},
    ports::{FileMetadata, FileStat, PlaceNames},
};
use rusqlite::{OptionalExtension, Transaction, params};

use crate::{
    StoreResult, analysis,
    convert::{DateColumns, Db, Words, read_date},
    edits::{self, Arrivals, Before},
    now_ms,
    tags::not_found,
};

/// For comparing paths, because Windows ignores case.
pub fn path_key(path: &str) -> String {
    path.replace('/', "\\").to_lowercase()
}

/// All paths inside a folder start with this.
fn inside(folder_key: &str) -> String {
    format!("{}\\", folder_key.trim_end_matches('\\'))
}

/// Folder and file name.
fn split_path(path: &str) -> (&str, &str) {
    path.rsplit_once('\\').unwrap_or(("", path))
}

fn stem(path: &str) -> &str {
    let (_, name) = split_path(path);
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

// Folders -------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderRow {
    pub id: FolderId,
    pub path: String,
    pub connected: bool,
}

/// Folders on the list, by path.
pub fn folders(db: &Transaction<'_>) -> StoreResult<Vec<FolderRow>> {
    let mut statement =
        db.prepare("SELECT id, path, connected FROM folder WHERE active = 1 ORDER BY path_key")?;
    let rows = statement.query_map([], |row| {
        Ok(FolderRow {
            id: FolderId(row.get(0)?),
            path: row.get(1)?,
            connected: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Adds a folder or brings a removed one back, with everything known about its photos.
pub fn add_folder(db: &Transaction<'_>, path: &str, now: DateTime) -> StoreResult<FolderId> {
    let key = path_key(path);
    let id = db.query_row(
        "INSERT INTO folder (path, path_key) VALUES (?1, ?2)
         ON CONFLICT (path_key) DO UPDATE SET active = 1, path = excluded.path RETURNING id",
        [path, &key],
        |row| row.get(0),
    )?;
    assign_folders(db, &key, now)?;
    Ok(FolderId(id))
}

/// Takes a folder off the list. Its data stays for the day it comes back.
pub fn remove_folder(db: &Transaction<'_>, folder: FolderId, now: DateTime) -> StoreResult<()> {
    let key: Option<String> = db
        .query_row(
            "UPDATE folder SET active = 0 WHERE id = ?1 AND active = 1 RETURNING path_key",
            [folder.0],
            |row| row.get(0),
        )
        .optional()?;
    assign_folders(db, &key.ok_or_else(|| not_found("folder"))?, now)
}

/// Folders on the list may overlap. A file belongs to the innermost one, or stays with
/// its removed folder when none is left.
fn assign_folders(db: &Transaction<'_>, key: &str, now: DateTime) -> StoreResult<()> {
    let active = innermost_first(db)?;
    let prefix = inside(key);
    let files: Vec<(u32, u32, u32, String)> = db
        .prepare(
            "SELECT id, photo_id, folder_id, path_key FROM photo_file
             WHERE path_key >= ?1 AND path_key < ?1 || char(1114111)",
        )?
        .query_map([prefix], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
        })?
        .collect::<Result<_, _>>()?;
    let mut photos = BTreeSet::new();
    for (file, photo, folder, path) in files {
        let owner = active.iter().find(|(_, prefix)| path.starts_with(prefix));
        let owner = owner.map_or(folder, |(id, _)| *id);
        if owner != folder {
            db.prepare_cached("UPDATE photo_file SET folder_id = ?2 WHERE id = ?1")?
                .execute([file, owner])?;
        }
        photos.insert(PhotoId(photo));
    }
    refresh_photos(db, photos, now)
}

/// Folders on the list with what the keys inside them start with.
fn innermost_first(db: &Transaction<'_>) -> StoreResult<Vec<(u32, String)>> {
    let mut statement =
        db.prepare_cached("SELECT id, path_key FROM folder WHERE active = 1 ORDER BY length(path_key) DESC")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, inside(&row.get::<_, String>(1)?))))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FolderCounts {
    pub photos: u32,
    pub missing: u32,
}

pub fn folder_counts(db: &Transaction<'_>, folder: FolderId) -> StoreResult<FolderCounts> {
    Ok(db.query_row(
        "SELECT count(DISTINCT iif(status = 'present', photo_id, NULL)), count(iif(status = 'missing', 1, NULL))
         FROM photo_file WHERE folder_id = ?1",
        [folder.0],
        |row| {
            Ok(FolderCounts {
                photos: row.get(0)?,
                missing: row.get(1)?,
            })
        },
    )?)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SkipReason {
    Unsupported,
    /// Opening it would start a download (EX-13).
    CloudOnly,
    UnreadableFile,
    /// Counted once, with an empty extension: nobody knows what is inside.
    UnreadableFolder,
}

impl Words for SkipReason {
    const WORDS: &'static [(Self, &'static str)] = &[
        (Self::Unsupported, "unsupported"),
        (Self::CloudOnly, "cloud_only"),
        (Self::UnreadableFile, "unreadable_file"),
        (Self::UnreadableFolder, "unreadable_folder"),
    ];
}

/// Number of files by reason and extension, without the dot.
pub type Skipped = BTreeMap<(SkipReason, String), u32>;

pub fn skipped(db: &Transaction<'_>, folder: FolderId) -> StoreResult<Skipped> {
    let mut statement =
        db.prepare("SELECT reason, extension, files FROM skipped_kind WHERE folder_id = ?1")?;
    let rows = statement.query_map([folder.0], |row| {
        Ok(((row.get::<_, Db<_>>(0)?.0, row.get(1)?), row.get(2)?))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The folder itself cannot be reached. Nothing is known about its files, so they stay
/// as they are (EX-11).
pub fn set_disconnected(db: &Transaction<'_>, folder: FolderId) -> StoreResult<()> {
    db.execute("UPDATE folder SET connected = 0 WHERE id = ?1", [folder.0])?;
    Ok(())
}

/// Records that a folder was looked through completely.
pub fn finish_scan(db: &Transaction<'_>, folder: FolderId, skipped: &Skipped) -> StoreResult<()> {
    db.execute(
        "UPDATE folder SET connected = 1, scanned_at = ?2 WHERE id = ?1",
        params![folder.0, now_ms()],
    )?;
    db.execute("DELETE FROM skipped_kind WHERE folder_id = ?1", [folder.0])?;
    let mut insert =
        db.prepare("INSERT INTO skipped_kind (folder_id, reason, extension, files) VALUES (?1, ?2, ?3, ?4)")?;
    for ((reason, extension), files) in skipped {
        insert.execute(params![folder.0, Db(*reason), extension, files])?;
    }
    Ok(())
}

// Files ---------------------------------------------------------------------

/// Size and time of a file. While they stay the same it is not read again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stamp {
    pub size: u64,
    pub modified_ns: i64,
}

impl Stamp {
    pub fn of(found: &FileStat) -> Self {
        let since = found.modified.duration_since(SystemTime::UNIX_EPOCH);
        Self {
            size: found.size,
            modified_ns: match since {
                Ok(after) => after.as_nanos() as i64,
                Err(before) => -(before.duration().as_nanos() as i64),
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownFile {
    pub id: FileId,
    pub folder: FolderId,
    pub stamp: Stamp,
    pub status: FileStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Present,
    Missing,
    /// There, but broken.
    Unreadable,
}

impl Words for FileStatus {
    const WORDS: &'static [(Self, &'static str)] = &[
        (Self::Present, "present"),
        (Self::Missing, "missing"),
        (Self::Unreadable, "unreadable"),
    ];
}

/// All files with a photo, by path key.
pub fn known_files(db: &Transaction<'_>) -> StoreResult<HashMap<String, KnownFile>> {
    let mut statement =
        db.prepare("SELECT path_key, id, folder_id, size, modified_ns, status FROM photo_file")?;
    let rows = statement.query_map([], |row| {
        let file = KnownFile {
            id: FileId(row.get(1)?),
            folder: FolderId(row.get(2)?),
            stamp: Stamp {
                size: row.get::<_, i64>(3)? as u64,
                modified_ns: row.get(4)?,
            },
            status: row.get::<_, Db<_>>(5)?.0,
        };
        Ok((row.get(0)?, file))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Files that are there again unchanged, and files that are gone.
pub fn set_present(db: &Transaction<'_>, files: &[FileId], present: bool, now: DateTime) -> StoreResult<()> {
    let status = Db(if present {
        FileStatus::Present
    } else {
        FileStatus::Missing
    });
    let mut photos = BTreeSet::new();
    for file in files {
        let (photo, key): (u32, String) = db
            .prepare_cached("UPDATE photo_file SET status = ?2 WHERE id = ?1 RETURNING photo_id, path_key")?
            .query_row(params![file.0, status], |row| Ok((row.get(0)?, row.get(1)?)))?;
        photos.insert(PhotoId(photo));
        if !present {
            // Nobody can repair a file that is gone.
            db.prepare_cached("DELETE FROM file_problem WHERE path_key = ?1")?
                .execute([key])?;
        }
    }
    refresh_photos(db, photos, now)
}

/// A photo file that was found and read.
#[derive(Debug, Clone)]
pub struct ReadFile {
    pub path: String,
    pub stamp: Stamp,
    pub metadata: FileMetadata,
    pub place: Option<PlaceNames>,
}

/// Stores a file under its photo. Renamed files are recognized by their content and
/// edited ones by their path. `None`: its folder was taken off the list meanwhile. After the
/// last file of a scan `arrivals` goes to [`edits::settle`].
pub fn put_file(
    db: &Transaction<'_>,
    file: &ReadFile,
    names: &NameContext,
    arrivals: &mut Arrivals,
) -> StoreResult<Option<PhotoId>> {
    let key = path_key(&file.path);
    let folders = innermost_first(db)?;
    let Some((folder, _)) = folders.iter().find(|(_, prefix)| key.starts_with(prefix)) else {
        return Ok(None);
    };
    let (photo, is_new_photo) = put_photo(db, file, &key)?;
    let believable = |date: &PartialDate| is_plausible(*date, names.now);
    let at_this_path = db
        .prepare_cached(
            "SELECT id, photo_id, captured_start, captured_precision, post_id
             FROM photo_file WHERE path_key = ?1",
        )?
        .query_row([&key], |row| {
            let before = Before {
                photo: PhotoId(row.get(1)?),
                captured: read_date(row.get(2)?, row.get(3)?).filter(believable),
                is_post: row.get::<_, Option<String>>(4)?.is_some(),
            };
            Ok((FileId(row.get(0)?), before))
        })
        .optional()?;
    // The same content under a path that is gone: the file was moved or renamed.
    let moved_from = match &at_this_path {
        Some(_) => None,
        None => db
            .prepare_cached(
                "SELECT id FROM photo_file WHERE photo_id = ?1 AND status = 'missing' ORDER BY id LIMIT 1",
            )?
            .query_row([photo.0], |row| Ok(FileId(row.get(0)?)))
            .optional()?,
    };

    let row = match at_this_path.as_ref().map(|(row, _)| *row).or(moved_from) {
        Some(row) => row,
        None => new_file_row(db, photo, FolderId(*folder), &key)?,
    };
    write_file(db, row, photo, FolderId(*folder), file)?;
    write_name(db, row, stem(&file.path), names)?;
    refresh_photo(db, photo, names.now)?;
    match at_this_path {
        Some((_, before)) if before.photo != photo => {
            refresh_photo(db, before.photo, names.now)?;
            let captured = file.metadata.captured.filter(believable);
            edits::note_other_content(db, arrivals, row, &before, photo, captured, is_new_photo)?;
        }
        None if !is_new_photo => {
            edits::note_new_path(db, arrivals, row, photo, moved_from.is_some())?;
        }
        _ => {}
    }
    clear_problem(db, &file.path, ProblemStage::Read)?;
    Ok(Some(photo))
}

fn put_photo(db: &Transaction<'_>, file: &ReadFile, key: &str) -> StoreResult<(PhotoId, bool)> {
    let metadata = &file.metadata;
    let fingerprint = fingerprint_text(&metadata.fingerprint);
    let known = db
        .prepare_cached("SELECT id FROM photo WHERE fingerprint = ?1")?
        .query_row([&fingerprint], |row| Ok(PhotoId(row.get(0)?)))
        .optional()?;
    let photo = match known {
        Some(photo) => photo,
        None => {
            let Fingerprint {
                format,
                width,
                height,
                ..
            } = metadata.fingerprint;
            let (folder, name) = split_path(key);
            db.prepare_cached(
                "INSERT INTO photo (fingerprint, format, width, height, ratio, main_folder_key, main_name_key, created_at)
                 VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, ?7)",
            )?
            .execute(params![fingerprint, Db(format), width, height, folder, name, now_ms()])?;
            PhotoId(db.last_insert_rowid() as u32)
        }
    };
    if let Some(at) = metadata.coordinates {
        db.prepare_cached("UPDATE photo SET latitude = ?2, longitude = ?3 WHERE id = ?1")?
            .execute(params![photo.0, at.latitude, at.longitude])?;
        if let Some(place) = &file.place {
            put_place(db, photo, place)?;
        }
    }
    Ok((photo, known.is_none()))
}

/// Stored, and how a photo is found again: it must never change.
fn fingerprint_text(fingerprint: &Fingerprint) -> String {
    let (algorithm, hash) = match &fingerprint.hash {
        ContentHash::ImageData(hash) => ("image", hash),
        ContentHash::WholeFile(hash) => ("file", hash),
    };
    let format = fingerprint.format.name();
    let Fingerprint { width, height, .. } = fingerprint;
    format!("{format}:{width}:{height}:{algorithm}:{hash}")
}

/// A row for [`write_file`] and [`write_name`] to fill.
fn new_file_row(db: &Transaction<'_>, photo: PhotoId, folder: FolderId, key: &str) -> StoreResult<FileId> {
    db.prepare_cached(
        "INSERT INTO photo_file (photo_id, folder_id, path, path_key, size, modified_ns, status, fields,
             parsed_name, rules_version, origin)
         VALUES (?1, ?2, ?3, ?3, 0, 0, 'present', '{}', '', 0, 'unknown')",
    )?
    .execute(params![photo.0, folder.0, key])?;
    Ok(FileId(db.last_insert_rowid() as u32))
}

fn write_file(
    db: &Transaction<'_>,
    row: FileId,
    photo: PhotoId,
    folder: FolderId,
    file: &ReadFile,
) -> StoreResult<()> {
    let captured = file.metadata.captured.map(DateColumns::from);
    db.prepare_cached(
        "UPDATE photo_file SET photo_id = ?2, folder_id = ?3, path = ?4, path_key = ?5, size = ?6,
             modified_ns = ?7, status = 'present', orientation = ?8, captured_start = ?9,
             captured_precision = ?10, fields = ?11 WHERE id = ?1",
    )?
    .execute(params![
        row.0,
        photo.0,
        folder.0,
        file.path,
        path_key(&file.path),
        file.stamp.size as i64,
        file.stamp.modified_ns,
        file.metadata.orientation.exif(),
        captured.map(|c| c.start),
        captured.map(|c| c.precision),
        serde_json::to_string(&file.metadata.fields)?,
    ])?;
    Ok(())
}

/// A new name without a date does not take away what the old one said (PRD IMP-4).
fn write_name(db: &Transaction<'_>, file: FileId, name: &str, names: &NameContext) -> StoreResult<()> {
    let facts = parse(name, names);
    let had_date = db
        .prepare_cached("SELECT 1 FROM photo_file WHERE id = ?1 AND name_date_start IS NOT NULL")?
        .exists([file.0])?;
    if facts.date.is_none() && had_date {
        return Ok(());
    }
    write_name_facts(db, file, name, &facts)
}

fn write_name_facts(db: &Transaction<'_>, file: FileId, name: &str, facts: &NameFacts) -> StoreResult<()> {
    let date = facts.date.map(|date| DateColumns::from(date.value));
    db.prepare_cached(
        "UPDATE photo_file SET parsed_name = ?2, rules_version = ?3, origin = ?4, account = ?5, post_id = ?6,
             name_date_start = ?7, name_date_precision = ?8, name_date_source = ?9 WHERE id = ?1",
    )?
    .execute(params![
        file.0,
        name,
        RULES_VERSION,
        Db(facts.origin),
        facts.account,
        facts.post_id,
        date.map(|d| d.start),
        date.map(|d| d.precision),
        facts.date.map(|date| Db(date.source)),
    ])?;
    Ok(())
}

/// Reads stored names again after the rules for them changed. No file is touched.
pub fn parse_old_names(db: &Transaction<'_>, names: &NameContext) -> StoreResult<()> {
    let old: Vec<(u32, u32, String)> = db
        .prepare("SELECT id, photo_id, parsed_name FROM photo_file WHERE rules_version < ?1")?
        .query_map([RULES_VERSION], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<Result<_, _>>()?;
    for (file, _, name) in &old {
        write_name_facts(db, FileId(*file), name, &parse(name, names))?;
    }
    refresh_photos(
        db,
        old.iter().map(|(_, photo, _)| PhotoId(*photo)).collect(),
        names.now,
    )
}

// Photos --------------------------------------------------------------------

fn refresh_photos(db: &Transaction<'_>, photos: BTreeSet<PhotoId>, now: DateTime) -> StoreResult<()> {
    photos
        .into_iter()
        .try_for_each(|photo| refresh_photo(db, photo, now))
}

/// Derives what a photo has from its files. A photo whose last file went to another
/// photo keeps its old values and is hidden.
fn refresh_photo(db: &Transaction<'_>, photo: PhotoId, now: DateTime) -> StoreResult<()> {
    struct File {
        key: String,
        shown: bool,
        turned: bool,
        dates: [Option<PhotoDate>; 2],
    }
    let files: Vec<File> = db
        .prepare_cached(
            "SELECT f.path_key, f.status = 'present' AND d.active, f.orientation >= 5,
                 f.captured_start, f.captured_precision,
                 f.name_date_start, f.name_date_precision, f.name_date_source
             FROM photo_file f JOIN folder d ON d.id = f.folder_id
             WHERE f.photo_id = ?1",
        )?
        .query_map([photo.0], |row| {
            let captured = read_date(row.get(3)?, row.get(4)?);
            let named = read_date(row.get(5)?, row.get(6)?);
            let named_source: Option<Db<DateSource>> = row.get(7)?;
            Ok(File {
                key: row.get(0)?,
                shown: row.get(1)?,
                turned: row.get(2)?,
                dates: [
                    captured.map(|value| PhotoDate {
                        value,
                        source: DateSource::Capture,
                    }),
                    named.zip(named_source).map(|(value, source)| PhotoDate {
                        value,
                        source: source.0,
                    }),
                ],
            })
        })?
        .collect::<Result<_, _>>()?;
    let main = files
        .iter()
        .min_by_key(|file| (!file.shown, split_path(&file.key)));
    let Some(main) = main else {
        db.prepare_cached("UPDATE photo SET visible = 0 WHERE id = ?1")?
            .execute([photo.0])?;
        return Ok(());
    };
    let evidence: Vec<PhotoDate> = files
        .iter()
        .flat_map(|file| file.dates)
        .flatten()
        .filter(|date| is_plausible(date.value, now))
        .collect();
    let automatic = choose_automatic(&evidence);
    let columns = automatic.map(|date| DateColumns::from(date.value));
    let (folder, name) = split_path(&main.key);
    db.prepare_cached(
        "UPDATE photo SET visible = ?2, main_folder_key = ?3, main_name_key = ?4,
             ratio = iif(?5, CAST(height AS REAL) / width, CAST(width AS REAL) / height),
             auto_date_start = ?6, auto_date_end = ?7, auto_date_precision = ?8, auto_date_source = ?9
         WHERE id = ?1",
    )?
    .execute(params![
        photo.0,
        main.shown,
        folder,
        name,
        main.turned,
        columns.map(|c| c.start),
        columns.map(|c| c.end),
        columns.map(|c| c.precision),
        automatic.map(|date| Db(date.source)),
    ])?;
    Ok(())
}

/// Also hidden ones and those of a folder that was taken off the list.
pub fn has_photos(db: &Transaction<'_>) -> StoreResult<bool> {
    Ok(db.query_row("SELECT EXISTS (SELECT 1 FROM photo)", [], |row| row.get(0))?)
}

pub fn count_photos(db: &Transaction<'_>) -> StoreResult<u32> {
    Ok(
        db.query_row("SELECT count(*) FROM photo WHERE visible = 1", [], |row| {
            row.get(0)
        })?,
    )
}

pub fn count_with_place(db: &Transaction<'_>) -> StoreResult<u32> {
    Ok(db.query_row(
        "SELECT count(*) FROM photo WHERE visible = 1 AND country_id IS NOT NULL",
        [],
        |row| row.get(0),
    )?)
}

/// Photos that came after the full run started and wait for the user's word (IMP-8).
/// Empty before the first full run: until then all photos are new.
pub fn new_photos(db: &Transaction<'_>) -> StoreResult<Vec<PhotoId>> {
    let mut statement = db.prepare(
        "WITH builtin AS (SELECT id FROM tag_revision WHERE builtin = 1),
              open_job AS (SELECT id FROM job WHERE kind = 'tags' AND ended_at IS NULL)
         SELECT p.id FROM photo p
         WHERE p.visible = 1
           AND EXISTS (SELECT 1 FROM ai_answer a WHERE a.revision_id IN builtin
                       AND a.photo_id NOT IN (SELECT photo_id FROM trial_photo))
           AND NOT EXISTS (SELECT 1 FROM ai_answer a WHERE a.photo_id = p.id AND a.revision_id IN builtin)
           AND NOT EXISTS (SELECT 1 FROM open_job j WHERE j.id NOT IN (SELECT job_id FROM job_photo))
           AND NOT EXISTS (SELECT 1 FROM job_photo j WHERE j.photo_id = p.id AND j.job_id IN open_job)",
    )?;
    let rows = statement.query_map([], |row| Ok(PhotoId(row.get(0)?)))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// Places --------------------------------------------------------------------

/// Photos whose coordinates could not be named yet, because the place data was missing.
pub fn unnamed_places(db: &Transaction<'_>) -> StoreResult<Vec<(PhotoId, Coordinates)>> {
    let mut statement = db.prepare(
        "SELECT id, latitude, longitude FROM photo
         WHERE latitude IS NOT NULL AND longitude IS NOT NULL AND country_id IS NULL",
    )?;
    let rows = statement.query_map([], |row| {
        let at = Coordinates {
            latitude: row.get(1)?,
            longitude: row.get(2)?,
        };
        Ok((PhotoId(row.get(0)?), at))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

pub fn put_place(db: &Transaction<'_>, photo: PhotoId, names: &PlaceNames) -> StoreResult<()> {
    let id_of = |level: &str, name: &str, parent: Option<u32>| -> StoreResult<u32> {
        let known = db
            .prepare_cached(
                "SELECT id FROM place WHERE country_code = ?1 AND level = ?2 AND name = ?3
                 AND ifnull(parent_id, 0) = ifnull(?4, 0)",
            )?
            .query_row(params![names.country_code, level, name, parent], |row| row.get(0))
            .optional()?;
        if let Some(id) = known {
            return Ok(id);
        }
        db.execute(
            "INSERT INTO place (country_code, level, name, parent_id) VALUES (?1, ?2, ?3, ?4)",
            params![names.country_code, level, name, parent],
        )?;
        Ok(db.last_insert_rowid() as u32)
    };
    let country = id_of("country", &names.country, None)?;
    let region = names.region.as_deref();
    let region = region
        .map(|name| id_of("region", name, Some(country)))
        .transpose()?;
    let city = names.city.as_deref();
    let city = city
        .map(|name| id_of("city", name, region.or(Some(country))))
        .transpose()?;
    db.prepare_cached("UPDATE photo SET country_id = ?2, region_id = ?3, city_id = ?4 WHERE id = ?1")?
        .execute(params![photo.0, country, region, city])?;
    Ok(())
}

// Problems ------------------------------------------------------------------

/// What the app was doing when a file failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProblemStage {
    Read,
    Decode,
    Analyze,
    Faces,
}

impl Words for ProblemStage {
    const WORDS: &'static [(Self, &'static str)] = &[
        (Self::Read, "read"),
        (Self::Decode, "decode"),
        (Self::Analyze, "analyze"),
        (Self::Faces, "faces"),
    ];
}

/// Notes that a file could not be used. When it is tried again depends on the code, see
/// [`ErrorCode::while_reading`], or on the user (EX-8).
pub fn put_problem(
    db: &Transaction<'_>,
    path: &str,
    stamp: Stamp,
    photo: Option<PhotoId>,
    stage: ProblemStage,
    code: ErrorCode,
) -> StoreResult<()> {
    db.prepare_cached(
        "INSERT OR REPLACE INTO file_problem (path_key, stage, path, photo_id, code, size, modified_ns, at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?
    .execute(params![
        path_key(path),
        Db(stage),
        path,
        photo.map(|photo| photo.0),
        code.name(),
        stamp.size as i64,
        stamp.modified_ns,
        now_ms(),
    ])?;
    Ok(())
}

pub fn clear_problem(db: &Transaction<'_>, path: &str, stage: ProblemStage) -> StoreResult<()> {
    db.prepare_cached("DELETE FROM file_problem WHERE path_key = ?1 AND stage = ?2")?
        .execute(params![path_key(path), Db(stage)])?;
    Ok(())
}

/// A file could not be read. If it had a photo, a broken file no longer shows it; one that
/// is only locked or slow does.
pub fn put_unreadable(
    db: &Transaction<'_>,
    path: &str,
    stamp: Stamp,
    code: ErrorCode,
    now: DateTime,
) -> StoreResult<()> {
    put_problem(db, path, stamp, None, ProblemStage::Read, code)?;
    if code.while_reading() == ReadProblem::Broken {
        let photo = db
            .query_row(
                "UPDATE photo_file SET status = 'unreadable' WHERE path_key = ?1 RETURNING photo_id",
                [path_key(path)],
                |row| Ok(PhotoId(row.get(0)?)),
            )
            .optional()?;
        if let Some(photo) = photo {
            refresh_photo(db, photo, now)?;
        }
    }
    Ok(())
}

/// A file whose reading failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadProblemRow {
    /// As it was then.
    pub stamp: Stamp,
    /// It makes no sense to read it again before it changes.
    pub is_broken: bool,
}

/// By path key.
pub fn read_problems(db: &Transaction<'_>) -> StoreResult<HashMap<String, ReadProblemRow>> {
    let mut statement =
        db.prepare("SELECT path_key, size, modified_ns, code FROM file_problem WHERE stage = 'read'")?;
    let rows = statement.query_map([], |row| {
        let stamp = Stamp {
            size: row.get::<_, i64>(1)? as u64,
            modified_ns: row.get(2)?,
        };
        let code = ErrorCode::from_name(&row.get::<_, String>(3)?);
        let problem = ReadProblemRow {
            stamp,
            is_broken: code.is_some_and(|code| code.while_reading() == ReadProblem::Broken),
        };
        Ok((row.get(0)?, problem))
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemRow {
    pub path: String,
    pub code: ErrorCode,
    pub file: Option<FileId>,
}

/// One line for each file inside the folders on the list, by path.
pub fn problems(db: &Transaction<'_>) -> StoreResult<Vec<ProblemRow>> {
    let folders: Vec<String> = folders(db)?
        .iter()
        .map(|folder| inside(&path_key(&folder.path)))
        .collect();
    let mut statement = db.prepare(
        "SELECT p.path_key, p.path, p.code, f.id FROM file_problem p
         LEFT JOIN photo_file f ON f.path_key = p.path_key
         GROUP BY p.path_key ORDER BY p.path_key",
    )?;
    let mut rows = statement.query([])?;
    let mut problems = Vec::new();
    while let Some(row) = rows.next()? {
        let key: String = row.get(0)?;
        if folders.iter().any(|folder| key.starts_with(folder)) {
            problems.push(ProblemRow {
                path: row.get(1)?,
                code: ErrorCode::from_name(&row.get::<_, String>(2)?).unwrap_or(ErrorCode::Internal),
                file: row.get::<_, Option<u32>>(3)?.map(FileId),
            });
        }
    }
    Ok(problems)
}

/// Forgets problems so that the next run tries again: reading by a scan, the rest by the
/// jobs that lack a result. Empty: all.
pub fn forget_problems(db: &Transaction<'_>, paths: &[String]) -> StoreResult<()> {
    let keys: Vec<String> = paths.iter().map(|path| path_key(path)).collect();
    let keys = serde_json::to_string(&keys)?;
    let chosen = "(?1 = '[]' OR path_key IN (SELECT value FROM json_each(?1)))";
    let photos: Vec<PhotoId> = db
        .prepare(&format!(
            "SELECT DISTINCT photo_id FROM file_problem WHERE photo_id IS NOT NULL AND {chosen}"
        ))?
        .query_map([&keys], |row| Ok(PhotoId(row.get(0)?)))?
        .collect::<Result<_, _>>()?;
    for photo in photos {
        analysis::forget_failures(db, photo)?;
    }
    db.execute(&format!("DELETE FROM file_problem WHERE {chosen}"), [&keys])?;
    Ok(())
}

pub fn file_path(db: &Transaction<'_>, file: FileId) -> StoreResult<String> {
    let path = db
        .query_row("SELECT path FROM photo_file WHERE id = ?1", [file.0], |row| {
            row.get(0)
        })
        .optional()?;
    path.ok_or_else(|| not_found("file"))
}

#[cfg(test)]
mod tests {
    use potoa_core::photo::PhotoFormat;

    use super::*;

    /// Another text for the same photo would lose everything that is known about it.
    #[test]
    fn fingerprints_never_change() {
        let text = |format, hash| {
            fingerprint_text(&Fingerprint {
                format,
                width: 4000,
                height: 3000,
                hash,
            })
        };
        let image = || ContentHash::ImageData("ab".to_owned());
        assert_eq!(text(PhotoFormat::Jpeg, image()), "jpeg:4000:3000:image:ab");
        assert_eq!(text(PhotoFormat::Heic, image()), "heic:4000:3000:image:ab");
        assert_eq!(text(PhotoFormat::Png, image()), "png:4000:3000:image:ab");
        assert_eq!(text(PhotoFormat::Webp, image()), "webp:4000:3000:image:ab");
        let whole = ContentHash::WholeFile("cd".to_owned());
        assert_eq!(text(PhotoFormat::Raw, whole), "raw:4000:3000:file:cd");
    }
}
