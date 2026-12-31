//! What is kept out of a calendar and a review, whatever else there is.

use std::collections::HashSet;

use uuid::Uuid;

use super::Known;
use super::supply::same_time;
use crate::when::LocalTime;
use crate::work::Done;

/// Those that are none for a book, and all that show much the same at the same time:
/// whatever keeps the one out is on the other as well, also if nobody saw it there.
/// `is_same` adds to what the pictures tell.
pub(crate) fn kept_out(known: &[Known], is_same: impl Fn(&Known, &Known) -> bool) -> HashSet<Uuid> {
    let out: Vec<&Known> = known.iter().filter(|known| known.is_out()).collect();
    let is_same = |a: &Known, b: &Known| {
        let seen = a.measured.alike(&b.measured) && same_time(a.offer.taken, b.offer.taken);
        a.offer.id == b.offer.id || seen || is_same(a, b)
    };
    let known = known.iter();
    let known = known.filter(|known| out.iter().any(|out| is_same(known, out)));
    known.map(|known| known.offer.id).collect()
}

/// Those of `photos`, each with when it was taken, that a calendar was made without for
/// what is `done` of it: nobody is to be offered them for it later.
pub fn shown_as_out(done: &Done, photos: &[(Uuid, LocalTime)]) -> HashSet<Uuid> {
    let out: Vec<&(Uuid, LocalTime)> = photos.iter().filter(|(id, _)| done.is_out(*id)).collect();
    let is_same = |a: &(Uuid, LocalTime), b: &(Uuid, LocalTime)| {
        let measured = done.measured.get(&a.0).zip(done.measured.get(&b.0));
        a.0 == b.0 || same_time(a.1, b.1) && measured.is_some_and(|(a, b)| a.alike(b))
    };
    let photos = photos.iter();
    let photos = photos.filter(|photo| out.iter().any(|out| is_same(photo, out)));
    photos.map(|(id, _)| *id).collect()
}
