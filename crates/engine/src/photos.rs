//! One photo in detail, and changing many at once (PRD SRCH-7, IMP-10, PPL-7).

use potoa_core::{
    AppError, AppResult, ErrorCode,
    date::{DatePrecision, PartialDate, PhotoDate, is_plausible},
    ids::{ChangeId, ClusterId, FaceId, FileId, PersonId, PhotoId, TagId, ValueId},
    photo::PhotoFormat,
    save::{SaveInput, plan},
    search::PersonState,
    tag::TagState,
};
use potoa_store::{
    StoreResult, Transaction, people,
    photos::{self, FileRow},
    save::{Written, last_saves, wanted_words},
    tags, undo,
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    Change, Engine,
    library::{SourceCount, split_undated},
    now,
    people::{FaceArea, FaceQuestion},
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoDetail {
    pub id: PhotoId,
    pub format: PhotoFormat,
    pub width: u32,
    pub height: u32,
    pub date: Option<PhotoDate>,
    /// Shown when the human date is cleared.
    pub automatic_date: Option<PhotoDate>,
    /// Country, region, city. Empty: unknown.
    pub place: Vec<String>,
    pub accounts: Vec<String>,
    pub tags: Vec<PhotoTag>,
    pub faces: Vec<PhotoFace>,
    pub people: Vec<PhotoPerson>,
    /// "아마 첫째". `set_person` confirms or rejects them.
    pub unsure_people: Vec<PhotoPerson>,
    /// Put into the photo by hand, and none of the faces is theirs yet. First in the list to
    /// pick a name for a face from.
    pub people_without_face: Vec<PersonId>,
    /// "이 얼굴이 민준인가요?" instead of "누구인가요?" for this face.
    pub face_question: Option<FaceQuestion>,
    pub files: Vec<PhotoFile>,
}

/// Tags that are switched off are left out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoTag {
    pub tag: TagId,
    pub state: TagState,
    /// The best guess when unsure.
    pub value: Option<ValueId>,
    pub probability: Option<f64>,
    /// Answered with an earlier question.
    pub outdated: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoFace {
    pub id: FaceId,
    pub cluster: Option<ClusterId>,
    pub person: Option<PersonId>,
    pub area: FaceArea,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoPerson {
    pub id: PersonId,
    pub name: String,
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PhotoFile {
    pub id: FileId,
    pub path: String,
    pub available: bool,
    pub saved: FileSaveState,
    /// Keywords that were in the file and are not from this app.
    pub original_keywords: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum FileSaveState {
    NotSaved,
    Saved,
    /// Saving again, with the same choices as last time, would change the file.
    ChangedSince,
}

/// Asked before dates are set, to word the dialog (DESIGN 4.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DateSelection {
    pub sources: Vec<SourceCount>,
    pub undated: u32,
    /// First and last capture date among them, for "이 사진의 촬영일은 ...".
    pub captured: Option<DateRange>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DateRange {
    pub first: PartialDate,
    pub last: PartialDate,
}

impl Engine {
    pub fn get_photo(&self, photo: PhotoId) -> AppResult<PhotoDetail> {
        self.read(|db| {
            let row = photos::get(db, photo)?;
            let tags = photos::tag_states(db, photo)?.into_iter().map(|row| PhotoTag {
                tag: row.tag,
                state: row.state,
                value: row.value,
                probability: row.probability,
                outdated: row.outdated,
            });
            let faces = photos::faces(db, photo)?.into_iter().map(|row| PhotoFace {
                id: row.id,
                cluster: row.cluster,
                person: row.person,
                area: FaceArea {
                    left: row.area.left,
                    top: row.area.top,
                    width: row.area.width,
                    height: row.area.height,
                },
            });
            let (unsure, people): (Vec<_>, Vec<_>) = photos::people(db, photo)?
                .into_iter()
                .partition(|(_, _, state)| *state == PersonState::Unsure);
            let describe_person = |(id, name, state)| PhotoPerson {
                id,
                name,
                confirmed: state == PersonState::HumanYes,
            };
            Ok(PhotoDetail {
                id: photo,
                format: row.format,
                width: row.width,
                height: row.height,
                date: row.date,
                automatic_date: row.automatic_date,
                place: row.place,
                accounts: photos::accounts(db, photo)?,
                tags: tags.collect(),
                faces: faces.collect(),
                people: people.into_iter().map(describe_person).collect(),
                unsure_people: unsure.into_iter().map(describe_person).collect(),
                people_without_face: people::without_face(db, photo)?,
                face_question: people::face_question(db, photo)?,
                files: describe_files(db, photo, row.format)?,
            })
        })
    }

    /// `None` goes back to what the AI says.
    pub fn set_tag_value(
        &self,
        photos: Vec<PhotoId>,
        tag: TagId,
        value: Option<ValueId>,
    ) -> AppResult<Change> {
        self.change(|db| {
            if let Some(value) = value {
                tags::check_value(db, tag, value)?;
            }
            tags::answer(db, &photos, tag, value)
        })
    }

    /// `None` goes back to what the faces say.
    pub fn set_person(
        &self,
        photos: Vec<PhotoId>,
        person: PersonId,
        present: Option<bool>,
    ) -> AppResult<Change> {
        self.change(|db| photos::set_person(db, &photos, person, present))
    }

    /// Puts `to` where `from` is, as one step to undo. Photos without `from` stay as they
    /// are.
    pub fn replace_person(&self, photos: Vec<PhotoId>, from: PersonId, to: PersonId) -> AppResult<Change> {
        if from == to {
            return Err(AppError::invalid("to", "same"));
        }
        self.change(|db| photos::replace_person(db, &photos, from, to))
    }

    pub fn describe_dates(&self, photos: Vec<PhotoId>) -> AppResult<DateSelection> {
        self.read(|db| {
            let (sources, undated) = split_undated(photos::count_dates(db, &photos)?);
            let captured = photos::captured_range(db, &photos)?;
            Ok(DateSelection {
                sources,
                undated,
                captured: captured.map(|(first, last)| DateRange { first, last }),
            })
        })
    }

    /// Year, month or day. Stays in the app. `include_captured` also changes photos that
    /// have a capture date.
    pub fn set_dates(
        &self,
        photos: Vec<PhotoId>,
        date: PartialDate,
        include_captured: bool,
    ) -> AppResult<Change> {
        if date.precision() == DatePrecision::Time || !is_plausible(date, now()) {
            return Err(AppError::invalid("date", "implausible"));
        }
        self.change(|db| photos::set_dates(db, &photos, Some(date), include_captured))
    }

    pub fn clear_dates(&self, photos: Vec<PhotoId>) -> AppResult<Change> {
        self.change(|db| photos::set_dates(db, &photos, None, true))
    }

    /// The step that `undo` would take back.
    pub fn get_last_change(&self) -> AppResult<Option<Change>> {
        self.read(undo::last)
    }

    /// Takes back the last step of any kind, as a whole. One level. `Stale` when `change`
    /// is given and is not the last step any more.
    pub fn undo(&self, change: Option<ChangeId>) -> AppResult<Change> {
        self.change(|db| {
            if change.is_some() && undo::last(db)?.and_then(|last| last.id) != change {
                return Err(AppError::new(ErrorCode::Stale, "not the last change").into());
            }
            match undo::undo(db)? {
                Some((undone, _)) => Ok(undone),
                None => Err(AppError::new(ErrorCode::NotFound, "nothing to undo").into()),
            }
        })
    }
}

fn describe_files(db: &Transaction<'_>, photo: PhotoId, format: PhotoFormat) -> StoreResult<Vec<PhotoFile>> {
    let mut saves = last_saves(db, photo)?;
    let describe = |row: FileRow| {
        let written = row.written;
        let mut saved = FileSaveState::NotSaved;
        if written != Written::default() {
            saved = FileSaveState::Saved;
            if let Some((options, after)) = saves.remove(&row.id) {
                // The row of a RAW describes the RAW, not the sidecar with the words.
                let is_raw = format == PhotoFormat::Raw;
                let current = if is_raw { &after.fields } else { &row.fields };
                let wanted = wanted_words(db, &[photo], options)?.remove(&photo);
                let next = plan(&SaveInput {
                    format,
                    current,
                    written_by_app: &written.words,
                    hashtags_by_app: &written.hashtags,
                    wanted: &wanted.unwrap_or_default(),
                    google_description: options.google_description,
                });
                if next.is_some() {
                    saved = FileSaveState::ChangedSince;
                }
            }
        }
        Ok(PhotoFile {
            id: row.id,
            path: row.path,
            available: row.present && row.connected,
            saved,
            original_keywords: row
                .fields
                .keywords()
                .difference(&written.words)
                .cloned()
                .collect(),
        })
    };
    photos::files(db, photo)?.into_iter().map(describe).collect()
}
