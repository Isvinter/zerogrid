//! Makes a photo book as PDF from a folder or from tours in a copy of the data
//! folder of Base. Photos and tours are only read.

mod cli;
mod german;
mod live;
mod models;
mod progress;
mod tours;
mod zone;

use std::collections::HashSet;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command as Program, ExitCode};

use core_book::{
    Book, Kind, Measured, Photo, Picked, Purpose, Source, Step, copy_all, days, from_folder,
    judge_all, make, notes_left_out, pick, ranks, too_coarse, typeset, write,
};
use picture_tools::TOOLS;
use serde::Serialize;
use uuid::Uuid;

use crate::cli::{BookArgs, Command};
use crate::german::count;
use crate::models::Models;
use crate::progress::Progress;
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
            let models = Models::check(&book.models)?;
            let zone = zone();
            let source = from_folder(&folder, &|ms| zone.offset_min(ms)).map_err(german::error)?;
            make_book(&source, &book, &models, &target)
        }
        Command::Models { ollama } => {
            for line in models::list(ollama.as_deref())? {
                say(&line);
            }
            Ok(())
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
            let models = Models::check(&book.models)?;
            let app = tours::open(&data, login.as_deref())?;
            let source = tours::read(&app, &wanted, other_days, &zone())?;
            drop(app);
            make_book(&source, &book, &models, &target)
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

fn make_book(
    source: &Source,
    args: &BookArgs,
    models: &Models,
    target: &Target,
) -> Result<(), String> {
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
    let Arranged {
        book,
        unreadable,
        plain,
        quotes_written,
    } = arrange(source, args, models, copies)?;
    let mut problems: Vec<String> = source.problems.iter().map(german::problem).collect();
    problems.extend(unreadable.iter().map(|photo| german::unreadable(photo)));
    problems.extend(german::notes_left_out(
        notes_left_out(source, &book),
        quotes_written,
    ));
    if book.spreads.is_empty() {
        return Err(german::nothing(&problems));
    }
    // Before anything else can fail: the models took long.
    if let Some(dir) = &args.keep {
        keep_json(&dir.join("book.json"), &book)?;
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
    target.write(&pdf)?;

    let size = format!("{:.1} MB", pdf.len() as f64 / 1e6).replace('.', ",");
    say(&format!(
        "Fertig: {} ({}, {size})",
        target.pdf.display(),
        count(pages.pages(), "Seite", "Seiten"),
    ));
    if !plain.is_empty() {
        say("Nicht alles kam vom Modell, der Rest ist schlicht:");
        for one in &plain {
            say(&format!("  {one}"));
        }
    }
    if !problems.is_empty() {
        say("Nicht alles ist im Buch:");
        for problem in &problems {
            say(&format!("  {problem}"));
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

fn keep_json(file: &Path, content: &impl Serialize) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(content)
        .map_err(|e| format!("„{}“ lässt sich nicht schreiben: {e}", file.display()))?;
    std::fs::write(file, json).map_err(|e| not_written(file, &e))
}

fn not_written(path: &Path, error: &std::io::Error) -> String {
    format!("„{}“ lässt sich nicht schreiben: {error}", path.display())
}

/// A book and what is to be told about it.
struct Arranged {
    book: Book,
    /// The photos that could not be read.
    unreadable: Vec<String>,
    /// What a model should have done but did not.
    plain: Vec<String>,
    /// Whether a model wrote any quote.
    quotes_written: bool,
}

/// What `judgements.json` says of a photo, to compare models by it.
#[derive(Serialize)]
struct Judged {
    id: Uuid,
    /// Only the name: where the photos are is nobody's business.
    file: String,
    mark: Option<f32>,
    kind: Option<Kind>,
    /// The place of the mark among all of the book, from 0 to 1.
    rank: Option<f32>,
    chosen: bool,
}

/// Copies the photos into `copies`, chooses among them, has the texts written
/// and lays out the book. What a model judged is kept before the writing starts.
fn arrange(
    source: &Source,
    args: &BookArgs,
    models: &Models,
    copies: &Path,
) -> Result<Arranged, String> {
    let progress = Progress::of_this_terminal();
    let (measured, unreadable) = copy_all(&source.photos, copies, &|done, all| {
        progress.show("Sehe die Fotos an", done, all);
    });
    let days: Vec<Vec<(Photo, Measured)>> = days(source)
        .into_iter()
        .map(|day| {
            let photos = day.photos.into_iter();
            photos
                .filter_map(|photo| {
                    let found = *measured.get(&photo.id)?;
                    Some((photo, found))
                })
                .collect()
        })
        .collect();

    if models.any() {
        say("Ollama muss das Modell vielleicht erst laden, dann dauert der Anfang etwas.");
    }
    let mut plain = Vec::new();
    let marks = models.judge.as_ref().map(|judge| {
        let (marks, problems) = judge_all(judge.as_ref(), &days, copies, &|done, all| {
            progress.show("Bewerte die Fotos", done, all);
        });
        progress.end();
        plain.extend(problems);
        marks
    });
    let ranks = marks.as_ref().map(ranks).unwrap_or_default();
    let mark = |id: &Uuid| marks.as_ref()?.get(id);
    let amount = args.amount.into();
    let picked: Vec<Picked> = days
        .iter()
        .map(|day| {
            let photos = day.iter().map(|(photo, measured)| {
                let ranked = mark(&photo.id).zip(ranks.get(&photo.id));
                let ranked = ranked.map(|(judgement, rank)| (judgement.kind, *rank));
                (photo.clone(), *measured, ranked)
            });
            pick(photos.collect(), amount)
        })
        .collect();
    if let Some(dir) = args.keep.as_ref().filter(|_| marks.is_some()) {
        let chosen: HashSet<Uuid> = picked
            .iter()
            .flat_map(|day| &day.chosen)
            .map(|rated| rated.photo.id)
            .collect();
        let judged = |(photo, _): &(Photo, Measured)| Judged {
            id: photo.id,
            file: photo
                .file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            mark: mark(&photo.id).map(|judgement| judgement.mark),
            kind: mark(&photo.id).map(|judgement| judgement.kind),
            rank: ranks.get(&photo.id).copied(),
            chosen: chosen.contains(&photo.id),
        };
        let judgements: Vec<Judged> = days.iter().flatten().map(judged).collect();
        keep_json(&dir.join("judgements.json"), &judgements)?;
    }

    let title = args.title.as_deref().map(str::trim);
    let title = title.filter(|title| !title.is_empty()).map(str::to_owned);
    // Then no model writes one for nothing.
    let titled = title.clone().map(|title| Source {
        title: Some(title),
        ..source.clone()
    });
    let (texts, problems) = write(
        titled.as_ref().unwrap_or(source),
        &picked,
        copies,
        &models.writers(),
        &|step, done, all| {
            let step = match step {
                Step::Captions => "Schreibe Unterschriften",
                Step::Texts => "Schreibe Texte",
            };
            progress.show(step, done, all);
        },
    );
    progress.end();
    plain.extend(problems);
    let quotes_written = texts.days.iter().any(|day| day.quote.is_some());
    let mut book = make(source, &picked, amount, &texts);
    book.title.edited = title;
    Ok(Arranged {
        book,
        unreadable,
        plain,
        quotes_written,
    })
}
