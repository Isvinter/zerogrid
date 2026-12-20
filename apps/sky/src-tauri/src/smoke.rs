//! Desktop smoke test, for checking the app without a person clicking.
//!
//! Run with `VARIO_SMOKE_TEST=1 cargo run -p vario-app`: the app presses its own Start
//! button, lets the simulated flight run for a while, opens the map, the flight list and
//! the recorded flight, prints what the pages show (plus the number of track points and
//! any script errors) and exits. Because it goes through the real button and the real page, it also catches
//! errors in the JavaScript and in the connection between page and Rust.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Listener, Manager};

const ENV_VAR: &str = "VARIO_SMOKE_TEST";
/// Long enough for one 10-second summary line to appear.
const RUN_TIME: Duration = Duration::from_secs(14);
/// Seconds of simulated flight instead of `RUN_TIME`, e.g. 90 to see the glide ratio
/// (after the first glide window) and the wind (after the first full circle).
const RUN_TIME_ENV_VAR: &str = "VARIO_SMOKE_RUN_S";
/// Address of a desktop share (e.g. ZeroGrid Base's `share-serve`): if set, the
/// smoke test also connects to it and downloads the first region it offers. That
/// writes into the app's real `maps` folder, so run it with `HOME` set to an empty
/// temporary folder.
const SHARE_ENV_VAR: &str = "VARIO_SMOKE_SHARE";
/// Address of a ZeroGrid Server (`zerogrid-server`): if set, the smoke test enters it
/// in the field "ZeroGrid Server", connects, downloads the first region on offer (with
/// Base unset or offering other regions: one only the server has) and prints the list.
/// Like `VARIO_SMOKE_SHARE` it writes into the app's real `maps` folder, so run it with
/// `HOME` set to an empty temporary folder.
const SERVER_ENV_VAR: &str = "VARIO_SMOKE_SERVER";
/// With `VARIO_SMOKE_SERVER`: an address for "ZeroGrid Base im WLAN" entered first,
/// e.g. a closed loopback port to act out being away from home (Base not reachable,
/// the server is). The test then prints the list before loading, whether the offers
/// stay listed while the settings are opened again, and the row right after "Laden".
const BASE_ENV_VAR: &str = "VARIO_SMOKE_BASE";
/// If set, the smoke test also switches the app to dark and checks the relief.
const DARK_ENV_VAR: &str = "VARIO_SMOKE_DARK";
/// How long the region download may take.
const DOWNLOAD_TIME: Duration = Duration::from_secs(120);
/// A pairing code from Base (e.g. `share-serve --pair`): if set, the smoke test stops
/// the flight at the end, pairs through "QR-Code in Base scannen" under "Verbindungen" and sends
/// through "Neue an Base senden" on the flight page. There is no camera on the desktop:
/// the code is handed to the pairing button instead of being scanned.
const PAIR_ENV_VAR: &str = "VARIO_SMOKE_PAIR";
/// How long stopping, pairing and sending may take together.
const SEND_TIME: Duration = Duration::from_secs(90);
/// `<login>:<password>` of an account at the server of `VARIO_SMOKE_SERVER`: if set
/// (with it), the smoke test stops the flight, enters the server and signs in through
/// the section "Konto" in the settings (answering the question about the flights with
/// "Ja"), waits for the round, prints the state and the marks of the flight list,
/// deletes the recorded flight through the list and prints whether its entry is deleted
/// at the server; then it presses "Jetzt abgleichen" and at once "Start". No region is
/// downloaded then. Signing in writes into the smoke test's own `sync` folder in
/// `$TMPDIR`; still run it only with `HOME` set to an empty temporary folder and a
/// server in a temporary folder. The password is never printed.
const ACCOUNT_ENV_VAR: &str = "VARIO_SMOKE_ACCOUNT";
/// How long each part of the account check may take.
const ACCOUNT_TIME: Duration = Duration::from_secs(90);
/// `<region folder>;<igc file>`, e.g. `fixtures/regions/mini;fixtures/flights-map/sylvenstein.igc`:
/// if set, the smoke test copies the region into the app's `maps` folder at the start and
/// the flight into its flights folder at the end, opens that flight on the map and goes
/// through its 3D replay with the real buttons (open, play, pause, a drag, „Frei“/„Verfolgen“,
/// dark look, close, open again and „Start“), printing `replay: …`. Any check that is not `ok`
/// fails the run. Like `VARIO_SMOKE_SHARE` it writes into the app's real `maps` folder, so
/// run it with `HOME` set to an empty temporary folder.
const REPLAY_ENV_VAR: &str = "VARIO_SMOKE_REPLAY";

/// How long the simulated flight runs before the pages are visited.
fn run_time() -> Duration {
    std::env::var(RUN_TIME_ENV_VAR)
        .ok()
        .and_then(|seconds| seconds.parse::<u64>().ok())
        .map_or(RUN_TIME, Duration::from_secs)
}

pub fn enabled() -> bool {
    std::env::var_os(ENV_VAR).is_some()
}

/// Starts the smoke test if the environment variable is set.
pub fn maybe_run(app: &AppHandle) {
    if !enabled() {
        return;
    }
    let app = app.clone();
    // Before the page asks for the regions. Without the region the replay check means
    // nothing: the run ends at once with exit 1.
    if let Some((region, _)) = replay_files()
        && let Err(error) = install_region(&app, &region)
    {
        eprintln!("smoke test: copying the region for the replay failed: {error}");
        finish(&app, 1);
        return;
    }
    std::thread::spawn(move || {
        let Some(window) = app.get_webview_window("main") else {
            eprintln!("smoke test: no main window");
            finish(&app, 1);
            return;
        };
        // Give the page time to load. How long that takes varies (first launch on a
        // phone is slow), so try a few times; once started the button no longer says
        // "Start" and further attempts do nothing.
        for _ in 0..4 {
            std::thread::sleep(Duration::from_millis(1500));
            // `smokeTest`: the page collects what only the self-test reports (app.js).
            let _ = window.eval(
                "{ window.smokeTest = true; const b = document.getElementById('toggle'); \
                 if (b && b.textContent === 'Start') b.click(); }",
            );
        }
        switch_hotspots_on(&window);
        watch_assist_taps(&window);
        std::thread::sleep(run_time() / 2);
        check_instruments(&window);
        check_banner_with_circle(&window);
        // Visit the map so that errors in creating it are caught as well.
        let _ = window.eval("document.querySelector('[data-page=map]').click()");
        show_hotspots_on_map(&window);
        std::thread::sleep(run_time() / 2);
        // The flight list, then the first flight on the map.
        let _ = window.eval("document.querySelector('[data-page=flights]').click()");
        std::thread::sleep(Duration::from_secs(1));
        // A tap opens the row, its first action shows the flight.
        let _ = window.eval(
            "document.querySelector('#flights .zg-list-head')?.click(); \
             document.querySelector('#flights .zg-list-actions .button')?.click()",
        );
        std::thread::sleep(Duration::from_secs(1));
        // Tap the middle of the map like a user would, with following on (the map moves
        // under the finger). The events go to whatever lies on top there, as with a real
        // tap. The airspace list should open.
        let _ = window.eval(
            "document.querySelector('[data-page=map]').click();\
             document.getElementById('close-saved-flight').click();\
             if (!document.getElementById('follow').classList.contains('on')) {\
               document.getElementById('follow').click();\
             }\
             setTimeout(() => {\
               const box = document.querySelector('#map canvas').getBoundingClientRect();\
               const at = { bubbles: true, button: 0, clientX: box.left + box.width / 2,\
                            clientY: box.top + box.height / 2 };\
               const canvas = document.elementFromPoint(at.clientX, at.clientY);\
               canvas.dispatchEvent(new PointerEvent('pointerdown', { ...at, pointerType: 'mouse', isPrimary: true }));\
               canvas.dispatchEvent(new MouseEvent('mousedown', at));\
               setTimeout(() => {\
                 canvas.dispatchEvent(new PointerEvent('pointerup', { ...at, pointerType: 'mouse', isPrimary: true }));\
                 canvas.dispatchEvent(new MouseEvent('mouseup', at));\
                 canvas.dispatchEvent(new MouseEvent('click', at));\
               }, 150);\
             }, 300)",
        );
        std::thread::sleep(Duration::from_secs(1));
        if let Some(address) = env_address(SHARE_ENV_VAR) {
            download_region(&window, "map-source", &address);
        }
        let account = account_login();
        if let Some(address) = env_address(SERVER_ENV_VAR)
            && account.is_none()
        {
            match env_address(BASE_ENV_VAR) {
                Some(base) => away_from_home(&window, &base, &address),
                None => download_region(&window, "map-server", &address),
            }
            report_regions(&window);
        }
        if std::env::var_os(DARK_ENV_VAR).is_some() {
            check_look(&window);
        }
        check_hotspots(&window);
        check_thermal(&window);
        if std::env::var_os("VARIO_SMOKE_OPENAIP").is_some() {
            update_from_openaip(&window);
        }
        check_settings(&window);
        // Every step from here on stops the flight (the lists, pairing, the account), so
        // what describes the flight is kept now for the final report.
        keep_flight(&window);
        if let Some(code) = pair_code() {
            pair_and_send(&window, &code);
        }
        let with_account = account.is_some();
        if let (Some(address), Some((login, password))) = (env_address(SERVER_ENV_VAR), account) {
            account_round_trip(&app, &window, &address, &login, &password);
        }
        if pair_code().is_none() && !with_account {
            check_lists(&window);
        }
        let plain = [
            SHARE_ENV_VAR,
            SERVER_ENV_VAR,
            PAIR_ENV_VAR,
            ACCOUNT_ENV_VAR,
            "VARIO_SMOKE_OPENAIP",
        ]
        .iter()
        .all(|name| std::env::var_os(name).is_none());
        if plain {
            check_stats(&window);
        }
        if let Some((_, flight)) = replay_files() {
            check_replay(&app, &window, &flight);
        }
        // The lines that describe the flight come from `keep_flight`, taken before the
        // flight was stopped; everything else is the state at the end.
        let kept = KEPT_FLIGHT
            .lock()
            .ok()
            .and_then(|kept| kept.clone())
            .unwrap_or_else(|| "null".to_owned());
        let report = "{".to_owned()
            + FLIGHT_LINES_JS
            + r##"
          const kept = __KEPT__;
          // Without a kept state the lines are taken now and say so.
          const flight = kept ?? Object.fromEntries(Object.entries(flightLines())
            .map(([key, value]) => [key, value + " (at the end, nothing kept in flight)"]));
          window.__TAURI__.core.invoke("smoke_report", { text:
            [...document.querySelectorAll(".page")].map((page) => page.id === "page-instruments"
              ? "(instruments page in flight, before the stop)\n" + flight.instruments +
                "\n(instruments page at the end)\n" + page.innerText
              : page.innerText).join("\n") +
            "\ntrack points: " + FlightMap.trackLength() +
            "\nairspaces: " + FlightMap.airspaceCount() +
            "\ntapped airspaces: " + ($("airspace-info").hidden ? "(list not shown) " : "") +
            $("airspace-info-list").innerText.replace(/\n/g, " | ") +
            "\nairspace warning: " + flight.warning +
            "\nwarned on map: " + flight.warned +
            "\nglide/wind/landing: " + flight.glide +
            "\nmarker: " + flight.marker +
            "\nassist: " + flight.assist +
            "\nflight phase: " + flight.phase +
            "\nthermal: " + flight.thermal +
            "\ntakeoff detected: " + (document.querySelectorAll("#flights .flight").length === 0 ? "no flight" :
              [...document.querySelectorAll("#flights .flight-facts")].map((facts) =>
                facts.innerText.includes("ohne erkannten Start") ? "no" : "yes").join(",")) +
            "\npermission warnings: " + document.querySelectorAll("#permission-problems li").length +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        }"##;
        let _ = window.eval(report.replace("__KEPT__", &kept));
        // If the page never answers, it is broken: fail instead of hanging.
        std::thread::sleep(Duration::from_secs(5));
        eprintln!("smoke test: the page did not report back");
        finish(&app, 1);
    });
}

/// The region folder and the IGC file of `VARIO_SMOKE_REPLAY`, or `None` without it.
fn replay_files() -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let value = std::env::var(REPLAY_ENV_VAR).ok()?;
    let (region, flight) = value.split_once(';')?;
    Some((region.trim().into(), flight.trim().into()))
}

/// Copies the files of a region folder into the app's `maps` folder (the original stays
/// untouched). A region is flat: a subfolder or a link in it is an error, not skipped.
fn install_region(app: &AppHandle, region: &std::path::Path) -> std::io::Result<()> {
    let name = region
        .file_name()
        .ok_or_else(|| std::io::Error::other("the region path has no folder name"))?;
    let maps = crate::maps::dir(app).ok_or_else(|| std::io::Error::other("no maps folder"))?;
    let target = maps.join(name);
    std::fs::create_dir_all(&target)?;
    for entry in std::fs::read_dir(region)? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            return Err(std::io::Error::other(format!(
                "the region has a subfolder or link, which is not copied: {}",
                entry.path().display()
            )));
        }
        std::fs::copy(entry.path(), target.join(entry.file_name()))?;
    }
    Ok(())
}

/// Copies the flight of `VARIO_SMOKE_REPLAY` into the flights folder, opens it on the map
/// through the flight list and goes through its 3D replay with the real buttons (and one
/// mouse drag). Prints one line `replay: open ok | play ok | … | errors ok`; a check that failed says
/// `FAIL (<what was seen>)` instead of `ok`.
fn check_replay(app: &AppHandle, window: &tauri::WebviewWindow, flight: &std::path::Path) {
    NOTED.store(false, Ordering::Relaxed);
    let Some(name) = flight.file_name().and_then(|name| name.to_str()) else {
        eprintln!("smoke test: the replay's flight has no file name");
        return;
    };
    let copied = crate::flights_dir(app)
        .ok_or_else(|| "no flights folder".to_owned())
        .and_then(|dir| {
            std::fs::create_dir_all(&dir).map_err(|error| error.to_string())?;
            std::fs::copy(flight, dir.join(name)).map_err(|error| error.to_string())
        });
    if let Err(error) = copied {
        eprintln!("smoke test: copying the replay's flight failed: {error}");
        return;
    }
    let script = r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const press = (selector) => document.querySelector(selector).click();
          const until = async (test, ms) => {
            for (let waited = 0; waited < ms && !test(); waited += 100) await wait(100);
            return test();
          };
          const errorsBefore = window.scriptErrors.length;
          const results = [];
          const check = (name, ok, seen) =>
            results.push(name + " " + (ok ? "ok" : "FAIL (" + JSON.stringify(seen) + ")"));
          const shown = (id) => getComputedStyle($(id)).display !== "none" && !$(id).hidden;
          const metres = (a, b) => {
            const toRad = Math.PI / 180;
            const x = (b.longitude - a.longitude) * toRad * Math.cos(((a.latitude + b.latitude) / 2) * toRad);
            const y = (b.latitude - a.latitude) * toRad;
            return Math.hypot(x, y) * 6371000;
          };
          try {
            if (running) {
              press("#toggle");
              await until(() => !running, 5000);
            }
            press("[data-page=flights]");
            const row = () => document.querySelector('#flights .flight[data-file-name="__NAME__"]');
            await until(() => row() !== null, 5000);
            row().querySelector(".zg-list-head").click();
            await wait(300);
            row().querySelector(".zg-list-actions .button").click();
            await until(() => activePage === "map" && savedFlight?.fileName === "__NAME__", 5000);
            await wait(1000);

            // The live map follows before: it must still follow after closing.
            if (!$("follow").classList.contains("on")) press("#follow");
            await wait(500);
            const followBefore = $("follow").classList.contains("on");
            // "Thermik" on: its layer hides while the replay is open (no tiles asked for),
            // and comes back after closing.
            const thermalWasOn = $("thermal").classList.contains("on");
            if (!thermalWasOn) press("#thermal");
            await until(() => FlightMap.thermalShown(), 5000);
            await wait(1000);
            const tileRequests = async () =>
              (await window.__TAURI__.core.invoke("smoke_thermal_counts")).requests;
            const readoutBefore = shown("map-readout");

            // 1. Open (an open airspace list closes).
            $("airspace-info").hidden = false;
            press("#replay-open");
            await until(() => FlightMap.replayOpen(), 5000);
            await wait(1000);
            // From now on the replay moves the map: the live map must not ask for kk7 points.
            const refresh = window.refreshHotspotsInView;
            let refreshCalls = 0;
            window.refreshHotspotsInView = (...args) => {
              refreshCalls += 1;
              return refresh(...args);
            };
            const tilesAtOpen = await tileRequests();
            const thermalAtOpen = FlightMap.replayMapState().thermalVisible;
            const readoutOpen = shown("map-readout");
            let map = FlightMap.replayMapState();
            check("open", FlightMap.replayOpen() && map.terrain !== null && map.layer && map.pitch > 60 &&
              shown("replay-bar") && !shown("saved-flight") && $("airspace-info").hidden,
              { open: FlightMap.replayOpen(), terrain: map.terrain !== null, layer: map.layer,
                airspaceInfo: !$("airspace-info").hidden,
                pitch: map.pitch, bar: shown("replay-bar"), savedFlight: shown("saved-flight"),
                label: $("saved-flight-label").textContent });

            // 2. Play, pause, and nothing drawn while it stands still.
            const time = () => Number($("replay-time").value);
            const start = time();
            press("#replay-play");
            await wait(1000);
            const played = time();
            check("play", replayView?.state.playing === true && played > start, { start, played });
            press("#replay-play");
            await wait(100);
            const paused = time();
            await wait(1000);
            check("pause", replayView?.state.playing === false && time() === paused,
              { paused, after: time() });
            const renders = await FlightMap.rendersAfterIdle(1000);
            check("still", renders === 0, { renders });

            // A drag with the mouse (one finger): "Frei".
            const box = document.querySelector("#map canvas").getBoundingClientRect();
            const at = (dx) => ({ bubbles: true, button: 0, buttons: 1,
              clientX: box.left + box.width / 2 + dx, clientY: box.top + box.height / 2 });
            const canvas = document.elementFromPoint(at(0).clientX, at(0).clientY);
            canvas.dispatchEvent(new MouseEvent("mousedown", at(0)));
            for (let dx = 10; dx <= 80; dx += 10) {
              await wait(30);
              canvas.dispatchEvent(new MouseEvent("mousemove", at(dx)));
            }
            canvas.dispatchEvent(new MouseEvent("mouseup", { ...at(80), buttons: 0 }));
            await wait(800);
            check("drag", replayView?.state.camera === "free", { camera: replayView?.state.camera });
            press("#replay-follow");
            await wait(500);

            // 3. "Frei", then "Verfolgen": the glider is in the middle again.
            press("#replay-free");
            await wait(800);
            const free = replayView?.state.camera;
            press("#replay-follow");
            await wait(800);
            const moment = replayView?.state.moment;
            const off = moment ? metres(FlightMap.replayMapState().center,
              { longitude: moment.lon, latitude: moment.lat }) : null;
            check("follow", free === "free" && replayView?.state.camera === "follow" && off !== null && off < 5,
              { free, camera: replayView?.state.camera, metresOff: off });

            // 4. The dark look while open: a new style, the replay stays.
            const loads = FlightMap.replayMapState().styleLoads;
            press("[data-look=dark]");
            await until(() => FlightMap.replayMapState().styleLoads > loads, 5000);
            await wait(1000);
            map = FlightMap.replayMapState();
            // Following, the camera is still at the glider's height after the new style.
            const shownM = replayView?.state.moment.shown;
            const dark = { styleLoads: map.styleLoads - loads, open: FlightMap.replayOpen(),
              layer: map.layer, terrain: map.terrain !== null, theme: document.documentElement.dataset.theme,
              centreElevation: map.centreElevation, gliderM: shownM };
            press("[data-look=light]");
            await until(() => FlightMap.replayMapState().styleLoads > map.styleLoads, 5000);
            await wait(1000);
            check("dark", dark.styleLoads > 0 && dark.open && dark.layer && dark.terrain && dark.theme === "dark" &&
              Math.abs(dark.centreElevation - dark.gliderM) < 1 &&
              FlightMap.replayOpen() && FlightMap.replayMapState().layer, dark);

            // 5. Close: the map as before (its moves after closing may ask for points again).
            window.refreshHotspotsInView = refresh;
            const thermalBeforeClose = FlightMap.replayMapState().thermalVisible;
            const newTiles = (await tileRequests()) - tilesAtOpen;
            press("#replay-close");
            await wait(500);
            const followAfter = $("follow").classList.contains("on");
            const thermalAfter = FlightMap.replayMapState().thermalVisible;
            const readoutAfter = shown("map-readout");
            check("live", refreshCalls === 0 && followAfter === followBefore && thermalAtOpen === false &&
              thermalBeforeClose === false && newTiles === 0 && thermalAfter === true && !readoutOpen &&
              readoutAfter === readoutBefore,
              { refreshCalls, followBefore, followAfter, thermalAtOpen, thermalBeforeClose, newTiles,
                thermalAfter, readoutBefore, readoutOpen, readoutAfter });
            if (!thermalWasOn) press("#thermal");
            map = FlightMap.replayMapState();
            check("close", !FlightMap.replayOpen() && map.terrain === null && !map.layer && map.pitch === 0 &&
              map.bearing === 0 && !FlightMap.rotationEnabled() && shown("saved-flight") && !shown("replay-bar"),
              { open: FlightMap.replayOpen(), terrain: map.terrain, layer: map.layer, pitch: map.pitch,
                bearing: map.bearing, rotation: FlightMap.rotationEnabled(), savedFlight: shown("saved-flight") });

            // 6. Open again, then "Start": the replay closes, the vario runs, even when the
            // core fails while closing.
            press("#replay-open");
            const again = await until(() => FlightMap.replayOpen(), 5000);
            const opened = replayView;
            if (opened) {
              const close = opened.close.bind(opened);
              opened.close = () => {
                close();
                throw new Error("smoke test: the core failed while closing");
              };
            }
            press("#toggle");
            await until(() => running, 5000);
            await wait(500);
            map = FlightMap.replayMapState();
            // Start went all the way through: the button says "Stopp", the info line no error.
            const button = $("toggle").textContent;
            const info = $("info").textContent;
            check("start", again && running && !FlightMap.replayOpen() && map.terrain === null && map.pitch === 0 &&
              !shown("replay-bar") && button === "Stopp" && !info.startsWith("Fehler"),
              { openedAgain: again, running, open: FlightMap.replayOpen(), terrain: map.terrain, pitch: map.pitch,
                button, info });
          } catch (error) {
            check("steps", false, String(error));
          }
          // 7. No script errors on the way.
          const errors = window.scriptErrors.slice(errorsBefore);
          check("errors", errors.length === 0, errors);
          window.__TAURI__.core.invoke("smoke_note", { text: "replay: " + results.join(" | ") });
        })();"##;
    let _ = window.eval(script.replace("__NAME__", name));
    wait_for_note(Duration::from_secs(60), "replay report");
}

/// Defines `flightLines()`: the values of the report lines that describe the flight
/// (`airspace warning`, `warned on map`, `glide/wind/landing`, `marker`, `assist`,
/// `flight phase`, `thermal`) and the text of the instruments page, as they are now. Stopping
/// clears them, so they are taken by `keep_flight` while the flight runs.
const FLIGHT_LINES_JS: &str = r##"
          const flightLines = () => ({
            instruments: $("page-instruments").innerText,
            warning: $("warning").hidden ? "none" : $("warning-text").innerText.replace(/\n/g, " | "),
            warned: String(FlightMap.warnedCount()),
            glide: $("map-glide-value").innerText + "|" +
              ($("wind-box").hidden ? "" : $("wind-box").innerText.replace(/\s+/g, " ").trim()) + "|" +
              FlightMap.landingCount(),
            // Sets the marker without a course to see it change; the next fix sets it again.
            marker: JSON.stringify(FlightMap.markerState()) + " without course: " +
              (lastFix ? (FlightMap.setPosition(lastFix.latitude, lastFix.longitude, null),
                JSON.stringify(FlightMap.markerState())) : "no fix"),
            assist: $("assist").dataset.kind + " | " + $("assist-text").innerText + " | arrow " +
              ($("assist-arrow").hidden ? "none" : $("assist-arrow").style.transform),
            phase: lastFlight ? lastFlight.phase + " · " +
              (lastFlight.flightS == null ? "–" : Math.round(lastFlight.flightS) + " s") : "none",
            thermal: ["view", "shift", "hold", "back"]
              .map((key) => key + " " + (thermalSeen[key] ? "ja" : "nein"))
              .concat("tiles hidden " + (thermalSeen.tilesHidden ? "ja" : "nein"),
                      "tiles back " + (thermalSeen.tilesBack ? "ja" : "nein"),
                      "map points " + thermalSeen.mapPoints,
                      "circle svg dots " + thermalSeen.dots).join(" | "),
          });"##;

/// What `keep_flight` took from the page while the flight ran, as a JSON object.
static KEPT_FLIGHT: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Keeps the lines of the final report that describe the flight, before a later step
/// stops it. Kept in Rust, because the account check reloads the page.
fn keep_flight(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let script = "{".to_owned()
        + FLIGHT_LINES_JS
        + r##"
          try {
            window.__TAURI__.core.invoke("smoke_keep_flight", { text: JSON.stringify(flightLines()) });
          } catch (error) {
            window.__TAURI__.core.invoke("smoke_note", { text: "keeping the flight failed: " + error });
          }
        }"##;
    let _ = window.eval(script);
    wait_for_note(Duration::from_secs(5), "the flight's state");
}

/// Keeps the flight's lines for the final report (see `keep_flight`).
#[tauri::command]
pub fn smoke_keep_flight(text: String) {
    // Only a JSON object is put into the final report's script.
    let is_object = serde_json::from_str::<serde_json::Value>(&text).is_ok_and(|v| v.is_object());
    if enabled() && is_object {
        if let Ok(mut kept) = KEPT_FLIGHT.lock() {
            *kept = Some(text);
        }
        NOTED.store(true, Ordering::Relaxed);
    }
}

/// Presses "update airspaces" twice (with the default countries): the first time the
/// files are downloaded, the second time openAIP should answer "unchanged".
fn update_from_openaip(window: &tauri::WebviewWindow) {
    for round in 1..=2 {
        let _ = window.eval("document.getElementById('update-airspaces').click()");
        // Wait until the button is enabled again (the update is done).
        for _ in 0..60 {
            std::thread::sleep(Duration::from_secs(1));
            let _ = window.eval(
                "if (!document.getElementById('update-airspaces').disabled) \
                   window.__TAURI__.core.invoke('smoke_note', { text: 'openaip round done: ' + \
                     document.getElementById('airspace-update-message').textContent })",
            );
            if NOTED.swap(false, std::sync::atomic::Ordering::Relaxed) {
                break;
            }
        }
        println!("(round {round} finished)");
    }
}

/// Switches to dark and the relief on and off through the real buttons, during the
/// running simulated flight, and prints what the page and the map then show.
fn check_look(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r#"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const press = (selector) => document.querySelector(selector).click();
          const trackBefore = FlightMap.trackLength();
          press("[data-page=settings]");
          await wait(300);
          press("[data-look=dark]");
          await wait(2500);
          const relief = [FlightMap.lookState().relief];
          const contours = [FlightMap.lookState().contours];
          press("[data-relief=on]");
          await wait(400);
          relief.push(FlightMap.lookState().relief);
          contours.push(FlightMap.lookState().contours);
          press("[data-relief=off]");
          await wait(400);
          relief.push(FlightMap.lookState().relief);
          contours.push(FlightMap.lookState().contours);
          const state = FlightMap.lookState();
          const banner = document.getElementById("warning");
          const before = [banner.hidden, banner.className];
          banner.hidden = false;
          const shown = (name) => {
            banner.className = name;
            const style = getComputedStyle(banner);
            return style.color + " on " + style.backgroundColor;
          };
          const warningColors = {
            near: shown(""),
            alarm: shown("alarm"),
            acknowledged: shown("acknowledged"),
            alarmAcknowledged: shown("alarm acknowledged"),
          };
          [banner.hidden, banner.className] = before;
          window.__TAURI__.core.invoke("smoke_note", { text: "look report: " + JSON.stringify({
            theme: document.documentElement.dataset.theme,
            background: getComputedStyle(document.body).backgroundColor,
            fallbackBackground: state.fallbackBackground,
            relief,
            contours,
            ownLayers: state.ownLayers,
            trackKept: FlightMap.trackLength() >= trackBefore,
            blackMap: state.blackMap,
            trackColor: state.trackColor,
            listColor: FlightMap.airspaceColor("ctr"),
            warningColors,
            scriptErrors: window.scriptErrors,
          }) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "look report failed: " + error }));"#,
    );
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(500));
        if NOTED.swap(false, Ordering::Relaxed) {
            return;
        }
    }
    eprintln!("smoke test: the look report did not arrive");
}

/// Switches "Thermikpunkte" on (they are off by default) with its button under
/// "Einstellungen → Thermikassistent" and goes back to the instruments. The page asks for
/// the points at once when they are switched on and then every 10 s, and the engine lets a
/// request through only while it is "calm on the ground": in the desktop flight
/// (`sim::long_flight`) from about 14 s (10 s after the vario has settled) to the first
/// steps at 20 s. So the switch waits for that calm; switched on earlier, the request
/// depended on a later tick falling into those 6 s, which failed once on the Mac.
fn switch_hotspots_on(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const press = (selector) => document.querySelector(selector).click();
          const invoke = window.__TAURI__.core.invoke;
          let calm = false;
          for (let tries = 0; tries < 50 && !calm; tries += 1) {
            calm = (await invoke("status"))?.groundStill === true;
            if (!calm) await wait(500);
          }
          press("[data-page=settings]");
          await wait(300);
          press("#settings-assistant");
          await wait(200);
          const before = (await invoke("get_settings")).hotspotsEnabled;
          if (!before) press("#set-hotspots");
          await wait(500);
          const after = (await invoke("get_settings")).hotspotsEnabled;
          const shown = $("set-hotspots").textContent;
          press("#sub-assistant .zg-back");
          await wait(100);
          press("[data-page=instruments]");
          invoke("smoke_note", { text: "hotspots switched on: " + before + " -> " + after + " (" + shown + ")" +
            " at page " + Math.round(performance.now() / 1000) + " s, calm on the ground " +
            (calm ? "ja" : "nein") });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "switching the thermal points on failed: " + error }));"##,
    );
    wait_for_note(Duration::from_secs(40), "switching the thermal points on");
}

/// Waits in the page, for the whole flight, until the assist row can show all three of
/// its lines at once: the way back to the thermal, the next thermal point and the landing
/// point (only after the first thermal, in the glide after it). Then it opens the
/// instruments (if another page is open), taps the middle of the row with real pointer
/// events until the row is back at the line it started with, notes in `hotspotSeen.clicks`
/// the lines it saw and whether „⇄“ was visible. Right after that, while the row still has
/// the line „Thermik“ and the map its markers and ring, it switches „Thermikpunkte“ off and
/// on again (`smokeHotspotsOff`, noted in `hotspotSeen.off`), and goes back to the page it
/// found. Reported by `check_hotspots`; it cannot note anything itself, as a note may
/// arrive while another step waits for its own.
///
/// Also defines `window.smokeHotspotsOff`, which `check_hotspots` uses at the end of a run
/// in which the watcher never got that far.
fn watch_assist_taps(window: &tauri::WebviewWindow) {
    let _ = window.eval(
        r##"(() => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          // The same event sequence as the map tap, at the middle of the element.
          const tap = async (element) => {
            const box = element.getBoundingClientRect();
            const at = { bubbles: true, button: 0, clientX: box.left + box.width / 2,
                         clientY: box.top + box.height / 2 };
            const target = document.elementFromPoint(at.clientX, at.clientY);
            if (!target || !element.contains(target)) return false;
            target.dispatchEvent(new PointerEvent("pointerdown", { ...at, pointerType: "mouse", isPrimary: true }));
            target.dispatchEvent(new MouseEvent("mousedown", at));
            await wait(80);
            target.dispatchEvent(new PointerEvent("pointerup", { ...at, pointerType: "mouse", isPrimary: true }));
            target.dispatchEvent(new MouseEvent("mouseup", at));
            target.dispatchEvent(new MouseEvent("click", at));
            return true;
          };
          // „Thermikpunkte“ off with its button: what was there before, what is left 2 s
          // later, the requests 3 s after that; then on again and back to the page found.
          window.smokeHotspotsOff = async (when) => {
            const press = (selector) => document.querySelector(selector).click();
            const invoke = window.__TAURI__.core.invoke;
            const requests = async () => (await invoke("smoke_thermal_counts")).hotspotRequests;
            const nextShown = () => SkyLogic.assistKinds(assistState()).includes("next") ||
              $("assist").dataset.kind === "next" || (lastThermal?.next ?? null) !== null;
            const page = activePage;
            const off = { when, markersBefore: FlightMap.hotspotCount(),
              ringBefore: FlightMap.hotspotChosenShown(), nextBefore: nextShown(),
              requestsBefore: await requests() };
            press("[data-page=settings]");
            await wait(300);
            press("#settings-assistant");
            await wait(200);
            press("#set-hotspots");
            await wait(2000);
            off.settingOff = (await invoke("get_settings")).hotspotsEnabled;
            off.markersOff = FlightMap.hotspotCount();
            off.ringOff = FlightMap.hotspotChosenShown();
            off.nextOff = nextShown();
            off.requestsOff = await requests();
            await wait(3000);
            off.requestsLater = await requests();
            press("#set-hotspots");
            await wait(500);
            off.onAgain = (await invoke("get_settings")).hotspotsEnabled;
            press("#sub-assistant .zg-back");
            await wait(100);
            document.querySelector(`[data-page=${page}]`).click();
            await wait(300);
            off.atS = Math.round(performance.now() / 1000);
            return off;
          };
          let busy = false;
          const timer = setInterval(async () => {
            if (busy || hotspotSeen.clicks) return;
            const kinds = SkyLogic.assistKinds(assistState());
            if (!["back", "next", "landing"].every((kind) => kinds.includes(kind))) return;
            busy = true;
            try {
              const page = activePage;
              if (page !== "instruments") {
                document.querySelector("[data-page=instruments]").click();
                await wait(300);
              }
              const row = $("assist");
              const start = row.dataset.kind;
              const cycleVisible = !$("assist-cycle").hidden && $("assist-cycle").offsetParent !== null;
              const seen = [start];
              let tapped = true;
              // One tap per line at most, plus one: then it must be back at the start.
              for (let i = 0; i <= kinds.length && tapped; i++) {
                tapped = await tap(row);
                await wait(150);
                seen.push(row.dataset.kind);
                if (row.dataset.kind === start) break;
              }
              hotspotSeen.clicks = { kinds, seen, cycleVisible, tapped,
                atS: Math.round(performance.now() / 1000) };
              clearInterval(timer);
              // Now the line „Thermik“, the markers and the ring are there to be cleared.
              hotspotSeen.off = await window.smokeHotspotsOff("in the glide");
              if (page !== "instruments") document.querySelector(`[data-page=${page}]`).click();
            } finally {
              busy = false;
            }
          }, 250);
        })();"##,
    );
}

/// Turns the "Thermik" button of the map on, so that the map shows the thermal points
/// during the flight (they show only with it). `check_hotspots` turns it off again before
/// `check_thermal`, which wants to find it as the user left it.
fn show_hotspots_on_map(window: &tauri::WebviewWindow) {
    let _ = window.eval(
        "setTimeout(() => { if (!$('thermal').classList.contains('on')) { \
           $('thermal').click(); window.smokeThermalPressed = true; } }, 500)",
    );
}

/// The thermal points at the end of the run, while the flight still goes on: the stock,
/// the requests, what the flight showed (`hotspotSeen`, the taps of `watch_assist_taps`),
/// the names of the test points the engine chose, and "Thermikpunkte" off and on again
/// (done in the glide by `watch_assist_taps`, else here): the line „Thermik“, the markers
/// and the ring go, no request follows. From [`HOTSPOTS_SHOWN_FROM_S`] all three must have
/// been there before, or `off clears` says `nein`. Prints `hotspots: …`, `hotspots shown: …` and `hotspots shown before a thermal:
/// …`, which `hotspots_missing` reads, and turns the map's "Thermik" button off again if
/// `show_hotspots_on_map` turned it on.
fn check_hotspots(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let script = r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const invoke = window.__TAURI__.core.invoke;
          const yes = (flag) => (flag ? "ja" : "nein");
          try {
            const stock = (await invoke("hotspots_info")).points;
            // Switched off in the glide by the tap watcher, else now.
            const off = hotspotSeen.off ?? await window.smokeHotspotsOff("at the end");
            // From 300 s the line „Thermik“, the markers and the ring must have been there
            // to be cleared; a shorter run only checks that nothing is left.
            const present = off.markersBefore >= 1 && off.ringBefore && off.nextBefore;
            const cleared = off.settingOff === false && off.markersOff === 0 && !off.ringOff &&
              !off.nextOff && off.requestsLater === off.requestsOff && off.onAgain === true;
            const clears = cleared && (present || RUN_S < SHOWN_FROM_S);
            const names = async (points) => [...new Set(await invoke("smoke_hotspot_names",
              { layer: hotspotSeen.layer, points }))].join(", ") || "none";
            const shown = await names(hotspotSeen.chosen);
            const shownBefore = await names(hotspotSeen.chosenBefore);
            const clicks = hotspotSeen.clicks;
            const picked = clicks !== null && clicks.seen.includes("next") && clicks.seen.includes("landing") &&
              clicks.seen.length > 1 && clicks.seen[clicks.seen.length - 1] === clicks.seen[0];
            const cycle = hotspotSeen.cycle || (clicks?.cycleVisible ?? false);
            invoke("smoke_note", { text:
              "hotspots: stock " + stock + " | requests " + (await invoke("smoke_thermal_counts")).hotspotRequests + " | next " + yes(hotspotSeen.next) +
              " | cycle " + yes(cycle) + " | picked landing " + yes(picked) + " | map markers " + hotspotSeen.markers +
              " | chosen ring " + yes(hotspotSeen.ring) + " | off clears " + yes(clears) +
              "\nhotspots shown: " + shown +
              "\nhotspots shown before a thermal: " + shownBefore +
              "\nhotspots chosen points: " + JSON.stringify(hotspotSeen.chosen) + " before a thermal " +
                JSON.stringify(hotspotSeen.chosenBefore) + " layer " + hotspotSeen.layer +
              "\nhotspots taps: " + (clicks === null ? "(none: back, next point and landing point never at once)"
                : clicks.seen.join(" -> ") + " | lines " + clicks.kinds.join(",") + " | ⇄ visible " +
                  clicks.cycleVisible + " | tapped " + clicks.tapped + " | page at " + clicks.atS + " s") +
              "\nhotspots off: " + off.when + " at page " + off.atS + " s | present before " +
                (present ? "all" : "not all") + " | setting " + off.settingOff +
                " | markers " + off.markersBefore + " -> " + off.markersOff +
                " | ring " + off.ringBefore + " -> " + off.ringOff +
                " | next " + yes(off.nextBefore) + " -> " + yes(off.nextOff) +
                " | requests " + off.requestsBefore + " -> " + off.requestsOff + " -> " + off.requestsLater +
                " (3 s later) | on again " + off.onAgain +
              "\nscript errors: " + JSON.stringify(window.scriptErrors) });
          } finally {
            // Also after a failure: `check_thermal` must find the button as the user left it.
            if (window.smokeThermalPressed && $("thermal").classList.contains("on")) $("thermal").click();
            window.smokeThermalPressed = false;
            await wait(300);
          }
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "hotspots check failed: " + error +
                  "\nscript errors: " + JSON.stringify(window.scriptErrors) }));"##;
    let _ = window.eval(
        script
            .replace("RUN_S", &run_time().as_secs().to_string())
            .replace("SHOWN_FROM_S", &HOTSPOTS_SHOWN_FROM_S.to_string()),
    );
    wait_for_note(Duration::from_secs(30), "hotspots report");
}

/// The names of the test points (`SMOKE_POINTS`) at these places, as `[latitude,
/// longitude]`, looked up in the stock of `layer` by their probability; "unknown" for a
/// place that is not a stored point.
#[tauri::command]
pub fn smoke_hotspot_names(
    app: AppHandle,
    layer: Option<String>,
    points: Vec<[f64; 2]>,
) -> Vec<String> {
    let stock = layer
        .as_deref()
        .and_then(crate::thermal_layer::LayerKey::parse)
        .zip(app.state::<crate::hotspot_store::HotspotState>().get(&app))
        .map(|(key, store)| store.points(key));
    points
        .iter()
        .map(|&[latitude, longitude]| {
            stock
                .iter()
                .flat_map(|points| points.iter())
                .find(|point| {
                    flight_core::geo::distance_m(
                        latitude,
                        longitude,
                        point.latitude_deg,
                        point.longitude_deg,
                    ) < 1.0
                })
                .and_then(|point| crate::hotspot_store::smoke_point_name(point.probability))
                .unwrap_or("unknown")
                .to_owned()
        })
        .collect()
}

/// Presses the "Thermik" button on the map twice with real pointer events and prints
/// what the map and the tile handler did, including whether tiles reached the map as
/// images. Without `VARIO_SMOKE_KK7=1` nothing reaches kk7: the tiles are a built-in test
/// image (`SmokeTiles`) kept in a temporary folder. Afterwards the button is in the
/// state it started in.
fn check_thermal(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r#"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const counts = () => window.__TAURI__.core.invoke("smoke_thermal_counts");
          // The same event sequence as the map tap, at the middle of the button.
          const press = async () => {
            const box = document.getElementById("thermal").getBoundingClientRect();
            const at = { bubbles: true, button: 0, clientX: box.left + box.width / 2,
                         clientY: box.top + box.height / 2 };
            const target = document.elementFromPoint(at.clientX, at.clientY);
            target.dispatchEvent(new PointerEvent("pointerdown", { ...at, pointerType: "mouse", isPrimary: true }));
            target.dispatchEvent(new MouseEvent("mousedown", at));
            await wait(150);
            target.dispatchEvent(new PointerEvent("pointerup", { ...at, pointerType: "mouse", isPrimary: true }));
            target.dispatchEvent(new MouseEvent("mouseup", at));
            target.dispatchEvent(new MouseEvent("click", at));
          };
          document.querySelector("[data-page=map]").click();
          await wait(500);
          const startedOn = document.getElementById("thermal").classList.contains("on");
          const before = await counts();
          const tilesBefore = FlightMap.thermalTileCounts();
          if (!startedOn) await press();
          await wait(2000);
          const attribution = document.querySelector(".maplibregl-ctrl-attrib")?.innerText ?? "";
          const on = {
            shown: FlightMap.thermalShown(),
            buttonOn: document.getElementById("thermal").classList.contains("on"),
            attributionHasKk7: attribution.includes("kk7"),
            counts: await counts(),
            // Tiles that reached the map as images; 0 means the webview dropped them.
            tilesLoaded: FlightMap.thermalTileCounts().loaded - tilesBefore.loaded,
            tilesFailed: FlightMap.thermalTileCounts().failed - tilesBefore.failed,
            opacity: FlightMap.thermalOpacity(),
          };
          await press();
          await wait(2000);
          const afterOff = await counts();
          await wait(2000);
          const later = await counts();
          // Leave the map as it was found: press once more if it had been on.
          if (startedOn) { await press(); await wait(500); }
          window.__TAURI__.core.invoke("smoke_note", { text: "thermal report: " + JSON.stringify({
            startedOn,
            before,
            on,
            off: {
              shown: FlightMap.thermalShown(),
              buttonOn: document.getElementById("thermal").classList.contains("on"),
              counts: afterOff,
              countsUnchangedAfter2s: afterOff.requests === later.requests && afterOff.fetches === later.fetches,
            },
            scriptErrors: window.scriptErrors,
          }) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "thermal report failed: " + error }));"#,
    );
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(500));
        if NOTED.swap(false, Ordering::Relaxed) {
            return;
        }
    }
    eprintln!("smoke test: the thermal report did not arrive");
}

/// How often the tile handler answered a thermal tile and how often it asked kk7, and
/// how many requests for thermal points the store sent (to its test fetcher).
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThermalCounts {
    requests: u64,
    fetches: u64,
    hotspot_requests: u64,
}

/// Counters for the smoke test's thermal check.
#[tauri::command]
pub fn smoke_thermal_counts(app: AppHandle) -> ThermalCounts {
    let cache = app.state::<crate::thermal_cache::ThermalState>().get(&app);
    ThermalCounts {
        requests: cache.as_ref().map_or(0, |cache| cache.requests()),
        fetches: cache.as_ref().map_or(0, |cache| cache.fetches()),
        hotspot_requests: app
            .state::<crate::hotspot_store::HotspotState>()
            .get(&app)
            .map_or(0, |store| store.requests()),
    }
}

/// Ends the app with `code` once the test is over.
///
/// On iOS `app.exit` panics inside tao (`app_state.rs`: "`AppState` previously failed a
/// state transition"), and iOS has no regular way for an app to end itself anyway. So
/// there the session is ended the way the exit handler would (flight and logs saved),
/// then the process ends directly.
fn finish(app: &AppHandle, code: i32) {
    if cfg!(target_os = "ios") {
        crate::end_session_on_exit(app);
        std::process::exit(code);
    }
    app.exit(code);
}

/// Set by `smoke_note`.
static NOTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Prints a line from the page during the smoke test.
#[tauri::command]
pub fn smoke_note(text: String) {
    if enabled() && !NOTED.swap(true, std::sync::atomic::Ordering::Relaxed) {
        println!("{text}");
        if text.lines().any(|line| line.starts_with("replay: "))
            && let Ok(mut kept) = REPLAY_NOTE.lock()
        {
            *kept = text.clone();
        }
        if let Some(clear) = banner_clear(&text) {
            BANNER_CLEAR.store(clear, Ordering::Relaxed);
        }
        if text.lines().any(|line| line.starts_with("hotspots: "))
            && let Ok(mut kept) = HOTSPOTS_NOTE.lock()
        {
            *kept = text.clone();
        }
    }
}

/// Stops the flight and goes through the list of flights without Base and account: the
/// sentence that leads to "Verbindungen", a row that opens on a tap and stays open when
/// the list is drawn again, and a delete button that is not armed after that.
fn check_lists(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const visible = (element) => element !== null && element.offsetParent !== null;
          if ($("toggle").textContent === "Stopp") $("toggle").click();
          await wait(1500);
          document.querySelector("[data-page=flights]").click();
          await wait(1000);
          const setup = (visible($("flights-setup")) ? $("flights-setup").innerText.replace(/\s+/g, " ").trim() : "(hidden)") +
            " | send button " + visible($("send-new")) + " | sync line " + visible($("flights-sync"));
          const row = () => document.querySelector("#flights .zg-list-row");
          const head = () => row().querySelector(".zg-list-head");
          const state = () => "buttons in head " + head().querySelectorAll("button").length +
            " marks " + head().querySelectorAll(".zg-list-mark").length +
            " expanded " + head().getAttribute("aria-expanded");
          const actions = () => [...row().querySelectorAll(".zg-list-actions .button")]
            .filter(visible).map((button) => button.textContent).join(", ");
          const before = state() + " actions [" + actions() + "]";
          head().click();
          await wait(100);
          const opened = state() + " actions [" + actions() + "]";
          await loadFlights();
          const redrawn = head().getAttribute("aria-expanded");
          const remove = () => [...row().querySelectorAll(".button")].find((b) => b.textContent.includes("öschen"));
          remove().click();
          const armed = remove().textContent;
          await loadFlights();
          const afterRedraw = remove().textContent + " (flights " + document.querySelectorAll("#flights .zg-list-row").length + ")";
          head().click();
          await wait(100);
          const closed = head().getAttribute("aria-expanded");
          $("flights-open-connections").click();
          await wait(300);
          const open = [...document.querySelectorAll("#page-settings .subpage")]
            .filter((page) => !page.hidden).map((page) => page.id).join(",");
          window.__TAURI__.core.invoke("smoke_note", { text:
            "flights setup: " + setup +
            "\nflight row: " + before + " -> " + opened +
            "\nstill expanded after redraw: " + redrawn +
            "\ndelete: " + armed + " -> after redraw: " + afterRedraw +
            "\nsecond tap closes: " + closed +
            "\nopens connections: " + open + " page " + activePage +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "lists check failed: " + error }));"##,
    );
    wait_for_note(Duration::from_secs(15), "lists report");
}

/// Goes, without stopping the flight, through the page "Statistik" of the flights with real
/// pointer events: its fixed lines, the current year, a quick change of the period (the
/// answer to the older one must not win), the measure of the chart, the year buttons, a
/// record that opens its flight in the list, and a flight that is gone. Lines start with
/// `stats`; a missing element is reported instead of failing the check.
fn check_stats(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const errorsBefore = window.scriptErrors.length;
          const el = (id) => document.getElementById(id);
          const visible = (element) => element !== null && element.offsetParent !== null;
          const text = (id) => (el(id) ? el(id).textContent.replace(/\s+/g, " ").trim() : "(missing)");
          // The same event sequence as the map tap, at the middle of the element. A
          // missing or hidden element is not pressed (the point would hit something else).
          const press = async (id) => {
            const element = el(id);
            if (!visible(element)) return false;
            element.scrollIntoView({ block: "center" });
            const box = element.getBoundingClientRect();
            const at = { bubbles: true, button: 0, clientX: box.left + box.width / 2,
                         clientY: box.top + box.height / 2 };
            const target = document.elementFromPoint(at.clientX, at.clientY);
            if (!target) return false;
            target.dispatchEvent(new PointerEvent("pointerdown", { ...at, pointerType: "mouse", isPrimary: true }));
            target.dispatchEvent(new MouseEvent("mousedown", at));
            await wait(80);
            target.dispatchEvent(new PointerEvent("pointerup", { ...at, pointerType: "mouse", isPrimary: true }));
            target.dispatchEvent(new MouseEvent("mouseup", at));
            target.dispatchEvent(new MouseEvent("click", at));
            return true;
          };
          const shown = () => visible(el("stats-body")) || visible(el("stats-empty")) || visible(el("stats-message"));
          const until = async (condition, seconds) => {
            for (let i = 0; i < seconds * 10 && !condition(); i++) await wait(100);
          };
          const columns = () => document.querySelectorAll("#stats-chart g").length;
          const selected = (id) => [...document.querySelectorAll("#" + id + " > button")]
            .filter((button) => button.getAttribute("aria-selected") === "true")
            .map((button) => button.id).join(",") || "(none)";
          const lines = [];
          // Sky is not stopped here: a running recording counts with the state of its
          // file. Whether the vario still runs is part of the report.
          const vario = el("toggle").textContent === "Stopp" ? "running" : "stopped";
          document.querySelector("[data-page=flights]").click();
          await wait(1000);
          const opened = await press("stats-open");
          await until(shown, 10);
          await wait(300);
          lines.push("stats page: vario=" + vario + " open=" + visible(el("flights-stats")) + (opened ? "" : " (no button)") +
            " disclaimer=" + text("stats-disclaimer") + " note=" + text("stats-note"));
          const tiles = [...document.querySelectorAll("#stats-tiles .zg-tile")]
            .map((tile) => [...tile.children].map((part) => part.textContent).join(" ")).join(" | ");
          lines.push("stats year: tiles=" + (tiles || "(none)") + " bars=" + columns() +
            " filled=" + document.querySelectorAll("#stats-chart .zg-bars-bar").length +
            " records=" + document.querySelectorAll("#stats-records li").length + " (" +
              [...document.querySelectorAll("#stats-records button")].map((b) => b.id.replace("stats-record-", "")).join(",") + ")" +
            " ladders=" + document.querySelectorAll("#stats-milestones > li").length +
            " empty=" + visible(el("stats-empty")) +
            (visible(el("stats-message")) ? " message=" + text("stats-message") : ""));
          const seen = (id) => (visible(el(id)) ? "visible" : "hidden");
          const seam = typeof statsCall === "function";
          const real = seam ? statsCall : null;
          // Two periods at once, the answer to the first held back until the second is
          // shown: the late one must not overwrite it.
          let release = () => {};
          if (seam) {
            const held = new Promise((done) => { release = done; });
            statsCall = async (query) => {
              if (query.bars.length === 28) await held;
              return real(query);
            };
          }
          await press("stats-period-weeks");
          await press("stats-period-all");
          await wait(1000);
          release();
          await wait(1000);
          lines.push("stats late answer: period=" + selected("stats-period").replace("stats-period-", "") +
            " bars=" + columns() + (seam ? "" : " (no seam)"));
          if (seam) {
            // A load that fails: no old numbers under the message.
            statsCall = () => Promise.reject("Testfehler");
            await press("stats-period-all");
            await wait(500);
            lines.push("stats failure: message=" + text("stats-message") + " body=" + seen("stats-body") +
              " empty=" + seen("stats-empty"));
            // An answer without a counted flight, in the real shape.
            statsCall = async (query) => ({
              sums: { flights: 0, seconds: 0, at_least: false, longest_s: null, sites: 0 },
              previous: null,
              bars: query.bars.map(() => ({ seconds: 0, flights: 0 })),
              records: [],
              milestones: [],
              first_flight_ms: null,
            });
            await press("stats-period-all");
            await wait(500);
            lines.push("stats empty state: empty=" + seen("stats-empty") + " text=" + text("stats-empty") +
              " body=" + seen("stats-body"));
            // The real answers again for the rest.
            statsCall = real;
            await press("stats-period-all");
            await until(() => visible(el("stats-body")), 5);
            await wait(300);
          }
          await press("stats-metric-flights");
          await wait(200);
          const last = [...document.querySelectorAll("#stats-chart g title")].pop();
          lines.push("stats metric: " + selected("stats-metric") + " title=" + (last ? last.textContent : "(none)"));
          await press("stats-period-year");
          await wait(800);
          await press("stats-year-back");
          await wait(800);
          lines.push("stats step: back=" + (el("stats-year-back")?.disabled ?? "(missing)") +
            " next=" + (el("stats-year-next")?.disabled ?? "(missing)"));
          if (el("stats-record-longest")) {
            await press("stats-record-longest");
            await wait(1500);
            const open = document.querySelector("#flights .zg-list-row[data-open]");
            lines.push("stats record: page=" + visible(el("flights-home")) +
              " open row=" + (open ? open.dataset.key : "(none)"));
            const found = typeof openFlightRow === "function" ? await openFlightRow("gibt-es-nicht.igc") : "(missing)";
            lines.push("stats missing flight: " + text("flights-message") + " (result " + found + ")");
          } else {
            lines.push("stats record: (no record button)");
          }
          lines.push("stats errors: " + (window.scriptErrors.length - errorsBefore) +
            (window.scriptErrors.length > errorsBefore ? " " + JSON.stringify(window.scriptErrors.slice(errorsBefore)) : ""));
          window.__TAURI__.core.invoke("smoke_note", { text: lines.join("\n") });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "stats check failed: " + error +
                  "\nstats errors: " + JSON.stringify(window.scriptErrors) }));"##,
    );
    wait_for_note(Duration::from_secs(40), "stats report");
}

/// The instruments while the flight runs: the assist row between the vario and the
/// tiles keeps its height whatever it shows, a missing permission stands in it, and the
/// long boxes stay away during the flight.
fn check_instruments(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const height = () => Math.round($("assist").getBoundingClientRect().height);
          const line = () => $("assist").dataset.kind + " | " + $("assist-text").textContent +
            " | height " + height();
          const now = line();
          const order = [...$("page-instruments").children]
            .map((child) => child.id || child.className).join(", ");
          const labels = [...document.querySelectorAll(".tiles span")]
            .map((label) => label.textContent).join(", ");
          const real = lastPermissions;
          lastPermissions = { location: "denied", preciseLocation: true, motion: "authorized" };
          showAssist();
          const denied = line() + " | button " + $("assist-button").textContent;
          const boxes = "interrupted " + ($("interrupted").offsetParent === null) +
            " permissions " + ($("permissions").offsetParent === null);
          lastPermissions = null;
          const landing = lastLanding;
          const fix = lastCourseFix;
          // While circling the thermal assistant outranks the landing point: leave it out
          // here, it is checked on its own below.
          const thermal = lastThermal;
          lastThermal = null;
          lastLanding = null;
          showAssist();
          const empty = height();
          // A landing point 2 km north while flying east: the arrow points left. (The
          // real one needs a region with terrain, which an empty HOME has not.)
          lastCourseFix = { latitudeDeg: 47, longitudeDeg: 11, courseDeg: 90 };
          lastLanding = { latitudeDeg: 47.018, longitudeDeg: 11, distanceM: 2001 };
          showAssist();
          const toLanding = line() + " | arrow " +
            ($("assist-arrow").hidden ? "none" : $("assist-arrow").style.transform) +
            " | button " + !$("assist-button").hidden;
          // The thermal assistant's lines, with a made-up status: circling with a shift,
          // circling centred, and the way back to the thermal (240 m north while flying
          // east). The next status sets `lastThermal` again.
          const circling = (advice) => ({ view: { circling: true, headingDeg: 90, radiusM: 25,
            dots: [], ownEastM: 0, ownNorthM: 25, advice, shiftEastM: advice === "shift" ? 10 : null,
            shiftNorthM: advice === "shift" ? 5 : null, meanClimbMps: 1.4 }, back: null, thermals: [] });
          const thermalLines = [];
          const thermalTexts = [];
          for (const made of [circling("shift"), circling("centred"),
              { view: null, back: { latitudeDeg: 47.00216, longitudeDeg: 11, distanceM: 240, meanClimbMps: 1.8 },
                thermals: [] }]) {
            lastThermal = made;
            showAssist();
            thermalTexts.push($("assist-text").textContent + " " + height());
            thermalLines.push(line() + " | arrow " +
              ($("assist-arrow").hidden ? "none" : $("assist-arrow").style.transform));
          }
          lastThermal = thermal;
          lastCourseFix = fix;
          lastPermissions = real;
          lastLanding = landing;
          showAssist();
          await wait(50);
          window.__TAURI__.core.invoke("smoke_note", { text:
            "assist now: " + now +
            "\nassist: " + denied +
            "\nassist height while empty: " + empty +
            "\nassist with a landing point: " + toLanding +
            "\nassist thermal: " + thermalLines.join(" || ") +
            "\nassist thermal as expected: " + (JSON.stringify(thermalTexts) ===
              JSON.stringify(["Verlagern 56", "Zentriert · Ø +1,4 56", "Bart +1,8 · 240 m 56"]) ? "ja" : "nein") +
            "\norder: " + order +
            "\ntile labels: " + labels +
            "\nboxes hidden while running: " + boxes +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "instruments check failed: " + error }));"##,
    );
    wait_for_note(Duration::from_secs(10), "instruments report");
}

/// The airspace warning over the circle picture: with a made-up circling status and a
/// made-up warning shown (a title, a detail line, "+1 weitere" and the button, as a real
/// warning has them), the banner must cover none of the circle picture, the altitude and
/// wind tiles and the vario number. Reports `banner with circle: clear ja|nein`; `nein`
/// fails the run (see `smoke_report`). Everything it changed is put back at once, and the
/// next status sets the real state again.
fn check_banner_with_circle(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r##"(() => {
          const banner = $("warning");
          const texts = ["warning-title", "warning-detail", "warning-more"];
          const saved = {
            hidden: banner.hidden,
            className: banner.className,
            warning: document.body.classList.contains("warning"),
            texts: texts.map((id) => $(id).textContent),
            button: $("warning-acknowledge").hidden,
            thermal: lastThermal,
            radius: shownRadius,
            seen: { ...thermalSeen },
          };
          // 20 dots on a circle of 25 m, the lift strongest to the east.
          const dots = Array.from({ length: 20 }, (_, i) => {
            const angle = (i * 18 * Math.PI) / 180;
            return { eastM: 25 * Math.sin(angle), northM: 25 * Math.cos(angle),
              climbRateMps: 1 + Math.sin(angle) };
          });
          renderThermal({ view: { circling: true, headingDeg: 0, radiusM: 25, dots, ownEastM: 0,
            ownNorthM: -25, advice: "shift", shiftEastM: 8, shiftNorthM: 0, meanClimbMps: 1 },
            back: null, thermals: [] });
          // As `renderWarnings` shows a warning, with the room to scroll it needs.
          banner.hidden = false;
          banner.className = "";
          document.body.classList.add("warning");
          $("warning-title").textContent = "CTR München";
          $("warning-detail").textContent = "in 1,2 km · 300 m darunter";
          $("warning-more").textContent = "+1 weitere";
          $("warning-acknowledge").hidden = false;
          const rect = (element) => element.getBoundingClientRect();
          const meets = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
          const bannerRect = rect(banner);
          const parts = { circle: $("circle-view"), altitude: $("altitude").parentElement,
            wind: $("wind").parentElement, vario: $("climb") };
          const shown = tilesHiddenByCircle();
          const hit = Object.entries(parts)
            .filter(([, element]) => meets(bannerRect, rect(element)))
            .map(([name]) => name);
          const sizes = Object.entries(parts)
            .map(([name, element]) => name + " " + Math.round(rect(element).top) + "-" +
              Math.round(rect(element).bottom)).join(", ");
          // Put everything back.
          banner.hidden = saved.hidden;
          banner.className = saved.className;
          document.body.classList.toggle("warning", saved.warning);
          texts.forEach((id, i) => { $(id).textContent = saved.texts[i]; });
          $("warning-acknowledge").hidden = saved.button;
          renderThermal(saved.thermal);
          shownRadius = saved.radius;
          Object.assign(thermalSeen, saved.seen);
          window.__TAURI__.core.invoke("smoke_note", { text:
            "banner with circle: clear " + (shown && hit.length === 0 ? "ja" : "nein") +
            " | picture shown " + shown + " | covers " + (hit.join(", ") || "nothing") +
            " | banner " + Math.round(bannerRect.top) + "-" + Math.round(bannerRect.bottom) +
            " | " + sizes + " | window " + innerWidth + "×" + innerHeight +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })();"##,
    );
    wait_for_note(Duration::from_secs(10), "banner report");
}

/// The note of `check_hotspots` (with its lines `hotspots: …` and `hotspots shown: …`),
/// kept by `smoke_note` for `hotspots_missing` at the end; empty while none came.
static HOTSPOTS_NOTE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Set by `smoke_note` from the line `banner with circle: clear ja|nein`; the final
/// report fails unless it said `ja`.
static BANNER_CLEAR: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The note of `check_replay`, kept by `smoke_note` for `replay_failed` at the end; empty
/// while none came.
static REPLAY_NOTE: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// The checks of the line `replay: open ok | play FAIL (…) | …` that did not say `ok`;
/// `["the replay line"]` if there is no such line or it is empty.
fn replay_failed(text: &str) -> Vec<String> {
    let checks = text
        .lines()
        .find_map(|line| line.strip_prefix("replay: "))
        .map(str::trim)
        .unwrap_or_default();
    if checks.is_empty() {
        return vec!["the replay line".to_owned()];
    }
    checks
        .split(" | ")
        .filter(|check| !check.ends_with(" ok"))
        .map(str::to_owned)
        .collect()
}

/// `Some(true)` for `banner with circle: clear ja`, `Some(false)` for `… nein`, `None`
/// if the text has no such line.
fn banner_clear(text: &str) -> Option<bool> {
    text.lines()
        .find_map(|line| line.strip_prefix("banner with circle: clear "))
        .map(|rest| rest.starts_with("ja"))
}

/// Goes through "Einstellungen → Konto / Verbindungen" while the flight runs: the two
/// rows on top, the two cards, an address without a pairing ("nur Karten"), the lock of
/// the scan button during the flight, and an account code that arrives under
/// "Verbindungen" and belongs to "Konto". What it changed is put back.
fn check_settings(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const press = (selector) => document.querySelector(selector).click();
          const shown = (id) => $(id).offsetParent !== null;
          const invoke = window.__TAURI__.core.invoke;
          press("[data-page=settings]");
          await wait(300);
          const rows = [...document.querySelectorAll("#settings-home .zg-row-title")]
            .map((row) => row.textContent).join(", ");
          const groups = [...document.querySelectorAll("#settings-home .zg-group-title")]
            .map((title) => title.textContent).join(", ");
          const overviewFirst = $("settings-overview") === $("settings-home").firstElementChild;
          const homeOnlyRows = $("settings-home").querySelector("input, select, .button") === null;
          const rowIcons = [...document.querySelectorAll("#settings-home .zg-row")]
            .filter((row) => row.querySelector(".zg-row-icon svg") !== null).length;
          // Every row opens its subpage, and only that; "‹ Einstellungen" leads back.
          const SUBPAGES = {
            account: [],
            connections: [],
            vario: ["set-climb", "set-sink", "set-volume", "set-damping", "settings-message",
                    "tone-climb", "tone-sink", "reset-settings"],
            warning: ["warning-enabled", "warning-categories", "set-warn-horizontal", "set-warn-vertical",
                      "set-warn-lookahead", "set-warn-volume", "warning-message", "alert-near",
                      "alert-alarm", "reset-warning"],
            takeoff: ["set-tone-after-takeoff", "set-takeoff-speed", "set-glide-window",
                      "takeoff-message", "reset-takeoff"],
            assistant: ["set-assistant", "set-circle-hold", "set-thermal-return",
                        "assistant-message", "reset-assistant"],
            maps: ["offline-style", "map-look", "map-relief", "regions", "regions-none",
                   "regions-message", "set-map-style", "save-map-style", "maps-message"],
            thermal: ["set-thermal-season", "set-thermal-daytime", "set-thermal-opacity",
                      "thermal-size", "clear-thermal"],
            airspace: ["airspace-files", "airspace-countries", "update-airspaces",
                       "airspace-update-message", "airspace-none", "airspace-categories"],
            sensors: ["sensors", "log"],
          };
          const subpages = [];
          const moved = [];
          for (const [name, ids] of Object.entries(SUBPAGES)) {
            press("#settings-" + name);
            await wait(150);
            const open = [...document.querySelectorAll("#page-settings .subpage")]
              .filter((page) => !page.hidden).map((page) => page.id);
            const only = open.length === 1 && open[0] === "sub-" + name && $("settings-home").hidden;
            subpages.push(name + ":" + only + ":" + ($("sub-" + name)?.querySelector("h2")?.textContent ?? "?"));
            moved.push(name + ":" + ids.every((id) => $("sub-" + name)?.contains($(id))));
            document.querySelector("#sub-" + name + " .zg-back")?.click();
            await wait(100);
            if ($("settings-home").hidden) subpages.push(name + ": no way back");
          }
          // "Standardwerte" resets the values of its own page only.
          const change = async (id, value) => {
            $(id).value = value;
            $(id).dispatchEvent(new Event("change"));
            await wait(300);
          };
          await change("set-climb", "1");
          await change("set-takeoff-speed", "30");
          press("#reset-settings");
          await wait(500);
          const afterVario = await invoke("get_settings");
          $("reset-takeoff").click();
          await wait(500);
          const afterTakeoff = await invoke("get_settings");
          // "Thermikassistent": off and on again with its button, then a changed value and
          // "Standardwerte" there.
          press("#settings-assistant");
          await wait(150);
          press("#set-assistant");
          await wait(500);
          const assistantOff = (await invoke("get_settings")).assistantEnabled + " (" + $("set-assistant").textContent + ")";
          press("#set-assistant");
          await wait(500);
          const assistantOn = (await invoke("get_settings")).assistantEnabled + " (" + $("set-assistant").textContent + ")";
          await change("set-circle-hold", "60");
          await change("set-thermal-return", "10");
          const assistantChanged = await invoke("get_settings");
          press("#reset-assistant");
          await wait(500);
          const afterAssistant = await invoke("get_settings");
          press("#sub-assistant .zg-back");
          await wait(100);
          const resets = "assistant: off " + assistantOff + " -> on " + assistantOn +
            " | changed hold " + assistantChanged.circleViewHoldS + " s back " + assistantChanged.thermalReturnMin + " min" +
            " -> reset hold " + afterAssistant.circleViewHoldS + " s back " + afterAssistant.thermalReturnMin + " min" +
            " enabled " + afterAssistant.assistantEnabled + " shown " + $("set-circle-hold").value + "/" + $("set-thermal-return").value +
            "\nreset vario: climb " + afterVario.climbThresholdMps +
            " takeoff speed " + afterVario.takeoffSpeedKmh +
            "\nreset takeoff: takeoff speed " + afterTakeoff.takeoffSpeedKmh +
            " shown " + $("out-takeoff-speed").textContent;
          const primaries = Object.keys(SUBPAGES)
            .map((name) => name + ":" + $("sub-" + name).querySelectorAll(".primary").length).join(" ");
          press("#settings-connections");
          await wait(300);
          const cards = [...document.querySelectorAll("#sub-connections .zg-card")]
            .map((card) => card.querySelector(".zg-card-title").textContent + ": " +
                           card.querySelector(".zg-card-text").textContent).join(" | ");
          const movedConnections = ["set-map-source", "connect-map-source", "pair-base", "unpair-base",
                         "set-map-server", "connect-map-server"]
            .every((id) => $("sub-connections").contains($(id)));
          const oldScanGone = $("scan-map-source") === null;
          const sourceBefore = await invoke("get_map_source");
          const paired = await invoke("paired_base");
          const stateBefore = $("base-state").textContent;
          // An address and no pairing: maps only.
          let mapsOnly = "(skipped: paired or an address is set)";
          if (!paired && !sourceBefore) {
            press("#base-address-open");
            await wait(100);
            const fieldShown = shown("set-map-source");
            $("set-map-source").value = "192.0.2.1:8765";
            press("#connect-map-source");
            await wait(500);
            mapsOnly = $("base-state").textContent + " [" + $("base-state").dataset.state + "]" +
              " field shown: " + fieldShown;
            $("set-map-source").value = "";
            press("#connect-map-source");
            await wait(500);
          }
          const stateAfter = $("base-state").textContent;
          const lockedWhileRunning = $("toggle").textContent === "Stopp" ? $("pair-base").disabled : "not running";
          // A pairing code that arrives during the flight (the scanner of "Konto" is not
          // locked): refused with a sentence, Base is not asked.
          let pairWhileRunning = "not running";
          if ($("toggle").textContent === "Stopp") {
            await handleScanned({ kind: "pair", code: "zerogrid://pair?v=1&a=http://192.0.2.1:8765/&b=x&d=y&k=z", message: null });
            pairWhileRunning = $("pairing-message").textContent + " [paired: " +
              ((await invoke("paired_base")) !== null) + "]";
            $("pairing-message").textContent = "";
          }
          // A code for an account, scanned here, belongs to "Konto".
          handleScanned({ kind: "account", code: "zerogrid://invite?v=1&code=ABCDEFGHJKLM", message: null });
          await wait(300);
          const passedOn = !$("sub-account").hidden && $("sub-connections").hidden &&
            shown("account-code") && $("account-code").value === "zerogrid://invite?v=1&code=ABCDEFGHJKLM";
          $("account-code").value = "";
          // Something foreign: one sentence, nothing stored.
          handleScanned({ kind: null, code: null, message: "Das ist kein Code von ZeroGrid." });
          const refused = $("account-message").textContent;
          press("#sub-account .zg-back");
          await wait(200);
          const back = !$("settings-home").hidden && $("sub-account").hidden;
          invoke("smoke_note", { text:
            "settings rows: " + rows + " (first: " + overviewFirst + ")" +
            "\nsettings groups: " + groups +
            "\nsubpages: " + subpages.join(" ") +
            "\nmoved: " + moved.join(" ") +
            "\nhome has only rows: " + homeOnlyRows +
            "\nrow icons: " + rowIcons +
            "\n" + resets +
            "\nprimary buttons per subpage: " + primaries +
            "\nconnection cards: " + cards +
            "\nmoved to connections: " + movedConnections + ", old scan button gone: " + oldScanGone +
            "\nbase state: " + stateBefore + " -> maps only: " + mapsOnly + " -> " + stateAfter +
            "\nserver state: " + $("server-state").textContent +
            "\npair button locked while running: " + lockedWhileRunning +
            "\npair code while running: " + pairWhileRunning +
            "\naccount code passed on: " + passedOn +
            "\nforeign code: " + refused +
            "\nback to the overview: " + back +
            "\nrow values: " + [...document.querySelectorAll("#settings-home .zg-row-value")]
              .map((value) => value.textContent).join(" | ") +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "connections check failed: " + error +
                  "\nscript errors: " + JSON.stringify(window.scriptErrors) }));"##,
    );
    // The check itself takes well under 20 s on Linux; on the Mac in a 450 s run the report
    // came just after 20 s. The wait ends as soon as the report is there.
    if !wait_for_note(Duration::from_secs(60), "connections report") {
        eprintln!("smoke test: the connections report did not arrive");
    }
}

fn pair_code() -> Option<String> {
    std::env::var(PAIR_ENV_VAR)
        .ok()
        .filter(|code| !code.trim().is_empty())
}

/// Stops the flight, pairs with Base and sends the new flights, all through the real
/// buttons, and prints how many were sent and the status of each flight. The window
/// must keep the focus meanwhile: on the desktop losing it pauses the send.
fn pair_and_send(window: &tauri::WebviewWindow, code: &str) {
    NOTED.store(false, Ordering::Relaxed);
    let code = serde_json::to_string(code).unwrap_or_default();
    let script = r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const until = async (what, condition, seconds) => {
            for (let i = 0; i < seconds * 10; i++) {
              if (condition()) return;
              await wait(100);
            }
            throw new Error("timed out waiting for " + what);
          };
          const press = (selector) => document.querySelector(selector).click();
          // The flight first: sending is only possible while Sky is stopped.
          if ($("toggle").textContent === "Stopp") press("#toggle");
          await until("the stop", () => $("toggle").textContent === "Start" && !$("toggle").disabled, 15);
          press("[data-page=settings]");
          await wait(300);
          press("#settings-connections");
          await wait(300);
          // Another address than the one in the code, so that pairing is seen to replace it.
          if (!(await window.__TAURI__.core.invoke("get_map_source"))) {
            $("set-map-source").value = "192.0.2.1:8765";
            press("#connect-map-source");
            await wait(500);
          }
          const sourceBefore = await window.__TAURI__.core.invoke("get_map_source");
          // Instead of the camera: the button takes this code once.
          window.smokePairCode = CODE;
          press("#pair-base");
          // The button is locked until the pairing has ended.
          const isPaired = () => $("base-state").dataset.state === "on";
          await until("the pairing", () => isPaired() ||
            (!$("pair-base").disabled && $("pairing-message").textContent), 30);
          const paired = isPaired() ? $("base-state").textContent
                                    : "no: " + $("pairing-message").textContent;
          // One code for both: the address of the maps is the one in the code now.
          const sourceAfter = await window.__TAURI__.core.invoke("get_map_source");
          const stateAfter = $("base-state").textContent;
          press("[data-page=flights]");
          // Locked until the page has read the status of the flights.
          await until("the send button", () => !$("send-new").disabled, 10);
          const offered = $("send-new").textContent;
          let summary = null;
          const stopListening = await window.__TAURI__.event.listen("flight-send", ({ payload }) => {
            if (payload.summary) summary = payload.summary;
          });
          press("#send-new");
          await until("the end of the send", () => summary !== null, 60);
          stopListening();
          // The page shows the summary and the new status once it has read them.
          await until("the summary on the page", () => $("send-message").textContent !== "", 5);
          await wait(1000);
          const sent = summary.flights.filter((flight) => !flight.error &&
            (flight.status === "sent" || flight.status === "confirm_in_base")).length;
          const statuses = (await window.__TAURI__.core.invoke("flight_transfers"))
            .map((flight) => flight.file_name + "=" + flight.status).join(", ");
          const shown = [...document.querySelectorAll("#flights .flight-send-status")]
            .map((element) => element.textContent).join(", ");
          // "Verbindung aufheben" (two taps): the pairing goes, the address stays.
          press("[data-page=settings]");
          await wait(300);
          press("#settings-connections");
          await wait(300);
          press("#unpair-base");
          await wait(200);
          press("#unpair-base");
          await until("the end of the pairing", () => !isPaired(), 10);
          const sourceUnpaired = await window.__TAURI__.core.invoke("get_map_source");
          const stateUnpaired = $("base-state").textContent;
          window.__TAURI__.core.invoke("smoke_note", { text:
            "paired: " + paired +
            "\nmap source: " + JSON.stringify(sourceBefore) + " -> " + JSON.stringify(sourceAfter) +
              " (" + stateAfter + ")" +
            "\nunpaired: " + JSON.stringify(sourceUnpaired) + " (" + stateUnpaired + ")" +
            "\noffered: " + offered +
            "\nsent: " + sent +
            "\nsummary: " + JSON.stringify(summary) +
            "\nsend message: " + $("send-message").textContent +
            "\nflight status: " + statuses +
            "\nflight status shown: " + shown +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "pair and send failed: " + error +
                  "\nscript errors: " + JSON.stringify(window.scriptErrors) }));"##;
    let _ = window.eval(script.replace("CODE", &code));
    let started = std::time::Instant::now();
    while started.elapsed() < SEND_TIME {
        std::thread::sleep(Duration::from_millis(500));
        if NOTED.swap(false, Ordering::Relaxed) {
            return;
        }
    }
    eprintln!("smoke test: the pair and send report did not arrive");
}

/// `VARIO_SMOKE_ACCOUNT` as login and password.
fn account_login() -> Option<(String, String)> {
    let value = std::env::var(ACCOUNT_ENV_VAR).ok()?;
    let (login, password) = value.split_once(':')?;
    Some((login.to_owned(), password.to_owned()))
}

/// Waits until the page has noted what it did, at most `limit`.
fn wait_for_note(limit: Duration, what: &str) -> bool {
    let started = std::time::Instant::now();
    while started.elapsed() < limit {
        std::thread::sleep(Duration::from_millis(250));
        if NOTED.swap(false, Ordering::Relaxed) {
            return true;
        }
    }
    eprintln!("smoke test: {what} did not arrive");
    false
}

/// The flights of the smoke test's folder with the id of their entry at the server.
fn recordings(app: &AppHandle) -> Vec<(String, String)> {
    let Some(dir) = crate::flights_dir(app) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            // Not the hidden file of a running session.
            if name.starts_with('.') {
                return None;
            }
            let bytes = std::fs::read(entry.path()).ok()?;
            let id = core_transfer::recording_id(&core_transfer::wire::sha256(&bytes));
            Some((name, id.to_string()))
        })
        .collect()
}

/// Whether the server holds the entries with these ids as deleted, read with the
/// access of the smoke test's own sign-in. Never prints the access.
fn deleted_at_server(app: &AppHandle, ids: &[String]) -> Result<Vec<bool>, String> {
    let dir = app
        .state::<crate::sync::AccountSync>()
        .dir()
        .ok_or("no sync folder")?
        .to_path_buf();
    let text = std::fs::read_to_string(dir.join("account.json")).map_err(|e| e.to_string())?;
    let account: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let (Some(server), Some(token)) = (account["server"].as_str(), account["token"].as_str())
    else {
        return Err("not signed in".to_owned());
    };
    let client =
        core_sync::sync_client::SyncClient::new(server, token).map_err(|e| e.to_string())?;
    let changes = client.changes(0).map_err(|e| e.to_string())?;
    Ok(ids
        .iter()
        .map(|id| {
            changes
                .items
                .iter()
                .any(|item| item.item.id.to_string() == *id && item.item.deleted)
        })
        .collect())
}

/// The recordings of the account at `server`, read through a device of its own that
/// goes again. Never prints the password or the access.
fn recordings_at_server(server: &str, login: &str, password: &str) -> Result<usize, String> {
    use core_sync::wire::{AppKind, Login, NewDevice};

    let address = core_sync::text::normalize_address(server).ok_or("no address")?;
    let password = core_sync::text::normalize_password(password).ok_or("no password")?;
    let client = core_sync::client::AccountClient::new(&address).map_err(|e| e.to_string())?;
    let session = client
        .login(&Login {
            login: login.to_owned(),
            password,
            device: NewDevice {
                name: "smoke check".into(),
                app: AppKind::Base,
            },
        })
        .map_err(|e| e.to_string())?;
    let changes = core_sync::sync_client::SyncClient::new(&address, &session.token)
        .and_then(|sync| sync.changes(0));
    let _ = client.remove_device(&session.token, session.device.id);
    let changes = changes.map_err(|e| e.to_string())?;
    Ok(changes
        .items
        .iter()
        .filter(|item| item.item.kind == core_sync::items::KIND_RECORDING)
        .count())
}

/// Signs in through the section "Konto" and reloads the page while the question about
/// the flights is open, as if the app ended there: at its next start Sky must sign out
/// before any round, and nothing may be at the server.
fn claim_question_left_open(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    server: &str,
    login: &str,
    password: &str,
) {
    NOTED.store(false, Ordering::Relaxed);
    let script = r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const until = async (what, condition, seconds) => {
            for (let i = 0; i < seconds * 10; i++) {
              if (condition()) return;
              await wait(100);
            }
            throw new Error("timed out waiting for " + what);
          };
          const press = (selector) => document.querySelector(selector).click();
          if ($("toggle").textContent === "Stopp") press("#toggle");
          await until("the stop", () => $("toggle").textContent === "Start" && !$("toggle").disabled, 15);
          press("[data-page=settings]");
          await wait(300);
          $("set-map-server").value = SERVER;
          press("#connect-map-server");
          await until("the section Konto", () => !$("account").hidden, 20);
          $("account-login").value = LOGIN;
          $("account-password").value = PASSWORD;
          press("#account-sign-in");
          await until("the question", () => !$("account-question").hidden, 20);
          await window.__TAURI__.core.invoke("smoke_note", { text: "claim question open: " +
            $("account-question-text").textContent });
          await wait(300);
          location.reload();
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "claim question failed: " + error +
                  "\naccount message: " + $("account-message").textContent }));"##;
    let quoted = |text: &str| serde_json::to_string(text).unwrap_or_default();
    let _ = window.eval(
        script
            .replace("SERVER", &quoted(server))
            .replace("LOGIN", &quoted(login))
            .replace("PASSWORD", &quoted(password)),
    );
    if !wait_for_note(ACCOUNT_TIME, "the claim question") {
        return;
    }
    // The page loads anew and runs its start.
    std::thread::sleep(Duration::from_secs(3));
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          for (let i = 0; i < 200 && ($("account").hidden || $("account-signed-out").hidden); i++) {
            await wait(100);
          }
          await wait(1000);
          window.__TAURI__.core.invoke("smoke_note", { text:
            "after the restart: signed in " + !$("account-signed-in").hidden +
            ", sign-in form shown " + !$("account-signed-out").hidden +
            ", question shown " + !$("account-question").hidden +
            ", mark left " + (localStorage.getItem("sky.accountClaimOpen") !== null) +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })();"##,
    );
    if !wait_for_note(ACCOUNT_TIME, "the state after the restart") {
        return;
    }
    let account_file = app
        .state::<crate::sync::AccountSync>()
        .dir()
        .is_some_and(|dir| dir.join("account.json").exists());
    println!("after the restart: account on the device {account_file}");
    match recordings_at_server(server, login, password) {
        Ok(count) => println!("after the restart: recordings at the server {count}"),
        Err(error) => println!("after the restart: server could not be read: {error}"),
    }
}

/// Signs in through the section "Konto", deletes the recorded flight through the list
/// and checks the server, then presses "Start" during a round. See `ACCOUNT_ENV_VAR`.
fn account_round_trip(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    server: &str,
    login: &str,
    password: &str,
) {
    claim_question_left_open(app, window, server, login, password);
    NOTED.store(false, Ordering::Relaxed);
    let script = r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const until = async (what, condition, seconds) => {
            for (let i = 0; i < seconds * 10; i++) {
              if (condition()) return;
              await wait(100);
            }
            throw new Error("timed out waiting for " + what);
          };
          const press = (selector) => document.querySelector(selector).click();
          // Rounds only while Sky is stopped.
          if ($("toggle").textContent === "Stopp") press("#toggle");
          await until("the stop", () => $("toggle").textContent === "Start" && !$("toggle").disabled, 15);
          press("[data-page=settings]");
          await wait(300);
          $("set-map-server").value = SERVER;
          press("#connect-map-server");
          await until("the section Konto", () => !$("account").hidden, 20);
          const accountShown = !$("account-signed-out").hidden;
          $("account-login").value = LOGIN;
          $("account-password").value = PASSWORD;
          press("#account-sign-in");
          const answered = () => $("account-message").textContent !== "" &&
            $("account-message").textContent !== "Einen Moment …";
          await until("the question", () => !$("account-question").hidden || answered() ||
            !$("account-signed-in").hidden, 20);
          const question = $("account-question").hidden
            ? "(none) " + $("account-message").textContent
            : $("account-question-text").textContent + " [" + $("account-question-yes").textContent +
              "/" + $("account-question-no").textContent + "]";
          if (!$("account-question").hidden) press("#account-question-yes");
          await until("the first round", () => !$("account-signed-in").hidden &&
            $("account-status").textContent.startsWith("✓"), 30);
          const passwordLeft = $("account-password").value !== "";
          const marks = async () => {
            press("[data-page=flights]");
            await wait(300);
            await until("the flight list", () => document.querySelectorAll("#flights .flight").length > 0 ||
              $("flights-message").textContent !== "", 10);
            await wait(500);
            return [...document.querySelectorAll("#flights .flight")].map((flight) =>
              flight.dataset.fileName + "=" + (flight.querySelector(".flight-sync")?.textContent ?? "(no mark)"))
              .join(", ");
          };
          window.smokeMarks = marks;
          const before = await marks();
          const state = $("account-name").textContent + " · " + $("account-status").textContent +
            ($("account-waiting").textContent ? " · " + $("account-waiting").textContent : "");
          window.__TAURI__.core.invoke("smoke_note", { text:
            "account: section shown " + accountShown +
            "\naccount question: " + question +
            "\naccount state: " + state +
            "\npassword left in its field: " + passwordLeft +
            "\nflight marks: " + before +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "account failed: " + error +
                  "\naccount message: " + $("account-message").textContent +
                  "\nscript errors: " + JSON.stringify(window.scriptErrors) }));"##;
    let quoted = |text: &str| serde_json::to_string(text).unwrap_or_default();
    let _ = window.eval(
        script
            .replace("SERVER", &quoted(server))
            .replace("LOGIN", &quoted(login))
            .replace("PASSWORD", &quoted(password)),
    );
    if !wait_for_note(ACCOUNT_TIME, "the account report") {
        return;
    }
    // Now that the flight is stopped and saved: the ids of the flights.
    let recorded = recordings(app);
    NOTED.store(false, Ordering::Relaxed);
    let script = r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const until = async (what, condition, seconds) => {
            for (let i = 0; i < seconds * 10; i++) {
              if (condition()) return;
              await wait(100);
            }
            throw new Error("timed out waiting for " + what);
          };
          // Delete the recorded flight through the list: two taps.
          const flight = [...document.querySelectorAll("#flights .flight")]
            .find((element) => element.querySelector(".flight-sync[data-state=synced]"));
          if (!flight) throw new Error("no synchronised flight to delete");
          const name = flight.dataset.fileName;
          const remove = [...flight.querySelectorAll(".button")].find((b) => b.textContent === "Löschen");
          let rounds = 0;
          const stopListening = await window.__TAURI__.event.listen("account-sync", () => rounds++);
          remove.click();
          await wait(200);
          const hint = flight.querySelector(".flight-delete-hint");
          const deleteHint = hint.hidden ? "(hidden)" : hint.textContent;
          remove.click();
          await until("the round after deleting", () => rounds > 0 &&
            !document.querySelector("#flights [data-file-name='" + name + "']"), 30);
          stopListening();
          await wait(500);
          const after = await window.smokeMarks();
          window.__TAURI__.core.invoke("smoke_note", { text:
            "delete hint: " + deleteHint +
            "\ndeleted flight: " + name +
            "\nflight marks after deleting: " + (after || "(none) " + $("flights-message").textContent) +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "deleting failed: " + error +
                  "\nscript errors: " + JSON.stringify(window.scriptErrors) }));"##;
    let _ = window.eval(script);
    if !wait_for_note(ACCOUNT_TIME, "the report of the deletion") {
        return;
    }
    // The flights that went: is their entry deleted at the server?
    let now = recordings(app);
    let gone: Vec<&(String, String)> = recorded
        .iter()
        .filter(|(name, _)| !now.iter().any(|(left, _)| left == name))
        .collect();
    let ids: Vec<String> = gone.iter().map(|(_, id)| id.clone()).collect();
    match deleted_at_server(app, &ids) {
        Ok(deleted) => {
            for ((name, _), deleted) in gone.iter().zip(deleted) {
                println!("server entry of {name}: deleted {deleted}");
            }
            if gone.is_empty() {
                println!("server entry: no flight was deleted");
            }
        }
        Err(error) => println!("server entry: could not be read: {error}"),
    }
    start_during_a_round(app, window);
}

/// Presses "Jetzt abgleichen" and at once "Start": Sky must start at once, the round
/// must end by itself, and no half file may stay in the flights folder.
fn start_during_a_round(app: &AppHandle, window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const until = async (what, condition, seconds) => {
            for (let i = 0; i < seconds * 10; i++) {
              if (condition()) return;
              await wait(100);
            }
            throw new Error("timed out waiting for " + what);
          };
          const press = (selector) => document.querySelector(selector).click();
          press("[data-page=settings]");
          await wait(300);
          let ended = null;
          const stopListening = await window.__TAURI__.event.listen("account-sync",
            ({ payload }) => { ended = payload; });
          press("#account-sync-now");
          const pending = $("account-status").textContent;
          const began = performance.now();
          press("[data-page=instruments]");
          press("#toggle");
          await until("the start", () => $("toggle").textContent === "Stopp", 15);
          const startedMs = Math.round(performance.now() - began);
          await until("the end of the round", () => ended !== null, 15);
          stopListening();
          window.__TAURI__.core.invoke("smoke_note", { text:
            "start during a round: status when Start was pressed: " + pending +
            ", running after " + startedMs + " ms" +
            "\nround ended: running " + ended.running + ", problem " + ended.problem +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "start during a round failed: " + error }));"##,
    );
    if !wait_for_note(
        Duration::from_secs(40),
        "the report of the start during a round",
    ) {
        return;
    }
    let half: Vec<String> = crate::flights_dir(app)
        .and_then(|dir| std::fs::read_dir(dir).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.ends_with(".part"))
        .collect();
    println!("half files in the flights folder: {half:?}");
}

fn env_address(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|address| !address.is_empty())
}

/// Goes through the settings like a person: enters the address into the field
/// `set-<field>`, presses `connect-<field>`, presses the first "Laden" or
/// "Aktualisieren" button and waits until the page says how it ended.
fn download_region(window: &tauri::WebviewWindow, field: &str, address: &str) {
    // The download reports its end as an event; listen to it here in Rust.
    let ended = listen_for_download_end(window);
    let _ = window.eval(
        "document.querySelector('[data-page=settings]').click(); \
         document.getElementById('settings-maps')?.click();",
    );
    std::thread::sleep(Duration::from_secs(1));
    let address = serde_json::to_string(address).unwrap_or_default();
    let _ = window.eval(format!(
        "document.getElementById('set-{field}').value = {address}; \
         document.getElementById('connect-{field}').click();"
    ));
    std::thread::sleep(Duration::from_secs(3));
    let _ = window.eval(
        "const load = [...document.querySelectorAll('#regions .button')] \
           .find((b) => b.textContent === 'Laden' || b.textContent === 'Aktualisieren'); \
         load?.closest('.zg-list-row').querySelector('.zg-list-head').click(); \
         load?.click()",
    );
    wait_for_download_end(&ended);
}

/// Listens for the end of a region download; the flag is set once it came.
fn listen_for_download_end(window: &tauri::WebviewWindow) -> Arc<AtomicBool> {
    let ended = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&ended);
    window.listen_any(crate::share::DOWNLOAD_EVENT, move |event| {
        if !event.payload().contains("\"state\":\"running\"") {
            println!("region download: {}", event.payload());
            flag.store(true, Ordering::SeqCst);
        }
    });
    ended
}

/// Waits for the end of a download, then gives the page a moment to show it.
fn wait_for_download_end(ended: &AtomicBool) {
    let started = std::time::Instant::now();
    while started.elapsed() < DOWNLOAD_TIME {
        std::thread::sleep(Duration::from_millis(500));
        if ended.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_secs(2));
            return;
        }
    }
    eprintln!("smoke test: the region download did not end in time");
}

/// Away from home: enters `base` (not reachable) and `server` like a person, prints
/// the list, opens the settings again and tells whether the offers stayed listed the
/// whole time, presses "Laden" and prints the row right after the click, then waits
/// for the download to end.
fn away_from_home(window: &tauri::WebviewWindow, base: &str, server: &str) {
    let ended = listen_for_download_end(window);
    NOTED.store(false, Ordering::Relaxed);
    let script = r##"(async () => {
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          const until = async (what, condition, seconds) => {
            for (let i = 0; i < seconds * 10; i++) {
              if (condition()) return;
              await wait(100);
            }
            throw new Error("timed out waiting for " + what);
          };
          const press = (selector) => document.querySelector(selector).click();
          const rows = () => [...document.querySelectorAll("#regions .region")]
            .map((element) => element.innerText.replace(/\s+/g, " ").trim()).join(" | ");
          const loadButtons = () => [...document.querySelectorAll("#regions .button")]
            .filter((button) => button.textContent === "Laden");
          const searching = () => $("regions-message").textContent.startsWith("Suche");
          press("[data-page=settings]");
          press("#settings-maps");
          await wait(500);
          $("set-map-source").value = BASE;
          press("#connect-map-source");
          await wait(300);
          await until("the Base search", () => !searching(), 15);
          $("set-map-server").value = SERVER;
          press("#connect-map-server");
          await wait(300);
          await until("an offer", () => loadButtons().length > 0 && !searching(), 15);
          const before = rows();
          const messageBefore = $("regions-message").textContent;
          const serverMessage = $("server-message").hidden ? "(hidden)" : $("server-message").textContent;
          // Open the settings again: that refreshes the list. Count the offers on
          // every change of the list meanwhile.
          let changes = 0;
          let fewest = loadButtons().length;
          const observer = new MutationObserver(() => {
            changes++;
            fewest = Math.min(fewest, loadButtons().length);
          });
          observer.observe($("regions"), { childList: true });
          press("[data-page=map]");
          await wait(300);
          press("[data-page=settings]");
          press("#settings-maps");
          await wait(100);
          await until("the refresh", () => changes > 0 && !searching(), 15);
          observer.disconnect();
          const after = rows();
          // "Laden": the row must answer at once, before the catalogs are read again.
          loadButtons()[0].click();
          const atClick = rows();
          window.__TAURI__.core.invoke("smoke_note", { text:
            "away from home: base field " + $("set-map-source").value +
            ", server field " + $("set-map-server").value +
            "\nregions before loading: " + before +
            "\nregions message: " + messageBefore +
            "\nserver message: " + serverMessage +
            "\nrefresh: list changes " + changes + ", fewest offers listed " + fewest +
            "\nregions after refresh: " + after +
            "\nregions right after Laden: " + atClick +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "away from home failed: " + error +
                  "\nscript errors: " + JSON.stringify(window.scriptErrors) }));"##;
    let base = serde_json::to_string(base).unwrap_or_default();
    let server = serde_json::to_string(server).unwrap_or_default();
    let _ = window.eval(script.replace("BASE", &base).replace("SERVER", &server));
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_secs(40) && !NOTED.swap(false, Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(250));
    }
    wait_for_download_end(&ended);
}

/// Prints the region list as Rust gives it (with both catalogs) and as the page shows
/// it, with the hint about the server.
fn report_regions(window: &tauri::WebviewWindow) {
    NOTED.store(false, Ordering::Relaxed);
    let _ = window.eval(
        r##"(async () => {
          const list = await window.__TAURI__.core.invoke("map_regions", { catalog: true });
          document.querySelector("[data-page=settings]").click();
          document.getElementById("settings-maps")?.click();
          const wait = (ms) => new Promise((done) => setTimeout(done, ms));
          await wait(1500);
          // Each row: its one mark and the actions it opens. Then "Ausblenden" and back.
          const described = () => [...document.querySelectorAll("#regions .region")].map((row) =>
            row.querySelector(".zg-list-title").textContent +
            " [" + (row.querySelector(".zg-list-mark")?.textContent ?? "no mark") + "] " +
            [...row.querySelectorAll(".zg-list-actions .button")].map((b) => b.textContent).join("/")).join(" | ");
          const rowsBefore = described();
          const action = (label) => [...document.querySelectorAll("#regions .zg-list-actions .button")]
            .find((b) => b.textContent === label);
          let hiding = "(no installed region)";
          if (action("Ausblenden")) {
            action("Ausblenden").closest(".zg-list-row").querySelector(".zg-list-head").click();
            action("Ausblenden").click();
            await wait(2500);
            hiding = described();
            action("Einblenden")?.click();
            await wait(2500);
            hiding += " -> " + described();
          }
          window.__TAURI__.core.invoke("smoke_note", { text:
            "region rows: " + rowsBefore +
            "\nhidden and back: " + hiding +
            "\nserver field: " + $("set-map-server").value +
            "\nregion list: source=" + JSON.stringify(list.source) +
            " catalogError=" + JSON.stringify(list.catalogError) +
            " serverSource=" + JSON.stringify(list.serverSource) +
            " serverError=" + JSON.stringify(list.serverError) +
            "\nregions: " + list.regions.map((r) => r.id + "=" + r.state +
              (r.installedVersion ? "@" + r.installedVersion : "")).join(", ") +
            "\nregions shown: " + [...document.querySelectorAll("#regions .region")]
              .map((element) => element.innerText.replace(/\s+/g, " ").trim()).join(" | ") +
            "\nregions message: " + $("regions-message").textContent +
            "\nserver message: " + ($("server-message").hidden ? "(hidden)" : $("server-message").textContent) +
            "\nscript errors: " + JSON.stringify(window.scriptErrors) });
        })().catch((error) => window.__TAURI__.core.invoke("smoke_note",
          { text: "region report failed: " + error }));"##,
    );
    let started = std::time::Instant::now();
    while started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(250));
        if NOTED.swap(false, Ordering::Relaxed) {
            return;
        }
    }
    eprintln!("smoke test: the region report did not arrive");
}

/// Called by the page at the end of the smoke test with its visible text.
#[tauri::command]
pub fn smoke_report(app: AppHandle, text: String) {
    if enabled() {
        println!("--- page content ---\n{text}");
        println!(
            "offline map tiles served: {}",
            crate::maps::TILES_SERVED.load(std::sync::atomic::Ordering::Relaxed)
        );
        println!("--- end ---");
        let missing = thermal_missing(&text, run_time().as_secs());
        let banner_clear = BANNER_CLEAR.load(Ordering::Relaxed);
        if !missing.is_empty() {
            eprintln!(
                "smoke test: the thermal assistant did not show: {}",
                missing.join(", ")
            );
        }
        let replay = if replay_files().is_some() {
            REPLAY_NOTE
                .lock()
                .map(|note| replay_failed(&note))
                .unwrap_or_else(|_| vec!["the replay line".to_owned()])
        } else {
            Vec::new()
        };
        if !replay.is_empty() {
            eprintln!("smoke test: the 3D replay failed: {}", replay.join(", "));
        }
        let hotspots = HOTSPOTS_NOTE
            .lock()
            .map(|note| hotspots_missing(&note, run_time().as_secs()))
            .unwrap_or_else(|_| vec!["the hotspots line".to_owned()]);
        if !hotspots.is_empty() {
            eprintln!(
                "smoke test: the thermal points lacked: {}",
                hotspots.join(", ")
            );
        }
        if !banner_clear {
            eprintln!(
                "smoke test: the warning banner and the circle picture overlap (or were not checked)"
            );
        }
        finish(
            &app,
            if missing.is_empty() && hotspots.is_empty() && banner_clear && replay.is_empty() {
                0
            } else {
                1
            },
        );
    }
}

/// From this many seconds of simulated flight on, the first thermal of the desktop flight
/// (`sim::long_flight`, circling from 50 s on) must have shown the circle picture, a shift
/// and the hidden tiles.
const THERMAL_SHOWN_FROM_S: u64 = 150;
/// From this many seconds on, the picture must also have been held after the circling
/// (which ends at 250 s), the tiles must have come back after the hold, the way back to
/// the thermal shown and the thermal put on the map.
const THERMAL_LEFT_FROM_S: u64 = 300;

/// What the `thermal:` line of the final report lacks for a run of `run_s` seconds; empty
/// if nothing is missing. The line reads `thermal: view ja | shift nein | … | map points 1`.
fn thermal_missing(report: &str, run_s: u64) -> Vec<String> {
    if run_s < THERMAL_SHOWN_FROM_S {
        return Vec::new();
    }
    let Some(line) = report
        .lines()
        .find_map(|line| line.strip_prefix("thermal: "))
    else {
        return vec!["the thermal line".to_owned()];
    };
    // Each part is a name and a value after its last space, e.g. "tiles hidden ja".
    let value = |name: &str| {
        line.split(" | ")
            .filter_map(|part| part.rsplit_once(' '))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value)
    };
    let mut wanted = vec!["view", "shift", "tiles hidden"];
    if run_s >= THERMAL_LEFT_FROM_S {
        wanted.extend(["hold", "tiles back", "back"]);
    }
    let mut missing: Vec<String> = wanted
        .into_iter()
        .filter(|name| value(name) != Some("ja"))
        .map(str::to_owned)
        .collect();
    let points = value("map points").and_then(|count| count.parse::<u32>().ok());
    if run_s >= THERMAL_LEFT_FROM_S && points.unwrap_or(0) < 1 {
        missing.push("map points".to_owned());
    }
    missing
}

/// From this many seconds on, the thermal points must have been fetched on the ground
/// (one to three requests, at least the three test points stored), switching them off
/// must have cleared them, and the weak point and the one at the own thermal must never
/// have been chosen.
const HOTSPOTS_STOCKED_FROM_S: u64 = 150;
/// From this many seconds on, after the first thermal (it ends at 250 s), a point must
/// also have been shown in the assist row, with "⇄", a tap must have led on to the
/// landing point and back, and the map must have shown the markers and the ring.
const HOTSPOTS_SHOWN_FROM_S: u64 = 300;
/// At least this many points in stock: the three test points (`SMOKE_POINTS`).
const HOTSPOTS_MIN_STOCK: u32 = 3;
/// Requests to the test fetcher: at least the one around the launch, and few, as one
/// around the launch covers the whole flight.
const HOTSPOTS_REQUESTS: std::ops::RangeInclusive<u32> = 1..=3;

/// What the lines `hotspots: …`, `hotspots shown: …` and `hotspots shown before a
/// thermal: …` of the self-test lack for a run of `run_s` seconds; empty if nothing is
/// missing. The first reads `hotspots: stock 3 | requests 1 | next ja | … | off clears
/// ja`, the other two name every test point the engine chose during the flight after and
/// before the first noted thermal (`reachable`, …, or `none`).
fn hotspots_missing(report: &str, run_s: u64) -> Vec<String> {
    if run_s < HOTSPOTS_STOCKED_FROM_S {
        return Vec::new();
    }
    let line = |prefix: &str| report.lines().find_map(|line| line.strip_prefix(prefix));
    let Some(counts) = line("hotspots: ") else {
        return vec!["the hotspots line".to_owned()];
    };
    // Each part is a name and a value after its last space, e.g. "map markers 3".
    let value = |name: &str| {
        counts
            .split(" | ")
            .filter_map(|part| part.rsplit_once(' '))
            .find(|(key, _)| *key == name)
            .map(|(_, value)| value)
    };
    let number = |name: &str| value(name).and_then(|count| count.parse::<u32>().ok());
    let mut missing = Vec::new();
    if number("stock").is_none_or(|stock| stock < HOTSPOTS_MIN_STOCK) {
        missing.push("stock".to_owned());
    }
    if !number("requests").is_some_and(|requests| HOTSPOTS_REQUESTS.contains(&requests)) {
        missing.push("requests".to_owned());
    }
    let mut wanted = vec!["off clears"];
    if run_s >= HOTSPOTS_SHOWN_FROM_S {
        wanted.extend(["next", "cycle", "picked landing"]);
    }
    for name in wanted {
        if value(name) != Some("ja") {
            missing.push(name.to_owned());
        }
    }
    if run_s >= HOTSPOTS_SHOWN_FROM_S {
        if number("map markers").unwrap_or(0) < 1 {
            missing.push("map markers".to_owned());
        }
        if value("chosen ring") != Some("ja") {
            missing.push("chosen ring".to_owned());
        }
    }
    // Once a thermal is noted, only the reachable point may be chosen. Before that the
    // point at the first thermal is a fair choice (the glider has not circled there yet),
    // but never the weak one, nor a place that is no test point.
    let shown = [
        (
            "hotspots shown: ",
            "the shown points",
            "never shown",
            &["reachable", "none"][..],
        ),
        (
            "hotspots shown before a thermal: ",
            "the points shown before a thermal",
            "never shown before a thermal",
            &["reachable", "own thermal", "none"][..],
        ),
    ];
    for (prefix, absent, refused, allowed) in shown {
        match line(prefix) {
            None => missing.push(absent.to_owned()),
            Some(names) => missing.extend(
                names
                    .split(", ")
                    .filter(|name| !allowed.contains(name))
                    .map(|name| format!("{refused}: {name}")),
            ),
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEEN_ALL: &str = "flight phase: airborne\nthermal: view ja | shift ja | hold ja | back ja | \
                            tiles hidden ja | tiles back ja | map points 1 | circle svg dots 20\n";

    #[test]
    fn a_short_run_needs_no_thermal() {
        assert!(thermal_missing("no such line", 14).is_empty());
    }

    #[test]
    fn a_run_that_saw_everything_passes() {
        assert!(thermal_missing(SEEN_ALL, 150).is_empty());
        assert!(thermal_missing(SEEN_ALL, 450).is_empty());
    }

    #[test]
    fn what_was_not_seen_is_named() {
        let report = "thermal: view ja | shift nein | hold nein | back ja | tiles hidden nein | \
                      tiles back nein | map points 0 | circle svg dots 0";
        assert_eq!(thermal_missing(report, 150), ["shift", "tiles hidden"]);
        assert_eq!(
            thermal_missing(report, 300),
            ["shift", "tiles hidden", "hold", "tiles back", "map points"]
        );
        assert_eq!(thermal_missing("", 150), ["the thermal line"]);
    }

    const HOTSPOTS_ALL: &str = "hotspots switched on: false -> true\n\
        hotspots: stock 3 | requests 1 | next ja | cycle ja | picked landing ja | \
        map markers 3 | chosen ring ja | off clears ja\nhotspots shown: reachable\n\
        hotspots shown before a thermal: own thermal\n";

    #[test]
    fn a_short_run_needs_no_thermal_points() {
        assert!(hotspots_missing("no such line", 14).is_empty());
        assert!(hotspots_missing("no such line", 149).is_empty());
    }

    #[test]
    fn a_run_that_saw_all_thermal_points_passes() {
        assert!(hotspots_missing(HOTSPOTS_ALL, 150).is_empty());
        assert!(hotspots_missing(HOTSPOTS_ALL, 300).is_empty());
        assert!(hotspots_missing(HOTSPOTS_ALL, 450).is_empty());
    }

    #[test]
    fn a_short_run_checks_only_the_stock_the_requests_and_switching_off() {
        // At 150 s the glider still circles in the first thermal: no point can be shown.
        let report = "hotspots: stock 3 | requests 1 | next nein | cycle nein | \
                      picked landing nein | map markers 0 | chosen ring nein | off clears ja\n\
                      hotspots shown: none\nhotspots shown before a thermal: none";
        assert!(hotspots_missing(report, 150).is_empty());
        assert_eq!(
            hotspots_missing(report, 300),
            [
                "next",
                "cycle",
                "picked landing",
                "map markers",
                "chosen ring"
            ]
        );
    }

    #[test]
    fn what_the_thermal_points_lacked_is_named() {
        let report = "hotspots: stock 2 | requests 4 | next ja | cycle ja | picked landing ja | \
                      map markers 3 | chosen ring ja | off clears nein\n\
                      hotspots shown: reachable, weak, own thermal\n\
                      hotspots shown before a thermal: reachable, own thermal, weak, unknown";
        assert_eq!(
            hotspots_missing(report, 150),
            [
                "stock",
                "requests",
                "off clears",
                "never shown: weak",
                "never shown: own thermal",
                "never shown before a thermal: weak",
                "never shown before a thermal: unknown"
            ]
        );
        let none = HOTSPOTS_ALL.replace("requests 1", "requests 0");
        assert_eq!(hotspots_missing(&none, 150), ["requests"]);
        assert_eq!(hotspots_missing("", 150), ["the hotspots line"]);
        let unshown = HOTSPOTS_ALL.replace("hotspots shown: reachable\n", "");
        assert_eq!(hotspots_missing(&unshown, 150), ["the shown points"]);
        let unshown = HOTSPOTS_ALL.replace("hotspots shown before a thermal: own thermal\n", "");
        assert_eq!(
            hotspots_missing(&unshown, 150),
            ["the points shown before a thermal"]
        );
    }

    #[test]
    fn the_replay_line_is_read() {
        let note = "replay: open ok | play ok | pause ok | still ok | drag ok | follow ok | \
                    dark ok | live ok | close ok | start ok | errors ok";
        assert!(replay_failed(note).is_empty());
        let note = "something before\nreplay: open ok | play FAIL (0 -> 0) | still FAIL (3 renders) | \
                    errors ok\nscript errors: []";
        assert_eq!(
            replay_failed(note),
            ["play FAIL (0 -> 0)", "still FAIL (3 renders)"]
        );
        assert_eq!(replay_failed(""), ["the replay line"]);
        assert_eq!(replay_failed("replay: "), ["the replay line"]);
    }

    #[test]
    fn the_banner_line_is_read() {
        let note =
            "banner with circle: clear ja | picture shown true | covers nothing\nscript errors: []";
        assert_eq!(banner_clear(note), Some(true));
        assert_eq!(
            banner_clear("banner with circle: clear nein | covers wind"),
            Some(false)
        );
        assert_eq!(banner_clear("assist now: empty"), None);
    }
}
