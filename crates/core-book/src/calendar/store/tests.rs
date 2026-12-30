//! Those of a run, and of files that are damaged or newer, are in the parts.

mod copied;
mod damaged;
mod run;
mod steps;

use std::fs;

use serde_json::json;
use tempfile::TempDir;

use super::*;
use crate::calendar::book::tests::{birthday, empty, photo};
use crate::calendar::{CalendarOrder, Cut, Holidays, Land};
use crate::store::PHOTOS;

pub(in crate::calendar) const ANNA: Uuid = Uuid::from_u128(0xA);
pub(in crate::calendar) const BEN: Uuid = Uuid::from_u128(0xB);
const STOPPED: Progress = Progress::Unfinished(Why::Stopped);

/// A data folder of its own.
pub(in crate::calendar) struct Place {
    pub dir: TempDir,
    pub calendars: Calendars,
}

impl Place {
    pub fn new() -> Place {
        let dir = tempfile::tempdir().unwrap();
        let calendars = Calendars::at(dir.path());
        Place { dir, calendars }
    }

    pub fn started(&self, owner: Option<Uuid>) -> Uuid {
        self.calendars.create(owner, &asked()).unwrap()
    }

    pub fn finished(&self, owner: Option<Uuid>) -> Uuid {
        let id = self.started(owner);
        self.calendars.finish(id, &made(), Vec::new()).unwrap();
        id
    }

    /// A file in the folder `calendars`.
    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.path().join("calendars").join(name)
    }

    fn of(&self, id: Uuid, name: &str) -> PathBuf {
        self.file(&id.to_string()).join(name)
    }

    fn ids(&self, owner: Option<Uuid>) -> Vec<Uuid> {
        let list = self.calendars.list(owner);
        list.iter().map(|entry| entry.id).collect()
    }
}

fn asked() -> Asked {
    Asked {
        order: CalendarOrder {
            first: (2028, 1),
            title: "Bei Oma".to_owned(),
            below: "Unser Jahr".to_owned(),
            persons: vec![Uuid::from_u128(5)],
            holidays: Holidays {
                land: Some(Land::Bayern),
                ..Holidays::default()
            },
        },
        period: Period::Years(2024, 2026),
        sources: Sources {
            tours: false,
            folders: Some(vec![Uuid::from_u128(6)]),
        },
    }
}

/// As a run gives it: without an id, with a photo on a page and one to spare.
fn made() -> Calendar {
    let mut calendar = empty((2028, 1));
    calendar.id = Uuid::nil();
    calendar.title = "Bei Oma".to_owned();
    calendar.put(0, Cut::One, vec![photo((400, 300), &[])]);
    calendar.add(photo((400, 300), &[]));
    calendar.own = vec![birthday(1, "Emma", (8, 21))];
    calendar
}

fn rename(calendar: &mut Calendar) -> Result<(), StoreError> {
    calendar.title = "Für Opa".to_owned();
    Ok(())
}

pub(in crate::calendar) fn cut(file: &Path) {
    let bytes = fs::read(file).unwrap();
    fs::write(file, &bytes[..bytes.len() / 2]).unwrap();
}

/// As a later version might write it.
pub(in crate::calendar) fn make_newer(file: &Path) {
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

fn gone<T>(result: Result<T, StoreError>) -> bool {
    matches!(result, Err(StoreError::Gone))
}

#[test]
fn a_calendar_belongs_to_its_account() {
    let place = Place::new();
    let id = place.finished(Some(ANNA));
    let calendars = &place.calendars;
    assert_eq!(place.ids(Some(ANNA)), [id]);
    assert!(calendars.list(Some(BEN)).is_empty() && calendars.list(None).is_empty());
    assert!(calendars.entry(id, Some(ANNA)).is_some());
    assert_eq!(calendars.entry(id, Some(BEN)), None);
    assert_eq!(calendars.entry(id, None), None);
}

#[test]
fn calendars_without_an_account_move_over_once() {
    let place = Place::new();
    let ids = [place.finished(None), place.started(None)];
    // Its state can be read, so it must not be lost from the list.
    cut(&place.of(ids[0], CALENDAR));
    place.started(Some(BEN));
    assert_eq!(place.calendars.claim(ANNA).unwrap(), 2);
    assert_eq!(place.calendars.claim(BEN).unwrap(), 0);
    assert_eq!(place.ids(Some(ANNA)), [ids[1], ids[0]]);
    assert_eq!(place.ids(Some(BEN)).len(), 1);
    let state = place.calendars.state(ids[0]).unwrap();
    assert_eq!((state.stage, state.asked), (Progress::Finished, asked()));
}

#[test]
fn removing_an_account_takes_only_its_calendars() {
    let place = Place::new();
    let mine = place.finished(Some(ANNA));
    let others = [place.finished(Some(BEN)), place.finished(None)];
    assert_eq!(place.calendars.delete_of(ANNA).unwrap(), 1);
    assert!(!place.calendars.folder(mine).exists());
    assert_eq!(place.ids(Some(BEN)), others[..1]);
    assert_eq!(place.ids(None), others[1..]);
}

#[test]
fn the_newest_calendar_is_the_first() {
    let place = Place::new();
    let ids: Vec<Uuid> = (0..4).map(|_| place.started(None)).collect();
    cut(&place.of(ids[1], STATE));
    let newest: Vec<Uuid> = ids.into_iter().rev().collect();
    assert_eq!(place.ids(None), newest);
}

#[test]
fn the_list_tells_what_a_calendar_is() {
    let place = Place::new();
    let id = place.started(None);
    let entry = place.calendars.list(None).remove(0);
    assert_eq!((entry.id, entry.unread, entry.cover), (id, None, None));
    assert_eq!(entry.title, "Bei Oma");
    let state = entry.state.unwrap();
    assert_eq!((state.asked, state.stage), (asked(), STOPPED));
    assert!(state.created_ms > 1_700_000_000_000);

    let calendars = &place.calendars;
    calendars.finish(id, &made(), Vec::new()).unwrap();
    calendars.change(id, rename).unwrap();
    let entry = calendars.list(None).remove(0);
    assert_eq!((entry.title.as_str(), entry.unread), ("Für Opa", None));
    let key = page_key(&calendars.calendar(id).unwrap(), Page::Cover);
    assert_eq!(entry.cover, Some(key));
    assert_eq!(entry.state.unwrap().stage, Progress::Finished);
}

#[test]
fn books_and_calendars_do_not_see_each_other() {
    let place = Place::new();
    let books = crate::Store::at(place.dir.path());
    let order = crate::Order {
        tours: Vec::new(),
        other_days: false,
        amount: crate::Amount::Normal,
        title: None,
    };
    let book = books
        .create(None, order, &crate::Source::default())
        .unwrap();
    let calendar = place.finished(None);
    assert_eq!(place.ids(None), [calendar]);
    let listed: Vec<Uuid> = books.list(None).iter().map(|entry| entry.id).collect();
    assert_eq!(listed, [book]);
    assert!(gone(books.state(calendar)) && gone(place.calendars.state(book)));
    assert!(gone(books.delete(calendar)) && gone(place.calendars.delete(book)));

    // Each takes over and removes only its own.
    assert_eq!(books.claim(ANNA).unwrap(), 1);
    assert_eq!(place.ids(None), [calendar]);
    assert_eq!(place.calendars.claim(ANNA).unwrap(), 1);
    assert_eq!(books.delete_of(ANNA).unwrap(), 1);
    assert_eq!(place.ids(Some(ANNA)), [calendar]);
}

#[test]
fn a_deleted_calendar_does_not_come_back() {
    let place = Place::new();
    let id = place.finished(None);
    let calendars = &place.calendars;
    let folder = calendars.folder(id);
    calendars.delete(id).unwrap();
    let all_gone = || {
        gone(calendars.keep(id, &Done::default()))
            && gone(calendars.set_stage(id, STOPPED, Vec::new()))
            && gone(calendars.begin_again(id))
            && gone(calendars.finish(id, &made(), Vec::new()))
            && gone(calendars.change(id, rename))
    };
    assert!(all_gone());
    assert!(!folder.exists());
    assert!(gone(calendars.delete(id)));
    assert!(names(&place.file("")).is_empty());
    // As if somebody had made it again.
    fs::create_dir_all(folder.join(PHOTOS)).unwrap();
    assert!(all_gone());
    assert!(calendars.list(None).is_empty());
}

#[test]
fn nothing_is_there_before_the_first_calendar() {
    let place = Place::new();
    assert!(place.calendars.list(None).is_empty());
    assert_eq!(place.calendars.claim(ANNA).unwrap(), 0);
    assert_eq!(place.calendars.delete_of(ANNA).unwrap(), 0);
    assert!(names(place.dir.path()).is_empty());
}

#[test]
fn calendars_that_cannot_be_looked_for_are_not_none() {
    let place = Place::new();
    // As a folder without the right to read it, but also for root.
    fs::write(place.dir.path().join("calendars"), b"x").unwrap();
    let io = |result| matches!(result, Err(StoreError::Io(_)));
    assert!(io(place.calendars.claim(ANNA)));
    assert!(io(place.calendars.delete_of(ANNA)));
    assert!(place.calendars.list(None).is_empty());
}

#[cfg(unix)]
#[test]
fn only_the_user_may_read_the_files() {
    use std::os::unix::fs::PermissionsExt;

    let place = Place::new();
    let id = place.finished(None);
    place.calendars.keep(id, &Done::default()).unwrap();
    for name in [STATE, DONE, CALENDAR, PROPOSAL] {
        let mode = fs::metadata(place.of(id, name)).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o600, "{name}");
    }
}

#[test]
fn what_was_asked_is_stored_by_its_names() {
    let stored = serde_json::to_value(asked()).unwrap();
    assert_eq!(stored["period"], json!({ "years": [2024, 2026] }));
    assert_eq!(stored["order"]["holidays"]["land"], "bayern");
    assert_eq!(serde_json::from_value::<Asked>(stored).unwrap(), asked());
    assert_eq!(
        serde_json::to_value([Period::Months(12), Period::All]).unwrap(),
        json!([{ "months": 12 }, "all"])
    );
    // As one might have written it that did not know them yet.
    let mut old = serde_json::to_value(asked()).unwrap();
    old.as_object_mut().unwrap().remove("period");
    old["sources"] = json!({});
    let read: Asked = serde_json::from_value(old).unwrap();
    assert_eq!(read.period, Period::Months(12));
    assert!(read.sources.tours && read.sources.folders.is_none());
}

#[test]
fn debug_shows_nothing_private() {
    let place = Place::new();
    let id = place.started(None);
    let told = vec!["IMG_Emma.jpg fehlt.".to_owned()];
    place.calendars.finish(id, &made(), told).unwrap();
    let mut done = Done::default();
    let why = "IMG_Emma.jpg: it cannot be decoded".to_owned();
    done.unreadable.insert(Uuid::from_u128(1), why);
    let again = Again::GoOn(asked(), Box::new(done));
    let shown = format!("{:?} {again:?}", place.calendars.list(None));
    assert!(shown.contains("remarks: 1"), "{shown}");
    assert!(shown.contains("GoOn"));
    assert!(shown.contains("CalendarEntry") && shown.contains("Asked"));
    let folder = Uuid::from_u128(6).to_string();
    for private in [
        "IMG",
        "Emma",
        "Oma",
        "Unser Jahr",
        "2024",
        "2026",
        folder.as_str(),
    ] {
        assert!(!shown.contains(private), "{private} in {shown}");
    }
}
