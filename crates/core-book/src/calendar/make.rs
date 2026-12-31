//! Makes a calendar from the photos there are, so that it can be stopped at any
//! time and go on later from what is finished.

mod copying;
mod doubles;
mod judging;
mod named;
mod tidy;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(crate) use self::copying::{Copied, copy_listed, forget_damaged};
pub(crate) use self::judging::judge_known;
pub(crate) use self::named::named_photos;
pub(super) use self::tidy::tidy_copies;
pub(crate) use self::tidy::{delete_others, keep_best};

use self::judging::{give_marks, judge_photos, to_judge};
use super::plan::{kept_out, weights};
use super::{
    CALENDAR_VERSION, Calendar, CalendarPhoto, CoverSheet, Holidays, Known, MonthSheet, Offer,
    OwnDay, Page, Plan, PlannedSheet, Wanted, choose_colours, plan, shortlist,
};
use crate::BookError;
use crate::kept_out::{KeptOut, unchecked};
use crate::model::Judge;
use crate::store::PHOTOS;
use crate::work::{Done, Halt, Run};

/// The most characters of the title, and of the line below it.
pub const COVER_CHARS: usize = 80;

/// What the user wants to have made.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CalendarOrder {
    /// Year and month of the first sheet.
    pub first: (i32, u8),
    pub title: String,
    /// The line below the title.
    pub below: String,
    /// Who is to be in it; empty: all count the same.
    pub persons: Vec<Uuid>,
    pub holidays: Holidays,
}

/// Without the title, which is private, and without who is in it.
impl fmt::Debug for CalendarOrder {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("CalendarOrder")
            .field("first", &self.first)
            .field("persons", &self.persons.len())
            .field("holidays", &self.holidays)
            .finish_non_exhaustive()
    }
}

/// Copies the photos worth a closer look into the folder `photos` of `dir`,
/// measures them, has the best judged and spreads them over the year. What
/// `done` has already is not done again, and all that gets done is added to it,
/// so that after a [`Halt`] the same call goes on and gives the same calendar.
///
/// The calendar names the photos on its pages and those to exchange them for;
/// the copies of all others are there until it is stored. Its id is nil: whoever
/// stores it gives it one. Also returns what the user should know of it, in
/// German.
///
/// The folder `photos` must be there: that of a deleted calendar must not come
/// back.
pub fn produce_calendar(
    order: &CalendarOrder,
    own: &[OwnDay],
    offers: &[Offer],
    dir: &Path,
    judge: Option<&dyn Judge>,
    done: &mut Done,
    run: &Run,
) -> Result<(Calendar, Vec<String>), Halt> {
    // A damaged copy is made once more; if that is damaged as well, the photo
    // counts as one that cannot be read. So this comes to an end.
    let mut made_again = HashSet::new();
    loop {
        let damaged = match produce_once(order, own, offers, dir, judge, done, run)? {
            Produced::Calendar(calendar, remarks) => return Ok((*calendar, remarks)),
            Produced::Damaged(photos) => photos,
        };
        forget_damaged(damaged, &mut made_again, done);
        (run.keep)(done)?;
    }
}

enum Produced {
    Calendar(Box<Calendar>, Vec<String>),
    /// Photos whose copies are not as they were made.
    Damaged(Vec<Uuid>),
}

fn produce_once(
    order: &CalendarOrder,
    own: &[OwnDay],
    offers: &[Offer],
    dir: &Path,
    judge: Option<&dyn Judge>,
    done: &mut Done,
    run: &Run,
) -> Result<Produced, Halt> {
    let wanted = Wanted {
        first: order.first,
        persons: order.persons.clone(),
    };
    let copies = dir.join(PHOTOS);
    let list = |left: &[Offer]| shortlist(left, &wanted);
    let copied = match copy_listed(offers, list, &copies, done, run)? {
        Ok(copied) => copied,
        Err(damaged) => return Ok(Produced::Damaged(damaged)),
    };
    let Copied {
        lists,
        mut known,
        missing,
    } = copied;
    let mut remarks: Vec<String> = photos_missing(missing).into_iter().collect();

    let asked = to_judge(&known, &lists, &wanted);
    // What the calendar would name without a mark is judged as well, only to find out
    // whether it is unsuitable: then another photo takes its place.
    let mut seen = asked.clone();
    let plan = loop {
        let unreadable = judge_photos(judge, &known, &seen, &copies, done, run)?;
        if !unreadable.is_empty() {
            return Ok(Produced::Damaged(unreadable));
        }
        give_marks(&mut known, &asked, done);
        run.go_on()?;
        let plan = plan(&known, &lists, &wanted);
        let unseen: BTreeSet<Uuid> = plan.named().filter(|id| !seen.contains(id)).collect();
        if judge.is_none() || unseen.is_empty() {
            break plan;
        }
        seen.extend(unseen);
    };
    let mut out = KeptOut::default();
    for photo in kept_out(&known, |_, _| false) {
        out.count(done.marks.get(&photo).copied());
    }
    remarks.extend(out.sentences());

    let photos = chosen_photos(plan, &known, &lists, &wanted, &copies)?;
    if !photos.damaged.is_empty() {
        return Ok(Produced::Damaged(photos.damaged));
    }
    run.go_on()?;
    let calendar = filled(order, own, photos);
    remarks.extend(nobody_checked(&calendar, &known, done));
    remarks.extend(pages_empty(&calendar));
    Ok(Produced::Calendar(Box::new(calendar), remarks))
}

/// The plan, and all photos it names.
struct Chosen {
    plan: Plan,
    photos: BTreeMap<Uuid, CalendarPhoto>,
    /// Those of them whose copies are not as they were made.
    damaged: Vec<Uuid>,
}

fn chosen_photos(
    plan: Plan,
    known: &[Known],
    lists: &[Vec<Uuid>; 12],
    wanted: &Wanted,
    copies: &Path,
) -> Result<Chosen, BookError> {
    let on_sheets = plan.sheets.iter().flat_map(|sheet| &sheet.photos);
    let on_pages: HashSet<Uuid> = on_sheets.map(|photo| photo.id).chain(plan.cover).collect();
    // One beside the pages is there for the sheets that have it as a spare one
    // only, which are never more than a few for each.
    let sheets_of = |id: &Uuid| -> Vec<usize> {
        let is_for = |sheet: &usize| match on_pages.contains(id) {
            true => lists[*sheet].contains(id),
            false => plan.sheets[*sheet].spare.contains(id),
        };
        (0..plan.sheets.len()).filter(is_for).collect()
    };
    let named = known
        .iter()
        .map(|known| (known, sheets_of(&known.offer.id)));
    let named =
        named.filter(|(known, sheets)| on_pages.contains(&known.offer.id) || !sheets.is_empty());
    let named: Vec<(&Known, Vec<usize>)> = named.collect();
    let weights = weights(known, lists, wanted);
    let (photos, damaged) = named_photos(&named, &weights, copies)?;
    Ok(Chosen {
        plan,
        photos,
        damaged,
    })
}

fn filled(order: &CalendarOrder, own: &[OwnDay], Chosen { plan, photos, .. }: Chosen) -> Calendar {
    // The colours are chosen last, by what lies on the pages.
    let colour = [0; 3];
    let sheet = |planned: PlannedSheet| {
        let mut sheet = MonthSheet {
            cut: planned.cut,
            cut_picked: false,
            photos: planned.photos.iter().map(|photo| Some(photo.id)).collect(),
            colour,
            picked: false,
            from: planned.photos.iter().map(|photo| photo.from).collect(),
        };
        // Without any there is an empty field.
        sheet.photos.resize(planned.cut.count(), None);
        sheet.from.resize(planned.cut.count(), None);
        sheet
    };
    let mut calendar = Calendar {
        version: CALENDAR_VERSION,
        id: Uuid::nil(),
        first: order.first,
        title: order.title.clone(),
        below: order.below.clone(),
        cover: CoverSheet {
            photo: plan.cover,
            colour,
            picked: false,
        },
        sheets: plan.sheets.into_iter().map(sheet).collect(),
        photos,
        holidays: order.holidays.clone(),
        own: own.to_vec(),
        hidden: BTreeSet::new(),
    };
    choose_colours(&mut calendar);
    calendar
}

/// Tells of the photos on the pages that no model saw and that have no label.
fn nobody_checked(calendar: &Calendar, known: &[Known], done: &Done) -> Option<String> {
    let on_sheets = calendar.sheets.iter().flat_map(|sheet| &sheet.photos);
    let on_pages = on_sheets.chain([&calendar.cover.photo]).flatten();
    let on_pages: HashSet<&Uuid> = on_pages.collect();
    let photos = known.iter().map(|known| &known.offer);
    let photos = photos.filter(|offer| on_pages.contains(&offer.id));
    let photos = photos.filter(|offer| offer.shows.is_none() && !done.is_checked(offer.id));
    unchecked(photos.count()).map(|told| format!("{told}."))
}

/// Without their names: there may be many, and the names say nothing to the
/// user, who did not choose them.
fn photos_missing(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("1 Foto fehlt oder lässt sich nicht lesen. Es ist nicht im Kalender.".to_owned()),
        n => Some(format!(
            "{n} Fotos fehlen oder lassen sich nicht lesen. Sie sind nicht im Kalender."
        )),
    }
}

/// Of the pages that stayed without a photo.
fn pages_empty(calendar: &Calendar) -> Vec<String> {
    let sheets = calendar.sheets.iter().enumerate();
    let empty = sheets.filter(|(_, sheet)| sheet.photos.iter().all(Option::is_none));
    let empty: Vec<String> = empty
        .map(|(at, _)| calendar.page_name(Page::Month(at)))
        .collect();
    let mut told = Vec::new();
    if !empty.is_empty() {
        told.push(format!("Ohne Foto geblieben: {}.", empty.join(", ")));
    }
    if calendar.cover.photo.is_none() {
        told.push("Für das Deckblatt ist kein Foto übrig.".to_owned());
    }
    told
}

#[cfg(test)]
mod tests;
