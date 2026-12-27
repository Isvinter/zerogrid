//! Makes a photo book as PDF from a folder or from tours in a copy of the data
//! folder of Base. Photos and tours are only read.

mod cli;
mod german;
mod live;
mod tours;
mod zone;

use std::io::{IsTerminal, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command as Program, ExitCode};

use core_book::{
    Book, Picked, Purpose, Source, Texts, copy_all, days, from_folder, make, notes_left_out, pick,
    too_coarse, typeset,
};
use picture_tools::TOOLS;

use crate::cli::{BookArgs, Command};
use crate::german::count;
use crate::zone::Zone;

const PNG_DPI: f32 = 100.0;

fn main() -> ExitCode {
    let command = match cli::parse() {
        Ok(cli) => cli.command,
        Err(wrong) => {
            complain(&wrong);
            return ExitCode::from(2);
        }
    };
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            complain(&why);
            ExitCode::FAILURE
        }
    }
}

/// Unlike `println!` this does not panic when nobody reads any more.
fn say(line: &str) {
    let _ = writeln!(std::io::stdout(), "{line}");
}

fn complain(why: &str) {
    let _ = writeln!(std::io::stderr(), "Fehler: {why}");
}

fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Folder { folder, book } => {
            live::check_outside(&folder)?;
            let target = Target::check(&book)?;
            check_tools()?;
            let zone = zone();
            let source = from_folder(&folder, &|ms| zone.offset_min(ms)).map_err(german::error)?;
            make_book(&source, &book, &target)
        }
        Command::Tours {
            data,
            tours: wanted,
            login,
            other_days,
            list,
            book,
        } => {
            live::check_data(&data)?;
            tours::check(&data)?;
            if list {
                let app = tours::open(&data, login.as_deref())?;
                for line in tours::list(&app, &zone())? {
                    say(&line);
                }
                return Ok(());
            }
            if wanted.is_empty() {
                return Err("Es fehlt --tour <id oder name>. Alle Touren zeigt --list.".to_owned());
            }
            let target = Target::check(&book)?;
            check_tools()?;
            let app = tours::open(&data, login.as_deref())?;
            let source = tours::read(&app, &wanted, other_days, &zone())?;
            drop(app);
            make_book(&source, &book, &target)
        }
    }
}

fn zone() -> Zone {
    let (zone, found) = Zone::of_this_computer();
    if !found {
        say("Die Zeitzone dieses Rechners ist nicht zu finden. Gerechnet wird mit UTC.");
    }
    zone
}

fn check_tools() -> Result<(), String> {
    let runs = |tool: &str| {
        let mut version = Program::new(tool);
        picture_tools::run(version.arg("-version"), TOOLS.limit).is_ok()
    };
    match [TOOLS.ffmpeg, TOOLS.ffprobe].into_iter().all(runs) {
        true => Ok(()),
        false => Err(
            "Die Programme ffmpeg und ffprobe fehlen. Unter Ubuntu installiert sie: \
             sudo apt install ffmpeg"
                .to_owned(),
        ),
    }
}

/// Where the book goes, checked before any work is done.
struct Target {
    pdf: PathBuf,
    folder: PathBuf,
    force: bool,
}

impl Target {
    fn check(book: &BookArgs) -> Result<Target, String> {
        let pdf = book
            .output
            .clone()
            .ok_or("Es fehlt, wie das PDF heißen soll: -o <buch.pdf>")?;
        // So that no photo is ever replaced.
        let is_pdf = pdf
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if !is_pdf {
            return Err(format!(
                "„{}“ muss auf .pdf enden, zum Beispiel buch.pdf.",
                pdf.display()
            ));
        }
        let folder = match pdf.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_owned(),
            _ => PathBuf::from("."),
        };
        if !folder.is_dir() {
            return Err(format!("Den Ordner „{}“ gibt es nicht.", folder.display()));
        }
        live::check_outside(&folder)?;
        if pdf.is_dir() {
            return Err(format!("„{}“ ist ein Ordner.", pdf.display()));
        }
        if !book.force && pdf.symlink_metadata().is_ok() {
            return Err(there_already(&pdf));
        }
        for dir in [&book.keep, &book.png].into_iter().flatten() {
            live::check_outside(dir)?;
            let empty = match dir.read_dir() {
                Ok(mut entries) => entries.next().is_none(),
                Err(_) => dir.symlink_metadata().is_err(),
            };
            if !empty {
                return Err(format!(
                    "„{}“ muss ein neuer oder leerer Ordner sein.",
                    dir.display()
                ));
            }
        }
        Ok(Target {
            pdf,
            folder,
            force: book.force,
        })
    }

    /// Writes the PDF whole or not at all.
    fn write(&self, pdf: &[u8]) -> Result<(), String> {
        let failed =
            |e: std::io::Error| format!("„{}“ lässt sich nicht schreiben: {e}", self.pdf.display());
        let mut file = tempfile::Builder::new()
            .prefix(".buch-")
            // As for any new file: the umask takes away what it does not allow.
            .permissions(std::fs::Permissions::from_mode(0o666))
            .tempfile_in(&self.folder)
            .map_err(failed)?;
        file.write_all(pdf).map_err(failed)?;
        file.as_file().sync_all().map_err(failed)?;
        let written = match self.force {
            true => file.persist(&self.pdf),
            false => file.persist_noclobber(&self.pdf),
        };
        written.map(drop).map_err(|e| match e.error.kind() {
            std::io::ErrorKind::AlreadyExists => there_already(&self.pdf),
            _ => failed(e.error),
        })
    }
}

fn there_already(pdf: &Path) -> String {
    format!(
        "„{}“ gibt es schon. Mit --force wird es ersetzt.",
        pdf.display()
    )
}

fn make_book(source: &Source, args: &BookArgs, target: &Target) -> Result<(), String> {
    say(&format!(
        "Gefunden: {}, {}, {}",
        count(source.tours.len(), "Tour", "Touren"),
        count(source.photos.len(), "Foto", "Fotos"),
        count(source.notes.len(), "Notiz", "Notizen"),
    ));
    // Gone at the end, unless the copies are to be kept.
    let temporary;
    let copies = match &args.keep {
        Some(dir) => {
            std::fs::create_dir_all(dir).map_err(|e| not_written(dir, &e))?;
            dir.as_path()
        }
        None => {
            temporary = tempfile::tempdir()
                .map_err(|e| format!("Ein Ordner für die Kopien lässt sich nicht anlegen: {e}"))?;
            temporary.path()
        }
    };
    let (book, unreadable) = arrange(source, args, copies);
    let mut problems = source.problems.clone();
    problems.extend(unreadable);
    problems.extend(german::notes_left_out(notes_left_out(source, &book)));
    if book.spreads.is_empty() {
        return Err(german::nothing(&problems));
    }

    say("Setze die Seiten …");
    let purpose = match args.print {
        true => Purpose::Print,
        false => Purpose::Screen,
    };
    let pages = typeset(&book, copies, purpose).map_err(german::error)?;
    let pdf = pages.pdf().map_err(german::error)?;
    if let Some(dir) = &args.png {
        std::fs::create_dir_all(dir).map_err(|e| not_written(dir, &e))?;
        let digits = pages.pages().to_string().len().max(2);
        for page in 0..pages.pages() {
            let png = pages.png(page, PNG_DPI).map_err(german::error)?;
            let file = dir.join(format!("seite-{:0digits$}.png", page + 1));
            std::fs::write(&file, png).map_err(|e| not_written(&file, &e))?;
        }
    }
    if let Some(dir) = &args.keep {
        let file = dir.join("book.json");
        let json = serde_json::to_vec_pretty(&book)
            .map_err(|e| format!("Das Buch lässt sich nicht speichern: {e}"))?;
        std::fs::write(&file, json).map_err(|e| not_written(&file, &e))?;
    }
    target.write(&pdf)?;

    let size = format!("{:.1} MB", pdf.len() as f64 / 1e6).replace('.', ",");
    say(&format!(
        "Fertig: {} ({}, {size})",
        target.pdf.display(),
        count(pages.pages(), "Seite", "Seiten"),
    ));
    if !problems.is_empty() {
        say("Nicht alles ist im Buch:");
        for problem in &problems {
            say(&format!("  {}", german::problem(problem)));
        }
    }
    let coarse = too_coarse(&book);
    if !coarse.is_empty() {
        say("Zu grob für einen guten Druck (unter 150 dpi):");
        for (day, dpi) in coarse {
            say(&format!("  {day}: {dpi} dpi"));
        }
    }
    for warning in pages.warnings() {
        say(&format!("Hinweis vom Satz: {warning}"));
    }
    Ok(())
}

fn not_written(path: &Path, error: &std::io::Error) -> String {
    format!("„{}“ lässt sich nicht schreiben: {error}", path.display())
}

/// Copies the photos into `copies`, chooses among them and lays out the book.
/// The second part names the photos that could not be read.
fn arrange(source: &Source, args: &BookArgs, copies: &Path) -> (Book, Vec<String>) {
    let terminal = std::io::stdout().is_terminal();
    let progress = |done: usize, all: usize| {
        if terminal {
            let end = if done == all { "\n" } else { "" };
            let mut out = std::io::stdout();
            let _ = write!(out, "\rSehe die Fotos an: {done} von {all}{end}");
            let _ = out.flush();
        }
    };
    let (measured, unreadable) = copy_all(&source.photos, copies, &progress);
    let amount = args.amount.into();
    let picked: Vec<Picked> = days(source)
        .into_iter()
        .map(|day| {
            let photos = day.photos.into_iter().filter_map(|photo| {
                let found = *measured.get(&photo.id)?;
                Some((photo, found, None))
            });
            pick(photos.collect(), amount)
        })
        .collect();
    let mut book = make(source, &picked, amount, &Texts::default());
    let title = args.title.as_deref().map(str::trim);
    if let Some(title) = title.filter(|title| !title.is_empty()) {
        book.title.edited = Some(title.to_owned());
    }
    (book, unreadable)
}
