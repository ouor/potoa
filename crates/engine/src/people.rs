//! Faces, groups and names (PRD 4.4, S7, S8).

use potoa_core::{
    AppError, AppResult,
    date::{PartialDate, PhotoDate},
    ids::{ClusterId, FaceId, PersonId, PhotoId},
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::{Change, Engine, library::PairAnswer};

/// Fractions of the upright photo.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FaceArea {
    #[specta(type = Number)]
    pub left: f32,
    #[specta(type = Number)]
    pub top: f32,
    #[specta(type = Number)]
    pub width: f32,
    #[specta(type = Number)]
    pub height: f32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PeopleOverview {
    pub stage: FaceStage,
    /// Most photos first.
    pub people: Vec<PersonCard>,
    pub unnamed: Vec<ClusterCard>,
    /// In fewer than three photos.
    pub hidden: Vec<ClusterCard>,
    pub questions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum FaceStage {
    Off,
    NotStarted,
    Running,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PersonCard {
    pub id: PersonId,
    pub name: String,
    pub photos: u32,
    /// `None` when the person is only in photos without a found face.
    pub cover: Option<FaceId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct ClusterCard {
    pub id: ClusterId,
    pub photos: u32,
    pub cover: FaceId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", content = "id", rename_all = "camelCase")]
pub enum Group {
    Person(PersonId),
    Cluster(ClusterId),
}

/// Newest first, unknown dates last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GroupDetail {
    pub name: Option<String>,
    pub faces: Vec<GroupFace>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GroupFace {
    pub face: FaceId,
    pub photo: PhotoId,
    pub date: Option<PhotoDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PairQuestion {
    pub sides: [PairSide; 2],
    /// Only when both sides have capture or human dates.
    pub years_apart: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PairSide {
    pub cluster: ClusterId,
    pub name: Option<String>,
    pub photos: u32,
    /// Up to four.
    pub faces: Vec<FaceId>,
    /// From the strongest source only.
    pub dates: Option<DateSpan>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct DateSpan {
    pub from: PhotoDate,
    pub to: PartialDate,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum NameOutcome {
    Named {
        person: PersonId,
    },
    /// Someone has that name. Merge with `merge_groups` after asking.
    Taken {
        by: PersonId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum FaceTarget {
    NewGroup,
    Person { id: PersonId },
    NewPerson { name: String },
}

impl Engine {
    pub fn get_people(&self) -> AppResult<PeopleOverview> {
        Err(AppError::not_implemented("people.get_people"))
    }

    pub fn get_group(&self, _group: Group) -> AppResult<GroupDetail> {
        Err(AppError::not_implemented("people.get_group"))
    }

    /// Also renames a person.
    pub fn name_group(&self, _group: Group, _name: String) -> AppResult<NameOutcome> {
        Err(AppError::not_implemented("people.name_group"))
    }

    pub fn remove_name(&self, _person: PersonId) -> AppResult<()> {
        Err(AppError::not_implemented("people.remove_name"))
    }

    /// A person without faces yet, for photos that show them from behind.
    pub fn create_person(&self, _name: String) -> AppResult<PersonId> {
        Err(AppError::not_implemented("people.create_person"))
    }

    /// `keep` is the person whose name stays, when more than one has a name.
    pub fn merge_groups(&self, _groups: Vec<Group>, _keep: Option<PersonId>) -> AppResult<Change> {
        Err(AppError::not_implemented("people.merge_groups"))
    }

    /// The faces never go back by themselves.
    pub fn move_faces(&self, _faces: Vec<FaceId>, _target: FaceTarget) -> AppResult<Change> {
        Err(AppError::not_implemented("people.move_faces"))
    }

    pub fn next_pair_question(&self) -> AppResult<Option<PairQuestion>> {
        Err(AppError::not_implemented("people.next_pair_question"))
    }

    pub fn answer_pair_question(&self, _clusters: [ClusterId; 2], _answer: PairAnswer) -> AppResult<Change> {
        Err(AppError::not_implemented("people.answer_pair_question"))
    }

    /// Deletes embeddings, face pictures and groups. `names_too` also deletes people and
    /// what the user decided about them.
    pub fn delete_faces(&self, _names_too: bool) -> AppResult<()> {
        Err(AppError::not_implemented("people.delete_faces"))
    }
}
