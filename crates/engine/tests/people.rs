//! Finding, grouping and naming faces (PRD 4.4). The angles are explained at `FakeFaces`.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod ai_app;

use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};

use potoa_core::{
    AppResult, ErrorCode,
    faces::CHILDHOOD,
    ids::{ClusterId, FaceId, PersonId, PhotoId},
    search::{PersonState, SearchQuery},
};
use potoa_engine::{
    ChangeKind,
    jobs::{JobStatus, Position, ResumeMode},
    library::PairAnswer,
    people::{FaceQuestion, FaceStage, FaceTarget, Group, NameOutcome, PairQuestion, SeenGroup},
};
use potoa_store::photos;
use potoa_testkit::FakeModels;

use ai_app::{App, add_photos};

/// One photo for each list of faces, from photo 1 on.
fn library(photos: &[&[f32]]) -> App {
    let app = App::new(photos.len() as u32, FakeModels::default());
    app.engine().set_faces_enabled(true).unwrap();
    for (index, faces) in photos.iter().enumerate() {
        app.faces.put(index as u32 + 1, faces);
    }
    app
}

fn scanned(photos: &[&[f32]]) -> App {
    let app = library(photos);
    app.scan();
    app
}

/// Three photos of somebody at 0 degrees and three at 180.
const TWO_PEOPLE: [&[f32]; 6] = [&[0.0], &[1.0], &[2.0], &[180.0], &[181.0], &[182.0]];

impl App {
    fn scan(&self) {
        self.engine().start_faces().unwrap();
        self.wait_until_idle();
    }

    fn add_photo(&self, id: u32, faces: &[f32]) {
        add_photos(&self.store, id, 1);
        self.faces.put(id, faces);
        self.scan();
    }

    /// The only face of the photo and its cluster.
    fn face(&self, photo: u32) -> (FaceId, ClusterId) {
        let faces = self.store.read(|db| photos::faces(db, PhotoId(photo))).unwrap();
        (faces[0].id, faces[0].cluster.unwrap())
    }

    fn group_of(&self, photo: u32) -> Group {
        let faces = self.store.read(|db| photos::faces(db, PhotoId(photo))).unwrap();
        match faces[0].person {
            Some(person) => Group::Person(person),
            None => Group::Cluster(faces[0].cluster.unwrap()),
        }
    }

    fn name(&self, photo: u32, name: &str) -> PersonId {
        let named = self
            .engine()
            .name_group(self.seen(&[self.group_of(photo)]).remove(0), name.to_owned());
        match named.unwrap() {
            NameOutcome::Named { person, .. } => person,
            NameOutcome::Taken { by } => panic!("taken by {by:?}"),
        }
    }

    /// As the user sees the groups now, with all their faces.
    fn seen(&self, groups: &[Group]) -> Vec<SeenGroup> {
        let see = |&group: &Group| SeenGroup {
            group,
            faces: self
                .engine()
                .get_group(group)
                .unwrap()
                .faces
                .iter()
                .map(|f| f.face)
                .collect(),
        };
        groups.iter().map(see).collect()
    }

    fn photos_in(&self, group: Group) -> Vec<u32> {
        let mut photos: Vec<_> = self
            .engine()
            .get_group(group)
            .unwrap()
            .faces
            .iter()
            .map(|f| f.photo.0)
            .collect();
        photos.sort_unstable();
        photos
    }

    /// Photos in which the person is, and those where it is a guess.
    fn found(&self, person: PersonId) -> (Vec<u32>, Vec<u32>) {
        let query = SearchQuery {
            people: vec![person],
            ..SearchQuery::default()
        };
        let in_state = |wanted: &[PersonState]| {
            (1..=self.count("SELECT count(*) FROM photo"))
                .filter(|&photo| {
                    let people = self.store.read(|db| photos::people(db, PhotoId(photo))).unwrap();
                    people
                        .iter()
                        .any(|(id, _, state)| *id == person && wanted.contains(state))
                })
                .collect::<Vec<_>>()
        };
        let sure = in_state(&[PersonState::Auto, PersonState::HumanYes]);
        assert_eq!(
            self.engine().search_photos(query).unwrap().sure_count,
            sure.len() as u32
        );
        (sure, in_state(&[PersonState::Unsure]))
    }

    /// Files of the app that contain the vector of the face, also as a leftover.
    fn files_with_face(&self, angle: f32) -> usize {
        let (y, x) = angle.to_radians().sin_cos();
        // As the model gives it.
        let vector = [(x + CHILDHOOD[0]).to_le_bytes(), (y + CHILDHOOD[1]).to_le_bytes()].concat();
        let entries = |folder: &Path| fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
        let folder = self.folder.path();
        entries(folder)
            .chain(entries(&folder.join("backups")))
            .filter(|path| path.is_file() && path.extension().is_none_or(|e| e != "db-shm"))
            .filter(|path| fs::read(path).unwrap().windows(8).any(|bytes| bytes == vector))
            .count()
    }

    fn questions(&self) -> u32 {
        let people = self.engine().get_people().unwrap();
        let to_do = self.engine().get_library_summary().unwrap().people_to_do;
        assert_eq!(to_do, people.unnamed.len() as u32 + people.questions);
        people.questions
    }

    fn answer(&self, answer: PairAnswer) {
        let question = self.engine().next_pair_question().unwrap().unwrap();
        self.engine()
            .answer_pair_question(sides_of(question), answer)
            .unwrap();
    }
}

fn sides_of(question: PairQuestion) -> [SeenGroup; 2] {
    question.sides.map(|side| SeenGroup {
        group: Group::Cluster(side.cluster),
        faces: side.faces,
    })
}

fn code<T: std::fmt::Debug>(result: AppResult<T>) -> ErrorCode {
    result.unwrap_err().code
}

#[test]
fn faces_are_found_grouped_and_named() {
    let app = library(&[&[0.0], &[1.0], &[2.0, 180.0], &[181.0], &[]]);
    let overview = app.engine().get_people().unwrap();
    assert_eq!(overview.stage, FaceStage::NotStarted);
    app.scan();
    assert!(app.events.positions().contains(&Position::Grouping));
    let overview = app.engine().get_people().unwrap();
    assert_eq!(overview.stage, FaceStage::Done);
    assert_eq!(overview.unnamed.len(), 1);
    assert_eq!(overview.unnamed[0].photos, 3);
    assert_eq!(app.questions(), 0);
    // In two photos only.
    assert_eq!(overview.hidden.len(), 1);

    let first = app.name(1, " 첫째 ");
    let overview = app.engine().get_people().unwrap();
    assert_eq!(overview.people[0].name, "첫째");
    assert_eq!(overview.people[0].photos, 3);
    assert!(overview.unnamed.is_empty());
    assert_eq!(app.found(first), (vec![1, 2, 3], vec![]));

    let again = app
        .engine()
        .name_group(app.seen(&[app.group_of(4)]).remove(0), "첫째".into())
        .unwrap();
    assert_eq!(again, NameOutcome::Taken { by: first });
    assert_eq!(app.name(1, "큰아이"), first);
    // Names end up as keywords next to those of tags.
    let taken = app
        .engine()
        .name_group(app.seen(&[app.group_of(4)]).remove(0), "바다".into())
        .unwrap_err();
    assert_eq!(
        (taken.code, taken.field.as_deref()),
        (ErrorCode::InvalidInput, Some("name"))
    );
    assert_eq!(
        code(app.engine().create_person("큰아이".into())),
        ErrorCode::InvalidInput
    );
}

#[test]
fn new_faces_never_join_a_named_person() {
    let app = scanned(&TWO_PEOPLE);
    let first = app.name(1, "첫째");
    let unnamed = app.group_of(4);
    app.add_photo(7, &[1.0]);
    app.add_photo(8, &[181.0]);
    assert_eq!(app.photos_in(Group::Person(first)), [1, 2, 3]);
    assert_eq!(app.found(first), (vec![1, 2, 3], vec![7]));
    // Groups without a name grow, and keep their id.
    assert_eq!(app.photos_in(unnamed), [4, 5, 6, 8]);

    let question = app.engine().next_pair_question().unwrap().unwrap();
    assert_eq!(question.sides[0].name.as_deref(), Some("첫째"));
    assert_eq!((question.sides[0].photos, question.sides[1].photos), (3, 1));
    assert_eq!(question.sides[0].faces.len(), 3);
    app.answer(PairAnswer::Same);
    assert_eq!(app.found(first), (vec![1, 2, 3, 7], vec![]));
    assert_eq!(app.questions(), 0);
    assert_eq!(app.engine().undo(None).unwrap().kind, ChangeKind::PairAnswer);
    assert_eq!(app.found(first), (vec![1, 2, 3], vec![7]));
    assert_eq!(app.questions(), 1);
}

#[test]
fn a_question_that_was_answered_is_not_asked_again() {
    for answer in [PairAnswer::Different, PairAnswer::Unknown] {
        let app = scanned(&[&[0.0], &[1.0], &[2.0], &[64.0], &[65.0]]);
        let first = app.name(1, "첫째");
        assert_eq!(app.found(first).1, [4, 5]);
        app.answer(answer);
        assert_eq!(app.questions(), 0);
        assert!(app.found(first).1.is_empty());
        app.add_photo(6, &[64.0]);
        assert_eq!(app.questions(), 0);
        assert_eq!(app.found(first).0, [1, 2, 3]);
    }
}

#[test]
fn different_groups_stay_apart_when_faces_come_between_them() {
    let app = scanned(&[&[0.0], &[1.0], &[64.0], &[65.0]]);
    assert_eq!(app.questions(), 1);
    app.answer(PairAnswer::Different);
    for photo in 5..10 {
        app.add_photo(photo, &[32.0]);
    }
    assert_ne!(app.group_of(1), app.group_of(3));
    assert_eq!(app.questions(), 0);
}

/// Three photos of somebody and two of somebody else, whose group then goes into others
/// while a dialog about it is open.
#[test]
fn a_group_that_changed_is_not_taken_for_the_one_that_was_seen() {
    let app = scanned(&[&[0.0], &[0.0], &[0.0], &[70.0], &[70.0]]);
    let engine = app.engine();
    let person = app.name(1, "민준");
    engine.undo(None).unwrap();
    let asked = app.seen(&[app.group_of(4), app.group_of(1)]);
    add_photos(&app.store, 6, 5);
    for photo in 6..=9 {
        app.faces.put(photo, &[35.0]);
    }
    app.faces.put(10, &[180.0]);
    app.scan();
    assert_eq!(app.group_of(4), app.group_of(1));

    let gone = &asked[..1];
    assert_ne!(app.group_of(10), gone[0].group, "a number is not used again");
    assert_eq!(code(engine.merge_groups(asked.clone(), None)), ErrorCode::Stale);
    assert_eq!(
        code(engine.name_group(gone[0].clone(), "민준".into())),
        ErrorCode::Stale
    );
    let moved = engine.move_faces(gone[0].faces.clone(), Some(gone[0].group), FaceTarget::NewGroup);
    assert_eq!(code(moved), ErrorCode::Stale);
    // The number is there, but shows somebody else.
    let other = SeenGroup {
        group: app.group_of(10),
        faces: gone[0].faces.clone(),
    };
    assert_eq!(code(engine.name_group(other, "민준".into())), ErrorCode::Stale);
    assert!(engine.get_people().unwrap().people.is_empty());

    // More faces are still the group that was seen, and a name given meanwhile is not.
    engine.name_group(asked[1].clone(), "가은".into()).unwrap();
    assert_eq!(
        code(engine.name_group(asked[1].clone(), "나은".into())),
        ErrorCode::Stale
    );
    let newer = engine.create_person("나은".into()).unwrap();
    assert_ne!(newer, person);
}

#[test]
fn a_question_whose_faces_moved_is_not_answered() {
    let app = scanned(&[&[0.0], &[1.0], &[2.0], &[63.0], &[64.0], &[65.0]]);
    let engine = app.engine();
    app.name(1, "첫째");
    let question = engine.next_pair_question().unwrap().unwrap();
    let mut sides = sides_of(question);
    sides[1].faces.push(app.face(1).0);
    for answer in [PairAnswer::Same, PairAnswer::Different, PairAnswer::Unknown] {
        let answered = engine.answer_pair_question(sides.clone(), answer);
        assert_eq!(code(answered), ErrorCode::Stale);
    }
    assert_eq!(app.questions(), 1);
}

#[test]
fn siblings_in_one_photo_are_two_people() {
    // As alike as faces can be.
    let app = scanned(&[&[0.0, 1.0], &[0.0], &[0.0, 1.0]]);
    assert_eq!(app.photos_in(app.group_of(2)).len(), 3);
    assert_eq!(app.count("SELECT count(DISTINCT cluster_id) FROM face"), 2);
    assert_eq!(app.questions(), 0);
}

#[test]
fn groups_are_merged_and_taken_apart_again() {
    let app = scanned(&TWO_PEOPLE);
    let engine = app.engine();
    // Without names.
    let (a, b) = (app.group_of(1), app.group_of(4));
    assert_eq!(engine.merge_groups(app.seen(&[a, b]), None).unwrap().count, 2);
    assert_eq!(app.group_of(1), app.group_of(4));
    // What a person joined is not grouped again.
    app.add_photo(7, &[90.0]);
    assert_eq!(app.photos_in(app.group_of(1)), [1, 2, 3, 4, 5, 6]);

    let app = scanned(&TWO_PEOPLE);
    let engine = app.engine();
    let (a, b) = (app.group_of(1), app.group_of(4));
    engine.merge_groups(app.seen(&[a, b]), None).unwrap();
    engine.undo(None).unwrap();
    assert_eq!((app.group_of(1), app.group_of(4)), (a, b));

    // With two names.
    let (first, second) = (app.name(1, "첫째"), app.name(4, "둘째"));
    let both = vec![Group::Person(first), Group::Person(second)];
    assert_eq!(
        code(engine.merge_groups(app.seen(&both), None)),
        ErrorCode::InvalidInput
    );
    assert_eq!(
        code(engine.merge_groups(app.seen(&[both[0], both[0]]), None)),
        ErrorCode::InvalidInput
    );
    engine.set_person(vec![PhotoId(2)], second, Some(true)).unwrap();
    engine.set_person(vec![PhotoId(5)], first, Some(false)).unwrap();
    engine.merge_groups(app.seen(&both), Some(first)).unwrap();
    assert_eq!(app.found(first).0, [1, 2, 3, 4, 5, 6]);
    assert_eq!(engine.get_people().unwrap().people.len(), 1);
    engine.undo(None).unwrap();
    assert_eq!(app.found(first).0, [1, 2, 3]);
    assert_eq!(app.found(second).0, [2, 4, 5, 6]);
    assert_eq!(engine.get_people().unwrap().people.len(), 2);
}

#[test]
fn moved_faces_never_come_back() {
    let app = scanned(&[&[0.0], &[1.0], &[2.0], &[3.0], &[180.0], &[181.0]]);
    let engine = app.engine();
    let first = app.name(1, "첫째");
    let face = app.face(4).0;
    let change = engine
        .move_faces(vec![face, face], Some(Group::Person(first)), FaceTarget::NewGroup)
        .unwrap();
    assert_eq!((change.kind, change.count), (ChangeKind::Split, 1));
    assert_eq!(app.found(first), (vec![1, 2, 3], vec![]));
    app.add_photo(7, &[3.0]);
    assert_eq!(app.found(first), (vec![1, 2, 3], vec![7]));
    assert_eq!(app.photos_in(app.group_of(4)), [4]);

    let app = scanned(&[&[0.0], &[1.0], &[2.0], &[3.0]]);
    let engine = app.engine();
    let first = app.name(1, "첫째");
    let face = app.face(4).0;
    let target = FaceTarget::NewPerson {
        name: "둘째".into()
    };
    engine.move_faces(vec![face], None, target).unwrap();
    let Group::Person(second) = app.group_of(4) else {
        panic!()
    };
    assert_eq!(
        (app.found(first).0, app.found(second).0),
        (vec![1, 2, 3], vec![4])
    );
    // Already there.
    let there = FaceTarget::Person { id: second };
    assert_eq!(engine.move_faces(vec![face], None, there).unwrap().count, 0);
    engine.undo(None).unwrap();
    assert_eq!(app.found(first).0, [1, 2, 3, 4]);
    assert_eq!(engine.get_people().unwrap().people.len(), 1);
    assert_eq!(app.count("SELECT count(*) FROM face_pair_answer"), 0);
    assert_eq!(app.count("SELECT count(*) FROM human_person"), 0);
}

#[test]
fn a_new_name_is_undone_and_not_the_merge_before() {
    let app = scanned(&TWO_PEOPLE);
    let engine = app.engine();
    let (first, second) = (app.name(1, "첫째"), app.name(4, "둘째"));
    let both = vec![Group::Person(first), Group::Person(second)];
    engine.merge_groups(app.seen(&both), Some(first)).unwrap();
    engine.create_person("둘째".into()).unwrap();
    assert_eq!(engine.undo(None).unwrap().kind, ChangeKind::NewPerson);
    assert_eq!(code(engine.undo(None)), ErrorCode::NotFound);
    assert_eq!(app.found(first).0.len(), 6);
    engine.remove_name(first).unwrap();
    assert_eq!(code(engine.undo(None)), ErrorCode::NotFound);
    // The merged group stays together without a name.
    app.add_photo(7, &[90.0]);
    assert_eq!(app.photos_in(app.group_of(1)), [1, 2, 3, 4, 5, 6]);
}

#[test]
fn a_name_is_taken_off_again_also_after_another_search() {
    let app = scanned(&TWO_PEOPLE);
    let engine = app.engine();
    let group = app.group_of(1);
    let person = app.name(1, "첫째");
    assert_eq!(engine.undo(None).unwrap().kind, ChangeKind::Name);
    assert_eq!(app.group_of(1), group);
    assert_eq!(engine.get_people().unwrap().people, []);
    assert_eq!(app.count("SELECT count(*) FROM photo_person"), 0);

    // The search makes the other groups again and leaves the step.
    assert_ne!(app.name(1, "첫째"), person, "a number is not used again");
    app.add_photo(7, &[1.5]);
    assert_eq!(engine.get_last_change().unwrap().unwrap().kind, ChangeKind::Name);
    engine.undo(None).unwrap();
    assert_eq!(engine.get_people().unwrap().people, []);
    assert_eq!(app.count("SELECT count(*) FROM photo_person"), 0);
    app.scan();
    assert_eq!(app.photos_in(app.group_of(1)), [1, 2, 3, 7]);
}

#[test]
fn a_search_for_faces_leaves_the_decision_before() {
    let app = library(&TWO_PEOPLE);
    let engine = app.engine();
    let date = "2020".parse().unwrap();
    let decision = engine.set_dates(vec![PhotoId(1)], date, true).unwrap();
    app.scan();
    assert_eq!(engine.get_last_change().unwrap(), Some(decision));
    assert_eq!(engine.undo(None).unwrap().kind, ChangeKind::Dates);
    assert_eq!(
        app.count("SELECT count(*) FROM photo WHERE human_date_start IS NOT NULL"),
        0
    );
    assert_eq!(app.photos_in(app.group_of(1)), [1, 2, 3], "the faces stay");
}

#[test]
fn faces_in_documents_do_not_count() {
    let app = scanned(&TWO_PEOPLE);
    let first = app.name(1, "첫째");
    let kind = |key: &str| {
        let tags = app.engine().list_tags().unwrap();
        let tag = tags
            .iter()
            .find(|tag| tag.builtin.as_deref() == Some("kind"))
            .unwrap();
        (
            tag.id,
            tag.values.iter().find(|value| value.key == key).unwrap().id,
        )
    };
    let (tag, document) = kind("document");
    let photos = [1, 4, 5].map(PhotoId).to_vec();
    app.engine()
        .set_tag_value(photos.clone(), tag, Some(document))
        .unwrap();
    assert_eq!(app.found(first).0, [2, 3]);
    let overview = app.engine().get_people().unwrap();
    assert_eq!((overview.unnamed.len(), overview.hidden[0].photos), (0, 1));
    app.engine()
        .set_tag_value(photos, tag, Some(kind("photo").1))
        .unwrap();
    assert_eq!(app.found(first).0, [1, 2, 3]);
    assert_eq!(app.engine().get_people().unwrap().unnamed[0].photos, 3);
}

#[test]
fn faces_of_other_models_are_never_compared() {
    let app = scanned(&TWO_PEOPLE);
    app.store
        .write(|db| {
            Ok(db.execute(
                "UPDATE analysis_setup SET model = 'older' WHERE purpose = 'faces'",
                [],
            )?)
        })
        .unwrap();
    add_photos(&app.store, 7, 1);
    app.faces.put(7, &[0.0]);
    app.engine().start_faces().unwrap();
    assert_eq!(app.wait_until_paused().problem, Some(ErrorCode::ModelFailed));
    assert_eq!(app.count("SELECT count(*) FROM face"), 6);

    app.engine().delete_faces(false).unwrap();
    app.engine().set_faces_enabled(true).unwrap();
    app.scan();
    assert_eq!(app.count("SELECT count(*) FROM face"), 7);
}

#[test]
fn faces_can_be_deleted_with_or_without_the_names() {
    for names_too in [false, true] {
        let app = scanned(&TWO_PEOPLE);
        let first = app.name(1, "첫째");
        app.engine()
            .set_person(vec![PhotoId(6)], first, Some(true))
            .unwrap();
        app.engine().back_up().unwrap();
        let database = app.folder.path().join("potoa.db");
        let backup = fs::read_dir(app.folder.path().join("backups"))
            .unwrap()
            .next()
            .unwrap();
        let backup = backup.unwrap().path();
        assert!(!app.engine().has_damaged_database().unwrap());
        // As after a damage and an update.
        for copy in ["potoa.db.damaged-1700000000000", "potoa.before-v2.db"] {
            fs::copy(&backup, database.with_file_name(copy)).unwrap();
        }
        assert!(app.engine().has_damaged_database().unwrap());
        assert!(app.files_with_face(1.0) >= 4);
        assert_eq!(app.engine().delete_faces(names_too).unwrap(), [""; 0]);
        assert!(!app.engine().has_damaged_database().unwrap());
        assert_eq!(app.files_with_face(1.0), 0);
        for table in ["face", "face_cluster", "face_scan", "face_question"] {
            assert_eq!(app.count(&format!("SELECT count(*) FROM {table}")), 0, "{table}");
        }
        let people = app.engine().get_people().unwrap();
        assert_eq!(people.stage, FaceStage::NotStarted);
        assert_eq!(people.people.len(), usize::from(!names_too));
        if !names_too {
            assert_eq!(app.found(first).0, [6]);
            let detail = app.engine().get_group(Group::Person(first)).unwrap();
            assert_eq!((detail.photos, detail.faces.len()), (1, 0));
        }
    }
}

/// A job of a cycle 1 library, or one whose answer was taken back.
#[test]
fn a_search_found_at_the_start_does_nothing_without_an_answer() {
    let mut app = App::new(6, FakeModels::default());
    app.store
        .write(|db| {
            db.execute(
                "INSERT INTO job (id, kind, status, scope, created_at) VALUES (1, 'faces', 'interrupted', 'null', 1)",
                [],
            )?;
            Ok(())
        })
        .unwrap();
    app.start();
    let job = app.jobs()[0].id;
    app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    app.wait_until_idle();
    assert_eq!(app.count("SELECT count(*) FROM face_scan"), 0);
}

#[test]
fn groups_show_while_the_search_goes_on() {
    let app = App::new(400, FakeModels::default());
    app.engine().set_faces_enabled(true).unwrap();
    for photo in 1..=400 {
        app.faces.put(photo, &[0.0]);
    }
    // The newer half goes first and has even numbers.
    app.faces.fail((1..=400).filter(|photo| photo % 2 == 1));
    app.engine().start_faces().unwrap();
    app.wait_until_paused();
    let unnamed = app.engine().get_people().unwrap().unnamed;
    assert_eq!(unnamed.len(), 1);
    assert!((100..=200).contains(&unnamed[0].photos));
}

#[test]
fn a_face_is_asked_about_when_somebody_was_put_into_the_photo_by_hand() {
    let app = scanned(&[&[0.0], &[1.0], &[2.0], &[90.0, 180.0]]);
    let engine = app.engine();
    let minjun = engine.create_person("민준".into()).unwrap();
    let detail = |photo| engine.get_photo(PhotoId(photo)).unwrap();
    assert_eq!(detail(1).face_question, None);
    let put_in = |photo, person| {
        engine
            .set_person(vec![PhotoId(photo)], person, Some(true))
            .unwrap()
    };
    put_in(1, minjun);
    let question = FaceQuestion {
        face: app.face(1).0,
        person: minjun,
    };
    assert_eq!(detail(1).face_question, Some(question.clone()));
    assert_eq!(
        (detail(1).faces[0].person, &detail(1).people_without_face[..]),
        (None, &[minjun][..])
    );

    // Two faces, and two names.
    put_in(4, minjun);
    assert_eq!(
        (detail(4).face_question, detail(4).people_without_face),
        (None, vec![minjun])
    );
    let first = engine.create_person("가은".into()).unwrap();
    put_in(1, first);
    assert_eq!(
        (detail(1).face_question, detail(1).people_without_face),
        (None, vec![first, minjun])
    );
    engine.undo(None).unwrap();

    let not_him = engine.answer_face_question(question.clone(), false).unwrap();
    assert_eq!((not_him.kind, not_him.count), (ChangeKind::PairAnswer, 1));
    assert_eq!(detail(1).face_question, None);
    assert_eq!(
        code(engine.answer_face_question(question.clone(), true)),
        ErrorCode::Stale
    );
    engine.undo(not_him.id).unwrap();

    let same = engine.answer_face_question(question.clone(), true).unwrap();
    let after = detail(1);
    assert_eq!((after.faces[0].person, after.face_question), (Some(minjun), None));
    assert_eq!((after.people.len(), after.people_without_face.len()), (1, 0));
    // The others that look the same are not joined, but asked about.
    assert_eq!((detail(2).faces[0].person, app.questions()), (None, 1));
    engine.undo(same.id).unwrap();
    assert_eq!(detail(1).face_question, Some(question));
    assert_eq!((app.questions(), app.face(1).1), (0, app.face(2).1));
}

/// Says of the only face of photo 1 that it is not this person, who was put in by hand.
fn deny(app: &App, person: PersonId) {
    let engine = app.engine();
    engine.set_person(vec![PhotoId(1)], person, Some(true)).unwrap();
    let question = engine.get_photo(PhotoId(1)).unwrap().face_question.unwrap();
    engine.answer_face_question(question, false).unwrap();
}

#[test]
fn a_face_that_is_not_somebody_stays_so_when_they_are_merged_and_after_undo() {
    let app = scanned(&[&[0.0]]);
    let engine = app.engine();
    let question = || engine.get_photo(PhotoId(1)).unwrap().face_question;
    let minjun = engine.create_person("민준".into()).unwrap();
    let kim = engine.create_person("김민준".into()).unwrap();
    deny(&app, minjun);
    let both = app.seen(&[Group::Person(minjun), Group::Person(kim)]);
    engine.merge_groups(both, Some(kim)).unwrap();
    let detail = engine.get_photo(PhotoId(1)).unwrap();
    assert_eq!(detail.people_without_face, [kim]);
    assert_eq!(question(), None);
    engine.undo(None).unwrap();
    assert_eq!(
        engine.get_photo(PhotoId(1)).unwrap().people_without_face,
        [minjun]
    );
    assert_eq!(question(), None);
    // Nothing was said about the other one.
    engine.replace_person(vec![PhotoId(1)], minjun, kim).unwrap();
    assert_eq!(question().unwrap().person, kim);
}

#[test]
fn a_face_that_is_not_somebody_is_not_asked_about_in_other_words() {
    // Alike enough to ask, but not to join.
    let app = scanned(&[&[0.0], &[63.0], &[64.0], &[65.0]]);
    let engine = app.engine();
    let person = app.name(2, "민준");
    assert_eq!(app.questions(), 1);
    deny(&app, person);
    assert_eq!(app.questions(), 0);
    engine.undo(None).unwrap();
    assert_eq!(app.questions(), 1);
    let question = engine.get_photo(PhotoId(1)).unwrap().face_question.unwrap();
    engine.answer_face_question(question, false).unwrap();
    app.scan();
    assert_eq!(app.questions(), 0);

    // The other way round.
    let app = scanned(&[&[0.0], &[63.0], &[64.0], &[65.0]]);
    let engine = app.engine();
    let person = app.name(2, "민준");
    app.answer(PairAnswer::Different);
    engine.set_person(vec![PhotoId(1)], person, Some(true)).unwrap();
    let question = engine.get_photo(PhotoId(1)).unwrap().face_question;
    assert_eq!(question, None);
}

/// Without optimization these faces take many seconds to compare.
#[test]
fn grouping_ends_at_once_for_a_pause_and_for_the_end_of_the_app() {
    let crowd: Vec<f32> = (0..60).map(|face| face as f32 * 6.0).collect();
    let mut app = library(&[&crowd[..]; 90]);
    let is_grouping = |app: &App| {
        let jobs = app.jobs();
        jobs.first()
            .is_some_and(|job| job.position == Some(Position::Grouping))
    };
    let job = app.engine().start_faces().unwrap();
    app.wait("the grouping", is_grouping);
    let start = Instant::now();
    app.engine().pause_job(job).unwrap();
    app.wait_until_paused();
    eprintln!("paused after {:?}", start.elapsed());
    assert!(start.elapsed() < Duration::from_secs(1));

    app.engine().resume_job(job, ResumeMode::Normal).unwrap();
    app.wait("the grouping", |app| {
        is_grouping(app) && app.jobs()[0].status == JobStatus::Running
    });
    let start = Instant::now();
    app.start();
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(app.jobs()[0].status, JobStatus::Interrupted);
}

#[test]
fn switching_faces_off_ends_the_search() {
    let app = library(&TWO_PEOPLE);
    app.engine().set_faces_enabled(false).unwrap();
    assert_eq!(code(app.engine().start_faces()), ErrorCode::InvalidInput);
    assert_eq!(app.engine().get_people().unwrap().stage, FaceStage::Off);
}

#[test]
fn a_broken_photo_is_reported_and_a_missing_one_tried_again() {
    let app = library(&TWO_PEOPLE);
    app.decoder.fail("1.jpg", ErrorCode::FileCorrupt);
    app.decoder.fail("2.jpg", ErrorCode::FileMissing);
    app.scan();
    assert_eq!(app.count("SELECT count(*) FROM face"), 4);
    let problems = app.engine().list_problem_files().unwrap();
    assert_eq!((problems.len(), problems[0].code), (1, ErrorCode::FileCorrupt));
    assert_eq!(app.count("SELECT count(*) FROM face_scan"), 5);
}

#[test]
fn a_photo_that_fails_is_only_reported_when_the_others_work() {
    let app = library(&TWO_PEOPLE);
    app.faces.fail([1, 5]);
    app.scan();
    assert_eq!(app.engine().list_problem_files().unwrap().len(), 2);
    assert_eq!(app.count("SELECT count(*) FROM face"), 4);

    let app = library(&TWO_PEOPLE);
    app.faces.fail(1..=6);
    app.engine().start_faces().unwrap();
    assert_eq!(app.wait_until_paused().problem, Some(ErrorCode::ModelFailed));
    assert!(app.engine().list_problem_files().unwrap().is_empty());
}

#[test]
fn a_paused_search_goes_on_where_it_was() {
    let app = App::new(300, FakeModels::default());
    app.engine().set_faces_enabled(true).unwrap();
    for photo in 1..=300 {
        app.faces.put(photo, &[0.0]);
    }
    let job = app.engine().start_faces().unwrap();
    app.wait("some faces", |app| app.count("SELECT count(*) FROM face") > 5);
    app.engine().pause_job(job).unwrap();
    app.wait("a pause", |app| app.jobs()[0].status == JobStatus::Paused);
    let found = app.count("SELECT count(*) FROM face");
    assert!(found < 300);
    app.engine()
        .resume_job(job, potoa_engine::jobs::ResumeMode::Normal)
        .unwrap();
    app.wait_until_idle();
    assert_eq!(app.count("SELECT count(*) FROM face"), 300);
    assert_eq!(app.count("SELECT count(*) FROM face_cluster"), 1);
}

#[test]
fn new_photos_bring_their_faces() {
    let app = scanned(&TWO_PEOPLE);
    app.finish_trial();
    add_photos(&app.store, 7, 1);
    app.faces.put(7, &[1.0]);
    app.engine().start_new_photos().unwrap();
    app.wait_until_idle();
    assert_eq!(app.count("SELECT count(*) FROM face"), 7);
}
