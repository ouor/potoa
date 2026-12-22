//! A small library in a real database.
#![allow(dead_code, clippy::unwrap_used)] // Every test file uses some of it.

use jiff::{civil::DateTime, tz::TimeZone};
use potoa_core::{
    criteria::{TagDefinition, ValueDefinition},
    file_name::NameContext,
    ids::{FolderId, PhotoId, TagId, ValueId},
    photo::{ContentHash, Fingerprint, Orientation, PhotoFormat},
    ports::{FileMetadata, PlaceNames},
    tag::{TagKind, TagScope},
};
use potoa_store::{
    Store, StoreResult,
    edits::{self, Arrivals},
    library::{self, ReadFile, Stamp},
    tags,
};
use rusqlite::{Transaction, params};
use tempfile::TempDir;

pub const NOW: DateTime = DateTime::constant(2026, 12, 1, 12, 0, 0, 0);

pub struct Library {
    pub store: Store,
    pub folder: TempDir,
}

pub fn open() -> Library {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(&folder.path().join("potoa.db")).unwrap();
    Library { store, folder }
}

impl Library {
    pub fn write<T>(&self, f: impl FnOnce(&Transaction<'_>) -> StoreResult<T>) -> T {
        self.store.write(f).unwrap()
    }

    pub fn read<T>(&self, f: impl FnOnce(&Transaction<'_>) -> StoreResult<T>) -> T {
        self.store.read(f).unwrap()
    }

    pub fn add_folder(&self, path: &str) -> FolderId {
        self.write(|db| library::add_folder(db, path, NOW))
    }

    /// Imports one file whose image content is `hash`.
    pub fn import(&self, path: &str, hash: &str) -> PhotoId {
        self.put(file(path, hash))
    }

    pub fn put(&self, file: ReadFile) -> PhotoId {
        self.write(|db| {
            let mut arrivals = Arrivals::default();
            let photo = library::put_file(db, &file, &names(), &mut arrivals)?;
            edits::settle(db, &arrivals)?;
            Ok(photo)
        })
        .unwrap()
    }

    pub fn tag(&self, builtin_key: &str) -> tags::TagRow {
        let all = self.read(tags::list);
        all.into_iter()
            .find(|tag| tag.builtin_key.as_deref() == Some(builtin_key))
            .unwrap()
    }

    /// Stores what the model said about one photo, as probabilities of value keys.
    pub fn ai_says(&self, photo: PhotoId, tag: TagId, probabilities: &[(&str, f64)]) {
        self.write(|db| {
            put_answer(db, photo, tag, probabilities)?;
            tags::rebuild_tag(db, tag, tags::Photos::Only(&[photo]))
        });
    }
}

pub fn put_answer(
    db: &Transaction<'_>,
    photo: PhotoId,
    tag: TagId,
    probabilities: &[(&str, f64)],
) -> StoreResult<()> {
    db.execute(
        "INSERT OR IGNORE INTO analysis_setup (purpose, model, runtime, image_side, prompt_version, question_set)
         VALUES ('tags', 'fake', 'fake', 512, 1, 'single')",
        [],
    )?;
    let fields: Vec<String> = probabilities
        .iter()
        .map(|(key, p)| format!("\"{key}\":{p}"))
        .collect();
    db.execute(
        "INSERT OR REPLACE INTO ai_answer (photo_id, revision_id, setup_id, probabilities, answered_at)
         SELECT ?1, t.current_revision_id, s.id, ?3, 0 FROM tag t, analysis_setup s WHERE t.id = ?2",
        params![photo.0, tag.0, format!("{{{}}}", fields.join(","))],
    )?;
    Ok(())
}

pub fn names() -> NameContext {
    NameContext {
        time_zone: TimeZone::UTC,
        now: NOW,
    }
}

pub fn file(path: &str, hash: &str) -> ReadFile {
    ReadFile {
        path: path.to_owned(),
        stamp: Stamp {
            size: 1,
            modified_ns: 1,
        },
        metadata: FileMetadata {
            fingerprint: Fingerprint {
                format: PhotoFormat::Jpeg,
                width: 400,
                height: 300,
                hash: ContentHash::ImageData(hash.to_owned()),
            },
            orientation: Orientation::NORMAL,
            captured: None,
            coordinates: None,
            fields: Default::default(),
        },
        place: None,
    }
}

pub fn place(country: &str, region: &str, city: &str) -> PlaceNames {
    PlaceNames {
        country_code: country[..2].to_owned(),
        country: country.to_owned(),
        region: Some(region.to_owned()),
        city: Some(city.to_owned()),
    }
}

pub fn choice(name: &str, labels: &[&str]) -> TagDefinition {
    TagDefinition {
        name: name.to_owned(),
        kind: TagKind::Choice,
        scope: TagScope::OrdinaryPhotos,
        question: "무엇인가?".to_owned(),
        values: labels
            .iter()
            .map(|label| ValueDefinition {
                label: (*label).to_owned(),
                criterion: format!("{label}이다"),
            })
            .collect(),
    }
}

pub fn value(tag: &tags::TagRow, key: &str) -> ValueId {
    tag.values.iter().find(|value| value.key == key).unwrap().id
}
