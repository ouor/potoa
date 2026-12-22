//! Faces, groups and names (PRD 4.4, S7, S8).

use std::collections::HashSet;

use potoa_core::{
    AppResult,
    date::{DateSource, PartialDate, PhotoDate},
    ids::{ClusterId, FaceId, PersonId, PhotoId},
};
use potoa_store::{
    StoreResult, Transaction, backup, faces,
    people::{self, Naming, ShownFace},
    undo::PairVerdict,
};
use serde::{Deserialize, Serialize};
use specta::Type;
use specta_typescript::Number;

use crate::{Change, Engine, jobs::JobKind, library::PairAnswer, system};

pub use potoa_store::people::{FaceQuestion, FaceTarget, Group, SeenGroup};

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

/// Newest first, unknown dates last.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct GroupDetail {
    pub name: Option<String>,
    /// As on the card: also photos of a person without a found face.
    pub photos: u32,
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
    /// `change.count` is 0 when the person had this name already.
    Named { person: PersonId, change: Change },
    /// Someone has that name. Merge with `merge_groups` after asking.
    Taken { by: PersonId },
}

/// Unnamed groups in fewer photos are not shown at first (PRD PPL-6).
pub(crate) const PHOTOS_TO_SHOW: u32 = 3;
const FACES_IN_QUESTION: usize = 4;

impl Engine {
    pub fn get_people(&self) -> AppResult<PeopleOverview> {
        let faces_enabled = self.get_settings()?.faces_enabled;
        let is_open = self.jobs.jobs().iter().any(|job| job.kind == JobKind::Faces);
        self.read(|db| {
            let stage = if faces_enabled == Some(false) {
                FaceStage::Off
            } else if is_open {
                FaceStage::Running
            } else if faces::has_scans(db)? {
                FaceStage::Done
            } else {
                FaceStage::NotStarted
            };
            let people = people::list(db)?.into_iter().map(|row| PersonCard {
                id: row.id,
                name: row.name,
                photos: row.photos,
                cover: row.cover,
            });
            let unnamed = people::unnamed(db)?.into_iter().map(|row| ClusterCard {
                id: row.id,
                photos: row.photos,
                cover: row.cover,
            });
            let (unnamed, hidden) = unnamed.partition(|card| card.photos >= PHOTOS_TO_SHOW);
            Ok(PeopleOverview {
                stage,
                people: people.collect(),
                unnamed,
                hidden,
                questions: people::open_questions(db)?.len() as u32,
            })
        })
    }

    pub fn get_group(&self, group: Group) -> AppResult<GroupDetail> {
        let (name, photos, faces) = self.read(|db| {
            let group = people::resolve(db, group)?;
            let (name, faces) = people::faces(db, group)?;
            let photos = match group {
                Group::Person(person) => people::photos_of(db, person)?,
                Group::Cluster(_) => count_photos(&faces),
            };
            Ok((name, photos, faces))
        })?;
        let faces = faces.into_iter().map(|row| GroupFace {
            face: row.face,
            photo: row.photo,
            date: row.date,
        });
        Ok(GroupDetail {
            name,
            photos,
            faces: faces.collect(),
        })
    }

    /// Also renames a person. Like all that change a group, `Stale` when it is not what the
    /// user saw any more.
    pub fn name_group(&self, group: SeenGroup, name: String) -> AppResult<NameOutcome> {
        self.change(|db| {
            Ok(match people::name_group(db, &group, &name)? {
                Naming::Named(person, change) => NameOutcome::Named { person, change },
                Naming::Taken(by) => NameOutcome::Taken { by },
            })
        })
    }

    pub fn remove_name(&self, person: PersonId) -> AppResult<()> {
        self.change_for_good(|db| people::remove_name(db, person))
    }

    /// A person without faces yet, for photos that show them from behind. Putting them into
    /// photos next is the same step for `undo`.
    pub fn create_person(&self, name: String) -> AppResult<PersonId> {
        self.change(|db| people::create(db, &name))
    }

    /// `keep` is the person whose name stays, when more than one has a name.
    pub fn merge_groups(&self, groups: Vec<SeenGroup>, keep: Option<PersonId>) -> AppResult<Change> {
        self.change(|db| people::merge(db, &groups, keep))
    }

    /// The faces never go back by themselves. `from` is the group they were chosen in. `None`
    /// for a face in a photo, where only the face itself was seen.
    pub fn move_faces(
        &self,
        faces: Vec<FaceId>,
        from: Option<Group>,
        target: FaceTarget,
    ) -> AppResult<Change> {
        self.change(|db| people::move_faces(db, &faces, from, &target))
    }

    pub fn next_pair_question(&self) -> AppResult<Option<PairQuestion>> {
        self.read(|db| {
            let Some([a, b]) = people::open_questions(db)?.into_iter().next() else {
                return Ok(None);
            };
            let sides = [side(db, a)?, side(db, b)?];
            Ok(Some(PairQuestion {
                years_apart: years_apart(sides[0].dates, sides[1].dates),
                sides,
            }))
        })
    }

    /// `sides`: the clusters of the question with the faces that were shown.
    pub fn answer_pair_question(&self, sides: [SeenGroup; 2], answer: PairAnswer) -> AppResult<Change> {
        self.change(|db| match answer {
            PairAnswer::Same => people::answer_same(db, &sides),
            PairAnswer::Different => people::answer_not_same(db, &sides, PairVerdict::Different),
            PairAnswer::Unknown => people::answer_not_same(db, &sides, PairVerdict::Unknown),
        })
    }

    /// The question of `PhotoDetail`. `Stale` when it is not open any more.
    pub fn answer_face_question(&self, question: FaceQuestion, is_same: bool) -> AppResult<Change> {
        self.change(|db| people::answer_face_question(db, &question, is_same))
    }

    /// Deletes embeddings and groups, also with every older copy of the database; pictures
    /// of faces are never stored. `names_too` also deletes people and what the user decided
    /// about them. Returns the copies that could not be deleted, mostly because another
    /// program has them open: the faces are gone only when there are none. Can be called
    /// again. After that nothing looks for faces before the user says so once more.
    pub fn delete_faces(&self, names_too: bool) -> AppResult<Vec<String>> {
        // Before the search is stopped: an import that ends now must not start it again.
        self.context.store.write(system::ask_about_faces_again)?;
        self.stop_faces()?;
        self.change_for_good(|db| {
            if names_too {
                people::delete_names(db)?;
            }
            faces::delete_all(db)
        })?;
        let left = backup::make_only(&self.context.store)?;
        Ok(left.iter().map(|path| path.display().to_string()).collect())
    }

    /// Whether `delete_faces` would also delete a damaged database that was kept.
    pub fn has_damaged_database(&self) -> AppResult<bool> {
        backup::has_damaged(&self.context.store)
    }

    pub(crate) fn stop_faces(&self) -> AppResult<()> {
        for job in self.jobs.jobs() {
            if job.kind == JobKind::Faces {
                // An error only says that it has just ended by itself.
                let _ = self.jobs.cancel(job.id);
            }
        }
        Ok(())
    }
}

fn side(db: &Transaction<'_>, cluster: ClusterId) -> StoreResult<PairSide> {
    let mut faces = people::faces_of_cluster(db, cluster)?;
    let dates = span(faces.iter().filter_map(|face| face.date));
    let (name, photos) = match people::owner(db, cluster)? {
        Some((person, name)) => (Some(name), people::photos_of(db, person)?),
        None => (None, count_photos(&faces)),
    };
    faces.sort_by(|a, b| b.quality.total_cmp(&a.quality));
    let mut seen = HashSet::new();
    faces.retain(|face| seen.insert(face.photo));
    faces.truncate(FACES_IN_QUESTION);
    Ok(PairSide {
        cluster,
        name,
        photos,
        faces: faces.into_iter().map(|face| face.face).collect(),
        dates,
    })
}

fn count_photos(faces: &[ShownFace]) -> u32 {
    faces.iter().map(|face| face.photo).collect::<HashSet<_>>().len() as u32
}

/// From the first to the last date of the strongest source.
fn span(dates: impl Iterator<Item = PhotoDate>) -> Option<DateSpan> {
    let mut dates: Vec<_> = dates.collect();
    let source = dates.iter().map(|date| date.source).min()?;
    dates.retain(|date| date.source == source);
    Some(DateSpan {
        from: dates.iter().min_by_key(|date| date.value.start()).copied()?,
        to: dates.iter().max_by_key(|date| date.value.end())?.value,
    })
}

/// Years between the end of one and the start of the other. File names and posts say
/// nothing about somebody's age.
fn years_apart(a: Option<DateSpan>, b: Option<DateSpan>) -> Option<u32> {
    let (a, b) = (a?, b?);
    let tells_age = |span: &DateSpan| matches!(span.from.source, DateSource::Human | DateSource::Capture);
    if !tells_age(&a) || !tells_age(&b) {
        return None;
    }
    let gap = |early: &DateSpan, late: &DateSpan| {
        i32::from(late.from.value.start().year()) - i32::from(early.to.start().year())
    };
    Some(gap(&a, &b).max(gap(&b, &a)).max(0) as u32)
}
