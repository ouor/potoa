//! Which people are in a photo.

use potoa_core::ids::{PersonId, PhotoId};
use rusqlite::{Transaction, params};

use crate::{StoreResult, tags::Photos};

/// Derives `photo_person` again from named face groups and decisions of people. Call it
/// in the transaction that changed either, or the photo kind: faces in screenshots and
/// documents do not count (PRD PPL-9).
pub fn rebuild(db: &Transaction<'_>, photos: Photos<'_>) -> StoreResult<()> {
    let mut clear = db.prepare_cached("DELETE FROM photo_person WHERE photo_id = ?1")?;
    let mut from_faces = db.prepare_cached(
        "INSERT INTO photo_person (photo_id, person_id, state)
         SELECT DISTINCT f.photo_id, c.person_id, 'auto'
         FROM face f JOIN face_cluster c ON c.id = f.cluster_id
         WHERE f.photo_id = ?1 AND c.person_id IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM not_ordinary s WHERE s.photo_id = f.photo_id)",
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
