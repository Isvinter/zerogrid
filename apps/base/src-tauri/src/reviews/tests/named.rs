//! The names the maps have for chapters.

use std::sync::atomic::{AtomicUsize, Ordering};

use core_book::review::{Ground, Heights, Place, PlaceKind};

use super::year::add_tour_at;
use super::*;

/// A single peak, where the tours at 12 degrees north have their highest point.
#[derive(Clone, Default)]
pub(super) struct OnePeak(Arc<AtomicUsize>);

impl Ground for OnePeak {
    fn places(&self, at: [f64; 2], _: f64) -> Vec<Place> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let peak = Place {
            name: "Beispielspitze".into(),
            kind: PlaceKind::Peak,
            at: [12.04, 20.0],
            ele: Some(700),
        };
        let is_near = (at[0] - peak.at[0]).abs() < 0.1;
        Vec::from_iter(is_near.then_some(peak))
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        None
    }
}

impl OnePeak {
    /// How often it was asked since the last time.
    fn asked(&self) -> usize {
        self.0.swap(0, Ordering::SeqCst)
    }
}

/// With a chapter in June that is named after the peak, and its number.
pub(super) fn in_the_mountains() -> (Year, Uuid, OnePeak, usize) {
    let year = Year::new();
    for day in ["2025-06-12", "2025-06-13", "2025-06-14"] {
        let hike = add_tour_at(&year.s.place, "hiking", day, 12);
        for minute in [10, 25, 40] {
            year.add_photo(hike, minute);
        }
    }
    let id = year.composed();
    let (peak, from) = (OnePeak::default(), year.sources());
    let gathered = from.gather(year.scope(), &asked(), &year.s.place.dir);
    let gathered = gathered.unwrap().on(peak.clone());
    year.reviews().gathered.put(id, gathered);
    let list = year.list(id);
    let june = list
        .chapters
        .iter()
        .position(|c| c.title == "Beispielspitze");
    assert!(peak.asked() > 0);
    (year, id, peak, june.unwrap())
}

/// A name would stay after its day has gone.
#[test]
fn names_from_the_maps_are_shown_and_not_stored() {
    let (year, id, _, june) = in_the_mountains();
    let before = stored(&year, id).outline.chapters[june].clone();
    let list = year.edit(id, OutlineEdit::TickBetween(false)).unwrap();
    let chapter = &list.chapters[june];
    assert_eq!(
        (&*chapter.title, chapter.own_title),
        ("Beispielspitze", false)
    );
    let after = &stored(&year, id).outline.chapters[june];
    assert!(*after == before && after.title != "Beispielspitze");
}

#[test]
fn a_change_asks_the_maps_only_for_new_days() {
    let (year, id, peak, june) = in_the_mountains();
    let chapter = year.list(id).chapters[june].id;
    let title = |title: &str| OutlineEdit::Title {
        chapter,
        title: title.into(),
    };
    let day = At::Day {
        chapter,
        date: date(6, 13),
    };
    let known = [
        title("Oben"),
        title(""),
        OutlineEdit::LeaveOut(day),
        OutlineEdit::TakeBack { at: 0 },
    ];
    for edit in known {
        year.edit(id, edit).unwrap();
        assert_eq!(peak.asked(), 0);
    }
    assert_eq!(year.list(id).chapters[june].title, "Beispielspitze");
    let ride = OutlineEdit::Move {
        from: At::Between(year.rides[0]),
        to: Some(chapter),
    };
    year.edit(id, ride).unwrap();
    assert!(peak.asked() > 0);
}
