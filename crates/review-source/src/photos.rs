//! The photos of the period, each content once, and what they were taken on.

use std::collections::HashMap;
use std::path::PathBuf;

use core_book::calendar::Offer;
use core_book::review::{AwayPhoto, AwayRecording, PhotoFrom, ReviewPhoto};
use core_book::{Description, LocalTime, Shows};
use core_storage::PhotoLabel;
use photo_library::{Label, Library, LibraryError, Owner, TourPrint};
use uuid::Uuid;

use crate::Asked;
use crate::folders::Folders;
use crate::missing::Missing;
use crate::people::People;
use crate::tours::Attached;
use crate::way::{OnWay, midnight, taken_on};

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
    /// Where the user put it, of what is in the review.
    on: Vec<PhotoFrom>,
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
            day: photo.day,
            place: photo.place,
            label,
            on: Vec::from_iter(Some(photo.from).filter(|from| *from != PhotoFrom::None)),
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
            on: Vec::new(),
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
        self.on.extend(other.on);
        self.always_outdoor |= other.always_outdoor;
    }

    /// That one of `on` it can be of: a photo can hang on a recording of another month.
    fn put_on<'w>(&self, ways: &'w [OnWay]) -> Option<&'w OnWay> {
        let fits = |way: &&OnWay| match (self.taken, self.day) {
            (Some(taken), _) => way.may_have(taken),
            (None, Some(day)) => way.may_have_day(day),
            (None, None) => true,
        };
        let mut on = self.on.iter();
        on.find_map(|from| ways.iter().filter(|way| way.from == *from).find(fits))
    }
}

/// Those with a day in the period, in the order of time; apart from them those whose file
/// is not there now.
pub fn chosen(
    found: Vec<Found>,
    ways: &[OnWay],
    people: &People,
    asked: &Asked,
    missing: &mut Missing,
) -> (Vec<ReviewPhoto>, Vec<AwayPhoto>) {
    let (mut photos, mut away) = (Vec::new(), Vec::new());
    for photo in found {
        let Some(taken) = photo.taken.or(photo.day) else {
            missing.undated_photos += 1;
            continue;
        };
        if !asked.has(taken.date()) {
            continue;
        }
        let put_on = photo.put_on(ways);
        // What the user put on a recording that is not in the review stays with that.
        let is_free = !photo.attached || !photo.on.is_empty();
        let from = match (put_on, photo.taken) {
            (Some(way), _) => way.from,
            (None, Some(taken)) if is_free => taken_on(ways, taken, photo.place),
            (None, _) => PhotoFrom::None,
        };
        let Some(file) = photo.file else {
            // Of a folder it was told that it is not connected.
            missing.files += usize::from(photo.attached);
            let id = photo.id;
            away.push(AwayPhoto { id, taken, from });
            continue;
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
            // A place far away would be told as one of the recording.
            place: (photo.place).filter(|at| put_on.is_none_or(|way| way.may_be_at(*at))),
            from,
            always_outdoor: photo.always_outdoor,
            words: label.map_or_else(Vec::new, |label| label.words.clone()),
            sentence: photo.label.map_or_else(String::new, |label| label.sentence),
        });
    }
    photos.sort_by_key(|photo| (photo.offer.taken, photo.offer.id));
    away.sort_by_key(|photo| (photo.taken, photo.id));
    (photos, away)
}

/// Tells each recording that is away what was taken on it. Meanwhile that is on none.
pub fn take_to(
    recordings: &mut [AwayRecording],
    photos: &mut [ReviewPhoto],
    away: &mut [AwayPhoto],
) {
    let photos = photos.iter_mut();
    let photos = photos.map(|photo| (photo.offer.id, &mut photo.from));
    let away = away.iter_mut().map(|photo| (photo.id, &mut photo.from));
    for (id, from) in photos.chain(away) {
        let (PhotoFrom::Tour(on) | PhotoFrom::Flight(on)) = *from else {
            continue;
        };
        if let Some(recording) = recordings.iter_mut().find(|recording| recording.id == on) {
            recording.photos.push(id);
            *from = PhotoFrom::None;
        }
    }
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
