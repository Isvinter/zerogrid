//! The same photo under two ids: its file in two places, or a smaller copy that
//! a messenger sent. Only one of them is for the calendar.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::Path;

use uuid::Uuid;

use super::{Known, Offer};
use crate::BookError;
use crate::calendar::shortlist::has_clock;
use crate::picture::{Measured, bytes_of};

/// Two photos have the same shape if their proportions differ by less.
const SAME_SHAPE: f32 = 0.01;
/// So many days after its original a copy can have been sent.
const SENT_DAYS: i32 = 30;
/// By how many bits the prints of a photo and its copy of another day differ at
/// most: another photo of the same view differs by more.
const SENT_BITS: u32 = 2;

/// Which of `listed` show what another one shows, each with the one to stand
/// for both. That one is in no other pair as the copy. `copies` has the copy of
/// each photo.
pub(super) fn doubles(listed: &[Known], copies: &Path) -> Result<Vec<(Uuid, Uuid)>, BookError> {
    let mut photos: Vec<&Known> = listed.iter().collect();
    photos.sort_by_cached_key(|photo| {
        let (offer, measured) = (&photo.offer, &photo.measured);
        (
            // So each comes behind its original.
            Reverse(u64::from(measured.width) * u64::from(measured.height)),
            // Of the same file that of which most is known.
            !has_clock(offer.taken),
            Reverse((offer.persons.len(), offer.faces.len())),
            offer.taken,
            offer.id,
        )
    });
    // For each the place of the one that stands for it.
    let mut stands: Vec<usize> = Vec::with_capacity(photos.len());
    for (at, photo) in photos.iter().enumerate() {
        let before = &photos[..at];
        let mut original = None;
        for (place, other) in before.iter().enumerate() {
            if same_content(photo, other, copies)? {
                original = Some(place);
                break;
            }
        }
        let original = original.or_else(|| {
            let originals = (0..at).filter(|&other| is_copy_of(photo, before[other]));
            originals.min_by_key(|&other| bits_apart(&photo.measured, &before[other].measured))
        });
        stands.push(original.map_or(at, |original| stands[original]));
    }
    let pairs = stands.into_iter().enumerate();
    let pairs = pairs.filter(|(at, stands)| at != stands);
    let id = |at: usize| photos[at].offer.id;
    Ok(pairs.map(|(at, stands)| (id(at), id(stands))).collect())
}

/// Takes the copies of these `pairs` out of `offers`. Whom only the copy was
/// known to show, the original shows from now on.
pub(super) fn leave_out(pairs: &[(Uuid, Uuid)], offers: &mut Vec<Offer>) {
    let pairs: HashMap<Uuid, Uuid> = pairs.iter().copied().collect();
    let mut copies: HashMap<Uuid, Vec<Offer>> = HashMap::new();
    for copy in offers.extract_if(.., |offer| pairs.contains_key(&offer.id)) {
        copies.entry(pairs[&copy.id]).or_default().push(copy);
    }
    for offer in offers {
        let mut copies = copies.remove(&offer.id).unwrap_or_default();
        copies.sort_by_key(|copy| copy.id);
        for copy in copies {
            learn_from(&copy, offer);
        }
    }
}

fn learn_from(copy: &Offer, original: &mut Offer) {
    for person in &copy.persons {
        if !original.persons.contains(person) {
            original.persons.push(*person);
        }
    }
    for face in &copy.faces {
        if !original.faces.iter().any(|known| is_on(face, known)) {
            original.faces.push(*face);
        }
    }
    original.people = original.people.max(copy.people);
    original.shows = original.shows.or(copy.shows);
}

/// Whether two boxes, found in two sizes of a photo, are of the same face: the
/// middle of the one is in the other.
fn is_on(&[x, y, w, h]: &[f32; 4], other: &[f32; 4]) -> bool {
    let (x, y) = (x + w / 2.0, y + h / 2.0);
    let [left, top, w, h] = *other;
    (left..=left + w).contains(&x) && (top..=top + h).contains(&y)
}

/// Whether both are of the same file. What was measured alone does not tell: it
/// can be equal for two photos.
fn same_content(a: &Known, b: &Known, copies: &Path) -> Result<bool, BookError> {
    if a.measured != b.measured {
        return Ok(false);
    }
    let copy = |photo: &Known| bytes_of(&copies.join(format!("{}.jpg", photo.offer.id)));
    Ok(copy(a)? == copy(b)?)
}

/// Whether `copy` is a smaller copy of `original`: of the same shape, and it
/// looks the same and is of the same moment or day. A messenger drops the hour
/// and says when it was sent, so it may be of a later day if it looks no
/// different at all.
fn is_copy_of(copy: &Known, original: &Known) -> bool {
    let shape = |measured: &Measured| measured.width as f32 / measured.height as f32;
    let (large, small) = (&original.measured, &copy.measured);
    let is_smaller = small.width < large.width
        && small.height < large.height
        && (shape(small) / shape(large) - 1.0).abs() < SAME_SHAPE;
    if !is_smaller {
        return false;
    }
    let (taken, of_copy) = (original.offer.taken, copy.offer.taken);
    let day = |taken: crate::LocalTime| taken.date().to_julian_day();
    match day(of_copy) - day(taken) {
        _ if of_copy == taken => small.alike(large),
        _ if has_clock(of_copy) => false,
        0 => small.alike(large),
        1..=SENT_DAYS => bits_apart(small, large) <= SENT_BITS,
        _ => false,
    }
}

fn bits_apart(a: &Measured, b: &Measured) -> u32 {
    (a.print ^ b.print).count_ones()
}

#[cfg(test)]
mod tests;
