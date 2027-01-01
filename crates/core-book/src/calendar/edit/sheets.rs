//! What is chosen anew when the photos of a sheet change.

use uuid::Uuid;

use super::choice::{self, OnPage, cut_after, in_fields, shots};
use crate::calendar::{Calendar, Cut, Page, arrange};

/// The photos of a sheet in the order of the fields of `cut`, and what that costs.
fn arranged(calendar: &Calendar, sheet: usize, cut: Cut) -> (OnPage, f32) {
    let shots = shots(&calendar.photos, &calendar.sheets[sheet].photos);
    let (order, cost) = arrange(&shots, cut);
    (in_fields(&shots, &order, cut), cost)
}

/// Gives a sheet the cut that suits its photos, of which it has as many as it is to
/// have fields.
pub(super) fn set_anew(calendar: &mut Calendar, sheet: usize) {
    let beside = [sheet.checked_sub(1), Some(sheet + 1)]
        .into_iter()
        .flatten();
    let beside = beside.filter_map(|at| Some(calendar.sheets.get(at)?.cut));
    let beside: Vec<Cut> = beside.collect();
    let now = &calendar.sheets[sheet];
    let best = choice::best_cut(now.cut, now.photos.len(), &beside, |cut| {
        arranged(calendar, sheet, cut)
    });
    if let Some(best) = best {
        (calendar.sheets[sheet].cut, calendar.sheets[sheet].photos) = best;
    }
}

/// Gives a sheet the next cut for as many photos; `false`: there is no other one.
pub(super) fn next_cut(calendar: &mut Calendar, sheet: usize) -> bool {
    let now = calendar.sheets[sheet].cut;
    let next = cut_after(now);
    let photos = arranged(calendar, sheet, next).0;
    (calendar.sheets[sheet].cut, calendar.sheets[sheet].photos) = (next, photos);
    next != now
}

/// Notes for each photo of a sheet its month, if that is another one.
pub(super) fn tell_months(calendar: &mut Calendar, sheet: usize) {
    let (_, month) = calendar.month(sheet);
    let from = |photo: &Option<Uuid>| {
        let date = calendar.photos.get(photo.as_ref()?)?.taken?.date();
        let taken = (date.year(), u8::from(date.month()));
        (taken.1 != month).then_some(taken)
    };
    let from = calendar.sheets[sheet].photos.iter().map(from).collect();
    calendar.sheets[sheet].from = from;
}

/// The best of the photos kept for a sheet that stand nowhere.
pub(super) fn best_spare(calendar: &Calendar, sheet: usize) -> Option<Uuid> {
    let pages = calendar.pages().collect::<Vec<Page>>().into_iter();
    let standing = pages.flat_map(|page| calendar.on_page(page)).flatten();
    let standing: Vec<Uuid> = standing.collect();
    choice::best_spare(&calendar.photos, &standing, sheet)
}
