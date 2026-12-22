//! Tags, their questions, and the state of every tag on every photo.
//!
//! Whoever changes an answer, a question, a pass score or a photo kind calls
//! [`rebuild`] or [`rebuild_tag`] in the same transaction. No other code writes
//! `photo_tag`.

use std::collections::{BTreeMap, HashSet};

use potoa_core::{
    AppError, ErrorCode,
    builtin::{self, BuiltinTag, BuiltinValue, PHOTO_KIND},
    criteria::{TagDefinition, ValueDefinition, problem, role_of},
    ids::{PhotoId, RevisionId, TagId, ValueId},
    review::worth_reviewing,
    tag::{
        AiOutcome, PassScore, Probabilities, Resolved, StateInput, Strictness, TagKind, TagScope, TagState,
        ValueRole, resolve,
    },
};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    StoreResult,
    convert::Db,
    now_ms, people,
    undo::{self, Before, Change, ChangeKind},
};

#[derive(Debug, Clone, Copy)]
pub enum Photos<'a> {
    All,
    Only(&'a [PhotoId]),
}

impl Photos<'_> {
    pub(crate) fn ids(self, db: &Transaction<'_>) -> StoreResult<Vec<PhotoId>> {
        match self {
            Self::Only(photos) => Ok(photos.to_vec()),
            Self::All => {
                let mut statement = db.prepare("SELECT id FROM photo")?;
                let ids = statement.query_map([], |row| Ok(PhotoId(row.get(0)?)))?;
                Ok(ids.collect::<Result<_, _>>()?)
            }
        }
    }
}

// States --------------------------------------------------------------------

/// Derives the states of all tags on these photos again, for example after new answers.
pub fn rebuild(db: &Transaction<'_>, photos: Photos<'_>) -> StoreResult<()> {
    let photos = photos.ids(db)?;
    let rules = Rule::load_all(db)?;
    // The photo kind decides whether the others apply, so it goes first.
    let (kind, others): (Vec<&Rule>, Vec<&Rule>) = rules.iter().partition(|rule| rule.is_photo_kind);
    for rule in kind.into_iter().chain(others) {
        rule.write_states(db, &photos)?;
    }
    people::rebuild(db, Photos::Only(&photos))
}

/// Earlier versions left tags for ordinary photos as not analyzed on screenshots.
pub(crate) fn rebuild_forgotten(db: &Transaction<'_>) -> StoreResult<()> {
    let photos: Vec<_> = db
        .prepare(
            "SELECT photo_id FROM not_ordinary n
             WHERE EXISTS (SELECT 1 FROM tag t WHERE t.scope = 'ordinary_photos'
                 AND NOT EXISTS (SELECT 1 FROM photo_tag p
                     WHERE p.photo_id = n.photo_id AND p.tag_id = t.id))",
        )?
        .query_map([], |row| Ok(PhotoId(row.get(0)?)))?
        .collect::<Result<_, _>>()?;
    if photos.is_empty() {
        return Ok(());
    }
    rebuild(db, Photos::Only(&photos))
}

/// Derives the states of one tag again. The photo kind takes the other tags along where
/// it changed from or to an ordinary photo.
pub fn rebuild_tag(db: &Transaction<'_>, tag: TagId, photos: Photos<'_>) -> StoreResult<()> {
    let photos = photos.ids(db)?;
    let rule = Rule::load(db, tag)?;
    if !rule.is_photo_kind {
        return rule.write_states(db, &photos);
    }
    let before = not_ordinary(db)?;
    rule.write_states(db, &photos)?;
    let after = not_ordinary(db)?;
    let changed: Vec<PhotoId> = before.symmetric_difference(&after).copied().collect();
    rebuild(db, Photos::Only(&changed))
}

fn not_ordinary(db: &Transaction<'_>) -> StoreResult<HashSet<PhotoId>> {
    let mut statement = db.prepare("SELECT photo_id FROM not_ordinary")?;
    let ids = statement.query_map([], |row| Ok(PhotoId(row.get(0)?)))?;
    Ok(ids.collect::<Result<_, _>>()?)
}

/// What decides the states of one tag.
struct Rule {
    tag: TagId,
    is_photo_kind: bool,
    kind: TagKind,
    scope: TagScope,
    strictness: Strictness,
    revision: RevisionId,
    values: BTreeMap<String, ValueId>,
}

impl Rule {
    fn load_all(db: &Transaction<'_>) -> StoreResult<Vec<Self>> {
        let mut statement = db.prepare("SELECT id FROM tag ORDER BY position")?;
        let tags = statement
            .query_map([], |row| Ok(TagId(row.get(0)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        tags.into_iter().map(|tag| Self::load(db, tag)).collect()
    }

    fn load(db: &Transaction<'_>, tag: TagId) -> StoreResult<Self> {
        let values = db
            .prepare("SELECT key, id FROM tag_value WHERE tag_id = ?1")?
            .query_map([tag.0], |row| Ok((row.get(0)?, ValueId(row.get(1)?))))?
            .collect::<Result<_, _>>()?;
        let rule = db
            .query_row(
                "SELECT builtin_key, kind, scope, strictness, current_revision_id FROM tag WHERE id = ?1",
                [tag.0],
                |row| {
                    Ok(Self {
                        tag,
                        is_photo_kind: row.get::<_, Option<String>>(0)?.as_deref() == Some(PHOTO_KIND),
                        kind: row.get::<_, Db<_>>(1)?.0,
                        scope: row.get::<_, Db<_>>(2)?.0,
                        strictness: row.get::<_, Db<_>>(3)?.0,
                        revision: RevisionId(row.get(4)?),
                        values,
                    })
                },
            )
            .optional()?;
        rule.ok_or_else(|| not_found("tag"))
    }

    fn write_states(&self, db: &Transaction<'_>, photos: &[PhotoId]) -> StoreResult<()> {
        let mut clear = db.prepare_cached("DELETE FROM photo_tag WHERE photo_id = ?1 AND tag_id = ?2")?;
        let mut write = db.prepare_cached(
            "INSERT INTO photo_tag (photo_id, tag_id, state, value_id, runner_up_id, outdated)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT DO UPDATE SET state = excluded.state, value_id = excluded.value_id,
                 runner_up_id = excluded.runner_up_id, outdated = excluded.outdated",
        )?;
        for photo in photos {
            let (resolved, outdated) = self.decide(db, *photo)?;
            if resolved.state == TagState::NotAnalyzed {
                clear.execute([photo.0, self.tag.0])?;
            } else {
                write.execute(params![
                    photo.0,
                    self.tag.0,
                    Db(resolved.state),
                    resolved.value.map(|value| value.0),
                    resolved.runner_up.map(|value| value.0),
                    outdated,
                ])?;
            }
        }
        Ok(())
    }

    /// The state, and whether it comes from an older question or model.
    fn decide(&self, db: &Transaction<'_>, photo: PhotoId) -> StoreResult<(Resolved, bool)> {
        let human = db
            .prepare_cached("SELECT value_id FROM human_answer WHERE photo_id = ?1 AND tag_id = ?2")?
            .query_row([photo.0, self.tag.0], |row| Ok(ValueId(row.get(0)?)))
            .optional()?;
        let applies = self.scope == TagScope::Everything
            || !db
                .prepare_cached("SELECT 1 FROM not_ordinary WHERE photo_id = ?1")?
                .exists([photo.0])?;
        let answer = self.answer(db, photo)?;
        let ai = match &answer {
            None => AiOutcome::Missing,
            Some((None, _)) => AiOutcome::Failed,
            Some((Some(probabilities), _)) => AiOutcome::Answered(probabilities),
        };
        let resolved = resolve(&StateInput {
            human,
            applies,
            ai,
            pass: PassScore::of(self.kind, self.strictness),
        });
        let from_ai = matches!(resolved.state, TagState::Auto | TagState::Unsure);
        Ok((resolved, from_ai && answer.is_some_and(|(_, outdated)| outdated)))
    }

    /// The answer to the current question, or the latest one to an older question.
    /// `None` inside: the model failed on this photo.
    fn answer(
        &self,
        db: &Transaction<'_>,
        photo: PhotoId,
    ) -> StoreResult<Option<(Option<Probabilities>, bool)>> {
        let row = db
            .prepare_cached(
                "SELECT a.probabilities, a.revision_id <> ?3 OR EXISTS (
                     SELECT 1 FROM analysis_setup mine JOIN analysis_setup newer
                         ON newer.purpose = mine.purpose AND newer.question_set = mine.question_set
                            AND newer.id > mine.id
                     WHERE mine.id = a.setup_id)
                 FROM tag_revision r JOIN ai_answer a ON a.revision_id = r.id AND a.photo_id = ?1
                 WHERE r.tag_id = ?2 AND (r.id = ?3 OR a.probabilities IS NOT NULL)
                 ORDER BY r.id = ?3 DESC, a.answered_at DESC, a.setup_id DESC LIMIT 1",
            )?
            .query_row([photo.0, self.tag.0, self.revision.0], |row| {
                Ok((row.get::<_, Option<String>>(0)?, row.get::<_, bool>(1)?))
            })
            .optional()?;
        let Some((json, outdated)) = row else {
            return Ok(None);
        };
        let probabilities = json
            .map(|json| -> StoreResult<_> {
                let by_key: BTreeMap<String, f64> = serde_json::from_str(&json)?;
                // Values that a newer definition dropped have no id any more.
                let known = by_key
                    .iter()
                    .filter_map(|(key, p)| Some((*self.values.get(key)?, *p)));
                Ok(Probabilities(known.collect()))
            })
            .transpose()?;
        Ok(Some((probabilities, outdated)))
    }
}

/// Photos of one tag by state. Only photos that can be seen count.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TagCounts {
    pub auto: u32,
    pub unsure: u32,
    pub confirmed: u32,
    pub not_applicable: u32,
    pub failed: u32,
    pub not_analyzed: u32,
    /// Part of `unsure`, as in the review: without those on hold and those whose best guess
    /// is "none" or "unknown" (REV-8, REV-10).
    pub to_review: u32,
    /// Answered with an earlier question.
    pub outdated: u32,
}

impl TagCounts {
    fn add(&mut self, state: TagState, role: Option<ValueRole>, outdated: bool, held: bool, photos: u32) {
        let count = match state {
            TagState::Auto => &mut self.auto,
            TagState::Unsure => &mut self.unsure,
            TagState::Human => &mut self.confirmed,
            TagState::NotApplicable => &mut self.not_applicable,
            TagState::Failed => &mut self.failed,
            TagState::NotAnalyzed => &mut self.not_analyzed,
        };
        *count += photos;
        if state == TagState::Unsure && !held && role.is_some_and(worth_reviewing) {
            self.to_review += photos;
        }
        if outdated {
            self.outdated += photos;
        }
    }
}

pub fn counts(db: &Transaction<'_>, tag: TagId) -> StoreResult<TagCounts> {
    let mut counts = TagCounts::default();
    let mut statement = db.prepare_cached(
        "SELECT t.state, v.role, t.outdated, h.tag_id IS NOT NULL, count(*)
         FROM photo_tag t JOIN photo p ON p.id = t.photo_id AND p.visible = 1
         LEFT JOIN tag_value v ON v.id = t.value_id
         LEFT JOIN review_hold h ON h.photo_id = t.photo_id AND h.tag_id = t.tag_id
         WHERE t.tag_id = ?1 GROUP BY 1, 2, 3, 4",
    )?;
    let mut rows = statement.query([tag.0])?;
    let mut analyzed = 0;
    while let Some(row) = rows.next()? {
        let role = row.get::<_, Option<Db<ValueRole>>>(1)?.map(|role| role.0);
        let photos: u32 = row.get(4)?;
        let state = row.get::<_, Db<TagState>>(0)?.0;
        counts.add(state, role, row.get(2)?, row.get(3)?, photos);
        analyzed += photos;
    }
    let visible: u32 = db.query_row("SELECT count(*) FROM photo WHERE visible = 1", [], |row| {
        row.get(0)
    })?;
    counts.not_analyzed = visible.saturating_sub(analyzed);
    Ok(counts)
}

/// What [`counts`] would be with another strictness.
pub fn preview_strictness(
    db: &Transaction<'_>,
    tag: TagId,
    strictness: Strictness,
) -> StoreResult<TagCounts> {
    let rule = Rule {
        strictness,
        ..Rule::load(db, tag)?
    };
    let roles: BTreeMap<ValueId, ValueRole> = values(db, tag)?.into_iter().map(|v| (v.id, v.role)).collect();
    let mut counts = TagCounts::default();
    let mut statement = db.prepare(
        "SELECT id, EXISTS (SELECT 1 FROM review_hold h WHERE h.photo_id = photo.id AND h.tag_id = ?1)
         FROM photo WHERE visible = 1",
    )?;
    let mut rows = statement.query([tag.0])?;
    while let Some(row) = rows.next()? {
        let (resolved, outdated) = rule.decide(db, PhotoId(row.get(0)?))?;
        let role = resolved.value.and_then(|value| roles.get(&value).copied());
        counts.add(resolved.state, role, outdated, row.get(1)?, 1);
    }
    Ok(counts)
}

// Decisions of people -------------------------------------------------------

/// Sets or, with `None`, releases the human answer on many photos as one undoable step.
pub fn answer(
    db: &Transaction<'_>,
    photos: &[PhotoId],
    tag: TagId,
    value: Option<ValueId>,
) -> StoreResult<Change> {
    let mut before = Vec::new();
    for photo in photos {
        before.extend(answer_one(db, *photo, tag, value)?);
    }
    rebuild_tag(db, tag, Photos::Only(photos))?;
    undo::record(db, ChangeKind::Tags, before.len(), &before)
}

/// The item to undo, or `None` when the photo has this answer already. Does not rebuild.
pub(crate) fn answer_one(
    db: &Transaction<'_>,
    photo: PhotoId,
    tag: TagId,
    value: Option<ValueId>,
) -> StoreResult<Option<Before>> {
    let old = db
        .prepare_cached("SELECT value_id, decided_at FROM human_answer WHERE photo_id = ?1 AND tag_id = ?2")?
        .query_row([photo.0, tag.0], |row| Ok((ValueId(row.get(0)?), row.get(1)?)))
        .optional()?;
    if old.map(|(value, _)| value) == value {
        return Ok(None);
    }
    let held = db
        .prepare_cached("SELECT 1 FROM review_hold WHERE photo_id = ?1 AND tag_id = ?2")?
        .exists([photo.0, tag.0])?;
    let known = db
        .prepare_cached("SELECT 1 FROM photo WHERE id = ?1")?
        .exists([photo.0])?;
    if !known {
        return Err(not_found("photo"));
    }
    put_answer(db, photo, tag, value.map(|value| (value, now_ms())), false)?;
    Ok(Some(Before::Tag {
        photo,
        tag,
        answer: old,
        held,
    }))
}

/// "보류": stays unsure and is not asked again. Does not rebuild.
pub(crate) fn hold(db: &Transaction<'_>, photo: PhotoId, tag: TagId) -> StoreResult<Before> {
    put_answer(db, photo, tag, None, true)?;
    Ok(Before::Tag {
        photo,
        tag,
        answer: None,
        held: false,
    })
}

/// Writes the answer and the hold as given. Does not rebuild.
pub(crate) fn put_answer(
    db: &Transaction<'_>,
    photo: PhotoId,
    tag: TagId,
    answer: Option<(ValueId, i64)>,
    held: bool,
) -> StoreResult<()> {
    match answer {
        // An undo may name a value or tag that was deleted since.
        Some((value, at)) => db
            .prepare_cached(
                "INSERT INTO human_answer (photo_id, tag_id, value_id, decided_at)
                 SELECT ?1, tag_id, id, ?4 FROM tag_value WHERE id = ?3 AND tag_id = ?2
                 ON CONFLICT DO UPDATE SET value_id = excluded.value_id, decided_at = excluded.decided_at",
            )?
            .execute(params![photo.0, tag.0, value.0, at])?,
        None => db
            .prepare_cached("DELETE FROM human_answer WHERE photo_id = ?1 AND tag_id = ?2")?
            .execute([photo.0, tag.0])?,
    };
    let hold = if held {
        "INSERT OR IGNORE INTO review_hold (photo_id, tag_id) SELECT ?1, id FROM tag WHERE id = ?2"
    } else {
        "DELETE FROM review_hold WHERE photo_id = ?1 AND tag_id = ?2"
    };
    db.prepare_cached(hold)?.execute([photo.0, tag.0])?;
    Ok(())
}

/// Fails unless `value` is a value of `tag`.
pub fn check_value(db: &Transaction<'_>, tag: TagId, value: ValueId) -> StoreResult<()> {
    let known = db
        .prepare("SELECT 1 FROM tag_value WHERE id = ?1 AND tag_id = ?2")?
        .exists([value.0, tag.0])?;
    if known { Ok(()) } else { Err(not_found("value")) }
}

// Settings ------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagRow {
    pub id: TagId,
    pub builtin_key: Option<String>,
    pub name: String,
    pub kind: TagKind,
    pub scope: TagScope,
    pub draft: bool,
    pub enabled: bool,
    pub strictness: Strictness,
    pub revision: RevisionId,
    pub question: String,
    /// The current question is the built-in one, asked together with the other eight.
    pub builtin_question: bool,
    pub whole_library: bool,
    pub values: Vec<ValueRow>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueRow {
    pub id: ValueId,
    pub key: String,
    pub label: String,
    pub role: ValueRole,
    pub keyword: Option<String>,
    /// Empty: the question alone is asked.
    pub criterion: String,
}

impl TagRow {
    pub fn definition(&self) -> TagDefinition {
        let values = self.values.iter().map(|value| ValueDefinition {
            label: value.label.clone(),
            criterion: value.criterion.clone(),
        });
        TagDefinition {
            name: self.name.clone(),
            kind: self.kind,
            scope: self.scope,
            question: self.question.clone(),
            values: values.collect(),
        }
    }
}

/// In the order to show: built-in tags, then the user's from old to new.
pub fn list(db: &Transaction<'_>) -> StoreResult<Vec<TagRow>> {
    let mut statement = db.prepare("SELECT id FROM tag ORDER BY position")?;
    let ids = statement
        .query_map([], |row| Ok(TagId(row.get(0)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    ids.into_iter().map(|id| get(db, id)).collect()
}

pub fn get(db: &Transaction<'_>, tag: TagId) -> StoreResult<TagRow> {
    let values = values(db, tag)?;
    let row = db
        .prepare_cached(
            "SELECT t.builtin_key, t.name, t.kind, t.scope, t.status = 'draft', t.enabled, t.strictness,
                 r.id, r.question, r.builtin, r.whole_library
             FROM tag t JOIN tag_revision r ON r.id = t.current_revision_id WHERE t.id = ?1",
        )?
        .query_row([tag.0], |row| {
            Ok(TagRow {
                id: tag,
                builtin_key: row.get(0)?,
                name: row.get(1)?,
                kind: row.get::<_, Db<_>>(2)?.0,
                scope: row.get::<_, Db<_>>(3)?.0,
                draft: row.get(4)?,
                enabled: row.get(5)?,
                strictness: row.get::<_, Db<_>>(6)?.0,
                revision: RevisionId(row.get(7)?),
                question: row.get(8)?,
                builtin_question: row.get(9)?,
                whole_library: row.get(10)?,
                values,
            })
        })
        .optional()?;
    row.ok_or_else(|| not_found("tag"))
}

fn values(db: &Transaction<'_>, tag: TagId) -> StoreResult<Vec<ValueRow>> {
    let mut statement = db.prepare_cached(
        "SELECT v.id, v.key, v.label, v.role, v.keyword, ifnull(c.value, '')
         FROM tag_value v JOIN tag t ON t.id = v.tag_id
         JOIN tag_revision r ON r.id = t.current_revision_id
         LEFT JOIN json_each(r.criteria) c ON c.key = v.key
         WHERE v.tag_id = ?1 ORDER BY v.position",
    )?;
    let rows = statement.query_map([tag.0], |row| {
        Ok(ValueRow {
            id: ValueId(row.get(0)?),
            key: row.get(1)?,
            label: row.get(2)?,
            role: row.get::<_, Db<_>>(3)?.0,
            keyword: row.get(4)?,
            criterion: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// One undoable step, like everything here that returns a [`Change`].
pub fn set_enabled(db: &Transaction<'_>, tag: TagId, enabled: bool) -> StoreResult<Change> {
    let before = get(db, tag)?.enabled;
    if before == enabled {
        return undo::record(db, ChangeKind::TagEnabled, 0, &[]);
    }
    put_enabled(db, tag, enabled)?;
    let before = Before::TagEnabled { tag, enabled: before };
    undo::record(db, ChangeKind::TagEnabled, 1, &[before])
}

pub(crate) fn put_enabled(db: &Transaction<'_>, tag: TagId, enabled: bool) -> StoreResult<()> {
    db.execute(
        "UPDATE tag SET enabled = ?2 WHERE id = ?1",
        params![tag.0, enabled],
    )?;
    Ok(())
}

pub fn set_strictness(db: &Transaction<'_>, tag: TagId, strictness: Strictness) -> StoreResult<Change> {
    let before = get(db, tag)?.strictness;
    if before == strictness {
        return undo::record(db, ChangeKind::Strictness, 0, &[]);
    }
    put_strictness(db, tag, strictness)?;
    let before = Before::Strictness {
        tag,
        strictness: before,
    };
    undo::record(db, ChangeKind::Strictness, 1, &[before])
}

pub(crate) fn put_strictness(db: &Transaction<'_>, tag: TagId, strictness: Strictness) -> StoreResult<()> {
    db.execute(
        "UPDATE tag SET strictness = ?2 WHERE id = ?1",
        params![tag.0, Db(strictness)],
    )?;
    rebuild_tag(db, tag, Photos::All)
}

/// Words that a new tag may not use: names, values and keywords of all others, and names
/// of people. They all become keywords in files.
pub fn taken_words(db: &Transaction<'_>, except: Option<TagId>) -> StoreResult<Vec<String>> {
    let mut words = tag_words(db, except)?;
    let mut people = db.prepare("SELECT name FROM person")?;
    for name in people.query_map([], |row| row.get(0))? {
        words.push(name?);
    }
    Ok(words)
}

pub(crate) fn tag_words(db: &Transaction<'_>, except: Option<TagId>) -> StoreResult<Vec<String>> {
    let mut statement = db.prepare(
        "SELECT name FROM tag WHERE id IS NOT ?1
         UNION SELECT label FROM tag_value WHERE tag_id IS NOT ?1 AND role = 'normal'
         UNION SELECT keyword FROM tag_value WHERE tag_id IS NOT ?1 AND keyword IS NOT NULL",
    )?;
    let words = statement.query_map([except.map(|tag| tag.0)], |row| row.get(0))?;
    Ok(words.collect::<Result<_, _>>()?)
}

/// Adds a tag as a draft. `definition` went through [`potoa_core::criteria::validate`].
pub fn create(db: &Transaction<'_>, definition: &TagDefinition) -> StoreResult<TagId> {
    db.execute(
        "INSERT INTO tag (name, kind, scope, status, enabled, strictness, position)
         SELECT ?1, ?2, ?3, 'draft', 1, 'normal', ifnull(max(position), 0) + 1 FROM tag",
        params![definition.name, Db(definition.kind), Db(definition.scope)],
    )?;
    let tag = TagId(db.last_insert_rowid() as u32);
    write_values(db, tag, definition)?;
    select_question(db, tag, definition)?;
    // It does not apply to screenshots from the start, though nothing was asked yet.
    rebuild_tag(db, tag, Photos::All)?;
    Ok(tag)
}

/// Changes a tag of the user to a validated definition of the same kind. Old answers
/// stay and are marked as outdated.
pub fn update(db: &Transaction<'_>, tag: TagId, definition: &TagDefinition) -> StoreResult<Change> {
    let before = get(db, tag)?;
    write_definition(db, tag, definition)?;
    select_question(db, tag, definition)?;
    question_changed(db, &before)
}

/// Asks a built-in tag in other words. Its name and values are fixed.
pub fn reword(db: &Transaction<'_>, tag: TagId, definition: &TagDefinition) -> StoreResult<Change> {
    let before = get(db, tag)?;
    select_question(db, tag, definition)?;
    question_changed(db, &before)
}

/// Back to the built-in question, whose answers are all still there.
pub fn reset(db: &Transaction<'_>, tag: TagId) -> StoreResult<Change> {
    let before = get(db, tag)?;
    let reset = db.execute(
        "UPDATE tag SET current_revision_id = r.id
         FROM tag_revision r WHERE r.tag_id = tag.id AND r.builtin = 1 AND tag.id = ?1",
        [tag.0],
    )?;
    if reset == 0 {
        return Err(not_found("built-in question"));
    }
    question_changed(db, &before)
}

fn question_changed(db: &Transaction<'_>, before: &TagRow) -> StoreResult<Change> {
    rebuild_tag(db, before.id, Photos::All)?;
    if get(db, before.id)? == *before {
        return undo::record(db, ChangeKind::Question, 0, &[]);
    }
    let before = Before::Question {
        tag: before.id,
        revision: before.revision,
        definition: before.definition(),
    };
    undo::record(db, ChangeKind::Question, 1, &[before])
}

/// Back to a question the tag had, for undo.
pub(crate) fn put_question(
    db: &Transaction<'_>,
    tag: TagId,
    revision: RevisionId,
    definition: &TagDefinition,
) -> StoreResult<()> {
    if get(db, tag)?.builtin_key.is_none() {
        write_definition(db, tag, definition)?;
    }
    db.execute(
        "UPDATE tag SET current_revision_id = ?2 WHERE id = ?1",
        [tag.0, revision.0],
    )?;
    rebuild_tag(db, tag, Photos::All)
}

/// All but the question.
fn write_definition(db: &Transaction<'_>, tag: TagId, definition: &TagDefinition) -> StoreResult<()> {
    db.execute(
        "UPDATE tag SET name = ?2, scope = ?3 WHERE id = ?1",
        params![tag.0, definition.name, Db(definition.scope)],
    )?;
    write_values(db, tag, definition)
}

/// Also deletes answers of people and the AI. Words in files are found by the next save.
pub fn delete(db: &Transaction<'_>, tag: TagId) -> StoreResult<()> {
    db.execute("DELETE FROM tag WHERE id = ?1", [tag.0])?;
    Ok(())
}

/// Values keep their id while their label stays the same.
fn write_values(db: &Transaction<'_>, tag: TagId, definition: &TagDefinition) -> StoreResult<()> {
    let wanted: Vec<NewValue<'_>> = match definition.kind {
        TagKind::YesNo => vec![
            NewValue::new("true", "예", ValueRole::Yes, Some(&definition.name)),
            NewValue::new("false", "아니오", ValueRole::No, None),
        ],
        TagKind::Choice => definition
            .values
            .iter()
            .map(|ValueDefinition { label, .. }| {
                let role = role_of(label);
                NewValue::new(label, label, role, (role == ValueRole::Normal).then_some(label))
            })
            .collect(),
    };
    let keys = serde_json::to_string(&wanted.iter().map(|value| value.key).collect::<Vec<_>>())?;
    let dropped = "tag_id = ?1 AND key NOT IN (SELECT value FROM json_each(?2))";
    let in_use = format!(
        "SELECT 1 FROM human_answer WHERE tag_id = ?1 AND value_id IN (SELECT id FROM tag_value WHERE {dropped})"
    );
    if db.prepare(&in_use)?.exists(params![tag.0, keys])? {
        // Only the user may take back what the user decided.
        return Err(AppError::invalid("values", problem::IN_USE).into());
    }
    // Derived states may point to a dropped value. The caller rebuilds them.
    db.execute("DELETE FROM photo_tag WHERE tag_id = ?1", [tag.0])?;
    db.execute(
        &format!("DELETE FROM tag_value WHERE {dropped}"),
        params![tag.0, keys],
    )?;
    let mut write = db.prepare(
        "INSERT INTO tag_value (tag_id, key, label, role, keyword, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT (tag_id, key) DO UPDATE SET keyword = excluded.keyword, position = excluded.position",
    )?;
    for (position, value) in wanted.iter().enumerate() {
        write.execute(params![
            tag.0,
            value.key,
            value.label,
            Db(value.role),
            value.keyword,
            position as i64
        ])?;
    }
    Ok(())
}

struct NewValue<'a> {
    key: &'a str,
    label: &'a str,
    role: ValueRole,
    keyword: Option<&'a str>,
}

impl<'a> NewValue<'a> {
    fn new(key: &'a str, label: &'a str, role: ValueRole, keyword: Option<&'a str>) -> Self {
        Self {
            key,
            label,
            role,
            keyword,
        }
    }
}

/// Makes the definition's question the current one. A wording used before gets its old
/// row back, and with it the answers.
fn select_question(db: &Transaction<'_>, tag: TagId, definition: &TagDefinition) -> StoreResult<()> {
    let keys: Vec<String> = db
        .prepare("SELECT key FROM tag_value WHERE tag_id = ?1 ORDER BY position")?
        .query_map([tag.0], |row| row.get(0))?
        .collect::<Result<_, _>>()?;
    let criteria: BTreeMap<&str, &str> = keys
        .iter()
        .zip(&definition.values)
        .map(|(key, value)| (key.as_str(), value.criterion.as_str()))
        .filter(|(_, criterion)| !criterion.is_empty())
        .collect();
    let criteria = serde_json::to_string(&criteria)?;
    let used_before = db
        .query_row(
            "SELECT id FROM tag_revision WHERE tag_id = ?1 AND question = ?2 AND criteria = ?3",
            params![tag.0, definition.question, criteria],
            |row| row.get::<_, u32>(0),
        )
        .optional()?;
    let revision = match used_before {
        Some(revision) => revision,
        None => insert_revision(db, tag, &definition.question, &criteria, false)?,
    };
    db.execute(
        "UPDATE tag SET current_revision_id = ?2 WHERE id = ?1",
        [tag.0, revision],
    )?;
    Ok(())
}

fn insert_revision(
    db: &Transaction<'_>,
    tag: TagId,
    question: &str,
    criteria: &str,
    builtin: bool,
) -> StoreResult<u32> {
    db.execute(
        "INSERT INTO tag_revision (tag_id, question, criteria, builtin, whole_library, created_at)
         VALUES (?1, ?2, ?3, ?4, ?4, ?5)",
        params![tag.0, question, criteria, builtin, now_ms()],
    )?;
    Ok(db.last_insert_rowid() as u32)
}

/// Adds the built-in tags that the library does not have yet.
pub(crate) fn add_builtin(db: &Transaction<'_>) -> StoreResult<()> {
    for (position, tag) in builtin::TAGS.iter().enumerate() {
        let exists = db
            .prepare("SELECT 1 FROM tag WHERE builtin_key = ?1")?
            .exists([tag.key])?;
        // Negative, so that they stay before the user's tags. A new one moves the others.
        let position = position as i64 - builtin::TAGS.len() as i64;
        if exists {
            db.execute(
                "UPDATE tag SET position = ?2 WHERE builtin_key = ?1 AND position <> ?2",
                params![tag.key, position],
            )?;
        } else {
            let added = add_one_builtin(db, position, tag)?;
            rebuild_tag(db, added, Photos::All)?;
        }
    }
    Ok(())
}

/// The user's tag keeps its name. A failure here would keep the app from starting.
fn free_name(db: &Transaction<'_>, name: &str) -> StoreResult<String> {
    let mut taken = db.prepare("SELECT 1 FROM tag WHERE name = ?1")?;
    let mut name = name.to_owned();
    while taken.exists([&name])? {
        name.push_str(" (기본)");
    }
    Ok(name)
}

fn add_one_builtin(db: &Transaction<'_>, position: i64, tag: &BuiltinTag) -> StoreResult<TagId> {
    db.execute(
        "INSERT INTO tag (builtin_key, name, kind, scope, status, enabled, strictness, position)
         VALUES (?1, ?2, ?3, ?4, 'active', ?5, 'normal', ?6)",
        params![
            tag.key,
            free_name(db, tag.name)?,
            Db(tag.kind),
            Db(tag.scope),
            tag.enabled,
            position
        ],
    )?;
    let id = TagId(db.last_insert_rowid() as u32);
    for (position, value) in tag.values.iter().enumerate() {
        let BuiltinValue {
            key,
            label,
            role,
            keyword,
            ..
        } = value;
        db.execute(
            "INSERT INTO tag_value (tag_id, key, label, role, keyword, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id.0, key, label, Db(*role), keyword, position as i64],
        )?;
    }
    let criteria: BTreeMap<&str, &str> = tag
        .values
        .iter()
        .filter_map(|value| Some((value.key, value.criterion?)))
        .collect();
    let revision = insert_revision(db, id, tag.question, &serde_json::to_string(&criteria)?, true)?;
    db.execute(
        "UPDATE tag SET current_revision_id = ?2 WHERE id = ?1",
        [id.0, revision],
    )?;
    Ok(id)
}

pub(crate) fn not_found(what: &str) -> crate::StoreError {
    AppError::new(ErrorCode::NotFound, what).into()
}
