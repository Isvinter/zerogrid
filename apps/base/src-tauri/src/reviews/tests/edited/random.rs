//! Whatever is done one after the other, as the page asks for it: the store, the steps back,
//! copies and folders that come and go together. Whether the pages tell what is true has a
//! test like this in `core_book`.

use std::panic::{AssertUnwindSafe, catch_unwind};

use core_book::review::{Review, ReviewKind};

use super::*;

const BOOKS: u64 = 8;
const STEPS: usize = 24;
/// Why a change may be refused here; all else is a failure.
const REFUSED: [&str; 4] = [
    "review_not_in_book",
    "review_no_other",
    "review_no_proposal",
    "review_photo_gone",
];
/// Comes with the first change of a book that was stored without it, and then stays.
const TOLD: &str = "told.json";

type Files = Vec<(PathBuf, Vec<u8>)>;

/// The same numbers for the same seed.
struct Dice(u64);

impl Dice {
    fn below(&mut self, end: usize) -> usize {
        let next = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = next.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % end
    }

    fn one_of<T: Clone>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())].clone()
    }

    /// One the page could send; seldom for a page or a field there is not.
    fn edit(&mut self, open: &Value, review: &Review, found: &Found) -> Value {
        let pages = open["made"]["pages"].as_array().unwrap();
        let pages: Vec<&Value> = pages.iter().map(|page| &page["page"]).collect();
        let any = self.one_of(&pages).clone();
        let mut of_photos = pages;
        of_photos.retain(|page| page["photos"].is_array());
        let (chapter, page, field) = match self.below(8) {
            0 => (self.below(4), self.below(4), self.below(4)),
            _ => {
                let at = &self.one_of(&of_photos)["photos"];
                let [chapter, page] = [0, 1].map(|i| at[i].as_u64().unwrap() as usize);
                let fields = review.chapters[chapter].pages[page].photos.len();
                (chapter, page, self.below(fields))
            }
        };
        // Their ids are other ones each time.
        let mut known: Vec<Uuid> = review.photos.keys().copied().collect();
        known.sort_by_key(|id| review.photos[id].taken);
        let photo = match self.below(4) {
            0 => self.one_of(&found.photos),
            1 => self.one_of(&found.same.concat()),
            _ => self.one_of(&known),
        };
        let texts = [json!(null), json!(""), json!("Emma und Opa")];
        let text = self.one_of(&texts);
        let line = text.as_str().unwrap_or_default();
        match self.below(20) {
            0..=3 => put(photos(chapter, page), field, photo),
            4 | 5 => put(any, 0, photo),
            6 | 7 => json!({ "leave_out": { "chapter": chapter, "page": page, "field": field } }),
            8 | 9 => count(chapter, page, self.below(4) + 1),
            10 => json!({ "next_cut": { "chapter": chapter, "page": page } }),
            11 | 12 => {
                let after = self.one_of(&[Value::Null, json!(page)]);
                json!({ "insert_page": { "chapter": chapter, "after": after } })
            }
            13 => json!({ "remove_page": { "chapter": chapter, "page": page } }),
            14 => {
                let page = self.one_of(&["numbers", "map", "closing"]);
                json!({ "hide": { "page": page, "hidden": self.below(3) > 0 } })
            }
            15 => self.one_of(&[title(line), json!({ "below": line })]),
            16 => self.one_of(&[
                json!({ "chapter_title": { "chapter": chapter, "title": text } }),
                json!({ "chapter_text": { "chapter": chapter, "text": text } }),
                json!({ "place": { "chapter": chapter, "page": page, "place": text } }),
            ]),
            17 => json!({ "next_colour": { "page": any } }),
            18 => {
                let photo = self.one_of(&on(open, "cover"));
                json!({ "crop": { "photo": photo, "crop": { "x": 0.2, "y": 0.8 } } })
            }
            _ => json!({ "as_proposed": { "page": any } }),
        }
    }
}

/// What the search finds: some photos, and some that are there with two ids each.
struct Found {
    photos: Vec<Uuid>,
    same: Vec<[Uuid; 2]>,
}

/// A book with its files before each change that can be taken back.
struct Changed<'a> {
    year: &'a Year,
    found: &'a Found,
    id: Uuid,
    before: Vec<Files>,
}

impl<'a> Changed<'a> {
    fn new(year: &'a Year, found: &'a Found, id: Uuid) -> Self {
        let before = Vec::new();
        Changed {
            year,
            found,
            id,
            before,
        }
    }

    fn files(&self) -> Files {
        self.year.files(self.id)
    }

    /// Each photo stands once, and there are copies of just those a file names.
    fn is_whole(&self) {
        let review = self.year.reviews().store.review(self.id).unwrap();
        let of_chapters = review.chapters.iter().flat_map(|chapter| {
            let pages = chapter.pages.iter().flat_map(|page| &page.photos);
            pages.chain([&chapter.opener])
        });
        let standing = of_chapters.chain([&review.cover.photo, &review.numbers.photo]);
        let mut seen = BTreeSet::new();
        for photo in standing.flatten() {
            assert!(seen.insert(*photo), "a photo stands twice");
        }
        for ids in &self.found.same {
            let twice = ids.iter().all(|id| seen.contains(id));
            assert!(!twice, "a photo stands twice, with two ids");
        }

        let mut named = BTreeSet::new();
        for (path, bytes) in self.files() {
            let name = path.file_name().unwrap().to_str().unwrap();
            if name.starts_with("step-") || ["review.json", "proposal.json"].contains(&name) {
                let file: Value = serde_json::from_slice(&bytes).unwrap();
                let photos = file["photos"].as_object().unwrap().keys();
                named.extend(photos.map(|photo| format!("{photo}.jpg")));
            }
        }
        let folder = self.year.reviews().store.folder(self.id).join("photos");
        let copies = fs::read_dir(folder).unwrap();
        let copies = copies.map(|copy| copy.unwrap().file_name().into_string().unwrap());
        assert_eq!(copies.collect::<BTreeSet<String>>(), named);
    }

    /// Does something; whether that changed anything, and whether it was refused.
    fn change(&mut self, dice: &mut Dice) -> [bool; 2] {
        let before = self.files();
        let review = self.year.reviews().store.review(self.id).unwrap();
        let edit = dice.edit(&self.year.opened(self.id), &review, self.found);
        // Only to be seen if this fails: which photos are in the book is not the same each time.
        println!("{edit}");
        let changed = self.year.try_change(self.id, edit);
        let now = self.files();
        if let Err(error) = &changed {
            assert!(REFUSED.contains(&error.code), "{}", error.code);
            assert!(now == before, "refused, and changed all the same");
        }
        let has_changed = now != before;
        if has_changed {
            self.before.push(before);
        }
        let open = self.year.opened(self.id);
        assert_eq!(open["undo"], !self.before.is_empty());
        self.is_whole();
        [has_changed, changed.is_err()]
    }

    /// Takes back the last change, if there is one.
    fn undo(&mut self) {
        let now = self.files();
        self.year.undo(self.id);
        let mut expected = self.before.pop().unwrap_or_else(|| now.clone());
        let is_told = |(path, _): &&(PathBuf, Vec<u8>)| path.ends_with(TOLD);
        if !expected.iter().any(|file| is_told(&file)) {
            expected.extend(now.iter().find(is_told).cloned());
            expected.sort();
        }
        assert!(self.files() == expected, "this is not what was there");
        self.is_whole();
    }

    /// A second book, which knows nothing of the changes of this one.
    fn copied(&self) -> Self {
        let copy = self
            .year
            .reviews()
            .copy(self.year.scope(), self.id, "", &MUCH);
        let copy = json_of(copy.unwrap());
        let copy = Changed::new(self.year, self.found, uuid(&copy["entry"]["id"]));
        copy.is_whole();
        copy
    }
}

impl Year {
    fn made_as(&self, kind: ReviewKind) -> Uuid {
        let mut asked = asked();
        asked.order.kind = kind;
        let id = self.reviews().compose(&self.sources(), asked).unwrap();
        self.run(&self.begin(id), &PLAIN);
        id
    }

    /// As of a book that was made before it could be changed, but with each field spelled
    /// out, as the first step back leaves it.
    fn spelled_out(&self, id: Uuid) {
        self.as_then(id);
        let review = || self.reviews().store.review(id).unwrap();
        let first = review();
        self.change(id, title("Für Oma"));
        self.undo(id);
        assert!(review() == first && !self.is_told(id));
    }
}

/// Makes a book, and changes it and its copies. How often something changed, and was refused.
fn run(year: &Year, found: &Found, seed: u64) -> [usize; 2] {
    let mut dice = Dice(seed);
    let kinds = [ReviewKind::Mixed, ReviewKind::Family, ReviewKind::Outdoor];
    let id = year.made_as(dice.one_of(&kinds));
    if seed.is_multiple_of(2) {
        year.spelled_out(id);
    }
    let mut books = vec![Changed::new(year, found, id)];
    let (mut is_away, mut sums) = (false, [0; 2]);
    for _ in 0..STEPS {
        let book = books.last_mut().unwrap();
        match dice.below(12) {
            0 | 1 => {
                println!("back");
                book.undo();
            }
            2 => {
                println!("the folder comes or goes");
                let turn = if is_away { Year::plug_in } else { Year::unplug };
                turn(year);
                is_away = !is_away;
            }
            3 => {
                println!("copied");
                let copy = book.copied();
                books.push(copy);
            }
            _ => {
                let of_it = book.change(&mut dice);
                sums = [0, 1].map(|at| sums[at] + usize::from(of_it[at]));
            }
        }
    }
    if is_away {
        year.plug_in();
    }
    for mut book in books {
        // The last time there is nothing to take back.
        for _ in 0..=book.before.len() {
            book.undo();
        }
    }
    sums
}

#[test]
fn a_book_stays_whole_and_goes_back_whatever_is_done() {
    needs_ffmpeg!();
    let year = Year::new();
    let (_, folder) = year.s.folder("b", &["Oma.jpg"]);
    // Those of the folder that comes and goes are in a tour as well.
    let same = ["0206-1", "0207-1", "0213-1"].map(|day| {
        let name = format!("IMG-2025{day}.jpg");
        let of_tour = year.s.of_tour(&name, Some("2025-02-08T12:00:00Z"));
        [year.s.id(&year.path.join(name)), of_tour]
    });
    let found = Found {
        // The second one has no date.
        photos: vec![
            year.s.of_tour("tour", Some("2025-09-12T09:00:00Z")),
            year.s.id(&folder.join("Oma.jpg")),
        ],
        same: same.into(),
    };
    let mut sums = [0; 2];
    for seed in 1..=BOOKS {
        let of_it = catch_unwind(AssertUnwindSafe(|| run(&year, &found, seed)));
        let of_it = of_it.unwrap_or_else(|_| panic!("the seed was {seed}"));
        sums = [0, 1].map(|at| sums[at] + of_it[at]);
    }
    // Else the dice roll mostly what is not there.
    let [changed, refused] = sums;
    assert!(changed > 60 && refused > 10, "{changed} {refused}");
}
