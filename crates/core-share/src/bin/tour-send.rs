//! Sends tours like Trail does, with a data directory of its own as the
//! "phone", for tests of Base without one.
//!
//! `tour-send --data <dir> [--pair <code>] [--import <tour.zip>] [--send-all]
//! [--stop-after <bytes>]`
//!
//! With `--sky` it acts like Sky and sends IGC files instead, with `<dir>/sky`
//! as the folder of the outbox:
//! `tour-send --data <dir> --sky [--pair <code>] [--flight <file.igc>]...
//! [--send-all] [--stop-after <bytes>]`. `--flight` sends the files one by one,
//! with `--send-all` as one batch.
//!
//! The code can also be in `ZEROGRID_PAIR_CODE`, so that the key in it does
//! not show up in the list of processes. `--stop-after` pauses as soon as Base
//! confirmed that many bytes.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use core_app::{
    App, AppListener, ImportMode, RecordingStatus, SendControl, SendPhase, SendStatus, TourImport,
    TourToSend,
};
use core_transfer::client::SendControl as FlightControl;
use core_transfer::flight_out::{FlightFile, FlightOutbox, FlightPhase, FlightSendStatus};

const USAGE: &str = "usage: tour-send --data <dir> [--pair <code>] [--import <tour.zip>] \
                     [--send-all] [--stop-after <bytes>] \
                     | tour-send --data <dir> --sky [--pair <code>] [--flight <file.igc>]... \
                     [--send-all] [--stop-after <bytes>]";
const CODE_VARIABLE: &str = "ZEROGRID_PAIR_CODE";

#[derive(Default)]
struct Args {
    data: Option<PathBuf>,
    code: Option<String>,
    import: Option<PathBuf>,
    send_all: bool,
    stop_after: Option<u64>,
    sky: bool,
    flights: Vec<PathBuf>,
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
            "--sky" => parsed.sky = true,
            "--flight" => parsed.flights.push(PathBuf::from(value()?)),
            // Not the argument itself: it may be a code without its flag.
            _ => return Err(USAGE.to_string()),
        }
    }
    if parsed.sky && parsed.import.is_some() {
        return Err("--import cannot be used with --sky".to_string());
    }
    if !parsed.sky && !parsed.flights.is_empty() {
        return Err("--flight needs --sky".to_string());
    }
    if parsed.sky && parsed.send_all && parsed.flights.is_empty() {
        return Err("--send-all with --sky needs --flight".to_string());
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
    let data = args.data.clone().ok_or_else(|| USAGE.to_string())?;
    std::fs::create_dir_all(&data).map_err(|e| format!("{}: {e}", data.display()))?;
    if args.sky {
        return run_sky(&args, &data.join("sky"));
    }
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

/// Sends IGC files like Sky does. Base decides about takeoff itself, so every
/// file counts as one with a takeoff. A file that is missing or not a regular
/// file is reported as `not_sent (flight_file)` and not sent.
fn run_sky(args: &Args, dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let outbox = FlightOutbox::open(dir);
    let code = args
        .code
        .clone()
        .or_else(|| std::env::var(CODE_VARIABLE).ok());
    if let Some(code) = code {
        let base = outbox
            .pair(&code, "tour-send (Sky)", &FlightControl::new())
            .map_err(|e| format!("pairing: {}", e.code()))?;
        println!("paired with {} at {}", base.base_id, base.address);
    }
    // `send` skips a file it cannot read without a word in a batch, so those
    // are reported here and left out of the send.
    let (files, unreadable) = split_readable(&args.flights);
    for name in &unreadable {
        println!("{name}: not_sent (flight_file)");
    }
    if files.is_empty() {
        return Ok(());
    }
    // One call for a batch, else one call per file.
    let calls: Vec<&[FlightFile]> = if args.send_all {
        vec![&files[..]]
    } else {
        files.chunks(1).collect()
    };
    for call in calls {
        let control = FlightControl::new();
        let summary = outbox
            .send(call, args.send_all, None, &control, &mut |progress| {
                let reached = args
                    .stop_after
                    .is_some_and(|bytes| progress.done_bytes >= bytes);
                if progress.phase == FlightPhase::Uploading && reached {
                    control.pause();
                }
            })
            .map_err(|e| format!("sending: {}", e.code()))?;
        for flight in &summary.flights {
            let error = flight.error.as_ref().map(|code| format!(" ({code})"));
            println!(
                "{}: {}{}",
                flight.file_name,
                flight_status_name(flight.status),
                error.unwrap_or_default()
            );
        }
        if let Some(stopped) = summary.stopped {
            println!("{stopped}");
            // No more files after a stop or a failure.
            break;
        }
    }
    Ok(())
}

/// The files that can be opened as regular files, and the names of the others.
fn split_readable(paths: &[PathBuf]) -> (Vec<FlightFile>, Vec<String>) {
    let mut files = Vec::new();
    let mut unreadable = Vec::new();
    for path in paths {
        let readable = std::fs::File::open(path)
            .and_then(|file| file.metadata())
            .is_ok_and(|meta| meta.is_file());
        if readable {
            files.push(FlightFile {
                path: path.clone(),
                takeoff_detected: true,
                readable: true,
            });
        } else {
            let name = path.file_name().unwrap_or(path.as_os_str());
            unreadable.push(name.to_string_lossy().into_owned());
        }
    }
    (files, unreadable)
}

fn flight_status_name(status: FlightSendStatus) -> &'static str {
    match status {
        FlightSendStatus::NotSent => "not_sent",
        FlightSendStatus::Sent => "sent",
        FlightSendStatus::ConfirmInBase => "confirm_in_base",
        FlightSendStatus::DeletedInBase => "deleted_in_base",
    }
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

    #[test]
    fn sky_takes_several_flights() {
        let args = parse(&[
            "--data", "d", "--sky", "--flight", "a.igc", "--flight", "b.igc",
        ])
        .expect("two flights are fine");
        assert!(args.sky);
        assert_eq!(args.flights.len(), 2);
    }

    #[test]
    fn sky_does_not_import_tours() {
        let error = parse(&["--data", "d", "--sky", "--import", "x.zip"]).err();
        assert!(error.is_some_and(|e| e.contains("--sky")));
    }

    #[test]
    fn sky_send_all_needs_flights() {
        let error = parse(&["--data", "d", "--sky", "--send-all"]).err();
        assert!(error.is_some_and(|e| e.contains("--flight")));
    }

    #[test]
    fn missing_files_are_split_off() {
        let dir = std::env::temp_dir().join(format!("tour-send-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let good = dir.join("a.igc");
        std::fs::write(&good, "HFDTE021126\r\n").expect("write");
        let paths = [good.clone(), dir.join("missing.igc"), dir.clone()];
        let (files, unreadable) = super::split_readable(&paths);
        std::fs::remove_dir_all(&dir).expect("cleanup");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, good);
        assert_eq!(unreadable.len(), 2);
        assert_eq!(unreadable[0], "missing.igc");
    }

    #[test]
    fn flight_needs_sky() {
        let error = parse(&["--data", "d", "--flight", "a.igc"]).err();
        assert!(error.is_some_and(|e| e.contains("--sky")));
    }
}
