//! Sends tours like Trail does, with a data directory of its own as the
//! "phone", for tests of Base without one.
//!
//! `tour-send --data <dir> [--pair <code>] [--import <tour.zip>] [--send-all]
//! [--stop-after <bytes>]`
//!
//! The code can also be in `ZEROGRID_PAIR_CODE`, so that the key in it does
//! not show up in the list of processes. `--stop-after` pauses as soon as Base
//! confirmed that many bytes.

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use core_app::{
    App, AppListener, ImportMode, RecordingStatus, SendControl, SendPhase, SendStatus, TourImport,
    TourToSend,
};

const USAGE: &str = "usage: tour-send --data <dir> [--pair <code>] [--import <tour.zip>] \
                     [--send-all] [--stop-after <bytes>]";
const CODE_VARIABLE: &str = "ZEROGRID_PAIR_CODE";

#[derive(Default)]
struct Args {
    data: Option<PathBuf>,
    code: Option<String>,
    import: Option<PathBuf>,
    send_all: bool,
    stop_after: Option<u64>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut parsed = Args::default();
    while let Some(flag) = args.next() {
        let mut value = || args.next().ok_or(format!("{flag} needs a value"));
        match flag.as_str() {
            "--data" => {
                let dir = value()?;
                // An empty path would put the database in the current folder.
                if dir.trim().is_empty() {
                    return Err("--data needs a folder name".to_string());
                }
                parsed.data = Some(PathBuf::from(dir));
            }
            "--pair" => parsed.code = Some(value()?),
            "--import" => parsed.import = Some(PathBuf::from(value()?)),
            "--send-all" => parsed.send_all = true,
            "--stop-after" => {
                parsed.stop_after =
                    Some(value()?.parse().map_err(|e| format!("--stop-after: {e}"))?);
            }
            // Not the argument itself: it may be a code without its flag.
            _ => return Err(USAGE.to_string()),
        }
    }
    Ok(parsed)
}

struct Listener;

impl AppListener for Listener {
    fn on_position(&self, _: &core_location::Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &core_location::SourceStatus) {}
    fn on_error(&self, message: &str) {
        eprintln!("error: {message}");
    }
}

fn status_name(status: SendStatus) -> &'static str {
    match status {
        SendStatus::NotSent => "not_sent",
        SendStatus::Sent => "sent",
        SendStatus::Incomplete => "incomplete",
        SendStatus::Updates => "updates",
        SendStatus::Waiting => "waiting",
        SendStatus::DeletedInBase => "deleted_in_base",
    }
}

fn run(args: Args) -> Result<(), String> {
    let data = args.data.ok_or_else(|| USAGE.to_string())?;
    std::fs::create_dir_all(&data).map_err(|e| format!("{}: {e}", data.display()))?;
    let app = App::open(&data.join("outdoor.sqlite"), Arc::new(Listener))
        .map_err(|e| format!("opening the app: {e}"))?;

    let code = args.code.or_else(|| std::env::var(CODE_VARIABLE).ok());
    if let Some(code) = code {
        let base = app
            .pair_with_base(&code, "tour-send")
            .map_err(|e| format!("pairing: {}", e.code()))?;
        println!("paired with {} at {}", base.base_id, base.address);
    }
    if let Some(zip) = args.import {
        let imported = app
            .import_tour(&zip, ImportMode::Default)
            .map_err(|e| format!("importing {}: {e}", zip.display()))?;
        match imported {
            TourImport::Imported { track, .. } => println!("imported {}", track.id),
            TourImport::Merged { track, .. } => println!("merged {}", track.id),
            TourImport::Deleted { track_id, .. } => println!("deleted before: {track_id}"),
        }
    }
    if args.send_all {
        send_all(&app, args.stop_after)?;
    }
    Ok(())
}

fn send_all(app: &App, stop_after: Option<u64>) -> Result<(), String> {
    let tours: Vec<TourToSend> = app
        .tour_transfers()
        .map_err(|e| format!("reading the tours: {e}"))?
        .into_iter()
        .filter(|tour| tour.in_batch)
        .map(|tour| TourToSend {
            track_id: tour.track_id,
            utc_offset_min: 0,
        })
        .collect();
    let control = SendControl::new();
    let summary = app
        .send_tours(&tours, true, &control, &mut |progress| {
            let reached = stop_after.is_some_and(|bytes| progress.done_bytes >= bytes);
            if progress.phase == SendPhase::Uploading && reached {
                control.pause();
            }
        })
        .map_err(|e| format!("sending: {}", e.code()))?;
    for tour in &summary.tours {
        let missing = match tour.missing {
            0 => String::new(),
            missing => format!(", {missing} missing"),
        };
        let error = tour.error.as_ref().map(|code| format!(", {code}"));
        println!(
            "{} {}{missing}{}",
            tour.track_id,
            status_name(tour.status),
            error.unwrap_or_default()
        );
    }
    if let Some(stopped) = summary.stopped {
        println!("{stopped}");
    }
    Ok(())
}

fn main() -> ExitCode {
    let result = parse_args(std::env::args().skip(1)).and_then(run);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse_args;

    fn parse(args: &[&str]) -> Result<super::Args, String> {
        parse_args(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn empty_or_blank_data_is_rejected() {
        for value in ["", " ", "\t\n "] {
            let error = parse(&["--data", value]).err().unwrap_or_default();
            assert!(error.contains("--data"), "{value:?} gave {error:?}");
        }
        let args = parse(&["--data", "some-dir"]).expect("a real folder is fine");
        assert_eq!(args.data.as_deref(), Some(std::path::Path::new("some-dir")));
    }
}
