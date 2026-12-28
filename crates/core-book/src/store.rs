//! The books on the disk, each in a folder of its own:
//! `books/<id>/{state,source,done,book}.json` and its pictures. For their
//! owner they may be the only memory of a journey, so nothing that cannot be
//! read is ever written over.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::ops::RangeInclusive;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::BookError;
use crate::book::{BOOK_VERSION, Book, OLDEST_BOOK_VERSION};
use crate::edit::EditError;
use crate::render::part_key;
use crate::select::Amount;
use crate::source::Source;
use crate::templates::Part;
use crate::work::Done;

/// Of all files of a folder but `book.json`, which has its own.
const STATE_VERSION: u32 = 1;
const STATE: &str = "state.json";
const SOURCE: &str = "source.json";
const DONE: &str = "done.json";
const BOOK: &str = "book.json";
/// The folder of the copies in the folder of a book.
pub const PHOTOS: &str = "photos";
/// The ending of a file that is being written, and after what time it surely
/// is none any more.
const PART: &str = "part";
const PART_AGE: Duration = Duration::from_secs(60 * 60);
/// Before the id: a folder that is not a book yet, and one that is none any more.
const NEW: &str = ".neu-";
const AWAY: &str = ".weg-";

/// The folder `books`. Any number of these can be used side by side in one
/// program: what they do to the same book waits for each other.
#[derive(Debug, Clone)]
pub struct Store {
    books: PathBuf,
}

/// What the user asked for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub tours: Vec<Uuid>,
    /// Whether photos of days their tour was not on are wanted too.
    pub other_days: bool,
    pub amount: Amount,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Progress {
    Unfinished(Why),
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Why {
    /// By the user, or because the program ended.
    Stopped,
    ModelGone,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub version: u32,
    /// `None`: made without an account.
    pub owner: Option<Uuid>,
    pub order: Order,
    pub created_ms: i64,
    pub stage: Progress,
    /// What the user should know about how the book was made.
    pub remarks: Vec<String>,
}

/// A book in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: Uuid,
    /// `None`: it cannot be read, so nobody knows whose book it is.
    pub state: Option<State>,
    /// Why something of it cannot be read, if so.
    pub unread: Option<Unread>,
    /// Empty if there is no book yet and the user gave none.
    pub title: String,
    pub period: String,
    /// With the cover; 0 if there is no book yet.
    pub pages: usize,
    /// The [`part_key`] of its cover, once there is a book.
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    Damaged,
    /// Healthy, but from a newer version.
    Newer,
}

impl From<StoreError> for Unread {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::Newer => Unread::Newer,
            _ => Unread::Damaged,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// The book, or the part of it that was asked for, is not there.
    #[error("the book is not there")]
    Gone,
    #[error("the book is damaged")]
    Damaged,
    #[error("the book is from a newer version")]
    Newer,
    #[error("the book is finished already")]
    Finished,
    #[error(transparent)]
    Book(#[from] BookError),
    /// Refused by [`crate::apply`].
    #[error(transparent)]
    Edit(#[from] EditError),
    #[error("{0}")]
    Io(String),
}

impl From<io::Error> for StoreError {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => StoreError::Gone,
            _ => StoreError::Io(error.to_string()),
        }
    }
}

impl Store {
    /// Also clears away what a crash left of writing, making or deleting a book.
    pub fn at(data_dir: &Path) -> Store {
        let store = Store {
            books: data_dir.join("books"),
        };
        clear_parts(&store.books);
        for name in store.folders().unwrap_or_default() {
            if let Some(id) = id_of(&name) {
                let folder = store.folder(id);
                alone(id, || {
                    clear_parts(&folder);
                    clear_parts(&folder.join(PHOTOS));
                });
            }
            let id = name.strip_prefix(NEW).or(name.strip_prefix(AWAY));
            if let Some(id) = id.and_then(id_of) {
                // Another thread may be just making or deleting it. What
                // cannot be removed now is tried again next time.
                let _ = alone(id, || fs::remove_dir_all(store.books.join(&name)));
            }
        }
        store
    }

    /// Those of `owner`, the newest first, and all of which nobody knows whose
    /// they are.
    pub fn list(&self, owner: Option<Uuid>) -> Vec<Entry> {
        let mut ids = self.ids().unwrap_or_default();
        // Ids of version 7 begin with the time.
        ids.sort_by(|a, b| b.cmp(a));
        ids.into_iter()
            .filter_map(|id| self.entry(id, owner))
            .collect()
    }

    /// Stores what a book is to be made of; there is none yet.
    pub fn create(
        &self,
        owner: Option<Uuid>,
        order: Order,
        source: &Source,
    ) -> Result<Uuid, StoreError> {
        let id = Uuid::now_v7();
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let state = State {
            version: STATE_VERSION,
            owner,
            order,
            created_ms: now.map_or(0, |now| now.as_millis() as i64),
            stage: Progress::Unfinished(Why::Stopped),
            remarks: Vec::new(),
        };
        let new = self.books.join(format!("{NEW}{id}"));
        alone(id, || {
            // The folder of the copies too: a run never makes it.
            let made = fs::create_dir_all(new.join(PHOTOS))
                .map_err(StoreError::from)
                .and_then(|()| write(&new, SOURCE, source))
                .and_then(|()| write(&new, STATE, &state))
                .and_then(|()| Ok(sync_dir(&new)?))
                .and_then(|()| Ok(fs::rename(&new, self.folder(id))?))
                .and_then(|()| Ok(sync_dir(&self.books)?));
            if made.is_err() {
                let _ = fs::remove_dir_all(&new);
            }
            made.map(|()| id)
        })
    }

    /// Where the pictures of a book are: its copies in `photos`, its maps.
    pub fn folder(&self, id: Uuid) -> PathBuf {
        self.books.join(id.to_string())
    }

    pub fn state(&self, id: Uuid) -> Result<State, StoreError> {
        self.read_version(id, STATE, STATE_VERSION..=STATE_VERSION)
    }

    /// To be told when a run begins again or ends without a book.
    pub fn set_stage(
        &self,
        id: Uuid,
        stage: Progress,
        remarks: Vec<String>,
    ) -> Result<(), StoreError> {
        alone(id, || {
            let state = self.state(id)?;
            self.write_state(id, state, stage, remarks)
        })
    }

    pub fn set_source(&self, id: Uuid, source: &Source) -> Result<(), StoreError> {
        alone(id, || {
            self.state(id)?;
            self.write_lasting(id, SOURCE, source)
        })
    }

    /// `file` finds the original of a photo; one without has an empty path.
    pub fn source(
        &self,
        id: Uuid,
        file: &dyn Fn(Uuid) -> Option<PathBuf>,
    ) -> Result<Source, StoreError> {
        self.state(id)?;
        let mut source: Source = self.read(id, SOURCE)?;
        for photo in &mut source.photos {
            photo.file = file(photo.id).unwrap_or_default();
        }
        Ok(source)
    }

    /// What was kept last; nothing yet for a new book.
    pub fn done(&self, id: Uuid) -> Result<Done, StoreError> {
        self.state(id)?;
        match self.read(id, DONE) {
            Err(StoreError::Gone) => Ok(Done::default()),
            done => done,
        }
    }

    /// Called after every photo, mark and text, so the folder is not synced:
    /// a power cut may bring back an older, whole `Done`.
    pub fn keep(&self, id: Uuid, done: &Done) -> Result<(), StoreError> {
        alone(id, || {
            // Only into the folder of a book.
            self.state(id)?;
            write(&self.folder(id), DONE, done)
        })
    }

    /// Stores the book and removes the copies it does not use. A finished book
    /// is refused. If one is there although the run was not over, because the
    /// program ended in here, that one stays: it may have been changed since.
    pub fn finish(&self, id: Uuid, book: &Book, remarks: Vec<String>) -> Result<(), StoreError> {
        alone(id, || {
            let state = self.state(id)?;
            let stored = match self.book(id) {
                Ok(_) if state.stage == Progress::Finished => {
                    return Err(StoreError::Finished);
                }
                Ok(stored) => Some(stored),
                Err(StoreError::Gone) => None,
                Err(error) => return Err(error),
            };
            if stored.is_none() {
                self.write_lasting(id, BOOK, book)?;
            }
            self.write_state(id, state, Progress::Finished, remarks)?;
            self.remove_unused(id, stored.as_ref().unwrap_or(book));
            Ok(())
        })
    }

    /// [`StoreError::Gone`] also if it is not finished.
    pub fn book(&self, id: Uuid) -> Result<Book, StoreError> {
        self.read_version(id, BOOK, OLDEST_BOOK_VERSION..=BOOK_VERSION)
    }

    /// Reads, changes and stores in one go; changes of one book wait for each
    /// other. If `change` fails, nothing is stored. It must not write to the
    /// same book through a [`Store`], nor look at it in the list: that would wait
    /// for ever.
    pub fn change<T>(
        &self,
        id: Uuid,
        change: impl FnOnce(&mut Book) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        alone(id, || {
            self.state(id)?;
            let mut book = self.book(id)?;
            let result = change(&mut book)?;
            self.write_lasting(id, BOOK, &book)?;
            Ok(result)
        })
    }

    /// Removes the copies the book does not name. Whoever adds one must do it
    /// within the [`Store::change`] that names it, else it may go here.
    pub fn tidy(&self, id: Uuid) {
        alone(id, || {
            if let Ok(book) = self.book(id) {
                self.remove_unused(id, &book);
            }
        });
    }

    /// Also deletes a damaged book.
    pub fn delete(&self, id: Uuid) -> Result<(), StoreError> {
        alone(id, || self.remove(id))
    }

    /// Those without an owner become `user`'s. Tries all, even if one fails; an
    /// error too if the books cannot be looked for.
    pub fn claim(&self, user: Uuid) -> Result<usize, StoreError> {
        self.for_all_of(None, |id, mut state| {
            state.owner = Some(user);
            self.write_lasting(id, STATE, &state)
        })
    }

    /// Deletes the books of `user`. Fails as [`Store::claim`] does.
    pub fn delete_of(&self, user: Uuid) -> Result<usize, StoreError> {
        self.for_all_of(Some(user), |id, _| self.remove(id))
    }

    /// How many books of `owner` it was done to. Those whose state is damaged
    /// are nobody's.
    fn for_all_of(
        &self,
        owner: Option<Uuid>,
        work: impl Fn(Uuid, State) -> Result<(), StoreError>,
    ) -> Result<usize, StoreError> {
        let mut count = 0;
        let mut failed = None;
        for id in self.ids()? {
            let worked = alone(id, || match self.state(id) {
                Ok(state) if state.owner == owner => work(id, state).map(|()| 1),
                Err(StoreError::Io(why)) => Err(StoreError::Io(why)),
                _ => Ok(0),
            });
            match worked {
                Ok(one) => count += one,
                Err(error) => failed = failed.or(Some(error)),
            }
        }
        failed.map_or(Ok(count), Err)
    }

    /// One of the list; `None` if it is somebody else's, or no book.
    pub fn entry(&self, id: Uuid, owner: Option<Uuid>) -> Option<Entry> {
        alone(id, || self.look_at(id, owner))
    }

    fn look_at(&self, id: Uuid, owner: Option<Uuid>) -> Option<Entry> {
        let nothing = Entry {
            id,
            state: None,
            unread: Some(Unread::Damaged),
            title: String::new(),
            period: String::new(),
            pages: 0,
            cover: None,
        };
        let state = match self.state(id) {
            Ok(state) if state.owner == owner => state,
            Ok(_) => return None,
            Err(StoreError::Gone) => {
                // With none of them it is not a damaged book.
                let folder = self.folder(id);
                let some = [SOURCE, DONE, BOOK].iter().any(|f| folder.join(f).exists());
                return some.then_some(nothing);
            }
            Err(error) => {
                return Some(Entry {
                    unread: Some(error.into()),
                    ..nothing
                });
            }
        };
        let entry = Entry {
            unread: None,
            title: state.order.title.clone().unwrap_or_default(),
            ..nothing
        };
        Some(match self.book(id) {
            Ok(book) => Entry {
                title: book.title.shown().clone(),
                pages: 2 + 2 * book.spreads.iter().filter(|s| !s.left_out()).count(),
                cover: Some(part_key(&book, Part::Cover)),
                period: book.period,
                state: Some(state),
                ..entry
            },
            // Not made yet.
            Err(StoreError::Gone) if state.stage != Progress::Finished => Entry {
                state: Some(state),
                ..entry
            },
            Err(error) => Entry {
                unread: Some(error.into()),
                state: Some(state),
                ..entry
            },
        })
    }

    fn remove(&self, id: Uuid) -> Result<(), StoreError> {
        let away = self.books.join(format!("{AWAY}{id}"));
        // Left if it could not be removed before; it would be in the way.
        let _ = fs::remove_dir_all(&away);
        fs::rename(self.folder(id), &away)?;
        // From here on it is gone; `at` removes what is left now.
        let _ = sync_dir(&self.books);
        let _ = fs::remove_dir_all(&away);
        Ok(())
    }

    /// Copies that stay by mistake only take room.
    fn remove_unused(&self, id: Uuid, book: &Book) {
        let photos = self.folder(id).join(PHOTOS);
        for entry in fs::read_dir(photos).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let photo = name.to_str().and_then(|name| name.strip_suffix(".jpg"));
            let photo = photo.and_then(id_of);
            if photo.is_some_and(|photo| !book.photos.contains_key(&photo)) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    fn write_state(
        &self,
        id: Uuid,
        state: State,
        stage: Progress,
        remarks: Vec<String>,
    ) -> Result<(), StoreError> {
        let state = State {
            stage,
            remarks,
            ..state
        };
        self.write_lasting(id, STATE, &state)
    }

    /// So that a power cut right afterwards does not take it back.
    fn write_lasting<T: Serialize + DeserializeOwned>(
        &self,
        id: Uuid,
        name: &str,
        value: &T,
    ) -> Result<(), StoreError> {
        let folder = self.folder(id);
        write(&folder, name, value)?;
        Ok(sync_dir(&folder)?)
    }

    fn read<T: DeserializeOwned>(&self, id: Uuid, name: &str) -> Result<T, StoreError> {
        let json = fs::read(self.folder(id).join(name))?;
        parse(&json)
    }

    /// Looks at the version first: a newer file may have any shape.
    fn read_version<T: DeserializeOwned>(
        &self,
        id: Uuid,
        name: &str,
        known: RangeInclusive<u32>,
    ) -> Result<T, StoreError> {
        #[derive(Deserialize)]
        struct Versioned {
            version: u32,
        }
        let json = fs::read(self.folder(id).join(name))?;
        let found = parse::<Versioned>(&json)?.version;
        if found > *known.end() {
            Err(StoreError::Newer)
        } else if found < *known.start() {
            Err(StoreError::Damaged)
        } else {
            parse(&json)
        }
    }

    fn ids(&self) -> io::Result<Vec<Uuid>> {
        Ok(self.folders()?.iter().filter_map(|n| id_of(n)).collect())
    }

    /// The names of the folders in `books`; none if there is no such folder.
    fn folders(&self) -> io::Result<Vec<String>> {
        let entries = match fs::read_dir(&self.books) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            entries => entries?,
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                names.extend(entry.file_name().into_string().ok());
            }
        }
        Ok(names)
    }
}

/// Does `work` while nobody else writes to the book. For the whole program, not
/// for one [`Store`]: two of them may be used at the same time.
fn alone<T>(id: Uuid, work: impl FnOnce() -> T) -> T {
    static BUSY: Mutex<BTreeMap<Uuid, Arc<Mutex<()>>>> = Mutex::new(BTreeMap::new());
    let mut busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
    let book = Arc::clone(busy.entry(id).or_default());
    drop(busy);
    let _alone = book.lock().unwrap_or_else(PoisonError::into_inner);
    work()
}

/// The id a name stands for, if it is written the way [`Store`] does it.
fn id_of(name: &str) -> Option<Uuid> {
    let id = Uuid::parse_str(name).ok()?;
    (id.to_string() == name).then_some(id)
}

/// Says nothing of what is wrong: that could name words of the book.
fn parse<T: DeserializeOwned>(json: &[u8]) -> Result<T, StoreError> {
    serde_json::from_slice(json).map_err(|_| StoreError::Damaged)
}

/// Writes the whole file or leaves the old one. The bytes are on the disk
/// before the file gets its name, so a power cut leaves the old or the new one.
fn write<T: Serialize + DeserializeOwned>(
    folder: &Path,
    name: &str,
    value: &T,
) -> Result<(), StoreError> {
    let json = serde_json::to_vec(value).ok();
    // Some values are written as something else, NaN as null. Better no new
    // file than one that nobody can read.
    let json = json.filter(|json| parse::<T>(json).is_ok());
    let json = json.ok_or_else(|| StoreError::Io("it cannot be put into a file".into()))?;
    let part = part_of(&folder.join(name));
    let written = File::create(&part)
        .and_then(|mut file| {
            file.write_all(&json)?;
            file.sync_all()
        })
        .and_then(|()| fs::rename(&part, folder.join(name)));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    Ok(written?)
}

/// The temporary file `target` is written as. Base may run twice, and the two
/// must not write into the same one.
pub(crate) fn part_of(target: &Path) -> PathBuf {
    target.with_extension(format!("{}.{PART}", std::process::id()))
}

/// Removes the temporary files a crash left in a folder, but none that another
/// program may be just writing.
fn clear_parts(folder: &Path) {
    let old = |path: &Path| {
        let changed = fs::metadata(path).and_then(|about| about.modified());
        changed.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > PART_AGE))
    };
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|end| end == PART) && old(&path) {
            let _ = fs::remove_file(path);
        }
    }
}

/// Makes new names in a folder last through a power cut. Elsewhere than on
/// Unix a folder cannot be opened for that.
fn sync_dir(folder: &Path) -> io::Result<()> {
    if cfg!(unix) {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::book::make;
    use crate::book::tests::{L, days_of, note, source};
    use crate::write::Texts;

    const ANNA: Uuid = Uuid::from_u128(0xA);
    const BEN: Uuid = Uuid::from_u128(0xB);
    const STOPPED: Progress = Progress::Unfinished(Why::Stopped);

    /// A data folder of its own.
    struct Place {
        dir: tempfile::TempDir,
        store: Store,
    }

    impl Place {
        fn new() -> Place {
            let dir = tempfile::tempdir().unwrap();
            let store = Store::at(dir.path());
            Place { dir, store }
        }

        fn started(&self, owner: Option<Uuid>) -> Uuid {
            self.store.create(owner, order(), &journey()).unwrap()
        }

        fn finished(&self, owner: Option<Uuid>) -> Uuid {
            let id = self.started(owner);
            self.store.finish(id, &book(), Vec::new()).unwrap();
            id
        }

        fn file(&self, id: Uuid, name: &str) -> PathBuf {
            self.dir.path().join(format!("books/{id}/{name}"))
        }

        fn ids(&self, owner: Option<Uuid>) -> Vec<Uuid> {
            self.store.list(owner).iter().map(|e| e.id).collect()
        }
    }

    fn order() -> Order {
        Order {
            tours: vec![Uuid::from_u128(7)],
            other_days: true,
            amount: Amount::Normal,
            title: Some("Am See".into()),
        }
    }

    /// Photos 1 and 2 on the first day, 101 on the second.
    fn journey() -> Source {
        Source {
            notes: vec![note(0, "kurz und gut")],
            ..source(&[&[L, L], &[L]])
        }
    }

    fn book() -> Book {
        let source = journey();
        make(
            &source,
            &days_of(&source),
            Amount::Normal,
            &Texts::default(),
        )
    }

    fn names(dir: &Path) -> Vec<String> {
        let name = |e: io::Result<fs::DirEntry>| e.unwrap().file_name().into_string().unwrap();
        let mut names: Vec<String> = fs::read_dir(dir).unwrap().map(name).collect();
        names.sort();
        names
    }

    fn own_part() -> String {
        format!(".{}.part", std::process::id())
    }

    fn cut(file: &Path) {
        let bytes = fs::read(file).unwrap();
        fs::write(file, &bytes[..bytes.len() / 2]).unwrap();
    }

    /// As a later version might write it.
    fn make_newer(file: &Path) {
        let mut json: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        json["version"] = json!(99);
        json.as_object_mut().unwrap().remove("order");
        json.as_object_mut().unwrap().remove("spreads");
        fs::write(file, json.to_string()).unwrap();
    }

    fn add_day_text(book: &mut Book) {
        let text = &mut book.days[0].text;
        let longer = format!("{}x", text.shown());
        text.edited = Some(longer);
    }

    #[test]
    fn a_book_belongs_to_its_account() {
        let place = Place::new();
        place.finished(Some(ANNA));
        assert_eq!(place.store.list(Some(ANNA)).len(), 1);
        assert!(place.store.list(Some(BEN)).is_empty() && place.store.list(None).is_empty());
    }

    #[test]
    fn books_without_an_account_move_over_once() {
        let place = Place::new();
        let ids = [place.finished(None), place.started(None)];
        // Its state can be read, so it must not be lost from the list.
        cut(&place.file(ids[0], BOOK));
        place.started(Some(BEN));
        assert_eq!(place.store.claim(ANNA).unwrap(), 2);
        assert_eq!(place.store.claim(BEN).unwrap(), 0);
        assert_eq!(place.ids(Some(ANNA)), [ids[1], ids[0]]);
        assert_eq!(place.ids(Some(BEN)).len(), 1);
        assert_eq!(place.store.state(ids[0]).unwrap().stage, Progress::Finished);
    }

    #[test]
    fn removing_an_account_takes_only_its_books() {
        let place = Place::new();
        let gone = place.finished(Some(ANNA));
        place.finished(Some(BEN));
        place.finished(None);
        assert_eq!(place.store.delete_of(ANNA).unwrap(), 1);
        assert!(!place.store.folder(gone).exists());
        assert_eq!(place.store.list(Some(BEN)).len(), 1);
        assert_eq!(place.store.list(None).len(), 1);
    }

    #[test]
    fn the_newest_book_is_the_first() {
        let place = Place::new();
        let ids: Vec<Uuid> = (0..4).map(|_| place.started(None)).collect();
        cut(&place.file(ids[1], STATE));
        let newest: Vec<Uuid> = ids.into_iter().rev().collect();
        assert_eq!(place.ids(None), newest);
    }

    #[test]
    fn the_list_tells_what_a_book_is() {
        let place = Place::new();
        let started = place.started(None);
        let entry = &place.store.list(None)[0];
        assert_eq!((entry.id, entry.unread), (started, None));
        assert_eq!((entry.title.as_str(), entry.pages), ("Am See", 0));
        assert_eq!(entry.cover, None);
        let state = entry.state.clone().unwrap();
        assert_eq!((state.order, state.stage), (order(), STOPPED));
        assert!(state.created_ms > 1_700_000_000_000);

        let finished = place.finished(None);
        place
            .store
            .change(finished, |book| {
                book.title.edited = Some("Zwei Tage".into());
                Ok(())
            })
            .unwrap();
        let of = |list: Vec<Entry>| (list[0].title.clone(), list[0].period.clone(), list[0].pages);
        let expected = ("Zwei Tage".into(), "1. bis 2. Januar 1970".into());
        let spreads = book().spreads.len();
        let (title, period, pages) = of(place.store.list(None));
        assert_eq!((title, period), expected);
        let key = part_key(&place.store.book(finished).unwrap(), Part::Cover);
        assert_eq!(place.store.list(None)[0].cover, Some(key));
        assert_eq!(pages, 2 + 2 * spreads);
        // What the user left out is not printed.
        place
            .store
            .change(finished, |book| {
                match &mut book.spreads[0] {
                    crate::Spread::Day { left_out, .. }
                    | crate::Spread::TwoDays { left_out, .. }
                    | crate::Spread::Route { left_out, .. }
                    | crate::Spread::Tours { left_out, .. } => *left_out = true,
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(of(place.store.list(None)).2, 2 * spreads);
    }

    #[test]
    fn a_damaged_book_is_listed_and_left_alone() {
        for (spoil, newer) in [(cut as fn(&Path), false), (make_newer, true)] {
            let place = Place::new();
            place.finished(None);
            let id = place.finished(None);
            let file = place.file(id, BOOK);
            spoil(&file);
            let before = fs::read(&file).unwrap();
            let refused = |result: Result<(), StoreError>| match result {
                Err(StoreError::Newer) => newer,
                Err(StoreError::Damaged) => !newer,
                _ => false,
            };
            let store = &place.store;
            assert!(refused(store.book(id).map(drop)));
            assert!(refused(store.change(id, |_| Ok(()))));
            assert!(refused(store.finish(id, &book(), Vec::new())));
            // Nor by a run that was not over.
            store.set_stage(id, STOPPED, Vec::new()).unwrap();
            assert!(refused(store.finish(id, &book(), Vec::new())));
            assert_eq!(fs::read(&file).unwrap(), before);

            let list = store.list(None);
            assert_eq!(list.len(), 2);
            let why = match newer {
                true => Unread::Newer,
                false => Unread::Damaged,
            };
            assert_eq!((list[0].id, list[0].unread), (id, Some(why)));
            assert!(list[0].state.is_some() && list[1].unread.is_none());
            assert!(store.list(Some(ANNA)).is_empty());
        }
    }

    /// As the version before wrote it: each tour has its way, whatever it has.
    pub(crate) fn of_version_two(id: Uuid) -> Value {
        let day = |date: &str| {
            json!({
                "date": date, "heading": "Ein Tag", "text": {"suggested": "0,1 km"},
                "quote": {"suggested": null}, "quote_note": null,
                "second": {"suggested": null}, "second_note": null,
                "photos": [], "from": null, "to": null
            })
        };
        let route = |tour: u128, name: &str| {
            json!({
                "tour": Uuid::from_u128(tour), "name": name,
                "line": [[[20.0, 10.0], [20.0, 10.001]]], "profile": [],
                "rows": [["Strecke", "0,1 km"], ["Dauer", "1:00 Stunden"]],
                "map": null, "map_tried": true, "credit": null
            })
        };
        json!({
            "version": 2, "id": id, "style": "Tourenbuch", "amount": "Normal",
            "title": {"suggested": "Touren"}, "period": "1. bis 2. Januar 1970",
            "cover": {"suggested": null}, "photos": {},
            "days": [day("1970-01-01"), day("1970-01-02")],
            "routes": [route(1, "Zum See"), route(2, "Um den Berg")],
            "spreads": [
                {"Route": {"route": 0, "left_out": false}},
                {"Route": {"route": 1, "left_out": false}}
            ]
        })
    }

    #[test]
    fn a_book_of_version_two_looks_as_before() {
        let place = Place::new();
        let id = place.finished(None);
        let old = of_version_two(id);
        fs::write(place.file(id, BOOK), old.to_string()).unwrap();
        let before = [0, 1].map(|route| crate::Spread::Route {
            route,
            left_out: false,
        });
        let book = place.store.book(id).unwrap();
        assert_eq!(book.spreads, before);
        let entry = &place.store.list(None)[0];
        assert_eq!((entry.unread, entry.pages), (None, 6));
        let folder = place.store.folder(id);
        let set = crate::typeset(&book, &folder, crate::Purpose::Print).unwrap();
        assert_eq!(set.pages(), 6);

        // Changed, it is still one that the version before can read.
        let rename = |book: &mut Book| {
            book.title.edited = Some("Zwei Touren".into());
            Ok(())
        };
        place.store.change(id, rename).unwrap();
        let mut stored: Value = place.store.read(id, BOOK).unwrap();
        assert_eq!(stored["title"]["edited"], "Zwei Touren");
        stored["title"] = old["title"].clone();
        for route in stored["routes"].as_array_mut().unwrap() {
            let date = route.as_object_mut().unwrap().remove("date");
            assert_eq!(date, Some(json!("")));
        }
        assert_eq!(stored, old);
    }

    #[test]
    fn only_books_of_known_versions_are_read() {
        let place = Place::new();
        let id = place.finished(None);
        let read = |version: u32| {
            let mut json = of_version_two(id);
            json["version"] = json!(version);
            fs::write(place.file(id, BOOK), json.to_string()).unwrap();
            place.store.book(id).map(|book| book.version)
        };
        assert!(matches!(read(1), Err(StoreError::Damaged)));
        assert!(matches!((read(2), read(3)), (Ok(2), Ok(3))));
        assert!(matches!(read(4), Err(StoreError::Newer)));
        assert_eq!(place.store.list(None)[0].unread, Some(Unread::Newer));
    }

    #[test]
    fn a_book_that_lost_its_pages_is_damaged() {
        let place = Place::new();
        let id = place.finished(None);
        fs::remove_file(place.file(id, BOOK)).unwrap();
        assert_eq!(place.store.list(None)[0].unread, Some(Unread::Damaged));
    }

    #[test]
    fn a_book_of_nobody_known_is_shown_to_all_and_left_alone() {
        let lose = |file: &Path| fs::remove_file(file).unwrap();
        for (spoil, why) in [
            (cut as fn(&Path), Unread::Damaged),
            (make_newer, Unread::Newer),
            (lose, Unread::Damaged),
        ] {
            let place = Place::new();
            let id = place.finished(Some(ANNA));
            spoil(&place.file(id, STATE));
            let files = |place: &Place| {
                let folder = place.store.folder(id);
                let read = |name: String| (fs::read(folder.join(&name)).unwrap(), name);
                let names = names(&folder).into_iter().filter(|name| name != PHOTOS);
                names.map(read).collect::<Vec<_>>()
            };
            let before = files(&place);
            for owner in [None, Some(ANNA), Some(BEN)] {
                let list = place.store.list(owner);
                assert_eq!(list.len(), 1);
                assert!(list[0].state.is_none());
                assert_eq!(list[0].unread, Some(why));
                // Nothing that is somebody else's.
                assert_eq!((list[0].title.as_str(), list[0].pages), ("", 0));
            }
            let store = &place.store;
            assert_eq!(store.claim(BEN).unwrap(), 0);
            assert_eq!(store.delete_of(ANNA).unwrap(), 0);
            assert!(store.keep(id, &Done::default()).is_err());
            assert!(store.set_source(id, &journey()).is_err());
            assert!(store.set_stage(id, STOPPED, Vec::new()).is_err());
            assert!(store.finish(id, &book(), Vec::new()).is_err());
            assert!(store.change(id, |_| Ok(())).is_err());
            assert_eq!(files(&place), before);
            // Only if the user wants it.
            store.delete(id).unwrap();
            assert!(store.list(None).is_empty());
        }
    }

    #[test]
    fn a_deleted_book_does_not_come_back() {
        let place = Place::new();
        let id = place.finished(None);
        let store = &place.store;
        let folder = store.folder(id);
        store.delete(id).unwrap();
        let gone = |result: Result<(), StoreError>| matches!(result, Err(StoreError::Gone));
        let all_gone = || {
            gone(store.keep(id, &Done::default()))
                && gone(store.set_source(id, &journey()))
                && gone(store.set_stage(id, STOPPED, Vec::new()))
                && gone(store.finish(id, &book(), Vec::new()))
                && gone(store.change(id, |_| Ok(())))
        };
        assert!(all_gone());
        assert!(!folder.exists());
        assert!(gone(store.delete(id)));
        assert!(names(&place.dir.path().join("books")).is_empty());
        // As if somebody had made it again.
        fs::create_dir_all(folder.join(PHOTOS)).unwrap();
        assert!(all_gone());
        assert!(store.list(None).is_empty());
    }

    #[test]
    fn only_used_photos_stay() {
        let place = Place::new();
        let id = place.started(None);
        let photos = place.store.folder(id).join(PHOTOS);
        assert!(photos.is_dir());
        let mut book = book();
        let left_out = Uuid::from_u128(2);
        book.photos.get_mut(&left_out).unwrap().left_out = true;
        let copy = |id: u128| format!("{}.jpg", Uuid::from_u128(id));
        let not_ours = ["urlaub.jpg".into(), format!("{}.png", Uuid::from_u128(5))];
        for name in [1, 2, 3, 101, 102].map(copy).iter().chain(&not_ours) {
            fs::write(photos.join(name), b"x").unwrap();
        }
        fs::write(place.file(id, "map-1.jpg"), b"x").unwrap();
        place.store.finish(id, &book, Vec::new()).unwrap();
        let mut used = [1, 2, 101].map(copy).to_vec();
        used.extend(not_ours);
        used.sort();
        assert_eq!(names(&photos), used);
        assert!(place.file(id, "map-1.jpg").exists());
    }

    #[test]
    fn a_copy_of_a_change_that_failed_goes() {
        let place = Place::new();
        let store = &place.store;
        let id = place.finished(None);
        let photos = place.file(id, PHOTOS);
        let named = format!("{}.jpg", Uuid::from_u128(1));
        let other = format!("{}.jpg", Uuid::from_u128(99));
        for name in [&named, &other] {
            fs::write(photos.join(name), "x").unwrap();
        }
        store.tidy(id);
        assert_eq!(names(&photos), [named]);
        // One that is still being made needs them all.
        let id = place.started(None);
        let copy = place.file(id, PHOTOS).join(other);
        fs::write(&copy, "x").unwrap();
        store.tidy(id);
        assert!(copy.is_file());
    }

    #[test]
    fn what_was_being_written_never_counts() {
        let place = Place::new();
        let id = place.started(None);
        let book = book();
        place.store.finish(id, &book, Vec::new()).unwrap();
        // One of a crash long ago, and one that another program writes now.
        let left = place.file(id, "book.1.part");
        let copy = place.file(id, "photos/a.1.part");
        let fresh = place.file(id, "state.2.part");
        // Of the settings, which lie beside the books.
        let beside = place.dir.path().join("books/.tmp1.part");
        for part in [&left, &copy, &beside, &fresh] {
            fs::write(part, b"{\"version\":").unwrap();
        }
        for part in [&left, &copy, &beside] {
            let file = File::options().write(true).open(part).unwrap();
            file.set_modified(SystemTime::now() - 2 * PART_AGE).unwrap();
        }
        assert_eq!(place.store.book(id).unwrap(), book);
        place
            .store
            .change(id, |book| {
                add_day_text(book);
                Ok(())
            })
            .unwrap();
        assert_ne!(place.store.book(id).unwrap(), book);
        assert!(
            names(&place.store.folder(id))
                .iter()
                .all(|n| !n.contains(&own_part()))
        );
        Store::at(place.dir.path());
        assert!(!left.exists() && !copy.exists() && !beside.exists() && fresh.exists());
    }

    #[test]
    fn leftovers_are_cleared_away_and_nothing_else() {
        let place = Place::new();
        let id = place.started(None);
        let books = place.dir.path().join("books");
        let (away, new) = (format!("{AWAY}{id}"), format!("{NEW}{id}"));
        for name in [&away, &new, ".weg-damit", "Eigenes"] {
            fs::create_dir(books.join(name)).unwrap();
            fs::write(books.join(name).join("x"), b"x").unwrap();
        }
        fs::write(books.join("settings.json"), b"{}").unwrap();
        fs::write(books.join(Uuid::from_u128(5).to_string()), b"x").unwrap();
        let store = Store::at(place.dir.path());
        let mut left = vec![
            ".weg-damit".to_owned(),
            Uuid::from_u128(5).to_string(),
            id.to_string(),
            "Eigenes".into(),
            "settings.json".into(),
        ];
        left.sort();
        assert_eq!(names(&books), left);
        assert_eq!(store.list(None).len(), 1);
    }

    #[test]
    fn nothing_is_there_before_the_first_book() {
        let place = Place::new();
        assert!(place.store.list(None).is_empty());
        assert_eq!(place.store.claim(ANNA).unwrap(), 0);
        assert_eq!(place.store.delete_of(ANNA).unwrap(), 0);
        assert!(names(place.dir.path()).is_empty());
    }

    #[test]
    fn books_that_cannot_be_looked_for_are_not_none() {
        let place = Place::new();
        // As a folder without the right to read it, but also for root.
        fs::write(place.dir.path().join("books"), b"x").unwrap();
        assert!(matches!(place.store.claim(ANNA), Err(StoreError::Io(_))));
        assert!(matches!(
            place.store.delete_of(ANNA),
            Err(StoreError::Io(_))
        ));
        assert!(place.store.list(None).is_empty());
    }

    #[test]
    fn a_run_goes_on_from_what_was_kept() {
        let place = Place::new();
        let store = &place.store;
        let id = place.started(Some(ANNA));
        assert_eq!(store.done(id).unwrap(), Done::default());
        assert!(matches!(store.book(id), Err(StoreError::Gone)));
        let done = Done {
            captions: [(Uuid::from_u128(1), Some("Hütte am Hang".into()))].into(),
            titled: true,
            ..Done::default()
        };
        store.keep(id, &done).unwrap();
        assert_eq!(store.done(id).unwrap(), done);

        let gone = Progress::Unfinished(Why::ModelGone);
        store.set_stage(id, gone, vec!["Weg".into()]).unwrap();
        let state = store.state(id).unwrap();
        assert_eq!((state.stage, state.remarks), (gone, vec!["Weg".into()]));
        store.finish(id, &book(), vec!["Gut".into()]).unwrap();
        let state = store.state(id).unwrap();
        assert_eq!(state.stage, Progress::Finished);
        assert_eq!(
            (state.remarks, state.owner),
            (vec!["Gut".into()], Some(ANNA))
        );
    }

    #[test]
    fn a_source_finds_its_photos_again() {
        let place = Place::new();
        let id = place.started(None);
        let first = Uuid::from_u128(1);
        let find = |photo: Uuid| (photo == first).then(|| PathBuf::from("found"));
        let source = place.store.source(id, &find).unwrap();
        assert_eq!(source.notes, journey().notes);
        let files: Vec<&Path> = source.photos.iter().map(|p| p.file.as_path()).collect();
        assert_eq!(files, ["found", "", ""].map(Path::new));

        place.store.set_source(id, &Source::default()).unwrap();
        assert!(place.store.source(id, &find).unwrap().photos.is_empty());
    }

    #[test]
    fn changes_wait_for_each_other() {
        let place = Place::new();
        let id = place.finished(None);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    // Of its own, as a command of the page may have it.
                    let store = Store::at(place.dir.path());
                    for _ in 0..10 {
                        let add = |book: &mut Book| {
                            add_day_text(book);
                            Ok(())
                        };
                        store.change(id, add).unwrap();
                        store.keep(id, &Done::default()).unwrap();
                    }
                });
            }
        });
        let longer = place.store.book(id).unwrap().days[0].text.shown().len();
        assert_eq!(longer, book().days[0].text.shown().len() + 40);
    }

    #[test]
    fn a_change_that_fails_changes_nothing() {
        let place = Place::new();
        let id = place.finished(None);
        let before = fs::read(place.file(id, BOOK)).unwrap();
        let failed = place.store.change(id, |book| {
            add_day_text(book);
            Err::<(), _>(BookError::Typeset("no".into()).into())
        });
        assert!(matches!(failed, Err(StoreError::Book(_))));
        // JSON has no such number: it could not be read back.
        let lost = place.store.change(id, |book| {
            book.photos.values_mut().next().unwrap().score = f32::NAN;
            Ok(())
        });
        assert!(matches!(lost, Err(StoreError::Io(_))));
        assert_eq!(fs::read(place.file(id, BOOK)).unwrap(), before);
    }

    #[test]
    fn a_finished_book_is_not_made_again() {
        let place = Place::new();
        let store = &place.store;
        let id = place.finished(None);
        store
            .change(id, |book| {
                add_day_text(book);
                Ok(())
            })
            .unwrap();
        let changed = store.book(id).unwrap();
        assert!(matches!(
            store.finish(id, &book(), Vec::new()),
            Err(StoreError::Finished)
        ));
        assert_eq!(store.book(id).unwrap(), changed);
        // The power went before the state was stored, and the run went on.
        store.set_stage(id, STOPPED, Vec::new()).unwrap();
        store.finish(id, &book(), Vec::new()).unwrap();
        assert_eq!(store.book(id).unwrap(), changed);
        assert_eq!(store.state(id).unwrap().stage, Progress::Finished);
    }
}
