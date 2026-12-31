//! Which photos a finished calendar or review keeps.

use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use uuid::Uuid;

use super::{Calendar, CalendarPhoto};
use crate::BookError;
use crate::calendar::plan::SPARE;
use crate::store::PHOTOS;

/// Leaves the photos on the pages and for each month at most 8 to exchange them
/// for, those that weigh most, and deletes all other copies in the folder
/// `photos` of `dir`.
///
/// A calendar as `produce_calendar` gives it names no others, so nothing of it
/// changes. Store it before: if the program ends in between, there are only
/// copies left over, which go the next time.
pub(in crate::calendar) fn tidy_copies(
    calendar: &mut Calendar,
    dir: &Path,
) -> Result<(), BookError> {
    let on_pages: HashSet<Uuid> = calendar
        .pages()
        .flat_map(|page| calendar.photos_on(page).map(|(id, _)| id))
        .collect();
    keep_best(&mut calendar.photos, &on_pages);
    delete_others(&calendar.photos, &dir.join(PHOTOS))
}

/// Leaves of the photos beside those on the pages at most 8 for each month of a calendar
/// or chapter of a review: those that weigh most.
pub(crate) fn keep_best(photos: &mut BTreeMap<Uuid, CalendarPhoto>, on_pages: &HashSet<Uuid>) {
    let spare = photos.iter();
    let spare = spare.filter(|(id, _)| !on_pages.contains(*id));
    let mut months: BTreeMap<usize, Vec<(Uuid, &CalendarPhoto)>> = BTreeMap::new();
    for (&id, photo) in spare {
        for month in &photo.months {
            months.entry(*month).or_default().push((id, photo));
        }
    }
    let mut kept: BTreeMap<Uuid, Vec<usize>> = BTreeMap::new();
    for (month, mut photos) in months {
        photos.sort_by(heaviest_first);
        for (id, _) in photos.into_iter().take(SPARE) {
            kept.entry(id).or_default().push(month);
        }
    }
    photos.retain(|id, photo| {
        if let Some(months) = kept.remove(id) {
            photo.months = months;
            return true;
        }
        on_pages.contains(id)
    });
}

fn heaviest_first(a: &(Uuid, &CalendarPhoto), b: &(Uuid, &CalendarPhoto)) -> Ordering {
    let by_weight = b.1.weight.total_cmp(&a.1.weight);
    by_weight.then(a.0.cmp(&b.0))
}

/// Deletes the copies in `copies` that are of none of these photos, also those a crash
/// left half written.
pub(crate) fn delete_others<T>(photos: &BTreeMap<Uuid, T>, copies: &Path) -> Result<(), BookError> {
    let failed = |e: std::io::Error| {
        BookError::Io(format!("the copies of the photos cannot be tidied: {e}"))
    };
    for file in std::fs::read_dir(copies).map_err(failed)? {
        let file = file.map_err(failed)?;
        let name = file.file_name();
        let name = name.to_string_lossy();
        // `<id>.jpg`, or `<id>.<process>.part`. All else is not of ours.
        let Some((id, end)) = name.split_once('.') else {
            continue;
        };
        let Ok(id) = Uuid::parse_str(id) else {
            continue;
        };
        if end != "jpg" || !photos.contains_key(&id) {
            std::fs::remove_file(file.path()).map_err(failed)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
