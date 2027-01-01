use core_track::Activity;
use uuid::Uuid;

use super::*;
use crate::describe::Shows;
use crate::review::edit::testing::{is_of_folder, lose_values, plug_in, unplug, varied};
use crate::review::testing::{EMMA, HOME, date, km};
use crate::review::{Been, PhotoFrom, Standing};

type Change = fn(&mut ReviewInput);

fn been(at: [f64; 2]) -> Been {
    Been {
        day: date(12, 24),
        at,
        begin: true,
        within: false,
    }
}

#[test]
fn all_a_book_is_made_from_makes_another_one() {
    let changes: [Change; 27] = [
        |input| drop(input.tours.pop()),
        |input| drop(input.flights.pop()),
        |input| drop(input.photos.pop()),
        |input| input.tours[0].id = Uuid::from_u128(77),
        |input| input.tours[0].activity = Activity::Mtb,
        |input| input.tours[0].start.0 += 1,
        |input| input.tours[0].end.0 += 1,
        |input| input.tours[0].line[1].at[1] += 1e-9,
        |input| input.tours[0].line[1].ele = Some(0.0),
        |input| input.tours[0].line[1].time = None,
        |input| input.tours[0].line.truncate(1),
        |input| input.tours[0].notes.push("Regen".into()),
        |input| input.tours[0].standing = Standing::PartlyCar,
        |input| input.flights[0].end.0 += 1,
        |input| input.flights[0].values.duration_s = Some(60),
        |input| input.flights[0].values.max_altitude_m = Some(1_000),
        |input| input.photos[40].offer.taken.0 += 1,
        |input| input.photos[40].offer.file = "/anders.jpg".into(),
        |input| input.photos[40].offer.persons = vec![EMMA],
        |input| input.photos[40].offer.faces = vec![[0.1; 4]],
        |input| input.photos[40].offer.people = 9,
        |input| input.photos[40].offer.shows = Some(Shows::Building),
        |input| input.photos[40].place = None,
        |input| input.photos[40].words.push("Zelt".into()),
        |input| input.photos[40].sentence = "Ein Zelt.".into(),
        |input| input.photos[40].from = PhotoFrom::Tour(Uuid::from_u128(1)),
        |input| input.photos[40].always_outdoor = true,
    ];
    let input = varied();
    let mut all = vec![fingerprint(&input)];
    for change in changes {
        let mut other = input.clone();
        change(&mut other);
        all.push(fingerprint(&other));
    }
    let count = all.len();
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), count);
}

#[test]
fn the_same_year_has_the_same_one_in_any_order() {
    let input = varied();
    let mut other = input.clone();
    other.tours.reverse();
    other.photos.reverse();
    assert_eq!(fingerprint(&other), fingerprint(&input));
    // What is only for the user to know does not matter.
    other.problems.push("Ein Ordner fehlt".into());
    other.tours[0].values.name = Some("Runde".into());
    assert_eq!(fingerprint(&other), fingerprint(&input));
}

/// Each photo of the next year is a place as well.
#[test]
fn around_the_year_only_home_matters() {
    let input = varied();
    let mut other = input.clone();
    other.around.push(been(HOME));
    assert_eq!(fingerprint(&other), fingerprint(&input));
    other.around = vec![been(km(300.0)); 500];
    assert_ne!(fingerprint(&other), fingerprint(&input));
    let mut unlabelled = input.clone();
    unlabelled.unlabelled += 1;
    assert_ne!(fingerprint(&unlabelled), fingerprint(&input));
}

/// Else a list would keep what was away when that is deleted.
#[test]
fn what_is_away_makes_another_one_as_long_as_it_is() {
    let whole = varied();
    let mut input = whole.clone();
    let photos = unplug(&mut input, is_of_folder);
    let away = fingerprint(&input);
    assert_ne!(away, fingerprint(&whole));
    let mut other = input.clone();
    other.away.photos.reverse();
    assert_eq!(fingerprint(&other), away);
    other.away.photos.pop();
    assert_ne!(fingerprint(&other), away);
    other.away.photos.clear();
    assert_ne!(fingerprint(&other), away);
    plug_in(&mut input, photos);
    assert_eq!(fingerprint(&input), fingerprint(&whole));
}

#[test]
fn a_tour_without_values_makes_another_one_as_long_as_it_has_none() {
    let whole = varied();
    let mut input = whole.clone();
    lose_values(&mut input, |id| id < 30);
    let away = fingerprint(&input);
    assert_ne!(away, fingerprint(&whole));
    let mut other = input.clone();
    other.away.recordings.reverse();
    for recording in &mut other.away.recordings {
        recording.photos.reverse();
    }
    assert_eq!(fingerprint(&other), away);
    let changes: [Change; 6] = [
        |input| drop(input.away.recordings.pop()),
        |input| input.away.recordings.clear(),
        |input| input.away.recordings[0].activity = Activity::Mtb,
        |input| input.away.recordings[0].start.0 += 1,
        |input| input.away.recordings[0].end.0 += 1,
        |input| input.away.recordings[0].photos.truncate(1),
    ];
    for change in changes {
        let mut other = input.clone();
        change(&mut other);
        assert_ne!(fingerprint(&other), away);
    }
}
