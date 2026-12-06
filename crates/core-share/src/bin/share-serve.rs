//! Serves a data directory like the desktop share does, for tests of the
//! mobile apps against a real server.
//!
//! `share-serve --data <dir> [--port 8765] [--seed-region <package>]
//! [--seed-route <name>=<lat>,<lon>;<lat>,<lon>[;…]] [--throttle <KiB/s>]
//! [--pair]`
//!
//! It also takes tours from paired devices. `--pair` shows a code to pair one.
//! The code contains the key of the device.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use core_app::{App, AppListener, LegSpec, PlanRequest, ReceiverOptions, RecordingStatus};
use core_routing::{LatLon, Profile, RouteOptions};
use core_share::{ShareOptions, ShareServer, free_space, share_url};

const USAGE: &str = "usage: share-serve --data <dir> [--port 8765] [--seed-region <package>] \
                     [--seed-route <name>=<lat>,<lon>;<lat>,<lon>[;...]] [--throttle <KiB/s>] \
                     [--pair]";

#[derive(Default)]
struct Args {
    data: Option<PathBuf>,
    port: Option<u16>,
    regions: Vec<PathBuf>,
    routes: Vec<(String, Vec<LatLon>)>,
    throttle_kib_s: Option<u64>,
    pair: bool,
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
            "--port" => {
                parsed.port = Some(value()?.parse().map_err(|e| format!("--port: {e}"))?);
            }
            "--seed-region" => parsed.regions.push(PathBuf::from(value()?)),
            "--seed-route" => parsed.routes.push(parse_route(&value()?)?),
            "--throttle" => {
                parsed.throttle_kib_s =
                    Some(value()?.parse().map_err(|e| format!("--throttle: {e}"))?);
            }
            "--pair" => parsed.pair = true,
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(parsed)
}

/// `<name>=<lat>,<lon>;<lat>,<lon>[;…]`
fn parse_route(spec: &str) -> Result<(String, Vec<LatLon>), String> {
    let fail = || format!("--seed-route {spec:?}: expected <name>=<lat>,<lon>;<lat>,<lon>");
    let (name, points) = spec.split_once('=').ok_or_else(fail)?;
    let points = points
        .split(';')
        .map(|point| {
            let (lat, lon) = point.split_once(',').ok_or_else(fail)?;
            Ok(LatLon {
                lat: lat.trim().parse().map_err(|_| fail())?,
                lon: lon.trim().parse().map_err(|_| fail())?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    if name.is_empty() || points.len() < 2 {
        return Err(fail());
    }
    Ok((name.to_string(), points))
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

/// Copies a region package, so that installing it (which moves the files)
/// leaves the original in place.
fn copy_package(from: &Path, to: &Path) -> std::io::Result<()> {
    let _ = std::fs::remove_dir_all(to);
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            std::fs::copy(entry.path(), to.join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn run(args: Args) -> Result<(), String> {
    let data = args.data.ok_or_else(|| USAGE.to_string())?;
    std::fs::create_dir_all(&data).map_err(|e| format!("{}: {e}", data.display()))?;
    let app = App::open(&data.join("outdoor.sqlite"), Arc::new(Listener))
        .map_err(|e| format!("opening the app: {e}"))?;

    for package in &args.regions {
        let copy = data.join("seed-package");
        copy_package(package, &copy).map_err(|e| format!("{}: {e}", package.display()))?;
        let region = app
            .install_local_region(&copy)
            .map_err(|e| format!("installing {}: {e}", package.display()))?;
        let _ = std::fs::remove_dir_all(&copy);
        println!("region {}", region.manifest.id);
    }

    for (name, waypoints) in args.routes {
        app.start_new_route();
        let legs = waypoints
            .windows(2)
            .map(|_| LegSpec {
                profile: Profile::Manual,
                options: RouteOptions::default(),
            })
            .collect();
        let request = PlanRequest {
            waypoints,
            legs,
            stage_ends: Vec::new(),
        };
        app.plan_route(&request)
            .map_err(|e| format!("planning {name}: {e}"))?;
        let saved = app
            .save_planned_route(&name, &request)
            .map_err(|e| format!("saving {name}: {e}"))?;
        println!("route {} {name}", saved.id);
    }

    let port = args.port.unwrap_or(8765);
    let options = ShareOptions {
        throttle_bytes_per_s: args.throttle_kib_s.map(|kib| kib * 1024),
    };
    let receiver = app
        .receiver(ReceiverOptions {
            free_space: Arc::new(free_space),
        })
        .map_err(|e| format!("preparing to receive tours: {e}"))?;
    let server = ShareServer::start_with_transfer(
        SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)),
        Arc::new(app),
        Arc::clone(&receiver),
        options,
    )
    .map_err(|e| format!("listening on port {port}: {e}"))?;
    let url = share_url(Ipv4Addr::LOCALHOST, server.local_addr().port());
    println!("serving {url}");
    if args.pair {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|e| format!("reading the clock: {e}"))?;
        let now_ms = i64::try_from(now.as_millis()).map_err(|e| e.to_string())?;
        let pairing = receiver
            .start_pairing(&url, now_ms)
            .map_err(|e| format!("pairing: {e}"))?;
        println!("pair {}", pairing.code.to_url());
    }
    // Runs until the process is ended (Ctrl-C).
    loop {
        std::thread::park();
    }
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
