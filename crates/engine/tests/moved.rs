//! What belongs to a photo stays with its content when files are renamed, swapped or
//! replaced: the words the app wrote into it, and what people decided.

#![allow(clippy::unwrap_used)] // Helpers outside #[test] functions.

mod library_app;

use std::fs;

use library_app::App;
use potoa_core::tag::TagState;

const SHOT: &str = "captured=2023-05-01T10:00:00";
const LATER: &str = "captured=2023-05-01T10:00:07";

/// `names[0]` gets the content of `names[1]` and so on, the last one that of the first.
fn rotate(app: &App, names: &[&str]) {
    let path = |name: &str| app.photos().join(name);
    fs::rename(path(names[0]), path("aside")).unwrap();
    for pair in names.windows(2) {
        fs::rename(path(pair[1]), path(pair[0])).unwrap();
    }
    fs::rename(path("aside"), path(names[names.len() - 1])).unwrap();
}

fn decide(app: &App, name: &str) {
    let document = app.value("kind", "document");
    let photo = app.photo_at(name);
    app.engine
        .set_tag_value(vec![photo], document.tag, Some(document.value))
        .unwrap();
}

fn is_decided(app: &App, name: &str) -> bool {
    let photo = app.engine.get_photo(app.photo_at(name)).unwrap();
    photo.tags.iter().any(|tag| tag.state == TagState::Human)
}

#[test]
fn words_follow_swapped_photos() {
    let app = App::new();
    app.file("a.jpg", "hash=a\nkeyword=바다");
    // The user wrote 바다 here.
    app.file("b.jpg", "hash=b\nkeyword=산\nkeyword=바다");
    app.file("c.jpg", "hash=c\nkeyword=강");
    app.add(&app.photos());
    app.put_written("a.jpg", &["바다"]);
    app.put_written("b.jpg", &["산"]);
    rotate(&app, &["a.jpg", "b.jpg", "c.jpg"]);
    assert_eq!(app.rescan(), 3);
    assert_eq!(app.written("a.jpg"), ["산"]);
    assert_eq!(app.written("b.jpg"), [""; 0]);
    assert_eq!(app.written("c.jpg"), ["바다"]);
}

#[test]
fn hashtags_follow_swapped_photos() {
    let app = App::new();
    app.file("a.jpg", "hash=a\ndescription=좋은 날 #바다 #여름");
    // The user wrote #바다 here.
    app.file("b.jpg", "hash=b\ndescription=#바다");
    app.add(&app.photos());
    app.put_written("a.jpg", &["#바다", "#gone"]);
    rotate(&app, &["a.jpg", "b.jpg"]);
    assert_eq!(app.rescan(), 2);
    assert_eq!(app.written("a.jpg"), [""; 0]);
    assert_eq!(app.written("b.jpg"), ["#바다"]);
}

#[test]
fn words_follow_photos_that_are_numbered_again() {
    // More than are read at once.
    const PHOTOS: usize = 50;
    let app = App::new();
    let name = |n: usize| format!("{n:02}.jpg");
    for n in 0..PHOTOS {
        // Sizes that differ: files written in the same instant look unchanged otherwise.
        let size = "x".repeat(n);
        app.file(&name(n), &format!("hash={n}\nkeyword=word {n}\n{size}"));
    }
    app.add(&app.photos());
    for n in 0..PHOTOS {
        app.put_written(&name(n), &[&format!("word {n}")]);
    }
    for n in (0..PHOTOS).rev() {
        fs::rename(app.photos().join(name(n)), app.photos().join(name(n + 1))).unwrap();
    }
    app.rescan();
    for n in 0..PHOTOS {
        assert_eq!(app.written(&name(n + 1)), [format!("word {n}")]);
    }
}

#[test]
fn words_do_not_go_to_another_photo_at_the_path() {
    let app = App::new();
    app.file("a.jpg", &format!("hash=a\n{SHOT}\nkeyword=바다"));
    app.file("b.jpg", "hash=b\nkeyword=바다");
    app.add(&app.photos());
    for name in ["a.jpg", "b.jpg"] {
        app.put_written(name, &["바다"]);
    }
    // A new photo, and one that may be an edit or not.
    app.file("a.jpg", &format!("hash=new\n{LATER}\nkeyword=바다"));
    app.file("b.jpg", "hash=unknown\nkeyword=바다");
    app.rescan();
    assert_eq!(app.written("a.jpg"), [""; 0]);
    assert_eq!(app.written("b.jpg"), [""; 0]);
}

#[test]
fn an_edited_photo_keeps_the_words_that_are_still_in_it() {
    let app = App::new();
    app.file("a.jpg", &format!("hash=a\n{SHOT}\nkeyword=바다\nkeyword=산"));
    app.add(&app.photos());
    app.put_written("a.jpg", &["바다", "산"]);
    app.file("a.jpg", &format!("hash=edited\n{SHOT}\nkeyword=바다\nkeyword=강"));
    app.rescan();
    assert_eq!(app.written("a.jpg"), ["바다"]);
}

#[test]
fn a_copy_has_no_words_of_the_app() {
    let app = App::new();
    app.file("a.jpg", "hash=a\nkeyword=바다");
    app.add(&app.photos());
    app.put_written("a.jpg", &["바다"]);
    app.file("copy.jpg", "hash=a\nkeyword=바다");
    app.rescan();
    assert_eq!(app.written("copy.jpg"), [""; 0]);
    assert_eq!(app.written("a.jpg"), ["바다"]);
}

#[test]
fn decisions_do_not_go_to_the_next_shot_of_a_burst() {
    let app = App::new();
    app.file("a.jpg", &format!("hash=a\n{SHOT}"));
    app.file("b.jpg", &format!("hash=another\n{SHOT}"));
    app.add(&app.photos());
    decide(&app, "a.jpg");
    rotate(&app, &["a.jpg", "b.jpg"]);
    app.rescan();
    assert!(is_decided(&app, "b.jpg"));
    assert!(!is_decided(&app, "a.jpg"));
    assert_eq!(app.engine.list_edit_questions().unwrap(), []);
}

#[test]
fn a_new_photo_in_place_of_a_renamed_one_is_asked_about() {
    // Whichever of the two is read first.
    for moved_to in ["0.jpg", "z.jpg"] {
        let app = App::new();
        app.file("a.jpg", &format!("hash=a\n{SHOT}"));
        app.add(&app.photos());
        decide(&app, "a.jpg");
        fs::rename(app.photos().join("a.jpg"), app.photos().join(moved_to)).unwrap();
        app.file("a.jpg", &format!("hash=new\n{SHOT}"));
        app.rescan();
        assert!(is_decided(&app, moved_to));
        assert!(!is_decided(&app, "a.jpg"), "{moved_to}");
        let questions = app.engine.list_edit_questions().unwrap();
        assert_eq!(questions.len(), 1);
        assert_eq!(questions[0].new_photo, app.photo_at("a.jpg"));
    }
}

#[test]
fn a_photo_edited_in_place_keeps_its_decisions() {
    let app = App::new();
    app.file("a.jpg", &format!("hash=a\n{SHOT}"));
    app.add(&app.photos());
    decide(&app, "a.jpg");
    app.file("a.jpg", &format!("hash=edited\n{SHOT}"));
    app.rescan();
    assert!(is_decided(&app, "a.jpg"));
    assert_eq!(app.engine.list_edit_questions().unwrap(), []);
}

#[test]
fn a_file_that_cannot_be_read_leaves_the_question_open() {
    let app = App::new();
    app.file("a.jpg", &format!("hash=a\n{SHOT}"));
    app.add(&app.photos());
    decide(&app, "a.jpg");
    app.file("a.jpg", &format!("hash=new\n{SHOT}"));
    // This may be the photo that was a.jpg.
    app.file("b.jpg", "error=fileInUse");
    app.rescan();
    assert!(!is_decided(&app, "a.jpg"));
    assert_eq!(app.engine.list_edit_questions().unwrap().len(), 1);
}
