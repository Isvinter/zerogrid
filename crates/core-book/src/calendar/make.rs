//! Makes a calendar from the photos there are, so that it can be stopped at any
//! time and go on later from what is finished.

mod doubles;
mod judging;
mod tidy;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(super) use self::tidy::tidy_copies;

use self::doubles::{Looks, doubles, leave_out};
use self::judging::to_judge;
use super::colour::tones_of;
use super::plan::weights;
use super::{
    CALENDAR_VERSION, Calendar, CalendarPhoto, CoverSheet, Holidays, Known, MonthSheet, Offer,
    OwnDay, Page, Plan, PlannedSheet, Wanted, choose_colours, plan, shortlist,
};
use crate::BookError;
use crate::model::{Judge, judge_all};
use crate::picture::{Measured, copy_all, read_whole_copy};
use crate::render::on_threads;
use crate::source::Photo;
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
        for id in damaged {
            done.measured.remove(&id);
            // The model may have seen what is left of the photo.
            done.marks.remove(&id);
            if !made_again.insert(id) {
                let told = "its copy cannot be read".to_owned();
                done.unreadable.insert(id, told);
            }
        }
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
    let copied = match copy_listed(offers, &wanted, &copies, done, run)? {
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
    // Each as if it were alone on its day: of a burst all are judged, for a
    // face can be better on another one than the sharpest.
    let by_id: HashMap<Uuid, &Known> = known.iter().map(|k| (k.offer.id, k)).collect();
    let alone = |id: &Uuid| {
        let known = by_id.get(id)?;
        Some(vec![(photo_of(&known.offer), known.measured)])
    };
    let days: Vec<Vec<(Photo, Measured)>> = asked.iter().filter_map(alone).collect();
    remarks.extend(judge_all(judge, &days, &copies, done, run)?);
    // A run for another order may have left other marks: they would make this
    // calendar another one.
    let asked: HashSet<Uuid> = asked.into_iter().collect();
    for known in &mut known {
        let mark = done.marks.get(&known.offer.id).copied().flatten();
        known.mark = mark.filter(|_| asked.contains(&known.offer.id));
    }

    run.go_on()?;
    let photos = chosen_photos(&known, &lists, &wanted, &copies)?;
    if !photos.damaged.is_empty() {
        return Ok(Produced::Damaged(photos.damaged));
    }
    run.go_on()?;
    let calendar = filled(order, own, photos);
    remarks.extend(pages_empty(&calendar));
    Ok(Produced::Calendar(Box::new(calendar), remarks))
}

/// What the plan is made from.
struct Copied {
    lists: [Vec<Uuid>; 12],
    /// All photos of the lists.
    known: Vec<Known>,
    /// How many of all photos cannot be had.
    missing: usize,
}

/// Lists the photos worth a closer look and copies them. Some may be gone or
/// broken, or show what another one shows; then others take their places, so
/// that no sheet stays empty if there are photos for it. The error inside: these
/// copies are not as they were made.
fn copy_listed(
    offers: &[Offer],
    wanted: &Wanted,
    copies: &Path,
    done: &mut Done,
    run: &Run,
) -> Result<Result<Copied, Vec<Uuid>>, Halt> {
    let mut left = offers.to_vec();
    let mut looks = Looks::new(copies, run);
    // Not what `done` says: a run that goes on must take the same way.
    let mut tried: HashSet<Uuid> = HashSet::new();
    let mut missing = 0;
    loop {
        let lists = shortlist(&left, wanted);
        let ids: HashSet<Uuid> = lists.iter().flatten().copied().collect();
        let listed = left.iter().filter(|offer| ids.contains(&offer.id));
        // In the order of their ids, each once.
        let listed: BTreeMap<Uuid, &Offer> = listed.map(|offer| (offer.id, offer)).collect();
        let before = tried.len();
        let new = lists.iter().flatten().filter(|id| tried.insert(**id));
        let new = new.filter_map(|id| listed.get(id).copied());
        let photos: Vec<Photo> = new.map(photo_of).collect();
        // The user sees one row of photos, however often the lists are made.
        let progress = |stage, n, all| (run.progress)(stage, before + n, before + all);
        let counting = Run {
            progress: &progress,
            ..*run
        };
        copy_all(&photos, copies, done, &counting)?;
        let all_there = photos.iter().all(|p| done.measured.contains_key(&p.id));
        let known = listed.into_values().filter_map(|offer| {
            Some(Known {
                offer: offer.clone(),
                measured: *done.measured.get(&offer.id)?,
                mark: None,
            })
        });
        let known: Vec<Known> = known.collect();
        let pairs = doubles(&known, &mut looks)?;
        let damaged = looks.damaged();
        if !damaged.is_empty() {
            return Ok(Err(damaged));
        }
        if all_there && pairs.is_empty() {
            return Ok(Ok(Copied {
                lists,
                known,
                missing,
            }));
        }
        leave_out(&pairs, &mut left);
        if all_there {
            continue;
        }
        let before = left.len();
        // Perhaps a whole folder is not connected any more. That is found out
        // here at once, not by trying to copy all it had.
        left.retain(|offer| {
            let can_be_tried = || !tried.contains(&offer.id) && offer.file.is_file();
            done.measured.contains_key(&offer.id) || can_be_tried()
        });
        missing += before - left.len();
    }
}

fn photo_of(offer: &Offer) -> Photo {
    Photo {
        id: offer.id,
        file: offer.file.clone(),
        tour: None,
        taken: Some(offer.taken),
        place: None,
    }
}

/// The plan, and all photos it names.
struct Chosen {
    plan: Plan,
    photos: BTreeMap<Uuid, CalendarPhoto>,
    /// Those of them whose copies are not as they were made.
    damaged: Vec<Uuid>,
}

fn chosen_photos(
    known: &[Known],
    lists: &[Vec<Uuid>; 12],
    wanted: &Wanted,
    copies: &Path,
) -> Result<Chosen, BookError> {
    let plan = plan(known, lists, wanted);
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
    let photos = on_threads(&named, |(known, months)| {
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
    let mut chosen = Chosen {
        plan,
        photos: BTreeMap::new(),
        damaged: Vec::new(),
    };
    for photo in photos {
        match photo {
            Ok((id, photo)) => drop(chosen.photos.insert(id, photo)),
            Err(id) => chosen.damaged.push(id),
        }
    }
    Ok(chosen)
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
