//! One photo in detail, and changing many at once (PRD SRCH-7, IMP-10, PPL-7).

use potoa_core::{
    AppError, AppResult,
    date::{PartialDate, PhotoDate},
    ids::{ClusterId, FaceId, FileId, PersonId, PhotoId, TagId, ValueId},
    photo::PhotoFormat,
    tag::TagState,
};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{Change, Engine, library::SourceCount, people::FaceArea};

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
    /// Tags changed in the app since the last save.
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
    pub fn get_photo(&self, _photo: PhotoId) -> AppResult<PhotoDetail> {
        Err(AppError::not_implemented("photos.get_photo"))
    }

    /// `None` goes back to what the AI says.
    pub fn set_tag_value(
        &self,
        _photos: Vec<PhotoId>,
        _tag: TagId,
        _value: Option<ValueId>,
    ) -> AppResult<Change> {
        Err(AppError::not_implemented("photos.set_tag_value"))
    }

    /// `None` goes back to what the faces say.
    pub fn set_person(
        &self,
        _photos: Vec<PhotoId>,
        _person: PersonId,
        _present: Option<bool>,
    ) -> AppResult<Change> {
        Err(AppError::not_implemented("photos.set_person"))
    }

    /// Puts `to` where `from` is, as one step to undo. Photos without `from` stay as they
    /// are.
    pub fn replace_person(&self, _photos: Vec<PhotoId>, _from: PersonId, _to: PersonId) -> AppResult<Change> {
        Err(AppError::not_implemented("photos.replace_person"))
    }

    pub fn describe_dates(&self, _photos: Vec<PhotoId>) -> AppResult<DateSelection> {
        Err(AppError::not_implemented("photos.describe_dates"))
    }

    /// Year, month or day. Stays in the app. `include_captured` also changes photos that
    /// have a capture date.
    pub fn set_dates(
        &self,
        _photos: Vec<PhotoId>,
        _date: PartialDate,
        _include_captured: bool,
    ) -> AppResult<Change> {
        Err(AppError::not_implemented("photos.set_dates"))
    }

    pub fn clear_dates(&self, _photos: Vec<PhotoId>) -> AppResult<Change> {
        Err(AppError::not_implemented("photos.clear_dates"))
    }

    /// The step that `undo` would take back.
    pub fn get_last_change(&self) -> AppResult<Option<Change>> {
        Err(AppError::not_implemented("photos.get_last_change"))
    }

    /// Takes back the last step of any kind, as a whole. One level.
    pub fn undo(&self) -> AppResult<Change> {
        Err(AppError::not_implemented("photos.undo"))
    }
}
