//! The photos of the period, each content once, and what they were taken on.

use std::collections::HashMap;
use std::path::PathBuf;

use core_book::calendar::Offer;
use core_book::review::{PhotoFrom, ReviewPhoto};
use core_book::{Description, LocalTime, Shows};
use core_storage::PhotoLabel;
use photo_library::{Label, Library, LibraryError, Owner, TourPrint};
use uuid::Uuid;

use crate::Asked;
use crate::folders::Folders;
use crate::missing::Missing;
use crate::people::People;
use crate::tours::{Attached, midnight};
use crate::way::{OnWay, taken_on};

/// A content, wherever it is. Without `Debug`: it is private.
pub struct Found {
    /// Of a photo of a tour or a flight, if it is one, as Base has it.
    id: Uuid,
    print: Option<[u8; 32]>,
    file: Option<PathBuf>,
    /// With the time of day.
    taken: Option<LocalTime>,
    /// Midnight, where only that is known.
    day: Option<LocalTime>,
    place: Option<[f64; 2]>,
    label: Option<Description>,
    from: PhotoFrom,
    always_outdoor: bool,
    /// Whether it is of a tour or a flight.
    attached: bool,
}

/// The photos of the recordings and of the folders that are asked for.
pub fn merged(
    mut attached: Vec<Attached>,
    mut labels: HashMap<Uuid, PhotoLabel>,
    folders: &Folders,
    library: &Library,
    owner: Owner,
    asked: &Asked,
) -> Result<Vec<Found>, LibraryError> {
    let known = library.tour_prints(owner)?;
    // Of several the one counts whose recording is in the review.
    attached.sort_by_key(|photo| (photo.from == PhotoFrom::None, photo.id));
    let mut found: Vec<Found> = Vec::new();
    let mut places: HashMap<[u8; 32], usize> = HashMap::new();
    for photo in attached {
        let known = known.get(&photo.id).copied();
        let print = match &photo.file {
            Some(file) => known
                .filter(|known| known.is_of(file))
                .or_else(|| TourPrint::read(file)),
            // Without the file, what is known of it holds.
            None => known,
        };
        let print = print.map(|print| print.print);
        let label = labels.remove(&photo.id).map(of_tour);
        let photo = Found {
            id: photo.id,
            print,
            file: photo.file,
            taken: photo.taken,
            day: Some(photo.day),
            place: photo.place,
            label,
            from: photo.from,
            always_outdoor: false,
            attached: true,
        };
        let at = print.map_or(found.len(), |print| {
            *places.entry(print).or_insert(found.len())
        });
        match found.get_mut(at) {
            Some(first) => first.add(photo),
            None => found.push(photo),
        }
    }
    for photo in &folders.photos {
        let file = folders.file(photo).map(PathBuf::from);
        let taken = photo.taken;
        let time = |day_only| {
            let taken = taken.filter(|taken| taken.day_only == day_only);
            taken.map(|taken| LocalTime(taken.local_ms))
        };
        let of_folder = Found {
            id: photo.id,
            print: Some(photo.print),
            file,
            taken: time(false),
            day: time(true).map(midnight),
            place: photo.place,
            label: photo.label.clone().map(of_library),
            from: PhotoFrom::None,
            always_outdoor: (photo.folders.iter()).any(|id| asked.always_outdoor.contains(id)),
            attached: false,
        };
        match places.get(&photo.print) {
            Some(at) => found[*at].add(of_folder),
            None if photo.folders.iter().any(|id| asked.has_folder(id)) => found.push(of_folder),
            None => {}
        }
    }
    Ok(found)
}

impl Found {
    /// Another photo with the same content: what is not known of this one, it says.
    fn add(&mut self, other: Found) {
        // Which recordings are in the review changes with the period, the id does not.
        if other.attached {
            self.id = self.id.min(other.id);
        }
        self.file = self.file.take().or(other.file);
        self.taken = self.taken.or(other.taken);
        // A day in the name of a file is better than that of the tour.
        self.day = match other.attached {
            true => self.day,
            false => other.day.or(self.day),
        };
        self.place = self.place.or(other.place);
        self.label = self.label.take().or(other.label);
        self.always_outdoor |= other.always_outdoor;
    }
}

/// Those with a day in the period and a file, in the order of time.
pub fn chosen(
    found: Vec<Found>,
    ways: &[OnWay],
    people: &People,
    asked: &Asked,
    missing: &mut Missing,
) -> Vec<ReviewPhoto> {
    let mut photos = Vec::new();
    for photo in found {
        let Some(taken) = photo.taken.or(photo.day) else {
            missing.undated_photos += 1;
            continue;
        };
        if !asked.has(taken.date()) {
            continue;
        }
        let Some(file) = photo.file else {
            // Of a folder it was told that it is not connected.
            missing.files += usize::from(photo.attached);
            continue;
        };
        let from = match photo.taken {
            // Where the user put it, also if that is not in the review.
            _ if photo.attached => photo.from,
            Some(taken) => taken_on(ways, taken, photo.place),
            None => PhotoFrom::None,
        };
        let print = photo.print.as_ref();
        let label = photo.label.as_ref();
        photos.push(ReviewPhoto {
            offer: Offer {
                id: photo.id,
                file,
                taken,
                persons: print.map_or_else(Vec::new, |print| people.persons(print)),
                faces: print.map_or_else(Vec::new, |print| people.faces(print)),
                people: label.map_or(0, |label| label.people),
                shows: label.map(|label| label.shows),
            },
            place: photo.place,
            from,
            always_outdoor: photo.always_outdoor,
            words: label.map_or_else(Vec::new, |label| label.words.clone()),
            sentence: photo.label.map_or_else(String::new, |label| label.sentence),
        });
    }
    photos.sort_by_key(|photo| (photo.offer.taken, photo.offer.id));
    photos
}

fn of_tour(label: PhotoLabel) -> Description {
    described(&label.kind, label.people, label.words, label.sentence)
}

fn of_library(label: Label) -> Description {
    described(&label.kind, label.people, label.words, label.sentence)
}

fn described(kind: &str, people: u32, words: Vec<String>, sentence: String) -> Description {
    Description {
        // A kind of a newer version of Base.
        shows: kind.parse().unwrap_or(Shows::Other),
        people,
        words,
        sentence,
    }
}
