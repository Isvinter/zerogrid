//! What is chosen anew when the photos of a sheet change.

use std::cmp::Reverse;

use uuid::Uuid;

use crate::calendar::plan::{ALIKE, close};
use crate::calendar::shortlist::has_clock;
use crate::calendar::{Calendar, CalendarPhoto, Cut, Page, Shot, arrange};

/// Less than this is no reason for another cut, as for the same one in a mirror.
const GAIN: f32 = 1e-3;

/// The photos of a sheet in the order of the fields of `cut`, and what that costs.
/// Those behind the photos stay empty.
fn arranged(calendar: &Calendar, sheet: usize, cut: Cut) -> (Vec<Option<Uuid>>, f32) {
    let photos = calendar.sheets[sheet].photos.iter().flatten();
    let shots = photos.filter_map(|id| Some(calendar.photos.get(id)?.shot(*id)));
    let shots: Vec<Shot> = shots.collect();
    let (order, cost) = arrange(&shots, cut);
    let mut on: Vec<Option<Uuid>> = order.into_iter().map(|at| Some(shots[at].id)).collect();
    on.resize(cut.count(), None);
    (on, cost)
}

/// Gives a sheet the cut that suits its photos, of which it has as many as it is to
/// have fields. As in the plan, two sheets in a row get cuts that differ, unless a
/// face would be cut for that.
pub(super) fn set_anew(calendar: &mut Calendar, sheet: usize) {
    let beside = [sheet.checked_sub(1), Some(sheet + 1)]
        .into_iter()
        .flatten();
    let beside = beside.filter_map(|at| Some(calendar.sheets.get(at)?.cut));
    let beside: Vec<Cut> = beside.collect();
    let now = &calendar.sheets[sheet];
    let all = Cut::of(now.photos.len());
    // The one it has first, so that it is not turned around for nothing.
    let had = all.iter().filter(|cut| **cut == now.cut);
    let mut best: Option<(Cut, Vec<Option<Uuid>>, f32)> = None;
    for &cut in had.chain(all) {
        let (photos, mut cost) = arranged(calendar, sheet, cut);
        if beside.iter().any(|other| other.alike(cut)) {
            cost += ALIKE;
        }
        if best.as_ref().is_none_or(|(.., least)| cost + GAIN < *least) {
            best = Some((cut, photos, cost));
        }
    }
    if let Some((cut, photos, _)) = best {
        (calendar.sheets[sheet].cut, calendar.sheets[sheet].photos) = (cut, photos);
    }
}

/// Gives a sheet the next cut for as many photos; `false`: there is no other one.
pub(super) fn next_cut(calendar: &mut Calendar, sheet: usize) -> bool {
    let now = calendar.sheets[sheet].cut;
    let all = Cut::of(now.count());
    let at = all.iter().position(|cut| *cut == now);
    let next = all[at.map_or(0, |at| (at + 1) % all.len())];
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

/// Of the photos kept for a sheet that stand nowhere the one that weighs most; one of
/// a moment that is in the calendar already only if there is no other.
pub(super) fn best_spare(calendar: &Calendar, sheet: usize) -> Option<Uuid> {
    let pages = calendar.pages().collect::<Vec<Page>>().into_iter();
    let standing: Vec<Uuid> = pages
        .flat_map(|page| calendar.on_page(page))
        .flatten()
        .collect();
    let time = |photo: &CalendarPhoto| photo.taken.filter(|taken| has_clock(*taken));
    let there = standing
        .iter()
        .filter_map(|id| time(calendar.photos.get(id)?));
    let there: Vec<i64> = there.map(|taken| taken.0).collect();
    let is_there = |photo: &CalendarPhoto| {
        let at = time(photo);
        at.is_some_and(|at| there.iter().any(|other| close(at.0, *other)))
    };
    let spare = calendar.photos.iter();
    let spare = spare.filter(|(id, p)| p.months.contains(&sheet) && !standing.contains(id));
    let best = spare.min_by(|(_, a), (_, b)| {
        let moments = is_there(a).cmp(&is_there(b));
        moments.then(b.weight.total_cmp(&a.weight))
    });
    best.map(|(id, _)| *id)
}

/// Takes from a sheet the photos that weigh least, until there are `count`; of equal
/// ones the last.
pub(super) fn drop_lightest(calendar: &mut Calendar, sheet: usize, count: usize) {
    let photos = &calendar.photos;
    let on = &mut calendar.sheets[sheet].photos;
    while on.len() > count {
        let weight = |id: &Option<Uuid>| {
            let known = id.and_then(|id| photos.get(&id));
            // An empty field is the first to go.
            known.map_or(f32::NEG_INFINITY, |photo| photo.weight)
        };
        let places = (0..on.len()).map(|at| (at, weight(&on[at])));
        let lightest =
            places.min_by(|a, b| a.1.total_cmp(&b.1).then(Reverse(a.0).cmp(&Reverse(b.0))));
        if let Some((at, _)) = lightest {
            on.remove(at);
        }
    }
}
