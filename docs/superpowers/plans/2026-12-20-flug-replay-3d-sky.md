# 3D-Replay in ZeroGrid Sky (Etappe 2) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A saved flight can be replayed in 3D over the terrain in ZeroGrid Sky, with the same core as in Base.

**Architecture:** Sky gets a byte-identical copy of `ui-shared/replay/*.js` under `apps/sky/ui/replay/` (Sky has no build step); a test fails when the copy differs. A new Rust function gives the points of a saved flight with time and ground elevation. `app.js`/`map.js` add a button „3D“ to the bar of a saved flight and a replay bar for the thumb; the core is loaded with `import()` on first use.

**Tech Stack:** Rust (`vario-engine`, `flight-core`, `core-maps`, Tauri), plain JavaScript without a build step, MapLibre GL JS 5.24 (vendored), Node tests, Sky's desktop smoke test (`VARIO_SMOKE_TEST`).

**Spec:** `docs/superpowers/specs/2026-12-19-flug-replay-3d-design.md` (sections „Aufteilung“, „Daten“, „Sky“, „Sparsamkeit und Tempo“, „Prüfen“). Stage 1 is in `main` (PR #58); read `docs/BASE.md`, section „3D-Replay“, for what the user sees there.

## Global Constraints

- One source of the core: `ui-shared/replay/replay-core.js` and `replay-view.js`. Never edit the copies in `apps/sky/ui/replay/`; change the source and copy. No Sky-only branch in the core.
- The core imports nothing and uses only what MapLibre 5.24 **and** 6.18 have. Base must keep working: after every change to the core run `node --test apps/base/ui/tests/*.test.mjs` and `(cd apps/base/ui && pnpm build)`.
- Sky's UI is plain JavaScript in classic scripts (`SkyLogic`, `FlightMap`, `app.js`); no bundler, no new dependency, no TypeScript.
- Replay rules as in Base, from the core: speeds 1, 5, 10, 30, 60, 120 (default 10), camera „Verfolgen“ / „Frei“, start pitch 70°, max pitch 85°, terrain exaggeration 1.
- Look as decided by the user on 2026-12-20: the flown line in the air is the strong one (the core draws it); the flight's line on the ground is quiet during the replay: same colour, about 60 % of its width, opacity 0.6.
- The replay exists only for saved flights and never while the vario runs (`running` in `app.js`).
- Nothing is loaded from the network. Nothing is drawn while the replay stands still.
- After closing, the map is as before: style, terrain off, pitch 0, bearing 0, rotation by gesture off again, view of the saved flight.
- UI texts in German, code and comments in English, as in the files around.
- Never use real user data: tests and smoke runs use temp folders (`HOME=$(mktemp -d)`).
- Checks before every commit that touches Rust: `cargo fmt --check`, `cargo clippy --all-targets -p vario-engine -p vario-app`, `cargo test -p vario-engine -p flight-core`. For JS: `node --test apps/sky/ui/tests/*.test.js`.
- Usage text goes into `docs/SKY.md`, development notes into `apps/sky/CLAUDE.md`, not into the README.

## Review Focus

1. **Two-finger gestures while following:** a pinch or a two-finger rotation also fires `dragstart`; it must not switch to „Frei“ (the glider stays in the middle, zoom and bearing change). One finger does switch. → Task 1 (core test), Task 4 (device list).
2. **App goes to the background while playing:** the replay pauses and does not jump ahead on return. → Task 3 test via `visibilitychange`.
3. **Start pressed / recording resumes while a replay is open:** the replay closes and the live map is as before. → Task 3, smoke check in Task 4.
4. **Flight without elevation data below (no region, hidden region) or without a detected takeoff:** button „3D“ disabled with the reason, or the replay runs without alignment; never a blank map or an error popup. → Task 2 tests, Task 3.
5. **Dark look (OLED) and the black fallback map:** the replay's sky is dark there, and the look is back after closing; a style change while the replay is open keeps the replay. → Task 3, smoke check in Task 4.

---

### Task 1: The core for touch and for Sky

**Files:**
- Modify: `ui-shared/replay/replay-view.js`
- Modify: `apps/base/ui/tests/replay-view.test.mjs`
- Create: `apps/sky/ui/replay/replay-core.js`, `apps/sky/ui/replay/replay-view.js` (copies)
- Create: `apps/sky/ui/tests/replay-copy.test.js`
- Modify: `docs/ENTWICKELN.md` (how to refresh the copy)

**Interfaces:**
- Produces: `new Replay(map, MercatorCoordinate, flight, onState, env?, look?)` with `look: { sky?: object }`; without `look.sky` the sky is the present one. Everything else unchanged.
- Produces: `apps/sky/ui/replay/replay-view.js` importable with `import("./replay/replay-view.js")` from a classic script.

- [ ] **Step 1: Failing tests in `replay-view.test.mjs`**
  - `a two-finger dragstart keeps following`: fire `dragstart` with `{ originalEvent: { touches: { length: 2 } } }` → `state.camera === "follow"`; with `touches.length === 1` and with no `originalEvent` → `"free"`.
  - `a given sky is used and the old one restored`: `look.sky = { "sky-color": "#000000" }` → `setSky` called with exactly that object; after `close()` the sky from before.
- [ ] **Step 2: Run them, see them fail** — `node --test apps/base/ui/tests/replay-view.test.mjs`
- [ ] **Step 3: Implement both in `replay-view.js`** (the fake map of the tests must pass the event object to listeners; extend its `on` type in the JSDoc: `listener: (event?: any) => void`).
- [ ] **Step 4: Copy and guard.** Copy both core files to `apps/sky/ui/replay/`. `replay-copy.test.js` (CommonJS, `node:test`): for both files, the bytes under `apps/sky/ui/replay/` equal those under `ui-shared/replay/`; the failure message says `cp ui-shared/replay/*.js apps/sky/ui/replay/`. A second test reads `apps/sky/ui/vendor/maplibre-gl/maplibre-gl.js` and asserts it contains each of: `setCenterClampedToGround`, `transformCameraUpdate`, `freezeElevation`, `setTerrain`, `setSky`, `getSky`, `defaultProjectionData`, `mainMatrix`, `isMoving` (the names the core relies on; a vendored update that drops one must fail here).
- [ ] **Step 5: Run everything** — both Node suites, `pnpm typecheck` and `pnpm build` in `apps/base/ui`. Expected: all pass.
- [ ] **Step 6: Commit** — `Let the replay core keep following under two fingers, give Sky its copy`

### Task 2: The points of a saved flight with time and ground

**Files:**
- Modify: `crates/vario-engine/src/flights.rs` (+ tests there)
- Modify: `apps/sky/src-tauri/src/lib.rs` (command, registration)

**Interfaces:**
- Produces (Rust): `pub fn replay(dir: &Path, file_name: &str, terrain: &dyn Terrain) -> io::Result<ReplayFlight>` with

  ```rust
  #[derive(Debug, Clone, PartialEq, Serialize)]
  #[serde(rename_all = "camelCase")]
  pub struct ReplayFlight {
      pub points: Vec<ReplayPoint>,
      pub start_grounded: bool,
      pub end_grounded: bool,
  }
  pub struct ReplayPoint {   // same derives
      pub time_ms: i64,
      pub latitude_deg: f64,
      pub longitude_deg: f64,
      pub altitude_m: f64,          // the altitude Sky shows: as `flights::track` gives it
      pub ground_m: Option<f64>,    // terrain.elevation_m(lat, lon)
  }
  ```
- Produces (Tauri): `flight_replay(fileName: string) -> ReplayFlight`, terrain = the `RegionTerrain` the app already uses for airspaces and the landing point (`apps/sky/src-tauri/src/maps.rs`); without a terrain, every `groundM` is `null`.

**Rules:**
- Read the file once. Times: `flight_core::flight_recording::FlightRecording::read` gives Unix milliseconds; takeoff and landing come from `flight_core::flight_times::detect(&recording, terrain)`, the same function Base uses.
- `points` are the fixes from `start_ms` to `end_ms` inclusive (takeoff to landing, as Base's replay shows them).
- `start_grounded = note == TimesNote::Detected`; `end_grounded = end_ms < last_ms − 5000` (the recording went on after the landing) — Base's rule in `apps/base/ui/src/replay-logic.ts`, `endsOf`. With `NoTakeoff`, `MarkedNoTakeoff`, `SeveralTakeoffs`: both `false` for the start; the end rule stays.
- A file with fewer than 2 fixes or unreadable: `io::Error` with `InvalidData`.

- [ ] **Step 1: Failing tests in `flights.rs`** (use the module's existing helpers that write test IGC files; a `Terrain` stub returning a fixed height, and one returning `None`):
  - `replay_gives_time_and_ground`: times strictly increasing, in ms; `ground_m == Some(h)` for every point; altitude equals what `track()` gives for the same fix.
  - `replay_without_terrain_has_no_ground`: all `ground_m == None`, still `Ok`.
  - `replay_of_a_session_without_takeoff_is_not_grounded_at_the_start`: file with `NO_TAKEOFF_MARK` → `start_grounded == false`, points cover the whole file.
  - `replay_rejects_a_file_with_one_fix`: `Err`, kind `InvalidData`.
- [ ] **Step 2: Run, see them fail** — `cargo test -p vario-engine replay`
- [ ] **Step 3: Implement `replay` and the command; register it in the invoke handler.**
- [ ] **Step 4: Run** — the checks of Global Constraints. Expected: pass, no warnings.
- [ ] **Step 5: Commit** — `Give Sky the points of a saved flight with time and ground`

### Task 3: Button „3D“, replay bar and gestures in Sky

**Files:**
- Modify: `apps/sky/ui/index.html` (button in `#saved-flight`, bar `#replay-bar`)
- Modify: `apps/sky/ui/style.css`
- Modify: `apps/sky/ui/logic.js`, `apps/sky/ui/tests/logic.test.js`
- Modify: `apps/sky/ui/map.js` (`FlightMap`), `apps/sky/ui/app.js`

**Interfaces:**
- Consumes: `flight_replay` (Task 2); `import("./replay/replay-view.js")` → `{ Replay }` and `import("./replay/replay-core.js")` → `{ prepare, SPEEDS, DEFAULT_SPEED }` (Task 1). `prepare(points, ends)` takes `points: { t, lon, lat, ele, ground }[]` (`t` in ms, `ele`/`ground` number or null) and `ends: { startMs, endMs, startGrounded, endGrounded }`; it returns `null` for a flight without any altitude.
- Produces in `SkyLogic` (pure, tested in Node):
  - `replayPoints(flight)` → `{ points, ends }` in the shape above from a `ReplayFlight`.
  - `replayRefusal(flight, running)` → `null` or one of `"running"`, `"no_points"`, `"no_terrain"` (`no_terrain`: no point has `groundM`).
  - `replayValues(state)` → one line, e.g. `11:01:39 · 1.119 m · ca. 406 m ü. G. · −1,6 m/s · 32 km/h`; „ca.“ only when the core says the height was aligned, `–` when the ground is unknown; local time of the phone.
- Produces in `FlightMap`: `openReplay(flight, onState)` → the `Replay` (or throws; `flight` is what `prepare` returned), `closeReplay()`, `replayOpen()`, `rotationEnabled()`.
- The state the core reports: `{ ms, durationMs, playing, speed, camera, aligned, moment }` (`ReplayState` in `replay-view.js`; `moment` as `Moment` in `replay-core.js`).

**Behaviour:**
- `#saved-flight` gets a button „3D“ next to „Schließen“. Tapping it loads the data and the core (once), checks `replayRefusal`; on refusal the reason is shown in `#saved-flight-label`'s place for 4 s („Während der Aufzeichnung nicht möglich“, „Dieser Flug hat keine Höhen“, „Hier sind keine Höhendaten installiert“) and nothing else changes.
- `openReplay`: remembers centre, zoom, bearing, pitch; enables rotation (`touchZoomRotate.enableRotation()`, `dragRotate`, `touchPitch`); hides what belongs to the live map while the replay is open (own position marker, landing hint, „Folgen“, thermal button and slider, scale); draws the saved flight's ground line quiet (Global Constraints); builds `new Replay(map, maplibregl.MercatorCoordinate, flight, onState, undefined, look)` with a dark `look.sky` when the map look is dark or the black fallback map is shown (near-black sky and fog matching `OWN_COLORS.dark`), else no `look.sky`.
- `closeReplay`: `replay.close()`, gestures as before (`disableRotation()` etc.), hidden things back, ground line as before, `jumpTo` the remembered camera with pitch 0 and bearing 0. Safe to call when nothing is open and while a style loads.
- Bar `#replay-bar` at the bottom above the attribution, for the thumb in portrait, safe-area aware (`env(safe-area-inset-bottom)`): row 1 play/pause (44 pt), time slider (`step="any"`), close ×; row 2 speed (a button that steps through `SPEEDS`, shows `10×`), „Verfolgen“ / „Frei“ as two segments, the values line. Uses the tokens and components of `ui/design/` like the other overlays.
- `#saved-flight` is hidden while the bar is shown; closing the replay shows it again with the flight fitted as before. „Schließen“ of the saved flight, leaving the map page, pressing Start (`running` becomes true), and a new `showFlightOnMap` all close the replay first.
- `visibilitychange` to hidden: `replay.pause()`.
- No keyboard handling in Sky.

- [ ] **Step 1: Failing Node tests for `replayPoints`, `replayRefusal`, `replayValues`** — cases: camelCase → core shape and `ends` from first/last point; `running` wins over everything; empty points; no ground anywhere; one point with ground is enough; values line with aligned height („ca.“), unknown ground (`–`), negative climb with the minus sign and comma Sky uses elsewhere (`comma`).
- [ ] **Step 2: Run, see them fail** — `node --test apps/sky/ui/tests/logic.test.js`
- [ ] **Step 3: Implement the three functions.**
- [ ] **Step 4: Implement markup, styles, `FlightMap.openReplay/closeReplay/replayOpen` and the wiring in `app.js`.**
- [ ] **Step 5: Look at it on the desktop.** `HOME=$(mktemp -d)`, copy `fixtures/regions/mini` into that home's `maps` folder (see `apps/sky/CLAUDE.md` for the path), start `cargo run -p vario-app`, fly a short simulated flight or put `fixtures/flights-map/sylvenstein.igc` into the flights folder, open it on the map, tap „3D“. Check by eye and note in the report: bar layout at 390 × 844, play, slider, speed, both camera modes, close gives the map back, dark look. (`mini` has elevation only to zoom 2: the terrain is flat there.)
- [ ] **Step 6: Run** — Node tests of Sky and Base, `cargo build -p vario-app`.
- [ ] **Step 7: Commit** — `Add the 3D replay of a saved flight to Sky`

### Task 4: Smoke test, documents, device list

**Files:**
- Modify: `apps/sky/src-tauri/src/smoke.rs`
- Modify: `docs/SKY.md` (section „3D-Replay“), `apps/sky/CLAUDE.md` (phase table row, commands), `docs/ENTWICKELN.md` if it lists Sky's tests
- Create: `docs/sky/replay-geraetetest.md`

**Interfaces:**
- Consumes: everything above; ids `#replay-bar` etc. from Task 3.
- Produces: `VARIO_SMOKE_REPLAY=<region folder>;<igc file>` (e.g. `fixtures/regions/mini;fixtures/flights-map/sylvenstein.igc`): the smoke run copies the region into the app's `maps` folder and the flight into the smoke flights folder before the page asks for them, and adds a report line `replay: …`. With the variable set, any failed check makes the run fail (exit 1). Without it nothing changes for the existing runs. It needs its own `HOME` like `VARIO_SMOKE_SHARE`.

**Checks of the smoke run (through the page, with real clicks on the buttons as the file does elsewhere):**
1. Saved flight on the map → „3D“ → `map.getTerrain()` set, layer `replay-flight` there, pitch > 60, `#replay-bar` visible, `#saved-flight` hidden.
2. Play → after 1 s the slider value has grown; pause → it stands, and no `render` event within 1 s after `idle`.
3. „Frei“ → „Verfolgen“: camera mode in the state follows; the glider is within 5 m of the map centre afterwards.
4. Dark look on (`VARIO_SMOKE_DARK` path or the setting) while open → still open after `style.load`, layer there.
5. Close → terrain `null`, no layer `replay-flight`, pitch 0, bearing 0, rotation by gesture off again (`FlightMap` exposes this read-only for the test, e.g. `FlightMap.replayOpen()` and `FlightMap.rotationEnabled()`), `#saved-flight` visible.
6. Open again, then click Start → replay closed, vario runs.
7. Script errors of the page during all of this: none.

- [ ] **Step 1: Add the smoke part and its report line; run it** —
  `H=$(mktemp -d); HOME="$H" VARIO_SMOKE_TEST=1 VARIO_SMOKE_REPLAY='fixtures/regions/mini;fixtures/flights-map/sylvenstein.igc' cargo run -p vario-app`. Expected: `replay:` line with every check `ok`, exit 0. Run it three times. Also run the plain `VARIO_SMOKE_TEST=1` once: unchanged result.
  This run is also the behavioural check of MapLibre 5.24 with the core; a failure here that comes from 5.24 is fixed in the core (source, then copy), with Base's tests and its self-test `OUTDOOR_SELFTEST_FLIGHTMAP=fixtures` run again (command in `docs/ENTWICKELN.md`).
- [ ] **Step 2: `docs/SKY.md`, section „3D-Replay“** — where the button is, the bar, the gestures (one finger moves and switches to „Frei“, two fingers zoom, rotate and tilt), what the line and „ca. … ü. G.“ mean (short, pointing to `docs/BASE.md` for the alignment), that it pauses in the background, is not available while the vario runs, and costs battery.
- [ ] **Step 3: `docs/sky/replay-geraetetest.md`** — the list for the user on the iPhone 13 Pro Max with a real flight: build on the Mac (pointer to the existing build document), then numbered points to tick: opens within about 2 s; relief visible; plays smoothly at 10× and 120× (note the feel; if it stutters, note at which speed); one finger → „Frei“; pinch/rotate/tilt with two fingers while following keeps the glider in the middle; „Verfolgen“ brings it back with the zoom; slider with the thumb; lock the phone while playing → paused on return; dark look; close → map as before, own position and „Folgen“ work; start the vario afterwards → normal; flight outside the installed regions → reason shown; warmth/battery after 5 min of replay (note only).
- [ ] **Step 4: `apps/sky/CLAUDE.md`** — table row for the replay, the smoke command, the rule „core is a copy, change `ui-shared/replay/` and copy“.
- [ ] **Step 5: Run all checks of Global Constraints, both Node suites, `pnpm build` of Base.**
- [ ] **Step 6: Commit** — `Test the 3D replay in Sky's smoke run, document it`

---

## Danach

Stop and show the user: what was checked on the desktop, the device list `docs/sky/replay-geraetetest.md`, and the commands for the Mac. Pull request and merge only after the user's device test (or their explicit go-ahead to merge before it). No push without asking.
