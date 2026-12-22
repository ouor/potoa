//! What `undo` takes back after everything a person can do: that, nothing, or the decision
//! before when it was none. Never silently an older decision (see library.md).

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod library_app;

use library_app::App;
use potoa_core::{
    ErrorCode,
    criteria::{TagDefinition, ValueDefinition},
    ids::{PersonId, PhotoId},
    tag::{Strictness, TagKind, TagScope},
};
use potoa_engine::{
    Change, ChangeKind,
    people::{Group, NameOutcome, SeenGroup},
    tags::Tag,
};

const PHOTO: PhotoId = PhotoId(1);

fn app() -> (App, PersonId) {
    let app = App::new();
    app.many(3);
    let person = app.person("첫째", &[], "human");
    (app, person)
}

fn tag(app: &App, key: &str) -> Tag {
    let tags = app.engine.list_tags().unwrap();
    tags.into_iter()
        .find(|tag| tag.builtin.as_deref() == Some(key))
        .unwrap()
}

fn definition(name: &str, question: &str) -> TagDefinition {
    TagDefinition {
        name: name.into(),
        kind: TagKind::YesNo,
        scope: TagScope::Everything,
        question: question.into(),
        values: vec![],
    }
}

/// The decision that must not disappear unnoticed.
fn decide(app: &App) -> Change {
    let date = "2020".parse().unwrap();
    app.engine.set_dates(vec![PHOTO], date, true).unwrap()
}

fn date_is_decided(app: &App) -> bool {
    let date = app.engine.get_photo(PHOTO).unwrap().date.unwrap();
    date.value.to_string() == "2020"
}

#[test]
fn settings_of_tags_are_undone_instead_of_the_decision_before() {
    type Step = fn(&App) -> Change;
    let steps: [(ChangeKind, Step); 3] = [
        (ChangeKind::TagEnabled, |app| {
            let tag = tag(app, "venue");
            app.engine.set_tag_enabled(tag.id, !tag.enabled).unwrap()
        }),
        (ChangeKind::Strictness, |app| {
            let tag = tag(app, "kind");
            app.engine.set_strictness(tag.id, Strictness::Strict).unwrap()
        }),
        (ChangeKind::Question, |app| {
            let tag = tag(app, "venue");
            app.engine.reset_tag(tag.id).unwrap()
        }),
    ];
    for (kind, step) in steps {
        let (app, _) = app();
        // For the reset.
        let venue = tag(&app, "venue");
        let values = venue.values.iter().map(|value| ValueDefinition {
            label: value.label.clone(),
            criterion: value.criterion.clone(),
        });
        let other_words = TagDefinition {
            name: venue.name.clone(),
            kind: venue.kind,
            scope: venue.scope,
            question: "어떤 곳인가?".into(),
            values: values.collect(),
        };
        app.engine.update_tag(venue.id, other_words).unwrap();
        decide(&app);
        let before = app.engine.list_tags().unwrap();

        let change = step(&app);
        assert_eq!((change.kind, change.count), (kind, 1));
        assert_eq!(app.engine.get_last_change().unwrap(), Some(change));
        assert_ne!(app.engine.list_tags().unwrap(), before);
        assert_eq!(app.engine.undo(None).unwrap().kind, kind);
        assert_eq!(app.engine.list_tags().unwrap(), before, "{kind:?}");
        assert!(date_is_decided(&app), "{kind:?}");
        assert!(app.engine.undo(None).is_err(), "one step");
    }
}

#[test]
fn settings_that_were_like_that_are_no_step() {
    let (app, _) = app();
    let decision = decide(&app);
    let tag = tag(&app, "kind");
    let nothing = [
        app.engine.set_tag_enabled(tag.id, true).unwrap(),
        app.engine.set_strictness(tag.id, tag.strictness).unwrap(),
        app.engine.reset_tag(tag.id).unwrap(),
    ];
    assert!(nothing.iter().all(|change| change.count == 0));
    assert_eq!(app.engine.get_last_change().unwrap(), Some(decision));
}

fn names(app: &App) -> Vec<String> {
    let people = app.engine.get_people().unwrap().people;
    people.into_iter().map(|person| person.name).collect()
}

fn about(name: &str) -> Option<String> {
    Some(name.to_owned())
}

/// Without faces.
fn seen(person: PersonId) -> SeenGroup {
    SeenGroup {
        group: Group::Person(person),
        faces: vec![],
    }
}

#[test]
fn names_and_new_people_are_undone() {
    let (app, person) = app();
    decide(&app);
    let renamed = app.engine.name_group(seen(person), "둘째".into()).unwrap();
    let NameOutcome::Named { change, .. } = renamed else {
        panic!()
    };
    assert_eq!((change.kind, change.about), (ChangeKind::Name, about("둘째")));
    let same = app.engine.name_group(seen(person), "둘째".into()).unwrap();
    assert!(matches!(same, NameOutcome::Named { change, .. } if change.count == 0));
    assert_eq!(app.engine.undo(None).unwrap().about, about("둘째"));
    assert_eq!(names(&app), ["첫째"]);
    assert!(
        app.engine.undo(None).is_err() && date_is_decided(&app),
        "one step"
    );

    app.engine.create_person("셋째".into()).unwrap();
    assert_eq!(names(&app).len(), 2);
    let undone = app.engine.undo(None).unwrap();
    assert_eq!(
        (undone.kind, undone.about),
        (ChangeKind::NewPerson, about("셋째"))
    );
    assert_eq!(names(&app), ["첫째"]);
    assert!(
        app.engine.undo(None).is_err() && date_is_decided(&app),
        "one step"
    );
}

#[test]
fn a_new_person_goes_together_with_the_photos() {
    let (app, first) = app();
    let third = app.engine.create_person("셋째".into()).unwrap();
    let photos = vec![PhotoId(1), PhotoId(2)];
    app.engine.set_person(photos.clone(), third, Some(true)).unwrap();
    let undone = app.engine.undo(None).unwrap();
    assert_eq!((undone.kind, undone.count), (ChangeKind::People, 2));
    assert_eq!(undone.about, about("셋째"));
    assert_eq!(names(&app), ["첫째"]);
    assert_eq!(app.engine.get_photo(PHOTO).unwrap().people, []);

    // Not when somebody else was put in, or later.
    let third = app.engine.create_person("셋째".into()).unwrap();
    app.engine.set_person(photos.clone(), first, Some(true)).unwrap();
    app.engine.undo(None).unwrap();
    assert_eq!(names(&app).len(), 2);
    app.engine.set_person(photos, third, Some(true)).unwrap();
    app.engine.undo(None).unwrap();
    assert_eq!(names(&app).len(), 2);
}

#[test]
fn an_old_button_does_not_undo_a_newer_step() {
    let (app, person) = app();
    let stale = |change: &Change| app.engine.undo(change.id).unwrap_err().code == ErrorCode::Stale;
    let old = decide(&app);
    let new = app.engine.set_person(vec![PHOTO], person, Some(true)).unwrap();
    assert!(old.id.is_some() && stale(&old));
    assert_eq!(app.engine.undo(new.id).unwrap(), new);
    assert!(stale(&new), "only once");

    // Also when nothing is left, and when the next step comes after that.
    let old = app.engine.set_person(vec![PHOTO], person, Some(true)).unwrap();
    app.engine.remove_name(person).unwrap();
    assert!(stale(&old));
    app.engine.create_person("둘째".into()).unwrap();
    assert!(stale(&old));
    assert_eq!(names(&app), ["둘째"]);
}

#[test]
fn a_change_says_what_it_was_about() {
    let (app, person) = app();
    let kind = tag(&app, "kind");
    let value = Some(kind.values[0].id);
    let change = app.engine.set_tag_value(vec![PHOTO], kind.id, value).unwrap();
    assert_eq!(change.about, Some(kind.name));
    let change = app.engine.set_person(vec![PHOTO], person, Some(true)).unwrap();
    assert_eq!(change.about, about("첫째"));
    assert_eq!(decide(&app).about, None);
}

#[test]
fn a_decision_for_good_leaves_nothing_to_undo() {
    type Step = fn(&App, PersonId);
    let steps: [(&str, Step); 4] = [
        ("create a tag", |app, _| {
            app.engine.create_tag(definition("컵", "컵인가?")).unwrap();
        }),
        ("remove a name", |app, person| {
            app.engine.remove_name(person).unwrap()
        }),
        ("delete faces", |app, _| {
            app.engine.delete_faces(false).unwrap();
        }),
        ("add and remove a folder", |app, _| {
            app.add(&app.photos());
            assert_eq!(app.engine.get_last_change().unwrap(), None);
            decide(app);
            let folder = app.engine.list_folders().unwrap()[0].id;
            app.engine.remove_folder(folder).unwrap();
        }),
    ];
    for (what, step) in steps {
        let (app, person) = app();
        decide(&app);
        step(&app, person);
        assert_eq!(app.engine.get_last_change().unwrap(), None, "{what}");
        assert!(app.engine.undo(None).is_err(), "{what}");
        assert!(date_is_decided(&app), "{what}");
    }

    let (app, _) = app();
    let cup = app.engine.create_tag(definition("컵", "컵인가?")).unwrap().id;
    decide(&app);
    app.engine.delete_tag(cup).unwrap();
    assert_eq!(app.engine.get_last_change().unwrap(), None);
}

#[test]
fn what_is_no_decision_about_the_library_leaves_the_last_one() {
    let (app, person) = app();
    let decision = decide(&app);
    app.engine.rescan().unwrap();
    app.settle();
    app.engine.retry_problem_files(vec![]).unwrap();
    app.settle();
    app.engine.list_review_groups().unwrap();
    app.engine.cancel_downloads().unwrap();
    app.engine.keep_unfinished_tag(None).unwrap();
    let settings = app.engine.get_settings().unwrap();
    app.engine.update_settings(settings).unwrap();
    // Somebody has that name: the user is asked first.
    let second = app.person("둘째", &[], "human");
    let asked = app.engine.name_group(seen(second), "첫째".into());
    assert_eq!(asked.unwrap(), NameOutcome::Taken { by: person });
    app.engine.set_person(vec![PHOTO], person, None).unwrap();
    assert_eq!(app.engine.get_last_change().unwrap(), Some(decision));
    app.engine.undo(None).unwrap();
    assert!(!date_is_decided(&app));
}
