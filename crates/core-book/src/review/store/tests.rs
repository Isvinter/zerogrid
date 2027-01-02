//! Those of accounts, of a list, of a run, of a crash, of damaged files, of a second draft
//! and of changing a book are in the parts.

mod accounts;
mod changed;
mod copied;
mod crashed;
mod damaged;
mod run;
mod steps;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::calendar::CalendarPhoto;
use crate::review::book::tests::{WIDE, sample};
use crate::review::testing::{EMMA, date, full, order, outlined};
use crate::review::{ChapterText, MapPage, MapView, Reading, ReviewKind};
use crate::store::{PHOTOS, Why};
use crate::templates::Rect;

const ANNA: Uuid = Uuid::from_u128(0xA);
const BEN: Uuid = Uuid::from_u128(0xB);
const STOPPED: ReviewStage = ReviewStage::Book(Progress::Unfinished(Why::Stopped));

/// A data folder of its own.
struct Place {
    dir: TempDir,
    reviews: Reviews,
}

impl Place {
    fn new() -> Place {
        let dir = tempfile::tempdir().unwrap();
        let reviews = Reviews::at(dir.path());
        Place { dir, reviews }
    }

    fn draft(&self, owner: Option<Uuid>) -> Uuid {
        self.reviews.create(owner, &asked(), &listed()).unwrap()
    }

    /// With all that a run leaves behind, but not finished.
    fn run(&self, owner: Option<Uuid>) -> Uuid {
        let id = self.draft(owner);
        self.reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
        self.pictures(id);
        id
    }

    fn finished(&self, owner: Option<Uuid>) -> Uuid {
        let id = self.run(owner);
        self.reviews.finish(id, &made(), Vec::new()).unwrap();
        id
    }

    /// The copies of a run, one more than the review names, and the reliefs of its map,
    /// also one too many. Each has its name for its content.
    fn pictures(&self, id: Uuid) {
        let copies = made().photos.into_keys().chain([Uuid::from_u128(99)]);
        let copies = copies.map(|photo| format!("{PHOTOS}/{photo}.jpg"));
        let reliefs = (1..=3).map(|number| format!("map-{number}.jpg"));
        for name in copies.chain(reliefs) {
            fs::write(self.of(id, &name), &name).unwrap();
        }
    }

    /// A file in the folder `reviews`.
    fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join("reviews").join(name)
    }

    fn of(&self, id: Uuid, name: &str) -> PathBuf {
        self.file(&id.to_string()).join(name)
    }

    fn ids(&self, owner: Option<Uuid>) -> Vec<Uuid> {
        let list = self.reviews.list(owner);
        list.iter().map(|entry| entry.id).collect()
    }

    /// The photos there are copies of.
    fn copies(&self, id: Uuid) -> BTreeSet<Uuid> {
        let names = names(&self.of(id, PHOTOS)).into_iter();
        names
            .map(|name| name.strip_suffix(".jpg").unwrap().parse().unwrap())
            .collect()
    }
}

fn asked() -> ReviewAsked {
    let mut order = order(ReviewKind::Outdoor);
    order.persons = vec![EMMA];
    ReviewAsked {
        order,
        tours: true,
        flights: false,
        folders: Some(vec![Uuid::from_u128(6)]),
    }
}

/// With what the user changed.
fn listed() -> StoredOutline {
    let mut outline = outlined(&full(), ReviewKind::Outdoor);
    outline.chapters[0].title = "Mit Oma am See".into();
    outline.chapters[0].own_title = true;
    outline.chapters[0].keywords = "Gegenwind, Eis am Hafen".into();
    outline.changed = true;
    StoredOutline {
        outline,
        made_from: Uuid::from_u128(77),
    }
}

/// As a run gives it: without an id, with a map, and with twelve photos to spare for its
/// first chapter and three for the second.
fn made() -> Review {
    let mut review = sample(ReviewKind::Outdoor);
    review.id = Uuid::nil();
    let view = |relief: &str| MapView {
        name: "Geheimtal".into(),
        relief: Some(relief.to_owned()),
        lines: Vec::new(),
        dots: vec![[10.0, 10.0]],
        labels: Vec::new(),
    };
    let room = Rect {
        x: 5.0,
        y: 5.0,
        w: 74.0,
        h: 70.0,
    };
    review.map = Some(MapPage {
        main: view("map-1.jpg"),
        insets: vec![(room, view("map-2.jpg"))],
        legend: None,
        elsewhere: 0,
        credit: None,
    });
    for (chapter, count) in [(0, 12), (1, 3)] {
        for at in 0..count {
            let id = review.add(WIDE);
            let photo = review.photos.get_mut(&id).unwrap();
            photo.weight = at as f32 / 100.0;
            photo.months = vec![chapter];
        }
    }
    review
}

/// What is kept of [`made`]: without the four lightest to spare of the first chapter.
fn kept() -> Review {
    let mut review = made();
    let is_light = |photo: &CalendarPhoto| photo.months == [0] && photo.weight < 0.035;
    review.photos.retain(|_, photo| !is_light(photo));
    assert_eq!(review.photos.len(), made().photos.len() - 4);
    review
}

/// With marks and a text.
fn done() -> ReviewDone {
    let mut done = ReviewDone::default();
    done.photos.marks.insert(Uuid::from_u128(1000), None);
    let away = "IMG_Emma.jpg: weg".to_owned();
    done.photos.unreadable.insert(Uuid::from_u128(1001), away);
    let text = ChapterText::Draft {
        text: "Geheimtext".into(),
        reading: Reading::default(),
    };
    done.texts.insert(Uuid::from_u128(1), text);
    done.facts.insert(Uuid::from_u128(1), Uuid::from_u128(2));
    done
}

fn retitle(list: &mut StoredOutline) -> Result<(), StoreError> {
    list.outline.chapters[0].title = "Mit Opa am Berg".into();
    Ok(())
}

fn cut(file: &Path) {
    let bytes = fs::read(file).unwrap();
    fs::write(file, &bytes[..bytes.len() / 2]).unwrap();
}

/// As a later version might write it.
fn make_newer(file: &Path) {
    fs::write(file, r#"{"version":99,"all":"else"}"#).unwrap();
}

/// The names in a folder, in order.
fn names(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap();
    let name = |entry: fs::DirEntry| entry.file_name().into_string().unwrap();
    let mut names: Vec<String> = entries.map(|entry| name(entry.unwrap())).collect();
    names.sort();
    names
}

/// All files of a folder and those in it, with what is in them.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        match path.is_dir() {
            true => all.extend(files(&path)),
            false => drop(all.insert(path.clone(), fs::read(&path).unwrap())),
        }
    }
    all
}

fn gone<T>(result: Result<T, StoreError>) -> bool {
    matches!(result, Err(StoreError::Gone))
}

fn finished_already<T>(result: Result<T, StoreError>) -> bool {
    matches!(result, Err(StoreError::Finished))
}

#[test]
fn the_newest_review_is_the_first() {
    let place = Place::new();
    let ids: Vec<Uuid> = (0..4).map(|_| place.draft(None)).collect();
    cut(&place.of(ids[1], STATE));
    let newest: Vec<Uuid> = ids.into_iter().rev().collect();
    assert_eq!(place.ids(None), newest);
}

#[test]
fn the_list_tells_what_a_review_is() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = place.draft(None);
    let entry = reviews.list(None).remove(0);
    assert_eq!((entry.id, entry.unread, &entry.cover), (id, None, &None));
    assert_eq!((entry.title.as_str(), entry.pages), ("Geheimjahr", 0));
    assert_eq!(entry.kind, Some(ReviewKind::Outdoor));
    assert_eq!(
        (entry.from, entry.to),
        (Some(date(1, 1)), Some(date(12, 31)))
    );
    let state = entry.state.unwrap();
    assert_eq!((state.asked, state.stage), (asked(), ReviewStage::Draft));
    assert!(state.created_ms > 1_700_000_000_000 && state.remarks.is_empty());

    // It is no draft any more, but there is no book yet.
    reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
    let entry = reviews.list(None).remove(0);
    assert_eq!((entry.unread, entry.cover, entry.pages), (None, None, 0));
    assert_eq!(entry.state.unwrap().stage, STOPPED);

    reviews.finish(id, &made(), Vec::new()).unwrap();
    let entry = reviews.list(None).remove(0);
    assert_eq!((entry.title.as_str(), entry.unread), ("2030", None));
    let key = review_page_key(&made(), ReviewPage::Cover);
    assert_eq!(entry.cover, Some(key));
    assert_eq!(entry.pages, made().pages().len());
    assert_eq!(entry.kind, Some(ReviewKind::Outdoor));
    assert_eq!(entry.from, Some(date(1, 1)));
    assert_eq!(entry.state.unwrap().stage, FINISHED);
}

#[test]
fn a_deleted_review_does_not_come_back() {
    let place = Place::new();
    let id = place.finished(None);
    let reviews = &place.reviews;
    let folder = reviews.folder(id);
    reviews.delete(id).unwrap();
    let all_gone = || {
        gone(reviews.keep(id, &done()))
            && gone(reviews.set_stage(id, STOPPED, Vec::new()))
            && gone(reviews.begin_again(id))
            && gone(reviews.finish(id, &made(), Vec::new()))
            && gone(reviews.change_outline(id, retitle))
            && gone(reviews.draft_of(id, &|_| true))
    };
    assert!(all_gone());
    assert!(!folder.exists());
    assert!(gone(reviews.delete(id)));
    assert!(names(&place.file("")).is_empty());
    // As if somebody had made it again.
    fs::create_dir_all(folder.join(PHOTOS)).unwrap();
    assert!(all_gone());
    assert!(reviews.list(None).is_empty());
}

#[test]
fn nothing_is_there_before_the_first_review() {
    let place = Place::new();
    assert!(place.reviews.list(None).is_empty());
    assert_eq!(place.reviews.claim(ANNA).unwrap(), 0);
    assert_eq!(place.reviews.delete_of(ANNA).unwrap(), 0);
    assert!(names(place.dir.path()).is_empty());
}

#[test]
fn reviews_that_cannot_be_looked_for_are_not_none() {
    let place = Place::new();
    // As a folder without the right to read it, but also for root.
    fs::write(place.dir.path().join("reviews"), b"x").unwrap();
    let io = |result| matches!(result, Err(StoreError::Io(_)));
    assert!(io(place.reviews.claim(ANNA)));
    assert!(io(place.reviews.delete_of(ANNA)));
    assert!(place.reviews.list(None).is_empty());
}

#[cfg(unix)]
#[test]
fn only_the_user_may_read_the_files() {
    use std::os::unix::fs::PermissionsExt;

    let place = Place::new();
    let id = place.finished(None);
    place.reviews.keep(id, &done()).unwrap();
    let draft = place.reviews.draft_of(id, &|_| true).unwrap();
    let of_both = [STATE, OUTLINE, DONE].map(|name| [(id, name), (draft, name)]);
    let of_book = [(id, REVIEW), (id, PROPOSAL)];
    for (id, name) in of_both.into_iter().flatten().chain(of_book) {
        let mode = fs::metadata(place.of(id, name)).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o600, "{name}");
    }
}

#[test]
fn what_was_asked_is_stored_by_its_names() {
    let place = Place::new();
    let id = place.draft(Some(ANNA));
    let read = |name| -> serde_json::Value {
        serde_json::from_slice(&fs::read(place.of(id, name)).unwrap()).unwrap()
    };
    let state = read(STATE);
    assert_eq!(
        (&state["version"], &state["stage"]),
        (&json!(1), &json!("Draft"))
    );
    let asked = &state["asked"];
    assert_eq!(asked["order"]["from"], "2030-01-01");
    assert_eq!(asked["order"]["kind"], "outdoor");
    assert_eq!(
        (&asked["tours"], &asked["flights"]),
        (&json!(true), &json!(false))
    );
    let outline = read(OUTLINE);
    assert_eq!(outline["version"], OUTLINE_VERSION);
    assert_eq!(outline["made_from"], Uuid::from_u128(77).to_string());
    assert_eq!(outline["outline"]["changed"], true);
}

#[test]
fn debug_shows_nothing_private() {
    let place = Place::new();
    let id = place.run(None);
    let told = vec!["IMG_Emma.jpg fehlt.".to_owned()];
    place.reviews.finish(id, &made(), told).unwrap();
    let mut entry = place.reviews.list(None).remove(0);
    // By chance they could be like what is looked for.
    entry.id = Uuid::nil();
    entry.state.as_mut().unwrap().created_ms = 0;
    let go_on = ReviewAgain::GoOn(asked(), Box::new(done()));
    let there = ReviewAgain::Made(Box::new(made()));
    let shown = format!("{entry:?} {:?} {go_on:?} {there:?}", listed());
    assert!(shown.contains("remarks: 1"), "{shown}");
    for name in [
        "ReviewEntry",
        "ReviewAsked",
        "StoredOutline",
        "GoOn",
        "Made",
    ] {
        assert!(shown.contains(name), "{name}");
    }
    let folder = Uuid::from_u128(6).to_string();
    for private in [
        "IMG",
        "Emma",
        "Oma",
        "Geheim",
        "Gegenwind",
        "Hafen",
        "2030",
        "August",
        "Rad ans",
        "Unterwegs",
        &folder,
        &EMMA.to_string(),
    ] {
        assert!(!shown.contains(private), "{private} in {shown}");
    }
}
