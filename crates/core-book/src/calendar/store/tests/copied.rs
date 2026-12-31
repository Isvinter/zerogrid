//! A second calendar out of one.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::io;

use super::steps::{changeable, copies, copy_of};
use super::*;
use crate::calendar::edit::tests::sample;
use crate::calendar::{CalendarEdit, Period};
use crate::model::Kind;
use crate::select::Judgement;

const ROOM: fn(u64) -> bool = |_| true;

/// As on a disk where a file has one name only.
fn no_links(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

fn new_title() -> String {
    "Für Oma".to_owned()
}

#[test]
fn a_copy_is_a_calendar_of_its_own() {
    for linked in [true, false] {
        let place = Place::new();
        let calendars = &place.calendars;
        let id = changeable(&place, Some(ANNA));
        let cut = CalendarEdit::NextCut { sheet: 1 };
        calendars.edit(id, cut, None).unwrap();
        let first = calendars.calendar(id).unwrap();
        let copy = match linked {
            true => calendars.copy(id, new_title(), &ROOM),
            false => calendars.copy_with(id, new_title(), &ROOM, &no_links),
        };
        let copy = copy.unwrap();
        assert_ne!(copy, id);
        assert_eq!(place.ids(Some(ANNA)), [copy, id]);
        let expected = Calendar {
            id: copy,
            title: new_title(),
            ..first.clone()
        };
        assert!(calendars.calendar(copy).unwrap() == expected);
        let proposal = calendars.proposal(id).unwrap();
        assert!(
            calendars.proposal(copy).unwrap()
                == Calendar {
                    id: copy,
                    ..proposal
                }
        );
        assert_eq!(copies(&place, copy), copies(&place, id));
        // Not the steps.
        assert!(calendars.undo(copy).unwrap().is_none());
        let (old, new) = (calendars.state(id).unwrap(), calendars.state(copy).unwrap());
        assert_eq!((new.stage, new.owner), (Progress::Finished, Some(ANNA)));
        assert!(new.asked == old.asked && new.created_ms >= old.created_ms);
        // Its period is still that of the first one.
        assert_eq!(new.counted_from_ms(), old.created_ms);
        assert!(matches!(new.asked.period, Period::Years(..)));

        // Each goes its own way, also when the other is gone.
        let below = CalendarEdit::Below("Von uns allen".to_owned());
        calendars.edit(copy, below, None).unwrap();
        assert!(calendars.calendar(id).unwrap() == first);
        calendars.undo(copy).unwrap().unwrap();
        calendars.delete(id).unwrap();
        assert!(calendars.calendar(copy).unwrap() == expected);
        for photo in expected.photos.keys() {
            let there = fs::read(copy_of(&place, copy, *photo)).unwrap();
            assert_eq!(there, photo.to_string().into_bytes());
        }
        let page = Page::Month(1);
        let back = CalendarEdit::AsProposed { page };
        let back = calendars.edit(copy, back, None).unwrap();
        assert!(back.sheets[1] == sample().sheets[1]);
        // A copy of a copy counts from the first one, too.
        let third = calendars.copy(copy, new_title(), &ROOM).unwrap();
        let third = calendars.state(third).unwrap();
        assert_eq!(third.counted_from_ms(), old.created_ms);
    }
}

#[cfg(unix)]
#[test]
fn a_copy_shares_its_photos_and_changes_none_of_them() {
    use std::os::unix::fs::MetadataExt;

    let place = Place::new();
    let id = changeable(&place, None);
    let copy = place.calendars.copy(id, new_title(), &ROOM).unwrap();
    let photo = *sample().photos.keys().next().unwrap();
    let [old, new] = [id, copy].map(|id| copy_of(&place, id, photo));
    let inode = |file: &Path| fs::metadata(file).unwrap().ino();
    assert_eq!(inode(&old), inode(&new));
    // As the copy of a photo is written, should it come again.
    let part = place.of(copy, "photos/x.part");
    fs::write(&part, "another").unwrap();
    fs::rename(&part, &new).unwrap();
    assert_eq!(fs::read(&old).unwrap(), photo.to_string().into_bytes());
}

#[test]
fn room_is_asked_for_only_if_photos_are_copied() {
    let place = Place::new();
    let calendars = &place.calendars;
    let id = changeable(&place, None);
    let asked = Cell::new(None);
    let none = |bytes| {
        asked.set(Some(bytes));
        false
    };
    calendars.copy(id, new_title(), &none).unwrap();
    assert_eq!(asked.get(), None);
    let before = names(&place.file(""));
    let refused = calendars.copy_with(id, new_title(), &none, &no_links);
    assert!(matches!(refused, Err(StoreError::NoSpace)));
    // Each of them has its id for its content here.
    let photos = sample().photos;
    let bytes = photos.keys().map(|id| id.to_string().len() as u64);
    assert_eq!(asked.get(), Some(bytes.sum()));
    // Nothing is left of it.
    assert_eq!(names(&place.file("")), before);
}

#[test]
fn what_cannot_be_copied_is_told_and_leaves_nothing() {
    let place = Place::new();
    let calendars = &place.calendars;
    assert!(gone(calendars.copy(
        place.started(None),
        new_title(),
        &ROOM
    )));
    let id = changeable(&place, None);
    // Without its proposal it is copied without.
    cut(&place.of(id, PROPOSAL));
    let copy = calendars.copy(id, new_title(), &ROOM).unwrap();
    assert!(gone(calendars.proposal(copy)));
    assert_eq!(calendars.entry(copy, None).unwrap().unread, None);
    let before = names(&place.file(""));
    fs::remove_file(copy_of(&place, id, *sample().photos.keys().last().unwrap())).unwrap();
    let lost = calendars.copy(id, new_title(), &ROOM);
    assert!(matches!(lost, Err(StoreError::Damaged)));
    cut(&place.of(id, CALENDAR));
    let damaged = calendars.copy(id, new_title(), &ROOM);
    assert!(matches!(damaged, Err(StoreError::Damaged)));
    assert_eq!(names(&place.file("")), before);
}

#[test]
fn a_copy_knows_what_was_kept_out() {
    let place = Place::new();
    let calendars = &place.calendars;
    let id = changeable(&place, None);
    let [unfit, refused, fit] = [71, 72, 73].map(Uuid::from_u128);
    let mark = |kind| Some(Judgement::new(8.0, kind));
    let done = Done {
        marks: BTreeMap::from([
            (unfit, mark(Kind::Unsuitable)),
            (refused, None),
            (fit, mark(Kind::People)),
        ]),
        title: Some("Bei Oma".to_owned()),
        ..Done::default()
    };
    calendars.keep(id, &done).unwrap();
    let copy = calendars.copy(id, new_title(), &ROOM).unwrap();
    let known = calendars.done(copy).unwrap();
    assert!(known.is_out(unfit) && known.is_out(refused) && !known.is_out(fit));
    assert_eq!(known, done.of_photos());
    // If nobody can tell, the copy says so as well.
    cut(&place.of(id, DONE));
    assert!(calendars.done(id).is_err());
    let copy = calendars.copy(id, new_title(), &ROOM).unwrap();
    assert!(calendars.done(copy).is_err());
    // Without any it is copied without.
    fs::remove_file(place.of(id, DONE)).unwrap();
    let copy = calendars.copy(id, new_title(), &ROOM).unwrap();
    assert_eq!(calendars.done(copy).unwrap(), Done::default());
}
