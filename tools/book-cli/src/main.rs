//! Makes a photo book as PDF from a folder or from tours in a copy of the data
//! folder of Base, a calendar from a folder, or the review of a year from such a copy.
//! Photos and tours are only read.

mod book;
mod calendar;
mod cli;
mod german;
mod live;
mod models;
mod progress;
mod review;
mod steps;
mod target;
mod tours;
mod work;
mod zone;

use std::io::Write;
use std::process::{Command as Program, ExitCode};

use core_book::from_folder;
use picture_tools::TOOLS;

use crate::book::{Place, make_book};
use crate::cli::Command;
use crate::models::Models;
use crate::zone::Zone;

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

/// Lines below a head, if there are any.
fn say_all(head: &str, lines: &[String]) {
    if !lines.is_empty() {
        say(head);
        for line in lines {
            say(&format!("  {line}"));
        }
    }
}

fn complain(why: &str) {
    let _ = writeln!(std::io::stderr(), "Fehler: {why}");
}

fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Folder { folder, book } => {
            live::check_outside(&folder)?;
            let place = Place::check(&book)?;
            check_tools()?;
            let models = Models::check(&book.models)?;
            let zone = zone();
            let source = from_folder(&folder, &|ms| zone.offset_min(ms)).map_err(german::error)?;
            make_book(&source, &book, &models, place)
        }
        Command::Calendar(args) => calendar::make(&args),
        Command::Review(args) => review::make(&args),
        Command::ReviewText(args) => review::rewrite(&args),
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
            live::check_data(&data, "Fotobuch")?;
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
            let place = Place::check(&book)?;
            check_tools()?;
            let models = Models::check(&book.models)?;
            let app = tours::open(&data, login.as_deref())?;
            let source = tours::read(&app, &wanted, other_days, &zone())?;
            drop(app);
            make_book(&source, &book, &models, place)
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
