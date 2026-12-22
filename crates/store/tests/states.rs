//! Tag states follow answers, questions, strictness and the photo kind.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod common;

use common::{Library, choice, open, value};
use potoa_core::{
    ids::{PhotoId, TagId, ValueId},
    tag::{Strictness, TagState},
};
use potoa_store::{Store, photos, tags, undo};

fn state(library: &Library, photo: PhotoId, tag: TagId) -> (TagState, Option<ValueId>, bool) {
    let states = library.read(|db| photos::tag_states(db, photo));
    let row = states.into_iter().find(|row| row.tag == tag).unwrap();
    (row.state, row.value, row.outdated)
}

/// One photo, and a tag of the user that is in use.
fn with_tag() -> (Library, PhotoId, tags::TagRow) {
    let library = open();
    library.add_folder("C:\\p");
    let photo = library.import("C:\\p\\a.jpg", "a");
    let tag = library.write(|db| {
        let tag = tags::create(db, &choice("풍경", &["바다", "산", "모르겠음"]))?;
        db.execute("UPDATE tag SET status = 'active' WHERE id = ?1", [tag.0])?;
        tags::get(db, tag)
    });
    (library, photo, tag)
}

#[test]
fn a_document_has_no_tags_for_ordinary_photos_until_a_person_says_otherwise() {
    let (library, photo, tag) = with_tag();
    let kind = library.tag("kind");
    library.ai_says(photo, tag.id, &[("바다", 0.9), ("산", 0.1)]);
    assert_eq!(
        state(&library, photo, tag.id),
        (TagState::Auto, Some(value(&tag, "바다")), false)
    );

    library.ai_says(photo, kind.id, &[("photo", 0.05), ("document", 0.95)]);
    assert_eq!(state(&library, photo, tag.id).0, TagState::NotApplicable);

    // An unsure kind counts as an ordinary photo.
    library.ai_says(photo, kind.id, &[("photo", 0.45), ("document", 0.55)]);
    assert_eq!(state(&library, photo, tag.id).0, TagState::Auto);

    let document = value(&kind, "document");
    library.write(|db| tags::answer(db, &[photo], kind.id, Some(document)));
    assert_eq!(state(&library, photo, tag.id).0, TagState::NotApplicable);
    library.write(undo::undo);
    assert_eq!(state(&library, photo, tag.id).0, TagState::Auto);
}

#[test]
fn a_human_answer_wins_and_can_be_released_and_undone() {
    let (library, photo, tag) = with_tag();
    library.ai_says(photo, tag.id, &[("바다", 0.9), ("산", 0.1)]);
    let mountain = value(&tag, "산");
    let set = |value| library.write(|db| tags::answer(db, &[photo], tag.id, value));

    assert_eq!(set(Some(mountain)).count, 1);
    assert_eq!(
        state(&library, photo, tag.id),
        (TagState::Human, Some(mountain), false)
    );
    assert_eq!(set(Some(mountain)).count, 0, "nothing changed");
    set(None);
    assert_eq!(state(&library, photo, tag.id).0, TagState::Auto);

    assert!(library.write(undo::undo).is_some());
    assert_eq!(state(&library, photo, tag.id).0, TagState::Human);
    assert!(library.write(undo::undo).is_none(), "only one step");
}

#[test]
fn strictness_moves_photos_between_automatic_and_unsure() {
    let (library, photo, tag) = with_tag();
    library.ai_says(photo, tag.id, &[("바다", 0.72), ("산", 0.28)]);
    let before = library.read(|db| tags::counts(db, tag.id));
    assert_eq!((before.auto, before.unsure), (1, 0));

    let preview = library.read(|db| tags::preview_strictness(db, tag.id, Strictness::Strict));
    library.write(|db| tags::set_strictness(db, tag.id, Strictness::Strict));
    let after = library.read(|db| tags::counts(db, tag.id));
    assert_eq!(
        (after.auto, after.unsure, after.to_review, after.not_analyzed),
        (0, 1, 1, 0)
    );
    assert_eq!(preview, after);

    library.write(undo::undo);
    assert_eq!(library.read(|db| tags::counts(db, tag.id)), before);
}

#[test]
fn a_new_wording_can_be_undone_with_its_name_and_values() {
    let (library, photo, tag) = with_tag();
    let sea = value(&tag, "바다");
    library.write(|db| tags::answer(db, &[photo], tag.id, Some(sea)));
    let other = choice("경치", &["바다", "강", "모르겠음"]);
    library.write(|db| tags::update(db, tag.id, &other));
    assert_eq!(library.read(|db| tags::get(db, tag.id)).name, "경치");
    let same = library.write(|db| tags::update(db, tag.id, &other));
    assert_eq!(same.count, 0, "nothing new, so the step before stays");

    library.write(undo::undo);
    let back = library.read(|db| tags::get(db, tag.id));
    assert_eq!(
        (back.definition(), back.revision),
        (tag.definition(), tag.revision)
    );
    assert_eq!(state(&library, photo, tag.id).1, Some(sea));
}

#[test]
fn answers_to_an_older_question_stay_and_come_back() {
    let (library, photo, tag) = with_tag();
    library.ai_says(photo, tag.id, &[("바다", 0.9), ("산", 0.1)]);
    let mut other = choice("풍경", &["바다", "산", "모르겠음"]);
    other.question = "어디인가?".to_owned();
    library.write(|db| tags::update(db, tag.id, &other));
    assert_eq!(
        state(&library, photo, tag.id),
        (TagState::Auto, Some(value(&tag, "바다")), true)
    );

    other.question = "무엇인가?".to_owned();
    library.write(|db| tags::update(db, tag.id, &other));
    assert!(
        !state(&library, photo, tag.id).2,
        "the old wording is current again"
    );
}

#[test]
fn a_value_that_a_person_used_cannot_be_dropped() {
    let (library, photo, tag) = with_tag();
    let sea = value(&tag, "바다");
    library.write(|db| tags::answer(db, &[photo], tag.id, Some(sea)));
    let without_sea = choice("풍경", &["산", "강"]);
    let refused = library.store.write(|db| tags::update(db, tag.id, &without_sea));
    let error: potoa_core::AppError = refused.unwrap_err().into();
    assert_eq!(
        (error.field.as_deref(), error.detail.as_str()),
        (Some("values"), "inUse")
    );

    library.write(|db| tags::answer(db, &[photo], tag.id, None));
    library.write(|db| tags::update(db, tag.id, &without_sea));
    library.write(|db| tags::delete(db, tag.id));
    assert_eq!(library.read(tags::list).len(), 9);
}

#[test]
fn rebuilding_everything_changes_nothing() {
    let (library, photo, tag) = with_tag();
    let kind = library.tag("kind");
    library.ai_says(photo, tag.id, &[("바다", 0.5), ("산", 0.4), ("모르겠음", 0.1)]);
    library.ai_says(photo, kind.id, &[("photo", 0.9), ("document", 0.1)]);
    let before = library.read(|db| photos::tag_states(db, photo));
    library.write(|db| tags::rebuild(db, tags::Photos::All));
    assert_eq!(library.read(|db| photos::tag_states(db, photo)), before);
}

#[test]
fn a_new_built_in_tag_never_takes_the_name_of_a_tag_of_the_user() {
    let library = open();
    let names = || -> Vec<String> {
        let store = Store::open(&library.folder.path().join("potoa.db")).unwrap();
        let tags = store.read(tags::list).unwrap();
        tags.into_iter().map(|tag| tag.name).collect()
    };
    let mut expected = names();
    // As an older version left it: without the last tag, and the others one place on.
    let last = library.tag("poor");
    library.write(|db| {
        tags::delete(db, last.id)?;
        db.execute("UPDATE tag SET position = position + 1", [])?;
        tags::create(db, &choice(&last.name, &["가", "나"]))?;
        tags::create(db, &choice(&format!("{} (기본)", last.name), &["다", "라"]))
    });

    *expected.last_mut().unwrap() = format!("{} (기본) (기본)", last.name);
    expected.extend([last.name.clone(), format!("{} (기본)", last.name)]);
    assert_eq!(names(), expected);
    let places = library.read(|db| {
        Ok(
            db.query_row("SELECT count(DISTINCT position) FROM tag", [], |row| {
                row.get::<_, u32>(0)
            })?,
        )
    });
    assert_eq!(places as usize, expected.len());
    assert_eq!(names(), expected);
}
