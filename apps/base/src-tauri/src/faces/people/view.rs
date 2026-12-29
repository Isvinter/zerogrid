//! What the page shows of persons, read from what is kept in memory of who is who.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use core_app::App;
use core_storage::Scope;
use photo_library::{FacePlace, Group, Library, LibraryError, Owner, Standing, Verdict};
use serde::Serialize;
use uuid::Uuid;

use crate::account::Accounts;
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::faces::Who;
use crate::faces::names::in_order;
use crate::library::{Hit, Photos};

/// All that is open under "Personen". Without `Debug`: it is private.
#[derive(Serialize)]
pub struct Overview {
    /// Those with the most photos first.
    persons: Vec<PersonView>,
    /// How many faces do not matter.
    ignored: usize,
    /// The largest first, at most [`MOST_GROUPS`].
    groups: Vec<GroupView>,
    more_groups: usize,
    /// The likeliest first, at most [`MOST_QUESTIONS`].
    questions: Vec<Question>,
    more_questions: usize,
}

#[derive(Serialize)]
struct PersonView {
    id: Uuid,
    name: String,
    /// Those that a search over all photos shows and the person is on for sure.
    photos: usize,
    /// A good picture, if there is one.
    face: Option<Uuid>,
}

#[derive(Serialize)]
struct GroupView {
    size: usize,
    faces: Vec<Uuid>,
    examples: Vec<Uuid>,
}

/// Whether this face is that person.
#[derive(Serialize)]
struct Question {
    face: Uuid,
    person: Uuid,
    /// `None` if the photo is not shown anywhere any more.
    photo: Option<Hit>,
}

/// A face on a photo. Without `Debug`: it is private.
#[derive(Serialize)]
pub struct OnPhoto {
    face: Uuid,
    /// Left, top, width and height: fractions of the upright photo.
    area: [f32; 4],
    person: Option<PersonName>,
    /// `confirmed`, `sure` or `unsure`; `None` if nobody knows who it is.
    standing: Option<&'static str>,
    /// Does not matter: there is a standing, but no person.
    ignored: bool,
    /// The user said something of it, which can be undone.
    said: bool,
}

#[derive(Serialize)]
struct PersonName {
    id: Uuid,
    name: String,
}

const MOST_GROUPS: usize = 20;
const MOST_QUESTIONS: usize = 40;
/// So many faces of a person are asked for their pictures.
const MOST_TRIED: usize = 20;

/// By their contents, the photos that a search over all photos shows, and as which.
type Shown = HashMap<[u8; 32], Hit>;

/// What is known of one person.
#[derive(Default)]
struct Of<'a> {
    photos: HashSet<&'a [u8; 32]>,
    /// The best one is the greatest: whether it is confirmed, its width, its id.
    faces: Vec<(bool, u32, Reverse<Uuid>)>,
}

impl Of<'_> {
    /// The largest of the confirmed faces that has a picture, else of the others.
    fn best(mut self, library: &Library, owner: Owner) -> CommandResult<Option<Uuid>> {
        self.faces.sort_unstable_by(|a, b| b.cmp(a));
        for (.., Reverse(face)) in self.faces.into_iter().take(MOST_TRIED) {
            if library.face_picture(owner, face)?.is_some() {
                return Ok(Some(face));
            }
        }
        Ok(None)
    }
}

impl GroupView {
    fn of(group: &Group) -> GroupView {
        GroupView {
            size: group.faces.len(),
            faces: group.faces.clone(),
            examples: group.examples.clone(),
        }
    }
}

impl OnPhoto {
    fn new(face: &FacePlace, who: &Who) -> OnPhoto {
        let named = who.people.named.get(&face.id);
        let person = named.and_then(|named| who.persons.iter().find(|p| p.id == named.person));
        OnPhoto {
            face: face.id,
            area: face.area,
            person: person.and_then(|person| {
                let name = person.name.clone()?;
                Some(PersonName {
                    id: person.id,
                    name,
                })
            }),
            standing: named.map(|named| match named.standing {
                Standing::Confirmed => "confirmed",
                Standing::Sure => "sure",
                Standing::Unsure => "unsure",
            }),
            ignored: person.is_some_and(|person| person.name.is_none()),
            said: who.verdicts.contains_key(&face.id),
        }
    }
}

fn busy() -> CommandError {
    CommandError::new("busy", "the account changed meanwhile")
}

/// By the rules of the search in `library::find`; a test compares both.
fn shown(app: &App, library: &Library, scope: Scope) -> CommandResult<Shown> {
    let owner = owner_of(scope)?;
    let folder = |(print, id)| (print, Hit { id, tour: false });
    let mut shown: Shown = library.photo_ids(owner)?.into_iter().map(folder).collect();
    let prints = library.tour_prints(owner)?;
    if prints.is_empty() {
        return Ok(shown);
    }
    let tours = app.tour_photos()?;
    if tours.scope != scope {
        return Err(busy());
    }
    let mut photos = tours.photos;
    // Of several with one content the first counts: one whose file is here.
    photos.sort_by_key(|(_, here)| !here);
    for (photo, here) in photos {
        let Some(known) = prints.get(&photo.media) else {
            continue;
        };
        let before = shown.get(&known.print);
        // There is nothing to see of it, or more of the one in the folder.
        let is_nothing = !here && (photo.label.is_none() || before.is_some());
        if !is_nothing && before.is_none_or(|before| !before.tour) {
            let id = photo.media;
            shown.insert(known.print, Hit { id, tour: true });
        }
    }
    Ok(shown)
}

impl Photos {
    /// Codes: `busy` if the account changed meanwhile.
    pub fn people(&self, app: &App, accounts: &Accounts) -> CommandResult<Overview> {
        self.people_while(app, accounts, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(super) fn people_while(
        &self,
        app: &App,
        accounts: &Accounts,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Overview> {
        let (scope, _) = app.photo_changes();
        let owner = owner_of(scope)?;
        let who = self.known(accounts, owner)?;
        let shown = shown(app, self.library()?, scope)?;
        let seen = self.overview(owner, &who, &shown)?;
        meanwhile();
        // Neither of the last account nor for the next one.
        match app.photo_changes().0 == scope {
            true => Ok(seen),
            false => Err(busy()),
        }
    }

    /// The faces on a photo, from left to right; `tour` as in the [`Hit`]. Codes:
    /// `not_found`, also for photos of others, and `busy` if the account changed
    /// meanwhile.
    pub fn people_on(
        &self,
        app: &App,
        accounts: &Accounts,
        id: Uuid,
        tour: bool,
    ) -> CommandResult<Vec<OnPhoto>> {
        self.people_on_while(app, accounts, id, tour, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(super) fn people_on_while(
        &self,
        app: &App,
        accounts: &Accounts,
        id: Uuid,
        tour: bool,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Vec<OnPhoto>> {
        let (scope, _) = app.photo_changes();
        let (owner, library) = (owner_of(scope)?, self.library()?);
        let content = match tour {
            true => library.tour_print(owner, id)?.map(|known| known.print),
            false => Some(
                library
                    .content(owner, id)?
                    .ok_or(LibraryError::NotFound)?
                    .print,
            ),
        };
        let mut faces = match content {
            Some(content) => library.faces_with(owner, &content)?,
            // It was not read yet, or is of somebody else, which the tours know.
            None => app.tour_photo(id).map(|_| Vec::new())?,
        };
        faces.sort_by(|a, b| (a.area[0].total_cmp(&b.area[0])).then(a.id.cmp(&b.id)));
        let who = self.known(accounts, owner)?;
        let seen = faces.iter().map(|face| OnPhoto::new(face, &who)).collect();
        meanwhile();
        match app.photo_changes().0 == scope {
            true => Ok(seen),
            false => Err(busy()),
        }
    }

    /// The faces confirmed for a person whose photos are not shown anywhere: chosen
    /// elsewhere, or gone since. The newest first, then as they were kept. Codes:
    /// `not_found`, `busy` if the account changed meanwhile.
    pub fn people_added(
        &self,
        app: &App,
        accounts: &Accounts,
        person: Uuid,
    ) -> CommandResult<Vec<Uuid>> {
        self.people_added_while(app, accounts, person, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(super) fn people_added_while(
        &self,
        app: &App,
        accounts: &Accounts,
        person: Uuid,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Vec<Uuid>> {
        let (scope, _) = app.photo_changes();
        let owner = owner_of(scope)?;
        let who = self.known(accounts, owner)?;
        if !who.persons.iter().any(|known| known.id == person) {
            return Err(LibraryError::NotFound.into());
        }
        let shown = shown(app, self.library()?, scope)?;
        let is_them = |face: &&FacePlace| {
            let said = who.verdicts.get(&face.id);
            said.is_some_and(|said| said.contains(&Verdict::Is(person)))
        };
        let of_them = who.faces.values().filter(is_them);
        let mut faces: Vec<_> = of_them
            .filter(|face| !shown.contains_key(&face.photo))
            // `None` is the least: those without a time come last.
            .map(|face| (Reverse(face.taken_ms), Reverse(face.id)))
            .collect();
        faces.sort_unstable();
        meanwhile();
        match app.photo_changes().0 == scope {
            true => Ok(faces.into_iter().map(|(_, Reverse(id))| id).collect()),
            false => Err(busy()),
        }
    }

    /// Who is who. Soon after Base starts nobody may have asked yet.
    fn known(&self, accounts: &Accounts, owner: Owner) -> CommandResult<Arc<Who>> {
        if let Some(who) = self.faces.who(owner) {
            return Ok(who);
        }
        self.faces.who.lay_over(accounts, self.library()?)?;
        self.faces.who(owner).ok_or_else(busy)
    }

    fn overview(&self, owner: Owner, who: &Who, shown: &Shown) -> CommandResult<Overview> {
        let library = self.library()?;
        let (mut of, mut questions) = (HashMap::<Uuid, Of>::new(), Vec::new());
        for (id, named) in &who.people.named {
            let Some(face) = who.faces.get(id) else {
                continue;
            };
            if named.standing == Standing::Unsure {
                questions.push((face, named));
                continue;
            }
            let of = of.entry(named.person).or_default();
            if shown.contains_key(&face.photo) {
                of.photos.insert(&face.photo);
            }
            let is_confirmed = named.standing == Standing::Confirmed;
            of.faces.push((is_confirmed, face.width_px, Reverse(*id)));
        }
        let (mut persons, mut ignored) = (Vec::new(), 0);
        for person in &who.persons {
            let of = of.remove(&person.id).unwrap_or_default();
            let Some(name) = &person.name else {
                ignored = of.faces.len();
                continue;
            };
            persons.push(PersonView {
                id: person.id,
                name: name.clone(),
                photos: of.photos.len(),
                face: of.best(library, owner)?,
            });
        }
        persons.sort_by_cached_key(|p| (Reverse(p.photos), in_order(&p.name), p.id));

        questions.sort_unstable_by(|(a, is_a), (b, is_b)| {
            (is_b.likeness.total_cmp(&is_a.likeness)).then(a.id.cmp(&b.id))
        });
        let groups = &who.people.groups;
        let asked = questions.iter().take(MOST_QUESTIONS);
        Ok(Overview {
            persons,
            ignored,
            more_groups: groups.len().saturating_sub(MOST_GROUPS),
            groups: groups.iter().take(MOST_GROUPS).map(GroupView::of).collect(),
            more_questions: questions.len().saturating_sub(MOST_QUESTIONS),
            questions: asked
                .map(|(face, named)| Question {
                    face: face.id,
                    person: named.person,
                    photo: shown.get(&face.photo).copied(),
                })
                .collect(),
        })
    }
}
