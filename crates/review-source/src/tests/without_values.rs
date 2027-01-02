//! Tours and flights that are there, but have no values yet or cannot be read.

use core_book::review::{AwayRecording, Standing, fingerprint};

use super::*;

const WAITS: &str = "1 Tour hat noch keine Werte und fehlt im Rückblick";
const UNREADABLE: &str = "1 Aufzeichnung lässt sich nicht lesen und fehlt im Rückblick";

/// As after an update of Base with new rules.
const LOSE_VALUES: &str = "UPDATE tracks SET sections_json = NULL WHERE id = ?1";
const DAMAGE: &str = "UPDATE tracks SET stats_json = '{' || stats_json WHERE id = ?1";
const MEND: &str = "UPDATE tracks SET stats_json = substr(stats_json, 2) WHERE id = ?1";
const DAMAGE_FLIGHT: &str = "UPDATE flights SET launch = 'glide' || coalesce(launch, '')
                             WHERE track_id = ?1";
const MEND_FLIGHT: &str = "UPDATE flights SET launch = nullif(substr(launch, 6), '')
                           WHERE track_id = ?1";

fn says(taken: &str) -> Says<'_> {
    Says {
        taken: Some(taken),
        ..Says::default()
    }
}

/// The input is as if the recording were not there, but for what is told and that it is
/// away: its days are those of `whole`.
#[track_caller]
fn is_away(input: &ReviewInput, whole: &ReviewInput, id: Uuid, told: &str) {
    assert!(input.tours.iter().all(|tour| tour.id != id));
    assert!(input.flights.iter().all(|flight| flight.values.id != id));
    assert_eq!(ids(input), ids(whole));
    for photo in &input.photos {
        assert_ne!(photo.from, PhotoFrom::Tour(id));
        assert_ne!(photo.from, PhotoFrom::Flight(id));
    }
    assert_eq!(input.problems, [told]);
    let away: Vec<Uuid> = input.away.recordings.iter().map(|away| away.id).collect();
    assert_eq!(away, [id]);

    // A list that has it finds all of it where it was.
    let found = input.with_recordings_away();
    let tours = |input: &ReviewInput| {
        let tours = input.tours.iter();
        let tours = tours.map(|tour| (tour.id, tour.activity, tour.start, tour.end));
        tours.collect::<Vec<_>>()
    };
    let flights = |input: &ReviewInput| {
        let flights = input.flights.iter();
        let flights = flights.map(|flight| (flight.values.id, flight.start, flight.end));
        flights.collect::<Vec<_>>()
    };
    let from = |input: &ReviewInput| {
        let here = input
            .photos
            .iter()
            .map(|photo| (photo.offer.id, photo.from));
        let away = input.away.photos.iter().map(|photo| (photo.id, photo.from));
        here.chain(away).collect::<Vec<_>>()
    };
    assert!(tours(&found) == tours(whole) && flights(&found) == flights(whole));
    assert!(from(&found) == from(whole));
}

#[test]
fn a_tour_without_values_is_away_with_its_photos() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 180);
    // Its photos would be taken for those of this one.
    s.walk("2026-06-10T11:05:00Z", 60);
    let own = s.attach(tour, "own", &says("2026:06:10 20:00:00"));
    let missing = s.attach(tour, "missing", &says("2026:06:10 12:10:00"));
    fs::remove_file(s.app.photo_file(missing).unwrap()).unwrap();
    s.folder(
        "a",
        &[
            ("before.jpg", says("2026:06:09 12:00:00")),
            ("noon.jpg", says("2026:06:10 12:00:00")),
            ("end.jpg", says("2026:06:10 13:01:00")),
        ],
    );
    let whole = s.gather(&of_2026());
    assert!(whole.away.recordings.is_empty() && whole.tours.len() == 2);
    let of_folder = ["noon.jpg", "end.jpg"].map(|file| s.id("a", file));

    s.change(LOSE_VALUES, tour);
    let input = s.gather(&of_2026());
    let told = [WAITS, "1 Foto fehlt auf diesem Rechner"];
    assert_eq!(input.problems, told);
    let mut alone = input.clone();
    alone.problems.pop();
    is_away(&alone, &whole, tour, WAITS);
    let AwayRecording {
        activity,
        start,
        end,
        line,
        photos,
        ..
    } = &input.away.recordings[0];
    assert_eq!(*activity, Activity::Hike);
    assert_eq!(*start, clock("2026-06-10T10:00:00"));
    assert_eq!(*end, clock("2026-06-10T13:00:00"));
    assert!(*line == whole.tours[0].line);
    // Where it begins counts once for where home is.
    assert!(input.around.len() == whole.around.len() + 1);
    assert!(input.with_recordings_away().around == whole.around);
    let mut photos = photos.clone();
    photos.sort_unstable();
    assert_eq!(photos, sorted([own, missing, of_folder[0], of_folder[1]]));
    // However often it is looked at.
    assert_eq!(fingerprint(&s.gather(&of_2026())), fingerprint(&input));
    assert_ne!(fingerprint(&input), fingerprint(&whole));

    s.app.refresh_tour_values().unwrap();
    assert!(s.gather(&of_2026()) == whole);
}

#[test]
fn a_tour_that_cannot_be_read_is_away_with_its_photos() {
    let s = Setup::new();
    let tour = s.walk("2026-06-10T08:00:00Z", 180);
    s.attach(tour, "own", &says("2026:06:10 20:00:00"));
    s.folder("a", &[("noon.jpg", says("2026:06:10 12:00:00"))]);
    let whole = s.gather(&of_2026());
    s.change(DAMAGE, tour);
    let input = s.gather(&of_2026());
    is_away(&input, &whole, tour, UNREADABLE);
    assert!(input.away.recordings[0].line.is_empty());

    // Both at once is one reason.
    s.change(LOSE_VALUES, tour);
    is_away(&s.gather(&of_2026()), &whole, tour, UNREADABLE);
    s.change(MEND, tour);
    s.app.refresh_tour_values().unwrap();
    assert!(s.gather(&of_2026()) == whole);
}

#[test]
fn a_flight_that_cannot_be_read_is_away_with_its_photos() {
    let s = Setup::new();
    let recorded = s.igc();
    let by_hand = s.flight("2026-06-12", Some("2026-06-12T10:00:00Z"), Some(30));
    let all = from_to("2000-01-01", "2026-12-31");
    let day = s.gather(&all).flights[0].start.date();
    let noon = format!(
        "{}:{:02}:{:02} 12:00:00",
        day.year(),
        u8::from(day.month()),
        day.day()
    );
    s.attach(recorded, "own", &says(&noon));
    s.attach(by_hand, "other", &says("2026:06:12 12:10:00"));
    let whole = s.gather(&all);
    assert_eq!(whole.flights.len(), 2);
    assert!(
        whole
            .photos
            .iter()
            .all(|photo| photo.from != PhotoFrom::None)
    );
    for (flight, damage, mend) in [
        (recorded, DAMAGE_FLIGHT, MEND_FLIGHT),
        (recorded, DAMAGE, MEND),
        (by_hand, DAMAGE, MEND),
    ] {
        s.change(damage, flight);
        let input = s.gather(&all);
        is_away(&input, &whole, flight, UNREADABLE);
        assert_eq!(input.away.recordings[0].activity, Activity::Flight);
        s.change(mend, flight);
        assert!(s.gather(&all) == whole);
    }
}

#[test]
fn what_is_not_in_the_review_is_not_away_either() {
    let s = Setup::new();
    let other_year = s.walk("2025-06-10T08:00:00Z", 60);
    let deleted = s.walk("2026-06-10T08:00:00Z", 60);
    let doubtful = s.igc_of("sky-no-takeoff.igc");
    for tour in [other_year, deleted] {
        s.change(LOSE_VALUES, tour);
    }
    s.change(DAMAGE, doubtful);
    assert_eq!(s.gather(&of_2026()).away.recordings.len(), 1);
    s.app.delete_track(deleted).unwrap();
    let input = s.gather(&from_to("2026-01-01", "2026-12-31"));
    assert!(input.away.recordings.is_empty() && input.problems.is_empty());
    let all = s.gather(&from_to("2000-01-01", "2026-12-31"));
    let away = all.away.recordings.iter().map(|away| away.id);
    assert_eq!(away.collect::<Vec<_>>(), [other_year]);
    let no_tours = Asked {
        tours: false,
        ..from_to("2000-01-01", "2026-12-31")
    };
    assert!(s.gather(&no_tours).away.recordings.is_empty());
}

/// Its points say so: it does not come into a list because it has no values now.
#[test]
fn a_drive_without_values_still_stands_out() {
    let s = Setup::new();
    let drive = s.ride("2026-06-10T08:00:00Z", &[(90.0, 60)]);
    let photo = s.attach(drive, "own", &says("2026:06:10 10:30:00"));
    s.change(LOSE_VALUES, drive);
    let input = s.gather(&of_2026());
    assert!(input.away.recordings.is_empty() && input.problems.is_empty());
    assert_eq!(input.tours[0].standing, Standing::LeftOut);
    assert_eq!(of(&input, photo).from, PhotoFrom::None);
}

/// Changing it renews the list at once.
#[test]
fn a_tour_has_its_values_as_soon_as_it_has_another_sport() {
    let s = Setup::new();
    let tour = s.ride("2026-06-10T08:00:00Z", &[(20.0, 60)]);
    for sport in [Activity::Mtb, Activity::Hike, Activity::Bike] {
        s.app.set_track_activity(tour, sport).unwrap();
        let input = s.gather(&of_2026());
        assert!(input.away.recordings.is_empty() && input.problems.is_empty());
        assert_eq!((input.tours[0].id, input.tours[0].activity), (tour, sport));
        assert!(!input.tours[0].values.sections.is_empty());
    }
}
