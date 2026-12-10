# Statistik, Meilenstein 2: Trail – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Trail zeigt die Statistik der Touren des Kontos (Kacheln, Aktivität, Sportarten, Rekorde, Meilensteine) und rechnet alte Touren im Hintergrund nach.

**Architecture:** `core-ffi` reicht `App::tour_statistics`, `App::statistics_extent` und `App::refresh_tour_values` an Swift durch (flache Records, Aufzählungen als Text wie sonst im FFI). In Trail rechnet reines Swift nur die Grenzen der Zeiträume (Ortszeit) und baut Texte; ein `StatsController` lädt abseits des Hauptthreads; die Seite ist ein Blatt über dem Reiter „Touren“ mit Swift Charts.

**Tech Stack:** Rust (UniFFI), Swift 5.9+/SwiftUI, Swift Charts, XCTest/XCUITest.

**Spec:** `docs/superpowers/specs/2026-12-10-statistik-design.md` (Abschnitte „Zeitraum“, „Touren“, „Wo die Seite sitzt“, „Nachrechnen“, „Rechnen der Statistik“, „Prüfen“). Vorbild für Verhalten und Texte: Base (`apps/base/ui/src/stats-periods.ts`, `stats-view.ts`, `i18n/de.ts` Schlüssel `statistics.*`).

## Global Constraints

- Die Oberfläche rechnet nichts: keine Summen, keine Rekorde, kein Sortieren der Sportarten, kein „noch x“ (kommt als `remaining` aus dem Kern). Swift rechnet nur Zeitgrenzen und formatiert.
- Statistik gilt je Konto; nach einem Kontowechsel darf nichts vom vorigen Konto zu sehen sein, auch nicht kurz und auch nicht, wenn das Laden scheitert.
- Tage, Monate, Jahre sind die der Ortszeit des iPhones (`Calendar`, im Test einsetzbar).
- Zeiträume genau wie Base: „4 Wochen“ = 28 Tage bis einschließlich heute, Balken je Tag, Vorzeitraum die 28 Tage davor. Jahr = Kalenderjahr, 12 Balken, Vorzeitraum das ganze Vorjahr; das laufende Jahr endet morgen 00:00 Ortszeit, Balken noch nicht begonnener Monate sind leer (`from == to`). „Gesamt“ = `period` und `previous` leer, ein Balken je Jahr vom Jahr der ersten Tour bis zum laufenden (dieses endet morgen 00:00).
- Rekorde und Meilensteine sind immer „gesamt“ und so beschriftet.
- Texte fest auf Deutsch im Swift-Code (wie in Trail üblich), Wortlaut wie in Base (`statistics.*`), Sportarten über `Activity.name` (also „Keine Angabe“ für `other`). Code und Kommentare englisch.
- Farben, Abstände, Schriftgrößen nur aus `ZG.Color`, `ZG.Space`, `ZG.Radius`, `ZG.FontSize`; Schalter mit `SegmentedBar`. Hell und Dunkel (in Trail ist Dunkel das OLED-Schema) müssen lesbar sein.
- Kein Kernaufruf der Statistik auf dem Hauptthread (`tour_statistics`, `refresh_tour_values` laufen in `Task.detached`).
- Keine neue Abhängigkeit, kein neues Schema, kein neues Protokoll.
- Rust: Workspace-Lints (kein `unwrap`, `expect`, `panic` außerhalb von Tests), `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`.
- Swift lässt sich unter Linux nicht bauen. Pflicht je Swift-Task: `swiftc -parse` über alle geänderten Swift-Dateien; reine Logik (ohne SwiftUI/UIKit/Charts und ohne erzeugte Kern-Typen) wird zusätzlich in einer Wegwerf-Datei im Scratchpad mit Stand-ins übersetzt und mit den Werten der Tests ausgeführt. Der Bericht sagt ehrlich, was nie gebaut wurde.
- Jede `accessibilityIdentifier`, die ein Test sucht, gibt es in der App (per `grep` prüfen).
- Der Ordner `zerogrid-server/` (nicht versioniert) wird nicht angefasst. Nichts pushen.

## Review Focus

1. Kontowechsel bei geschlossener oder offener Seite: keine Zahlen, Rekorde oder Tournamen des vorigen Kontos (Task 3: `reset()`, Test).
2. Späte Antwort: Eine Antwort auf eine ältere Anfrage (anderer Zeitraum, anderes Konto) darf eine neuere nicht überschreiben (Task 3: Ladezähler, Test).
3. Sommerzeit und Monatsgrenzen: 28 Tage über eine Zeitumstellung, Dezember → Januar, 29. Februar; Balken lückenlos und ohne Überlappung (Task 2: Tests mit `Europe/Berlin`).
4. Leeres Konto und „wird noch berechnet“: keine Touren → Leertext statt Nullen-Wüste; `waiting > 0` → Zeile „x Touren werden noch berechnet“ (Task 2 Text, Task 4 Ansicht).
5. Rekord einer Tour, die es in der Liste nicht (mehr) gibt oder deren Punkte fehlen: Tipp darf nicht abstürzen; Meldung statt stiller Nichtstun (Task 4).
6. Nachrechnen und Abgleich: Der Durchgang darf nicht nach jedem Abgleich endlos neu starten und nie zweimal gleichzeitig laufen (Task 3: höchstens ein Lauf, ein vorgemerkter Nachlauf, Test).

## File Structure

- Create `crates/core-ffi/src/stats.rs` – Records und Funktionen der Statistik für Swift.
- Modify `crates/core-ffi/src/lib.rs` – Modul einhängen, `pub use`.
- Create `crates/core-ffi/tests/stats.rs` – Tests über die FFI-Grenze.
- Create `apps/trail/ZeroGridTrail/Stats/StatsPeriods.swift` – Zeiträume → Anfrage, Balkenbeschriftung (rein).
- Create `apps/trail/ZeroGridTrail/Stats/StatsTexts.swift` – alle Texte und Zahlformate der Seite (rein).
- Create `apps/trail/ZeroGridTrail/Stats/StatsController.swift` – Zustand, Laden, Nachrechnen.
- Create `apps/trail/ZeroGridTrail/Stats/StatsView.swift` – die Seite; `StatsChart.swift` – das Balkendiagramm.
- Modify `Recording/ToursList.swift`, `Sheet/SheetTabs.swift`, `Sheet/TrailSheet.swift`, `ZeroGridTrailApp.swift`, `Recording/TracksList.swift`.
- Tests: `ZeroGridTrailTests/StatsPeriodsTests.swift`, `StatsTextsTests.swift`, `StatsControllerTests.swift`; `ZeroGridTrailUITests/StatsUITests.swift`.
- Docs: `README.md` (Abschnitt iOS/Trail), `docs/superpowers/plans/2026-12-10-uebergabe-statistik-trail-mac.md`.

`apps/trail/project.yml` nimmt neue Dateien der Ordner von selbst auf (prüfen; sonst eintragen).

---

### Task 1: Statistik über die FFI-Grenze

**Files:**
- Create: `crates/core-ffi/src/stats.rs`, `crates/core-ffi/tests/stats.rs`
- Modify: `crates/core-ffi/src/lib.rs`, `crates/core-ffi/Cargo.toml` (Abhängigkeit `core-stats`, falls nötig)

**Interfaces:**
- Consumes: `core_app::App::{tour_statistics(&Query) -> Result<TourStatisticsView, AppError>, statistics_extent() -> Result<StatisticsExtent, AppError>, refresh_tour_values() -> Result<ValuesRefresh, AppError>}`; `core_stats::{Span, Query, Metric, TourStatistics, Sums, SportRow, Bar, Record, RecordKind, Milestone, Ladder}`.
- Produces (alle `uniffi::Record`, `Debug, Clone, PartialEq`):

```rust
pub struct StatsSpan { pub from_ms: i64, pub to_ms: i64, pub from_day: String, pub to_day: String }
pub struct StatsQuery { pub period: Option<StatsSpan>, pub previous: Option<StatsSpan>, pub bars: Vec<StatsSpan>,
    /// "time", "distance" or "ascent".
    pub metric: String }
pub struct StatsSums { pub distance_m: f64, pub ascent_m: f64, pub descent_m: f64, pub moving_s: f64, pub pause_s: f64, pub tours: u32 }
pub struct StatsSport { pub activity: String, pub distance_m: f64, pub ascent_m: f64, pub descent_m: f64, pub moving_s: f64 }
pub struct StatsBar { pub moving_s: f64, pub distance_m: f64, pub ascent_m: f64 }
pub struct StatsRecord {
    /// "longest_tour", "most_ascent", "longest_moving", "highest_point" or "top_speed".
    pub kind: String,
    /// The sport of a record per sport; `None` over all.
    pub activity: Option<String>, pub value: f64, pub tour: String, pub name: Option<String>,
    /// Start of the tour, if the list of tours knows it.
    pub started_ms: Option<i64> }
pub struct StatsMilestone {
    /// "ascent", "distance" or "distance_of".
    pub ladder: String,
    /// The sport of "distance_of".
    pub activity: Option<String>,
    pub current: f64, pub reached: Option<f64>, pub reached_at_ms: Option<i64>, pub next: Option<f64>, pub remaining: Option<f64> }
pub struct TourStats { pub sums: StatsSums, pub previous: Option<StatsSums>, pub sports: Vec<StatsSport>, pub bars: Vec<StatsBar>,
    pub records: Vec<StatsRecord>, pub milestones: Vec<StatsMilestone>,
    /// Tours whose values are not computed yet.
    pub waiting: u32,
    /// Start of the first tour of the account, for the bars of "Gesamt".
    pub first_tour_ms: Option<i64> }
pub struct ValuesRefreshInfo { pub recomputed: u32, pub terrain: u32, pub waiting: u32, pub failed: u32 }

#[uniffi::export] impl CoreApp {
    pub fn tour_statistics(&self, query: StatsQuery) -> Result<TourStats, CoreError>;
    pub fn refresh_tour_values(&self) -> Result<ValuesRefreshInfo, CoreError>;
}
```

Namen der Aufzählungen sind die `snake_case`-Namen, die serde für Base schreibt; `Ladder::DistanceOf(a)` wird `"distance_of"` + `activity`. Flug-Leitern (`Flights`, `FlightHours`) kommen in der Tour-Statistik nicht vor; tauchen sie auf, fallen sie heraus. Eine unbekannte `metric` ist ein Fehler mit dem Code, den `parse_activity` für eine unbekannte Sportart nutzt (gleiches Muster, eigener Text). `started_ms` der Rekorde: aus den Touren des Kontos nachgeschlagen (eine Abfrage für alle Rekorde, nicht eine je Rekord); wie, entscheidet der Bauende nach dem, was `core-app` bietet.

- [ ] **Step 1: Failing tests** in `crates/core-ffi/tests/stats.rs` (Aufbau wie `tests/ffi.rs`: `setup`, `open`, `Quiet`; eine Tour entsteht wie in `recording_round_trip_over_ffi`):
  - `statistics_of_a_recorded_tour`: nach einer aufgezeichneten Tour liefert `tour_statistics` mit `period: None`, einem Balken, der die Tour enthält, `sums.tours == 1`, `sums.distance_m` gleich der Distanz aus `list_tracks()` (Toleranz 1e-6), `bars.len() == 1` mit derselben Distanz, mindestens einen Rekord `longest_tour` mit `tour == id`, `name` und `started_ms == Some(started_ms der Liste)`, `first_tour_ms == Some(...)`, `waiting == 0`.
  - `a_span_outside_counts_nothing`: `period` weit in der Vergangenheit → `sums.tours == 0`, Rekorde trotzdem da.
  - `milestones_name_their_ladder`: `milestones` enthält `ladder == "ascent"` und `"distance"` mit `activity == None`, `remaining == next - current`.
  - `unknown_metric_is_an_error`: `metric: "speed"` → `CoreError::Failed` mit dem Code wie bei unbekannter Sportart.
  - `refresh_reports_and_is_repeatable`: `refresh_tour_values()` zweimal; der zweite Lauf hat `recomputed == 0 && terrain == 0`.
  - `empty_account_is_empty`: ohne Touren `sums.tours == 0`, `records.is_empty()`, `first_tour_ms == None`, die beiden Gesamt-Leitern sind da.
- [ ] **Step 2:** `cargo test -p core-ffi --test stats` → schlägt fehl (Funktionen fehlen).
- [ ] **Step 3:** `stats.rs` schreiben; Umsetzung der Typen mit `From`-Funktionen, keine Rechnung außer dem Nachschlagen von `started_ms`.
- [ ] **Step 4:** `cargo test -p core-ffi`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`, `cargo check -p core-ffi --features bindgen` → grün.
- [ ] **Step 5:** Commit `Expose the tour statistics and the recompute pass to Trail`.

### Task 2: Zeiträume und Texte in Swift (rein)

**Files:**
- Create: `apps/trail/ZeroGridTrail/Stats/StatsPeriods.swift`, `apps/trail/ZeroGridTrail/Stats/StatsTexts.swift`
- Test: `apps/trail/ZeroGridTrailTests/StatsPeriodsTests.swift`, `apps/trail/ZeroGridTrailTests/StatsTextsTests.swift`

**Interfaces:**
- Consumes: die erzeugten Swift-Typen aus Task 1 (UniFFI: `StatsSpan(fromMs:toMs:fromDay:toDay:)`, `StatsQuery(period:previous:bars:metric:)`, `TourStats`, `StatsSums`, `StatsSport`, `StatsBar`, `StatsRecord`, `StatsMilestone` mit camelCase-Feldern); `Format` (`Plan/Format.swift`), `Activity.name`.
- Produces:

```swift
enum StatsPeriod: Equatable { case weeks, year(Int), all }
enum StatsMetric: String, CaseIterable { case time, distance, ascent   // rawValue is the core's name
    var title: String }                                                  // "Zeit", "Distanz", "Aufstieg"
enum StatsPeriods {
    static let weeksDays = 28
    static func query(_ period: StatsPeriod, metric: StatsMetric, now: Date, firstYear: Int?, calendar: Calendar) -> StatsQuery
    static func barLabels(_ period: StatsPeriod, now: Date, firstYear: Int?, calendar: Calendar) -> [String]
    static func year(of ms: Int64, calendar: Calendar) -> Int
    /// "‹" is possible while `year > firstYear`, "›" while `year < current year`.
    static func canStep(_ period: StatsPeriod, by: Int, now: Date, firstYear: Int?, calendar: Calendar) -> Bool
}
enum StatsTexts {
    static let months = ["Jan","Feb","Mär","Apr","Mai","Jun","Jul","Aug","Sep","Okt","Nov","Dez"]
    static func previousNote(_ period: StatsPeriod, value: String) -> String?   // weeks: "davor: v"; year(y): "\(y-1): v"; all: nil
    static func barValue(_ bar: StatsBar, metric: StatsMetric) -> Double        // seconds, metres, metres: no arithmetic
    static func barText(_ bar: StatsBar, metric: StatsMetric) -> String         // formatted for the accessibility value
    static func sportFacts(_ row: StatsSport) -> String                         // "{Zeit} · {Distanz} · ↑ {Aufstieg} · ↓ {Abstieg}"
    static func sportShare(_ row: StatsSport, of rows: [StatsSport], metric: StatsMetric) -> Double // width 0...1 relative to the first row (the core sorted)
    static func recordTitle(_ record: StatsRecord) -> String                    // "Längste Tour" / "Rad: längste Tour" …
    static func recordValue(_ record: StatsRecord) -> String                    // distance, metres, hours, km/h by kind
    static func recordName(_ record: StatsRecord, date: (Int64) -> String) -> String // name, else date of `startedMs`, else "Tour"
    static func ladderName(_ milestone: StatsMilestone, value: Double) -> String // "10.000 Höhenmeter", "500 km", "100 km Rad"
    static func milestoneReached(_ milestone: StatsMilestone, date: (Int64) -> String) -> String? // "✓ … · 12.03.2026", "✓ …", nil
    static func milestoneNext(_ milestone: StatsMilestone) -> String?           // "… – noch 1,2 km" from `remaining`, nil above the last step
    static func waiting(_ count: UInt32) -> String?                             // nil, "1 Tour wird noch berechnet", "n Touren werden noch berechnet"
}
```

Die Grenzen folgen `apps/base/ui/src/stats-periods.ts` Zeile für Zeile (`queryFor`, `barLabels`, `yearEnd`, `spanUntil`); Tagesanfänge über `calendar.startOfDay` und `calendar.date(byAdding:)`, nie über 86 400 s. `fromDay`/`toDay` sind `YYYY-MM-DD` des Kalenders. `firstYear == nil` oder später als das laufende Jahr → nur das laufende Jahr. Zahlen der Leitern mit Tausenderpunkt wie `Format`; wo `Format` eine passende Funktion hat, wird sie benutzt (`distance`, `distanceParts`, `hours`, `hoursParts`, `metresNumber`, `kmhNumber`), sonst kommt eine neue dort hinein.

- [ ] **Step 1: Failing tests** (Kalender `Europe/Berlin`, gregorianisch, `now` fest):
  - `StatsPeriodsTests`:
    - `testWeeksCoverTodayAndTwentyEightDays`: now = 2026-12-10 15:00 → `period.fromDay == "2026-11-13"`, `toDay == "2026-12-11"`, 28 Balken, erster `fromDay == "2026-11-13"`, letzter `fromDay == "2026-12-10"`, `previous.fromDay == "2026-10-16"`, `previous.toDay == "2026-11-13"`.
    - `testWeeksAcrossTheClockChange`: now = 2026-11-05 12:00 (Umstellung am 25.10.) → 28 Balken, jeder `toMs` gleich dem `fromMs` des nächsten, der Balken des 25.10. ist 25 h lang.
    - `testCurrentYearEndsTomorrow`: now = 2026-12-10 → `.year(2026)`: `period.toDay == "2026-12-11"`, 12 Balken, Dezember-Balken `toDay == "2026-12-11"`; now = 2026-03-10 → April-Balken `fromMs == toMs`; `previous` = ganzes 2025.
    - `testPastYearIsWhole`: `.year(2024)` bei now 2026 → `period` 2024-01-01 … 2025-01-01, Februar-Balken endet `2024-03-01`.
    - `testAllHasOneBarPerYear`: firstYear 2024, now 2026-12-10 → `period == nil`, `previous == nil`, 3 Balken, letzter `toDay == "2026-12-11"`; firstYear nil oder 2030 → 1 Balken.
    - `testLabels`: weeks → Tage des Monats als Text (erster "13", letzter "10"); year → `StatsTexts.months`; all → ["2024","2025","2026"].
    - `testStepping`: `.year(2026)`, firstYear 2024, now 2026: zurück ja, vor nein; `.year(2024)`: zurück nein, vor ja; `.weeks`/`.all`: beides nein.
    - `testMetricNamesAreTheCoresNames`: rawValues `time`, `distance`, `ascent`.
  - `StatsTextsTests`: je Funktion die Fälle aus den Kommentaren oben, mit festen Werten: `previousNote` (drei Fälle), `recordTitle` (über alles und je Sportart für alle fünf Arten, „Keine Angabe“ kommt über `Activity.name`), `recordName` (Name; ohne Name Datum; ohne beides „Tour“), `ladderName` (`ascent` 10000 → „10.000 Höhenmeter“, `distance` 500000 → „500 km“, `distance_of` bike 100000 → „100 km Rad“), `milestoneReached` (mit Datum, ohne Datum, nichts erreicht → nil), `milestoneNext` (`remaining` 1200 auf der Distanzleiter → enthält „noch 1,2 km“; `next == nil` → nil), `waiting` (0, 1, 3), `sportShare` (erste Zeile 1.0, zweite anteilig, Größter 0 → 0), `barValue` je Messgröße.
- [ ] **Step 2:** Die Tests können unter Linux nicht laufen. Stattdessen: Wegwerf-Datei im Scratchpad mit Stand-ins für die erzeugten Typen und für `Format`/`Activity`, die Testfälle als `precondition`; vor der Umsetzung schlägt das Übersetzen fehl.
- [ ] **Step 3:** Beide Dateien schreiben (nur `Foundation`).
- [ ] **Step 4:** Wegwerf-Datei übersetzen und ausführen → alle Bedingungen halten; `swiftc -parse` über die vier neuen Dateien.
- [ ] **Step 5:** Commit `Compute the statistics periods and texts in Trail`.

### Task 3: StatsController – Laden, Nachrechnen, Kontowechsel

**Files:**
- Create: `apps/trail/ZeroGridTrail/Stats/StatsController.swift`
- Modify: `apps/trail/ZeroGridTrail/ZeroGridTrailApp.swift` (anlegen, verdrahten), `apps/trail/ZeroGridTrail/Sheet/TrailSheet.swift` + `Map/MapScreen.swift` nur soweit nötig, um den Controller durchzureichen
- Test: `apps/trail/ZeroGridTrailTests/StatsControllerTests.swift`

**Interfaces:**
- Consumes: Task 1 (`core.tourStatistics(query:)`, `core.refreshTourValues()`), Task 2.
- Produces:

```swift
@MainActor final class StatsController: ObservableObject {
    @Published private(set) var period: StatsPeriod          // default .year(current year)
    @Published private(set) var metric: StatsMetric = .time
    @Published private(set) var shown: TourStats?            // nil: nothing to show yet
    @Published private(set) var shownPeriod: StatsPeriod?    // the period `shown` belongs to
    @Published private(set) var loading = false
    @Published private(set) var failure: String?
    /// The calls into the core, replaceable in tests.
    init(statistics: @escaping @Sendable (StatsQuery) throws -> TourStats,
         refresh: @escaping @Sendable () throws -> ValuesRefreshInfo,
         now: @escaping () -> Date = Date.init, calendar: Calendar = .current)
    convenience init(core: CoreApp)
    func appeared()                    // page opened: load
    func disappeared()
    func choose(_ period: StatsPeriod)
    func choose(_ metric: StatsMetric)
    func step(_ by: Int)               // year back / forward, within `StatsPeriods.canStep`
    var barLabels: [String] { get }    // for `shownPeriod`
    func reset()                       // account changed: forget everything, void running loads, back to defaults
    func valuesMayBeStale()            // start, sync settled, tours changed: recompute pass in the background
}
```

Regeln: Jede Ladung trägt eine Nummer; nur die jüngste darf `shown`, `shownPeriod`, `failure` setzen. Scheitert eine Ladung, ist `shown = nil` (keine alten Zahlen unter der Fehlermeldung). `firstYear` für die Anfrage kommt aus `shown?.firstTourMs`; ist es unbekannt und „Gesamt“ gewählt, lädt der Controller einmal und, wenn die Antwort ein früheres erstes Jahr nennt als angefragt, ein zweites Mal mit den richtigen Balken. Ein Wechsel der Messgröße lädt neu (der Kern sortiert die Sportarten). `valuesMayBeStale()`: höchstens ein Lauf von `refresh` zugleich; ein Aufruf währenddessen merkt genau einen Nachlauf vor. Nach einem Lauf mit `recomputed + terrain > 0` lädt die Seite neu, wenn sie offen ist; auch wenn `shown?.waiting > 0` war. Ein Fehler des Laufs wird nicht gezeigt (nur `print` wie sonst in Trail üblich, sonst still).

Verdrahtung in `ZeroGridTrailApp.swift`: Controller neben `tracks` anlegen; `valuesMayBeStale()` einmal nach dem Start, in `sync.onSettled` und `sync.onToursChanged` (zusätzlich zu dem, was dort steht); in `account.onChanged` zuerst `reset()`, dann `valuesMayBeStale()`.

- [ ] **Step 1: Failing tests** (`StatsControllerTests`, `@MainActor`, Kern-Aufrufe als Closures mit Zählern und steuerbaren Antworten):
  - `testLoadsOnAppear`, `testChoosingAPeriodLoadsIt` (Anfrage hat die Grenzen aus `StatsPeriods.query`).
  - `testALateAnswerDoesNotReplaceANewerOne`: erste Antwort hängt, zweite Wahl antwortet, dann kommt die erste → `shownPeriod` bleibt die zweite.
  - `testAFailureShowsNoOldNumbers`.
  - `testResetForgetsEverything`: nach `reset()` `shown == nil`, `failure == nil`, Standardzeitraum, und eine vorher gestartete Ladung setzt nichts mehr.
  - `testAllAsksAgainWithTheFirstYear`.
  - `testOnlyOneRefreshRunsAndOneFollows`: drei `valuesMayBeStale()` während eines hängenden Laufs → insgesamt zwei Läufe.
  - `testARefreshThatChangedSomethingReloadsTheOpenPage`, `testARefreshThatChangedNothingDoesNot` (und kein dritter Lauf danach).
- [ ] **Step 2:** `swiftc -parse` der Testdatei; laufen können sie erst auf dem Mac.
- [ ] **Step 3:** Controller schreiben und verdrahten.
- [ ] **Step 4:** `swiftc -parse` über alle geänderten Dateien; die Lade- und Nachlauf-Logik zusätzlich in einer Wegwerf-Datei mit Stand-ins prüfen, soweit sie ohne `@MainActor`/Combine übersetzbar ist (sonst im Bericht begründen).
- [ ] **Step 5:** Commit `Load the statistics in Trail and recompute old tours in the background`.

### Task 4: Die Seite „Statistik“

**Files:**
- Create: `apps/trail/ZeroGridTrail/Stats/StatsView.swift`, `apps/trail/ZeroGridTrail/Stats/StatsChart.swift`, `apps/trail/ZeroGridTrailUITests/StatsUITests.swift`
- Modify: `Recording/ToursList.swift` (Knopf), `Sheet/SheetTabs.swift`, `Sheet/TrailSheet.swift` (Blatt zeigen), `Recording/TracksList.swift` (`open(id:)`, Text für `not_fetched_yet`)

**Interfaces:**
- Consumes: Task 2, Task 3; `TracksController`, `SegmentedBar`, `ZGButtonStyle`, `tileBackground`, `RemoteRoutesList` als Vorbild für ein Blatt mit `NavigationStack` und „Fertig“.
- Produces: `StatsView(stats: StatsController, openTour: (String) -> Void)`; `TracksController.open(id: String) -> Bool` (öffnet die Tour der Liste mit dieser Id wie `open(_:)`; ohne sie `message = "Diese Tour ist nicht mehr da."` und `false`).

Aufbau (von oben, in einer `ScrollView`; Titel „Statistik“, rechts „Fertig“ `stats-done`):

1. Zeitraum: `SegmentedBar` mit „4 Wochen“ (`stats-period-weeks`), dem Jahr (`stats-period-year`, Text ist die Jahreszahl), „Gesamt“ (`stats-period-all`); daneben bzw. darunter „‹“ (`stats-year-back`) und „›“ (`stats-year-next`), gesperrt nach `StatsPeriods.canStep`, nur beim Jahr sichtbar. Ein Tipp auf das Jahr wählt das zuletzt gezeigte Jahr.
2. Zeile `stats-waiting`, wenn `StatsTexts.waiting` etwas liefert.
3. Vier Kacheln im Raster 2 × 2 (`stats-tile-distance`, `-ascent`, `-moving`, `-tours`): Etikett, Wert + Einheit wie `Tile`, klein darunter Zweitwert („Abstieg …“, „Pausen …“) und die Notiz des Vorzeitraums (`StatsTexts.previousNote`). Eigene kleine Ansicht `StatsTile` in `StatsView.swift`; `accessibilityElement(children: .combine)`.
4. „Aktivität“: `SegmentedBar` Zeit / Distanz / Aufstieg (`stats-metric-time` …), darunter `StatsChart` (`stats-chart`): `BarMark` je Balken, Höhe `StatsTexts.barValue`, Farbe `ZG.Color.accent`, x-Beschriftung aus `barLabels` (bei 28 Tagen nur jede 7.; bei vielen Jahren ausdünnen), keine Legende, y-Achse ohne Linienflut; `accessibilityValue` nennt die Zahl der gefüllten Balken. Ohne einen gefüllten Balken bleibt die Fläche stehen (kein Springen der Seite).
5. „Sportarten“: je Zeile Name, Balken der Breite `sportShare`, darunter `sportFacts` (`stats-sport-<activity>`). Fehlt, wenn leer.
6. „Persönliche Rekorde“ mit „immer gesamt“ daneben: je Zeile Titel, Wert, Name; die ganze Zeile ist ein Knopf (`stats-record-<kind>` bzw. `stats-record-<activity>-<kind>`), `accessibilityLabel` „<Titel> öffnen“. Tipp: Blatt schließen, dann `openTour(record.tour)`.
7. „Meilensteine“ mit „immer gesamt“: je Leiter die Zeile des Erreichten (falls vorhanden) und die des Nächsten (`stats-ladder-<ladder>` bzw. `stats-ladder-distance_of-<activity>`).

Zustände: lädt und noch nichts da → `ProgressView`; `failure` → Text `stats-error` + „Erneut versuchen“; Konto ohne Touren (`sums.tours == 0 && records.isEmpty && waiting == 0` bei „Gesamt“ bzw. keine Rekorde überhaupt) → „Noch keine Touren. Zeichne eine Tour auf, dann erscheint hier deine Statistik.“ (`stats-empty`), Kacheln und Diagramm entfallen dann. `onAppear` → `stats.appeared()`, `onDisappear` → `stats.disappeared()`.

Knopf: in `ToursList` als erste Zeile der Liste ein Knopf „Statistik“ (`stats-open`, `ZGButtonStyle()` neutral, Symbol `chart.bar`), über einen neuen Parameter `showStatistics: () -> Void`, den `SheetTabs` und `TrailSheet` durchreichen; `TrailSheet` zeigt `StatsView` als `.sheet` wie `showingRemoteRoutes`. Der Rekord-Tipp ruft `tracks.open(id:)`.

`TracksList.swift`: In `setSectionActivity` und (falls es sie gibt) der Änderung für die ganze Tour: Fehler mit Code `not_fetched_yet` zeigen „Die Sportart lässt sich ändern, sobald die Tour vollständig abgeglichen ist.“ statt des allgemeinen Textes.

- [ ] **Step 1: UI-Test schreiben** (`StatsUITests`, Hilfen wie `TracksUITests`: `XCUIApplication.replaying()`, `recordWalk()`, `openTab("tours")`):
  - `testStatisticsOfARecordedTour`: Tour aufzeichnen → Reiter Touren → `stats-open` → `stats-tile-tours` enthält „1“; `stats-period-all` tippen → `stats-chart` existiert, `stats-record-longest_tour` existiert und nennt den Namen der Tour; `stats-metric-distance` tippen → Seite bleibt gefüllt; `stats-period-weeks` → `stats-tile-tours` enthält „1“; Jahr wählen → `stats-year-next` gesperrt; `stats-record-longest_tour` (nach `stats-period-all`) tippen → Blatt zu, `track-title` erscheint.
  - `testEmptyStatistics`: frische Daten → `stats-open` → `stats-empty` existiert, `stats-done` schließt.
- [ ] **Step 2:** `swiftc -parse` der Testdatei.
- [ ] **Step 3:** Ansicht, Diagramm, Knopf, `open(id:)`, Fehlertext schreiben.
- [ ] **Step 4:** `swiftc -parse` über alle geänderten Dateien; `grep`: jede Kennung aus `StatsUITests` kommt im App-Code vor; kein Aufruf von `core.tourStatistics`/`refreshTourValues` außerhalb des Controllers.
- [ ] **Step 5:** Commit `Show the statistics page in Trail`.

### Task 5: Doku und Übergabe an den Mac

**Files:**
- Modify: `README.md` (Abschnitt zu Trail/iOS: Statistik-Seite, Nachrechnen), `PLAN.md` falls dort der Stand der Statistik steht
- Create: `docs/superpowers/plans/2026-12-10-uebergabe-statistik-trail-mac.md`

Die Übergabe folgt `docs/superpowers/plans/2026-12-08-uebergabe-ui-trail-mac.md` (Aufbau, Ton, „was unter Linux geprüft wurde und was nicht“): Branch, zuerst `apps/trail/scripts/build-core.sh` (der Kern hat neue Funktionen), dann `apps/trail/scripts/test.sh`; Übersetzungsfehler beheben und notieren; welche Tests neu sind; Prüfliste am iPhone:

1. Vorher in Base sichern ist nicht nötig (kein neues Schema seit Meilenstein 1), aber Trail muss den Stand von `main` nach Meilenstein 1 haben: Die Datenbank des iPhones wird beim ersten Start auf Schema 13 gehoben; ein älteres Trail kann sie danach nicht mehr öffnen.
2. „Touren“ → „Statistik“ öffnet die Seite; „x Touren werden noch berechnet“ verschwindet von selbst.
3. Zahlen bei „Gesamt“ und im laufenden Jahr mit Base vergleichen (Distanz, Zeit, Touren; Aufstieg gleich, sobald abgeglichen).
4. Zeitraum und Messgröße umschalten, Jahr zurück und vor.
5. Rekord tippen → die Tour öffnet sich auf der Karte.
6. Hell und Dunkel lesbar; Querformat nicht gefordert.
7. Konto abmelden/wechseln → Seite zeigt nichts vom vorigen Konto.
8. Flugmodus → Seite funktioniert (alles lokal).
9. Akku/Flüssigkeit: Öffnen der Seite ruckelt nicht bei allen echten Touren.

Ergebnisse gehen nach `docs/superpowers/plans/2026-12-10-ergebnis-statistik-trail-mac.md`.

- [ ] **Step 1:** README und Übergabe schreiben.
- [ ] **Step 2:** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`; `swiftc -parse` über alle Swift-Dateien von `apps/trail`.
- [ ] **Step 3:** Commit `Document the statistics in Trail and hand over to the Mac`.
- [ ] **Step 4 (Controller):** Schlussprüfung, dann anhalten: zeigen, nach dem Push für den Mac-Build fragen.
