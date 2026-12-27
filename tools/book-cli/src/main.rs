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
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once, OnceLock, PoisonError};

use core_book::{
    Amount, Done, Halt, Helpers, Kind, OnGone, PHOTOS, Produced, Purpose, Run, Source, Stage, days,
    from_folder, notes_left_out, picked, produce, ranks, too_coarse, typeset, words,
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
    // The folder of the book; gone at the end, unless it is to be kept.
    let temporary;
    let folder = match &args.keep {
        Some(dir) => dir.as_path(),
        None => {
            temporary = tempfile::tempdir()
                .map_err(|e| format!("Ein Ordner für die Kopien lässt sich nicht anlegen: {e}"))?;
            temporary.path()
        }
    };
    let copies = folder.join(PHOTOS);
    std::fs::create_dir_all(&copies).map_err(|e| not_written(&copies, &e))?;
    let Produced {
        book,
        unreadable,
        plain,
        quotes_written,
    } = arrange(source, args, models, &copies)?;
    let mut problems: Vec<String> = source.problems.iter().map(german::problem).collect();
    problems.extend(unreadable.iter().map(|photo| words::unreadable(photo)));
    problems.extend(words::notes_missing(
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
    let pages = typeset(&book, folder, purpose).map_err(german::error)?;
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

/// Makes the book with its photos in `copies`. What a model judged is kept
/// before the writing starts.
fn arrange(
    source: &Source,
    args: &BookArgs,
    models: &Models,
    copies: &Path,
) -> Result<Produced, String> {
    let progress = Progress::of_this_terminal();
    let (judges, any) = (models.judge.is_some(), models.any());
    let keep_judged = |done: &Done| match &args.keep {
        Some(dir) if judges => {
            let judged = judged(source, args.amount.into(), done);
            keep_json(&dir.join("judgements.json"), &judged)
        }
        _ => Ok(()),
    };
    let loading = Once::new();
    let tell_loading = || {
        loading.call_once(|| {
            if any {
                say("Ollama muss das Modell vielleicht erst laden, dann dauert der Anfang etwas.");
            }
        });
    };
    let so_far = Mutex::new(Done::default());
    let lock = || so_far.lock().unwrap_or_else(PoisonError::into_inner);
    let (stop, not_kept) = (AtomicBool::new(false), OnceLock::new());
    let mut done = Done::default();
    let made = produce(
        source,
        args.amount.into(),
        args.title.clone(),
        copies,
        &Helpers {
            judge: models.judge.as_deref(),
            writers: models.writers(),
        },
        &mut done,
        &Run {
            progress: &|stage, n, all| {
                if stage != Stage::Photos {
                    tell_loading();
                }
                if n == 0 && matches!(stage, Stage::Captions | Stage::Texts) {
                    // Writing takes long and would be lost if the end could not be kept either.
                    if let Err(why) = keep_judged(&lock()) {
                        let _ = not_kept.set(why);
                        stop.store(true, Ordering::Relaxed);
                    }
                }
                let step = match stage {
                    Stage::Photos => "Sehe die Fotos an",
                    Stage::Judge => "Bewerte die Fotos",
                    Stage::Captions => "Schreibe Unterschriften",
                    Stage::Texts => "Schreibe Texte",
                };
                progress.show(step, n, all);
            },
            keep: &|done| {
                *lock() = done.clone();
                Ok(())
            },
            stop: &stop,
            on_gone: OnGone::Plain,
        },
    );
    progress.end();
    if let Some(why) = not_kept.into_inner() {
        return Err(why);
    }
    let produced = made.map_err(|halt| match halt {
        Halt::Failed(error) => german::error(error),
        Halt::Stopped | Halt::Gone => "Das Buch ist nicht fertig geworden.".to_owned(),
    })?;
    tell_loading();
    keep_judged(&done)?;
    Ok(produced)
}

/// Every photo that has a copy, with what the judge said of it.
fn judged(source: &Source, amount: Amount, done: &Done) -> Vec<Judged> {
    let marks = done.judgements();
    let ranks = ranks(&marks);
    let picked = picked(source, amount, done);
    let chosen = picked.iter().flat_map(|day| &day.chosen);
    let chosen: HashSet<Uuid> = chosen.map(|rated| rated.photo.id).collect();
    let photos = days(source).into_iter().flat_map(|day| day.photos);
    photos
        .filter(|photo| done.measured.contains_key(&photo.id))
        .map(|photo| Judged {
            id: photo.id,
            file: photo
                .file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            mark: marks.get(&photo.id).map(|judgement| judgement.mark),
            kind: marks.get(&photo.id).map(|judgement| judgement.kind),
            rank: ranks.get(&photo.id).copied(),
            chosen: chosen.contains(&photo.id),
        })
        .collect()
}
