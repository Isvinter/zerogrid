//! How a calendar is made, and changed afterwards.

use std::collections::BTreeSet;

use super::*;
use crate::BookError;

/// Writes the copies of a run, one more than the calendar names.
fn copies(place: &Place, id: Uuid) -> PathBuf {
    let photos = place.of(id, PHOTOS);
    let named = made().photos.into_keys().chain([Uuid::from_u128(99)]);
    for photo in named {
        fs::write(photos.join(format!("{photo}.jpg")), "a copy").unwrap();
    }
    photos
}

#[test]
fn a_run_goes_on_from_what_was_kept() {
    let place = Place::new();
    let calendars = &place.calendars;
    let id = place.started(Some(ANNA));
    assert!(place.of(id, PHOTOS).is_dir());
    assert_eq!(calendars.done(id).unwrap(), Done::default());
    assert!(gone(calendars.calendar(id)) && gone(calendars.proposal(id)));
    let photo = Uuid::from_u128(1);
    let mut done = Done::default();
    done.marks.insert(photo, None);
    done.unreadable.insert(photo, "away".to_owned());
    calendars.keep(id, &done).unwrap();
    assert_eq!(calendars.done(id).unwrap(), done);

    let model_gone = Progress::Unfinished(Why::ModelGone);
    let told = vec!["Weg".to_owned()];
    calendars.set_stage(id, model_gone, told.clone()).unwrap();
    let state = calendars.state(id).unwrap();
    assert_eq!((state.stage, state.remarks), (model_gone, told));

    // Its disk may be there again.
    done.unreadable.clear();
    let again = Again::GoOn(asked(), Box::new(done));
    assert_eq!(calendars.begin_again(id).unwrap(), again);

    let told = vec!["Gut".to_owned()];
    calendars.finish(id, &made(), told.clone()).unwrap();
    let state = calendars.state(id).unwrap();
    assert_eq!((state.stage, state.remarks), (Progress::Finished, told));
    assert_eq!(state.owner, Some(ANNA));
    assert!(matches!(
        calendars.begin_again(id),
        Err(StoreError::Finished)
    ));
}

#[test]
fn a_finished_calendar_has_its_id_and_its_proposal() {
    let place = Place::new();
    let id = place.finished(None);
    let expected = Calendar { id, ..made() };
    assert_eq!(place.calendars.calendar(id).unwrap(), expected);
    place.calendars.change(id, rename).unwrap();
    assert_ne!(place.calendars.calendar(id).unwrap(), expected);
    assert_eq!(place.calendars.proposal(id).unwrap(), expected);
}

#[test]
fn a_finished_calendar_is_not_made_again() {
    let place = Place::new();
    let calendars = &place.calendars;
    let id = place.finished(None);
    calendars.change(id, rename).unwrap();
    let changed = calendars.calendar(id).unwrap();
    let mut other = made();
    other.below = "Anders".to_owned();
    assert!(matches!(
        calendars.finish(id, &other, Vec::new()),
        Err(StoreError::Finished)
    ));
    // The power went before the state was stored, and the run went on.
    calendars.set_stage(id, STOPPED, Vec::new()).unwrap();
    calendars.finish(id, &other, Vec::new()).unwrap();
    assert_eq!(calendars.calendar(id).unwrap(), changed);
    assert_eq!(calendars.proposal(id).unwrap().below, made().below);
    assert_eq!(calendars.state(id).unwrap().stage, Progress::Finished);
}

#[test]
fn a_calendar_that_is_there_only_needs_to_be_finished() {
    let place = Place::new();
    let calendars = &place.calendars;
    let id = place.finished(None);
    calendars.change(id, rename).unwrap();
    // As a crash before the last step leaves it.
    calendars.set_stage(id, STOPPED, Vec::new()).unwrap();
    let Again::Made(calendar) = calendars.begin_again(id).unwrap() else {
        panic!("it would be made again");
    };
    assert_eq!(calendar.title, "Für Opa");
    calendars.finish(id, &calendar, Vec::new()).unwrap();
    assert_eq!(calendars.calendar(id).unwrap(), *calendar);
    assert_eq!(calendars.state(id).unwrap().stage, Progress::Finished);
}

#[test]
fn only_the_photos_of_the_calendar_stay() {
    let place = Place::new();
    let calendars = &place.calendars;
    let id = place.started(None);
    let photos = copies(&place, id);
    calendars.finish(id, &made(), Vec::new()).unwrap();
    let used = made().photos.into_keys().map(|id| format!("{id}.jpg"));
    let used: BTreeSet<String> = used.collect();
    let left = || BTreeSet::from_iter(names(&photos));
    assert_eq!(left(), used);

    // The program ended before they were gone: the next run does it, or the next
    // change, which knows what the calendar and its steps need.
    copies(&place, id);
    calendars.set_stage(id, STOPPED, Vec::new()).unwrap();
    calendars.finish(id, &made(), Vec::new()).unwrap();
    assert_eq!(left(), used);
    copies(&place, id);
    calendars.change(id, rename).unwrap();
    assert_eq!(left(), used);
    calendars.set_stage(id, STOPPED, Vec::new()).unwrap();
    calendars.finish(id, &made(), Vec::new()).unwrap();
    assert_eq!(left(), used);
}

#[test]
fn a_change_that_fails_changes_nothing() {
    let place = Place::new();
    let id = place.finished(None);
    let before = fs::read(place.of(id, CALENDAR)).unwrap();
    let failed = place.calendars.change(id, |calendar| {
        rename(calendar)?;
        Err::<(), _>(BookError::Typeset("no".into()).into())
    });
    assert!(matches!(failed, Err(StoreError::Book(_))));
    // JSON has no such number: it could not be read back.
    let lost = place.calendars.change(id, |calendar| {
        calendar.photos.values_mut().next().unwrap().weight = f32::NAN;
        Ok(())
    });
    assert!(matches!(lost, Err(StoreError::Io(_))));
    assert_eq!(fs::read(place.of(id, CALENDAR)).unwrap(), before);
}

#[test]
fn changes_wait_for_each_other() {
    let place = Place::new();
    let id = place.finished(None);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                // Of its own, as a command of the page may have it.
                let calendars = Calendars::at(place.dir.path());
                for _ in 0..10 {
                    let longer = |calendar: &mut Calendar| {
                        calendar.below.push('x');
                        Ok(())
                    };
                    calendars.change(id, longer).unwrap();
                }
            });
        }
    });
    let below = place.calendars.calendar(id).unwrap().below;
    assert_eq!(below.len(), made().below.len() + 40);
}
