//! Changes one activity into another in all tours of an account, once:
//! `cargo run -p core-app --example retag_activity -- <database file> <from> <to> [--login <name>] [--apply]`,
//! for example `… ~/.local/share/de.zeibig.zerogrid.base/outdoor.sqlite bike longboard --login alex`.
//!
//! Without `--apply` it only lists what it would change. Sections of another
//! activity, rests and flights stay as they are. A tour named after the old
//! activity ("2026-12-09 13:24 Rad") is named after the new one; the change travels to the
//! other devices with the next synchronisation of Base.
//!
//! Before running it: synchronise every device (a tour Base does not have
//! yet is not changed, and the change counts as the latest edit of a tour),
//! close Base (both would write the same database), and back up its data
//! directory. Every device must have a version that knows
//! the new activity before Base synchronises again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::print_stdout)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use core_app::{App, AppKind, AppListener, RecordingStatus};
use core_location::{Fix, SourceStatus};
use core_track::Activity;

struct Quiet;
impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

const USAGE: &str = "retag_activity <database file> <from> <to> [--login <name>] [--apply]";

fn main() -> ExitCode {
    let mut plain = Vec::new();
    let (mut login, mut apply) = (None, false);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--apply" => apply = true,
            "--login" => login = args.next(),
            _ => plain.push(arg),
        }
    }
    let [db, from, to] = &plain[..] else {
        println!("{USAGE}");
        return ExitCode::FAILURE;
    };
    let (Ok(from), Ok(to)) = (from.parse::<Activity>(), to.parse::<Activity>()) else {
        let names: Vec<&str> = Activity::TOURS.iter().map(|a| a.as_str()).collect();
        println!("Unbekannte Sportart. Bekannt: {}", names.join(", "));
        return ExitCode::FAILURE;
    };
    let db = PathBuf::from(db);
    if !db.is_file() {
        println!("Keine Datenbank: {}", db.display());
        return ExitCode::FAILURE;
    }

    let app = App::open(&db, Arc::new(Quiet)).expect("open the database");
    // No round from here: the tool only changes what is stored.
    core_app::testing::set_sync_manual(&app, true);
    app.set_app_kind(AppKind::Base);
    let overview = app.accounts().expect("accounts");
    if !overview.accounts.is_empty() {
        let logins: Vec<&str> = overview.accounts.iter().map(|a| a.login.as_str()).collect();
        let Some(account) = overview
            .accounts
            .iter()
            .find(|a| Some(&a.login) == login.as_ref())
        else {
            println!("Konto wählen mit --login <name>: {}", logins.join(", "));
            return ExitCode::FAILURE;
        };
        core_app::testing::open_account(&app, account.user_id).expect("open the account");
        println!("Konto: {} ({})", account.login, account.display);
    } else {
        println!("Kein Konto auf diesem Gerät: alle Touren.");
    }

    let done = match app.retag_activity(from, to, apply) {
        Ok(done) => done,
        Err(error) => {
            println!("Fehler: {error}");
            return ExitCode::FAILURE;
        }
    };
    for tour in &done {
        println!(
            "  {:40} {} Abschnitt(e){}{}",
            if tour.name.is_empty() {
                "(ohne Namen)"
            } else {
                &tour.name
            },
            tour.sections,
            if tour.track { ", Tour" } else { "" },
            tour.new_name
                .as_ref()
                .map(|new| format!(", heißt dann „{new}“"))
                .unwrap_or_default()
        );
    }
    println!(
        "{} Tour(en): {} → {}",
        done.len(),
        from.as_str(),
        to.as_str()
    );
    if apply {
        println!("Geändert.");
    } else {
        println!("Probelauf – nichts geändert. Mit --apply ausführen.");
    }
    ExitCode::SUCCESS
}
