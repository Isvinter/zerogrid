//! Changes that are stored, and how they are taken back.

mod added;
mod broken;

use std::collections::BTreeSet;

use super::*;
use crate::calendar::edit::tests::random::{Dice, check};
use crate::calendar::edit::tests::{as_seen, sample};
use crate::calendar::store::added::Part;
use crate::calendar::{CalendarEdit, CalendarEditError, CalendarPhoto, FoundPhoto, NewPhoto};
use crate::picture::Crop;
use crate::picture::tests::needs_ffmpeg;

/// A calendar of [`sample`] with its copies.
pub(super) fn changeable(place: &Place, owner: Option<Uuid>) -> Uuid {
    let id = place.started(owner);
    for photo in sample().photos.keys() {
        fs::write(copy_of(place, id, *photo), photo.to_string()).unwrap();
    }
    place.calendars.finish(id, &sample(), Vec::new()).unwrap();
    id
}

pub(super) fn copy_of(place: &Place, id: Uuid, photo: Uuid) -> PathBuf {
    place.of(id, PHOTOS).join(format!("{photo}.jpg"))
}

/// The ids of the copies there are.
pub(super) fn copies(place: &Place, id: Uuid) -> BTreeSet<Uuid> {
    let names = names(&place.of(id, PHOTOS)).into_iter();
    names
        .map(|name| name.strip_suffix(".jpg").unwrap().parse().unwrap())
        .collect()
}

/// One that was found, with its copy as a run of it leaves it.
fn found(place: &Place, id: Uuid, number: u128) -> NewPhoto {
    let photo = Uuid::from_u128(number);
    found_as(place, id, photo, &photo.to_string())
}

/// With a copy like that of other photos.
fn found_as(place: &Place, id: Uuid, photo: Uuid, content: &str) -> NewPhoto {
    let name = format!("{photo}.{}.part", Uuid::now_v7());
    let copy = Part(place.of(id, PHOTOS).join(name));
    fs::write(&copy.0, content).unwrap();
    let known = CalendarPhoto {
        months: Vec::new(),
        ..crate::calendar::book::tests::photo((400, 300), &[])
    };
    NewPhoto {
        id: photo,
        also: Vec::new(),
        photo: known,
        copy,
    }
}

fn put(sheet: usize, with: Uuid) -> CalendarEdit {
    CalendarEdit::Photo {
        sheet,
        field: 0,
        with,
        seen: None,
    }
}

fn title(text: impl ToString) -> CalendarEdit {
    CalendarEdit::Title(text.to_string())
}

impl Place {
    fn now(&self, id: Uuid) -> Calendar {
        self.calendars.calendar(id).unwrap()
    }

    fn edit(&self, id: Uuid, edit: CalendarEdit) -> Calendar {
        self.send(id, edit, None).unwrap()
    }

    /// As a page does that shows the calendar as it is.
    fn send(
        &self,
        id: Uuid,
        edit: CalendarEdit,
        new: Option<NewPhoto>,
    ) -> Result<Calendar, StoreError> {
        let calendar = self.calendars.calendar(id)?;
        self.calendars.edit(id, as_seen(&calendar, edit), new)
    }

    /// Puts a found photo on a sheet.
    fn bring(&self, id: Uuid, sheet: usize, number: u128) -> Uuid {
        let new = found(self, id, number);
        let photo = new.id;
        self.send(id, put(sheet, photo), Some(new)).unwrap();
        photo
    }

    fn can_undo(&self, id: Uuid) -> bool {
        self.calendars.can_undo(id, &self.now(id))
    }

    /// The step files, the oldest first.
    fn steps(&self, id: Uuid) -> Vec<PathBuf> {
        let numbers = self.calendars.steps(id).unwrap().into_iter();
        numbers
            .map(|number| self.of(id, &format!("step-{number}.json")))
            .collect()
    }

    /// Every photo of the calendar has its copy.
    fn check(&self, id: Uuid) {
        let now = self.now(id);
        check(&now, &self.calendars.proposal(id).unwrap());
        let copies = copies(self, id);
        assert!(now.photos.keys().all(|photo| copies.contains(photo)));
    }
}

#[test]
fn whatever_was_done_goes_back_one_by_one() {
    let place = Place::new();
    for seed in 0..25 {
        let id = changeable(&place, None);
        let mut dice = Dice::new(1000 + seed);
        let first = place.now(id);
        let mut before = Vec::new();
        for step in 0..20 {
            let now = place.now(id);
            let new = (dice.below(4) == 0).then(|| found(&place, id, 5000 + dice.below(3) as u128));
            let edit = match &new {
                Some(new) => as_seen(&now, put(dice.below(3), new.id)),
                None => dice.edit(&now),
            };
            match place.calendars.edit(id, edit, new) {
                Ok(changed) => assert!(changed == place.now(id)),
                Err(StoreError::CalendarEdit(_)) => assert!(now == place.now(id)),
                Err(error) => panic!("{error}"),
            }
            place.check(id);
            if now != place.now(id) {
                before.push(now);
            }
            // At times one goes back in between.
            if step % 7 == 6 {
                let back = place.calendars.undo(id).unwrap();
                assert!(back == before.pop());
                place.check(id);
            }
        }
        while let Some(expected) = before.pop() {
            assert!(place.can_undo(id));
            // As after a restart.
            let calendars = Calendars::at(place.dir.path());
            assert!(calendars.undo(id).unwrap().unwrap() == expected);
            assert!(place.now(id) == expected);
            place.check(id);
        }
        assert!(place.now(id) == first && !place.can_undo(id));
        assert!(place.calendars.undo(id).unwrap().is_none());
        // Nothing of all that is left.
        assert_eq!(copies(&place, id), first.photos.into_keys().collect());
        assert!(place.steps(id).is_empty());
    }
}

#[test]
fn a_change_that_changes_nothing_makes_no_step() {
    let place = Place::new();
    let id = changeable(&place, None);
    let now = place.now(id);
    let there = now.sheets[1].photos[0].unwrap();
    place.edit(id, title(&now.title));
    place.edit(id, put(1, there));
    place.edit(id, CalendarEdit::Count { sheet: 1, count: 2 });
    place.calendars.change(id, |_| Ok(())).unwrap();
    assert!(!place.can_undo(id) && place.steps(id).is_empty());
    assert!(matches!(
        place
            .calendars
            .edit(id, CalendarEdit::NextCut { sheet: 0 }, None),
        Err(StoreError::CalendarEdit(CalendarEditError::NoOther))
    ));
    assert!(place.steps(id).is_empty() && place.now(id) == now);
}

#[test]
fn days_and_all_else_go_back_in_their_order() {
    let place = Place::new();
    let id = changeable(&place, None);
    let first = place.now(id);
    let list = [birthday(1, "Emma", (8, 21))];
    let days = |calendar: &mut Calendar| {
        calendar.take_days(&list);
        Ok(())
    };
    place.calendars.change(id, days).unwrap();
    place.edit(id, title("Für Oma"));
    let hide = |calendar: &mut Calendar| {
        calendar.hidden.insert(list[0].id);
        calendar.holidays = Holidays::default();
        Ok(())
    };
    place.calendars.change(id, hide).unwrap();
    let undo = || place.calendars.undo(id).unwrap().unwrap();
    let back = undo();
    assert!(back.hidden.is_empty() && back.holidays == first.holidays);
    assert_eq!(back.title, "Für Oma");
    assert_eq!(undo().own.len(), 1);
    assert!(undo() == first);
}

#[test]
fn only_the_last_fifty_are_kept_and_copies_as_long_as_one_needs_them() {
    let place = Place::new();
    let id = changeable(&place, None);
    let photo = place.bring(id, 0, 5000);
    let other = sample().sheets[0].photos[0].unwrap();
    // The step before this one names it, the calendar does not any more.
    place.edit(id, put(0, other));
    assert!(!place.now(id).photos.contains_key(&photo));
    for number in 0..49 {
        assert!(copy_of(&place, id, photo).exists(), "{number}");
        place.edit(id, title(number));
    }
    assert_eq!(place.steps(id).len(), 50);
    assert!(copy_of(&place, id, photo).exists());
    place.edit(id, title("one more"));
    assert_eq!(place.steps(id).len(), 50);
    assert!(!copy_of(&place, id, photo).exists());
    let mut back = 0;
    while place.calendars.undo(id).unwrap().is_some() {
        place.check(id);
        back += 1;
    }
    assert_eq!(back, 50);
    assert_eq!(place.now(id).title, sample().title);
}

#[test]
fn what_was_proposed_keeps_its_copies() {
    let place = Place::new();
    let id = changeable(&place, None);
    let spare = sample()
        .photos
        .into_iter()
        .find(|(id, _)| sample().place_of(*id).is_none());
    let (spare, _) = spare.unwrap();
    for number in 0..60 {
        let change = |calendar: &mut Calendar| {
            calendar.photos.remove(&spare);
            calendar.title = number.to_string();
            Ok(())
        };
        place.calendars.change(id, change).unwrap();
    }
    // Neither the calendar nor a step knows it any more.
    assert!(copy_of(&place, id, spare).exists());
}

#[test]
fn changes_at_the_same_time_are_all_kept() {
    let place = Place::new();
    let id = changeable(&place, None);
    let first = place.now(id);
    std::thread::scope(|scope| {
        for sheet in 0..4 {
            let place = &place;
            scope.spawn(move || {
                let calendars = Calendars::at(place.dir.path());
                let new = found(place, id, 6000 + sheet as u128);
                let now = calendars.calendar(id).unwrap();
                let edit = as_seen(&now, put(sheet, new.id));
                calendars.edit(id, edit, Some(new)).unwrap();
                let count = CalendarEdit::Count { sheet, count: 4 };
                calendars.edit(id, count, None).unwrap();
            });
        }
    });
    let now = place.now(id);
    for sheet in 0..4 {
        let photo = Uuid::from_u128(6000 + sheet as u128);
        assert_eq!(now.place_of(photo).unwrap().0, Page::Month(sheet));
        assert_eq!(now.sheets[sheet].photos.len(), 4);
    }
    place.check(id);
    while place.calendars.undo(id).unwrap().is_some() {}
    assert!(place.now(id) == first);
}

#[test]
fn a_calendar_that_is_gone_or_not_made_is_not_changed() {
    let place = Place::new();
    let calendars = &place.calendars;
    let not_made = place.started(None);
    assert!(gone(calendars.edit(not_made, title("x"), None)));
    assert!(gone(calendars.undo(not_made)));
    let id = changeable(&place, None);
    let new = found(&place, id, 5000);
    calendars.delete(id).unwrap();
    assert!(gone(calendars.edit(id, put(0, new.id), Some(new))));
    assert!(gone(calendars.undo(id)));
    let photo = FoundPhoto {
        id: Uuid::from_u128(1),
        file: PathBuf::from("nowhere"),
        taken: None,
        faces: Vec::new(),
        also: Vec::new(),
    };
    assert!(gone(calendars.new_photo(id, &photo)));
    assert!(!calendars.folder(id).exists());
}
