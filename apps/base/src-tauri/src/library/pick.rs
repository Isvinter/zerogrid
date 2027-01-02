//! Photos for a calendar or a review that is made already: those of one month or of some
//! days, and a single one that was found.

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use core_app::App;
use core_book::calendar::{FoundPhoto, Period, Sources};
use core_book::review::{Labelled, none_for_review};
use core_book::when::LocalTime;
use core_book::{Done, is_no_photo};
use jiff::tz::TimeZone;
use photo_library::print_of;
use uuid::Uuid;

use super::Photos;
use super::find::{All, Hit, Photo};
use super::offers::{days_of, faces_of, is_chosen, is_from, taken_in};
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use photo_library::Library;

/// The photos of a month, of any year.
#[derive(Default)]
pub struct OfMonth {
    /// The oldest first.
    pub photos: Vec<(Hit, LocalTime)>,
    /// Folders they are to be from that are not connected.
    pub away: Vec<Uuid>,
}

/// Without when they were taken, which is private.
impl fmt::Debug for OfMonth {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("OfMonth")
            .field("photos", &self.photos.len())
            .field("away", &self.away.len())
            .finish()
    }
}

/// A review, as its photos are looked for.
#[derive(Default)]
pub struct OfReview {
    /// The ids of its photos. One with the content of these gets its id there, as far as the
    /// library knows that.
    pub known: BTreeSet<Uuid>,
    /// All photos of its list. What shows the same as one of these that is unsuitable is none
    /// for it either.
    pub listed: BTreeSet<Uuid>,
    /// Those of them that are asked for.
    pub wanted: BTreeSet<Uuid>,
    /// Those of them the user took out.
    pub without: BTreeSet<Uuid>,
    /// What is done of it.
    pub done: Done,
}

/// The photos of some days of a review. Without `Debug`: when they were taken is private.
#[derive(Default)]
pub struct OfDays {
    /// The oldest first.
    pub photos: Vec<(Hit, LocalTime)>,
    /// Which of these and of those the review has are none for it.
    pub out: HashSet<Uuid>,
    /// Folders it is from that are not connected; none where no photos are wanted.
    pub away: Vec<Uuid>,
}

impl Photos {
    /// Those with a file, as [`Photos::offers`] has them: without those that are none for a
    /// calendar by their words. `of`: the account, and what
    /// they are to be from. `known`: the ids of a calendar; one with the content of
    /// these gets its id there, as far as the library knows that. `busy` if another
    /// account is open.
    pub fn of_month(
        &self,
        app: &App,
        of: (Option<Uuid>, &Sources, &Period),
        known: &BTreeSet<Uuid>,
        month: u8,
        zone: &TimeZone,
        now_ms: i64,
    ) -> CommandResult<OfMonth> {
        let (owner, sources, period) = of;
        let all = self.all_of(app, owner, zone)?;
        let library = self.library()?;
        let reachable = library.reachable(owner)?;
        let contents = contents_of(library, owner, known)?;
        let days = days_of(period, zone, now_ms);
        // They are there the newest first.
        let photos = all.photos.iter().rev().filter(|photo| !is_out(photo));
        let photos = photos.filter_map(|photo| {
            let is_of_month = photo.when.as_ref()?.month == month;
            let taken = taken_in(photo, days.as_ref()).filter(|_| is_of_month)?;
            let is_here = photo.file.is_some() || reachable.files.contains_key(&photo.hit.id);
            let hit = Hit {
                id: known_as(photo, known, &contents),
                ..photo.hit
            };
            (is_here && is_from(photo, sources)).then_some((hit, taken))
        });
        let photos = photos.collect();
        let away = reachable.away.into_iter();
        let away = away.filter(|folder| is_chosen(folder, sources)).collect();
        self.is_still_of(app, &all)?;
        Ok(OfMonth { photos, away })
    }

    /// Those of `known`, the ids of a calendar, that are none for one by their words. They
    /// may have got these after it was made. `busy` if another account is open.
    pub fn out_of(
        &self,
        app: &App,
        owner: Option<Uuid>,
        known: &BTreeSet<Uuid>,
        zone: &TimeZone,
    ) -> CommandResult<HashSet<Uuid>> {
        let all = self.all_of(app, owner, zone)?;
        let contents = contents_of(self.library()?, owner, known)?;
        let out = all.photos.iter().filter(|photo| is_out(photo));
        let out = out.map(|photo| known_as(photo, known, &contents));
        Ok(out.filter(|id| known.contains(id)).collect())
    }

    /// Those of `review` that are wanted and have a file. `of`: the account, and what the
    /// review is from. `busy` if another account is open.
    pub fn of_days(
        &self,
        app: &App,
        of: (Option<Uuid>, &Sources),
        review: &OfReview,
        zone: &TimeZone,
    ) -> CommandResult<OfDays> {
        let (owner, sources) = of;
        let OfReview { known, listed, .. } = review;
        let all = self.all_of(app, owner, zone)?;
        let library = self.library()?;
        let reachable = library.reachable(owner)?;
        let of_review = contents_of(library, owner, known)?;
        let of_list = contents_of(library, owner, listed)?;
        let taken = |photo: &Photo| photo.when.as_ref().map(|when| LocalTime(when.local_ms));

        let mut left = known.clone();
        let (mut ids, mut labelled, mut photos) = (Vec::new(), Vec::new(), Vec::new());
        let mut out = HashSet::new();
        // They are there the newest first.
        for photo in all.photos.iter().rev() {
            let id = known_as(photo, known, &of_review);
            let in_list = known_as(photo, listed, &of_list);
            let (is_known, is_listed) = (known.contains(&id), listed.contains(&in_list));
            if !is_known && !is_listed {
                continue;
            }
            left.remove(&id);
            ids.push(id);
            out.extend(review.without.contains(&in_list).then_some(id));
            labelled.push(Labelled {
                // The one the run knew it by.
                id: if is_known { id } else { in_list },
                taken: taken(photo),
                label: photo.label.as_ref(),
            });
            let is_here = photo.file.is_some() || reachable.files.contains_key(&photo.hit.id);
            let is_wanted = review.wanted.contains(&in_list);
            let hit = Hit { id, ..photo.hit };
            photos.extend(
                taken(photo)
                    .filter(|_| is_wanted && is_here)
                    .map(|at| (hit, at)),
            );
        }
        // What is not in the library any more: of that only the run knows something.
        for id in left {
            ids.push(id);
            out.extend(review.without.contains(&id).then_some(id));
            labelled.push(Labelled {
                id,
                taken: None,
                label: None,
            });
        }
        let none = none_for_review(&review.done, &labelled);
        let all_none = ids.into_iter().zip(&labelled);
        let all_none = all_none.filter(|(_, photo)| none.contains(&photo.id));
        out.extend(all_none.map(|(id, _)| id));
        let away = reachable.away.into_iter();
        let away = away.filter(|folder| !review.wanted.is_empty() && is_chosen(folder, sources));
        let away = away.collect();
        self.is_still_of(app, &all)?;
        Ok(OfDays { photos, out, away })
    }

    /// Any photo of the account that can be found, also one that is none for a calendar: the
    /// user looked it up. `None` if its file is not here.
    /// `busy` if another account is open.
    pub fn found(
        &self,
        app: &App,
        owner: Option<Uuid>,
        id: Uuid,
        zone: &TimeZone,
    ) -> CommandResult<Option<FoundPhoto>> {
        let library = self.library()?;
        let all = self.all_of(app, owner, zone)?;
        let Some(photo) = all.photos.iter().find(|photo| photo.hit.id == id) else {
            return Ok(None);
        };
        let file = match photo.hit.tour {
            true => app.photo_file(id),
            false => library.file(owner, id)?,
        };
        let mut faces = match (photo.print, self.faces.who(owner)) {
            (None, _) => HashMap::new(),
            (Some(print), Some(who)) => {
                faces_of(who.faces.values().filter(|face| face.photo == print))
            }
            // Not worked out yet.
            (Some(print), None) => {
                let faces = library.face_places(owner)?;
                faces_of(faces.iter().filter(|face| face.photo == print))
            }
        };
        let faces = photo.print.and_then(|print| faces.remove(&print));
        let Some(file) = file else {
            return Ok(None);
        };
        // Of the file, as one of a tour may not have been read yet.
        let print = print_of(&file).ok();
        let mut also = Vec::new();
        if let Some(print) = print {
            also.extend(
                library
                    .content_with(owner, &print)?
                    .map(|content| content.id),
            );
            also.extend(library.tours_with(owner, &print)?);
            also.retain(|other| *other != id);
        }
        self.is_still_of(app, &all)?;
        Ok(Some(FoundPhoto {
            id,
            file,
            taken: photo.when.as_ref().map(|when| LocalTime(when.local_ms)),
            faces: faces.unwrap_or_default(),
            also,
        }))
    }

    /// The photos as they are now; `busy` if they are of somebody else.
    pub(super) fn all_of(
        &self,
        app: &App,
        owner: Option<Uuid>,
        zone: &TimeZone,
    ) -> CommandResult<Arc<All>> {
        let all = self.all(app, zone)?;
        match owner_of(all.scope())? == owner {
            true => Ok(all),
            false => Err(CommandError::new("busy", "another account is open")),
        }
    }
}

fn is_out(photo: &Photo) -> bool {
    let label = photo.label.as_ref();
    label.is_some_and(|label| is_no_photo(&label.words))
}

/// The ids `known` by the content of their photos, as far as the library knows that.
fn contents_of(
    library: &Library,
    owner: Option<Uuid>,
    known: &BTreeSet<Uuid>,
) -> CommandResult<HashMap<[u8; 32], Uuid>> {
    let mut contents = HashMap::new();
    for id in known {
        let of_tour = library.tour_print(owner, *id)?.map(|known| known.print);
        let print = match of_tour {
            Some(print) => Some(print),
            None => library.content(owner, *id)?.map(|content| content.print),
        };
        contents.extend(print.map(|print| (print, *id)));
    }
    Ok(contents)
}

/// The id of a photo; that of the calendar if one there has the same content.
fn known_as(photo: &Photo, known: &BTreeSet<Uuid>, contents: &HashMap<[u8; 32], Uuid>) -> Uuid {
    let id = photo.hit.id;
    let same = photo.print.and_then(|print| contents.get(&print));
    let same = same.filter(|_| !known.contains(&id));
    same.copied().unwrap_or(id)
}
