//! What is chosen anew when the photos of a page change, for a calendar as for a review:
//! a cut, which photo comes and which one goes.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use uuid::Uuid;

use crate::calendar::plan::{ALIKE, close};
use crate::calendar::shortlist::has_clock;
use crate::calendar::{CalendarPhoto, Cut, Shot};

/// Less than this is no reason for another cut, as for the same one in a mirror.
const GAIN: f32 = 1e-3;

/// All a calendar or a review knows.
pub(crate) type Photos = BTreeMap<Uuid, CalendarPhoto>;
/// What a page has in the order of its fields; `None` is an empty one.
pub(crate) type OnPage = Vec<Option<Uuid>>;

/// The photos of a page, to be arranged.
pub(crate) fn shots(photos: &Photos, on: &[Option<Uuid>]) -> Vec<Shot> {
    let on = on.iter().flatten();
    let shots = on.filter_map(|id| Some(photos.get(id)?.shot(*id)));
    shots.collect()
}

/// As an arrangement says which of `shots` each field of `cut` gets. Those behind them
/// stay empty.
pub(crate) fn in_fields(shots: &[Shot], order: &[usize], cut: Cut) -> OnPage {
    let mut on: OnPage = order.iter().map(|at| Some(shots[*at].id)).collect();
    on.resize(cut.count(), None);
    on
}

/// Of the cuts for so many photos the one that suits those of a page, with them in its
/// fields. `arranged` says how they lie in a cut and what that costs. As in the plan, two
/// pages in a row get cuts that differ, unless a face would be cut for that: `beside` are
/// those before and behind it.
pub(crate) fn best_cut(
    now: Cut,
    count: usize,
    beside: &[Cut],
    arranged: impl Fn(Cut) -> (OnPage, f32),
) -> Option<(Cut, OnPage)> {
    let all = Cut::of(count);
    // The one it has first, so that it is not turned around for nothing.
    let had = all.iter().filter(|cut| **cut == now);
    let mut best: Option<(Cut, OnPage, f32)> = None;
    for &cut in had.chain(all) {
        let (photos, mut cost) = arranged(cut);
        if beside.iter().any(|other| other.alike(cut)) {
            cost += ALIKE;
        }
        if best.as_ref().is_none_or(|(.., least)| cost + GAIN < *least) {
            best = Some((cut, photos, cost));
        }
    }
    best.map(|(cut, photos, _)| (cut, photos))
}

/// The next cut for as many photos, the first again after the last; the same if there is
/// no other one.
pub(crate) fn cut_after(now: Cut) -> Cut {
    let all = Cut::of(now.count());
    let at = all.iter().position(|cut| *cut == now);
    all[at.map_or(0, |at| (at + 1) % all.len())]
}

/// Of the photos kept for a sheet or a chapter that are not `standing` the one that
/// weighs most; one of a moment that is there already only if there is no other.
pub(crate) fn best_spare(photos: &Photos, standing: &[Uuid], list: usize) -> Option<Uuid> {
    let time = |photo: &CalendarPhoto| photo.taken.filter(|taken| has_clock(*taken));
    let there = standing.iter().filter_map(|id| time(photos.get(id)?));
    let there: Vec<i64> = there.map(|taken| taken.0).collect();
    let is_there = |photo: &CalendarPhoto| {
        let at = time(photo);
        at.is_some_and(|at| there.iter().any(|other| close(at.0, *other)))
    };
    let spare = photos.iter();
    let spare = spare.filter(|(id, p)| p.months.contains(&list) && !standing.contains(id));
    let best = spare.min_by(|(_, a), (_, b)| {
        let moments = is_there(a).cmp(&is_there(b));
        moments.then(b.weight.total_cmp(&a.weight))
    });
    best.map(|(id, _)| *id)
}

/// Takes from a page the photos that weigh least, until there are `count`; of equal ones
/// the last.
pub(crate) fn drop_lightest(photos: &Photos, on: &mut OnPage, count: usize) {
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

/// Whether a photo that leaves, with its field, goes to the page of one that comes, with
/// the field for that.
type Rule<'a, P> = &'a dyn Fn((usize, Uuid), (usize, P)) -> bool;

/// Where the photos of a page go that gets back those it was made with: to the fields of
/// other pages where those stand by now. `None` for a field nothing is left for.
///
/// `now` is what the page has and `wanted` what it gets, `place_of` says where a photo
/// stands, `is_home` whether it was made for a page.
pub(crate) fn exchanged<P: Copy + PartialEq>(
    page: P,
    now: &[Option<Uuid>],
    wanted: &[Option<Uuid>],
    place_of: impl Fn(Uuid) -> Option<(P, usize)>,
    is_home: impl Fn(Uuid, P) -> bool,
) -> Vec<((P, usize), Option<Uuid>)> {
    // What stands here and has to go, with its field.
    let mut leaving: Vec<(usize, Uuid)> = Vec::new();
    for (field, photo) in now.iter().enumerate() {
        let photo = photo.filter(|photo| !wanted.contains(&Some(*photo)));
        leaving.extend(photo.map(|photo| (field, photo)));
    }
    // What is to stand here and stands on another page: its field here, and there.
    let mut coming: Vec<(usize, (P, usize))> = Vec::new();
    for (field, photo) in wanted.iter().enumerate() {
        let from = photo.and_then(&place_of);
        coming.extend(from.filter(|(on, _)| *on != page).map(|from| (field, from)));
    }
    // Best a photo goes home, then to where the one of its field was.
    let rules: [Rule<P>; 3] = [
        &|(_, photo), (_, to)| is_home(photo, to),
        &|(field, _), (other, _)| field == other,
        &|_, _| true,
    ];
    let mut moved = Vec::new();
    for fits in rules {
        let mut left = Vec::new();
        for (field, (to, at)) in coming {
            match leaving.iter().position(|out| fits(*out, (field, to))) {
                Some(out) => moved.push(((to, at), Some(leaving.remove(out).1))),
                None => left.push((field, (to, at))),
            }
        }
        coming = left;
    }
    moved.extend(coming.into_iter().map(|(_, from)| (from, None)));
    moved
}
