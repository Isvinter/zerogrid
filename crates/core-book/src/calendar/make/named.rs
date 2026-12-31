//! What a calendar or a review stores of the photos it names.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use uuid::Uuid;

use super::{CalendarPhoto, Known};
use crate::BookError;
use crate::calendar::colour::tones_of;
use crate::picture::read_whole_copy;
use crate::render::on_threads;

/// Each with the sheets or chapters it is for; and those whose copies are not as
/// they were made.
pub(crate) fn named_photos(
    named: &[(&Known, Vec<usize>)],
    weights: &HashMap<Uuid, f32>,
    copies: &Path,
) -> Result<(BTreeMap<Uuid, CalendarPhoto>, Vec<Uuid>), BookError> {
    let read = on_threads(named, |(known, months)| {
        let (offer, measured) = (&known.offer, &known.measured);
        let copy = copies.join(format!("{}.jpg", offer.id));
        let copy = match read_whole_copy(&copy, (measured.width, measured.height)) {
            Err(BookError::Picture(_)) => return Ok(Err(offer.id)),
            copy => copy?,
        };
        let photo = CalendarPhoto {
            taken: Some(offer.taken),
            width: measured.width,
            height: measured.height,
            middle: measured.middle,
            faces: offer.faces.clone(),
            weight: weights.get(&offer.id).copied().unwrap_or(0.0),
            crop: None,
            months: months.clone(),
            tones: tones_of(&copy),
        };
        Ok(Ok((offer.id, photo)))
    })?;
    let (mut photos, mut damaged) = (BTreeMap::new(), Vec::new());
    for photo in read {
        match photo {
            Ok((id, photo)) => drop(photos.insert(id, photo)),
            Err(id) => damaged.push(id),
        }
    }
    Ok((photos, damaged))
}
