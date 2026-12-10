# Statistik, Meilenstein 3: Sky – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Sky zeigt auf einer Unterseite von „Flüge“ die Statistik der aufgezeichneten Flüge des Geräts (Kacheln, Aktivität, Rekorde, Meilensteine).

**Architecture:** Ein neues Modul `stats.rs` in der Sky-App liest je IGC-Datei die Flugdaten (`flight_core::flight_data`), merkt sie sich je Datei im Speicher, lässt überlappende Aufzeichnungen bis auf die längste weg und ruft `core_stats::flight_statistics`. Die Oberfläche rechnet in `ui/logic.js` nur die Grenzen der Zeiträume (Ortszeit) und baut Texte; `app.js` zeichnet die Seite mit den vorhandenen Bausteinen (`.zg-tile`, `.zg-seg`, `.zg-bars`).

**Tech Stack:** Rust (Tauri 2, `core-stats`, `flight-core`), JavaScript ohne Bundler, `node --test`, Desktop-Selbsttest.

**Spec:** `docs/superpowers/specs/2026-12-10-statistik-design.md` (Abschnitte „Zeitraum“, „Flüge“, „Wo die Seite sitzt“, „Sky“, „Prüfen“). Vorbild für Verhalten und Wortlaut: Base (`apps/base/ui/src/stats-periods.ts`, `stats-chart.ts`, `stats-view.ts` ab `renderFlights`, `i18n/de.ts` Schlüssel `statistics.*`). Regeln der App: `apps/sky/CLAUDE.md`.

## Global Constraints

- Die Oberfläche rechnet nichts: keine Summen, keine Rekorde, kein „noch x“ (kommt als `remaining` aus dem Kern). JavaScript rechnet nur Zeitgrenzen und formatiert.
- Die Statistik gilt für das Gerät: alle lesbaren IGC-Dateien im Flugordner, gleich von welchem Konto. Kein Startwert, keine von Hand eingetragenen Flüge, keine Startplätze (die Kachel „Startplätze“ entfällt).
- Es zählen nur Aufzeichnungen mit erkanntem Start (Datei ohne `NO_TAKEOFF_MARK`). Überlappen sich zwei zeitlich, zählt nur die längere.
- Die Seite liest nicht bei jedem Öffnen alle Dateien neu: Das Ergebnis je Datei wird gemerkt, solange Name, Größe und Änderungszeit gleich sind.
- Zeiträume genau wie Base: „4 Wochen“ = 28 Tage bis einschließlich heute, Balken je Tag, Vorzeitraum die 28 Tage davor. Jahr = Kalenderjahr, 12 Balken, Vorzeitraum das ganze Vorjahr; das laufende Jahr endet morgen 00:00 Ortszeit, Balken noch nicht begonnener Monate sind leer (`from == to`). „Gesamt“ = `period` und `previous` leer, ein Balken je Jahr vom Jahr des ersten Flugs bis zum laufenden. Grenzen immer als lokale Mitternacht über `new Date(y, m, d)`, nie über 86 400 s.
- Rekorde und Meilensteine sind immer „gesamt“ und so beschriftet.
- Pflichtzeilen der Seite, wörtlich: „Eigene Auswertung, kein amtlicher Flugnachweis“ (oben) und „Nur aufgezeichnete Flüge. Das vollständige Flugbuch mit Startwert steht in Base.“ (unter den Kacheln).
- Texte fest auf Deutsch im Code, Wortlaut wie in Base (`statistics.*`). Code, Kommentare, Commits englisch.
- Farben, Abstände, Schriftgrößen nur aus `--zg-*`; Bausteine aus `ui/design/components.css`. `ui/design/*` wird von `scripts/make-tokens.py` erzeugt und nicht von Hand geändert; Eigenes der Seite steht in `ui/style.css`. Hell und Dunkel müssen lesbar sein.
- Dateinamen kommen nie über `innerHTML` in die Seite (DOM-Aufrufe wie `flightElement`).
- Neue Abhängigkeiten der App nur aus dem Workspace: `core-stats`, `uuid`. Kein neues Dateiformat, nichts Neues auf der Platte.
- Vor jedem Commit (Exit-Status nicht durch Pipes verdecken):
  ```
  cargo fmt --all -- --check
  cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings
  cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors
  cargo test -p vario-app
  node --test apps/sky/ui/tests/*.test.js
  ```
- Branch `feature/statistik-sky`. Der Ordner `zerogrid-server/` (nicht versioniert) wird nicht angefasst. Nichts pushen.
- Der iOS-Build lässt sich unter Linux nicht prüfen; der Bericht sagt ehrlich, was nur auf Linux geprüft wurde.

## Review Focus

1. Datei geändert oder gelöscht, während die App läuft (laufende Aufzeichnung wird alle 10 s neu geschrieben, der Abgleich bringt und nimmt Dateien): Die Statistik zeigt den neuen Stand, gemerkte Werte verschwundener Dateien werden vergessen (Task 1, Tests).
2. Beschädigte, leere oder halb geschriebene IGC-Datei: Sie fällt heraus, die Seite bleibt gefüllt (Task 1, Test).
3. Kette von Überlappungen (A überlappt B, B überlappt C, A nicht C) und dieselbe Datei unter zwei Namen: Ergebnis ist eindeutig und hängt nicht von der Reihenfolge im Ordner ab (Task 1, Tests).
4. Sommerzeit und Jahreswechsel: 28 Tage über eine Zeitumstellung, Dezember → Januar; Balken lückenlos und ohne Überlappung (Task 2, Tests mit `Europe/Berlin`).
5. Späte Antwort: Die Antwort auf einen älteren Zeitraum darf den neueren nicht überschreiben; scheitert das Laden, stehen keine alten Zahlen unter der Fehlermeldung (Task 3, Selbsttest).
6. Rekord eines Flugs, den es in der Liste nicht mehr gibt: Meldung statt stillem Nichtstun oder Fehler (Task 3, Selbsttest).

## File Structure

- Create `apps/sky/src-tauri/src/stats.rs` – Flugwerte je Datei, Merken, Überlappung, Aufruf von `core-stats`, Tauri-Befehl, Tests.
- Modify `apps/sky/src-tauri/src/lib.rs` (Modul, Zustand, Befehl), `apps/sky/src-tauri/Cargo.toml` (`core-stats`, `uuid`).
- Modify `apps/sky/ui/logic.js` – Zeiträume und Texte der Statistik (rein); Test `apps/sky/ui/tests/stats.test.js` (neu).
- Modify `apps/sky/ui/index.html`, `app.js`, `style.css` – die Seite.
- Modify `apps/sky/src-tauri/src/smoke.rs` – Selbsttest der Seite.
- Docs: `apps/sky/CLAUDE.md`, `README.md`, `docs/superpowers/plans/2026-12-10-uebergabe-statistik-sky-mac.md`.

---

### Task 1: Flugwerte je Datei und Statistik in Rust

**Files:**
- Create: `apps/sky/src-tauri/src/stats.rs`
- Modify: `apps/sky/src-tauri/src/lib.rs`, `apps/sky/src-tauri/Cargo.toml`

**Interfaces:**
- Consumes: `flight_core::flight_recording::FlightRecording::read`, `flight_core::flight_times::detect` (mit `flight_core::terrain::NoTerrain`), `flight_core::flight_data::flight_data`, `vario_engine::flights::is_flight_file_name`, `core_stats::{flight_statistics, FlightInput, Before, Query, FlightSums, FlightBar, FlightRecordKind, Milestone}`.
- Produces:

```rust
/// What the statistics need of one recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts { pub start_ms: i64, pub end_ms: i64, pub duration_s: u32,
    pub max_altitude_m: Option<i32>, pub path_m: f64,
    pub max_climb_mps: Option<f64>, pub min_climb_mps: Option<f64> }

/// `None`: not readable as a flight, marked as a session without takeoff, or
/// fewer than two points between takeoff and landing.
pub fn facts_of(bytes: &[u8]) -> Option<Facts>;

/// Drops every recording that overlaps a longer one; the result is sorted by start.
pub fn counted(files: Vec<(String, Facts)>) -> Vec<(String, Facts)>;

/// Facts per file, kept while name, size and modification time stay the same.
#[derive(Default)] pub struct Cache(/* Mutex<HashMap<String, (u64, SystemTime, Option<Facts>)>> */);

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkyRecord { pub kind: FlightRecordKind, pub value: f64, pub file_name: String, pub start_ms: i64 }

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkyStatistics { pub sums: FlightSums, pub previous: Option<FlightSums>, pub bars: Vec<FlightBar>,
    pub records: Vec<SkyRecord>, pub milestones: Vec<Milestone>,
    /// Takeoff of the first counted flight, for the bars of "Gesamt".
    pub first_flight_ms: Option<i64> }

/// A missing folder is an empty statistics.
pub fn statistics(dir: &Path, cache: &Cache, query: &Query) -> io::Result<SkyStatistics>;

#[tauri::command]
pub async fn flight_statistics(app: AppHandle, cache: State<'_, Cache>, query: Query) -> Result<SkyStatistics, String>;
```

Entscheidungen:
- Zeiten eines Flugs: `detect(&recording, &NoTerrain)`; Vermerk `MarkedNoTakeoff` → `None`, alle anderen Vermerke zählen mit ihren Zeiten (wie Base beim Import, nur ohne Gelände: so hängen die gemerkten Werte nicht an den installierten Karten). `duration_s` = `(end_ms - start_ms) / 1000`; die übrigen Werte aus `flight_data(&recording, start_ms, end_ms)` (`path_m` = `distance_m`).
- Überlappung: `a.start_ms < b.end_ms && b.start_ms < a.end_ms` (Berührung am Rand ist keine). Gewählt wird gierig: nach Dauer absteigend ordnen (bei Gleichstand früherer Start, dann Dateiname), eine Aufzeichnung bleibt, wenn sie keine schon gewählte überlappt.
- `Cache`: gelesen werden nur Dateien, deren Größe oder Änderungszeit sich geändert hat; auch „nicht zählbar“ wird gemerkt. Einträge, deren Datei fehlt, fliegen bei jedem Lauf heraus. Eine Datei, die sich nicht lesen lässt (I/O-Fehler), wird ausgelassen und nicht gemerkt. Das Schloss des Cache darf über einen ganzen Lauf gehalten werden (zwei gleichzeitige Aufrufe laufen dann nacheinander); kein anderer Befehl benutzt es.
- `FlightInput`: `id = Uuid::from_u128(index + 1)`, `label` = Dateiname, `at_ms = Some(start_ms)`, `day`/`site` leer; `Before { flights: 0, minutes: None }`. `SkyRecord.file_name` ist das `label` des Rekords, `start_ms` der Start dieser Datei.
- Die laufende Aufzeichnung zählt mit dem Stand ihrer Datei.
- `lib.rs`: `mod stats;`, `.manage(stats::Cache::default())`, `stats::flight_statistics` in `generate_handler!`; der Ordner ist `flights_dir(&app)`, ohne Ordner Fehler `"no flights folder"` wie `list_flights`.

- [ ] **Step 1: Failing tests** im Testmodul von `stats.rs`. Hilfen: `facts(start_s, duration_s)` baut ein `Facts` (Zeiten in ms); `igc(start: UtcDateTime, seconds: u32) -> Vec<u8>` schreibt eine Sky-Datei mit einem Fix je Sekunde, der sich bewegt und steigt (mit denselben Funktionen von `flight_core::igc`/`flightlog`, mit denen die Engine schreibt; `marked(bytes)` hängt `NO_TAKEOFF_MARK` an wie `keep_session`); Ordner über `std::env::temp_dir()` mit eigenem Namen je Test, am Ende gelöscht.
  - `facts_of_a_sky_flight`: 600 s → `Some`, `start_ms` = Zeit des ersten Fix, `0 < duration_s <= 600`, `path_m > 0.0`, `max_altitude_m.is_some()`.
  - `a_session_without_takeoff_does_not_count`: `facts_of(&marked(igc(..))) == None`.
  - `garbage_is_no_flight`: `facts_of(b"not an igc file") == None`, `facts_of(b"") == None`.
  - `the_longer_of_two_overlapping_counts`: a 0..600, b 300..1500 → nur b.
  - `touching_recordings_both_count`: a 0..600, b 600..900 → beide, nach Start sortiert.
  - `a_chain_keeps_the_longest_and_what_it_leaves_free`: a 0..500, b 400..1400, c 1300..1700 → nur b; a 0..500, b 400..800, c 700..1400 → a und c (c ist die längste, b überlappt sie, a nicht).
  - `the_order_of_the_folder_does_not_matter`: dieselben drei in umgekehrter Reihenfolge → dasselbe Ergebnis.
  - `equal_recordings_count_once`: zwei Namen, gleiche Zeiten → genau einer, der mit dem kleineren Namen.
  - `statistics_of_a_folder`: zwei Flüge an verschiedenen Tagen, eine markierte Datei, eine Datei `kaputt.igc` mit Müll, eine versteckte `.session-…igc` → mit `period: None` und einem Balken über alles: `sums.flights == 2`, `sums.seconds` = Summe der beiden `duration_s`, `sums.at_least == false`, `sums.sites == 0`, `bars[0].flights == 2`, ein Rekord `Longest` mit `file_name` des längeren und dessen `start_ms`, `first_flight_ms` = Start des früheren, Meilensteine mit den Leitern `Flights` und `FlightHours`.
  - `a_missing_folder_is_empty`: `sums.flights == 0`, `records.is_empty()`, `first_flight_ms == None`.
  - `a_changed_file_is_read_again`: Datei durch einen längeren Flug ersetzen (andere Größe) → `sums.seconds` wächst.
  - `a_deleted_file_is_forgotten`: Datei löschen → `sums.flights` sinkt, der Cache hat keinen Eintrag mehr (Testzugriff auf die Zahl der Einträge).
  - `unchanged_files_are_not_read_again`: zweiter Lauf liest keine Datei (Zähler der gelesenen Dateien im Cache, nur für Tests sichtbar).
- [ ] **Step 2:** `cargo test -p vario-app stats` → schlägt fehl (Modul fehlt).
- [ ] **Step 3:** `stats.rs` schreiben, in `lib.rs` und `Cargo.toml` einhängen.
- [ ] **Step 4:** alle Prüfungen aus „Global Constraints“ → grün.
- [ ] **Step 5:** Commit `Compute the flight statistics of Sky from its flight files`.

### Task 2: Zeiträume und Texte in `logic.js` (rein)

**Files:**
- Modify: `apps/sky/ui/logic.js`
- Create: `apps/sky/ui/tests/stats.test.js`

**Interfaces:**
- Consumes: die Form von `SkyStatistics` aus Task 1 als JSON (`sums.{flights,seconds,at_least,longest_s}`, `previous`, `bars[].{seconds,flights}`, `records[].{kind,value,file_name,start_ms}`, `milestones[].{ladder,current,reached,reached_at_ms,next,remaining}`, `first_flight_ms`; `kind` ist `longest|path|altitude|climb|sink`, `ladder` ist `flights|flight_hours`).
- Produces (alles Teil von `SkyLogic`; `choice` ist `{ kind: "weeks" } | { kind: "year", year } | { kind: "all" }`):

```js
statsQuery(choice, now, firstYear)      // { period, previous, bars, metric: "time" } with spans { from_ms, to_ms, from_day, to_day }
statsBarLabels(choice, now, firstYear)  // days of the month, STATS_MONTHS, years
statsCanStep(choice, by, now, firstYear) // "‹" while year > firstYear, "›" while year < current year; false for weeks/all
statsYearOf(ms)                         // local year
barHeights(values)                      // 0..1, as Base's stats-chart.ts
hoursText(seconds)                      // "0:07 h", "12:30 h" (minutes rounded)
statsTiles(stats, choice)               // [{ id, label, value, unit, notes: [] }] for flights, time, longest
statsBarValue(bar, metric)              // metric "seconds" | "flights"
statsBarText(label, bar, metric)        // "Mär: 2:10 h", "Mär: 3"
statsRecordRows(stats, dateText)        // [{ kind, title, value, name, fileName }]
statsMilestoneRows(stats, dateText)     // [{ ladder, reached: string|null, next: string|null }]
statsEmpty(stats)                       // true without a counted flight (first_flight_ms === null)
```

Wortlaut und Formate:
- Kacheln: `flights` „Flüge“ (Wert ganze Zahl, ohne Einheit), `time` „Flugzeit“ (`hoursText` ohne „ h“ als Wert, Einheit „h“; mit `at_least` Wert „mind. 2:10“), `longest` „Längster Flug“ (wie Flugzeit; ohne `longest_s` Wert „–“, keine Einheit). Notiz des Vorzeitraums je Kachel: weeks „davor: {wert}“, year „{jahr − 1}: {wert}“, all keine; Werte der Notiz mit Einheit („2:10 h“, „3“, „–“).
- Rekorde: Titel „Längster Flug“, „Längste Strecke“, „Größte Höhe“, „Bestes Steigen“, „Stärkstes Sinken“; Werte `hoursText`, „12,34 km“ (zwei Stellen), „2.345 m“ (Tausenderpunkt), „+3,2 m/s“ / „−2,8 m/s“ (echtes Minus, „0,0 m/s“ ohne Vorzeichen); `name` = `dateText(start_ms)`.
- Meilensteine: Stufe „{n} Flüge“ bzw. „{n} Flugstunden“; `reached` „✓ {stufe} · {datum}“ (ohne `reached_at_ms` „✓ {stufe}“, ohne `reached` `null`); `next` „{stufe} – noch {rest}“ mit Rest als ganze Zahl bzw. `hoursText(remaining * 3600)`, ohne `next` `null`.
- `STATS_MONTHS = ["Jan","Feb","Mär","Apr","Mai","Jun","Jul","Aug","Sep","Okt","Nov","Dez"]`.
- Die Zeitgrenzen folgen `apps/base/ui/src/stats-periods.ts` Zeile für Zeile (`queryFor`, `barLabels`, `yearEnd`, `spanUntil`); `firstYear` keine Zahl oder später als das laufende Jahr → nur das laufende.

- [ ] **Step 1: Failing tests** in `stats.test.js` (erste Zeile `process.env.TZ = "Europe/Berlin";` wie `apps/base/ui/tests/stats-periods.test.mjs`):
  - Zeiträume: `weeks` bei now 2026-12-10 15:00 → `period.from_day "2026-11-13"`, `to_day "2026-12-11"`, 28 Balken, `previous` `2026-10-16` … `2026-11-13`; `weeks` bei now 2026-11-05 12:00 → jeder `to_ms` gleich dem `from_ms` des nächsten, der Balken des 25.10. ist 25 h lang; `year 2026` bei now 2026-12-10 → `period.to_day "2026-12-11"`, 12 Balken, `previous` ganzes 2025; bei now 2026-03-10 hat der April-Balken `from_ms === to_ms`; `year 2024` bei now 2026 → Februar endet `2024-03-01`; `all` mit firstYear 2024 → `period === null`, `previous === null`, 3 Balken, letzter `to_day "2026-12-11"`; firstYear `NaN` oder 2030 → 1 Balken; weeks über den Jahreswechsel (now 2027-01-05) → lückenlos; `metric === "time"` immer.
  - Beschriftung und Blättern: weeks erster „13“, letzter „10“; year = `STATS_MONTHS`; all `["2024","2025","2026"]`; `statsCanStep` für 2026 (zurück ja, vor nein), 2024 (zurück nein, vor ja), weeks/all (beides nein).
  - `barHeights([0, 5, 10, NaN, -1])` → `[0, 0.5, 1, 0, 0]`; alles 0 → alles 0.
  - `hoursText`: 0 → „0:00 h“, 420 → „0:07 h“, 45000 → „12:30 h“, 3599 → „1:00 h“.
  - `statsTiles`: je ein Fall weeks/year/all mit festen Summen, `at_least`, `longest_s: null`, `previous` mit Werten.
  - `statsRecordRows`: alle fünf Arten mit den Formaten oben, `fileName` durchgereicht.
  - `statsMilestoneRows`: erreicht mit Datum, erreicht ohne Datum, nichts erreicht, über der letzten Stufe; `flight_hours` mit `remaining: 3.5` → enthält „noch 3:30 h“.
  - `statsBarText`, `statsBarValue` je Messgröße; `statsEmpty`.
- [ ] **Step 2:** `node --test apps/sky/ui/tests/*.test.js` → die neuen Tests schlagen fehl.
- [ ] **Step 3:** Funktionen in `logic.js` schreiben und im `return` von `SkyLogic` ergänzen.
- [ ] **Step 4:** `node --test apps/sky/ui/tests/*.test.js` → grün.
- [ ] **Step 5:** Commit `Compute the statistics periods and texts in Sky`.

### Task 3: Die Seite „Statistik“ und ihr Selbsttest

**Files:**
- Modify: `apps/sky/ui/index.html`, `apps/sky/ui/app.js`, `apps/sky/ui/style.css`, `apps/sky/src-tauri/src/smoke.rs`

**Interfaces:**
- Consumes: Task 1 (`invoke("flight_statistics", { query })`), Task 2 (`SkyLogic.stats*`, `barHeights`, `hoursText`); `listRow`/`openRows`, `loadFlights`, `showPage`, `.zg-back`, `.zg-seg`, `.zg-tile(s)`, `.zg-bars*`, `.zg-card`.
- Produces: `showFlightStats(open: boolean)`, `openFlightRow(fileName) -> Promise<boolean>` in `app.js`; die Kennungen unten.

Aufbau in `#page-flights`: Der bisherige Inhalt kommt in `<div id="flights-home">`; daneben `<div class="subpage" id="flights-stats" hidden>`. Oben auf `flights-home`, rechts neben der Überschrift, der Knopf „Statistik“ (`#stats-open`). `showPage("flights")` zeigt immer die Liste (wie die Einstellungen ihre Übersicht).

Unterseite von oben:
1. „‹ Flüge“ (`#stats-back`, `.zg-back`) und die Überschrift „Statistik“.
2. Zeile `#stats-disclaimer`: „Eigene Auswertung, kein amtlicher Flugnachweis“.
3. Zeitraum (`#stats-period`, `.zg-seg`): „4 Wochen“ (`#stats-period-weeks`), das Jahr (`#stats-period-year`, Text die Jahreszahl), „Gesamt“ (`#stats-period-all`); daneben „‹“ (`#stats-year-back`, `aria-label` „Jahr davor“) und „›“ (`#stats-year-next`, „Jahr danach“), nur beim Jahr sichtbar, gesperrt nach `statsCanStep`. Vorgabe beim Öffnen: das laufende Jahr.
4. `#stats-message` (Fehler „Statistik konnte nicht geladen werden: …“) und `#stats-empty` („Noch keine Flüge mit erkanntem Start.“); bei beidem ist `#stats-body` versteckt.
5. `#stats-body`: Kacheln `#stats-tiles` (`.zg-tiles`, je Kachel `#stats-tile-<id>`), darunter `#stats-note`: „Nur aufgezeichnete Flüge. Das vollständige Flugbuch mit Startwert steht in Base.“; „Aktivität“ mit `.zg-seg` Flugzeit (`#stats-metric-seconds`) / Flüge (`#stats-metric-flights`) und `<svg id="stats-chart" role="img" aria-label="Balkendiagramm der Aktivität">`, gezeichnet wie `renderBars` in `apps/base/ui/src/stats-chart.ts` (`<title>` je Säule aus `statsBarText`); „Rekorde“ mit „immer gesamt“ daneben, Liste `#stats-records`, je Zeile ein Knopf `#stats-record-<kind>` (Titel, Wert · Name, `aria-label` „<Titel> öffnen“); „Meilensteine“ mit „immer gesamt“, Liste `#stats-milestones` (`#stats-ladder-<ladder>`, erreichte und nächste Zeile).

Regeln in `app.js`:
- Jede Ladung trägt eine Nummer (`statsRequest`, wie `regionRequest`); nur die jüngste darf die Seite füllen. Scheitert sie, verschwinden die Zahlen.
- `firstYear` kommt aus dem `first_flight_ms` der letzten Antwort; nennt eine Antwort auf „Gesamt“ ein früheres erstes Jahr als angefragt, wird einmal mit den richtigen Balken neu geladen.
- Die Messgröße schaltet nur das Diagramm um (kein neuer Aufruf).
- Ein Tipp auf das Jahr wählt das zuletzt gezeigte Jahr.
- Solange die Unterseite offen ist, lädt sie neu, wenn `refreshFlightsIfChanged` eine geänderte Liste bemerkt (diese Funktion gilt bisher nur für die offene Liste: der Vergleich läuft auch bei offener Statistik).
- Rekord-Tipp: `showFlightStats(false)`, dann `openFlightRow(fileName)`: lädt die Liste, setzt `openRows.set("flights", fileName)`, klappt die Zeile auf und holt sie mit `scrollIntoView` ins Bild; gibt es sie nicht, steht in `#flights-message` „Dieser Flug ist nicht mehr da.“ und das Ergebnis ist `false`.
- `style.css`: nur Anordnung (Zeitraumzeile, Kachel-Notizen, Rekordzeilen, Meilenstein-Marken) nach dem Muster von `.stats-*` in `apps/base/ui/src/style.css`, mit `--zg-*`-Werten; Tippflächen mindestens 44 px hoch.

Selbsttest (`smoke.rs`, neue Funktion `check_stats`, aufgerufen im Lauf ohne `VARIO_SMOKE_SHARE`/`SERVER`/`PAIR`/`ACCOUNT`/`OPENAIP`, als letzter Schritt vor `finish`): drückt „Stopp“, falls das Vario läuft, und wartet darauf; öffnet „Flüge“ und klickt mit echten Mausereignissen (wie `check_thermal`) `#stats-open`. Bericht je Zeile mit dem Präfix `stats`:
  - `stats page: open=<bool> disclaimer=<text> note=<text>`
  - `stats year: tiles=<Texte der Kacheln> bars=<Zahl der Säulen> filled=<Zahl der Balken> records=<n> ladders=<n> empty=<bool>`
  - nach Klick auf `#stats-period-weeks` und sofort `#stats-period-all`, ohne zu warten: `stats late answer: period=<gewählter Knopf> bars=<n>` (erwartet: `all`, Balken = Jahre)
  - nach Klick auf `#stats-metric-flights`: `stats metric: <aria-selected-Knopf> title=<Titel der letzten Säule>`
  - nach Klick auf `#stats-year-back` beim Jahr: gesperrt oder nicht, `stats step: back=<disabled> next=<disabled>`
  - mit Rekorden: Klick auf `#stats-record-longest` → `stats record: page=<flights-home sichtbar> open row=<data-key der offenen Zeile>`; danach per `eval` `openFlightRow("gibt-es-nicht.igc")` → `stats missing flight: <Text von #flights-message>`
  - `stats errors: <Zahl der Skriptfehler seit Beginn von check_stats>`

- [ ] **Step 1: Selbsttest schreiben** (`check_stats` und sein Aufruf); `cargo build -p vario-app`.
- [ ] **Step 2:** `HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=30 target/debug/vario-app` → die `stats`-Zeilen melden `open=false` bzw. fehlende Elemente.
- [ ] **Step 3:** Seite in `index.html`, `app.js`, `style.css` bauen.
- [ ] **Step 4:** Selbsttest dreimal, jeder mit eigenem `HOME` und `TMPDIR`: (a) mit `VARIO_SMOKE_RUN_S=30` → `empty=false`, Kachel „Flüge“ nennt 1, `records=5`, `ladders=2`, `late answer: period=all`, Rekord öffnet die Zeile des Flugs, `missing flight: Dieser Flug ist nicht mehr da.`, `errors: 0`; (b) ohne `VARIO_SMOKE_RUN_S` (kein erkannter Start) → `empty=true`, `errors: 0`; (c) wie (a) mit `VARIO_SMOKE_DARK=1` → wie (a). Dazu ein Bild der Seite hell und dunkel aus dem Lauf oder aus Chromium mit Platzhalterdaten ansehen (Kontrast, Umbruch bei 390 px Breite). Alle Prüfungen aus „Global Constraints“; `grep`: jede Kennung, die `smoke.rs` sucht, steht in `index.html` oder `app.js`.
- [ ] **Step 5:** Commit `Show the flight statistics page in Sky`.

### Task 4: Doku und Übergabe an den Mac

**Files:**
- Modify: `apps/sky/CLAUDE.md` (neue Zeile in der Phasentabelle „Statistik der Flüge“ mit ehrlichem Prüfstand; ein Absatz zur Seite, zu `stats.rs`, zum Merken je Datei und zu den `stats`-Zeilen des Selbsttests), `README.md` (Abschnitt Statistik: Sky dazu, Unterschied zu Base: nur Aufzeichnungen, je Gerät, ohne Startwert), `PLAN.md` falls dort der Stand der Statistik steht
- Create: `docs/superpowers/plans/2026-12-10-uebergabe-statistik-sky-mac.md`

Die Übergabe folgt `docs/superpowers/plans/2026-12-07-uebergabe-ui-sky-mac.md` (Aufbau, Ton, „was unter Linux geprüft wurde und was nicht“): Branch, Unit-Tests und Selbsttest auf macOS, iOS-Build, dann die Prüfliste am iPhone:

1. „Flüge“ → „Statistik“ öffnet die Seite; „‹ Flüge“ und der Reiter „Flüge“ führen zur Liste zurück.
2. Zahl der Flüge und Flugzeit bei „Gesamt“ mit der Flugliste vergleichen (nur Flüge mit erkanntem Start; doppelte Aufzeichnungen zählen einmal).
3. Mit Base vergleichen: Flüge und Flugzeit des laufenden Jahres ohne Startwert und ohne von Hand eingetragene Flüge; kleine Abweichungen der Flugzeit sind möglich (Base kennt das Gelände und von Hand geänderte Zeiten).
4. Zeitraum umschalten, Jahr zurück und vor, Messgröße umschalten.
5. Rekord tippen → die Liste zeigt den Flug aufgeklappt.
6. Hell und Dunkel lesbar; Tippflächen mit Handschuh treffbar.
7. Während das Vario läuft: Seite öffnet sich, der laufende Flug zählt mit seinem Stand, der Ton setzt nicht aus.
8. Nach einem Abgleich, der einen Flug bringt oder löscht: Die Statistik zieht nach.
9. Öffnen der Seite mit allen echten Flügen: beim ersten Mal nach dem Start kurz, danach ohne spürbare Wartezeit.
10. Die beiden Pflichtzeilen stehen da; nichts sieht nach amtlichem Nachweis aus.

Ergebnisse gehen nach `docs/superpowers/plans/2026-12-10-ergebnis-statistik-sky-mac.md`.

- [ ] **Step 1:** CLAUDE.md, README und Übergabe schreiben.
- [ ] **Step 2:** alle Prüfungen aus „Global Constraints“ → grün.
- [ ] **Step 3:** Commit `Document the flight statistics in Sky and hand over to the Mac`.
- [ ] **Step 4 (Controller):** Schlussprüfung des Zweigs, dann anhalten: zeigen, nach dem Push für den Mac-Build fragen.
