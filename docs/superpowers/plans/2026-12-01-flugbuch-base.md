# Flugbuch in Base (Meilenstein 1) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base nimmt Flüge als IGC-Datei und von Hand auf und zeigt sie als Flugbuch mit Filtern, Summe, Flugdaten, Höhenprofil und mehreren Aufzeichnungen je Flug.

**Architecture:** `flight-core` liest IGC-Dateien tolerant, erkennt Start und Landung und berechnet die Flugdaten, ohne Dateien oder Datenbank. `core-storage` speichert einen Flug als Tour der Art `flight` mit Zusatztabellen. `core-app` legt die Originale ab und hält Datei, Track, Felder und Rückfragen zusammen. Die Oberfläche liest Touren, Flüge und Rückfragen mit einem einzigen Befehl, damit sie immer zusammenpassen.

**Tech Stack:** Rust (rusqlite, sha2, uuid, alle vorhanden), Tauri 2, TypeScript/Vite, MapLibre GL.

**Spec:** `docs/superpowers/specs/2026-12-01-fluege-sky-nach-base-design.md`. Dieser Plan setzt **Meilenstein 1** um. Nicht dabei sind der Abschnitt „`core-transfer` und Empfang in Base“, der Abschnitt „Sky“ und alles Gesendete aus „Derselbe Flug und gelöschte Flüge“. Dafür gibt es nach Meilenstein 1 einen eigenen Plan. Er baut auf `App::import_flight_bytes` und `recording_id` auf.

## Global Constraints

- Code, Kommentare und Commits auf Englisch, sichtbare Texte auf Deutsch in `apps/base/ui/src/i18n/de.ts`.
- Keine neue Abhängigkeit von außen. `core-app` bekommt `flight-core` (Workspace). `flight-core` bleibt frei von Dateien, Datenbank und Oberfläche.
- `IgcFile::parse` und `parse_bytes` bleiben streng, denn Sky nutzt sie. `flightlog.rs` und `flight_phase.rs` verhalten sich wie bisher. Aus `flight_phase.rs` wird nur `PhaseSample::is_calm` öffentlich.
- Migration 8 ergänzt nur. Bestehende Tabellen und Zeilen ändern sich nicht.
- Originale ändern sich nie und werden nur mit ihrem Flug gelöscht. Der Name der importierten Datei wird nie als Pfad benutzt.
- Zeitpunkte sind Unix-Millisekunden in UTC. Ein Datum ohne Uhrzeit ist der Text `YYYY-MM-DD`.
- IGC-Dateien dürfen höchstens **16 MiB** groß sein (`MAX_IGC_BYTES = 16 * 1024 * 1024`). 24 Stunden mit einem Punkt pro Sekunde und 80 Byte je Zeile sind etwa 7 MB.
- `core-storage`, `core-track`, `flight-core` und `core-app` müssen weiter für Android und iOS kompilieren (CI).
- Base behauptet nirgends, ein amtlicher Nachweis zu sein.
- Alle Testflüge sind erfunden und liegen im Atlantik bei 45,5° N, 20° W. Dateien aus `~/.zerogrid-flugtest/` kommen weder ins Repository noch in Tests oder Protokolle.
- Selbsttests laufen nur mit `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data"`. Port 8765 kann von der laufenden Base des Nutzers belegt sein. Diese Base wird nicht angefasst.
- Nach Änderungen an der Oberfläche: `(cd apps/base/ui && pnpm build)`.
- Branch `feature/flight-log` von `main`. Nach Task 11 anhalten und zeigen. Gepusht wird erst nach Rückfrage, dann mit PR. Über den Merge entscheidet der Nutzer.

## Review Focus

1. **Ein einzelner Punkt mit zu später Uhrzeit** (14:00:05, 20:00:00, 14:00:06): Nur dieser Punkt fällt weg, nicht der Rest des Flugs (Task 1).
2. **Ein Gerät, das nur alle 5 s aufzeichnet:** Start und Landung werden trotzdem erkannt, obwohl die Erkennung nach 3 s ohne Punkt neu anfängt (Task 2).
3. **GPS-Höhe über dem Ellipsoid** (im Dateikopf `ELL`, in den Alpen rund 50 m zu hoch): Die Landung wird erkannt und scheitert nicht an „50 m über dem Gelände“ (Task 2).
4. **Die Rückfrage ändert sich, bevor „Ja“ ankommt**, etwa weil der andere Flug gerade gelöscht wurde: Es wird nichts zusammengelegt, und Base zeigt die aktuelle Frage (Task 7).
5. **Ein Original fehlt auf der Platte** (z. B. wurde nur die Datenbank zurückgespielt): Das Flugbuch bleibt benutzbar, und „IGC speichern …“ nennt den Grund. Dieselbe Datei noch einmal zu importieren stellt das Original wieder her (Task 6).

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/flight-core/src/igc.rs` | zusätzlich tolerantes Lesen |
| `crates/flight-core/src/flight_recording.rs` (neu) | gültige Punkte mit UTC-Zeit, Angaben aus dem Dateikopf |
| `crates/flight-core/src/flight_times.rs` (neu) | Start und Landung einer fertigen Datei |
| `crates/flight-core/src/flight_data.rs` (neu) | Flugdaten |
| `crates/flight-core/examples/make_flights.rs` (neu) | schreibt `fixtures/flights/*.igc` |
| `crates/core-storage/src/flights.rs` (neu) | Zeilen für Flüge, Aufzeichnungen und verneinte Paare |
| `crates/core-app/src/flights/{mod,logbook,import,files,same}.rs` (neu) | Typen und Übersicht, Felder und Startwert, Import, Originale, derselbe Flug |
| `apps/base/src-tauri/src/flights.rs` (neu) | Tauri-Befehle |
| `apps/base/ui/src/tour-filter.ts` (neu) | Filter und Summe, ohne DOM |
| `apps/base/ui/src/flight-edits.ts` (neu) | Speicherreihenfolge der Felder, ohne DOM |
| `apps/base/ui/src/flight-log.ts` (neu) | „+ Flug“, Reiter „Flugbuch“, Aufzeichnungen, Startwert, Rückfragen |
| `apps/base/ui/src/flight-pane.ts` (neu) | Bereich unter der Karte |
| `apps/base/ui/src/flight-selftest.ts` (neu) | Selbsttest (`diagnostics.ts` ist schon über 200 kB groß) |

---

### Task 1: IGC-Datei tolerant lesen

**Files:**
- Create: `crates/flight-core/src/flight_recording.rs`, `crates/flight-core/examples/make_flights.rs`, `fixtures/flights/*.igc`
- Modify: `crates/flight-core/src/igc.rs`, `crates/flight-core/src/lib.rs`, `crates/vario-engine/src/flights.rs`, `fixtures/README.md`
- Test: `#[cfg(test)]` in beiden Modulen

**Interfaces (Produces):**
```rust
// igc.rs
impl IgcFile {
    /// Skips damaged B records; returns how many there were.
    pub fn parse_lenient(bytes: &[u8]) -> (IgcFile, u32);
}
pub const NO_TAKEOFF_MARK: &str = "LXZG NO TAKEOFF DETECTED"; // moved; vario_engine::flights re-exports it

// flight_recording.rs
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightPoint { pub time_ms: i64, pub latitude_deg: f64, pub longitude_deg: f64,
                         pub pressure_altitude_m: i32, pub gps_altitude_m: i32 }
pub struct FlightRecording {
    pub points: Vec<FlightPoint>,          // strictly increasing times, at least 2
    pub pilot: Option<String>, pub glider: Option<String>, pub device: Option<String>,
    pub from_sky: bool, pub no_takeoff_mark: bool,
    pub gps_is_ellipsoid: bool, pub damaged: u32,
}
#[derive(thiserror::Error, ...)] pub enum RecordingError { NoDate, TooFewPoints }
impl FlightRecording {
    pub fn read(bytes: &[u8]) -> Result<Self, RecordingError>;
    pub fn has_gps_altitude(&self) -> bool;      // any point != 0
    pub fn has_pressure_altitude(&self) -> bool;
}
```

Regeln:
- **Punkte:** Es zählen nur Punkte mit 3D-Fix. Gibt es keinen, zählen alle. Die Grenze von 2 Punkten gilt **nach** dem Aussortieren der Zeiten.
- **Dateikopf:** Pilot aus `H?PLT…:`, Schirm aus `H?GTY…:`, Gerät aus `H?FTY…:`. Der Wert ist der Text nach dem ersten `:`, ohne Leerzeichen am Rand. Leere Werte sind `None`. `from_sky` gilt nur bei genau `HFFTYFRTYPE:ZeroGrid,Sky`. `gps_is_ellipsoid` gilt, wenn eine Zeile mit `H?ALG` den Wert `ELL` enthält (Groß- und Kleinschreibung egal).
- **Zeiten:** `last` ist die Zeit des letzten behaltenen Punkts, jeweils mit Tag.
  - Liegt eine Uhrzeit mehr als 12 h vor `last`, ist das Mitternacht (ein Tag mehr). Das gilt nur, wenn auch der folgende Punkt mehr als 12 h vor `last` liegt oder keiner mehr folgt.
  - Sonst fällt ein Punkt mit Zeit ≤ `last` weg.
  - Ein Punkt fällt auch weg, wenn der nächste früher liegt als er selbst, aber nach `last`. Das gilt auch für den ersten Punkt. Bei ihm genügt, dass der nächste früher liegt und das kein bestätigtes Mitternacht ist.

`make_flights` schreibt diese Dateien immer gleich, Datum ist der 14.11.2026:

| Datei | Inhalt |
|---|---|
| `gaggle.igc` | 13:00:00–13:12:47 UTC, 1 Punkt/s, Druckhöhe 0, Pilot „Alex Muster“, Schirm „Musterschirm“. 107 s Ruhe auf 1480 m, 635 s Flug mit 9 m/s (erst auf 1500 m steigend, dann bis 720 m sinkend), 25 s Ruhe |
| `second.igc` | derselbe Flug wie `gaggle.igc`, 2 s versetzt, mit Druckhöhe (GPS − 76 m), Gerät „Flymaster,Test“, kein Pilot, keine 25 s Ruhe |
| `sky.igc` | Sky-Kopf, 15:00:00–15:10:00, 1 Punkt/s, Druckhöhe = GPS − 76 m, Pilot und Schirm leer. Sinkt vom ersten Punkt an mit 1 m/s bei 9 m/s Fahrt, die letzten 12 s Ruhe |
| `sky-no-takeoff.igc` | wie `sky.igc`, aber 17:00:00–17:05:00, nur Ruhe, mit `NO_TAKEOFF_MARK` vor dem ersten Punkt |
| `damaged.igc` | `gaggle.igc` vom 15.11.2026 mit 3 gekürzten B-Zeilen |

- [ ] **Step 1: Fehlschlagende Tests schreiben.** Kleine Dateien bauen die Tests selbst (Helfer `igc(header: &[&str], fixes: &[(&str, bool, i32, i32)]) -> Vec<u8>`).
  - `lenient_skips_and_counts`: drei gute und zwei gekürzte B-Zeilen ergeben `fixes().count() == 3` und `damaged == 2`. `parse_bytes` gibt für dieselben Bytes weiter `Err` zurück.
  - `one_late_time_drops_one_point` (Review Focus 1): `14:00:05, 20:00:00, 14:00:06, 14:00:07` ergibt 3 Punkte, und `last - first == 2000`.
  - `a_late_first_time_is_dropped`: `20:00:00, 14:00:05, 14:00:06` beginnt um 14:00:05 am Datum der Datei.
  - `a_step_back_is_skipped`: `14:00:05, 13:59:00, 14:00:06` ergibt 2 Punkte, und `last - first == 1000`.
  - `midnight_adds_a_day`: `23:59:59, 00:00:00, 00:00:01` ergibt 3 Punkte, und `last - first == 2000`. `23:59:59, 00:00:00` ergibt 2 Punkte. `23:00:00, 01:00:00, 23:00:01` ergibt 2 Punkte, und `last - first == 1000`.
  - `needs_a_date_and_two_points`: Ohne `HFDTE` kommt `NoDate`, mit einem Punkt oder zweimal derselben Zeit `TooFewPoints`.
  - `only_3d_points_count_if_there_are_any`: `[A, V, A]` ergibt 2 Punkte, `[V, V]` auch.
  - `header_values`: Pilot, Schirm und Gerät werden gelesen, auch mit Latin-1-Bytes. `HFPLTPILOTINCHARGE:` ergibt `None`. `HFALGALTGPS:ELL` setzt `gps_is_ellipsoid`, `HFALGALTGPS:GEO` nicht.
  - `fixtures_are_read`: Für `damaged.igc` ist `damaged == 3`. Für `gaggle.igc` ist `has_pressure_altitude() == false`. `sky.igc` hat `from_sky`, `sky-no-takeoff.igc` auch `no_takeoff_mark`.
- [ ] **Step 2:** `cargo test -p flight-core` → kompiliert nicht, weil `parse_lenient` und `flight_recording` fehlen.
- [ ] **Step 3: Umsetzen.** `parse` und `parse_lenient` teilen sich die Umwandlung von Bytes in Text und das Lesen der Zeilen. Danach `cargo run -p flight-core --example make_flights` ausführen.
- [ ] **Step 4:** `cargo test -p flight-core -p vario-engine` → PASS. Ein zweiter Lauf von `make_flights` ändert keine Datei in `git status`.
- [ ] **Step 5: Commit** `Read IGC files from other apps despite damaged lines`

### Task 2: Start, Landung und Flugdaten

**Files:**
- Create: `crates/flight-core/src/flight_times.rs`, `crates/flight-core/src/flight_data.rs`
- Modify: `crates/flight-core/src/flight_phase.rs` (`is_calm` wird `pub`), `crates/flight-core/src/lib.rs`
- Test: `#[cfg(test)]` in beiden neuen Modulen

**Interfaces:**
- Consumes: `FlightRecording`, `FlightPoint`, `terrain::Terrain`
- Produces:
```rust
// flight_times.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "snake_case")]
pub enum TimesNote { Detected, NoTakeoff, SeveralTakeoffs, MarkedNoTakeoff }
pub struct DetectedTimes { pub start_ms: i64, pub end_ms: i64, pub note: TimesNote }
pub const SPEED_WINDOW_S: f64 = 4.0;
pub const CLIMB_WINDOW_S: f64 = 10.0;
pub const END_REST_S: f64 = 10.0;
/// Longest step between points that is no gap: twice the median step, at least MAX_GAP_S, at most 12 s.
pub fn gap_limit_s(points: &[FlightPoint]) -> f64;
pub fn detect(recording: &FlightRecording, terrain: &dyn Terrain) -> DetectedTimes;

// flight_data.rs
#[derive(..., Serialize, Deserialize)] #[serde(rename_all = "snake_case")]
pub enum AltitudeSource { Gps, Pressure }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlightData {
    pub start_ms: i64, pub end_ms: i64, pub duration_s: f64,
    pub altitude_source: Option<AltitudeSource>,
    pub start_altitude_m: Option<i32>, pub end_altitude_m: Option<i32>, pub max_altitude_m: Option<i32>,
    pub distance_m: f64, pub straight_distance_m: f64, pub avg_speed_mps: f64,
    pub climb_source: Option<AltitudeSource>,
    pub max_climb_mps: Option<f64>,   // largest mean, may be negative
    pub min_climb_mps: Option<f64>,   // smallest mean
}
/// The altitude used for the whole recording; never mixed.
pub fn altitude_source(recording: &FlightRecording) -> Option<AltitudeSource>;
/// `None` with fewer than two points from `start_ms` to `end_ms` (both included).
pub fn flight_data(recording: &FlightRecording, start_ms: i64, end_ms: i64) -> Option<FlightData>;
```

Regeln für `detect`:
- **Werte für die Erkennung:** Schritte bis `gap_limit_s` werden auf 1 s interpoliert, längere bleiben Lücken. Die Geschwindigkeit ist die **Luftlinie** über ±2 s, damit das Zittern des GPS nicht als Fahrt zählt. Steigen ist die Höhenänderung über ±5 s, aus der Druckhöhe und sonst aus der GPS-Höhe. Am Rand und an Lücken wird das Fenster kürzer. Ist es kürzer als 2 s, fehlt der Wert (`None`).
- **Höhe über Grund:** GPS-Höhe minus Gelände. Sie fehlt ohne GPS-Höhe, bei `gps_is_ellipsoid` oder ohne Gelände an diesem Punkt.
- **Andere Dateien:** Alle Werte gehen durch einen `FlightPhaseDetector::new(DEFAULT_TAKEOFF_SPEED_MPS)`. Es zählen der erste Start und die letzte Landung. Ist der letzte Flug noch nicht gelandet, gilt die Ruhe am Ende und sonst der letzte Punkt. Bei mehr als einem Start ist der Hinweis `SeveralTakeoffs`. Ohne Start gilt alles, mit `NoTakeoff`.
- **Ruhe am Ende:** die längste Folge ruhiger Werte (`is_calm`) bis zum letzten Wert, ohne Lücke. Sie muss mindestens `END_REST_S` dauern und nach dem Start beginnen.
- **Sky-Dateien:** erster bis letzter Punkt, dazu die Ruhe am Ende, Hinweis `Detected`. Mit `no_takeoff_mark` gilt alles ohne diese Regel, Hinweis `MarkedNoTakeoff`.
- Zeiten werden auf den nächsten echten Punkt gesetzt. `end_ms > start_ms` gilt immer. Geht das nicht auf, gilt alles mit `NoTakeoff`.

Regeln für `flight_data`:
- Die Höhenquelle richtet sich nach allen gültigen Punkten der Aufzeichnung, nicht nur nach dem Ausschnitt.
- Fürs Steigen werden Fenster von 10 s (Druck) oder 20 s (GPS) verglichen. Sie beginnen an jedem Punkt. Die Höhe am Ende des Fensters wird zwischen den zwei Punkten daneben interpoliert. Ein Fenster mit einer Lücke über `gap_limit_s` zählt nicht.

- [ ] **Step 1: Fehlschlagende Tests für `detect` schreiben.** Die Toleranz ist ±5 s, wenn nichts anderes dasteht. Ohne Gelände heißt `NoTerrain`.
  - `gaggle_file`: Start bei 107 s, Landung bei 742 s (Beginn der Ruhe), `Detected`. Mit `FlatTerrain(720.0)` beginnt der Flug beim ersten Punkt, weil der Startplatz mehr als 20 m über dem Gelände liegt. Die Landung bleibt gleich.
  - `rest_of_nine_seconds_is_no_landing`: Mit 9 s Ruhe am Ende ist die Landung der letzte Punkt. Dasselbe gilt bei 7 s Ruhe, 15 s ohne Punkte und wieder 7 s Ruhe.
  - `sky_file_ends_at_rest`: `sky.igc` beginnt genau am ersten Punkt und endet 12 s vor dem letzten. Ohne Ruhe endet der Flug genau am letzten Punkt. `sky-no-takeoff.igc` gibt genau den ersten und letzten Punkt und `MarkedNoTakeoff` zurück.
  - `points_every_five_seconds` (Review Focus 2): `gaggle.igc` mit jedem fünften Punkt und 90 s Ruhe am Ende ergibt Start und Landung mit ±10 s.
  - `ellipsoid_altitude_still_lands` (Review Focus 3): Der Flug liegt 50 m über `FlatTerrain`, dazu `HFALGALTGPS:ELL` und 60 s Ruhe am Ende. Erwartet wird die Landung am Beginn der Ruhe. Derselbe Flug mit `GEO` endet am letzten Punkt.
  - `soaring_is_no_rest`: Der Flug endet mit 40 s bei 0,5 m/s Fahrt und 80 m über `FlatTerrain`. Er endet am letzten Punkt.
  - `several_takeoffs`: Zwei Flüge mit 120 s Ruhe dazwischen gehen vom ersten Start bis zur zweiten Landung, Hinweis `SeveralTakeoffs`.
  - `no_takeoff_uses_everything`: Zu Fuß mit 1,5 m/s ergibt genau den ersten und letzten Punkt, Hinweis `NoTakeoff`.
- [ ] **Step 2: Fehlschlagende Tests für `flight_data` schreiben.**
  - `never_mixes_altitudes`: Sind alle GPS-Höhen 0, kommt `Pressure`. Ist nur eine GPS-Höhe ungleich 0, kommt `Gps`, auch wenn der Ausschnitt nur Nullen enthält. Sind beide überall 0, sind Höhen und Steigen `None`.
  - `climb_over_ten_seconds_from_pressure`: 20 s mit +2 m/s und 20 s mit −3 m/s ergeben `max_climb_mps == 2.0` und `min_climb_mps == -3.0` (±0.05), Quelle `Pressure`. Nur mit GPS-Höhe kommt die Quelle `Gps`. 15 s lange Flüge geben dann für beide Werte `None`, mit Druckhöhe nicht.
  - `no_mean_across_a_gap`: Zwischen zwei ebenen Teilen fehlen 30 s, dabei sind es 300 m Höhenunterschied. Erwartet werden `0.0` und `0.0`.
  - `only_sink`: Durchgehend −1 m/s ergibt `max_climb_mps == -1.0` (±0.05).
  - `distances_and_speed`: 100 s nach Norden und 100 s zurück, jeweils mit 10 m/s, ergeben 2000 m Strecke (±1 %), eine Luftlinie unter 1 m und 10 m/s im Schnitt (±1 %).
  - `needs_two_points`: Ein Ausschnitt mit einem Punkt ergibt `None`.
- [ ] **Step 3:** `cargo test -p flight-core` → die neuen Tests kompilieren nicht, weil die Module fehlen.
- [ ] **Step 4: Umsetzen** nach den Regeln oben.
- [ ] **Step 5:** `cargo test -p flight-core -p vario-engine` → PASS. `cargo clippy -p flight-core --all-targets -- -D warnings` ist sauber.
- [ ] **Step 6: Commit** `Find takeoff and landing of a finished flight and compute its data`

### Task 3: Tourart „Flug“

**Files:**
- Modify: `crates/core-track/src/model.rs`, `crates/core-track/src/params.rs`, `crates/core-app/src/{app.rs,error.rs,package.rs,tour_import.rs}`, `apps/base/src-tauri/src/transfer.rs` (Selbsttest), `apps/base/ui/src/{api.ts,i18n/de.ts}`
- Test: `core-track` (im Modul), `crates/core-app/tests/{app.rs,tour_import.rs}`

**Interfaces (Produces):**
- `Activity::Flight`, gespeichert als `"flight"`. `Activity::ALL: [Activity; 6]` und neu `Activity::TOURS: [Activity; 5]` (ohne `Flight`).
- `AppError::FlightActivity` mit dem Code `flight_activity`.
- TypeScript: `Activity` enthält `"flight"`. `ACTIVITIES` bleibt bei fünf Einträgen und ist weiter die Auswahl für Aufnahme und GPX. Neu ist der Text `activity.flight` = „Flug“.

`location_interval_ms` ist für `Flight` 1000. `StatsParams::for_activity(Flight)` nimmt die Werte von `Other`. Keins von beiden wird für Flüge benutzt. Der Selbsttest in `transfer.rs` geht `Activity::TOURS` durch.

- [ ] **Step 1: Fehlschlagende Tests schreiben.**
  - `flight_is_no_tour_activity`: `"flight".parse() == Ok(Activity::Flight)`, und `TOURS` enthält `Flight` nicht.
  - `flights_cannot_be_recorded_or_chosen`: `start_recording(Flight)`, `import_gpx(xml, Some(Flight))`, `set_track_activity(tour, Flight)` und `set_section_activity(tour, 0, Flight)` geben alle den Code `flight_activity` zurück. Die Tour bleibt unverändert.
  - `a_flight_keeps_its_activity`: Für einen mit `Storage::import_track_with_ids(…, Activity::Flight, …)` angelegten Flug (als Modultest) geben beide Setter mit `Hike` den Code `flight_activity` zurück. Auch ein Tourpaket mit seiner Kennung wird mit diesem Code abgelehnt (alle drei `ImportMode`).
  - `package_with_flight_is_refused`: Ein Paket, in dem die Tour oder ein Abschnitt die Art `flight` hat, gibt den Code von `AppError::TourPackage` zurück. Danach ist nichts gespeichert, und `media/` ist leer.
- [ ] **Step 2:** `cargo test -p core-track -p core-app` → kompiliert nicht (`Activity::Flight` fehlt).
- [ ] **Step 3: Umsetzen.** Die Prüfungen liegen in `core-app`, damit sie auch für Trail über die FFI gelten. Alle `match` auf `Activity` ergänzen.
- [ ] **Step 4:** `cargo test -p core-track -p core-gpx -p core-app -p core-ffi` → PASS. `pnpm build` läuft durch.
- [ ] **Step 5: Commit** `Add flights as a kind of tour that only imports create`

### Task 4: Speicher für Flüge

**Files:**
- Create: `crates/core-storage/src/flights.rs`, `crates/core-storage/tests/flights.rs`
- Modify: `crates/core-storage/src/{migrations.rs,lib.rs,storage.rs,media.rs}`, `crates/core-storage/tests/transfer.rs` (erwartet Version 8)

**Interfaces (Produces):**
```sql
CREATE TABLE flights (
    track_id BLOB PRIMARY KEY NOT NULL REFERENCES tracks(id) ON DELETE CASCADE,
    by_hand INTEGER NOT NULL, confirmed INTEGER NOT NULL,
    date TEXT, start_ms INTEGER, duration_s INTEGER,      -- entered by hand
    pilot TEXT, glider TEXT, launch TEXT, launch_text TEXT,
    takeoff_site TEXT, landing_site TEXT,
    active BLOB, data_json TEXT, edited_at INTEGER NOT NULL
) STRICT;
CREATE TABLE flight_recordings (
    seq INTEGER PRIMARY KEY AUTOINCREMENT, id BLOB UNIQUE NOT NULL, sha256 BLOB NOT NULL,
    track_id BLOB, waiting INTEGER NOT NULL, asked BLOB, deleted INTEGER NOT NULL,
    file_name TEXT NOT NULL, device TEXT, pilot TEXT, glider TEXT, damaged INTEGER NOT NULL,
    first_ms INTEGER NOT NULL, last_ms INTEGER NOT NULL,
    detected_start_ms INTEGER NOT NULL, detected_end_ms INTEGER NOT NULL, note TEXT NOT NULL,
    start_ms INTEGER, end_ms INTEGER                      -- corrected, both or neither
) STRICT;
CREATE TABLE flight_apart (recording_id BLOB NOT NULL, track_id BLOB NOT NULL,
    PRIMARY KEY (recording_id, track_id)) STRICT;
```
```rust
#[serde(tag = "kind", content = "text", rename_all = "snake_case")]
pub enum Launch { Hill, Winch, Other(String) }
pub struct FlightFields { pub pilot: Option<String>, pub glider: Option<String>, pub launch: Option<Launch>,
                          pub takeoff_site: Option<String>, pub landing_site: Option<String> } // Default
pub struct HandTime { pub date: String, pub start_ms: Option<i64>, pub duration_s: Option<u32> }
pub struct FlightRow { pub track_id: Uuid, pub by_hand: bool, pub confirmed: bool, pub hand: Option<HandTime>,
                       pub fields: FlightFields, pub active: Option<Uuid>, pub data_json: Option<String>, pub edited_at: i64 }
pub struct RecordingRow { /* one field per column; corrected: Option<(i64, i64)> */ }
impl RecordingRow { pub fn times(&self) -> (i64, i64); } // corrected, else detected
impl Storage {
    pub fn put_flight(&mut self, row: &FlightRow) -> Result<(), StorageError>;            // insert or replace by track_id
    pub fn flight(&self, track: Uuid) -> Result<Option<FlightRow>, StorageError>;         // live only
    pub fn flights(&self) -> Result<Vec<FlightRow>, StorageError>;                        // live only
    pub fn last_edited_flight(&self) -> Result<Option<FlightRow>, StorageError>;          // live; greatest edited_at, then track_id
    pub fn add_recording(&mut self, row: &RecordingRow) -> Result<(), StorageError>;      // assigns seq; row.seq is ignored
    pub fn update_recording(&mut self, row: &RecordingRow) -> Result<(), StorageError>;   // by id; keeps seq
    pub fn recording(&self, id: Uuid) -> Result<Option<RecordingRow>, StorageError>;      // deleted ones too
    pub fn recordings(&self) -> Result<Vec<RecordingRow>, StorageError>;                  // not deleted, by seq
    pub fn set_apart(&mut self, recording: Uuid, track: Uuid) -> Result<(), StorageError>;
    pub fn clear_apart(&mut self, recording: Uuid) -> Result<(), StorageError>;
    pub fn is_apart(&self, recording: Uuid, track: Uuid) -> Result<bool, StorageError>;
    pub fn move_media(&mut self, from: Uuid, to: Uuid, now_ms: i64) -> Result<(), StorageError>; // to the whole track
    /// Activities of each live track, rests left out; the track's own one if no section is left.
    pub fn track_activities(&self) -> Result<HashMap<Uuid, Vec<Activity>>, StorageError>;
}
```
`delete_track` setzt in derselben Transaktion bei allen Aufzeichnungen dieser Tour `deleted = 1, waiting = 0, asked = NULL`. `replace_segments` muss auch mit null Abschnitten funktionieren.

- [ ] **Step 1: Fehlschlagende Tests schreiben.**
  - `migration_8_only_adds`: Eine Datenbank mit `user_version` 7 und Tour, Abschnitt, Punkt, Foto und Einstellung. Die Einträge in `sqlite_master` und alle Zeilen der alten Tabellen sind vor und nach dem Öffnen gleich. Danach ist die Version 8.
  - `flights_and_recordings_come_back`: Beide Zeilen kommen gleich zurück, auch `Launch::Other("Motor".into())`, `hand` mit nur einem Datum und `None` in allen optionalen Feldern. `times()` gibt erst die erkannten und dann die korrigierten Zeiten zurück.
  - `recordings_keep_their_order`: Zwei Aufzeichnungen, zuerst die mit der größeren ID. `recordings()` nennt sie in der Reihenfolge, in der sie hinzukamen. Daran ändert auch `update_recording` nichts.
  - `deleting_marks_recordings`: Nach `delete_track` ist `flight()` `None`, `recordings()` leer, und `recording(id)` hat `deleted == true` und `waiting == false`.
  - `last_edited_skips_deleted`: Nach dem Löschen des zuletzt bearbeiteten Flugs kommt der davor.
  - `media_move_and_empty_tracks`: `move_media` behält ID, Text und Ort des Mediums und setzt `segment_id` auf `None`. Danach löscht `delete_track(from)` das Medium nicht mit. Nach `replace_segments` mit null Abschnitten hängt ein Foto des alten Abschnitts an der ganzen Tour, und `load_track` hat keine Punkte.
  - `activities_leave_rests_out`: Wandern, Pause und MTB ergeben `{Hike, Mtb}`. Eine Tour ohne Abschnitte ergibt ihre eigene Art.
- [ ] **Step 2:** `cargo test -p core-storage` → kompiliert nicht.
- [ ] **Step 3: Umsetzen.** Schreibende Funktionen mit mehreren Befehlen nutzen `atomic()`, damit sie auch in `transaction` laufen.
- [ ] **Step 4:** `cargo test -p core-storage -p core-app` → PASS.
- [ ] **Step 5: Commit** `Store flights, their recordings and answered pairs`

### Task 5: Flüge von Hand, Felder, Startwert und Übersicht

**Files:**
- Create: `crates/core-app/src/flights/mod.rs`, `crates/core-app/src/flights/logbook.rs`, `crates/core-app/tests/flights_logbook.rs`
- Modify: `crates/core-app/src/{app.rs,error.rs,lib.rs}`, `crates/core-app/Cargo.toml` (`flight-core`), bei Bedarf `crates/core-app/src/{photos.rs,media.rs}`

**Interfaces:**
- Consumes: Task 4, `FlightData` aus Task 2
- Produces:
```rust
pub struct FlightEntry { pub id: Uuid, pub confirmed: bool, pub has_track: bool, pub start_ms: Option<i64>,
    pub date: Option<String>, pub duration_s: Option<u32>, pub takeoff_site: Option<String> }
pub struct StartValue { pub flights: u32, pub minutes: Option<u32> }          // Default: 0, None
pub struct FlightQuestion { pub recording: Uuid, pub label: String, pub start_ms: i64, pub end_ms: i64, pub flight: Uuid }
pub struct ToursOverview { pub tracks: Vec<TrackRecord>, pub activities: HashMap<Uuid, Vec<Activity>>,
    pub flights: Vec<FlightEntry>, pub questions: Vec<FlightQuestion>, pub start_value: StartValue }
pub struct RecordingInfo { pub id: Uuid, pub label: String, pub active: bool, pub start_ms: i64, pub end_ms: i64,
    pub first_ms: i64, pub last_ms: i64, pub corrected: bool, pub note: TimesNote, pub damaged: u32 }
pub struct FlightProfilePoint { pub time_ms: i64, pub lat: f64, pub lon: f64, pub ele: Option<f64> }
pub struct FlightDetail { pub entry: FlightEntry, pub by_hand: bool, pub hand: Option<HandTime>, pub fields: FlightFields,
    pub recordings: Vec<RecordingInfo>, pub data: Option<FlightData>, pub profile: Vec<FlightProfilePoint> }
// new field: TrackDetail { …, pub flight: Option<FlightDetail> }

#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum FlightChange { Pilot(String), Glider(String), Launch(Option<Launch>),
    TakeoffSite(String), LandingSite(String), Hand(HandTime) }

impl App {
    pub fn tours_overview(&self) -> Result<ToursOverview, AppError>;   // one lock for all of it
    pub fn add_flight(&self, hand: HandTime) -> Result<Uuid, AppError>;
    pub fn change_flight(&self, id: Uuid, change: FlightChange) -> Result<(), AppError>;
    pub fn set_start_value(&self, value: StartValue) -> Result<(), AppError>;
}
/// Fields of a new flight: from the file, else (always for the launch) from the last edited flight.
pub(crate) fn prefilled(storage: &Storage, pilot: Option<&str>, glider: Option<&str>) -> Result<FlightFields, StorageError>;
```
- Neuer Fehler: `AppError::FlightInvalid(&'static str)` mit dem Code `flight_invalid`.
- `label` ist das Gerät, sonst der Dateiname, sonst „IGC“. `tracks` enthält dieselben Touren wie `list_tracks`. Nicht bestätigte Flüge sind dabei, wartende Aufzeichnungen ohne Flug nicht.
- **Zeiten in `FlightEntry`:** Mit Aufzeichnung kommen Beginn und Dauer aus ihr, und `date` ist `None`. Sonst kommen alle drei aus `hand`.
- **Eingaben:** Texte werden an den Rändern gekürzt, leere sind `None`. `Launch::Other` mit leerem Text wird zu `None`. Ein Datum muss es wirklich geben. Die Dauer liegt zwischen 1 s und 24 h. Der Startwert ist höchstens 100000 Flüge und 6000000 Minuten groß und liegt als JSON in der Einstellung `flight_start_value`. Alles andere ergibt `flight_invalid`.
- `Hand` geht auch bei Flügen mit Aufzeichnung, aber nur wenn `by_hand` gilt. Der Wert wirkt erst wieder ohne Aufzeichnung. Nicht bestätigte Flüge lehnen `change_flight` und `rename_track` mit `flight_invalid` ab. So kann beim Zusammenlegen (Task 7) keine Eingabe verloren gehen. Jede Änderung setzt `edited_at`.
- Für Flüge gibt es kein `dem_stats`. `profile` kommt aus den gespeicherten Punkten. Die Originaldatei wird dafür nicht gelesen. `export_gpx` gibt bei Flügen `flight_activity` zurück.

- [ ] **Step 1: Fehlschlagende Tests schreiben.**
  - `a_flight_needs_only_a_date`: `add_flight` mit `2026-11-08` ergibt `start_ms == None`, `duration_s == None`, `has_track == false` und `confirmed == true`. Auch der `TrackRecord` ist da, und `line` ist leer. `2026-02-30`, `""`, die Dauer 0 und die Dauer 86401 geben `flight_invalid` zurück und speichern nichts.
  - `flights_without_track_have_photos_and_notes`: Ein Foto mit GPS im EXIF, eins ohne und eine Notiz lassen sich anlegen. Alle drei stehen in `media`. Löschen entfernt den Flug und ihre Dateien.
  - `fields_are_prefilled_once`: Flug A bekommt Pilot, Schirm und Hangstart. Danach hat Flug B diese drei Werte und keine Plätze. Ändert man B, bleibt A gleich. Ändert man danach A, übernimmt Flug C die Werte von A.
  - `one_change_leaves_the_rest`: Nach `Pilot(" Alex ")` und `TakeoffSite("Sonnenkopf")` sind beide gespeichert, `Alex` ohne Leerzeichen. `Pilot("")` ergibt `None`.
  - `overview_has_everything`: Eine Tour mit Wandern und MTB und ein Flug. Die Tour hat beide Arten, `activities[flug] == [Flight]`, und `flights` enthält genau den Flug. Der Startwert `{10, Some(150)}` ist auch nach dem erneuten Öffnen da.
  - `a_flight_has_no_gpx`: `export_gpx` gibt `flight_activity` zurück.
- [ ] **Step 2:** `cargo test -p core-app --test flights_logbook` → kompiliert nicht.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-app -p core-ffi` → PASS.
- [ ] **Step 5: Commit** `Add flights by hand, logbook fields and one overview for the list`

### Task 6: IGC importieren, Originale aufbewahren und löschen

**Files:**
- Create: `crates/core-app/src/flights/files.rs`, `crates/core-app/src/flights/import.rs`, `crates/core-app/tests/flights_import.rs`
- Modify: `crates/core-app/src/{app.rs,error.rs,lib.rs}`, `crates/core-app/src/flights/mod.rs`

**Interfaces:**
- Consumes: Tasks 1, 2, 4 und 5, `Storage::{transaction, lasting}`, `sync_dir`, `shared.before_commit`
- Produces:
```rust
pub const FLIGHTS_DIR: &str = "flights";
pub const MAX_IGC_BYTES: u64 = 16 * 1024 * 1024;
/// UUID version 8 (RFC 9562) from the first 16 bytes of the SHA-256.
pub fn recording_id(sha256: &[u8; 32]) -> Uuid;
pub enum FlightMode { Default, Recreate }                        // serde snake_case
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FlightImport {
    Imported { flight: Uuid },
    Waiting { recording: Uuid },                                  // used from Task 7 on
    Known { flight: Option<Uuid> },                               // None while it waits
    Deleted { recording: Uuid, start_ms: i64 },
}
impl App {
    pub fn import_flight(&self, path: &Path, mode: FlightMode) -> Result<FlightImport, AppError>;
    pub fn import_flight_bytes(&self, bytes: &[u8], file_name: &str, mode: FlightMode) -> Result<FlightImport, AppError>;
    pub fn export_igc(&self, flight: Uuid) -> Result<Vec<u8>, AppError>;  // of the active recording
}
// files.rs
pub(crate) fn store(data_dir: &Path, id: Uuid, bytes: &[u8]) -> Result<(), AppError>;
pub(crate) fn load(data_dir: &Path, row: &RecordingRow) -> Result<Vec<u8>, AppError>; // checks the SHA-256
pub(crate) fn sweep(data_dir: &Path, storage: &Storage);
// import.rs; both run inside a transaction
/// Writes the track, `data_json` and `active` together; `None` leaves the flight without a track.
pub(crate) fn apply_recording(storage: &mut Storage, flight: Uuid,
    chosen: Option<(&RecordingRow, &FlightRecording)>, now_ms: i64) -> Result<(), AppError>;
pub(crate) fn create_flight(storage: &mut Storage, row: &RecordingRow, recording: &FlightRecording,
    confirmed: bool, now_ms: i64) -> Result<Uuid, AppError>;
```
- **Fehlercodes:** `flight_no_date`, `flight_too_few_points`, `flight_too_large`, `flight_file` (Original fehlt, ist verändert oder nicht schreibbar).
- **Ablauf:** Größe prüfen und höchstens `MAX_IGC_BYTES + 1` Bytes lesen, dann parsen und die Zeiten **ohne** Sperre erkennen. Ein eigener Mutex `flight_files` in `Shared` wird vor `inner` genommen und gilt vom Nachsehen in der Datenbank bis nach der Transaktion. Erst schreibt `store` die Datei sicher (temporäre Datei, `sync_all`, umbenennen, `sync_dir`). Dann folgt eine Transaktion in `lasting`. Wurde sie sicher zurückgerollt (`rolled_back`) und ist die Aufzeichnung nicht gespeichert, wird die neue Datei wieder gelöscht, sonst bleibt sie.
- **Gelände:** Ein `Terrain` über `maps.store().elevation`, Fehler gelten als unbekannt. Im Speicher stehen nur die erkannten Zeiten. Spätere Änderungen an den Regionen wirken deshalb nicht.
- **Track:** ein Abschnitt mit den Punkten von `times()`. `ele` kommt aus `altitude_source`, die Statistik ist `TrackStats::default()`, der Name `None`. `MarkedNoTakeoff` gibt einen nicht bestätigten Flug.
- **Bekannte Datei:** ändert keine Zeile. Ist ihre Aufzeichnung nicht gelöscht und fehlt das Original oder ist es verändert, schreibt Base es neu (Review Focus 5). Eine gelöschte Datei ergibt `Deleted`, dabei wird keine Datei geschrieben. `Recreate` gibt der Zeile neu erkannte Zeiten, den neuen Dateinamen und keine Korrektur, ruft `clear_apart` auf und legt den Flug wie bei einer neuen Datei an.
- **Löschen:** `App::delete_track` nimmt ebenfalls zuerst `flight_files` und löscht die Originale erst nach der Transaktion. Scheitert das, räumt `sweep` später auf.
- **`sweep`** läuft nur in `App::open`. Es löscht in `flights/` nur `<uuid>.igc`, deren Zeile als gelöscht markiert ist, und liegen gebliebene temporäre Dateien des eigenen Musters; `<uuid>.igc` ganz ohne Zeile bleibt (geändert im Bau, vom Nutzer am 2026-12-02 bestätigt). Lassen sich die Zeilen nicht lesen, löscht es nichts. Andere Dateien bleiben.

- [ ] **Step 1: Fehlschlagende Tests schreiben.** Wo es geht, mit `fixtures/flights`.
  - `recording_id_is_fixed`: Der SHA-256 der leeren Eingabe ergibt `e3b0c442-98fc-8c14-9afb-f4c8996fb924`.
  - `an_igc_file_becomes_a_flight`: Für `gaggle.igc` sind Pilot und Schirm gefüllt und `launch` ist `None`. Es gibt eine ausgewählte Aufzeichnung, einen Abschnitt und `note == Detected`. `data.altitude_source == Gps`. `profile` hat so viele Punkte wie die Linie. Das Original und `export_igc` sind Byte für Byte gleich der Eingabe, auch nach erneutem Öffnen.
  - `same_file_changes_nothing`: Der zweite Import mit anderem Dateinamen ergibt `Known` mit demselben Flug. Felder, Name, `updated_at_ms` und Dateiname bleiben gleich.
  - `damaged_lines_are_counted`: `damaged.igc` ergibt `recordings[0].damaged == 3`.
  - `refused_files_leave_nothing`: kein Datum, ein Punkt und 16 MiB + 1 ergeben die drei Codes. Danach ist `flights/` leer. Der Dateiname `../../x.igc` schreibt nur `flights/<id>.igc`.
  - `marked_files_are_not_confirmed`: `sky-no-takeoff.igc` ergibt `confirmed == false`, und der Flug hat einen Track über die ganze Aufzeichnung. `rename_track` und `change_flight` geben `flight_invalid` zurück.
  - `nothing_is_left_after_a_failed_commit` (im Modul, mit `before_commit`): Nach dem Fehler gibt es weder Flug noch Aufzeichnung noch Datei, und der nächste Import klappt. Ein zweiter Test lässt `store` scheitern (`flights` ist eine Datei statt eines Ordners). Das ergibt `flight_file` und keine Zeile. Dieser Fall steht auch für einen vollen Speicher.
  - `a_file_without_a_row_is_swept`: Vor dem Öffnen liegen eine fremde `<uuid>.igc`, eine temporäre Datei, `notes.txt` und ein gültiges Original im Ordner. Danach sind nur noch die letzten beiden da.
  - `deleting_takes_the_originals`: Nach dem Löschen ist die Datei weg. Erneuter Import ergibt `Deleted` mit `start_ms` des Flugs und schreibt nichts. `Recreate` legt genau einen neuen Flug mit neuer Kennung an, ohne alte Plätze, Fotos und Notizen.
  - `a_missing_original_comes_back` (Review Focus 5): Nach dem Löschen der Datei gibt es `tours_overview` und `track_detail` weiter, und `export_igc` ergibt `flight_file`. Dasselbe gilt nach einem geänderten Byte. Beide Male stellt ein neuer Import das Original her (`Known`).
- [ ] **Step 2:** `cargo test -p core-app flights` → kompiliert nicht.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-app` → PASS.
- [ ] **Step 5: Commit** `Import IGC files as flights and keep the originals`

### Task 7: Derselbe Flug, Auswahl, Trennen, Korrigieren, Bestätigen

**Files:**
- Create: `crates/core-app/src/flights/same.rs`, `crates/core-app/tests/flights_same.rs`
- Modify: `crates/core-app/src/flights/{mod.rs,import.rs,logbook.rs}`, `crates/core-app/src/{app.rs,error.rs}`

**Interfaces:**
- Consumes: `apply_recording`, `create_flight`, `files::load`, `Storage::{set_apart, is_apart, move_media}`
- Produces:
```rust
impl App {
    /// `flight` is the one the question named; otherwise `flight_question_changed`.
    pub fn answer_flight_question(&self, recording: Uuid, flight: Uuid, same: bool) -> Result<Uuid, AppError>; // flight it is in now
    pub fn choose_recording(&self, flight: Uuid, recording: Uuid) -> Result<(), AppError>;
    pub fn detach_recording(&self, flight: Uuid, recording: Uuid) -> Result<Uuid, AppError>;                  // the new flight
    pub fn set_recording_times(&self, flight: Uuid, recording: Uuid, times: Option<(i64, i64)>) -> Result<(), AppError>; // None: detected ones
    pub fn confirm_flight(&self, flight: Uuid) -> Result<(), AppError>;
}
/// At least half of the shorter one; spans are (start_ms, end_ms).
pub(crate) fn overlaps_enough(a: (i64, i64), b: (i64, i64)) -> bool;
/// Decides every waiting recording anew, oldest first. Runs inside the caller's transaction.
pub(crate) fn settle(storage: &mut Storage, data_dir: &Path, now_ms: i64) -> Result<(), AppError>;
```
- **Neuer Code:** `flight_question_changed`.
- **Kandidaten** sind bestätigte Flüge mit bekannter Zeit, außer verneinten Paaren (`is_apart`). Bei Flügen mit Aufzeichnung gilt die Zeit der ausgewählten, sonst Startzeit und Dauer von Hand. Es gewinnt die größte Überschneidung, bei Gleichstand der früher begonnene und dann die kleinere Kennung.
- **`settle`** geht die wartenden Aufzeichnungen nach `seq` durch. Überschneidet sich eine genug mit einer älteren, die nach diesem Durchgang noch wartet, hat sie keine Frage (`asked = NULL`). Gibt es einen Kandidaten, ist er `asked`. Sonst wird sie ein eigener Flug: `create_flight(confirmed: true)` oder, wenn sie schon einen unbestätigten Flug hat, `confirmed = true`. Lässt sich ein Original nicht lesen, bleibt diese Aufzeichnung ohne Frage wartend, und der Aufruf geht weiter. Der nächste `settle` versucht es wieder.
- `settle` läuft in derselben Transaktion nach Import, Antwort, Löschen, Auswahl, Trennen, Korrektur, Bestätigen, `add_flight` und `FlightChange::Hand`, außerdem in `App::open` nach `sweep`. Scheitert es dort, öffnet sich die App trotzdem, und der nächste Aufruf versucht es wieder. Ein neuer Import wird zuerst wartend gespeichert. Unbestätigte Flüge aus `MarkedNoTakeoff` warten nicht. `questions` enthält nur Aufzeichnungen mit `asked`.
- **„Ja“** hängt die Aufzeichnung an den Flug. Hatte er keine, wird sie ausgewählt. `hand`, Felder und Name bleiben. Gehörte sie schon zu einem unbestätigten Flug, ziehen dessen Fotos und Notizen vorher mit `move_media` um. Danach wird nur diese Hülle gelöscht. Die Aufzeichnung und ihr Original bleiben dabei erhalten. **„Nein“** ruft `set_apart` auf und macht sie direkt zu einem eigenen Flug, ohne nach einem weiteren zu fragen.
- **Bestätigen** setzt die Aufzeichnung auf wartend und ruft `settle` auf. Bis zu einer Antwort bleibt der Flug unbestätigt sichtbar. Mit einer offenen Frage ändert ein zweites Bestätigen nichts. Nur unbestätigte Flüge lassen sich bestätigen, sonst `flight_invalid`.
- **Trennen** legt mit `create_flight(confirmed: true)` einen neuen Flug an und ruft `set_apart` für den alten auf. Über ihn wird nicht gefragt. War die Aufzeichnung ausgewählt, gilt danach die mit der kleinsten `seq`. War es die letzte, geht es nur bei `by_hand`, sonst `flight_invalid`.
- **Korrigieren:** `first_ms ≤ start < end ≤ last_ms` und mindestens 2 Punkte, sonst `flight_invalid`. Track und Flugdaten werden nur neu berechnet, wenn die Aufzeichnung ausgewählt ist. Unbestätigte Flüge lehnen Korrekturen ab.
- Gehört die Aufzeichnung nicht zum genannten Flug, kommt `flight_invalid`.

Korrektur, Auswahl und Trennen nehmen zuerst `flight_files`. Fehlt ein benötigtes Original, kommt `flight_file`, und nichts ändert sich.

- [ ] **Step 1: Fehlschlagende Tests schreiben.** `A` ist der Flug aus `gaggle.igc`, `B` die Aufzeichnung aus `second.igc`.
  - `half_of_the_shorter_one`: `(0,100)` und `(50,400)` überschneiden sich genug, `(0,100)` und `(51,400)` nicht. Nur berührende Zeiten genügen nie.
  - `the_second_device_waits`: Der Import ergibt `Waiting`. Es gibt einen Flug und eine Frage zu A. Das Original liegt auf der Platte. Nach erneutem Öffnen ist beides gleich, und noch einmal importiert ergibt B `Known { flight: None }`.
  - `yes_keeps_choice_and_entries`: A hat einen Namen, einen Startplatz, ein Foto am Abschnitt und eine Notiz. Nach „Ja“ gibt es einen Flug mit zwei Aufzeichnungen. Auswahl, Linie, Name, Felder, Foto und Notiz sind unverändert.
  - `no_makes_a_flight_and_never_asks_again`: Nach „Nein“ gibt es zwei Flüge und keine Frage, auch nach erneutem Öffnen. Bei zwei passenden Flügen wird nach „Nein“ nicht nach dem zweiten gefragt.
  - `the_largest_overlap_is_asked`: Von zwei Flügen von Hand nennt die Frage den mit der größeren Überschneidung.
  - `hand_flights_match_by_time`: Ein Flug von Hand, 13:01 bis 13:13 UTC, passt zu A. Nach „Ja“ kommen die Zeiten aus der Datei, und `hand` bleibt unverändert. Nach dem Trennen dieser letzten Aufzeichnung gelten wieder die Werte von Hand, und der Flug hat keinen Track mehr. Ein Flug nur mit Datum löst keine Frage aus.
  - `younger_files_wait_for_older_ones`: A, B und eine dritte Datei zur selben Zeit, deren Punkte um 4 s versetzt sind. Es gibt nur die Frage zu B. Nach „Nein“ kommt die zur dritten Datei. Sie nennt den Flug, der sich am meisten mit ihr überschneidet.
  - `a_changed_question_is_refused` (Review Focus 4): B wartet mit einer Frage zu A. Dann kommt mit `add_flight` ein Flug C dazu, der sich weniger mit B überschneidet. Nach dem Löschen von A nennt die Frage C. „Ja“ mit A ergibt `flight_question_changed`. B hängt weiter an keinem Flug, und C hat keine Aufzeichnung dazubekommen.
  - `without_a_match_it_becomes_a_flight`: Einmal wird A vor der Antwort gelöscht, einmal werden die Zeiten so korrigiert, dass sie nicht mehr passen. In beiden Fällen ist B danach ein eigener Flug und die Frage weg.
  - `choosing_replaces_track_and_data`: Nach der Wahl von B ist `climb_source == Pressure`, und der Track hat die Punkte von B. Felder, Fotos und Notizen bleiben. Jede Aufzeichnung behält ihre eigene Korrektur, auch wenn man hin- und herwechselt. Beide Originale sind Byte für Byte gleich.
  - `times_can_be_corrected_and_reset`: Eine gültige Korrektur ändert Dauer, Linie und `corrected`. `None` stellt die erkannten Zeiten her. Landung vor dem Start, eine Zeit außerhalb der Aufzeichnung und ein Ausschnitt mit einem Punkt ergeben `flight_invalid` und ändern nichts.
  - `detaching`: Nach „Ja“ wird die ausgewählte Aufzeichnung getrennt. Der neue Flug ist bestätigt und vorausgefüllt, der alte zeigt die übrige. Seine Fotos, Notizen und Felder bleiben, und es gibt keine Frage. Die letzte Aufzeichnung eines importierten Flugs lässt sich nicht trennen.
  - `marked_files_ask_on_confirming`: Ein Flug von Hand passt zu `sky-no-takeoff.igc`. Nach dem Import gibt es keine Frage, nach `confirm_flight` schon, und der Flug ist weiter unbestätigt. „Ja“ übernimmt Foto, Notiz und Aufzeichnung, und die Hülle ist weg. Derselbe Ablauf mit „Nein“ ergibt zwei bestätigte Flüge. Ohne passenden Flug bestätigt `confirm_flight` sofort.
  - `recreated_files_are_checked_again`: Eine mit `Recreate` neu angelegte Datei, die zu einem Flug passt, ergibt `Waiting`.
  - `an_unreadable_waiting_file_blocks_nothing`: Das Original von B fehlt, und A wird gelöscht. Das Löschen klappt, und B wartet weiter ohne Frage. Nach erneutem Import von B ist B ein Flug.
- [ ] **Step 2:** `cargo test -p core-app --test flights_same` → kompiliert nicht.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Jetzt alles prüfen:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings`
  - `cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors`

  Alles ist grün.
- [ ] **Step 5: Commit** `Ask whether two recordings are one flight and let the pilot choose`

### Task 8: Base: Befehle, Liste, Filter, Summe, Import und Rückfragen

**Files:**
- Create: `apps/base/src-tauri/src/flights.rs`, `apps/base/ui/src/tour-filter.ts`, `apps/base/ui/src/flight-log.ts` (zunächst Rückfragen und Startwert), `apps/base/ui/src/flight-selftest.ts`
- Modify: `apps/base/src-tauri/src/{main.rs,commands.rs,selftest.rs}`, `apps/base/ui/index.html`, `apps/base/ui/src/{api.ts,tours.ts,incoming.ts,main.ts,diagnostics.ts,style.css,i18n/de.ts}`

**Interfaces:**
- Consumes: alle `App`-Funktionen aus Task 5 bis 7
- Produces:
  - Tauri-Befehle: `tours_overview`, `flight_add`, `flight_change`, `flight_set_start_value`, `flight_import`, `flight_export_igc` (`id`, `path`), `flight_answer`, `flight_choose`, `flight_detach`, `flight_set_times`, `flight_confirm` und `selftest_flights`. Alles außer `selftest_flights` läuft über `blocking`. In `api.ts` heißen sie genauso in camelCase (`api.toursOverview`, `api.flightAdd`, …). `tracks_list` bleibt, aber `ToursPanel` benutzt `tours_overview`. Wo Selbsttests `api.tracksList` ersetzen, um die Liste aufzuhalten, ersetzen sie jetzt `api.toursOverview`.
  - `tour-filter.ts`:
```ts
export type KindFilter = "all" | Activity;
export type Period = { kind: "all" | "this_year" | "last_year" } | { kind: "range"; from: string; to: string }; // "" = open
export interface TourItem { record: TrackRecord; activities: Activity[]; flight: FlightEntry | null }
export interface Totals { flights: number; seconds: number; atLeast: boolean; before: StartValue | null }
export function dayOf(item: TourItem): string;          // local YYYY-MM-DD; a date without a time as it is
export function beginOf(item: TourItem): number;        // for sorting; a date without a time: local midnight
export function matches(item: TourItem, kind: KindFilter, period: Period, today: string): boolean;
export function totals(items: TourItem[], period: Period, today: string, start: StartValue): Totals;
```
  - `ToursPanel`: `item(id: string): TourItem | null`, `titleOfItem(item: TourItem): string`, `onOverview(handler: (overview: ToursOverview) => void): void` und `reveal(id: string): void`. `reveal` setzt beide Filter zurück, wenn der Eintrag sonst nicht zu sehen wäre. `trackTitle` und `startOf` werden überall durch `titleOfItem` und `beginOf` ersetzt, auch beim Zeitversatz für Fotos, in der Löschfrage und in `incoming.ts`.
  - Umgebungsvariable `OUTDOOR_SELFTEST_FLIGHTS=<ordner>`. Für die Datenordner gelten dieselben Regeln wie bei `OUTDOOR_SELFTEST_TOURS` (`asks_for_folders` in `selftest.rs` ergänzen).

Verhalten:
- **Elemente:** `#flight-add` neben `#track-import`, dann `#tour-kind`, `#tour-period` mit `#tour-from` und `#tour-to`, `#flight-total` und `#flight-questions`. Ohne eigenen Namen und Startplatz heißt ein Flug „Flug vom 14.11.2026“. „+ Flug“ ist bis Task 9 gesperrt.
- **Summe:** `matches` mit der Art `flight` und dem Zeitraum, nur bestätigte Flüge, ohne Rücksicht auf die offene Tour. `before` ist nur bei „Gesamter Zeitraum“ und mehr als 0 Flügen gesetzt. Dann fließt der Startwert in Anzahl und Flugzeit ein. `atLeast` gilt, wenn ein gezählter Flug keine Dauer hat oder `before` keine Minuten. „Ändern“ öffnet unter der Summe zwei Felder und „Speichern“. Die Flugzeit wird dort als `h:mm` eingegeben, leer heißt unbekannt. Ungültige Eingaben bleiben stehen, mit Fehlermeldung. Zu sehen ist der Bereich nur beim Filter „Flüge“.
- **Zweite Zeile:** `14.11.2026 · 0:18 h`, dazu gegebenenfalls „ohne Track“ und „Kein Start erkannt“. Ohne Dauer entfällt sie. Touren zeigen `stats.total_time_s`. Flüge ohne Track haben kein Kästchen.
- **Filter und Karte:** Die offene Tour steht immer in der Liste. `showOnMap` zeichnet sie und alle angehakten Touren, die zum Filter passen. `ticked` und `colors` ändern sich durch Filter nicht. Ein leerer Filter zeigt „Keine passenden Touren“ statt „Noch keine Touren“.
- **Import:** Der Dateidialog bietet auch `igc` an. Die Erweiterung wird ohne Rücksicht auf Groß- und Kleinschreibung erkannt. Beim Ergebnis `deleted` fragt Base „Der Flug vom … wurde in Base gelöscht. Neu anlegen?“ und importiert bei „Ja“ mit `recreate`. Die Zusammenfassung zählt importierte, schon vorhandene und wartende Flüge und nennt Fehlergründe wie bisher. Der zuletzt importierte Flug wird mit `reveal` ausgewählt. Fotos aus demselben Import kommen in diesen Flug. Warten alle Flüge, werden die Fotos wie bei einem Import ohne Tour übersprungen. Für jeden neuen Fehlercode gibt es einen deutschen Text.
- **„Anzeigen“** in `incoming.ts` ruft `reveal` auf, bevor es auswählt.
- **Rückfragen:** je Frage ein Eintrag wie „Ist ‚Flymaster,Test‘ (14.11.2026, 14:01–14:12) derselbe Flug wie ‚Sonnenkopf‘?“ mit „Ja, derselbe Flug“ und „Nein, eigener Flug“. Nach einem Klick sind beide Knöpfe gesperrt. Danach wird die Liste neu gelesen, der betroffene Flug neu geladen und bei Fehlern die Frage wieder freigegeben. `flight_question_changed` zeigt „Die Frage hat sich geändert.“ und die aktuelle Frage. Neues Laden der Liste nimmt nie den Fokus weg. Alle Texte aus Dateien und Feldern werden nur mit `textContent` gesetzt. Nach einer Antwort verschwundene Flüge (unbestätigte Hüllen) sind kein Fehler, offen ist dann der zurückgegebene Flug.

- [ ] **Step 1: Selbsttest schreiben, der noch scheitert.** `flightSelfTest(view, tours, dir)` gibt ein JSON mit einem Wert je Prüfung und `ok` aus. Klicks laufen über echte Mausereignisse wie in den vorhandenen Selbsttests.
  - `filter_rules` (reine Funktionen, heute ist `2026-12-01`): `this_year` enthält `2026-01-01`, aber nicht `2025-12-31`. `last_year` enthält `2025-12-31`. `range` schließt beide Tage ein, und `""` ist offen. Eine Tour mit Wandern und MTB passt zu beidem, nicht zu `flight`. Ein Datum ohne Uhrzeit behält seinen Tag.
  - `total_rules`: Zwei Flüge mit 600 s und 900 s und der Startwert `{10, 150}` ergeben 12 Flüge und 10500 s ohne `atLeast`. Mit `this_year` sind es 2 Flüge und 1500 s, `before == null`. Ohne Minuten im Startwert oder ohne Dauer bei einem Flug gilt `atLeast`. Ein unbestätigter Flug zählt nicht.
  - `start_value_first`: Ohne Flüge zeigt der Filter „Flüge“ die Summe. „Ändern“, 10 und `2:30` speichern ergibt „10 Flüge · 2:30 h“.
  - `import_all`: Alle fünf Dateien in einem Import. Danach gibt es vier Flüge, einen davon mit „Kein Start erkannt“, und eine Frage. Die Summe nennt 13 Flüge. Derselbe Import noch einmal ändert nichts und meldet „schon vorhanden“.
  - `question_survives_reload_and_focus`: Nach dem Neuladen der Seite ist die Frage noch da. Ein neues Laden der Liste lässt den Fokus im Datumsfeld.
  - `answers`: „Ja“ mit einem doppelten Klick schickt genau einen Aufruf. Danach sind es weiter vier Flüge und keine Frage.
  - `filters_keep_open_and_ticks`: Ein Flug ist offen, ein anderer angehakt. Der Filter „Wandern“ zeigt nur den offenen, und auf der Karte ist nur er. Mit „Alle“ ist der Haken wieder da und der andere Flug wieder auf der Karte.
  - `import_reveals`: Mit dem Filter „Wandern“ wird ein gelöschter Flug nach der Rückfrage neu angelegt. Danach stehen beide Filter auf „Alle“, und der Flug ist ausgewählt.
  - `broken_file_does_not_stop`: Eine IGC-Datei ohne Datum und `sky.igc` in einem Import. Die Meldung nennt den Grund und „schon vorhanden“. Die kaputte Datei schreibt der Selbsttest über den Test-Befehl `selftest_flight_file(name, text)` in den Datenordner, der nur mit `OUTDOOR_SELFTEST_FLIGHTS` arbeitet.
- [ ] **Step 2:** `pnpm build` → scheitert, weil `tour-filter.ts` und die Befehle fehlen.
- [ ] **Step 3: Umsetzen**, zuerst die Befehle und `tour-filter.ts`, dann `tours.ts`. Ein Rust-Test in `selftest.rs` prüft, dass `OUTDOOR_SELFTEST_FLIGHTS` ohne eigene Datenordner abgelehnt wird.
- [ ] **Step 4: Ausführen.** Erst `(cd apps/base/ui && pnpm build)`, `cargo build` und die Tests der Base-Crate. Dann diese drei Selbsttests, jeweils mit neuem `T` und den Variablen aus der README:
  - `OUTDOOR_SELFTEST_FLIGHTS=fixtures/flights`
  - `OUTDOOR_SELFTEST_TOURS=fixtures/tours/zugspitze-mini.zip`
  - `OUTDOOR_SELFTEST_TRANSFER=fixtures/tours/zugspitze-mini.zip`

  Überall steht `ok: true`.
- [ ] **Step 5: Commit** `Show flights in the list with filters, totals and questions`

### Task 9: Base: Flugbuch bearbeiten

**Files:**
- Create: `apps/base/ui/src/flight-edits.ts`
- Modify: `apps/base/ui/index.html`, `apps/base/ui/src/{flight-log.ts,flight-selftest.ts,diagnostics.ts,tours.ts,main.ts,style.css,i18n/de.ts}`
- Bei Bedarf: `apps/base/src-tauri/src/{commands.rs,selftest.rs}` (neue Modi von `OUTDOOR_SELFTEST_CLOSE`)

**Interfaces:**
- Consumes: Befehle aus Task 8, `DeleteHandler`, `FlushResult` aus `notes.ts`
- Produces:
```ts
/** Saves changes per flight in order. A newer value of a field replaces a waiting one. No DOM. */
export class FlightEdits {
  constructor(store: (id: string, change: FlightChange) => Promise<void>, changed: (id: string) => void);
  set(id: string, change: FlightChange): void;
  pending(id: string, field: FlightChange["field"]): FlightChange | undefined;  // failed ones too
  flush(timeoutMs: number): Promise<FlushResult>;                               // tries failed ones again
  settled(id: string): Promise<void>;
  forget(id: string): void;
  newEdits(): number;
}
// FlightLog, the class in flight-log.ts:
commit(): void;                                    // hands the typed value to FlightEdits
flush(timeoutMs: number): Promise<FlushResult>;    // commit(), then FlightEdits.flush()
newEdits(): number;
```
`TourTab` wird `"logbook" | "notes" | "sections"`.

Verhalten:
- **Reiter:** Flüge zeigen „Flugbuch“ und „Notizen“, Touren „Notizen“ und „Abschnitte“. Wer von einem Flug zu einer Tour wechselt und dessen Reiter dort nicht findet, landet bei „Notizen“, umgekehrt beim Flugbuch. Die Tour-Statistik und der Hinweis zum Geländemodell sind bei Flügen ausgeblendet. `#track-export` heißt bei Flügen „IGC speichern …“ (Dateiendung `igc`) und ist ohne Aufzeichnung ausgeblendet.
- **Felder:** Pilot, Schirm, Startart (leer, Hangstart, Windenschlepp, Andere mit Textfeld), Startplatz und Landeplatz. Flüge ohne Aufzeichnung haben auch Datum, Startzeit und Dauer (`h:mm`). Diese drei werden zusammen als ein `Hand`-Wert gespeichert. Gespeichert wird beim Verlassen eines Felds, beim Wechsel der Tour und des Bereichs und beim Schließen. Ein ungültiger Wert wird nicht gesendet, bleibt stehen und ist als Fehler markiert. Beim Schließen gilt er als nicht gespeichert. Neues Laden ersetzt nie, was gerade getippt wird oder noch nicht gespeichert ist. Scheitert das Speichern, bleibt die Eingabe erhalten, auch nach einem Wechsel der Tour.
- **Nach dem Speichern** lädt `changed` Liste und Flug neu, damit Titel, zweite Zeile, Summe und Rückfragen stimmen.
- **Schließen:** `answerClose` speichert gleichzeitig Notizen, `FlightLog.flush` und `tours.commitName()`. Alle haben zusammen `CLOSE_WAIT_MS`. Das Fenster bleibt einmal offen, wenn etwas davon scheitert. `warnedAt` vergleicht dann die Summe der Zähler `newEdits()` von Notizen, Flugbuch und Namen (neu: `ToursPanel.newEdits()`). Nach einer Zeitüberschreitung schließt das Fenster wie heute. Der Text nennt nicht mehr nur Notizen. „Anzeigen“ (`saveNote`) wartet auch auf `FlightLog.flush`.
- **Löschen:** Vor dem Löschen wartet es auf `settled(id)`, danach folgt `forget(id)`. Die Rückfrage sagt bei Flügen zusätzlich, wie viele originale IGC-Dateien gelöscht werden.
- **„+ Flug“** öffnet in der Seitenleiste ein Formular mit Datum (heute vorausgefüllt), Startzeit, Dauer, „Anlegen“ und „Abbrechen“. Nach „Anlegen“ wird der Flug mit `reveal` ausgewählt, und der Reiter Flugbuch ist offen. Ein doppelter Klick legt nur einen Flug an. Bei einem Fehler bleibt das Formular mit allen Eingaben offen.
- **Ortszeit:** Datum und Startzeit werden im Browser in Ortszeit umgerechnet. Ohne Startzeit werden sie nie zu einem Zeitpunkt. Korrekturen haben Sekunden (`step=1`). Geht ein Flug über Mitternacht, liegt die Landung am Folgetag, wenn ihre Uhrzeit vor der des Starts liegt. Wurde ein Zeitfeld nicht geändert, bleibt der genaue Wert in Millisekunden.
- **Aufzeichnungen:** je Aufzeichnung ein Auswahlknopf mit `label` und Zeiten, dazu „Vom Flug trennen“ mit Rückfrage. Trennen gibt es nur, wenn es erlaubt ist (mehr als eine oder von Hand angelegt). Zur ausgewählten gehören die Felder Start und Landung, „Zeiten ändern“ und, wenn sie korrigiert ist, „Erkannte Zeiten“.
- **Hinweise bei der ausgewählten Aufzeichnung:** bei `no_takeoff` „Start und Landung bitte prüfen“, außer die Zeiten sind korrigiert. Bei `several_takeoffs` „Mehrere Starts erkannt. Der Flug geht vom ersten Start bis zur letzten Landung.“ Bei `damaged > 0` steht dort „1 beschädigte Zeile übersprungen“ oder „{count} beschädigte Zeilen übersprungen“.
- **Unbestätigte Flüge** zeigen „Kein Start erkannt“ und „Als Flug bestätigen“. Name, Felder, Zeiten und Trennen sind gesperrt. Wartet eine Frage, steht statt des Knopfs „Bitte die Frage oben beantworten“.

- [ ] **Step 1: Selbsttest erweitern, der noch scheitert.**
  - `edits_rules` (reine Klasse mit angehaltenem `store`): Drei schnelle Werte für den Piloten ergeben höchstens zwei Aufrufe, und der letzte Wert kommt zuletzt an. Andere Felder gehen nicht verloren. Nach einem Fehler gibt `flush` `"failed"` zurück, und `pending` kennt den Wert noch. Der nächste `flush` gibt `"saved"` zurück. Hängt `store`, kommt `"timeout"`.
  - `hand_flight`: „+ Flug“ mit dem Datum `2026-11-08` und doppeltem Klick auf „Anlegen“ ergibt genau einen Flug. In der Liste steht keine Uhrzeit, aber „ohne Track“, und es gibt kein Kästchen. Die Summe sagt „mindestens“. Mit der Dauer `0:09` verschwindet es.
  - `title_follows_site`: Der Startplatz „Lindenberg“ ändert Titel und Liste. Ein eigener Name gilt vor dem Startplatz.
  - `typing_is_kept`: Während im Feld Landeplatz getippt wird, lädt `tours.received(id)` den Flug neu. Text, Cursor und Fokus bleiben. Direkt danach wird ein anderer Flug gewählt, und der Text steht in der Datenbank.
  - `failed_save_is_kept`: Das Speichern scheitert einmal, und man wechselt zu einem anderen Flug und zurück. Der Text steht noch da, und `flush` speichert ihn.
  - `choose_correct_detach`: Beim Flug mit zwei Aufzeichnungen wird die zweite gewählt, der Start um 30 s nach hinten gesetzt und wieder zurückgesetzt. Die Dauer ändert sich jeweils mit. Dann wird getrennt, und es gibt einen Flug mehr und keine Frage. Der Landeplatz des bisherigen Flugs bleibt dabei erhalten.
  - `confirm`: Beim unbestätigten Flug sind Name und Felder gesperrt. Nach „Als Flug bestätigen“ zählt er mit, und die Felder sind frei.
  - `delete_names_originals`: Die Löschfrage enthält „2 originale IGC-Dateien“ (Flug mit zwei Aufzeichnungen, vor dem Trennen, mit „Nein“ beantwortet).
  - `tabs_fit`: Beim Wechsel zwischen Flug und Tour ist nie ein Reiter offen, den es dort nicht gibt. Die Tour wird dafür aus `fixtures/gpx` importiert.
- [ ] **Step 2:** `pnpm build` → scheitert, weil `flight-edits.ts` fehlt.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4: Schließen prüfen.** `OUTDOOR_SELFTEST_CLOSE=<tourpaket.zip>;flight` ist ein neuer Modus. Er legt einen Flug an, tippt einen Startplatz und schließt sofort das Fenster. Danach steht der Text in der Datenbank. `flight_fail` lässt das Speichern scheitern. Das Fenster bleibt einmal offen, und der zweite Versuch schließt es.
- [ ] **Step 5: Ausführen.** `pnpm build` und `cargo build`. Dann `FLIGHTS`, `TOURS`, `TRANSFER` und `CLOSE` mit allen Modi. Überall `ok: true`. Bei `CLOSE` gilt das in der README beschriebene Ergebnis.
- [ ] **Step 6: Commit** `Edit the flight log and its recordings in Base`

### Task 10: Base: Höhenprofil und Flugdaten unter der Karte

**Files:**
- Create: `apps/base/ui/src/flight-pane.ts`
- Modify: `apps/base/ui/index.html`, `apps/base/ui/src/{profile-chart.ts,route.ts,photos.ts,format.ts,flight-selftest.ts,main.ts,style.css,i18n/de.ts}`

**Interfaces:**
- Consumes: `TrackDetail.flight`, `ToursPanel.onSelect`, `MapView.showProfileCursor`
- Produces:
```ts
// profile-chart.ts
export interface ProfileAxis<P> { at(point: P): number; label(value: number): string }  // `at` starts at 0
export function renderProfileChart<P extends { lat: number; lon: number; ele: number | null }>(
  target: HTMLElement, points: P[], onHover: (point: P | null) => void, axis: ProfileAxis<P>, parts?: ChartParts<P>): void;
export const DISTANCE_AXIS: ProfileAxis<{ distance_m: number }>;
// photos.ts
PhotoStrip.dock(target: HTMLElement | null): void;   // null: over the map as before
// flight-pane.ts
export class FlightPane { constructor(view: MapView, tours: ToursPanel, photos: PhotoStrip); setActive(active: boolean): void }
// format.ts
export function climb(metresPerSecond: number): string;   // "+1,4 m/s", "−2,1 m/s", "0,0 m/s"
```

Verhalten:
- **Aufbau:** `#main-column` (Spalte, `flex: 1`, `min-width: 0`) enthält `#map-wrap` und darunter `#flight-pane`. `#map-wrap` bleibt die Fläche für Karte und Fotoansicht. Der Bereich ist nur in „Touren“ bei einem Flug mit Track zu sehen. Er ist 226 px hoch und höchstens 40 % der Fensterhöhe. Wird es eng, scrollt sein Inhalt. Ein Knopf klappt ihn auf seine Kopfzeile ein (gemerkt in `localStorage` unter `outdoor.flight-pane`). Ist `localStorage` gesperrt oder der Wert unbekannt, ist er aufgeklappt.
- **Flugdaten:** Es gelten die zehn Werte aus der Spec und der Reihenfolge in Entwurf C: Flugzeit, Start / Landung, Höhe Start / Landung, Höchster Punkt, Höhenunterschied, Geflogene Strecke, Start bis Landung (Luftlinie), Ø Geschwindigkeit, Max. Steigen und Max. Sinken. Fehlende Werte sind „–“. Kommt die Höhe aus der Druckhöhe, steht bei allen Höhen „ungefähr“. Kommen Steigen und Sinken aus der GPS-Höhe, steht es bei diesen beiden. Ist `max_climb_mps ≤ 0`, steht dort „kein Steigen“. Dasselbe gilt sinngemäß fürs Sinken: Ist `min_climb_mps ≥ 0`, steht dort „kein Sinken“.
- **Profil:** Die Achse zeigt die Zeit seit dem Start. Beim Überfahren stehen Höhe und Uhrzeit (Ortszeit) da, und der vorhandene Punkt zeigt die Stelle auf der Karte. Beim Verlassen, beim Wechsel der Tour oder des Bereichs und beim Einklappen verschwindet er. Ohne Höhen steht dort „Keine Höhe aufgezeichnet“. Routen übergeben `DISTANCE_AXIS` und sehen aus wie vorher.
- **Fotos:** Ab einem Foto gibt es die Reiter „Flugdaten“ und „Fotos“. Dann sitzt der Filmstreifen im Reiter „Fotos“. Ohne Foto steht in der Kopfzeile „Fotos hinzufügen …“. Nach dem Hinzufügen des ersten Fotos erscheint der Reiter. Beim letzten gelöschten Foto geht es zurück zu „Flugdaten“. Touren und Flüge ohne Track zeigen den Filmstreifen über der Karte. Ein Klick auf einen Foto-Pin öffnet die große Ansicht wie bisher.

- [ ] **Step 1: Selbsttest erweitern, der noch scheitert.**
  - `pane_values`: Für `gaggle.igc` gibt es zehn Werte. „ungefähr“ steht nur bei Steigen und Sinken. Nach der Wahl von `second.igc` steht es nirgends. Diese Prüfung läuft nach der Antwort „Ja“ und vor `choose_correct_detach`. Am Ende wählt sie wieder `gaggle.igc`.
  - `no_climb`: Bei `sky.igc` steht „kein Steigen“ (die Datei sinkt nur, siehe Task 1; `make_flights` hält das ein).
  - `profile_hover`: Eine echte Mausbewegung auf die Mitte des Diagramms zeigt den Punkt auf der Karte. Er liegt höchstens 100 m neben dem Punkt der halben Flugzeit. Beim Verlassen ist er weg.
  - `pane_visibility`: Bei einer Tour, einem Flug ohne Track und in „Planen“ ist der Bereich nicht zu sehen. Die Karte füllt dann die ganze Höhe (Unterschied unter 2 px).
  - `photos_tab`: Ohne Foto gibt es keine Reiter, mit einem Foto (`fixtures/tours/src/a.jpg`) beide. Bei einer Tour ist der Filmstreifen wieder in `#map-wrap`.
  - `collapse_is_kept`: Der eingeklappte Bereich ist es nach dem Neuladen der Seite noch. Die Karte ist dann höher als vorher.
  - `small_window`: Bei 1000 × 600 ist die Karte mindestens 300 px hoch. Alle zehn Werte sind durch Scrollen erreichbar, und die große Fotoansicht liegt ganz in `#map-wrap`.
- [ ] **Step 2:** `pnpm build` → scheitert, weil `flight-pane.ts` fehlt.
- [ ] **Step 3: Umsetzen.** Die Karte muss sich nach jedem Ein- und Ausblenden an ihre neue Größe anpassen. Falls MapLibre das nicht von selbst tut, `map.resize()` aufrufen.
- [ ] **Step 4: Ausführen.** `pnpm build` und `cargo build`. Danach `FLIGHTS`, `TOURS`, `SHELL`, `SEARCH` und `ROUTE`, mit denselben Daten und Orten wie in der README. Überall `ok: true`. `ROUTE` mit `OUTDOOR_SNAPSHOT` auch auf `main` laufen lassen (eigener Worktree mit eigenem `CARGO_TARGET_DIR`) und beide Ansichten vergleichen, dazu ein Bild des Diagramms. Höhe, Farben, Etappenlinien und Beschriftung sind gleich.
- [ ] **Step 5: Commit** `Show the altitude profile and flight data below the map`

### Task 11: Doku, Gesamtprüfung und Vorführung

**Files:**
- Modify: `README.md`

- [ ] **Step 1: README ergänzen.**
  - Import, Flugbuch, Rückfragen und Flüge von Hand, dazu `OUTDOOR_SELFTEST_FLIGHTS` und die neuen Modi von `OUTDOOR_SELFTEST_CLOSE`.
  - **Backup:** Base beenden und den **ganzen** Datenordner kopieren. Auch beim Zurückspielen gehören Datenbank, `media/` und `flights/` zusammen. Wird nur eine ältere Datenbank zurückgespielt, entfernt Base beim Start Originale, die sie nicht kennt. Ab Schema 8 kann die alte Version von Base die Datenbank nicht mehr öffnen.
  - Das Flugbuch ist kein amtlicher Nachweis. Der Startwert sagt nichts über die Flüge der letzten 24 Monate.
- [ ] **Step 2: Alles prüfen.** Die drei `cargo`-Befehle aus Task 7, dann `cargo test -p core-routing -p core-app`, `cargo test -p vario-app` und `pnpm build`. Danach alle Selbsttests aus der README, die ohne Internet laufen, und `cargo check` für `aarch64-linux-android` und `aarch64-apple-ios` mit den Crates aus der CI. Was sich auf diesem Rechner nicht prüfen lässt, steht als offen im Bericht und läuft in der CI.
- [ ] **Step 3: Echte Daten nur als Kopie prüfen.**
  - Die Datenbank der jetzigen Version bei beendeter Base in einen Testordner kopieren und dort mit der neuen Base öffnen. Anzahl der Touren, Fotos und Notizen ist gleich. Läuft die Base des Nutzers, vorher fragen.
  - Die beiden Dateien aus `~/.zerogrid-flugtest/` in einem zweiten Testordner importieren. Im Bericht stehen nur Zeiten und Abweichungen, keine Orte und Namen. Erwartet: Beim Gaggle-Flug liegt der Start bei etwa 107 s und die Landung etwa 25 s vor dem Dateiende. Beim Sky-Flug ist der Start der erste Punkt, und dort steht „kein Steigen“. Weicht etwas ab, erst die Ursache suchen und keine Schwelle an diese Dateien anpassen.
- [ ] **Step 4:** Mit `git diff main --stat` und einer Suche nach Namen und Orten aus den echten Dateien sicherstellen, dass nichts davon im Branch ist. Die Suchbegriffe kommen nicht in Dateien des Repositorys.
- [ ] **Step 5: Commit** `Describe the flight log, its backup and its self-tests`
- [ ] **Step 6: Anhalten und zeigen.** Testordner, Startbefehl und diese Schritte für den Nutzer nennen:
  1. Im Testordner die Gaggle-Dateien und die Sky-Datei importieren.
  2. Den 5. Flug nachtragen.
  3. Startwert, Summe, Filter und ein kleines Fenster ansehen.
  4. Erst nach seinem Okay und dem Backup die neue Version mit den echten Daten starten.

  Dann fragen, ob gepusht werden soll. Danach folgt der Plan für Meilenstein 2.

## Entscheidungen in diesem Plan

Die Spec lässt diese Punkte offen. Der Nutzer sieht sie hier zum ersten Mal:

- **Name, Felder und Zeiten eines unbestätigten Flugs sind gesperrt.** Fotos und Notizen gehen. Sie ziehen mit um, wenn er sich beim Bestätigen als derselbe Flug herausstellt. So geht beim Zusammenlegen keine Eingabe verloren.
- **Base fragt nur bei Aufzeichnungen nach demselben Flug.** Trägt man einen Flug von Hand zu einer Zeit ein, zu der es schon einen Flug gibt, fragt Base nicht. Das gilt auch, wenn sich zwei vorhandene Flüge erst durch eine Korrektur überschneiden.
- **Steht im Dateikopf, dass die GPS-Höhe über dem Ellipsoid gemessen ist**, nutzt die Erkennung kein Gelände. Die angezeigte Höhe bleibt so, wie sie in der Datei steht. Ob ein Flymaster das betrifft, zeigt erst eine echte Datei.
- **Beim Schließen des Fensters** speichert Base jetzt auch einen getippten Namen, bei Touren genauso.
- **Werte:** 16 MiB je Datei, 4 s für die Geschwindigkeit und 10 s fürs Steigen bei der Erkennung. Eine Lücke beginnt beim doppelten üblichen Abstand der Punkte, mindestens bei 3 s und höchstens bei 12 s.
