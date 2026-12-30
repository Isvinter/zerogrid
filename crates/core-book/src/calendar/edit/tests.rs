//! Many changes one after the other are in the part.

mod pages;
pub(in crate::calendar) mod random;
mod stored;

use std::collections::BTreeSet;

use serde_json::json;

use super::*;
use crate::calendar::book::tests::{empty, photo};
use crate::calendar::shortlist::tests::at;
use crate::calendar::{CalendarPhoto, choose_colours};

const RED: [u8; 3] = [200, 40, 40];
const GREEN: [u8; 3] = [40, 160, 40];
const BLUE: [u8; 3] = [40, 60, 200];
const TONES: [[u8; 3]; 3] = [RED, GREEN, BLUE];

/// Of the day in 2025, lying or standing.
fn taken(month: usize, day: u8) -> CalendarPhoto {
    let size = match day % 3 {
        0 => (3000, 4000),
        _ => (4000, 3000),
    };
    let mut photo = photo(size, &[]);
    photo.taken = Some(at(2025, month as u8 + 1, day, 600));
    photo.months = vec![month];
    photo.weight = 1.0 - f32::from(day) / 100.0;
    let first = month + usize::from(day);
    photo.tones = vec![TONES[first % 3], TONES[(first + 1) % 3]];
    photo
}

/// As a run makes it: 1, 2 or 3 photos on a sheet, a cover, and four to spare for
/// each month; one of them for January and February.
pub(in crate::calendar) fn sample() -> Calendar {
    let mut calendar = empty((2028, 1));
    for sheet in 0..12 {
        let count = sheet % 3 + 1;
        let photos = (1..=count).map(|day| taken(sheet, day as u8));
        calendar.put(sheet, Cut::of(count)[0], photos.collect());
    }
    for sheet in 0..12 {
        for day in 11..15 {
            calendar.add(taken(sheet, day));
        }
    }
    calendar
        .photos
        .get_mut(&spares(&calendar, 0)[0])
        .unwrap()
        .months = vec![0, 1];
    calendar.cover.photo = Some(calendar.add(taken(6, 20)));
    choose_colours(&mut calendar);
    calendar
}

/// Those for this month that stand nowhere, the heaviest first.
fn spares(calendar: &Calendar, sheet: usize) -> Vec<Uuid> {
    let photos = calendar.photos.iter();
    let spare = photos
        .filter(|(id, photo)| photo.months.contains(&sheet) && calendar.place_of(**id).is_none());
    let mut spare: Vec<(&Uuid, &CalendarPhoto)> = spare.collect();
    spare.sort_by(|a, b| b.1.weight.total_cmp(&a.1.weight));
    spare.into_iter().map(|(id, _)| *id).collect()
}

fn on(calendar: &Calendar, sheet: usize) -> Vec<Option<Uuid>> {
    calendar.sheets[sheet].photos.clone()
}

/// The photos of a sheet, whatever their order.
fn all_on(calendar: &Calendar, sheet: usize) -> BTreeSet<Uuid> {
    on(calendar, sheet).into_iter().flatten().collect()
}

fn change(calendar: &mut Calendar, edit: CalendarEdit) {
    let edit = as_seen(calendar, edit);
    apply_calendar(calendar, &sample(), edit).unwrap();
}

fn put(sheet: usize, field: usize, with: Uuid) -> CalendarEdit {
    let seen = None;
    CalendarEdit::Photo {
        sheet,
        field,
        with,
        seen,
    }
}

fn on_cover(with: Uuid) -> CalendarEdit {
    CalendarEdit::CoverPhoto { with, seen: None }
}

fn out(sheet: usize, field: usize) -> CalendarEdit {
    let seen = None;
    CalendarEdit::LeaveOut { sheet, field, seen }
}

/// As the page sends it that shows this calendar.
pub(in crate::calendar) fn as_seen(calendar: &Calendar, mut edit: CalendarEdit) -> CalendarEdit {
    let there = |sheet: usize, field: usize| {
        let photos = &calendar.sheets.get(sheet)?.photos;
        photos.get(field).copied().flatten()
    };
    match &mut edit {
        CalendarEdit::CoverPhoto { seen, .. } => *seen = calendar.cover.photo,
        CalendarEdit::Photo {
            sheet, field, seen, ..
        }
        | CalendarEdit::LeaveOut { sheet, field, seen } => *seen = there(*sheet, *field),
        _ => {}
    }
    edit
}

/// All but these pages are as they were made.
fn rest_is_as_made(calendar: &Calendar, but: &[Page]) {
    for page in calendar.pages().filter(|page| !but.contains(page)) {
        assert!(is_as_proposed(calendar, &sample(), page), "{page:?}");
    }
}

#[test]
fn another_photo_takes_the_place_of_one() {
    let mut calendar = sample();
    let new = spares(&calendar, 1)[0];
    let [gone, stays] = on(&calendar, 1)[..] else {
        panic!("not two");
    };
    change(&mut calendar, put(1, 0, new));
    assert_eq!(all_on(&calendar, 1), BTreeSet::from([new, stays.unwrap()]));
    // It can come back.
    assert!(spares(&calendar, 1).contains(&gone.unwrap()));
    rest_is_as_made(&calendar, &[Page::Month(1)]);
    // Where it stands already nothing changes.
    let before = calendar.clone();
    let (page, field) = calendar.place_of(new).unwrap();
    assert_eq!(page, Page::Month(1));
    change(&mut calendar, put(1, field, new));
    assert!(calendar == before);
}

#[test]
fn two_photos_change_places() {
    // Of two sheets, each with its month told.
    let mut calendar = sample();
    let (one, other) = (on(&calendar, 0)[0].unwrap(), on(&calendar, 2)[1].unwrap());
    change(&mut calendar, put(0, 0, other));
    assert_eq!(on(&calendar, 0), [Some(other)]);
    assert_eq!(calendar.sheets[0].from, [Some((2025, 3))]);
    assert_eq!(calendar.place_of(one).unwrap().0, Page::Month(2));
    let field = calendar.place_of(one).unwrap().1;
    assert_eq!(calendar.sheets[2].from[field], Some((2025, 1)));
    assert_eq!(calendar.sheets[2].from.iter().flatten().count(), 1);
    rest_is_as_made(&calendar, &[Page::Month(0), Page::Month(2)]);

    // Of a sheet and the cover, from either side.
    let cover = sample().cover.photo.unwrap();
    for edit in [put(0, 0, cover), on_cover(one)] {
        let mut calendar = sample();
        change(&mut calendar, edit);
        assert_eq!(calendar.cover.photo, Some(one));
        assert_eq!(on(&calendar, 0), [Some(cover)]);
        rest_is_as_made(&calendar, &[Page::Month(0), Page::Cover]);
    }
}

#[test]
fn a_photo_changes_places_with_an_empty_field() {
    let mut calendar = sample();
    change(&mut calendar, out(0, 0));
    assert_eq!(on(&calendar, 0), [None]);
    let from_two = on(&calendar, 1)[0].unwrap();
    change(&mut calendar, put(0, 0, from_two));
    assert_eq!(on(&calendar, 0), [Some(from_two)]);
    // The other one of the two goes first.
    assert_eq!(on(&calendar, 1), [sample().sheets[1].photos[1], None]);
    let cover = calendar.cover.photo.unwrap();
    change(&mut calendar, put(1, 1, cover));
    assert_eq!(calendar.cover.photo, None);
    assert!(all_on(&calendar, 1).contains(&cover));
    // An empty cover, too.
    change(&mut calendar, on_cover(cover));
    assert_eq!(calendar.cover.photo, Some(cover));
    assert_eq!(all_on(&calendar, 1).len(), 1);
}

#[test]
fn two_of_one_sheet_change_places_and_stay_there() {
    let mut calendar = sample();
    let before = calendar.sheets[2].clone();
    let [a, b, c] = before.photos[..] else {
        panic!("not three");
    };
    change(&mut calendar, put(2, 0, c.unwrap()));
    assert_eq!(on(&calendar, 2), [c, b, a]);
    let now = &calendar.sheets[2];
    assert_eq!((now.cut, now.colour), (before.cut, before.colour));
}

#[test]
fn new_fields_are_filled_from_what_was_kept_for_the_month() {
    let mut calendar = sample();
    let count = |sheet, count| CalendarEdit::Count { sheet, count };
    let (first, spare) = (all_on(&calendar, 0), spares(&calendar, 0));
    change(&mut calendar, count(0, 3));
    let wanted: BTreeSet<Uuid> = first.iter().chain(&spare[..2]).copied().collect();
    assert_eq!(all_on(&calendar, 0), wanted);
    assert_eq!(calendar.sheets[0].cut.count(), 3);
    // One of them was to spare for February as well, and stands now.
    assert_eq!(calendar.photos[&spare[0]].months, [0, 1]);
    change(&mut calendar, count(1, 4));
    assert!(all_on(&calendar, 1).is_disjoint(&wanted));
    // Of too many the lightest go.
    change(&mut calendar, count(0, 1));
    assert_eq!(all_on(&calendar, 0), first);
    // Four of the same sheet are allowed however many there are.
    for sheet in 2..12 {
        change(&mut calendar, count(sheet, 4));
        assert_eq!(all_on(&calendar, sheet).len(), 4);
    }
    for wrong in [count(0, 0), count(0, 5), count(12, 2)] {
        let refused = apply_calendar(&mut calendar, &sample(), wrong);
        assert_eq!(refused, Err(CalendarEditError::NotHere));
    }
}

#[test]
fn a_field_without_a_photo_for_it_stays_empty() {
    let mut calendar = sample();
    let [a, b, c, d] = spares(&calendar, 0)[..] else {
        panic!("not four");
    };
    // Two stand elsewhere, one on the cover, and one is not for January any more.
    change(&mut calendar, put(5, 0, a));
    change(&mut calendar, on_cover(b));
    calendar.photos.get_mut(&c).unwrap().months = vec![3];
    let count = CalendarEdit::Count { sheet: 0, count: 4 };
    change(&mut calendar, count.clone());
    let there = on(&calendar, 0);
    assert_eq!((there.len(), calendar.sheets[0].cut.count()), (4, 4));
    assert!(there[0].is_some() && there[1].is_some());
    assert_eq!(there[2..], [None, None]);
    assert!(there.contains(&Some(d)));
    // One that is free again fills a gap.
    let field = calendar.place_of(a).unwrap().1;
    change(&mut calendar, out(5, field));
    change(&mut calendar, count);
    assert_eq!(all_on(&calendar, 0).len(), 3);
}

#[test]
fn a_moment_that_is_there_comes_only_if_there_is_nothing_else() {
    let mut calendar = sample();
    let spare = spares(&calendar, 0);
    let there = calendar.cover.photo.unwrap();
    // The heaviest was taken with the photo of the cover.
    let time = calendar.photos[&there].taken.unwrap();
    let moment = crate::LocalTime(time.0 + 5 * 60 * 1000);
    calendar.photos.get_mut(&spare[0]).unwrap().taken = Some(moment);
    change(&mut calendar, CalendarEdit::Count { sheet: 0, count: 2 });
    assert!(all_on(&calendar, 0).contains(&spare[1]));
    for other in &spare[2..] {
        calendar.photos.get_mut(other).unwrap().months.clear();
    }
    change(&mut calendar, CalendarEdit::Count { sheet: 0, count: 3 });
    assert!(all_on(&calendar, 0).contains(&spare[0]));
}

#[test]
fn a_sheet_goes_on_with_one_photo_less() {
    let mut calendar = sample();
    let middle = out(2, 1);
    let mut left = all_on(&calendar, 2);
    left.remove(&on(&calendar, 2)[1].unwrap());
    change(&mut calendar, middle.clone());
    assert_eq!(
        (all_on(&calendar, 2), calendar.sheets[2].cut.count()),
        (left, 2)
    );
    rest_is_as_made(&calendar, &[Page::Month(2)]);
    change(&mut calendar, middle);
    assert_eq!(on(&calendar, 2).len(), 1);
    // The last one leaves its field, which stays.
    let last = out(2, 0);
    change(&mut calendar, last.clone());
    assert_eq!(
        (on(&calendar, 2), calendar.sheets[2].cut),
        (vec![None], Cut::One)
    );
    let before = calendar.clone();
    change(&mut calendar, last);
    assert!(calendar == before);
}

#[test]
fn an_edit_that_means_another_photo_is_refused() {
    let mut calendar = sample();
    let seen = |edit| as_seen(&sample(), edit);
    let known = spares(&calendar, 0)[0];
    let other = spares(&calendar, 2)[0];
    // What the page still shows, while each of these places changed.
    let edits = [
        seen(put(2, 2, known)),
        seen(out(2, 2)),
        seen(on_cover(known)),
    ];
    let there = on(&calendar, 2)[2].unwrap();
    change(&mut calendar, on_cover(there));
    let of_june = [seen(put(5, 0, known)), seen(out(5, 0))];
    change(&mut calendar, out(5, 0));
    // One that was not there, too, and a field that went.
    let of_january = [
        seen(put(0, 0, known)),
        put(0, 0, known),
        out(0, 0),
        put(0, 1, known),
    ];
    change(&mut calendar, put(0, 0, other));
    let fields = [seen(put(1, 1, known)), seen(out(1, 1)), out(1, 1)];
    change(&mut calendar, out(1, 1));
    let crop = CalendarEdit::Crop {
        photo: on(&sample(), 5)[0].unwrap(),
        crop: None,
    };
    let all = edits.into_iter().chain(of_june).chain(of_january);
    let before = calendar.clone();
    for edit in all.chain(fields).chain([crop]) {
        let refused = apply_calendar(&mut calendar, &sample(), edit.clone());
        assert_eq!(refused, Err(CalendarEditError::Changed), "{edit:?}");
        assert!(calendar == before);
    }
    // An empty field is seen as one.
    change(&mut calendar, out(3, 0));
    apply_calendar(&mut calendar, &sample(), put(3, 0, known)).unwrap();
}

#[test]
fn a_crop_goes_with_its_photo() {
    let mut calendar = sample();
    let photo = on(&calendar, 2)[0].unwrap();
    let chosen = Crop { x: 0.2, y: 0.9 };
    let crop = |crop| CalendarEdit::Crop { photo, crop };
    change(&mut calendar, crop(Some(chosen)));
    let has = |calendar: &Calendar| calendar.photos[&photo].crop;
    change(&mut calendar, CalendarEdit::NextCut { sheet: 2 });
    change(&mut calendar, on_cover(photo));
    change(&mut calendar, put(7, 0, photo));
    assert_eq!(has(&calendar), Some(chosen));
    // Also while it stands nowhere, but then it has no part to choose.
    let (field, other) = (calendar.place_of(photo).unwrap().1, spares(&calendar, 7)[0]);
    change(&mut calendar, put(7, field, other));
    assert_eq!(
        (calendar.place_of(photo), has(&calendar)),
        (None, Some(chosen))
    );
    let refused = apply_calendar(&mut calendar, &sample(), crop(None));
    assert_eq!(refused, Err(CalendarEditError::Changed));
    change(&mut calendar, put(7, 0, photo));
    change(&mut calendar, crop(None));
    assert_eq!(has(&calendar), None);
    for (x, y) in [
        (f32::NAN, 0.5),
        (0.5, f32::INFINITY),
        (-0.1, 0.5),
        (0.5, 1.1),
    ] {
        let refused = apply_calendar(&mut calendar, &sample(), crop(Some(Crop { x, y })));
        assert_eq!(refused, Err(CalendarEditError::Crop));
    }
}

#[test]
fn a_photo_nobody_wants_any_more_is_forgotten() {
    let mut calendar = sample();
    let mut found = taken(0, 25);
    found.months.clear();
    found.taken = None;
    let found = calendar.add(found);
    change(&mut calendar, put(3, 0, found));
    assert_eq!(calendar.sheets[3].from, [None]);
    let photos = calendar.photos.len();
    // Those of the calendar stay, to exchange them again; this one was found.
    let spare = spares(&calendar, 3)[0];
    change(&mut calendar, put(3, 0, spare));
    assert!(!calendar.photos.contains_key(&found));
    assert_eq!(calendar.photos.len(), photos - 1);
}

#[test]
fn what_is_not_there_is_refused_and_changes_nothing() {
    let mut calendar = sample();
    let known = spares(&calendar, 0)[0];
    let unknown = Uuid::from_u128(77);
    let off = Page::Month(12);
    for edit in [
        put(12, 0, known),
        put(0, 0, unknown),
        on_cover(unknown),
        out(12, 0),
        CalendarEdit::NextCut { sheet: 12 },
        CalendarEdit::NextColour { page: off },
        CalendarEdit::AsProposed { page: off },
    ] {
        let refused = apply_calendar(&mut calendar, &sample(), edit.clone());
        assert_eq!(refused, Err(CalendarEditError::NotHere), "{edit:?}");
        assert!(calendar == sample());
    }
}
