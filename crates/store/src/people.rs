//! People: names, which groups of faces belong to them, and which photos they are in
//! (PRD 4.4, S7, S8).

use std::collections::{BTreeMap, BTreeSet};

use potoa_core::{
    AppError, ErrorCode,
    criteria::{checked_name, problem},
    date::PhotoDate,
    ids::{ClusterId, FaceId, PersonId, PhotoId},
};
use rusqlite::{OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{
    StoreError, StoreResult,
    convert::{Db, read_photo_date},
    faces::{add_cluster, put_in_cluster, rebuild_people, update_questions},
    photos::decide_person,
    tags::{self, Photos, not_found},
    undo::{self, Before, Change, ChangeKind, PairVerdict},
};

/// Derives `photo_person` again from named face groups, open questions and decisions of
/// people. Call it in the transaction that changed one of them, or the photo kind: faces
/// in screenshots and documents do not count (PRD PPL-9).
pub fn rebuild(db: &Transaction<'_>, photos: Photos<'_>) -> StoreResult<()> {
    let mut clear = db.prepare_cached("DELETE FROM photo_person WHERE photo_id = ?1")?;
    let mut from_faces = db.prepare_cached(
        "INSERT INTO photo_person (photo_id, person_id, state)
         SELECT DISTINCT f.photo_id, c.person_id, 'auto'
         FROM face f JOIN face_cluster c ON c.id = f.cluster_id
         WHERE f.photo_id = ?1 AND c.person_id IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM not_ordinary s WHERE s.photo_id = f.photo_id)",
    )?;
    let mut from_questions = db.prepare_cached(
        "INSERT INTO photo_person (photo_id, person_id, state)
         SELECT DISTINCT f.photo_id, c.person_id, 'unsure'
         FROM face f JOIN face_question q ON q.cluster_b = f.cluster_id
         JOIN face_cluster c ON c.id = q.cluster_a
         WHERE f.photo_id = ?1 AND c.person_id IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM not_ordinary s WHERE s.photo_id = f.photo_id)
         ON CONFLICT DO NOTHING",
    )?;
    let mut from_human = db.prepare_cached(
        "INSERT INTO photo_person (photo_id, person_id, state)
         SELECT photo_id, person_id, iif(present, 'human_yes', 'human_no')
         FROM human_person WHERE photo_id = ?1
         ON CONFLICT DO UPDATE SET state = excluded.state",
    )?;
    for photo in photos.ids(db)? {
        clear.execute([photo.0])?;
        from_faces.execute([photo.0])?;
        from_questions.execute([photo.0])?;
        from_human.execute([photo.0])?;
    }
    Ok(())
}

/// `None` goes back to what the faces say. Does not rebuild.
pub(crate) fn put_decision(
    db: &Transaction<'_>,
    photo: PhotoId,
    person: PersonId,
    present: Option<bool>,
) -> StoreResult<()> {
    match present {
        // The person may have been deleted since.
        Some(present) => db
            .prepare_cached(
                "INSERT INTO human_person (photo_id, person_id, present)
                 SELECT ?1, id, ?3 FROM person WHERE id = ?2
                 ON CONFLICT DO UPDATE SET present = excluded.present",
            )?
            .execute(params![photo.0, person.0, present])?,
        None => db
            .prepare_cached("DELETE FROM human_person WHERE photo_id = ?1 AND person_id = ?2")?
            .execute([photo.0, person.0])?,
    };
    Ok(())
}

// Names ---------------------------------------------------------------------

/// What the user sees as one: a person with all clusters, or a cluster without a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, Type)]
#[serde(tag = "type", content = "id", rename_all = "camelCase")]
pub enum Group {
    Person(PersonId),
    Cluster(ClusterId),
}

/// A cluster that belongs to a person stands for the person.
pub fn resolve(db: &Transaction<'_>, group: Group) -> StoreResult<Group> {
    match group {
        Group::Person(person) => {
            name_of(db, person)?;
            Ok(group)
        }
        Group::Cluster(cluster) => {
            let person: Option<Option<u32>> = db
                .prepare_cached("SELECT person_id FROM face_cluster WHERE id = ?1")?
                .query_row([cluster.0], |row| row.get(0))
                .optional()?;
            let person = person.ok_or_else(|| not_found("cluster"))?;
            Ok(person.map_or(group, |person| Group::Person(PersonId(person))))
        }
    }
}

/// A group as somebody saw it. While a window is open, new faces are grouped, and the
/// number alone no longer says who it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SeenGroup {
    pub group: Group,
    /// Those on the screen, at least the cover. Only a person can have none.
    pub faces: Vec<FaceId>,
}

/// Every command about a group comes through here or [`check_faces`]. `Stale`: it is gone,
/// got a name meanwhile, or does not have all these faces any more. More faces are fine.
fn seen(db: &Transaction<'_>, seen: &SeenGroup) -> StoreResult<Group> {
    if seen.faces.is_empty() && matches!(seen.group, Group::Cluster(_)) {
        return Err(AppError::invalid("faces", "none seen").into());
    }
    check_faces(db, &seen.faces, |face| face.group() == Some(seen.group))?;
    match resolve(db, seen.group) {
        Ok(group) if group == seen.group => Ok(group),
        Ok(_) | Err(StoreError::Refused(_)) => Err(changed()),
        Err(error) => Err(error),
    }
}

fn check_faces(
    db: &Transaction<'_>,
    faces: &[FaceId],
    is_there: impl Fn(&FaceRow) -> bool,
) -> StoreResult<()> {
    for face in faces {
        match face_row(db, *face) {
            Ok(row) if is_there(&row) => {}
            Ok(_) | Err(StoreError::Refused(_)) => return Err(changed()),
            Err(error) => return Err(error),
        }
    }
    Ok(())
}

fn changed() -> StoreError {
    AppError::new(ErrorCode::Stale, "not the group that was seen").into()
}

pub fn name_of(db: &Transaction<'_>, person: PersonId) -> StoreResult<String> {
    db.prepare_cached("SELECT name FROM person WHERE id = ?1")?
        .query_row([person.0], |row| row.get(0))
        .optional()?
        .ok_or_else(|| not_found("person"))
}

/// The trimmed name, and who has it already.
fn check_name(db: &Transaction<'_>, name: &str) -> StoreResult<(String, Option<PersonId>)> {
    let name = checked_name("name", name)?;
    let same = |other: &str| other.to_lowercase() == name.to_lowercase();
    if tags::tag_words(db, None)?.iter().any(|word| same(word)) {
        return Err(AppError::invalid("name", problem::TAKEN).into());
    }
    let mut statement = db.prepare_cached("SELECT id, name FROM person")?;
    let people = statement
        .query_map([], |row| Ok((PersonId(row.get(0)?), row.get::<_, String>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let owner = people.iter().find(|(_, other)| same(other)).map(|(id, _)| *id);
    Ok((name, owner))
}

/// A person without faces. `name` must be free.
pub fn create(db: &Transaction<'_>, name: &str) -> StoreResult<PersonId> {
    let person = add(db, name)?;
    let before = Before::PersonName { person, name: None };
    undo::record(db, ChangeKind::NewPerson, 1, &[before])?;
    Ok(person)
}

fn add(db: &Transaction<'_>, name: &str) -> StoreResult<PersonId> {
    let (name, owner) = check_name(db, name)?;
    if owner.is_some() {
        return Err(AppError::invalid("name", problem::TAKEN).into());
    }
    db.execute("INSERT INTO person (name) VALUES (?1)", [name])?;
    Ok(PersonId(db.last_insert_rowid() as u32))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Naming {
    Named(PersonId, Change),
    /// Somebody else has this name, and nothing changed.
    Taken(PersonId),
}

/// Names a cluster or renames a person.
pub fn name_group(db: &Transaction<'_>, group: &SeenGroup, name: &str) -> StoreResult<Naming> {
    let group = seen(db, group)?;
    let (name, owner) = check_name(db, name)?;
    if let Some(owner) = owner
        && group != Group::Person(owner)
    {
        return Ok(Naming::Taken(owner));
    }
    let (person, before) = match group {
        Group::Person(person) => {
            let old = name_of(db, person)?;
            if old == name {
                return Ok(Naming::Named(person, undo::record(db, ChangeKind::Name, 0, &[])?));
            }
            put_name(db, person, Some(&name))?;
            let name = Some(old);
            (person, vec![Before::PersonName { person, name }])
        }
        Group::Cluster(cluster) => {
            let person = add(db, &name)?;
            put_person(db, cluster, Some(person))?;
            update_questions(db)?;
            rebuild_people(db, &[cluster])?;
            let new = Before::PersonName { person, name: None };
            let unnamed = Before::Cluster {
                cluster,
                person: None,
            };
            (person, vec![new, unnamed])
        }
    };
    let change = undo::record(db, ChangeKind::Name, 1, &before)?;
    Ok(Naming::Named(person, change))
}

/// Forgets the person and what the user decided about them in photos. The faces stay
/// together.
pub fn remove_name(db: &Transaction<'_>, person: PersonId) -> StoreResult<()> {
    name_of(db, person)?;
    // The step to undo may name this person.
    undo::forget_groups(db)?;
    let clusters = clusters_of(db, person)?;
    if let [first, others @ ..] = &clusters[..]
        && !others.is_empty()
    {
        put_in_cluster(db, &faces_in(db, &clusters)?, *first, true)?;
    }
    db.execute("DELETE FROM person WHERE id = ?1", [person.0])?;
    update_questions(db)?;
    rebuild_people(db, &clusters)
}

/// Forgets all people.
pub fn delete_names(db: &Transaction<'_>) -> StoreResult<()> {
    undo::forget_groups(db)?;
    db.execute("DELETE FROM person", [])?;
    Ok(())
}

pub(crate) fn put_person(
    db: &Transaction<'_>,
    cluster: ClusterId,
    person: Option<PersonId>,
) -> StoreResult<()> {
    db.prepare_cached("UPDATE face_cluster SET person_id = ?2 WHERE id = ?1")?
        .execute(params![cluster.0, person.map(|person| person.0)])?;
    Ok(())
}

/// Gives the person this name, also when a change deleted them, or deletes them.
pub(crate) fn put_name(db: &Transaction<'_>, person: PersonId, name: Option<&str>) -> StoreResult<()> {
    let Some(name) = name else {
        db.execute("DELETE FROM person WHERE id = ?1", [person.0])?;
        return Ok(());
    };
    let is_used = db
        .prepare("SELECT 1 FROM person WHERE id <> ?1 AND name = ?2")?
        .exists(params![person.0, name])?;
    if is_used {
        return Err(AppError::new(ErrorCode::Stale, "the name was given to somebody else").into());
    }
    db.execute(
        "INSERT INTO person (id, name) VALUES (?1, ?2)
         ON CONFLICT (id) DO UPDATE SET name = excluded.name",
        params![person.0, name],
    )?;
    Ok(())
}

fn clusters_of(db: &Transaction<'_>, person: PersonId) -> StoreResult<Vec<ClusterId>> {
    let mut statement = db.prepare_cached("SELECT id FROM face_cluster WHERE person_id = ?1 ORDER BY id")?;
    let rows = statement.query_map([person.0], |row| row.get(0).map(ClusterId))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

fn faces_in(db: &Transaction<'_>, clusters: &[ClusterId]) -> StoreResult<Vec<FaceId>> {
    let mut statement = db.prepare_cached("SELECT id FROM face WHERE cluster_id = ?1")?;
    let mut faces = Vec::new();
    for cluster in clusters {
        for face in statement.query_map([cluster.0], |row| row.get(0).map(FaceId))? {
            faces.push(face?);
        }
    }
    Ok(faces)
}

// Merging -------------------------------------------------------------------

/// Makes one person or one cluster of several groups. `keep` says whose name stays when
/// more than one has a name.
pub fn merge(db: &Transaction<'_>, groups: &[SeenGroup], keep: Option<PersonId>) -> StoreResult<Change> {
    let groups = groups
        .iter()
        .map(|group| seen(db, group))
        .collect::<StoreResult<Vec<_>>>()?;
    merge_as(db, &groups, keep, ChangeKind::Merge, groups.len())
}

fn merge_as(
    db: &Transaction<'_>,
    groups: &[Group],
    keep: Option<PersonId>,
    kind: ChangeKind,
    count: usize,
) -> StoreResult<Change> {
    let groups = groups
        .iter()
        .map(|group| resolve(db, *group))
        .collect::<StoreResult<BTreeSet<_>>>()?;
    if groups.len() < 2 {
        return Err(AppError::invalid("groups", "at least two").into());
    }
    let mut people = Vec::new();
    let mut clusters = Vec::new();
    for group in &groups {
        match group {
            Group::Person(person) => people.push(*person),
            Group::Cluster(cluster) => clusters.push(*cluster),
        }
    }
    let kept = match (keep, &people[..]) {
        (None, []) => None,
        (None, [only]) => Some(*only),
        (Some(keep), people) if people.contains(&keep) => Some(keep),
        _ => return Err(AppError::invalid("keep", "which name").into()),
    };
    let before = match kept {
        Some(person) => {
            people.retain(|other| *other != person);
            join_person(db, person, &people, clusters)?
        }
        None => join_clusters(db, &clusters)?,
    };
    update_questions(db)?;
    let change = undo::record(db, kind, count, &before)?;
    undo::rebuild_people(db, &before)?;
    Ok(change)
}

/// The clusters stay as they are and belong to `person` from now on: photos of a child
/// from different years are easier to compare that way.
fn join_person(
    db: &Transaction<'_>,
    person: PersonId,
    others: &[PersonId],
    mut clusters: Vec<ClusterId>,
) -> StoreResult<Vec<Before>> {
    let mut before = Vec::new();
    for other in others {
        clusters.extend(clusters_of(db, *other)?);
    }
    // "Not in this photo" was said before these faces were known to be the person.
    let mut denied = db.prepare_cached(
        "SELECT DISTINCT h.photo_id FROM human_person h JOIN face f ON f.photo_id = h.photo_id
         WHERE h.person_id = ?1 AND h.present = 0 AND f.cluster_id = ?2",
    )?;
    for cluster in &clusters {
        let photos = denied
            .query_map([person.0, cluster.0], |row| row.get(0).map(PhotoId))?
            .collect::<Result<Vec<_>, _>>()?;
        for photo in photos {
            before.extend(decide_person(db, photo, person, None)?);
        }
    }
    for other in others {
        before.extend(take_over_decisions(db, *other, person)?);
        before.extend(take_over_denials(db, *other, person)?);
    }
    for cluster in clusters {
        before.push(Before::Cluster {
            cluster,
            person: match resolve(db, Group::Cluster(cluster))? {
                Group::Person(old) => Some(old),
                Group::Cluster(_) => None,
            },
        });
        put_person(db, cluster, Some(person))?;
    }
    for other in others {
        before.push(Before::PersonName {
            person: *other,
            name: Some(name_of(db, *other)?),
        });
        db.execute("DELETE FROM person WHERE id = ?1", [other.0])?;
    }
    Ok(before)
}

/// What was decided about `from` in photos now counts for `to`. In a photo with both,
/// "is there" wins.
fn take_over_decisions(db: &Transaction<'_>, from: PersonId, to: PersonId) -> StoreResult<Vec<Before>> {
    let decisions = db
        .prepare_cached("SELECT photo_id, present FROM human_person WHERE person_id = ?1")?
        .query_map([from.0], |row| Ok((PhotoId(row.get(0)?), row.get::<_, bool>(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut is_there = db.prepare_cached(
        "SELECT 1 FROM photo_person WHERE photo_id = ?1 AND person_id = ?2 AND state IN ('auto', 'human_yes')",
    )?;
    let mut before = Vec::new();
    for (photo, present) in decisions {
        before.push(Before::Person {
            photo,
            person: from,
            present: Some(present),
        });
        if present || !is_there.exists([photo.0, to.0])? {
            before.extend(decide_person(db, photo, to, Some(present))?);
        }
    }
    Ok(before)
}

/// Faces that are not `from` are not `to` either. Comes before the name of `from` goes, so
/// that undo has the person back when it puts these back.
fn take_over_denials(db: &Transaction<'_>, from: PersonId, to: PersonId) -> StoreResult<Vec<Before>> {
    let faces = db
        .prepare_cached("SELECT face_id FROM face_not_person WHERE person_id = ?1")?
        .query_map([from.0], |row| row.get(0).map(FaceId))?
        .collect::<Result<Vec<_>, _>>()?;
    let mut before = Vec::new();
    for face in faces {
        before.push(Before::NotPerson {
            face,
            person: from,
            said: true,
        });
        before.extend(put_not_person(db, face, to, true)?);
    }
    Ok(before)
}

/// Without a name only the faces can say that they belong together.
fn join_clusters(db: &Transaction<'_>, clusters: &[ClusterId]) -> StoreResult<Vec<Before>> {
    let faces = faces_in(db, clusters)?;
    let before = faces
        .iter()
        .map(|face| Ok(face_row(db, *face)?.before(*face)))
        .collect::<StoreResult<_>>()?;
    put_in_cluster(db, &faces, clusters[0], true)?;
    Ok(before)
}

struct FaceRow {
    photo: PhotoId,
    cluster: Option<ClusterId>,
    person: Option<PersonId>,
    by_human: bool,
}

impl FaceRow {
    fn group(&self) -> Option<Group> {
        self.person
            .map(Group::Person)
            .or(self.cluster.map(Group::Cluster))
    }

    fn before(&self, face: FaceId) -> Before {
        Before::Face {
            face,
            cluster: self.cluster,
            by_human: self.by_human,
        }
    }
}

fn face_row(db: &Transaction<'_>, face: FaceId) -> StoreResult<FaceRow> {
    db.prepare_cached(
        "SELECT f.photo_id, f.cluster_id, c.person_id, f.moved_by_human
         FROM face f LEFT JOIN face_cluster c ON c.id = f.cluster_id WHERE f.id = ?1",
    )?
    .query_row([face.0], |row| {
        Ok(FaceRow {
            photo: PhotoId(row.get(0)?),
            cluster: row.get::<_, Option<u32>>(1)?.map(ClusterId),
            person: row.get::<_, Option<u32>>(2)?.map(PersonId),
            by_human: row.get(3)?,
        })
    })
    .optional()?
    .ok_or_else(|| not_found("face"))
}

// Moving faces --------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum FaceTarget {
    NewGroup,
    Person { id: PersonId },
    NewPerson { name: String },
}

/// Takes faces out of their groups and puts them together in a new cluster. They never go
/// back by themselves, and nobody is asked whether they should. `from` is the group they
/// were seen in, if any: they are said not to belong to the rest of it.
pub fn move_faces(
    db: &Transaction<'_>,
    faces: &[FaceId],
    from: Option<Group>,
    target: &FaceTarget,
) -> StoreResult<Change> {
    if from.is_some() {
        check_faces(db, faces, |face| face.group() == from)?;
    }
    move_as(db, faces, target, ChangeKind::Split)
}

fn move_as(
    db: &Transaction<'_>,
    faces: &[FaceId],
    target: &FaceTarget,
    kind: ChangeKind,
) -> StoreResult<Change> {
    let mut before = Vec::new();
    let person = match target {
        FaceTarget::NewGroup => None,
        FaceTarget::Person { id } => {
            name_of(db, *id)?;
            Some(*id)
        }
        FaceTarget::NewPerson { name } => {
            let person = add(db, name)?;
            before.push(Before::PersonName { person, name: None });
            Some(person)
        }
    };
    // By the group they leave.
    let mut leaving: BTreeMap<Option<Group>, Vec<(FaceId, PhotoId)>> = BTreeMap::new();
    let mut moved = Vec::new();
    for face in faces.iter().copied().collect::<BTreeSet<_>>() {
        let row = face_row(db, face)?;
        if person.is_some() && row.person == person {
            continue;
        }
        before.push(row.before(face));
        moved.push(face);
        let group = row.group();
        leaving.entry(group).or_default().push((face, row.photo));
    }
    if moved.is_empty() {
        return undo::record(db, kind, 0, &[]);
    }
    put_in_cluster(db, &moved, add_cluster(db, person)?, true)?;
    for (group, faces) in leaving {
        if let Some(group) = group {
            before.extend(leave_group(db, group, &faces, kind == ChangeKind::Split)?);
        }
        if let Some(person) = person {
            for (_, photo) in &faces {
                before.extend(decide_person(db, *photo, person, Some(true))?);
            }
        }
    }
    update_questions(db)?;
    let change = undo::record(db, kind, moved.len(), &before)?;
    undo::rebuild_people(db, &before)?;
    Ok(change)
}

/// `faces` are not in `group` any more. `is_other`: they were taken out because they show
/// somebody else.
fn leave_group(
    db: &Transaction<'_>,
    group: Group,
    faces: &[(FaceId, PhotoId)],
    is_other: bool,
) -> StoreResult<Vec<Before>> {
    let mut before = Vec::new();
    let clusters = match group {
        Group::Person(person) => clusters_of(db, person)?,
        Group::Cluster(cluster) => vec![cluster],
    };
    if let Some(staying) = faces_in(db, &clusters)?.into_iter().min() {
        for (face, _) in faces {
            before.extend(hand_over_answers(db, *face, staying)?);
        }
        if is_other {
            before.extend(put_answer(
                db,
                (faces[0].0, staying),
                Some(PairVerdict::Different),
            )?);
        }
    }
    if let Group::Person(person) = group {
        let mut is_still_there = db.prepare_cached(
            "SELECT 1 FROM face f JOIN face_cluster c ON c.id = f.cluster_id
             WHERE f.photo_id = ?1 AND c.person_id = ?2
             UNION ALL SELECT 1 FROM human_person WHERE photo_id = ?1 AND person_id = ?2 AND present = 1",
        )?;
        for (_, photo) in faces {
            if !is_still_there.exists([photo.0, person.0])? {
                before.extend(decide_person(db, *photo, person, Some(false))?);
            }
        }
    }
    Ok(before)
}

// Faces of people put in by hand ---------------------------------------------

/// "이 얼굴이 민준인가요?"
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct FaceQuestion {
    pub face: FaceId,
    pub person: PersonId,
}

/// People that somebody put into the photo and who have no face there, by name.
pub fn without_face(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Vec<PersonId>> {
    let mut statement = db.prepare_cached(
        "SELECT p.id FROM human_person h JOIN person p ON p.id = h.person_id
         WHERE h.photo_id = ?1 AND h.present = 1 AND NOT EXISTS (
             SELECT 1 FROM face f JOIN face_cluster c ON c.id = f.cluster_id
             WHERE f.photo_id = ?1 AND c.person_id = p.id)
         ORDER BY p.name",
    )?;
    let rows = statement.query_map([photo.0], |row| row.get(0).map(PersonId))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Asked only when one such person and one face without a name are left, and once (PRD
/// PPL-11).
pub fn face_question(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Option<FaceQuestion>> {
    let [person] = without_face(db, photo)?[..] else {
        return Ok(None);
    };
    let unnamed = db
        .prepare_cached(
            "SELECT f.id FROM face f LEFT JOIN face_cluster c ON c.id = f.cluster_id
             WHERE f.photo_id = ?1 AND c.person_id IS NULL",
        )?
        .query_map([photo.0], |row| row.get(0).map(FaceId))?
        .collect::<Result<Vec<_>, _>>()?;
    let [face] = unnamed[..] else {
        return Ok(None);
    };
    let was_denied = is_not_person(db, face, person)?;
    Ok((!was_denied).then_some(FaceQuestion { face, person }))
}

/// "맞아요" gives only this face to the person. The rest of its group is asked about like
/// any two groups that look the same.
pub fn answer_face_question(
    db: &Transaction<'_>,
    question: &FaceQuestion,
    is_same: bool,
) -> StoreResult<Change> {
    let FaceQuestion { face, person } = *question;
    let photo = face_row(db, face)?.photo;
    if face_question(db, photo)?.as_ref() != Some(question) {
        return Err(AppError::new(ErrorCode::Stale, "no such question any more").into());
    }
    if is_same {
        return move_as(
            db,
            &[face],
            &FaceTarget::Person { id: person },
            ChangeKind::PairAnswer,
        );
    }
    let before: Vec<Before> = put_not_person(db, face, person, true)?.into_iter().collect();
    update_questions(db)?;
    undo::record(db, ChangeKind::PairAnswer, 1, &before)
}

/// Said about the face, or about its group as the answer to "같은 사람인가요?".
fn is_not_person(db: &Transaction<'_>, face: FaceId, person: PersonId) -> StoreResult<bool> {
    Ok(db
        .prepare_cached(
            "SELECT 1 FROM face_not_person WHERE face_id = ?1 AND person_id = ?2
             UNION ALL
             SELECT 1 FROM face_pair_answer p
             JOIN face a ON a.id = p.face_a JOIN face b ON b.id = p.face_b
             JOIN face_cluster ca ON ca.id = a.cluster_id JOIN face_cluster cb ON cb.id = b.cluster_id
             JOIN face f ON f.id = ?1
             WHERE p.answer = 'different' AND (ca.id = f.cluster_id AND cb.person_id = ?2
                 OR cb.id = f.cluster_id AND ca.person_id = ?2)",
        )?
        .exists([face.0, person.0])?)
}

/// The item to undo, or `None` when nothing changed.
pub(crate) fn put_not_person(
    db: &Transaction<'_>,
    face: FaceId,
    person: PersonId,
    said: bool,
) -> StoreResult<Option<Before>> {
    let sql = if said {
        "INSERT OR IGNORE INTO face_not_person (face_id, person_id) VALUES (?1, ?2)"
    } else {
        "DELETE FROM face_not_person WHERE face_id = ?1 AND person_id = ?2"
    };
    let has_changed = db.prepare_cached(sql)?.execute([face.0, person.0])? > 0;
    Ok(has_changed.then_some(Before::NotPerson {
        face,
        person,
        said: !said,
    }))
}

// Questions -----------------------------------------------------------------

/// An answer is kept with one face of each side. When that face leaves its group, another
/// one has to speak for the group.
fn hand_over_answers(db: &Transaction<'_>, from: FaceId, to: FaceId) -> StoreResult<Vec<Before>> {
    let answers = db
        .prepare_cached(
            "SELECT iif(face_a = ?1, face_b, face_a), answer FROM face_pair_answer
             WHERE face_a = ?1 OR face_b = ?1",
        )?
        .query_map([from.0], |row| {
            Ok((FaceId(row.get(0)?), row.get::<_, Db<PairVerdict>>(1)?.0))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    let mut before = Vec::new();
    for (other, answer) in answers {
        before.extend(put_answer(db, (from, other), None)?);
        if other != to {
            before.extend(put_answer(db, (to, other), Some(answer))?);
        }
    }
    Ok(before)
}

/// The item to undo, or `None` when nothing changed.
pub(crate) fn put_answer(
    db: &Transaction<'_>,
    (a, b): (FaceId, FaceId),
    answer: Option<PairVerdict>,
) -> StoreResult<Option<Before>> {
    let faces = (a.min(b), a.max(b));
    let old = db
        .prepare_cached("SELECT answer FROM face_pair_answer WHERE face_a = ?1 AND face_b = ?2")?
        .query_row([faces.0.0, faces.1.0], |row| row.get::<_, Db<PairVerdict>>(0))
        .optional()?
        .map(|answer| answer.0);
    if old == answer {
        return Ok(None);
    }
    match answer {
        Some(answer) => db
            .prepare_cached(
                "INSERT OR REPLACE INTO face_pair_answer (face_a, face_b, answer) VALUES (?1, ?2, ?3)",
            )?
            .execute(params![faces.0.0, faces.1.0, Db(answer)])?,
        None => db
            .prepare_cached("DELETE FROM face_pair_answer WHERE face_a = ?1 AND face_b = ?2")?
            .execute([faces.0.0, faces.1.0])?,
    };
    Ok(Some(Before::PairAnswer { faces, answer: old }))
}

/// "같음"
pub fn answer_same(db: &Transaction<'_>, sides: &[SeenGroup; 2]) -> StoreResult<Change> {
    let clusters = check_question(db, sides)?;
    merge_as(db, &clusters.map(Group::Cluster), None, ChangeKind::PairAnswer, 1)
}

/// "다름", or "모르겠음", which only stops the question.
pub fn answer_not_same(
    db: &Transaction<'_>,
    sides: &[SeenGroup; 2],
    verdict: PairVerdict,
) -> StoreResult<Change> {
    let clusters = check_question(db, sides)?;
    let mut speaker =
        db.prepare_cached("SELECT face_id FROM shown_face WHERE cluster_id = ?1 ORDER BY face_id LIMIT 1")?;
    let mut faces = Vec::new();
    for cluster in clusters {
        faces.push(speaker.query_row([cluster.0], |row| row.get(0).map(FaceId))?);
    }
    let before: Vec<Before> = put_answer(db, (faces[0], faces[1]), Some(verdict))?
        .into_iter()
        .collect();
    update_questions(db)?;
    undo::record(db, ChangeKind::PairAnswer, 1, &before)
}

/// The groups may have changed while the question was on the screen.
/// Both sides are clusters, also of a person.
fn check_question(db: &Transaction<'_>, sides: &[SeenGroup; 2]) -> StoreResult<[ClusterId; 2]> {
    let [Group::Cluster(a), Group::Cluster(b)] = [sides[0].group, sides[1].group] else {
        return Err(AppError::invalid("sides", "not clusters").into());
    };
    for (side, cluster) in sides.iter().zip([a, b]) {
        check_faces(db, &side.faces, |face| face.cluster == Some(cluster))?;
    }
    let is_open = open_questions(db)?
        .iter()
        .any(|open| *open == [a, b] || *open == [b, a]);
    if is_open {
        Ok([a, b])
    } else {
        Err(AppError::new(ErrorCode::Stale, "no such question any more").into())
    }
}

/// Most similar first.
pub fn open_questions(db: &Transaction<'_>) -> StoreResult<Vec<[ClusterId; 2]>> {
    // A photo may have become a document since the questions were made.
    let mut statement = db.prepare_cached(
        "SELECT cluster_a, cluster_b FROM face_question q
         WHERE EXISTS (SELECT 1 FROM shown_face WHERE cluster_id = q.cluster_a)
           AND EXISTS (SELECT 1 FROM shown_face WHERE cluster_id = q.cluster_b)
         ORDER BY similarity DESC, cluster_a, cluster_b",
    )?;
    let rows = statement.query_map([], |row| Ok([ClusterId(row.get(0)?), ClusterId(row.get(1)?)]))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

// Showing -------------------------------------------------------------------

pub struct PersonRow {
    pub id: PersonId,
    pub name: String,
    pub photos: u32,
    pub cover: Option<FaceId>,
}

/// Most photos first.
pub fn list(db: &Transaction<'_>) -> StoreResult<Vec<PersonRow>> {
    let mut statement = db.prepare_cached(
        "SELECT h.id, h.name,
             (SELECT count(*) FROM photo_person s JOIN photo p ON p.id = s.photo_id
              WHERE s.person_id = h.id AND s.state IN ('auto', 'human_yes') AND p.visible = 1) AS photos,
             (SELECT face_id FROM shown_face WHERE person_id = h.id ORDER BY quality DESC, face_id LIMIT 1)
         FROM person h ORDER BY photos DESC, h.name",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(PersonRow {
            id: PersonId(row.get(0)?),
            name: row.get(1)?,
            photos: row.get(2)?,
            cover: row.get::<_, Option<u32>>(3)?.map(FaceId),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Groups without a name that are in at least `photos` photos.
pub fn count_unnamed(db: &Transaction<'_>, photos: u32) -> StoreResult<u32> {
    let mut statement = db.prepare_cached(
        "SELECT count(*) FROM (SELECT 1 FROM shown_face WHERE person_id IS NULL
             GROUP BY cluster_id HAVING count(DISTINCT photo_id) >= ?1)",
    )?;
    Ok(statement.query_row([photos], |row| row.get(0))?)
}

pub struct UnnamedRow {
    pub id: ClusterId,
    pub photos: u32,
    pub cover: FaceId,
}

/// Most photos first.
pub fn unnamed(db: &Transaction<'_>) -> StoreResult<Vec<UnnamedRow>> {
    // With max(), SQLite takes the other columns from the row that has it.
    let mut statement = db.prepare_cached(
        "SELECT cluster_id, count(DISTINCT photo_id) AS photos, face_id, max(quality)
         FROM shown_face WHERE person_id IS NULL GROUP BY cluster_id ORDER BY photos DESC, cluster_id",
    )?;
    let rows = statement.query_map([], |row| {
        Ok(UnnamedRow {
            id: ClusterId(row.get(0)?),
            photos: row.get(1)?,
            cover: FaceId(row.get(2)?),
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShownFace {
    pub face: FaceId,
    pub photo: PhotoId,
    pub date: Option<PhotoDate>,
    /// Bigger for clear and large faces.
    pub quality: f64,
}

/// Visible photos the person is surely in, also without a found face.
pub fn photos_of(db: &Transaction<'_>, person: PersonId) -> StoreResult<u32> {
    Ok(db
        .prepare_cached(
            "SELECT count(*) FROM photo_person s JOIN photo p ON p.id = s.photo_id
             WHERE s.person_id = ?1 AND s.state IN ('auto', 'human_yes') AND p.visible = 1",
        )?
        .query_row([person.0], |row| row.get(0))?)
}

/// The name, and the faces with the newest first.
pub fn faces(db: &Transaction<'_>, group: Group) -> StoreResult<(Option<String>, Vec<ShownFace>)> {
    let group = resolve(db, group)?;
    let (name, column, id) = match group {
        Group::Person(person) => (Some(name_of(db, person)?), "person_id", person.0),
        Group::Cluster(cluster) => (None, "cluster_id", cluster.0),
    };
    Ok((name, shown_faces(db, column, id)?))
}

/// Only this cluster, even when the person has more.
pub fn faces_of_cluster(db: &Transaction<'_>, cluster: ClusterId) -> StoreResult<Vec<ShownFace>> {
    shown_faces(db, "cluster_id", cluster.0)
}

fn shown_faces(db: &Transaction<'_>, column: &str, id: u32) -> StoreResult<Vec<ShownFace>> {
    let mut statement = db.prepare_cached(&format!(
        "SELECT s.face_id, s.photo_id, p.date_start, p.date_precision, p.date_source, s.quality
         FROM shown_face s JOIN photo p ON p.id = s.photo_id WHERE s.{column} = ?1
         ORDER BY p.date_start DESC, p.date_precision DESC, s.face_id"
    ))?;
    let rows = statement.query_map([id], |row| {
        Ok(ShownFace {
            face: FaceId(row.get(0)?),
            photo: PhotoId(row.get(1)?),
            date: read_photo_date(row.get(2)?, row.get(3)?, row.get(4)?),
            quality: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// The person behind a cluster.
pub fn owner(db: &Transaction<'_>, cluster: ClusterId) -> StoreResult<Option<(PersonId, String)>> {
    Ok(db
        .prepare_cached(
            "SELECT h.id, h.name FROM face_cluster c JOIN person h ON h.id = c.person_id WHERE c.id = ?1",
        )?
        .query_row([cluster.0], |row| Ok((PersonId(row.get(0)?), row.get(1)?)))
        .optional()?)
}
