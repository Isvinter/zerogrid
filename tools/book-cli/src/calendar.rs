//! Makes a photo calendar from a folder.

mod days;
mod faces;
mod work;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use core_book::calendar::{
    Calendar, CalendarOrder, Holidays, LeftOut, Offer, OwnDay, Page, calendar_page, calendar_pdf,
    coarse, no_room, produce_calendar, year_title,
};
use core_book::{
    BookError, Halt, Judge, LocalTime, OnGone, Purpose, Run, from_folder, other_formats, unchecked,
};
use face_prints::{Model, ModelError};
use photo_library::print_of;
use uuid::Uuid;

use self::faces::People;
use self::work::Work;
use crate::cli::CalendarArgs;
use crate::german::{self, NoAnswer, count};
use crate::progress::Progress;
use crate::steps::{Listener, Times};
use crate::target::{self, Target, not_written, size_of};
use crate::{check_tools, live, models, say, say_all};

const SHEET_DPI: f32 = 150.0;

/// A photo of the folder.
struct Dated {
    /// Made of its content, so that what was found out of it stays right.
    id: Uuid,
    print: [u8; 32],
    file: PathBuf,
    taken: LocalTime,
}

pub fn make(args: &CalendarArgs) -> Result<(), String> {
    live::check_outside(&args.folder)?;
    keep_apart(args)?;
    let output = args.output.as_deref();
    let target = Target::check("kalender", output, args.force, &[&args.sheets])?;
    let own = args.days.as_deref().map(days::read).transpose()?;
    let own = own.unwrap_or_default();
    let model = (!args.plain).then_some(args.model.as_str());
    let work = Work::open(args.work.as_deref(), model)?;
    check_tools()?;
    let judge = model.map(|name| models::calendar_judge(name, args.ollama.as_deref()));
    let judge = judge.transpose()?;
    let finder = args.faces.as_deref().map(open_finder).transpose()?;

    let (photos, left_out) = photos_in(&args.folder)?;
    if photos.is_empty() {
        return Err(nothing_for(
            "ist nichts da: kein Foto mit einem Datum",
            &left_out,
        ));
    }
    say(&format!(
        "Gefunden: {} mit Datum",
        count(photos.len(), "Foto", "Fotos")
    ));
    let progress = Progress::of_this_terminal();
    let mut times = Times::default();
    let people = match &finder {
        Some(finder) => {
            let since = Instant::now();
            let tell = |n, all| progress.show("Suche Gesichter", n, all);
            let people = faces::find(&photos, finder, &work, &tell);
            progress.end();
            times.add("Gesichter suchen", since);
            Some(people?)
        }
        None => {
            say(
                "Ohne --faces sucht das Programm keine Gesichter: Wer auf einem Foto ist, zählt \
                 dann nicht, und Köpfe können angeschnitten sein.",
            );
            None
        }
    };
    // Not needed any more, and it is large.
    drop(finder);
    if let Some(people) = &people {
        tell_people(people, &args.persons)?;
    }

    let order = order(args);
    let offers = offers(photos, people.as_ref());
    let (calendar, mut remarks) = produced(
        &order,
        &own,
        &offers,
        &work,
        judge.as_deref(),
        &progress,
        &mut times,
    )?;
    remarks.extend(left_out);
    if judge.is_none() {
        remarks.extend(nobody_checked(&calendar));
    }
    if calendar.photos.is_empty() {
        return Err(nothing_for("ist kein Foto zu gebrauchen", &remarks));
    }
    // Before anything else can fail: the model took long.
    let written = work.folder.write("calendar.json", &calendar);
    written.map_err(|e| not_written(&work.folder.path.join("calendar.json"), &e))?;

    say("Setze die Seiten …");
    let since = Instant::now();
    let pdf = calendar_pdf(&calendar, &work.folder.path, Purpose::Screen);
    let pdf = pdf.map_err(german::error)?;
    times.add("Seiten setzen", since);
    target.write(&pdf)?;
    if let Some(folder) = &args.sheets {
        write_sheets(&calendar, &work.folder.path, folder)?;
    }
    say(&format!(
        "Fertig: {} ({}, {})",
        target.pdf.display(),
        count(calendar.pages().count(), "Seite", "Seiten"),
        size_of(&pdf),
    ));
    tell_problems(&calendar, &remarks);
    times.tell();
    Ok(())
}

/// Refuses to write into the folder with the photos, wherever links lead.
fn keep_apart(args: &CalendarArgs) -> Result<(), String> {
    let photos = live::resolved(&args.folder)?;
    let folders = [&args.sheets, &args.work];
    if let Some(path) = target::inside(&photos, args.output.as_deref(), &folders)? {
        return Err(format!(
            "„{}“ liegt im Ordner mit den Fotos. Darin ändert dieses Programm nichts, nimm einen \
             anderen Ordner.",
            path.display()
        ));
    }
    // Then the photos are what an earlier run left there.
    if let Some(work) = &args.work
        && photos.starts_with(live::resolved(work)?)
    {
        return Err(format!(
            "Der Ordner mit den Fotos liegt in „{}“. Nimm für --work einen anderen Ordner.",
            work.display()
        ));
    }
    Ok(())
}

/// That there is no calendar, and what may be the reason.
fn nothing_for(what: &str, reasons: &[String]) -> String {
    let mut told = format!("Für einen Kalender {what}.");
    for reason in reasons {
        told.push_str("\n  ");
        told.push_str(reason);
    }
    told
}

fn open_finder(file: &Path) -> Result<Model, String> {
    let shown = file.display();
    Model::open(file).map_err(|error| match error {
        ModelError::Unreadable(why) => {
            format!("„{shown}“ lässt sich nicht lesen: {why}")
        }
        ModelError::Broken => {
            format!("„{shown}“ ist nicht das Modell AuraFace, das gebraucht wird.")
        }
        ModelError::Failed => {
            "Das Modell für Gesichter läuft hier nicht. Vielleicht fehlt Speicher.".to_owned()
        }
    })
}

/// The photos of a folder that have a date, each content once, and what is to be
/// told of the others. They are found and dated as for a book.
fn photos_in(folder: &Path) -> Result<(Vec<Dated>, Vec<String>), String> {
    // The zone is for tracks only.
    let photos = match from_folder(folder, &|_| 0) {
        Ok(source) => source.photos,
        Err(BookError::NoContent(_)) => Vec::new(),
        Err(error) => return Err(german::error(error)),
    };
    let (mut undated, mut closed) = (0, 0);
    let mut known = BTreeSet::new();
    let mut dated = Vec::new();
    for photo in photos {
        let Some(taken) = photo.taken else {
            undated += 1;
            continue;
        };
        let Ok(print) = print_of(&photo.file) else {
            closed += 1;
            continue;
        };
        if known.insert(print) {
            dated.push(Dated {
                id: Uuid::new_v5(&Uuid::NAMESPACE_OID, &print),
                print,
                file: photo.file,
                taken,
            });
        }
    }
    let mut left_out = Vec::new();
    if undated > 0 {
        let photos = count(undated, "Foto", "Fotos");
        left_out.push(format!(
            "Nicht dabei, weil ein Aufnahmedatum fehlt: {photos}."
        ));
    }
    if closed > 0 {
        let photos = count(closed, "Foto", "Fotos");
        left_out.push(format!(
            "Nicht dabei, weil es sich nicht öffnen lässt: {photos}."
        ));
    }
    let mut endings = other_formats(folder).map_err(german::error)?;
    if !endings.is_empty() {
        let files = count(endings.len(), "Bild oder Video", "Bilder oder Videos");
        endings.sort();
        endings.dedup();
        left_out.push(format!(
            "Nicht dabei, weil ein Kalender dieses Format nicht kennt: {files} (.{}).",
            endings.join(", .")
        ));
    }
    Ok((dated, left_out))
}

/// Tells the persons with their numbers; an error if one of `wanted` is not
/// there.
fn tell_people(people: &People, wanted: &[usize]) -> Result<(), String> {
    if people.sizes.is_empty() {
        say("Personen auf den Fotos: keine, die auf mindestens drei Fotos ist.");
    } else {
        say("Personen auf den Fotos, zu wählen mit --person <Nummer>:");
    }
    for (number, size) in (1..).zip(&people.sizes) {
        let chosen = if wanted.contains(&number) {
            " (gewählt)"
        } else {
            ""
        };
        say(&format!("  {number}: {size} Gesichter{chosen}"));
    }
    match wanted.iter().find(|number| **number > people.sizes.len()) {
        Some(missing) => Err(format!(
            "Eine Person mit der Nummer {missing} gibt es nicht."
        )),
        None => Ok(()),
    }
}

fn person_id(number: usize) -> Uuid {
    Uuid::from_u128(number as u128)
}

fn order(args: &CalendarArgs) -> CalendarOrder {
    let regional = args.land.iter().flat_map(|land| land.regional());
    let ticked = regional.filter(|(_, at_first)| *at_first);
    CalendarOrder {
        first: args.begin,
        title: year_title(args.begin),
        below: "Unser Jahr".to_owned(),
        persons: args.persons.iter().copied().map(person_id).collect(),
        holidays: Holidays {
            land: args.land,
            regional: ticked.map(|(regional, _)| *regional).collect(),
        },
    }
}

fn offers(photos: Vec<Dated>, people: Option<&People>) -> Vec<Offer> {
    let offer = |photo: Dated| {
        let on_photo = people.and_then(|people| people.on_photos.get(&photo.id));
        let on_photo = on_photo.cloned().unwrap_or_default();
        Offer {
            id: photo.id,
            file: photo.file,
            taken: photo.taken,
            persons: on_photo.persons.into_iter().map(person_id).collect(),
            faces: on_photo.faces,
            // No model said what is on it.
            people: 0,
            shows: None,
        }
    };
    photos.into_iter().map(offer).collect()
}

fn produced(
    order: &CalendarOrder,
    own: &[OwnDay],
    offers: &[Offer],
    work: &Work,
    judge: Option<&dyn Judge>,
    progress: &Progress<std::io::Stdout>,
    times: &mut Times,
) -> Result<(Calendar, Vec<String>), String> {
    let listener = Listener::new(progress);
    let run = Run {
        progress: &|stage, n, all| listener.hear(stage, n, all),
        keep: &|done| work.keep(done),
        stop: &AtomicBool::new(false),
        on_gone: OnGone::Plain,
    };
    let mut done = work.done();
    let folder = &work.folder.path;
    let made = produce_calendar(order, own, offers, folder, judge, &mut done, &run);
    listener.end(times);
    let made = made.map_err(|halt| match halt {
        Halt::Failed(error) => german::error(error),
        Halt::Stopped => "Der Kalender ist nicht fertig geworden.".to_owned(),
        Halt::Gone => german::no_answer(&NoAnswer {
            what: "der Kalender",
            kept: work.folder.named(),
            keep: "--work",
            without: " mit --plain",
        }),
    })?;
    Ok(made)
}

/// Tells of the printed photos: no words tell what is on those of a folder, and no model
/// judged any.
fn nobody_checked(calendar: &Calendar) -> Option<String> {
    let sheets = calendar.sheets.iter().flat_map(|sheet| &sheet.photos);
    let photos = sheets.chain([&calendar.cover.photo]).flatten();
    let photos: BTreeSet<&Uuid> = photos.collect();
    unchecked(photos.len()).map(|told| format!("{told}."))
}

/// As "00-deckblatt.jpg" and "01-2028-01.jpg", so that they lie in order.
fn write_sheets(calendar: &Calendar, work: &Path, folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| not_written(folder, &e))?;
    for page in calendar.pages() {
        let name = match page {
            Page::Cover => "00-deckblatt.jpg".to_owned(),
            Page::Month(sheet) => {
                let (year, month) = calendar.month(sheet);
                format!("{:02}-{year}-{month:02}.jpg", sheet + 1)
            }
        };
        let jpeg = calendar_page(calendar, work, page, SHEET_DPI).map_err(german::error)?;
        let file = folder.join(name);
        std::fs::write(&file, jpeg).map_err(|e| not_written(&file, &e))?;
    }
    Ok(())
}

fn tell_problems(calendar: &Calendar, remarks: &[String]) {
    say_all("Zu beachten:", remarks);
    let grob = coarse(calendar).into_iter();
    let grob = grob.map(|(page, dpi)| format!("{}: {dpi} dpi", calendar.page_name(page)));
    say_all(
        "Zu grob für einen guten Druck (unter 150 dpi):",
        &grob.collect::<Vec<_>>(),
    );
    let left_out = no_room(calendar).into_iter().map(|(sheet, entry, why)| {
        let why = match why {
            LeftOut::NoRoom => "kein Platz",
            LeftOut::NoLetters => "die Schrift hat diese Zeichen nicht",
        };
        let sheet = calendar.page_name(Page::Month(sheet));
        format!("{sheet}, {}.: {} ({why})", entry.day, entry.text)
    });
    say_all("Nicht in der Leiste:", &left_out.collect::<Vec<_>>());
}
