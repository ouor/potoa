//! The review box and its undo.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod common;

use common::{Library, open, value};
use potoa_core::{ids::PhotoId, tag::TagState};
use potoa_store::{
    photos,
    review::{self, ReviewGroup, ReviewList, ReviewSubmission, WrongPhoto},
    tags::TagRow,
    undo::{self, Before},
};

/// Photos whose kind is unsure ("document" first).
fn unsure(count: usize) -> (Library, TagRow, Vec<PhotoId>) {
    let library = open();
    library.add_folder("C:\\p");
    let kind = library.tag("kind");
    let photos = (0..count).map(|index| {
        let photo = library.import(&format!("C:\\p\\{index:03}.jpg"), &format!("{index}"));
        library.ai_says(photo, kind.id, &[("document", 0.6), ("photo", 0.4)]);
        photo
    });
    let photos = photos.collect();
    (library, kind, photos)
}

fn groups(library: &Library, list: ReviewList) -> Vec<ReviewGroup> {
    let mut groups = library.read(review::groups);
    groups.retain(|group| group.list == list);
    groups
}

fn state(library: &Library, photo: PhotoId) -> TagState {
    library.read(|db| photos::tag_states(db, photo))[0].state
}

#[test]
fn a_page_confirms_what_was_shown_and_can_be_undone() {
    let (library, kind, photos) = unsure(6);
    let document = value(&kind, "document");
    let group = &groups(&library, ReviewList::Unsure)[0];
    assert_eq!((group.value, group.photos, group.preview.len()), (document, 6, 4));
    let page = library.read(|db| review::page(db, ReviewList::Unsure, kind.id, document));
    assert_eq!(page, photos);

    let submission = ReviewSubmission {
        list: ReviewList::Unsure,
        tag: kind.id,
        value: document,
        shown: photos[..4].to_vec(),
        wrong: vec![
            WrongPhoto {
                photo: photos[0],
                value: Some(value(&kind, "photo")),
            },
            WrongPhoto {
                photo: photos[1],
                value: None,
            },
        ],
    };
    let change = library.write(|db| review::submit(db, &submission));
    assert_eq!(change.count, 4);
    let states: Vec<TagState> = photos.iter().map(|photo| state(&library, *photo)).collect();
    use TagState::{Human, Unsure};
    assert_eq!(states, [Human, Unsure, Human, Human, Unsure, Unsure]);
    assert_eq!(groups(&library, ReviewList::Held)[0].preview, [photos[1]]);
    assert_eq!(groups(&library, ReviewList::Unsure)[0].photos, 2);

    // The same page again does nothing, and undo still means the first one.
    assert_eq!(library.write(|db| review::submit(db, &submission)).count, 0);
    let (_, items) = library.write(undo::undo).unwrap();
    assert!(items.contains(&Before::ReviewPage(submission)));
    assert_eq!(groups(&library, ReviewList::Unsure)[0].photos, 6);
    assert!(groups(&library, ReviewList::Held).is_empty());
}

#[test]
fn held_photos_wait_until_they_get_an_answer() {
    let (library, kind, photos) = unsure(2);
    let document = value(&kind, "document");
    let mut submission = ReviewSubmission {
        list: ReviewList::NotWorthReviewing,
        tag: kind.id,
        value: document,
        shown: photos.clone(),
        wrong: vec![],
    };
    // The list decides which photos may change.
    assert_eq!(library.write(|db| review::submit(db, &submission)).count, 0);
    submission.list = ReviewList::Unsure;
    submission.wrong = photos
        .iter()
        .map(|photo| WrongPhoto {
            photo: *photo,
            value: None,
        })
        .collect();
    library.write(|db| review::submit(db, &submission));

    submission.list = ReviewList::Held;
    submission.wrong = vec![WrongPhoto {
        photo: photos[0],
        value: Some(document),
    }];
    assert_eq!(library.write(|db| review::submit(db, &submission)).count, 1);
    assert_eq!(state(&library, photos[0]), TagState::Human);
    assert_eq!(groups(&library, ReviewList::Held)[0].preview, [photos[1]]);
}

#[test]
fn samples_check_automatic_answers() {
    let (library, kind, photos) = unsure(40);
    for photo in &photos {
        library.ai_says(*photo, kind.id, &[("document", 0.95), ("photo", 0.05)]);
    }
    library.write(review::draw_samples);
    library.write(review::draw_samples);
    let group = groups(&library, ReviewList::Sample).remove(0);
    assert_eq!(group.photos, 30);
    assert_eq!(library.read(|db| review::sample_result(db, kind.id)), None);

    let shown = library.read(|db| review::page(db, ReviewList::Sample, kind.id, group.value));
    let submission = ReviewSubmission {
        list: ReviewList::Sample,
        tag: kind.id,
        value: group.value,
        wrong: shown[..3]
            .iter()
            .map(|photo| WrongPhoto {
                photo: *photo,
                value: None,
            })
            .collect(),
        shown,
    };
    assert_eq!(library.write(|db| review::submit(db, &submission)).count, 27);
    assert_eq!(
        library.read(|db| review::sample_result(db, kind.id)),
        Some((30, 3))
    );
    library.write(undo::undo);
    assert_eq!(groups(&library, ReviewList::Sample)[0].photos, 30);
}
