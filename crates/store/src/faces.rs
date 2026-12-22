//! Found faces and their groups (PRD 4.4). Names and decisions are in [`crate::people`].
//!
//! Faces that a person decided about never move by themselves: those in a cluster with a
//! name, and those marked `moved_by_human`. All others are grouped again after each scan.

use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
};

use potoa_core::{
    faces::{self as rules, Cluster, DIMENSIONS, Embedding, GroupingScores},
    ids::{ClusterId, FaceId, JobId, PersonId, PhotoId},
    ports::DetectedFace,
};
use rusqlite::{Row, Transaction, params};

use crate::{
    StoreResult,
    analysis::{self, QueuedPhoto, Range, SetupId},
    people,
    tags::Photos,
    undo,
};

/// Photos in which nobody has looked for faces, in the order of [`analysis::photos`].
/// Those of other models count as scanned too: see [`scanned_with_others`].
pub fn not_scanned(db: &Transaction<'_>) -> StoreResult<Vec<QueuedPhoto>> {
    let mut photos = analysis::photos(db, Range::Everything)?;
    let mut scanned = db.prepare_cached("SELECT 1 FROM face_scan WHERE photo_id = ?1")?;
    let mut left = Vec::new();
    for photo in photos.drain(..) {
        if !scanned.exists([photo.photo.0])? {
            left.push(photo);
        }
    }
    Ok(left)
}

/// Whether there are faces of other models. Their vectors do not compare with new ones, so
/// they have to be deleted first.
pub fn scanned_with_others(db: &Transaction<'_>, model: &str) -> StoreResult<bool> {
    let sql = "SELECT 1 FROM face_scan s JOIN analysis_setup a ON a.id = s.setup_id WHERE a.model <> ?1";
    Ok(db.prepare_cached(sql)?.exists([model])?)
}

pub fn has_scans(db: &Transaction<'_>) -> StoreResult<bool> {
    Ok(db.prepare_cached("SELECT 1 FROM face_scan LIMIT 1")?.exists([])?)
}

pub fn count_scanned(db: &Transaction<'_>) -> StoreResult<u32> {
    Ok(
        db.query_row("SELECT count(DISTINCT photo_id) FROM face_scan", [], |row| {
            row.get(0)
        })?,
    )
}

/// `false`: the job was cancelled meanwhile, perhaps to delete all faces, and nothing was
/// stored.
pub fn store_scan(
    db: &Transaction<'_>,
    job: JobId,
    photo: PhotoId,
    setup: SetupId,
    faces: &[DetectedFace],
) -> StoreResult<bool> {
    let is_open = db
        .prepare_cached("SELECT 1 FROM job WHERE id = ?1 AND ended_at IS NULL")?
        .exists([job.0])?;
    if !is_open {
        return Ok(false);
    }
    db.prepare_cached("INSERT OR REPLACE INTO face_scan (photo_id, setup_id) VALUES (?1, ?2)")?
        .execute([photo.0, setup.0])?;
    let mut insert = db.prepare_cached(
        "INSERT INTO face (photo_id, setup_id, box_left, box_top, box_width, box_height, score, embedding)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for face in faces {
        let bytes: Vec<u8> = face.vector.iter().flat_map(|v| v.to_le_bytes()).collect();
        let area = face.area;
        insert.execute(params![
            photo.0,
            setup.0,
            area.left,
            area.top,
            area.width,
            area.height,
            face.score,
            bytes
        ])?;
    }
    Ok(true)
}

/// The database keeps the vectors as the model gave them, so that other ways to compare
/// them need no new scan.
fn read_embedding(row: &Row<'_>, column: usize) -> rusqlite::Result<Embedding> {
    let bytes = row.get_ref(column)?.as_blob()?;
    let mut vector = Box::new([0.0; DIMENSIONS]);
    for (value, bytes) in vector.iter_mut().zip(bytes.as_chunks::<4>().0) {
        *value = f32::from_le_bytes(*bytes);
    }
    Ok(Embedding::telling(vector))
}

/// Faces that nobody decided about, and what limits how they are grouped.
#[derive(Debug, Clone, PartialEq)]
pub struct FreeFaces {
    pub faces: Vec<(FaceId, Embedding)>,
    clusters: Vec<Option<ClusterId>>,
    /// "다름", and faces of one photo.
    pub apart: Vec<(FaceId, FaceId)>,
}

pub fn free_faces(db: &Transaction<'_>) -> StoreResult<FreeFaces> {
    let mut statement = db.prepare_cached(
        "SELECT f.id, f.cluster_id, f.embedding FROM face f LEFT JOIN face_cluster c ON c.id = f.cluster_id
         WHERE f.moved_by_human = 0 AND c.person_id IS NULL ORDER BY f.id",
    )?;
    let read = |row: &Row<'_>| {
        let face = (FaceId(row.get(0)?), read_embedding(row, 2)?);
        Ok((face, row.get::<_, Option<u32>>(1)?.map(ClusterId)))
    };
    let rows = statement.query_map([], read)?;
    let (faces, clusters) = rows.collect::<Result<Vec<_>, _>>()?.into_iter().unzip();
    let apart = db
        .prepare_cached(
            "SELECT face_a, face_b FROM face_pair_answer WHERE answer = 'different'
             UNION SELECT a.id, b.id FROM face a JOIN face b ON b.photo_id = a.photo_id AND b.id > a.id",
        )?
        .query_map([], |row| Ok((FaceId(row.get(0)?), FaceId(row.get(1)?))))?
        .collect::<Result<_, _>>()?;
    Ok(FreeFaces {
        faces,
        clusters,
        apart,
    })
}

/// Stores the groups that were made from `free`. A group keeps the id that most of its
/// faces had. `false`: a person decided something meanwhile, so the groups have to be
/// made again.
pub fn put_groups(db: &Transaction<'_>, free: &FreeFaces, mut groups: Vec<Vec<FaceId>>) -> StoreResult<bool> {
    if free_faces(db)? != *free {
        return Ok(false);
    }
    // Their items name clusters and faces that change now.
    undo::forget_groups(db)?;
    let ids = free.faces.iter().map(|(face, _)| *face);
    let old: HashMap<FaceId, ClusterId> = ids
        .zip(&free.clusters)
        .filter_map(|(face, cluster)| Some((face, (*cluster)?)))
        .collect();
    groups.sort_by_key(|group| Reverse(group.len()));
    let mut taken = HashSet::new();
    for group in &groups {
        let mut counts: HashMap<ClusterId, usize> = HashMap::new();
        for cluster in group.iter().filter_map(|face| old.get(face)) {
            *counts.entry(*cluster).or_default() += 1;
        }
        let kept = counts
            .into_iter()
            .filter(|(cluster, _)| !taken.contains(cluster))
            .max_by_key(|&(cluster, count)| (count, Reverse(cluster)));
        let cluster = match kept {
            Some((cluster, _)) => cluster,
            None => add_cluster(db, None)?,
        };
        taken.insert(cluster);
        let moved: Vec<FaceId> = group
            .iter()
            .filter(|face| old.get(face) != Some(&cluster))
            .copied()
            .collect();
        put_in_cluster(db, &moved, cluster, false)?;
    }
    db.execute(
        "DELETE FROM face_cluster WHERE NOT EXISTS (SELECT 1 FROM face WHERE cluster_id = face_cluster.id)",
        [],
    )?;
    update_questions(db)?;
    Ok(true)
}

pub(crate) fn add_cluster(db: &Transaction<'_>, person: Option<PersonId>) -> StoreResult<ClusterId> {
    db.prepare_cached("INSERT INTO face_cluster (person_id) VALUES (?1)")?
        .execute([person.map(|person| person.0)])?;
    Ok(ClusterId(db.last_insert_rowid() as u32))
}

pub(crate) fn put_in_cluster(
    db: &Transaction<'_>,
    faces: &[FaceId],
    cluster: ClusterId,
    by_human: bool,
) -> StoreResult<()> {
    let mut update =
        db.prepare_cached("UPDATE face SET cluster_id = ?2, moved_by_human = ?3 WHERE id = ?1")?;
    for face in faces {
        update.execute(params![face.0, cluster.0, by_human])?;
    }
    Ok(())
}

/// Looks again for groups that may be the same person, and brings the photos up to date
/// that have an unsure person before or after. Call it in every transaction that changes
/// clusters, names or answers.
pub(crate) fn update_questions(db: &Transaction<'_>) -> StoreResult<()> {
    let questions = rules::questions(&clusters(db)?, &answered(db)?, GroupingScores::default());
    db.execute("DELETE FROM face_question", [])?;
    let mut insert = db
        .prepare_cached("INSERT INTO face_question (cluster_a, cluster_b, similarity) VALUES (?1, ?2, ?3)")?;
    for question in &questions {
        let [a, b] = question.clusters;
        insert.execute(params![a.0, b.0, question.similarity])?;
    }
    let photos = db
        .prepare_cached(
            "SELECT photo_id FROM photo_person WHERE state = 'unsure'
             UNION SELECT f.photo_id FROM face_question q JOIN face f ON f.cluster_id = q.cluster_b
             JOIN face_cluster c ON c.id = q.cluster_a WHERE c.person_id IS NOT NULL",
        )?
        .query_map([], |row| row.get(0).map(PhotoId))?
        .collect::<Result<Vec<_>, _>>()?;
    people::rebuild(db, Photos::Only(&photos))
}

/// Brings the people of all photos with a face in these clusters up to date.
pub(crate) fn rebuild_people(db: &Transaction<'_>, clusters: &[ClusterId]) -> StoreResult<()> {
    let mut statement = db.prepare_cached("SELECT DISTINCT photo_id FROM face WHERE cluster_id = ?1")?;
    let mut photos = Vec::new();
    for cluster in clusters {
        let rows = statement.query_map([cluster.0], |row| row.get(0).map(PhotoId))?;
        for photo in rows {
            photos.push(photo?);
        }
    }
    photos.sort_unstable();
    photos.dedup();
    people::rebuild(db, Photos::Only(&photos))
}

/// All clusters with a face that counts.
fn clusters(db: &Transaction<'_>) -> StoreResult<Vec<Cluster>> {
    let mut statement = db.prepare_cached(
        "SELECT s.cluster_id, s.person_id, s.photo_id, f.embedding
         FROM shown_face s JOIN face f ON f.id = s.face_id ORDER BY s.cluster_id, s.photo_id",
    )?;
    let read = |row: &Row<'_>| {
        Ok((
            ClusterId(row.get(0)?),
            row.get::<_, Option<u32>>(1)?.map(PersonId),
            row.get(2).map(PhotoId)?,
            read_embedding(row, 3)?,
        ))
    };
    let rows = statement.query_map([], read)?.collect::<Result<Vec<_>, _>>()?;
    let clusters = rows.chunk_by(|a, b| a.0 == b.0).filter_map(|faces| {
        Some(Cluster {
            id: faces[0].0,
            person: faces[0].1,
            photos: faces.iter().map(|face| face.2).collect(),
            faces: faces.len() as u32,
            average: Embedding::average(faces.iter().map(|face| &face.3))?,
        })
    });
    Ok(clusters.collect())
}

/// Pairs that are not asked about: answered themselves, or with a face that is not the
/// person. What is said about one face counts for its group, as with the pairs.
fn answered(db: &Transaction<'_>) -> StoreResult<Vec<(ClusterId, ClusterId)>> {
    let mut statement = db.prepare_cached(
        "SELECT a.cluster_id, b.cluster_id FROM face_pair_answer p
         JOIN face a ON a.id = p.face_a JOIN face b ON b.id = p.face_b
         WHERE a.cluster_id IS NOT NULL AND b.cluster_id IS NOT NULL
         UNION SELECT f.cluster_id, c.id FROM face_not_person n
         JOIN face f ON f.id = n.face_id JOIN face_cluster c ON c.person_id = n.person_id
         WHERE f.cluster_id IS NOT NULL",
    )?;
    let rows = statement.query_map([], |row| Ok((ClusterId(row.get(0)?), ClusterId(row.get(1)?))))?;
    Ok(rows.collect::<Result<_, _>>()?)
}

/// Removes everything that was computed from faces. Names stay.
pub fn delete_all(db: &Transaction<'_>) -> StoreResult<()> {
    undo::forget_groups(db)?;
    db.execute_batch(
        "DELETE FROM face_question;
         DELETE FROM face_pair_answer;
         DELETE FROM face;
         DELETE FROM face_scan;
         DELETE FROM face_cluster;
         DELETE FROM file_problem WHERE stage = 'faces';",
    )?;
    people::rebuild(db, Photos::All)
}
