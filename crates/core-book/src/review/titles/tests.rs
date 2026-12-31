use core_track::Activity;
use uuid::Uuid;

use super::*;
use crate::review::testing::{date, km};
use crate::review::{DayKind, OutlineDay};

type Days = Vec<(Date, Vec<Place>)>;

fn place(kind: PlaceKind, name: &str) -> Place {
    Place {
        name: name.to_owned(),
        kind,
        at: km(60.0),
        ele: None,
    }
}

/// A chapter whose days have these places, and those days.
fn chapter(kind: ChapterKind, title: &str, days: &[&[Place]]) -> (Chapter, Days) {
    let dates = (1..)
        .zip(days)
        .map(|(day, places)| (date(5, day), places.to_vec()));
    let dates: Days = dates.collect();
    let days = dates.iter().map(|(date, _)| OutlineDay {
        date: *date,
        what: DayKind::Tour(Activity::Hike),
        tours: Vec::new(),
        flights: Vec::new(),
        photos: Vec::new(),
        ticked: true,
    });
    let chapter = Chapter {
        id: Uuid::nil(),
        kind,
        title: title.to_owned(),
        keywords: String::new(),
        ticked: true,
        days: days.collect(),
    };
    (chapter, dates)
}

fn titles_of(chapters: Vec<(Chapter, Days)>) -> Vec<String> {
    let (chapters, days): (Vec<_>, Vec<_>) = chapters.into_iter().unzip();
    titles(&chapters, &days.concat())
}

fn title(kind: ChapterKind, days: &[&[Place]]) -> String {
    titles_of(vec![chapter(kind, "Schlicht", days)]).remove(0)
}

use ChapterKind::{Group, Journey};
use PlaceKind::{Hut, Pass, Peak, Town};

#[test]
fn a_peak_of_more_than_half_of_the_days_names_a_chapter() {
    let (peak, other) = ([place(Peak, "Spitze")], [place(Peak, "Kogel")]);
    for kind in [Group, Journey] {
        assert_eq!(title(kind, &[&peak, &peak, &other]), "Spitze");
        assert_eq!(title(kind, &[&peak, &peak, &other, &[]]), "Schlicht");
        assert_eq!(title(kind, &[&peak, &[]]), "Schlicht");
        assert_eq!(title(kind, &[&peak, &peak]), "Spitze");
    }
    // Two of them on the same days are not clear.
    let both = [place(Peak, "Spitze"), place(Peak, "Kogel")];
    assert_eq!(title(Group, &[&both, &both]), "Schlicht");
}

/// Nor a hut or a town, however often.
#[test]
fn several_days_are_not_named_after_a_pass() {
    for kind in [Pass, Hut, Town] {
        let there = [place(kind, "Muster")];
        for chapter in [Group, Journey] {
            assert_eq!(title(chapter, &[&there, &there]), "Schlicht");
        }
    }
}

#[test]
fn a_group_of_one_day_is_named_after_what_is_clear() {
    let places = [Peak, Pass, Hut, Town].map(|kind| place(kind, &format!("{kind:?}")));
    assert_eq!(title(Group, &[&places]), "Peak");
    assert_eq!(title(Group, &[&places[1..]]), "Pass");
    assert_eq!(title(Group, &[&places[2..]]), "Hut");
    assert_eq!(title(Group, &[&places[3..]]), "Schlicht");
    assert_eq!(title(Group, &[&[]]), "Schlicht");
    let two = [place(Pass, "Eins"), place(Pass, "Zwei"), place(Hut, "Drei")];
    assert_eq!(title(Group, &[&two]), "Schlicht");
}

#[test]
fn a_month_keeps_its_name() {
    let month = ChapterKind::Month {
        year: 2030,
        month: 5,
    };
    assert_eq!(title(month, &[&[place(Peak, "Spitze")]]), "Schlicht");
}

#[test]
fn no_two_chapters_have_the_same_name() {
    let peak = [place(Peak, "Spitze")];
    let one = |title| chapter(Group, title, &[&peak]);
    assert_eq!(
        titles_of(vec![one("Im Mai"), one("Im Juni")]),
        ["Im Mai", "Im Juni"]
    );
    let plain = chapter(Group, "Spitze", &[&[]]);
    assert_eq!(titles_of(vec![one("Im Mai"), plain]), ["Im Mai", "Spitze"]);
    let other = [place(Peak, "Kogel")];
    let other = chapter(Group, "Im Juni", &[&other]);
    assert_eq!(titles_of(vec![one("Im Mai"), other]), ["Spitze", "Kogel"]);
}
