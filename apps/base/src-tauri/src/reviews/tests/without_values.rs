//! Tours without values: after an update of Base with new rules none has any, until they are
//! made in the background.

use core_book::Progress;

use super::super::forms::{DayForm, ListForm};
use super::*;

const TOLD: &str = "7 Touren haben noch keine Werte und fehlen im Rückblick";

impl Year {
    /// Base starts after an update.
    pub(super) fn update(&self) {
        self.set_values(None);
    }

    /// Those of all tours, as they are stored.
    pub(super) fn set_values(&self, json: Option<&str>) {
        let file = self.s.place.dir.join("outdoor.sqlite");
        let raw = rusqlite::Connection::open(file).unwrap();
        let sql = "UPDATE tracks SET sections_json = ?1 WHERE sections_json IS NOT NULL";
        assert_eq!(raw.execute(sql, [json]).unwrap(), 8);
        self.reviews().forget_gathered();
    }

    pub(super) fn refresh(&self) {
        let done = self.s.place.app.refresh_tour_values().unwrap();
        assert_eq!((done.recomputed, done.failed), (8, 0));
    }

    /// The days on skis are changed, and something of all a user can do to tours: one is left
    /// out, one has no tick, one of those in between goes to the others and one is left out.
    fn with_tours_changed(&self) -> Uuid {
        let id = self.changed();
        let september = self.list(id).chapters[SEPTEMBER].id;
        let day = |day| At::Day {
            chapter: september,
            date: date(9, day),
        };
        for edit in [
            OutlineEdit::Title {
                chapter: september,
                title: "Emmas Gipfel".into(),
            },
            OutlineEdit::LeaveOut(day(12)),
            OutlineEdit::TickDay {
                chapter: september,
                date: date(9, 19),
                on: false,
            },
            OutlineEdit::Move {
                from: At::Between(self.rides[0]),
                to: Some(september),
            },
            OutlineEdit::LeaveOut(At::Between(self.rides[1])),
        ] {
            self.edit(id, edit).unwrap();
        }
        id
    }
}

/// The date of each, its tours, how many photos it has, and whether it is ticked.
type Days = Vec<(Date, Vec<Uuid>, usize, bool)>;

/// Where each day and each recording is.
fn places(list: &ListForm) -> Vec<(String, Days)> {
    let days = |days: &[DayForm]| {
        let days = days.iter();
        let days = days.map(|day| (day.date, day.tours.clone(), day.photos, day.ticked));
        days.collect::<Days>()
    };
    let chapters = list.chapters.iter();
    let mut places: Vec<_> = chapters
        .map(|chapter| (chapter.title.clone(), days(&chapter.days)))
        .collect();
    let left_out = list.left_out.iter();
    let left_out = left_out.flat_map(|left| days(std::slice::from_ref(&left.day)));
    places.push(("left out".into(), left_out.collect()));
    places.push(("loose".into(), days(&list.loose)));
    let between = list.between.iter().flat_map(|between| &between.recordings);
    let between = between.flat_map(|recording| days(std::slice::from_ref(&recording.day)));
    places.push(("between".into(), between.collect()));
    places
}

#[test]
fn a_changed_list_stays_through_an_update() {
    let year = Year::new();
    let id = year.with_tours_changed();
    let whole = year.list(id);
    assert_eq!(whole.left_out.len(), 3);
    year.update();
    assert!(year.list(id).outdated);
    let list = year.renew(id);
    assert_eq!(places(&list), places(&whole));
    assert_eq!(list.hints, [TOLD]);
    assert!(list.pages < whole.pages);
    let september = &list.chapters[SEPTEMBER];
    // No number has them, but they are there.
    assert!(september.values.is_empty() && september.days.iter().all(|day| day.recorded));
    let of_tours = september.days.iter().map(|day| &*day.values);
    assert!(of_tours.clone().count() == 4);
    of_tours.for_each(|values| assert_eq!(values, "zurzeit ohne Werte"));
    let between = list.between.as_ref().unwrap();
    assert!(between.values.is_empty());
    assert_eq!(between.recordings[0].day.values, "zurzeit ohne Werte");
    assert_eq!(list.left_out[1].day.values, "zurzeit ohne Werte");
    // Once is enough, however often it is looked at.
    for _ in 0..2 {
        year.reviews().forget_gathered();
        assert!(!year.list(id).outdated);
    }

    // The values come in the background, and nobody says so to the reviews.
    year.refresh();
    let back = year.list(id);
    assert!(back.outdated && back.hints.is_empty());
    assert_eq!(json_of(year.renew(id)), json_of(whole));
}

/// The user goes on meanwhile.
#[test]
fn a_change_made_during_an_update_stays() {
    let year = Year::new();
    let id = year.with_tours_changed();
    year.update();
    year.renew(id);
    let between = At::Between(year.rides[2]);
    year.edit(id, OutlineEdit::LeaveOut(between)).unwrap();
    let list = year.edit(id, OutlineEdit::TakeBack { at: 1 }).unwrap();
    assert_eq!(list.left_out.len(), 3);
    let meanwhile = places(&list);
    year.refresh();
    let list = year.renew(id);
    assert_eq!(places(&list), meanwhile);
    assert!(list.between.is_none());
}

#[test]
fn a_book_made_during_an_update_loses_nothing_of_the_list() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.with_tours_changed();
    let whole = year.list(id);
    year.update();
    year.run(&year.begin(id), &PLAIN);
    let (stage, remarks) = year.state(id);
    assert_eq!(stage, ReviewStage::Book(Progress::Finished), "{remarks:?}");
    assert!(remarks.iter().any(|told| told == TOLD), "{remarks:?}");
    // Of the tours only their photos are there.
    let review = year.reviews().store.review(id).unwrap();
    assert!(review.numbers.is_empty() && review.closing.is_empty());

    let change = year.reviews().change_list(year.scope(), id, &MUCH);
    let next = change.unwrap();
    assert_eq!(places(&year.renew(next)), places(&whole));
    year.refresh();
    assert_eq!(places(&year.renew(next)), places(&whole));
    year.run(&year.begin(next), &PLAIN);
    let (stage, remarks) = year.state(next);
    assert_eq!(stage, ReviewStage::Book(Progress::Finished), "{remarks:?}");
    assert!(!remarks.iter().any(|told| told.contains("keine Werte")));
    let titles = year.printed(next).into_iter().map(|(title, _)| title);
    let titles: Vec<String> = titles.collect();
    assert_eq!(titles, ["Emmas Schnee", "Emmas Gipfel", "Dezember"]);
}

/// "Sportart der Tour ändern …" renews the list at once.
#[test]
fn a_tour_keeps_its_place_and_its_values_with_another_sport() {
    let year = Year::new();
    let id = year.with_tours_changed();
    let whole = year.list(id);
    let app = &year.s.place.app;
    app.set_track_activity(year.hikes[0], core_track::Activity::Mtb)
        .unwrap();
    let list = year.renew(id);
    assert_eq!(places(&list), places(&whole));
    assert!(list.hints.is_empty());
    let values = |list: &ListForm| list.chapters[SEPTEMBER].values.clone();
    assert!(!values(&list).is_empty());
    let day = |list: &ListForm| list.chapters[SEPTEMBER].days[1].values.clone();
    assert!(!day(&list).is_empty() && !day(&list).contains("ohne Werte"));
}
