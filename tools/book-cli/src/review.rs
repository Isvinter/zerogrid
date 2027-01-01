//! Makes the review of a year from a copy of the data folder of Base.

mod keywords;
mod list;
mod text;
mod work;

pub use text::rewrite;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use core_book::review::{
    NumbersPage, Outline, Review, ReviewHelpers, ReviewInput, ReviewKind, ReviewOrder, ReviewPage,
    ReviewRun, ReviewWriters, blank_pages, coarse, expected_pages, name_places, numbers, outline,
    produce_review, review_page, review_pdf, told_anew,
};
use core_book::{Halt, OnGone, Purpose};
use core_storage::Scope;
use photo_library::Library;
use review_source::{Asked, Maps, SourceError, gather};
use time::{Date, Month};
use uuid::Uuid;

use self::list::List;
use self::work::{Names, REVIEW, TOLD, Work};
use crate::cli::ReviewArgs;
use crate::german::{self, NoAnswer, count};
use crate::models::{self, ReviewModels};
use crate::progress::Progress;
use crate::steps::{Listener, Times};
use crate::target::{self, Target, not_written, size_of};
use crate::{check_tools, live, say, say_all, tours, zone};

const PAGE_DPI: f32 = 150.0;
/// The maps in a data folder.
const REGIONS: &str = "regions";

pub fn make(args: &ReviewArgs) -> Result<(), String> {
    live::check_data(&args.data, "Jahresrückblick")?;
    tours::check(&args.data)?;
    let copy = live::resolved(&args.data)?;
    for place in [copy].into_iter().chain(live::links_of(&args.data)?) {
        if let Some(path) = written_into(&place, args)? {
            return Err(format!(
                "„{}“ liegt in der Kopie des Datenordners. Darin schreibt dieses Programm nichts, \
                 nimm einen anderen Ordner.",
                path.display()
            ));
        }
    }
    let keywords = args.stichworte.as_deref().map(keywords::read).transpose()?;
    if args.liste {
        let mut year = Year::read(args)?;
        keywords::give(&keywords.unwrap_or_default(), &mut year.outline)?;
        year.list().iter().for_each(|line| say(line));
        return Ok(());
    }

    let output = args.output.as_deref();
    let target = Target::check("rueckblick", output, args.force, &[&args.seiten])?;
    args.work.as_deref().map_or(Ok(()), live::check_outside)?;
    check_tools()?;
    let models = (!args.ohne_modell).then(|| models::of_review(&args.modelle));
    let models = models.transpose()?;
    let mut times = Times::default();
    let since = Instant::now();
    let mut year = Year::read(args)?;
    keywords::give(&keywords.unwrap_or_default(), &mut year.outline)?;
    times.add("Zusammenstellen", since);
    let remarks = year.remarks();
    if year.is_empty() {
        return Err(nothing_for(args.jahr, &remarks));
    }
    say(&format!(
        "Gefunden: {}, {}, {}, {}",
        count(year.outline.chapters.len(), "Kapitel", "Kapitel"),
        count(year.input.tours.len(), "Tour", "Touren"),
        count(year.input.flights.len(), "Flug", "Flüge"),
        count(year.input.photos.len(), "Foto", "Fotos"),
    ));

    let names = models.as_ref().map(|models| Names {
        photos: args.modelle.foto_modell.clone(),
        texts: models
            .texts
            .is_some()
            .then(|| args.modelle.text_modell.clone()),
    });
    let work = Work::open(args.work.as_deref(), names)?;
    let (review, mut remarks) = produced(&year, &work, models.as_ref(), &mut times)?;
    remarks.extend(year.of_source.iter().cloned());
    if is_empty(&review) {
        return Err(nothing_for(args.jahr, &remarks));
    }
    // Before anything else can fail: the models took long.
    work.keep_made(REVIEW, &review)?;
    if work.folder.named().is_some() {
        let told = told_anew(&review, &year.outline, &year.input, &year.maps);
        work.keep_made(TOLD, &told)?;
    }

    say("Setze die Seiten …");
    let since = Instant::now();
    let (purpose, blanks) = match args.druck {
        true => (Purpose::Print, blank_pages(&review)),
        false => (Purpose::Screen, 0),
    };
    let pdf = review_pdf(&review, &work.folder.path, purpose).map_err(german::error)?;
    times.add("Seiten setzen", since);
    target.write(&pdf)?;
    if let Some(folder) = &args.seiten {
        write_pages(&review, &work.folder.path, folder)?;
    }
    say(&format!(
        "Fertig: {} ({}, {})",
        target.pdf.display(),
        count(review.printed().len() + blanks, "Seite", "Seiten"),
        size_of(&pdf),
    ));
    say_all("Zu beachten:", &remarks);
    let (photos, pages) = too_coarse(&review);
    let photos = count(photos, "Foto", "Fotos");
    say_all(
        &format!("Zu grob für einen guten Druck (unter 150 dpi), {photos}:"),
        &pages,
    );
    times.tell();
    Ok(())
}

/// How many photos on the pages are too coarse for a print, and a line for each page with
/// such.
fn too_coarse(review: &Review) -> (usize, Vec<String>) {
    let coarse = coarse(review);
    let pages = coarse.chunk_by(|a, b| a.0 == b.0).map(|on_page| {
        let dpi: Vec<String> = on_page.iter().map(|(_, dpi)| dpi.to_string()).collect();
        format!("{}: {} dpi", review.page_name(on_page[0].0), dpi.join(", "))
    });
    (coarse.len(), pages.collect())
}

/// What the copy has of the year.
struct Year {
    order: ReviewOrder,
    input: ReviewInput,
    outline: Outline,
    maps: Maps,
    persons: Vec<(Uuid, usize)>,
    /// How many photos each photo folder has.
    folders: Vec<usize>,
    /// What is missing, beside what the outline says of it.
    of_source: Vec<String>,
}

impl Year {
    /// Everything is read here; nothing is written but by the opening of the copy.
    fn read(args: &ReviewArgs) -> Result<Year, String> {
        let zone = zone();
        let app = tours::open(&args.data, args.login.as_deref())?;
        // Opening it would make a new one, and the next run would not know that it is
        // missing.
        let elsewhere = tempfile::tempdir()
            .map_err(|e| format!("Ein vorläufiger Ordner lässt sich nicht anlegen: {e}"))?;
        let has_library = args.data.join(live::LIBRARY).is_file();
        let of_library = if has_library {
            &args.data
        } else {
            elsewhere.path()
        };
        let library = Library::open(of_library).map_err(|e| source(e.into()))?;
        let owner = match app.photo_changes().0 {
            Scope::Unowned => None,
            Scope::Owner(user) => Some(user),
            Scope::Nobody => return Err(source(SourceError::NotSignedIn)),
        };
        let folders = library.folders(owner).map_err(|e| source(e.into()))?;
        keep_apart(
            args,
            &library.places_of_all().map_err(|e| source(e.into()))?,
        )?;
        let ends = [(Month::January, 1), (Month::December, 31)]
            .map(|(month, day)| Date::from_calendar_date(args.jahr, month, day));
        let [Ok(from), Ok(to)] = ends else {
            return Err(format!("Mit dem Jahr {} geht es nicht.", args.jahr));
        };
        let always_outdoor = args.folders.iter().map(|number| {
            let folder = folders.get(number - 1);
            folder.map(|folder| folder.id).ok_or_else(|| {
                format!("Einen Fotoordner mit der Nummer {number} gibt es nicht. {LISTED}")
            })
        });
        let asked = Asked {
            from,
            to,
            tours: true,
            flights: true,
            folders: None,
            always_outdoor: always_outdoor.collect::<Result<BTreeSet<_>, _>>()?,
        };
        let offset = |ms| zone.offset_min(ms);
        let input = gather(&app, &library, &asked, &offset).map_err(source)?;
        let maps = Maps::open(&args.data).map_err(source)?;
        let persons = list::persons(&input);
        let chosen = args.persons.iter().map(|number| {
            let person = persons.get(number - 1);
            person.map(|(id, _)| *id).ok_or_else(|| {
                format!("Eine Person mit der Nummer {number} gibt es nicht. {LISTED}")
            })
        });
        let order = ReviewOrder {
            from,
            to,
            kind: args.art.into(),
            extent: args.umfang.into(),
            persons: chosen.collect::<Result<_, _>>()?,
            title: args.titel.clone().unwrap_or_else(|| args.jahr.to_string()),
            below: args
                .darunter
                .clone()
                .unwrap_or_else(|| "Unterwegs".to_owned()),
        };
        let mut of_source = input.problems.clone();
        if !has_library {
            of_source.push(format!(
                "In der Kopie fehlt {}: Fotos aus den Fotoordnern sind nicht dabei",
                live::LIBRARY
            ));
        }
        // The folder itself is made by the opening of the copy.
        let regions = std::fs::read_dir(args.data.join(REGIONS));
        if regions.map_or(true, |mut regions| regions.next().is_none()) {
            of_source.push(format!(
                "In der Kopie sind keine Karten (Ordner {REGIONS}): Namen von Orten und das Relief \
                 sind nicht dabei"
            ));
        }
        of_source.extend(maps_unread(maps.unread_regions()));
        Ok(Year {
            outline: outline(&input, &order),
            order,
            input,
            maps,
            persons,
            folders: folders.iter().map(|folder| folder.photos).collect(),
            of_source,
        })
    }

    fn remarks(&self) -> Vec<String> {
        [&self.outline.hints[..], &self.of_source].concat()
    }

    /// Whether there would be no page with anything on it.
    fn is_empty(&self) -> bool {
        let counts = self.order.kind != ReviewKind::Family;
        let numbers: NumbersPage = numbers(&self.input, &self.outline);
        self.outline.chapters.is_empty() && !(counts && !numbers.is_empty())
    }

    fn list(&self) -> Vec<String> {
        let list = List {
            order: &self.order,
            outline: &self.outline,
            titles: &name_places(&self.input, &self.outline, &self.maps).titles,
            input: &self.input,
            pages: (!self.is_empty())
                .then(|| expected_pages(&self.input, &self.outline, &self.order)),
            persons: &self.persons,
            folders: &self.folders,
            remarks: &self.remarks(),
        };
        list.lines()
    }
}

const LISTED: &str = "Welche es gibt, zeigt --liste.";

/// What would be written into the folder `place`, wherever links lead.
fn written_into<'a>(place: &Path, args: &'a ReviewArgs) -> Result<Option<&'a Path>, String> {
    let folders = [&args.seiten, &args.work];
    target::inside(place, args.output.as_deref(), &folders)
}

/// Refuses to write into a folder with photos, whoever they belong to. Which folder that
/// is is not told.
fn keep_apart(args: &ReviewArgs, folders: &[PathBuf]) -> Result<(), String> {
    for folder in folders {
        // One that is not to be found is nowhere to write into.
        let photos = live::resolved(folder).unwrap_or_else(|_| folder.clone());
        if let Some(path) = written_into(&photos, args)? {
            return Err(format!(
                "„{}“ liegt in einem Ordner mit Fotos. Darin ändert dieses Programm nichts, nimm \
                 einen anderen Ordner.",
                path.display()
            ));
        }
    }
    Ok(())
}

fn maps_unread(regions: usize) -> Option<String> {
    let without = "Namen von dort fehlen vielleicht";
    match regions {
        0 => None,
        1 => Some(format!(
            "Zu 1 Region der installierten Karten lässt sich die Suche nicht lesen. {without}"
        )),
        n => Some(format!(
            "Zu {n} Regionen der installierten Karten lässt sich die Suche nicht lesen. {without}"
        )),
    }
}

/// Without names and paths.
fn source(error: SourceError) -> String {
    match error {
        SourceError::NotSignedIn => "In dieser Kopie ist niemand angemeldet.".to_owned(),
        SourceError::AccountChanged => {
            "Das Konto in dieser Kopie hat gerade gewechselt. Schließe, was sie offen hat.".into()
        }
        SourceError::App(why) => {
            format!("Die Touren und Flüge lassen sich nicht lesen: {why}")
        }
        SourceError::Library(why) => format!("Die Fotoordner lassen sich nicht lesen: {why}"),
        SourceError::Maps(why) => {
            format!("Die installierten Karten lassen sich nicht lesen ({why}).")
        }
    }
}

/// That there is no review, and what may be the reason.
fn nothing_for(year: i32, reasons: &[String]) -> String {
    let mut told = format!("Für einen Rückblick auf {year} ist nichts da.");
    for reason in reasons {
        told.push_str("\n  ");
        told.push_str(reason);
    }
    told
}

fn is_empty(review: &Review) -> bool {
    let pages = review.pages();
    let mut pages = pages.iter();
    pages.all(|page| matches!(page, ReviewPage::Cover | ReviewPage::Map))
}

fn produced(
    year: &Year,
    work: &Work,
    models: Option<&ReviewModels>,
    times: &mut Times,
) -> Result<(Review, Vec<String>), String> {
    let texts = models.and_then(|models| models.texts.as_ref());
    let helpers = ReviewHelpers {
        judge: models.map(|models| &*models.judge),
        writers: ReviewWriters {
            writer: texts.map(|(writer, _)| &**writer),
            prover: texts.map(|(_, prover)| &**prover),
        },
    };
    let progress = Progress::of_this_terminal();
    let listener = Listener::new(&progress);
    let run = ReviewRun {
        progress: &|stage, n, all| listener.hear(stage, n, all),
        keep: &|done| work.keep(done),
        stop: &AtomicBool::new(false),
        on_gone: OnGone::Plain,
    };
    let mut done = work.done();
    let made = produce_review(
        &year.order,
        &year.outline,
        &year.input,
        &year.maps,
        &work.folder.path,
        &helpers,
        &mut done,
        &run,
    );
    listener.end(times);
    let (review, _, mut remarks) = made.map_err(|halt| match halt {
        Halt::Failed(error) => german::error(error),
        Halt::Stopped => "Der Rückblick ist nicht fertig geworden.".to_owned(),
        Halt::Gone => german::no_answer(&NoAnswer {
            what: "der Rückblick",
            kept: work.folder.named(),
            keep: "--work",
            without: " mit --ohne-modell",
        }),
    })?;
    let keep = work.folder.named().map(|_| "--work");
    let nothing = german::nothing_judged(review.photos.len(), &done.photos, keep);
    remarks.splice(0..0, nothing);
    Ok((review, remarks))
}

/// As "01-deckblatt.jpg" and "05-kapitel-1-fotos.jpg", so that they lie in order.
fn write_pages(review: &Review, work: &Path, folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| not_written(folder, &e))?;
    for (page, number) in review.printed().into_iter().zip(1..) {
        let name = match page {
            ReviewPage::Cover => "deckblatt".to_owned(),
            ReviewPage::Numbers => "zahlen".to_owned(),
            ReviewPage::Map => "karte".to_owned(),
            ReviewPage::Opener(chapter) => format!("kapitel-{}", review.number_of(chapter)),
            ReviewPage::Photos(chapter, _) => {
                format!("kapitel-{}-fotos", review.number_of(chapter))
            }
            ReviewPage::Closing => "schluss".to_owned(),
        };
        let jpeg = review_page(review, work, page, PAGE_DPI).map_err(german::error)?;
        let file = folder.join(format!("{number:02}-{name}.jpg"));
        std::fs::write(&file, jpeg).map_err(|e| not_written(&file, &e))?;
    }
    Ok(())
}
