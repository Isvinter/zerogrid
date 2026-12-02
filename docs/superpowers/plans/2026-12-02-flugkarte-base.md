# Flugkarte und Lufträume in Base – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base gets the flight map style, switchable openAIP airspaces with explanations on click, a section to load them, and an automatic switch to the flight map when a flight is shown.

**Architecture:** Sky's airspace reading and openAIP download move from `apps/sky/src-tauri` into a new Tauri-free crate `crates/airspace-store`, used by Sky (unchanged behaviour) and Base. Base keeps its own airspace folder and country choice in its data dir and exposes three commands. The UI part is TypeScript in `apps/base/ui/src`: a new `airspace.ts` (layers, popup, sidebar section) and `flight-map.ts` (pure switching rule); the flight style moves to the shared `styles/` folder.

**Tech Stack:** Rust 2024 (workspace), Tauri 2, `ureq` 3 (rustls), `flight-core`; TypeScript 7, Vite, MapLibre GL 6.

**Spec:** `docs/superpowers/specs/2026-12-02-flugkarte-base-design.md`

## Global Constraints

- Work on branch `feature/flight-map`; merge `--no-ff` via a GitHub PR at the end (push only after asking the user).
- Code, comments, commit messages in English; UI texts German (`apps/base/ui/src/i18n/de.ts`).
- `flight-core` gets no network or platform dependency. `crates/airspace-store` has no Tauri dependency.
- openAIP: CC BY-NC 4.0; name the source as „Lufträume © openAIP (CC BY-NC 4.0)“ (map attribution) and „Daten: openAIP (openaip.net), Lizenz CC BY-NC 4.0“ (sidebar). No airspace downloads committed; test fixtures are invented and marked „NOT REAL AIRSPACE“.
- No download without a user click. A failed or unusable download never removes a working file.
- Category `other` is never shown in Base (map, popup, legend).
- Base shows today's airspaces; no versioning.
- No home coordinates in fixtures (repository is public).
- Before each commit, these must pass (exit status not hidden by pipes):
  `cargo fmt --all -- --check`, `cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings`, `cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors`, `cargo test -p vario-app`, `(cd apps/base/ui && pnpm typecheck)`.

## Review Focus

1. **Flight with no installed region / outside the regions** → no automatic switch, no `maps.no_region` message (Task 7 rule cases + self-test with `gaggle.igc`).
2. **Download fails or returns garbage for one country** → that country reports the error, its old file and ETag stay, the others still load (Task 1 test `failed_download_keeps_the_old_file`).
3. **Clicking the map during route planning or on a photo/note pin** → no airspace popup (Task 5 `onEmptyClick` rules; Task 8 `planning_wins`; pins are checked by hand, the fixture flight has no photos).
4. **User changes the style by hand while a flight is shown, then restarts Base** → hand choice kept, stored style is the hand choice (Task 7 rule cases + `STYLE_KEY` written only on user change).
5. **Airspaces switched on but none loaded** → hint with link to the section, no error (Task 4 self-test step).

---

### Task 1: Shared crate `airspace-store`, Sky switched over

**Files:**
- Create: `crates/airspace-store/Cargo.toml`, `crates/airspace-store/src/lib.rs` (reading, GeoJSON, lookup), `crates/airspace-store/src/openaip_update.rs` (countries, ETags, download)
- Modify: `Cargo.toml` (workspace dependency `airspace-store = { path = "crates/airspace-store" }`), `apps/sky/src-tauri/Cargo.toml`, `apps/sky/src-tauri/src/airspace.rs` (keep only Tauri glue: `Loaded`, `dir`, `load`, `loaded`, `at`, `delete_file`, hidden categories), `apps/sky/src-tauri/src/airspace_update.rs` (thin wrapper resolving paths), `apps/sky/src-tauri/src/lib.rs` (types renamed only if needed)
- Test: unit tests inside both new files (moved from Sky + new)

**Interfaces:**
- Produces (`airspace_store`):
  - `pub struct FileSummary { name, airspaces, issue_count, issues, error }` (as in Sky, `Serialize`, camelCase)
  - `pub struct Airspaces { pub files: Vec<FileSummary>, pub geojson: serde_json::Value, #[serde(skip)] pub list: Vec<Airspace> }` – no `hidden` field; Sky wraps it with its hidden list (keep Sky's JSON shape for `ui/` unchanged: add `hidden` via a Sky-side struct with `#[serde(flatten)]`).
  - `pub struct AirspaceInfo { name, category: &'static str, class, kind, lower, upper, frequency, station }` (as in Sky)
  - `pub fn load_dir(dir: &Path) -> Result<Airspaces, String>`
  - `pub fn containing(list: &[Airspace], lat_deg: f64, lon_deg: f64) -> Vec<AirspaceInfo>`
  - `pub fn limit_label(limit: &Limit) -> String`
  - `pub fn is_airspace_file_name(name: &str) -> bool`
  - `openaip_update::COUNTRIES: [(&str, &str); 6]` = de Deutschland, at Österreich, ch Schweiz, it Italien, fr Frankreich, si Slowenien; `DEFAULT_COUNTRIES = ["de", "at"]`
  - `pub struct Country { code, name, selected }`, `pub struct CountryResult { code, name, outcome: &'static str /* "updated" | "unchanged" | "failed" */, airspaces: Option<usize>, error: Option<String> }`
  - `pub struct UpdatePaths { pub dir: PathBuf, pub countries_file: PathBuf, pub etags_file: PathBuf }`
  - `pub enum Fetch { Unchanged, New { bytes: Vec<u8>, etag: Option<String> } }`
  - `pub fn countries(paths: &UpdatePaths) -> Vec<Country>`
  - `pub fn update(paths: &UpdatePaths, codes: &[String], remove_unselected: bool) -> Result<Vec<CountryResult>, String>` (real openAIP, ureq agent as in Sky)
  - `pub fn update_with(paths: &UpdatePaths, codes: &[String], remove_unselected: bool, fetch: impl FnMut(&str, Option<&str>) -> Result<Fetch, String>) -> Result<Vec<CountryResult>, String>`
  - `pub fn file_name(code: &str) -> String` (`<code>_asp.geojson`)
- Consumes: `flight_core::{airspace, openaip}`.

- [ ] **Step 1: Create branch** `git switch -c feature/flight-map`.
- [ ] **Step 2: Move the code and tests** of `airspace.rs` (everything without `AppHandle`) and `airspace_update.rs` into the crate; Sky calls the crate. Sky passes `remove_unselected = false`, its config-dir files as `countries_file`/`etags_file`, and `airspace::dir` as `dir`.
- [ ] **Step 3: Write the new failing tests** in `openaip_update.rs`, all with a temp dir and a fake `fetch`. Use a minimal valid openAIP GeoJSON built in the test (one polygon), since `store` rejects files without airspaces:
  - `new_file_is_stored_with_its_etag`: fetch returns `New{etag:Some("\"a\"")}` → `outcome == "updated"`, file exists, etags file contains `de "a"`.
  - `unchanged_sends_the_known_etag`: second run; fake asserts it received `Some("\"a\"")`, returns `Unchanged` → `"unchanged"`.
  - `failed_download_keeps_the_old_file`: after a good run, fetch returns `New{bytes: b"{}"}` for `de` and `Err("offline")` for `at` → both `"failed"` with `error` set, `de_asp.geojson` byte-identical to before, etag kept.
  - `unselected_countries_are_removed_only_on_request`: files for de+at present, update with `["de"]` and `remove_unselected=false` → `at_asp.geojson` still there; with `true` → gone and `at` no longer in the etags file; no `CountryResult` for `at`.
  - `country_list_has_the_six_countries`: `countries(&paths)` codes == `["de","at","ch","it","fr","si"]`, selected == de, at by default.
- [ ] **Step 4: Run** `cargo test -p airspace-store` → new tests FAIL (compile or assertion).
- [ ] **Step 5: Implement** `update_with` (Sky's loop, plus removal of unselected files and ETags when asked) and `update` on top of it.
- [ ] **Step 6: Run** `cargo test -p airspace-store` and `cargo test -p vario-app` → PASS. Run Sky's smoke test with openAIP once: `cargo build -p vario-app && HOME=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_OPENAIP=1 target/debug/vario-app` → reports updated then unchanged.
- [ ] **Step 7: Check fr/si by hand once:** `curl -sI https://storage.openaip.net/openaip-system-exports/fr_asp.geojson` and `…/si_asp.geojson` → `200`. If one is not 200, drop it from `COUNTRIES` and note it in the commit message.
- [ ] **Step 8: Commit** „Move airspace reading and the openAIP update into airspace-store“.

### Task 2: Flight style in the shared `styles/` folder

**Files:**
- Move: `apps/sky/src-tauri/map-styles/flying.json` → `styles/flying.json`
- Modify: `apps/sky/src-tauri/src/maps.rs:50` (`include_str!("../../../../styles/flying.json")`), `crates/core-maps/tests/dark.rs:12` (new path), `apps/sky/CLAUDE.md` (architecture block: flight style lives in `styles/`)

- [ ] **Step 1:** `git mv` the file, fix both paths.
- [ ] **Step 2: Run** `cargo test -p core-maps` and `cargo test -p vario-app` → PASS; `ls apps/base/ui/dist/map/styles/flying.json` after `(cd apps/base/ui && pnpm build)` → exists.
- [ ] **Step 3: Commit** „Share the flight style through styles/“.

### Task 3: Airspaces in Base (Rust)

**Files:**
- Create: `apps/base/src-tauri/src/airspace.rs`
- Modify: `apps/base/src-tauri/Cargo.toml` (`airspace-store.workspace = true`, `flight-core.workspace = true`), `apps/base/src-tauri/src/main.rs` (`mod airspace;`, `app.manage(airspace::AirspaceStore::new(&dir))` next to `transfer::Transfer::new`, register commands)

**Interfaces:**
- Consumes: Task 1 (`load_dir`, `containing`, `update`, `countries`, `UpdatePaths`, `CountryResult`, `Country`).
- Produces (Tauri commands, snake_case args, camelCase JSON):
  - `airspace_overview() -> CommandResult<AirspaceOverview>` with `AirspaceOverview { geojson: Value, count: usize, countries: Vec<Country>, loaded_at_ms: Option<i64> }`
  - `airspace_update(countries: Vec<String>) -> CommandResult<AirspaceUpdate>` with `AirspaceUpdate { results: Vec<CountryResult>, overview: AirspaceOverview }`; runs in `spawn_blocking`, `remove_unselected = true`
  - `airspaces_at(latitude: f64, longitude: f64) -> Vec<AirspaceInfo>`, without category `other`
- Layout in the data dir: `airspace/<code>_asp.geojson`, `airspace-countries.txt`, `airspace-etags.txt`, `airspace-loaded.txt` (unix ms as text).
- `AirspaceStore` holds the paths and `Mutex<Option<Arc<Vec<Airspace>>>>`; the list is read on first use and after each update.
- `loaded_at_ms` is written after an update where at least one country is `updated` or `unchanged`.

- [ ] **Step 1: Write failing tests** in `airspace.rs` with a temp dir (pure functions taking the store, no `AppHandle`):
  - `overview_without_files_is_empty`: `count == 0`, `loaded_at_ms == None`, countries de+at selected.
  - `lookup_hides_other`: write an OpenAir file with one `AY CTR` and one `AC W` (wave → `other`, check `Category` mapping in `flight-core`; pick a type that maps to `other`) covering the same point → `airspaces_at` returns only the CTR.
  - `loaded_time_only_after_success`: a helper `record_result(&store, &results, now_ms)` writes the time for `[unchanged]`, not for `[failed]`.
- [ ] **Step 2: Run** `cargo test -p zerogrid-base airspace` → FAIL.
- [ ] **Step 3: Implement** the store, the three commands and the registration.
- [ ] **Step 4: Run** `cargo test -p zerogrid-base` → PASS.
- [ ] **Step 5: Commit** „Load and look up airspaces in Base“.

### Task 4: Flight style, airspace layers and map menu in the Base UI

**Files:**
- Create: `apps/base/ui/src/airspace.ts`
- Modify: `apps/base/ui/src/map.ts` (`BaseStyle`, `OFFLINE_STYLES.flying = "flying.json"`, `drawIcon` gets Sky's `fly-takeoff`, `fly-training`, `fly-landing`, `fly-toplanding`, `fly-site`, `fly-obstacle`, `aerodrome` ported from `apps/sky/ui/map.js` `drawSymbol`; `addOverlays()` adds the airspace layers; `setAirspace(data, visible)`), `apps/base/ui/src/main.ts` (select entry, saved value accepts `"flying"`, toggles), `apps/base/ui/index.html` (map menu), `apps/base/ui/src/legend.ts`, `apps/base/ui/src/api.ts` (types + `airspaceOverview`, `airspaceUpdate`, `airspacesAt`), `apps/base/ui/src/i18n/de.ts`, `apps/base/ui/src/diagnostics.ts` (`OUTDOOR_SNAPSHOT_STYLE` accepts `flying`)

**Interfaces:**
- Consumes: Task 3 commands.
- Produces:
  - `export type BaseStyle = "topo" | "winter" | "flying" | "online"`
  - `airspace.ts`: `export const AIRSPACE_COLORS: Record<AirspaceCategory, string>` (light set from Sky, verbatim), `export const FILLED`, `DASHED` (as Sky), `export function airspaceLayers(source: string): LayerSpecification[]` (fill, band, line, line-dashed, label; no warning layer; filter always excludes `other`), `export const AIRSPACE_SOURCE = "airspace"`, attribution string „Lufträume © openAIP (CC BY-NC 4.0)“.
  - `MapView.setAirspace(data: GeoJSON.FeatureCollection, visible: boolean): void` – keeps both across `setStyle`.
  - `renderLegend(target, base, airspace: boolean)` – flying entries (Stromleitung, Seilbahn, Startplatz, Landeplatz, Hindernis, Flugplatz; colours from `styles/flying.json`) and, when `airspace`, one entry per shown category with its stroke (`band` for filled/band, `dashed` for DASHED).
- Map menu, below `#map-style`: `<label><input type="checkbox" id="airspace-toggle"> Lufträume</label>`, `<p id="airspace-none" hidden>` with link button to the sidebar section, `<label><input type="checkbox" id="auto-flying"> Bei Flügen Flugkarte zeigen</label>`. Stored in `localStorage` as `outdoor.airspace` (default off) and `outdoor.auto-flying` (default on).
- i18n (exact): `maps.style.flying` „Flugkarte (offline)“, `maps.airspace` „Lufträume“, `maps.airspace_none` „Noch keine Lufträume geladen.“, `maps.airspace_load` „Lufträume laden …“, `maps.auto_flying` „Bei Flügen Flugkarte zeigen“, legend keys `legend.power`, `legend.aerialway`, `legend.takeoff`, `legend.landing`, `legend.obstacle`, `legend.aerodrome`, `legend.airspace.<category>` (short terms from Task 5).
- Layer order: airspace layers go below the first own overlay layer (tours, route, pins), above the base style.

- [ ] **Step 1:** Implement types, style entry, icons, layers, toggles, legend, texts.
- [ ] **Step 2: Run** `(cd apps/base/ui && pnpm typecheck)` → PASS.
- [ ] **Step 3: Snapshot check** with the mini region: `T=$(mktemp -d); mkdir -p "$T/regions" && cp -r fixtures/regions/mini "$T/regions/"; OUTDOOR_DATA_DIR="$T" OUTDOOR_SNAPSHOT=$T/fly.png OUTDOOR_SNAPSHOT_STYLE=flying OUTDOOR_SNAPSHOT_VIEW=11.55,47.575,14 cargo run -p zerogrid-base` → PNG shows the map without script errors in the log. Look at the picture.
- [ ] **Step 4: Commit** „Add the flight style and airspace layers to the Base map“.

### Task 5: Airspace popup on click

**Files:**
- Modify: `apps/base/ui/src/airspace.ts` (popup), `apps/base/ui/src/map.ts` (click routing), `apps/base/ui/src/main.ts`, `apps/base/ui/src/i18n/de.ts`, `apps/base/ui/src/style.css`

**Interfaces:**
- Consumes: `api.airspacesAt(lat, lon): Promise<AirspaceInfo[]>`, `MapView`.
- Produces: `MapView.onEmptyClick(handler: (at: LatLon, point: {x:number;y:number}) => void)` – fires only when the click hit no photo pin, note pin, tour line or route marker, no area selection is running, and no `onClick` handler of the active route planning consumed it. `export class AirspacePopup { show(at, point, infos, flightSelected: boolean); hide() }` (closes on Escape, on another empty click, and on style change).
- Popup content per airspace, lowest first: name; short term + colour dot; „von {lower} bis {upper}“; explanation; „Funk: {frequency} ({station})“ if present. Footer once: „Kurz erklärt zum Lernen – für den Flug gelten die amtlichen Luftfahrtkarten und NOTAMs.“; when a flight is selected also „Stand der Lufträume: heute, nicht vom Flugtag.“ For `controlled`, the short term includes the class: „Luftraum Klasse {class}“.
- Short terms (`airspace.cat.*`): ctr „Kontrollzone (CTR)“, controlled „Luftraum Klasse {class}“, classE „Luftraum Klasse E“, restricted „Flugbeschränkungsgebiet“, danger „Gefahrengebiet“, prohibited „Sperrgebiet“, tmz „Transponder-Pflicht (TMZ)“, rmz „Funk-Pflicht (RMZ)“, gliderSector „Segelflugsektor“, reserved „Reservierter Luftraum (TRA/TSA)“.
- Explanations (`airspace.explain.*`): verbatim from the table in spec section 6.
- Popup only while the airspace toggle is on and the list is not empty.

- [ ] **Step 1:** Implement.
- [ ] **Step 2: Run** `pnpm typecheck` → PASS.
- [ ] **Step 3: Commit** „Explain the airspaces at a clicked point“.

### Task 6: Section „Lufträume“ in „Karten“

**Files:**
- Modify: `apps/base/ui/index.html` (new `<section id="airspace-section">` after the regions section in `#view-maps`), `apps/base/ui/src/airspace.ts` (`AirspacePanel`), `apps/base/ui/src/main.ts`, `apps/base/ui/src/i18n/de.ts`

**Interfaces:**
- Consumes: `api.airspaceOverview()`, `api.airspaceUpdate(codes)`.
- Produces: `export class AirspacePanel { constructor(onChanged: (o: AirspaceOverview) => void); refresh(): Promise<void> }`. `onChanged` feeds `MapView.setAirspace` and the `#airspace-none` hint. The map menu link opens the „Karten“ section and scrolls to `#airspace-section`.
- Texts (exact): `airspace.title` „Lufträume“, `airspace.load` „Lufträume laden“, `airspace.loading` „Lädt …“, `airspace.loaded_at` „Zuletzt geladen: {date}“, `airspace.never` „Noch keine Lufträume geladen“, `airspace.hint` „Base zeigt immer die aktuellen Lufträume, auch bei älteren Flügen.“, `airspace.source` „Daten: openAIP (openaip.net), Lizenz CC BY-NC 4.0“, results `airspace.result.updated` „{name}: neu geladen ({count} Lufträume)“, `.unchanged` „{name}: aktuell“, `.failed` „{name}: Fehler – {error}“.
- The button is disabled while loading and when no country is ticked.

- [ ] **Step 1:** Implement.
- [ ] **Step 2: Run** `pnpm typecheck` → PASS.
- [ ] **Step 3: Commit** „Load airspaces from the maps section“.

### Task 7: Automatic switch to the flight map

**Files:**
- Create: `apps/base/ui/src/flight-map.ts`
- Modify: `apps/base/ui/src/main.ts` (wire to `tours.onSelect`, the shell section callback, `useOnlineMap`, the auto toggle and `#map-style` changes)

**Interfaces:**
- Produces:
  ```ts
  export interface AutoState { saved: BaseStyle | null }        // style before an automatic switch
  export interface AutoInput {
    enabled: boolean; current: BaseStyle; flightShown: boolean; // flight selected AND section "tours"
    inRegions: boolean; areaSelection: boolean;
  }
  /** The style to show now and the new state; `null` style = leave as is. */
  export function autoStyle(state: AutoState, input: AutoInput): { style: BaseStyle | null; state: AutoState }
  export function lineInBounds(line: Line, bounds: [number, number, number, number] | null): boolean
  ```
  `lineInBounds`: true if any point (`[lon, lat]`, as `multiLine` in map.ts uses it) lies inside `[west, south, east, north]`; false for `null`.
- Rules (from spec §4): switch to `"flying"` when `enabled && flightShown && inRegions && !areaSelection && current !== "flying"` and remember `current`; restore `saved` when it is set and the flight is no longer shown or `enabled` turns off; a hand change (`#map-style` change event) clears `saved`. Only hand changes write `STYLE_KEY`; automatic changes call `view.setBaseStyle` without `localStorage` and without the `maps.no_region` message.
- Hand change lock: after a hand change while a flight is shown, nothing switches until the selection changes (main.ts keeps a `handLockedId` = selected tour id; cleared on `onSelect` with a different id).

- [ ] **Step 1: Write the rule checks first** as a table in `flight-map.ts` `export const AUTO_CASES` (input, state → expected style/state) covering: flight shown in regions → flying; flight outside regions → null; section left → restore; flight→flight → stays; toggle off while switched → restore; area selection running → null; current already flying → null, saved stays null. The self-test (Task 8) runs them.
- [ ] **Step 2:** Implement `autoStyle`, `lineInBounds` and the wiring.
- [ ] **Step 3: Run** `pnpm typecheck` → PASS.
- [ ] **Step 4: Commit** „Show the flight map automatically for flights“.

### Task 8: Self-test `OUTDOOR_SELFTEST_FLIGHTMAP` and docs

**Files:**
- Create: `fixtures/flights-map/sylvenstein.igc` (invented flight inside the mini region bbox 11.54–11.56 E, 47.57–47.58 N, ~60 fixes, header comment „invented“), `fixtures/flights-map/sylvenstein-test.txt` (OpenAir: invented CTR covering the bbox from GND to 3500ft, plus one `other`-category airspace; header „NOT REAL AIRSPACE“), `apps/base/ui/src/flightmap-selftest.ts`
- Modify: `apps/base/src-tauri/src/commands.rs` (`SELFTEST_FLIGHTMAP_ENV = "OUTDOOR_SELFTEST_FLIGHTMAP"`, command `selftest_flightmap() -> Option<String>`, and `selftest_flightmap_prepare(fixtures: String)` which copies `fixtures/regions/mini` to `<data>/regions/mini` and the OpenAir file to `<data>/airspace/`, only after `selftest::check()`), `apps/base/src-tauri/src/selftest.rs` (`asks_for_folders` includes the new env), `apps/base/src-tauri/src/main.rs` (register), `apps/base/ui/src/diagnostics.ts` (dispatch + header doc), `README.md` (table row next to `OUTDOOR_SELFTEST_FLIGHTS`; section on airspaces in Base: folder, files, openAIP licence), `docs/DATENQUELLEN.md` (Base uses openAIP too)

**Interfaces:**
- Consumes: everything above; `tours.importPaths`, `clickElement`, `checksInto`, `until`, `api.probeReport` from `diagnostics.ts`.

Self-test flow (real mouse events per [ui-selftests-real-input]); the report JSON has these keys, each `true` on success:
- `auto_cases`: all `AUTO_CASES` pass.
- `airspace_none_hint`: toggle on with no data → `#airspace-none` visible. (Prepare copies the OpenAir file only after this step.)
- `airspace_drawn`: after `AirspacePanel.refresh()`, the `airspace-line` layer renders features at the mini region.
- `popup`: click inside the CTR → popup lists the CTR with „von GND bis 3500 ft (1070 m)“ and its explanation, not the `other` one.
- `planning_wins`: in „Planen“ with route planning active, a click inside the CTR adds a waypoint and opens no popup.
- `auto_switch`: import `sylvenstein.igc`, select it in „Touren“ → `#map-style` shows „Flugkarte (offline)“ and `localStorage["outdoor.map-style"]` is unchanged; open „Karten“ → previous style back; back to „Touren“ → flying again.
- `outside_regions`: import `fixtures/flights/gaggle.igc`, select it → style unchanged, no `maps.no_region` message.
- `hand_wins`: with the Sylvenstein flight selected, choose „Topo Sommer“ by hand → stays; select gaggle and back → flying again.
- `toggle_off`: auto toggle off while switched → previous style back.

- [ ] **Step 1:** Write fixtures, Rust commands and the self-test.
- [ ] **Step 2: Run** `cargo test --workspace`, `pnpm build`, then
  `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_FLIGHTMAP=fixtures cargo run -p zerogrid-base` → JSON with `"ok": true` and all keys `true`.
- [ ] **Step 3:** Also run `OUTDOOR_SELFTEST_SHELL=1` and `OUTDOOR_SELFTEST_FLIGHTS=fixtures/flights` (README commands) → still `ok: true` (map menu changed).
- [ ] **Step 4:** One real openAIP load from Base by hand with an empty data dir (de only), check the list and the „aktuell“ result on a second click.
- [ ] **Step 5: Commit** „Self-test the flight map and document airspaces in Base“.

### Task 9: Finish

- [ ] Update `apps/sky/CLAUDE.md` status table only if Sky changed visibly (new countries fr/si: one line in phase 7).
- [ ] Whole-branch review, then ask the user before pushing; PR „Flight map and airspaces in Base“; user tests by hand (menu, popup, loading, auto switch) before merge.
