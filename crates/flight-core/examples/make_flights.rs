//! Writes the invented flights in `fixtures/flights/`. The output is always the same.
//!
//! ```text
//! cargo run -p flight-core --example make_flights
//! ```
//!
//! All flights are over the Atlantic near 45.5 N, 20 W; none is a real flight.

use std::path::Path;

use flight_core::igc::{FlightMeta, IgcFile, IgcFix, NO_TAKEOFF_MARK, Record};
use flight_core::time::{Date, TimeOfDay};

const START_LAT: f64 = 45.5;
const START_LON: f64 = -20.0;
const METRES_PER_DEGREE: f64 = 111_320.0;
const SPEED_MS: f64 = 9.0;

/// Where the pilot is `seconds` after the start: flying east, or standing still.
fn position(seconds: u32, flying_from: u32, flying_until: u32) -> (f64, f64) {
    let flown = seconds.clamp(flying_from, flying_until) - flying_from;
    let metres = f64::from(flown) * SPEED_MS;
    let lon = START_LON + metres / (METRES_PER_DEGREE * START_LAT.to_radians().cos());
    (START_LAT, lon)
}

fn fix(second_of_day: u32, position: (f64, f64), pressure: i32, gps: i32) -> Record {
    Record::Fix(IgcFix {
        time: TimeOfDay::from_seconds_since_midnight(second_of_day).unwrap(),
        latitude_deg: position.0,
        longitude_deg: position.1,
        fix_3d: true,
        pressure_altitude_m: pressure,
        gps_altitude_m: gps,
        extension: String::new(),
    })
}

fn other(line: &str) -> Record {
    Record::Other(line.to_owned())
}

/// GPS altitude of the gaggle flight `t` seconds after the start of the recording:
/// 107 s rest, 635 s flight (20 s climb to 1500 m, then sinking to 720 m), then rest.
fn gaggle_altitude(t: u32) -> i32 {
    const REST: u32 = 107;
    const CLIMB: u32 = 20;
    const FLIGHT: u32 = 635;
    let flown = t.saturating_sub(REST).min(FLIGHT);
    let altitude = if flown <= CLIMB {
        1480.0 + f64::from(flown)
    } else {
        let sink = f64::from(flown - CLIMB) / f64::from(FLIGHT - CLIMB);
        1500.0 - 780.0 * sink
    };
    altitude.round() as i32
}

/// The gaggle flight: the first `to` seconds of the recording, starting at
/// `start_second_of_day`. Pressure altitude is GPS plus `pressure_offset`, or 0 without.
fn gaggle_records(
    header: Vec<Record>,
    start_second_of_day: u32,
    to: u32,
    pressure_offset: Option<i32>,
) -> IgcFile {
    let mut records = header;
    for t in 0..=to {
        let gps = gaggle_altitude(t);
        let pressure = pressure_offset.map_or(0, |offset| gps + offset);
        records.push(fix(
            start_second_of_day + t,
            position(t, 107, 107 + 635),
            pressure,
            gps,
        ));
    }
    IgcFile { records }
}

fn header(date: &str, pilot: Option<&str>, glider: Option<&str>, device: &str) -> Vec<Record> {
    let mut lines = vec![other("AXXXFIX"), other(&format!("HFDTEDATE:{date},01"))];
    if let Some(pilot) = pilot {
        lines.push(other(&format!("HFPLTPILOTINCHARGE:{pilot}")));
    }
    if let Some(glider) = glider {
        lines.push(other(&format!("HFGTYGLIDERTYPE:{glider}")));
    }
    lines.push(other("HFDTMGPSDATUM:WGS84"));
    lines.push(other(&format!("HFFTYFRTYPE:{device}")));
    lines
}

fn sky_flight() -> IgcFile {
    let date = Date::new(2026, 11, 14).unwrap();
    let mut file = IgcFile::with_header(date, &FlightMeta::default());
    for t in 0..=600u32 {
        let altitude = 1200 - t.min(588) as i32;
        file.records.push(fix(
            15 * 3600 + t,
            position(t, 0, 588),
            altitude - 76,
            altitude,
        ));
    }
    file
}

fn sky_without_takeoff() -> IgcFile {
    let date = Date::new(2026, 11, 14).unwrap();
    let mut file = IgcFile::with_header(date, &FlightMeta::default());
    file.records.push(other(NO_TAKEOFF_MARK));
    for t in 0..=300u32 {
        file.records
            .push(fix(17 * 3600 + t, (START_LAT, START_LON), 524, 600));
    }
    file
}

/// `gaggle` with the B records at these places cut short.
fn damaged(gaggle: &IgcFile) -> String {
    let text = gaggle
        .to_string()
        .replace("HFDTEDATE:141126", "HFDTEDATE:151126");
    let mut fix_index = 0;
    let mut out = String::new();
    for line in text.split_inclusive("\r\n") {
        if line.starts_with('B') {
            fix_index += 1;
            if [100, 300, 500].contains(&fix_index) {
                out.push_str(&line[..20]);
                out.push_str("\r\n");
                continue;
            }
        }
        out.push_str(line);
    }
    out
}

fn main() -> std::io::Result<()> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/flights");
    std::fs::create_dir_all(&dir)?;

    let gaggle = gaggle_records(
        header(
            "141126",
            Some("Alex Muster"),
            Some("Musterschirm"),
            "Gaggle,Test",
        ),
        13 * 3600,
        12 * 60 + 47,
        None,
    );
    let second = gaggle_records(
        header("141126", None, Some("Musterschirm"), "Flymaster,Test"),
        13 * 3600 + 2,
        107 + 635,
        Some(-76),
    );

    std::fs::write(dir.join("gaggle.igc"), gaggle.to_string())?;
    std::fs::write(dir.join("second.igc"), second.to_string())?;
    std::fs::write(dir.join("sky.igc"), sky_flight().to_string())?;
    std::fs::write(
        dir.join("sky-no-takeoff.igc"),
        sky_without_takeoff().to_string(),
    )?;
    std::fs::write(dir.join("damaged.igc"), damaged(&gaggle))?;
    Ok(())
}
