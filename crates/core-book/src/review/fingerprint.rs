//! Whether a list is still that of the year.

use core_stats::{FlightInput, TourInput};
use serde::Serialize;
use uuid::Uuid;

use super::home::{home, is_unsure};
use super::{
    AwayPhoto, AwayRecording, LinePoint, PhotoFrom, ReviewFlight, ReviewInput, ReviewPhoto,
    ReviewTour,
};
use crate::calendar::Offer;

const NAMESPACE: Uuid = Uuid::from_u128(0x8a4e_19d3_6f27_4c58_b0c1_3e95_d2f8_7a61);

/// Another one as soon as anything a list or a book is made from is another. In whatever
/// order it comes, it is the same.
///
/// What is around the year only counts by where home is, else each photo of the next year
/// would change it. What nobody finds in a list or a book does not count.
pub fn fingerprint(input: &ReviewInput) -> Uuid {
    let ReviewInput {
        tours,
        flights,
        photos,
        away,
        around: _,
        out: _,
        unlabelled,
        problems: _,
    } = input;
    let mut key = Key::default();
    key.add(&(home(input), is_unsure(input), unlabelled));
    key.all(tours.iter().map(of_tour));
    key.all(flights.iter().map(of_flight));
    key.all(photos.iter().map(of_photo));
    // A list may have them, and has to learn when they are deleted.
    if !away.photos.is_empty() {
        key.all(away.photos.iter().map(of_away));
    }
    // Not to be taken for photos that are away.
    if !away.recordings.is_empty() {
        key.add(&"recordings");
        key.all(away.recordings.iter().map(of_away_recording));
    }
    key.done()
}

fn of_tour(tour: &ReviewTour) -> Uuid {
    let ReviewTour {
        id,
        activity,
        start,
        end,
        line,
        values,
        notes,
        standing,
    } = tour;
    let TourInput {
        id: _,
        name: _,
        sections,
        energy_kcal: _,
    } = values;
    let mut key = Key::default();
    key.add(&(id, activity, start, end, sections, notes, *standing as u8));
    key.line(line);
    key.done()
}

fn of_flight(flight: &ReviewFlight) -> Uuid {
    let ReviewFlight {
        start,
        end,
        line,
        values,
    } = flight;
    let FlightInput {
        id,
        label: _,
        at_ms,
        day,
        duration_s,
        max_altitude_m,
        path_m,
        max_climb_mps,
        min_climb_mps,
        site: _,
    } = values;
    let mut key = Key::default();
    key.add(&(id, start, end, at_ms, day, duration_s));
    key.add(&(max_altitude_m, path_m, max_climb_mps, min_climb_mps));
    key.line(line);
    key.done()
}

fn of_photo(photo: &ReviewPhoto) -> Uuid {
    let ReviewPhoto {
        offer,
        place,
        words,
        sentence,
        from,
        always_outdoor,
    } = photo;
    let Offer {
        id,
        file,
        taken,
        persons,
        faces,
        people,
        shows,
    } = offer;
    let from = number_of(from);
    let shows = shows.map(|shows| shows as u8);
    let mut key = Key::default();
    key.add(&(id, taken, persons, faces, people, shows));
    key.add(&(place, words, sentence, from, always_outdoor));
    key.0.extend(file.as_os_str().as_encoded_bytes());
    key.done()
}

fn of_away(photo: &AwayPhoto) -> Uuid {
    let AwayPhoto { id, taken, from } = photo;
    let mut key = Key::default();
    key.add(&(id, taken, number_of(from)));
    key.done()
}

fn of_away_recording(recording: &AwayRecording) -> Uuid {
    let AwayRecording {
        id,
        activity,
        start,
        end,
        line,
        notes,
        photos,
    } = recording;
    let mut key = Key::default();
    key.add(&(id, activity, start, end, notes));
    key.all(photos.iter().copied());
    key.line(line);
    key.done()
}

fn number_of(from: &PhotoFrom) -> (u8, Option<&Uuid>) {
    match from {
        PhotoFrom::Tour(id) => (1, Some(id)),
        PhotoFrom::Flight(id) => (2, Some(id)),
        PhotoFrom::LeftOut => (3, None),
        PhotoFrom::None => (0, None),
    }
}

/// What a fingerprint is of.
#[derive(Default)]
struct Key(Vec<u8>);

impl Key {
    /// Each value ends where the next one begins, as JSON does.
    fn add(&mut self, value: &impl Serialize) {
        // Numbers, texts and lists of them always can be written.
        let written = serde_json::to_vec(value).unwrap_or_default();
        self.0.extend(written);
    }

    /// Lines are long, and as text they would take longest.
    fn line(&mut self, line: &[LinePoint]) {
        for LinePoint { at, ele, time } in line {
            self.0
                .extend(at.iter().flat_map(|degrees| degrees.to_le_bytes()));
            self.0.extend(ele.unwrap_or(f32::NAN).to_le_bytes());
            self.0
                .extend(time.map_or(i64::MIN, |time| time.0).to_le_bytes());
        }
    }

    fn all(&mut self, of_each: impl Iterator<Item = Uuid>) {
        let mut of_each: Vec<Uuid> = of_each.collect();
        of_each.sort_unstable();
        self.add(&of_each);
    }

    fn done(self) -> Uuid {
        Uuid::new_v5(&NAMESPACE, &self.0)
    }
}

#[cfg(test)]
mod tests;
