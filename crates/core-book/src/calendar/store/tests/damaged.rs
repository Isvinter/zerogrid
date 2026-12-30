//! Files that cannot be read, and what a crash left.

use std::fs::File;
use std::time::SystemTime;

use super::*;
use crate::folders::{AWAY, NEW, PART_AGE};

#[test]
fn a_damaged_calendar_is_listed_and_left_alone() {
    for (spoil, newer) in [(cut as fn(&Path), false), (make_newer, true)] {
        let place = Place::new();
        place.finished(None);
        let id = place.finished(None);
        let file = place.of(id, CALENDAR);
        spoil(&file);
        let before = fs::read(&file).unwrap();
        let refused = |result: Result<(), StoreError>| match result {
            Err(StoreError::Newer) => newer,
            Err(StoreError::Damaged) => !newer,
            _ => false,
        };
        let calendars = &place.calendars;
        assert!(refused(calendars.calendar(id).map(drop)));
        assert!(refused(calendars.change(id, rename)));
        assert!(refused(calendars.finish(id, &made(), Vec::new())));
        // Nor by a run that was not over.
        calendars.set_stage(id, STOPPED, Vec::new()).unwrap();
        assert!(refused(calendars.begin_again(id).map(drop)));
        assert!(refused(calendars.finish(id, &made(), Vec::new())));
        assert_eq!(fs::read(&file).unwrap(), before);

        let list = calendars.list(None);
        assert_eq!(list.len(), 2);
        let why = match newer {
            true => Unread::Newer,
            false => Unread::Damaged,
        };
        assert_eq!((list[0].id, list[0].unread), (id, Some(why)));
        assert!(list[0].state.is_some() && list[1].unread.is_none());
        assert!(calendars.list(Some(ANNA)).is_empty());
    }
}

#[test]
fn a_damaged_proposal_is_left_alone_and_does_not_matter_to_the_calendar() {
    for spoil in [cut as fn(&Path), make_newer] {
        let place = Place::new();
        let id = place.finished(None);
        let file = place.of(id, PROPOSAL);
        spoil(&file);
        let before = fs::read(&file).unwrap();
        let calendars = &place.calendars;
        assert!(calendars.proposal(id).is_err());
        calendars.change(id, rename).unwrap();
        assert_eq!(calendars.list(None)[0].unread, None);
        // Without the calendar it is all there is.
        fs::remove_file(place.of(id, CALENDAR)).unwrap();
        calendars.set_stage(id, STOPPED, Vec::new()).unwrap();
        assert!(calendars.finish(id, &made(), Vec::new()).is_err());
        assert_eq!(fs::read(&file).unwrap(), before);
    }
}

#[test]
fn a_calendar_that_lost_its_pages_is_damaged() {
    let place = Place::new();
    let id = place.finished(None);
    fs::remove_file(place.of(id, CALENDAR)).unwrap();
    assert_eq!(place.calendars.list(None)[0].unread, Some(Unread::Damaged));
}

#[test]
fn a_calendar_of_nobody_known_is_shown_to_all_and_left_alone() {
    let lose = |file: &Path| fs::remove_file(file).unwrap();
    for (spoil, why) in [
        (cut as fn(&Path), Unread::Damaged),
        (make_newer, Unread::Newer),
        (lose, Unread::Damaged),
    ] {
        let place = Place::new();
        let id = place.finished(Some(ANNA));
        spoil(&place.of(id, STATE));
        let folder = place.calendars.folder(id);
        let files = || {
            let names = names(&folder).into_iter().filter(|name| name != PHOTOS);
            let read = |name: String| (fs::read(folder.join(&name)).unwrap(), name);
            names.map(read).collect::<Vec<_>>()
        };
        let before = files();
        let calendars = &place.calendars;
        for owner in [None, Some(ANNA), Some(BEN)] {
            let list = calendars.list(owner);
            assert_eq!(list.len(), 1);
            assert_eq!((&list[0].state, list[0].unread), (&None, Some(why)));
            // Nothing that is somebody else's.
            assert_eq!((list[0].title.as_str(), &list[0].cover), ("", &None));
        }
        assert_eq!(calendars.claim(BEN).unwrap(), 0);
        assert_eq!(calendars.delete_of(ANNA).unwrap(), 0);
        assert!(calendars.keep(id, &Done::default()).is_err());
        assert!(calendars.set_stage(id, STOPPED, Vec::new()).is_err());
        assert!(calendars.finish(id, &made(), Vec::new()).is_err());
        assert!(calendars.change(id, rename).is_err());
        assert_eq!(files(), before);
        // Only if the user wants it.
        calendars.delete(id).unwrap();
        assert!(calendars.list(None).is_empty());
    }
}

#[test]
fn what_was_being_written_never_counts() {
    let place = Place::new();
    let id = place.finished(None);
    // Of a crash long ago, and one that another program writes now.
    let left = [
        place.of(id, "calendar.1.part"),
        place.of(id, "photos/a.1.part"),
        place.file("preset.1.part"),
    ];
    let fresh = place.of(id, "state.2.part");
    for part in left.iter().chain([&fresh]) {
        fs::write(part, b"{\"version\":").unwrap();
    }
    for part in &left {
        let file = File::options().write(true).open(part).unwrap();
        file.set_modified(SystemTime::now() - 2 * PART_AGE).unwrap();
    }
    place.calendars.change(id, rename).unwrap();
    assert_eq!(place.calendars.calendar(id).unwrap().title, "Für Opa");
    let own = format!(".{}.part", std::process::id());
    let names = names(&place.calendars.folder(id));
    assert!(names.iter().all(|name| !name.contains(&own)));
    Calendars::at(place.dir.path());
    assert!(left.iter().all(|part| !part.exists()) && fresh.exists());
}

#[test]
fn leftovers_are_cleared_away_and_nothing_else() {
    let place = Place::new();
    let id = place.started(None);
    let half = [NEW, AWAY].map(|before| format!("{before}{id}"));
    for name in half.iter().map(String::as_str).chain(["Eigenes"]) {
        fs::create_dir(place.file(name)).unwrap();
        fs::write(place.file(name).join("x"), b"x").unwrap();
    }
    let calendars = Calendars::at(place.dir.path());
    let mut left = [id.to_string(), "Eigenes".to_owned()];
    left.sort();
    assert_eq!(names(&place.file("")), left);
    assert_eq!(calendars.list(None).len(), 1);
}
