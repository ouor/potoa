//! What is needed to draw a photo or a face.

use potoa_core::{
    ids::{FaceId, PhotoId},
    photo::{Orientation, PhotoFormat},
    ports::FaceBox,
};
use rusqlite::{OptionalExtension, Transaction};

use crate::{StoreResult, convert::Db, tags::not_found};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub format: PhotoFormat,
    /// Stays the same when tags are saved or files are moved.
    pub fingerprint: String,
    /// The main file first, files that were gone at the last check last. All hold the same
    /// image, but each says itself how to turn it.
    pub files: Vec<SourceFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFile {
    pub path: String,
    pub orientation: Orientation,
}

pub fn source(db: &Transaction<'_>, photo: PhotoId) -> StoreResult<Source> {
    let found = db
        .prepare_cached("SELECT format, fingerprint FROM photo WHERE id = ?1")?
        .query_row([photo.0], |row| {
            Ok((row.get::<_, Db<PhotoFormat>>(0)?.0, row.get(1)?))
        })
        .optional()?;
    let (format, fingerprint) = found.ok_or_else(|| not_found("photo"))?;
    let mut files = db.prepare_cached(
        "SELECT f.path, f.orientation FROM photo_file f JOIN folder d ON d.id = f.folder_id
         WHERE f.photo_id = ?1
         ORDER BY d.active DESC, d.connected DESC, f.status = 'present' DESC, f.path_key",
    )?;
    let files = files.query_map([photo.0], |row| {
        Ok(SourceFile {
            path: row.get(0)?,
            orientation: Orientation::from_exif(row.get(1)?),
        })
    })?;
    Ok(Source {
        format,
        fingerprint,
        files: files.collect::<Result<_, _>>()?,
    })
}

pub fn face(db: &Transaction<'_>, face: FaceId) -> StoreResult<(PhotoId, FaceBox)> {
    let found = db
        .prepare_cached("SELECT photo_id, box_left, box_top, box_width, box_height FROM face WHERE id = ?1")?
        .query_row([face.0], |row| {
            let area = FaceBox {
                left: row.get(1)?,
                top: row.get(2)?,
                width: row.get(3)?,
                height: row.get(4)?,
            };
            Ok((PhotoId(row.get(0)?), area))
        })
        .optional()?;
    found.ok_or_else(|| not_found("face"))
}
