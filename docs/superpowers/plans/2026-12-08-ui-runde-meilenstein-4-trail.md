# UI-Runde, Meilenstein 4 (Trail): Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Trail bekommt den Aufbau aus dem Entwurf: eine freie Karte, ein Blatt in drei Stufen mit Unterwegs-Daten in der halben und vier Reitern in der obersten Stufe, Foto · Sprachnotiz · Text direkt über dem Blatt, alle Einstellungen an einem Ort, einen Blickrichtungskegel am Standortpunkt und eine Kamera, die offen bleibt.

**Architecture:** Die Unterwegs-Daten rechnet der Rust-Kern (`core-app`, neu `trip.rs`), damit Android sie erbt; Swift fragt sie einmal je Sekunde ab. In Swift entscheidet reine, getestete Logik, was zu sehen ist (`SheetLayout`, `TripTiles`, `RegionRow`, `HeadingCone`, `CameraZoom`); ein `SheetModel` hält Stufe, Reiter und Einstellungs-Pfad und ersetzt die heutigen Blätter „Regionen“ und „Einstellungen“. Vorhandene Bedienelemente ziehen mit unverändertem `accessibilityIdentifier` um; die Controller (`PlanController`, `RecordingController`, `TracksController`, `RegionsController`, `MediaController`) behalten ihre Aufgaben.

**Tech Stack:** Rust 1.90 (`core-app`, `core-ffi`, UniFFI), SwiftUI ab iOS 16.4, MapLibre Native iOS, AVFoundation (Kamera), CoreLocation (Kompass), XCTest/XCUITest.

**Spec:** `docs/superpowers/specs/2026-12-07-ui-runde-design.md` – vor jeder Aufgabe Abschnitt 4 („Trail“), 1.1–1.3, 1.5, „Was nicht passieren darf“ und „Beim Planen von Meilenstein 1“ Punkt 5 lesen. Bildentwurf: `.superpowers/brainstorm/107911-1796645785/content/trail-v2.html` (gilt vor `trail.html`).

## Global Constraints

- Code, Kommentare, Commit-Messages englisch; Texte der Oberfläche deutsch im Swift-Code, im Stil der vorhandenen.
- Workspace-Lints: kein `unwrap()`/`expect()`/`panic!` außerhalb von Tests. Vor jedem Commit, Exit-Status nicht durch Pipes verdecken: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `python3 scripts/make-tokens.py --check`. Commit-Trailer: `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.
- **Swift lässt sich auf diesem Rechner nicht bauen.** Jede Swift-Aufgabe endet mit den Prüfungen, die hier gehen (siehe „Swift-Prüfung unter Linux“), und sagt im Commit-Text nichts von „getestet“. Gebaut und getestet wird am Mac (Aufgabe 9); dort zuerst `apps/trail/scripts/build-core.sh`, dann `apps/trail/scripts/test.sh`.
- **Swift-Prüfung unter Linux** (nach jeder Swift-Aufgabe): jede in der Tabelle „heute → neu“ genannte Kennung kommt in `apps/trail/ZeroGridTrail` genau einmal als `accessibilityIdentifier` vor (`grep -rn '"<id>"'`); kein Verweis auf entfernte Typen oder Eigenschaften (`grep -rn "RecordingBar\|MapToolbar\|MapSideButtons\|RegionsScreen\|SettingsPresenter\|regions.showing\|showingSettings\|SavedLists\|listShown"` liefert nur, was die Aufgabe ausdrücklich stehen lässt); jede in UI-Tests benutzte Kennung gibt es im App-Code.
- **Keine Funktion geht verloren.** Die Tabelle „heute → neu“ unten wird in Aufgabe 9 Zeile für Zeile abgehakt.
- **Gespeicherte Werte behalten ihre Schlüssel:** `map.dark`, `map.reliefStrength`, `restThrottle`, `restDwellMin`, `restRadiusM`, `lastRecordingActivity`, `DeviationAlert.soundKey`, `TurnAnnouncer.notificationsKey`, `TurnAnnouncer.speechKey`, `MediaController.saveToLibraryKey`; alles im Kern (Kopplung, Adressen, Konto). Neu ist nur `trip.tiles`.
- Dunkel bleibt reines Schwarz mit dünnem Rand (`panelBackground`). Farben, Radien, Abstände nur aus `ZG` (`Design/Tokens.swift`, erzeugt – nicht von Hand ändern). Zahlen mit `.monospacedDigit()`.
- Je sichtbarer Ansicht höchstens eine Hauptaktion in Akzent; Löschen in `ZG.Color.danger` und nie Hauptaktion.
- **Foto, Sprachnotiz und Text sind während einer Aufzeichnung genau einen Tipp entfernt**, in der unteren und der halben Stufe; die drei Knöpfe sind mindestens 56 pt hoch (`MediaButtonLabel`). Die Bedienung der Sprachnotiz (`VoiceButton`: halten oder tippen/tippen) wird nicht angefasst.
- Das Repository ist öffentlich: keine echten Namen, Adressen, Schlüssel (Beispiele `alex`, `kim`, `192.0.2.0/24`).
- Branch `feature/ui-trail` von `main`, PR; pushen nur nach Rückfrage. Die leere Datei `zerogrid-server` im Wurzelordner gehört dem Nutzer und wird nie eingecheckt.

## Review Focus

1. **Aufzeichnung und Führung beginnen oder enden, während die andere läuft.** Erwartet: Die Kacheln zählen mit Aufzeichnung seit deren Beginn, sonst seit Beginn der Führung; beim Wechsel springt nichts auf Unsinn, die Seite „Unterwegs“ verschwindet nie unter dem Finger (wer auf „Route“ steht, bleibt dort; wer auf „Unterwegs“ steht und beides endet, landet auf „Route“). → Tests in Aufgabe 1 und 2.
2. **Die gespeicherte Kachel-Auswahl ist Unsinn** (kein Feld, unbekannte Namen aus einer späteren Version, doppelte, mehr als sechs, leer). Erwartet: Unbekanntes und Doppeltes fällt weg, höchstens sechs; bleibt nichts, gilt die Voreinstellung; ein Wert, den es gerade nicht gibt, zeigt „–“ am selben Platz. → Tests in Aufgabe 2.
3. **Eine Sprachnotiz läuft, und das Blatt wird ganz hochgezogen oder die Suche geöffnet.** Erwartet: Die Reihe Foto · Sprachnotiz · Text bleibt sichtbar, solange die Notiz läuft, damit „Stopp“ erreichbar ist; die Notiz geht nicht verloren. → Test in Aufgabe 2.
4. **Mehrere Fotos schnell hintereinander, „Fertig“ während ein Foto gesichert wird, die Aufzeichnung endet bei offener Kamera.** Erwartet: Jedes ausgelöste Foto ist genau einmal da (Tour oder Mediathek), die Kamera schließt nur durch „Fertig“. → Tests in Aufgabe 8.
5. **Eine Liste wird neu gelesen, während eine Zeile aufgeklappt ist** (Abgleich, Fortschritt beim Laden, Antwort von Base). Erwartet: Die Zeile bleibt offen (gemerkt nach `id`, nicht nach Platz); ist sie weg, ist nichts offen; kein Knopf wirkt auf eine andere Zeile. → Regel und UI-Test in Aufgabe 5.
6. **Ein Verweis führt von außen in die Einstellungen** („An Base senden“ ohne Kopplung, „Regionen laden“ im Hinweis, ein gescannter Konto-Code), während das Blatt unten ist, die Suche offen oder eine Tour gewählt. Erwartet: Blatt ganz oben, richtiger Reiter, richtige Unterseite; die gewählte Tour bleibt gewählt. → Tests in Aufgabe 2.
7. **Kein verlässlicher Kompass** (Simulator, Störung, App im Hintergrund). Erwartet: kein Kegel statt eines falschen; der Kompass läuft nur bei sichtbarer Karte. → Tests in Aufgabe 7.

## Heute → neu

| Heute | Kennung | Neu |
|---|---|---|
| Suche oben | `SearchBar` | bleibt |
| Leiste Sommer/Winter, Hell/Dunkel, Regler | `base-summer`, `base-winter`, `look-light`, `look-dark`, `slope-opacity`, `relief-strength` | Einstellungen → Kartendarstellung |
| Wegpunkte / Abschnitte | `mode-waypoints`, `mode-sections` | bleibt, direkt unter der Suche; weg bei Stufe „ganz oben“ und offener Suche |
| „…“-Menü | `map-settings`, `open-settings` | entfällt; Reiter „Einstellungen“ (`tab-settings`) |
| Signalton, Mitteilung, Ansage | `deviation-sound`, `turn-notifications`, `turn-speech` | Einstellungen → Navigation |
| Rast nach, Rastumkreis, Drosseln, Mediathek | `rest-dwell`, `rest-radius`, `rest-throttle`, `save-photos-to-library` | Einstellungen → Aufzeichnung |
| Kamera-Knopf (ohne Aufzeichnung) | `camera` | bleibt rechts über dem Blatt |
| Aufzeichnen-Knopf | `record` | im Blatt, untere Stufe |
| Standort | `center-location`, `location-accuracy` | bleibt rechts |
| Aufzeichnungsleiste: Zeit, Strecke, Aufstieg | `recording-time`, `recording-distance`, `recording-ascent` | Blatt unten (`recording-bar` ist das Blatt-Element der Aufzeichnung) |
| Aktivität wechseln | `recording-activity`, `switch-<a>` | Blatt halb, über den Kacheln |
| Rast-Hinweis | `rest-hint` | Blatt halb, unter den Kacheln |
| Foto · Notiz · Text | `media-photo`, `media-voice`, `media-text` | Reihe über dem Blatt (unten und halb) |
| Pause / Beenden | `recording-pause`, `recording-stop` | Blatt halb, unter den Kacheln |
| Drosseln in der Leiste | `recording-throttle` | **gestrichen** (steht nur noch in Einstellungen → Aufzeichnung) |
| Start- und Ende-Karte | `start-recording`, `activity-<a>`, `start-cancel`, `save-track`, `track-save`, `track-discard`, `discard-*` | bleiben über der Karte, neues Aussehen |
| `TurnBanner`, `GuideBar`, alle Hinweise | `guide-bar`, `guide-follow`, `guide-stop`, … | bleiben |
| Summen, Profil, Führen, Rückgängig, Leeren | `plan-totals`, `plan-profile`, `guide-toggle`, `plan-undo`, `plan-clear` | Blatt unten |
| Profil-Optionen, Höhenprofil, Legende, Zahlen, Etappen, Speichern | `option-*`, `plan-stage-*`, `plan-note`, `route-save`, `route-save-new` | Blatt halb, Seite „Route“ |
| Umschalter Routen/Tracks | `saved-lists` | entfällt; Reiter `tab-routes`, `tab-tours` |
| Routenzeile (Tipp lädt) | `route-row-N` | Tipp klappt auf: `route-load-N`, `route-rename-N`, `route-delete-N`; Wischen bleibt |
| „Vom Desktop übernehmen“ | `routes-from-desktop` | am Ende der Routen, Text „Route von Base holen“ |
| Track-Zeile (Tipp öffnet) | `track-row-N` | Tipp klappt auf: `track-open-N`, `track-send-N`, `track-delete-N` |
| Track-Ansicht | `track-back`, `track-title`, … | bleibt; „‹ Touren“ statt „‹ Tracks“ |
| Knopf „Regionen“, Blatt „Regionen“ | `regions-open`, `regions-done` | entfällt; Reiter `tab-maps` |
| Schalter „Aktiv“ | `region-enabled-<id>` | Aktion `region-hide-<id>` („Ausblenden“/„Einblenden“), Marke „ausgeblendet“ |
| Aktualisieren, Laden, Abbrechen | `region-update-<id>`, `region-load-<id>`, `region-cancel-<id>` | in der aufgeklappten Zeile; Abbrechen in der Zeile |
| Zahnrad in „Regionen“, „Fertig“ der Einstellungen | `open-settings`, `settings-done` | entfallen (Reiter) |
| „Verbindungen öffnen“ | `open-connections`, `regions-no-connection` | bleibt, im Reiter „Karten“ |
| Systemkamera („Use Photo“/„Retake“) | – | eigene Aufnahmeansicht: `camera-shutter`, `camera-cancel` („Fertig“), `camera-flip` (Frontkamera); Blitz und Live Photo **gestrichen** |

## File Structure

| Datei | Verantwortung |
|---|---|
| `crates/core-app/src/trip.rs` (neu), `app.rs`, `guide/app.rs`, `lib.rs` | Unterwegs-Daten: Zähler der Aufzeichnung oder der Führung, Tempo, Höhe, Rest bis zum Ziel. |
| `crates/core-ffi/src/track.rs`, `lib.rs` | `TripInfo`, `CoreApp::trip_status`. |
| `apps/trail/ZeroGridTrail/Sheet/SheetModel.swift` (neu) | Stufe, Reiter, halbe Seite, Pfad der Einstellungen; reine Regeln in `SheetLayout`. |
| `Sheet/TrailSheet.swift` (neu, ersetzt `Plan/PlanSheet.swift`) | Das Blatt: wählt je Stufe die Ansicht. |
| `Sheet/SheetSummary.swift` (neu) | Untere Stufe: Zeile(n) und Bedienung. |
| `Sheet/TripPanel.swift`, `Sheet/RoutePanel.swift` (neu) | Halbe Stufe: „Unterwegs“ und „Route“ (Inhalt des heutigen `PlanSheet.details`). |
| `Sheet/SheetTabs.swift` (neu) | Oberste Stufe: vier Reiter. |
| `Trip/TripTiles.swift`, `Trip/TripController.swift` (neu) | Kacheln: Auswahl, Texte; fragt den Kern ab. |
| `Map/MapScreen.swift`, `Map/MapChrome.swift` (neu) | Karte mit Suche, Wegpunkte/Abschnitte, Reihe Foto · Sprachnotiz · Text, Kamera, Standort. `Map/MapToolbar.swift` entfällt. |
| `Recording/RecordingBar.swift` → `Recording/RecordingPanels.swift` | Nur noch `ActivityChips`, `StartRecordingPanel`, `SaveTrackPanel`. |
| `Plan/RoutesList.swift`, `Recording/TracksList.swift` (Ansicht in `Recording/ToursList.swift`), `Regions/MapsTab.swift` (ersetzt `RegionsScreen.swift`), `Regions/RegionRow.swift` (neu) | Listen nach 1.5. |
| `Settings/SettingsScreen.swift`, `Settings/SettingsPages.swift` (neu), `Settings/TripTilesPage.swift` (neu), `Settings/BaseCode.swift` | Übersicht und Unterseiten. |
| `Design/Components.swift` | Neu: `Tile`, `ZGButtonStyle`, `SegmentedBar`, `ExpandableRow`. |
| `Map/HeadingDot.swift`, `Location/HeadingSource.swift` (neu), `Location/MapLocationManager.swift`, `Map/MapView.swift` | Blickrichtung. |
| `Media/CaptureCamera.swift` (neu), `Media/CameraCapture.swift`, `Media/MediaController.swift` | Kamera, die offen bleibt. |
| `apps/trail/ZeroGridTrailTests/*`, `ZeroGridTrailUITests/*`, `ZeroGridTrailUITests/SheetHelpers.swift` (neu) | Tests. |
| `README.md`, `PLAN.md`, Spec, `docs/superpowers/plans/2026-12-08-uebergabe-ui-trail-mac.md` (neu) | Stand, Entscheidungen, Übergabe. |

---

### Task 1: Unterwegs-Daten im Kern

**Files:**
- Create: `crates/core-app/src/trip.rs`
- Modify: `crates/core-app/src/app.rs` (`Inner`, `handle_fix`), `crates/core-app/src/guide/app.rs` (`start_guidance`, `guide_from_waypoint`, `stop_guidance`, Ankunft in `guide_fix`), `crates/core-app/src/lib.rs`, `crates/core-ffi/src/track.rs`, `crates/core-ffi/src/lib.rs`
- Test: `crates/core-app/src/trip.rs` (`#[cfg(test)]`), ein Test in `crates/core-ffi/src/track.rs`

**Interfaces:**
- Produces (Rust):
  ```rust
  pub enum TripSource { None, Recording, Guidance }
  pub struct TripStatus {
      pub source: TripSource,
      pub speed_mps: Option<f64>,   // last fix, only if younger than 10 s and it has a speed >= 0
      pub ele_m: Option<f64>,       // last fix
      pub distance_m: f64, pub elapsed_s: f64, pub moving_s: f64,
      pub ascent_m: Option<f64>, pub descent_m: Option<f64>,
      pub avg_moving_speed_mps: Option<f64>, // None while moving_s < 1
      pub to_destination_m: Option<f64>,     // only while guiding
      pub arrival_ms: Option<i64>,           // now_ms + remaining time, only while guiding and the route has times
  }
  impl App { pub fn trip_status(&self, now_ms: i64) -> TripStatus }
  ```
- Produces (FFI): `TripInfo` (dieselben Felder, `source: String` = `"none"`/`"recording"`/`"guidance"`), `CoreApp::trip_status(now_ms: i64) -> TripInfo`; in Swift `core.tripStatus(nowMs:)`.

Regeln:
- Mit Aufzeichnung (auch pausiert) kommen Strecke, Zeiten, Auf-/Abstieg und Ø Tempo aus den Statistiken des Recorders (dieselben wie `RecordingStatus.stats`, `total_time_s` → `elapsed_s`).
- Führung ohne Aufzeichnung: Ein zweiter `Recorder` im Speicher (`Activity::Other`), der mit dem Beginn der Führung startet und jeden Fix bekommt, solange die Führung läuft – auch während einer Aufzeichnung, damit nach deren Ende weitergezählt wird. Dieselbe Ausdünnung wie in `Inner::record` (gemeinsame Hilfsfunktion herausziehen). Nichts davon wird gespeichert. „Ab hier führen“ bei laufender Führung setzt ihn nicht zurück. Er endet mit `stop_guidance` und mit der Ankunft.
- Weder noch: `source: None`, Zähler 0, Auf-/Abstieg und Ø `None`; Tempo und Höhe weiter aus dem letzten Fix.

- [ ] **Step 1: Tests schreiben** (Muster der vorhandenen Tests in `app.rs`, die Fixe über `handle_fix` einspielen; Route über `guide::testing::plan_along`):
  - `idle_has_speed_and_elevation_only`: ein Fix mit `speed 1.5`, `ele 800`, `trip_status(fix.time_ms + 1_000)` → `source == None`, `speed_mps == Some(1.5)`, `ele_m == Some(800.0)`, `distance_m == 0.0`, `ascent_m == None`, `to_destination_m == None`.
  - `stale_fix_has_no_speed`: derselbe Fix, `trip_status(fix.time_ms + 10_001)` → `speed_mps == None`, `ele_m == Some(800.0)`.
  - `recording_counts_from_its_start`: aufzeichnen, 60 Fixe im Sekundentakt über 300 m mit 20 m Abstieg → `source == Recording`, `distance_m`, `moving_s`, `elapsed_s`, `ascent_m` gleich den Werten aus `recording_status().stats`, `descent_m` ≥ 15, `avg_moving_speed_mps` ≈ `distance_m / moving_s` (±0.01).
  - `guidance_without_recording_counts_from_its_start`: Führung starten, Fixe entlang der Route → `source == Guidance`, `distance_m > 0`, `to_destination_m == guidance_status().to_destination.distance_m`, `arrival_ms == Some(now + time_s * 1000)`; `list_tracks()` bleibt leer.
  - `recording_takes_over_and_guidance_resumes`: Führung, 30 Fixe, Aufzeichnung starten, 30 Fixe → `source == Recording`, `distance_m` nur die zweite Hälfte (± 10 %), `to_destination_m.is_some()`; Aufzeichnung beenden → `source == Guidance`, `distance_m` die ganze Strecke (± 10 %).
  - `stopping_guidance_clears_its_counters`: nach `stop_guidance` → `source == None`, `distance_m == 0.0`.
  - `guide_from_waypoint_keeps_counters`: nach 30 Fixen `guide_from_waypoint(1)` → `distance_m` unverändert.
  - FFI: `trip_info_maps_source` → `"none"`, `"recording"`, `"guidance"`.

- [ ] **Step 2: Rot sehen.** Run: `cargo test -p core-app trip` · Expected: Übersetzungsfehler „cannot find function `trip_status`“.

- [ ] **Step 3: `trip.rs` und die Anschlüsse schreiben**, danach die FFI-Seite.

- [ ] **Step 4: Grün sehen.** Run: `cargo test -p core-app trip && cargo test -p core-ffi && cargo clippy --workspace --all-targets -- -D warnings` · Expected: Exit 0. Zusätzlich die Android-Prüfung der CI nicht brechen: `cargo check -p core-ffi` genügt hier.

- [ ] **Step 5: Commit** – „Compute trip figures for a recording or the guidance in the core“.

---

### Task 2: Reine Swift-Logik mit Unit-Tests

**Files:**
- Create: `apps/trail/ZeroGridTrail/Sheet/SheetModel.swift`, `Trip/TripTiles.swift`, `Regions/RegionRow.swift`
- Create: `apps/trail/ZeroGridTrailTests/SheetLayoutTests.swift`, `TripTilesTests.swift`, `RegionRowTests.swift`
- Modify: `Settings/BaseCode.swift` (`SettingsPage`), `Plan/Format.swift`

**Interfaces:**
- Produces:
  ```swift
  enum SheetStep { case collapsed, half, full }
  enum SheetTab: String, CaseIterable { case routes, tours, maps, settings }   // title: Routen, Touren, Karten, Einstellungen
  enum HalfPage: String { case trip, route }                                   // title: Unterwegs, Route
  enum SettingsPage: Hashable { case account, connections, mapLook, navigation, recording, tripTiles, about }

  struct MapChrome: Equatable { let modeSwitch, mediaRow, camera, locationButton: Bool }

  enum SheetLayout {
      static let collapsedHeight: CGFloat = 132
      static func halfPages(recording: Bool, guiding: Bool, hasRoute: Bool) -> [HalfPage]
      static func halfPage(wanted: HalfPage, pages: [HalfPage]) -> HalfPage
      static func chrome(step: SheetStep, searchOpen: Bool, recording: Bool, voiceRunning: Bool) -> MapChrome
      /// Distance from the bottom of the screen to the lower edge of what sits above the sheet.
      static func bottomInset(step: SheetStep, containerHeight: CGFloat) -> CGFloat
  }

  @MainActor final class SheetModel: ObservableObject {
      @Published var detent: PresentationDetent          // SheetModel.collapsed, .medium, .large
      @Published var tab: SheetTab = .routes
      @Published var half: HalfPage = .route
      @Published var settingsPath: [SettingsPage] = []
      static let collapsed = PresentationDetent.height(SheetLayout.collapsedHeight)
      static let detents: Set<PresentationDetent> = [collapsed, .medium, .large]
      var step: SheetStep { get }
      func open(_ tab: SheetTab)                 // full, that tab; settings: overview
      func openSettings(_ page: SettingsPage?)   // full, tab settings, path [page] or []
      func collapse()
      func tripStarted()                         // half = .trip (a recording or the guidance began)
  }

  enum TripTile: String, CaseIterable {
      case speed, avgSpeed, elevation, ascent, descent, distance, time, movingTime, toDestination, arrival, clock
      var title: String  // Tempo, Ø Tempo, Höhe, Aufstieg, Abstieg, Strecke, Zeit, Zeit in Bewegung, Noch bis Ziel, Ankunft etwa, Uhrzeit
      static let defaults: [TripTile] = [.speed, .elevation, .ascent, .avgSpeed, .distance, .toDestination]
      static let maxCount = 6
      static let storageKey = "trip.tiles"
      static func parse(_ stored: Any?) -> [TripTile]
      static func load(_ defaults: UserDefaults) -> [TripTile]
      static func save(_ tiles: [TripTile], _ defaults: UserDefaults)
      func text(_ info: TripInfo, now: Date, zone: TimeZone) -> (value: String, unit: String)
  }

  enum RegionMark: Equatable { case hidden, updateAvailable }   // text: „ausgeblendet“, „neuere Version verfügbar“
  enum RegionAction: Equatable { case update, hide, unhide, delete, load, cancel }
  struct RegionRowView: Equatable { let mark: RegionMark?; let inRow: RegionAction?; let actions: [RegionAction] }
  enum RegionRow {
      static func installed(enabled: Bool, updateAvailable: Bool, downloading: Bool) -> RegionRowView
      static func offered(downloading: Bool) -> RegionRowView
  }
  ```
  `Format.distanceParts(_ m: Double) -> (String, String)` und `Format.hoursParts(_ s: Double) -> (String, String)`: dieselben Zahlen wie `Format.distance`/`Format.hours`, Einheit getrennt.

Regeln:
- `halfPages`: läuft eine Aufzeichnung oder Führung → `[.trip]`, mit Route `[.trip, .route]`; sonst `[.route]`. `halfPage`: `wanted`, wenn in `pages`, sonst `pages[0]`.
- `chrome`: `modeSwitch` = nicht `full` und Suche zu. `mediaRow` = Aufzeichnung läuft und (nicht `full` und Suche zu, **oder** `voiceRunning`). `camera` = keine Aufzeichnung, nicht `full`, Suche zu. `locationButton` = nicht `full`.
- `bottomInset`: `collapsed` → `collapsedHeight + 10`; `half` → `containerHeight / 2 + 10`; `full` → wie `half`.
- `parse`: nur ein Feld von Zeichenketten zählt; Unbekanntes und Doppeltes fällt weg, nach sechs wird abgeschnitten; bleibt nichts, `defaults`.
- `text`: Tempo und Ø Tempo in km/h mit einer Nachkommastelle und Komma (`"4,6"`, `"km/h"`); Höhe, Auf-, Abstieg ganze Meter mit schmalem Leerzeichen als Tausendertrenner wie `Format.elevation`; Strecke und „Noch bis Ziel“ über `distanceParts`; Zeit und Zeit in Bewegung über `hoursParts`; Ankunft und Uhrzeit `"HH:mm"`, Einheit leer. Fehlt der Wert: `("–", "")`. Bei `source == "none"` zeigen Strecke, Zeiten, Auf-/Abstieg, Ø Tempo „–“ (nicht 0).
- `RegionRow.installed`: lädt gerade → `inRow: .cancel`, keine Aktionen; sonst Aktionen `[.update]` (nur bei `updateAvailable`) + `[.hide]` bzw. `[.unhide]` + `[.delete]`. Marke: `hidden` vor `updateAvailable`. `offered`: lädt → `inRow: .cancel`; sonst `[.load]`.

- [ ] **Step 1: Tests schreiben.**
  - `SheetLayoutTests`: `halfPages(false,false,true) == [.route]`; `(true,false,false) == [.trip]`; `(true,false,true) == [.trip,.route]`; `(false,true,true) == [.trip,.route]`; `halfPage(.trip, [.route]) == .route`; `halfPage(.route, [.trip,.route]) == .route`. `chrome(.collapsed, false, true, false) == MapChrome(modeSwitch: true, mediaRow: true, camera: false, locationButton: true)`; `chrome(.half, false, false, false).camera == true`; `chrome(.full, false, true, false) == MapChrome(false,false,false,false)`; `chrome(.full, false, true, true).mediaRow == true`; `chrome(.collapsed, true, true, true).mediaRow == true`; `chrome(.collapsed, true, false, false) == MapChrome(false,false,false,true)`. `bottomInset(.collapsed, 844) == 142`, `bottomInset(.half, 844) == 432`.
  - `SheetModel`: `openSettings(.connections)` → `detent == .large`, `tab == .settings`, `settingsPath == [.connections]`; danach `open(.maps)` → `tab == .maps`; `openSettings(nil)` → `settingsPath == []`; `collapse()` lässt `tab` stehen; `tripStarted()` → `half == .trip`.
  - `TripTilesTests`: `parse(nil) == defaults`; `parse("abc") == defaults`; `parse([]) == defaults`; `parse(["speed","speed","wind","clock"]) == [.speed,.clock]`; sieben gültige → die ersten sechs; `save` dann `load` gibt dieselbe Reihenfolge. Mit `TripInfo(source: "recording", speedMps: 1.28, eleM: 1284.4, distanceM: 7300, elapsedS: 6120, movingS: 5400, ascentM: 412, descentM: nil, avgMovingSpeedMps: 1.2, toDestinationM: nil, arrivalMs: nil)`: `.speed → ("4,6","km/h")`, `.elevation → ("1 284","m")`, `.distance → ("7,3","km")`, `.descent → ("–","")`, `.toDestination → ("–","")`, `.arrival → ("–","")`; `.clock` bei 13:05 Ortszeit `("13:05","")`; `arrivalMs` gesetzt → `"HH:mm"` in `zone`. Mit `source: "none"`: `.distance → ("–","")`, `.speed` weiter mit Wert.
  - `RegionRowTests`: `installed(true,false,false) == RegionRowView(mark: nil, inRow: nil, actions: [.hide,.delete])`; `installed(false,true,false) == (.hidden, nil, [.update,.unhide,.delete])`; `installed(true,true,false).mark == .updateAvailable`; `installed(true,true,true) == (.updateAvailable, .cancel, [])`; `offered(false).actions == [.load]`; `offered(true) == (nil,.cancel,[])`.

- [ ] **Step 2: Logik schreiben.** `SettingsPage` wird nur erweitert; `SettingsScreen` bekommt für die neuen Fälle vorerst `EmptyView()` (Aufgabe 6 füllt sie).

- [ ] **Step 3: Swift-Prüfung unter Linux** (siehe Global Constraints). Die Tests laufen erst am Mac.

- [ ] **Step 4: Commit** – „Add the rules of Trail's new sheet, trip tiles and region rows“.

---

### Task 3: Bausteine und Aussehen

**Files:**
- Modify: `apps/trail/ZeroGridTrail/Design/Components.swift`, `Map/PanelBackground.swift`, `Assets`/`project.yml` (Akzentfarbe), alle Ansichten, die `Color.accentColor`, `.borderedProminent` oder `Color(.secondarySystemFill)` benutzen

**Interfaces:**
- Produces:
  ```swift
  struct Tile: View { init(label: String, value: String, unit: String) }        // label 11 pt muted, value 22 pt semibold monospaced, unit 11 pt muted
  struct ZGButtonStyle: ButtonStyle { enum Kind { case primary, neutral, danger }; init(_ kind: Kind = .neutral, compact: Bool = false) }
  struct SegmentedBar<Value: Hashable>: View { init(_ items: [(Value, String)], selection: Binding<Value>, identifier: (Value) -> String) }
  struct ExpandableRow<Label: View, Actions: View>: View {
      init(expanded: Bool, toggle: @escaping () -> Void, identifier: String, @ViewBuilder label: () -> Label, @ViewBuilder actions: () -> Actions)
  }
  struct MarkLabel: View { init(_ text: String) }   // small capsule, muted, for „ausgeblendet“ …
  ```

Regeln:
- `Tile`: Fläche `ZG.Color.tile`, Rand `ZG.Color.tileBorder` 1 pt, Radius `ZG.Radius.tile`; Wert mit `minimumScaleFactor(0.6)`, eine Zeile; `accessibilityElement(children: .combine)`.
- `ZGButtonStyle`: Höhe mindestens 44 pt (`compact`: 36), Radius 12. `primary`: Fläche Akzent, Schrift `onAccent`. `neutral`: Fläche `tile`, Rand `tileBorder`/`line`, Schrift `text`. `danger`: wie neutral, Schrift `danger`. Gesperrt: 40 % Deckkraft.
- `SegmentedBar`: wie `.zg-seg` im Bildentwurf – Fläche `tile`, gewähltes Segment `selected` mit Schrift in Akzent, halbfett; je Segment `accessibilityIdentifier(identifier(value))` und `.isSelected`.
- `ExpandableRow`: Die ganze Kopfzeile ist ein Knopf mit `identifier`, `accessibilityValue` „aufgeklappt“/„“; aufgeklappt Fläche `selected` mit Radius 10 und darunter die Aktionen in einer Zeile (`HStack`, Abstand 6, `ZGButtonStyle(compact: true)`).
- Die App-Akzentfarbe (`AccentColor`) wird auf die Werte von `ZG.Color.accent` gesetzt (hell `#1F7A52`, dunkel `#7FD1A6`); gewählte Segmente und gefüllte Knöpfe schreiben in `ZG.Color.onAccent` statt in Weiß (in Dunkel wäre Weiß auf Mint unlesbar). `ActivityChips`, `MapModeSwitch`, `PlanBar` („Führen“), `SaveButtons`, `StraightLineOffer`, `NoRegionHint`, die Karten `StartRecordingPanel`/`SaveTrackPanel`, `ResultCard`, `MapPointCard`, `AccountView`, `ConnectionsView` stellen auf `ZGButtonStyle` um. Warnhinweise (`Notice(warning:)`) und `TrackOverlay.recordingColor` bleiben.
- `ConnectionsView.swift:55`: Platzhalter `192.0.2.20:8765` statt `192.168.178.20…`.

- [ ] **Step 1: Bausteine schreiben, Ansichten umstellen.**
- [ ] **Step 2: Swift-Prüfung unter Linux;** zusätzlich `grep -rn "borderedProminent\|foregroundStyle(selected ? Color.white\|192\.168\." apps/trail/ZeroGridTrail` → keine Treffer.
- [ ] **Step 3: Commit** – „Give Trail the shared building blocks and colours“.

---

### Task 4: Karte und Blatt (untere und halbe Stufe)

**Files:**
- Create: `Sheet/TrailSheet.swift`, `Sheet/SheetSummary.swift`, `Sheet/TripPanel.swift`, `Sheet/RoutePanel.swift`, `Trip/TripController.swift`, `Map/MapChrome.swift`, `ZeroGridTrailUITests/SheetHelpers.swift`
- Modify: `Map/MapScreen.swift`, `Plan/PlanBar.swift`, `Media/VoiceRecorder.swift` (nur `MediaButtonLabel`), `ZeroGridTrailApp.swift`, `Regions/RegionsController.swift`
- Delete: `Plan/PlanSheet.swift`, `Map/MapToolbar.swift`; `Recording/RecordingBar.swift` → `Recording/RecordingPanels.swift` ohne `RecordingBar`
- Test: `ZeroGridTrailUITests/RecordingUITests.swift`, `MediaUITests.swift`, `MapUITests.swift`, `MapModeUITests.swift`, `GuideUITests.swift`, `PlanUITests.swift`

**Interfaces:**
- Consumes: `SheetModel`, `SheetLayout`, `TripTile`, `Tile`, `SegmentedBar`, `ZGButtonStyle`, `core.tripStatus(nowMs:)`.
- Produces:
  - `@MainActor final class TripController: ObservableObject { @Published private(set) var info: TripInfo; @Published private(set) var now: Date; @Published var tiles: [TripTile]; init(core: CoreApp, defaults: UserDefaults = .standard); func setRunning(_ on: Bool) }` – fragt den Kern einmal je Sekunde, solange `on` (Aufzeichnung oder Führung läuft); `tiles` speichert beim Setzen über `TripTile.save`.
  - `struct TrailSheet: View` (Parameter wie heute `PlanSheet`, dazu `sheet: SheetModel`, `recording: RecordingController`, `trip: TripController`, `map: MapController`).
  - `struct MediaRow: View { media: MediaController }` und `struct MapSideColumn: View` in `MapChrome.swift`.
  - UI-Test-Helfer in `SheetHelpers.swift`: `XCUIApplication.raiseSheet(to: SheetStepName)` (`.half`, `.full`; zieht am Griff, wartet auf `sheet-step` mit dem Wert), `openTab(_ id: String)` (zieht ganz hoch, tippt `tab-<id>`), `openSettingsPage(_ id: String)` (`openTab("settings")`, tippt `settings-<id>`), `lowerSheet()`.

Regeln:
- **`SheetModel` gehört `ZeroGridTrailApp`** und geht an `MapScreen` und `TrailSheet`. `MapScreen.detent` entfällt; die drei `onChange`, die das Blatt senken (Suche offen, Treffer gewählt, Route geladen) rufen `sheet.collapse()`. `tracks.selected` gesetzt → `.medium`, aufgehoben → `.large` mit `tab = .tours` (wie heute). Alle Aufrufer von `regions.showing = true` und `regions.openSettings(…)` nehmen `sheet.open(.maps)` bzw. `sheet.openSettings(…)` (`NoRegionHint`, `transfer.wantsPairing` → `.connections`). Bis die Reiter stehen, reicht `MapScreen` das weiter: `onChange(of: sheet.tab)`/`settingsPath` öffnet die heutigen Blätter „Regionen“ und „Einstellungen“ über `RegionsController.showing`/`showingSettings`; Aufgabe 5 entfernt `showing`, Aufgabe 6 `showingSettings`, `settingsPage` und `openSettings` samt dieser Brücke.
- Das Blatt trägt unsichtbar die Kennung `sheet-step` mit dem Wert `collapsed`/`half`/`full` (für die Tests), `map-status` bekommt zusätzlich `sheet=<step>`.
- **Karte, von oben:** Suche; darunter `MapModeSwitch` (unverändert, nur wenn `chrome.modeSwitch`); dann die Karten und Hinweise in der heutigen Reihenfolge, ohne `MapToolbar` und `RecordingBar`. Rechts unten, mit `SheetLayout.bottomInset` über dem Blatt: Standort; darüber bei `chrome.camera` der Kamera-Knopf. Bei `chrome.mediaRow` liegt `MediaRow` quer über die Breite (Abstand 12 zum Rand) direkt über dem Blatt, der Standort-Knopf darüber. Der Wechsel der Stufe verschiebt beides mit `.animation(.easeOut(duration: 0.2), value: sheet.step)`.
- **`MediaRow`:** drei gleich breite Knöpfe Foto (`media-photo`) · Sprachnotiz (`VoiceButton`, `media-voice`) · Text (`media-text`), jeder mindestens 56 pt hoch. Sprachnotiz in der Mitte in Akzent mit Schrift `onAccent`; läuft sie, in `TrackOverlay.recordingColor` mit „Stopp“ wie heute. Ihr Titel heißt „Sprachnotiz“ (heute „Notiz“). Flächen `panelBackground`, Radius 14.
- **Untere Stufe (`SheetSummary`), Höhe 132:** Mit Aufzeichnung zwei Zeilen: klein „● Wandern · 1:42 h“ (Punkt in `recordingColor`, pausiert ein Pausenzeichen in `muted`; die Zeit ist `recording-time` = Zeit in Bewegung wie heute), darunter fett `recording-distance` · `recording-ascent` („↑ 412 m“) · Tempo aus `trip.info` (`recording-speed`). Ohne Aufzeichnung: `plan-totals` wie heute (Summen, gewähltes Teilstück über `LegSummary`, sonst der Hinweistext), mittig in derselben Höhe. Darunter `PlanBar`: Profil, „Führen“, Rückgängig, Leeren wie heute; dazu, wenn nichts aufgezeichnet wird und weder Start- noch Ende-Karte offen ist, „Aufzeichnen“ (`record`, ruft `recording.requestStart()`): ohne Wegpunkte als Knopf mit Text „● Aufzeichnen“ (dann sind Rückgängig/Leeren ausgeblendet), mit Wegpunkten als runder Knopf nur mit Zeichen. Das umschließende Element der Aufzeichnungszeilen trägt `recording-bar`.
- **Halbe Stufe:** Ist ein Track gewählt → `TrackDetailView` wie heute. Sonst `SheetLayout.halfPages(…)`; bei zwei Seiten oben `SegmentedBar` (`half-trip`, `half-route`), gebunden an `sheet.half` über `SheetLayout.halfPage`. Beginnt eine Aufzeichnung oder Führung → `sheet.tripStarted()`.
- **`TripPanel`:** nur mit Aufzeichnung oben links das Aktivitätsmenü („Wandern ▾“, `recording-activity`, `switch-<a>` – aus `RecordingBar` übernommen). Darunter die Kacheln aus `trip.tiles` in drei Spalten (`LazyVGrid`, Abstand 7), Kennung `trip-tile-<rawValue>`; bei weniger als sechs bleiben die übrigen Plätze leer. Darunter rechts der Verweis „Anpassen“ (`trip-customize` → `sheet.openSettings(.tripTiles)`). Nur mit Aufzeichnung: der Rast-Hinweis (`rest-hint`, Text wie heute) und die Knöpfe „Pause“/„Weiter“ (`recording-pause`) und „Beenden“ (`recording-stop`), beide neutral, gleich breit. Führung ohne Aufzeichnung: stattdessen ein neutraler Knopf „Führen beenden“ (`trip-guide-stop` → `guide.toggle()`).
- **`RoutePanel`:** der Inhalt von `PlanSheet.details` (Hinweis „Manuell“, `ProfileOptions`, Höhenprofil 140 pt, Legende, Zahlen, Etappen, Notizen, `SaveButtons`) und `plan-notice`, unverändert bis auf die Bausteine.
- **Oberste Stufe:** in dieser Aufgabe noch der heutige Inhalt (`RoutePanel` und darunter die heutigen `SavedLists`), damit jeder Zwischenstand vollständig ist; Aufgabe 5 ersetzt ihn.
- `TrailSheet` behält alle Modifier von `PlanSheet` (`WaypointMenu`, `MediaPresenter`, `RemoteRoutesList`, `confirmationDialog` „Was wählen?“, `plan.onLoaded`, `plan.notice` zurücksetzen) und bis Aufgabe 5/6 auch die Blätter „Regionen“ und „Einstellungen“ (`SettingsPresenter`).
- `throttleMenu` der Leiste (`recording-throttle`) entfällt ersatzlos.

- [ ] **Step 1: UI-Tests umstellen.** `SheetHelpers.swift` schreiben. `startRecording` tippt weiter `record`; `recordWalk` ruft vor `recording-stop` `raiseSheet(to: .half)`. In `RecordingUITests`: Pause/Beenden, Aktivitätswechsel und Rast-Hinweis nach `raiseSheet(to: .half)`; der Test zu `recording-throttle` stellt „Drosseln“ über `openSettingsPage("recording")` (Aufgabe 6 – bis dahin mit `XCTSkip("moves to the settings in task 6")`). Neu:
  - `testMediaRowStaysOneTapAway`: aufzeichnen → `media-photo`, `media-voice`, `media-text` existieren und sind `isHittable` in `collapsed` und nach `raiseSheet(to: .half)`; nach `raiseSheet(to: .full)` existieren sie nicht.
  - `testVoiceNoteKeepsRowWhenSheetIsRaised`: aufzeichnen, `media-voice` tippen (Status `voice=1`), `raiseSheet(to: .full)` → `media-voice` ist `isHittable`, tippen → `voice=0`, die Reihe verschwindet, `media=1`.
  - `testTripTilesWhileRecording`: aufzeichnen, `raiseSheet(to: .half)` → sechs Elemente `trip-tile-*`; `trip-tile-distance` hat nach 10 s nicht den Wert „–“; `trip-tile-toDestination` zeigt „–“.
  - `testTripTilesWhileGuidingWithoutRecording` (in `GuideUITests`): Route laden, „Führen“, `raiseSheet(to: .half)` → `half-trip` gewählt, `trip-tile-toDestination` zeigt nicht „–“, `recording-pause` existiert nicht, `trip-guide-stop` existiert; `half-route` tippen → `route-save` existiert.
  - `testCameraButtonOnlyWithoutRecording` (in `MediaUITests`): `camera` existiert; nach `startRecording` nicht; `record` existiert während der Aufzeichnung nicht.
  - `MapModeUITests`: `mode-waypoints` existiert nach `raiseSheet(to: .full)` nicht und nach `lowerSheet()` wieder.
- [ ] **Step 2: `TripController`, `TrailSheet`, `SheetSummary`, `TripPanel`, `RoutePanel`, `MapChrome`, `MapScreen` schreiben;** alte Dateien entfernen.
- [ ] **Step 3: Swift-Prüfung unter Linux.**
- [ ] **Step 4: Commit** – „Rebuild Trail's map and sheet: trip figures at half height, notes above the sheet“.

---

### Task 5: Oberste Stufe: Routen, Touren, Karten

**Files:**
- Create: `Sheet/SheetTabs.swift`, `Regions/MapsTab.swift`, `Recording/ToursList.swift`
- Modify: `Sheet/TrailSheet.swift`, `Plan/RoutesList.swift`, `Recording/TracksList.swift` (nur der Controller bleibt: `listShown` entfällt), `Recording/TrackDetailView.swift` („‹ Touren“, Titel „Tour“ in Meldungen bleibt wie heute), `Transfer/TransferViews.swift`
- Delete: `Regions/RegionsScreen.swift`
- Test: `RoutesUITests.swift`, `TracksUITests.swift`, `RegionsUITests.swift`, `TransferUITests.swift`, `RemoteRoutesUITests.swift`, `MediaEditUITests.swift`, `PlanUITests.swift`

**Interfaces:**
- Consumes: `SheetModel`, `SegmentedBar`, `ExpandableRow`, `MarkLabel`, `RegionRow`.
- Produces: `struct SheetTabs: View` (Reiterleiste `tab-routes`, `tab-tours`, `tab-maps`, `tab-settings` und der Inhalt des gewählten Reiters); `struct RoutesTab`, `struct ToursList`, `struct MapsTab`.

Regeln:
- In der obersten Stufe steht unter der unteren Zeile (Summen/Aufzeichnung und `PlanBar` bleiben oben stehen) die Reiterleiste, darunter der Reiter in einer `List(.plain)`. Ein gewählter Track zeigt statt der Reiter `TrackDetailView`.
- Jede Liste merkt sich die aufgeklappte Zeile als `@State var expanded: String?` nach `id`; ein Tipp auf die offene Zeile klappt zu, auf eine andere wechselt. Verschwindet die `id` aus der Liste, ist nichts offen.
- **Routen:** Zeile wie heute (Name, Profil · Strecke · Aufstieg, Haken „geladen“, `SyncBadge`), `route-row-N`. Aufgeklappt: „Laden“ (`route-load-N`, Akzent), „Umbenennen“ (`route-rename-N`), „Löschen“ (`route-delete-N`, Gefahr; löscht wie heute ohne Rückfrage). Wischen und Kontextmenü bleiben. Am Ende, nur ohne Konto wie heute: „Route von Base holen“ (`routes-from-desktop`).
- **Touren:** oben `SendNewToursButton` wie heute. Zeile: Titel, Fakten wie heute, darunter `TransferStatusLabel` und `SyncBadge`, `track-row-N`. Aufgeklappt: „Ansehen“ (`track-open-N`, Akzent → `tracks.open`), „An Base senden“ (`track-send-N`: derselbe Weg wie `SendTourButton`, gesperrt während des Sendens; ohne Kopplung führt er wie heute zu „Verbindungen“), „Löschen“ (`track-delete-N`, Gefahr, mit der Rückfrage aus `TrackDetailView` – dieselben Texte, auch der Satz zum Löschen auf allen Geräten). Leer: „Noch keine Touren“ (`tracks-empty`). `onAppear` wie heute (`tracks.refresh()`, `transfer.refreshNow()`, `listOpened()`).
- **Karten (`MapsTab`):** der Inhalt von `RegionsScreen` ohne `NavigationStack` und ohne Zahnrad. Abschnitt „Auf dem iPhone“: Zeile Name, „Größe · Stand“, Marke nach `RegionRow.installed`; aufgeklappt die Aktionen in dieser Reihenfolge: „Aktualisieren“ (`region-update-<id>`, Akzent), „Ausblenden“/„Einblenden“ (`region-hide-<id>` → `regions.setEnabled`), „Löschen“ (Gefahr, mit der heutigen Rückfrage). Zeilenkennung `region-row-<id>`. Abschnitt „Karte laden“ (heute „Vom Desktop und vom Server“): Zeile Name, „Größe · Stand“; aufgeklappt „Laden“ (`region-load-<id>`, Akzent). Lädt eine Region, zeigt ihre Zeile Balken, Bytes und „Abbrechen“ (`region-cancel-<id>`) ohne Aufklappen. Fehlende oder gestörte Verbindung: die heutigen Blöcke (`regions-no-connection`, `catalog-error`, `server-error`, „Erneut versuchen“, `open-connections` → `sheet.openSettings(.connections)`). `regions-error` oben. Ziehen zum Neuladen (`refreshable`) bleibt; `onAppear` → `regions.refresh()`.
- `regions.error` zeigt die Karte als Hinweis nur, wenn nicht gerade der Reiter „Karten“ offen ist (ersetzt `!regions.showing`).

- [ ] **Step 1: UI-Tests umstellen.** Jede Stelle, die `saved-lists`, `regions-open`, `regions-done`, `region-enabled-*` benutzt oder durch Tippen auf `route-row-N`/`track-row-N` lädt bzw. öffnet, nimmt `openTab(…)` und die neuen Aktionen (Helfer `loadRoute(_ n: Int)`, `openTour(_ n: Int)` in `SheetHelpers.swift`). `openRegionsFromHint` endet auf `tab-maps` gewählt. Neu:
  - `testExpandedRowSurvivesRefresh` (`RegionsUITests`, mit dem verlangsamten `share-serve` auf Port 8767): Region A laden lassen, währenddessen Zeile B aufklappen → `region-load-B` bleibt sichtbar, bis A fertig ist; `region-cancel-A` wirkt auf A (danach ist A nicht installiert, B unverändert angeboten).
  - `testHideRegionFromExpandedRow`: installierte Region aufklappen, `region-hide-<id>` → Marke „ausgeblendet“, Status der Karte ohne die Region; noch einmal → wieder da.
  - `testRouteRowExpandsBeforeLoading` (`RoutesUITests`): Tipp auf `route-row-1` lädt nicht (`plan-totals` unverändert), `route-load-1` lädt und senkt das Blatt (`sheet-step == collapsed`).
  - `testTourActionsFromList` (`TracksUITests`): `track-delete-1` fragt nach und löscht; `track-open-1` zeigt `track-title` in der halben Stufe; `track-back` führt auf `tab-tours` in der obersten.
- [ ] **Step 2: Reiter und Listen schreiben,** `RegionsScreen.swift` und die Vorführung des Blatts „Regionen“ entfernen.
- [ ] **Step 3: Swift-Prüfung unter Linux.**
- [ ] **Step 4: Commit** – „Put routes, tours and maps into tabs of Trail's sheet“.

---

### Task 6: Einstellungen als vierter Reiter

**Files:**
- Create: `Settings/SettingsPages.swift`, `Settings/TripTilesPage.swift`
- Modify: `Settings/SettingsScreen.swift`, `Sheet/SheetTabs.swift`, `Account/AccountView.swift`, `Settings/ConnectionsView.swift`, `Map/MapView.swift` (nur falls `MapController` einen Zugriff braucht)
- Test: `ZeroGridTrailUITests/SettingsUITests.swift` (neu), `MapUITests.swift`, `RegionsUITests.swift`, `TransferUITests.swift`, `RecordingUITests.swift`, `GuideUITests.swift`

**Interfaces:**
- Consumes: `SheetModel.settingsPath`, `SettingsRow`, `TripController.tiles`, `MapController`, `RecordingController`.
- Produces: `SettingsScreen(sheet:regions:transfer:map:recording:trip:)` als Inhalt des Reiters: `NavigationStack(path: $sheet.settingsPath)`; `MapLookPage`, `NavigationPage`, `RecordingPage`, `AboutPage` in `SettingsPages.swift`; `TripTilesPage`.

Regeln:
- Übersicht (jede Zeile `SettingsRow` mit Symbol und aktuellem Wert, Kennung `settings-<page>`; `account-entry` und `settings-connections` bleiben):

  | Gruppe | Zeile | Symbol | Wert |
  |---|---|---|---|
  | – | Konto | wie heute | wie heute |
  | – | Verbindungen | wie heute | „● Server   ○ Base“ wie heute |
  | Diese App | Kartendarstellung (`settings-mapLook`) | `map` | „Sommer · Hell“ |
  | Diese App | Navigation (`settings-navigation`) | `arrow.triangle.turn.up.right.diamond` | „Signalton · Ansage“ bzw. was an ist, sonst „Alles aus“ |
  | Diese App | Aufzeichnung (`settings-recording`) | `record.circle` | „Rast nach 5 min · 50 m“ |
  | Diese App | Unterwegs-Daten (`settings-tripTiles`) | `square.grid.3x2` | die Titel der gewählten Kacheln, durch „ · “ getrennt, eine Zeile |
  | – | Über ZeroGrid (`settings-about`) | `info.circle` | „Version 1.2 (34)“ |

- Der Zurück-Knopf der Unterseiten kommt vom `NavigationStack` („‹ Einstellungen“ durch den Titel „Einstellungen“). „Fertig“ gibt es nicht mehr. Der Scanner (`CodeScanner`, `handle`) bleibt und setzt `sheet.settingsPath` statt des lokalen `path`.
- **Kartendarstellung:** Sommer/Winter (`base-summer`, `base-winter`) und Hell/Dunkel (`look-light`, `look-dark`) als `SegmentedBar`; „Hangneigung“ (`slope-opacity`) nur bei Winter, „Relief“ (`relief-strength`) nur bei Dunkel, Regler mit Titel wie heute. Dieselben Aufrufe wie `MapToolbar` (`controller.show`, `setDark`, `$controller.slopeOpacity`, `$controller.reliefStrength`).
- **Navigation:** drei Schalter „Signalton bei Abweichung“ (`deviation-sound`), „Abbiegehinweise als Mitteilung“ (`turn-notifications`), „Abbiegehinweise ansagen“ (`turn-speech`) über dieselben `@AppStorage`-Schlüssel.
- **Aufzeichnung:** „Rast nach“ (`rest-dwell`), „Rastumkreis“ (`rest-radius`), „Drosseln bei Rast“ (`rest-throttle`) als `Picker(.menu)` an `RecordingController`, Schalter „Fotos auch in der Mediathek sichern“ (`save-photos-to-library`).
- **Unterwegs-Daten (`TripTilesPage`):** eine Liste aller elf Kacheln im Bearbeiten-Modus: oben die gewählten in ihrer Reihenfolge (Haken, Griff zum Ziehen, `onMove`), darunter die übrigen. Tipp hakt an oder ab (`trip-choice-<rawValue>`, `accessibilityValue` „gewählt“/„“). Sind sechs gewählt, sind die übrigen gesperrt und darüber steht „Sechs Plätze sind belegt.“; die letzte gewählte lässt sich nicht abhaken. Darunter „Voreinstellung“ (`trip-defaults`). Jede Änderung schreibt sofort `trip.tiles`.
- **Über ZeroGrid:** „Version“ aus `CFBundleShortVersionString` und `CFBundleVersion`; „Kartendaten“: die Namensnennungen der installierten Regionen (`MapOverview.attribution`), ohne Region „© OpenStreetMap-Mitwirkende (ODbL)“.
- Das Blatt „Einstellungen“ (`SettingsPresenter`, `OpenSettingsButton`) entfällt.

- [ ] **Step 1: UI-Tests.** `openSettings()` in `RegionsUITests` wird `openTab("settings")`; alle Tests, die `look-dark`, `base-winter`, die Regler oder die Schalter des „…“-Menüs benutzen, gehen über `openSettingsPage(…)` und danach `lowerSheet()`, bevor sie die Karte prüfen; der in Aufgabe 4 übersprungene Test zum Drosseln läuft wieder. Neu in `SettingsUITests`:
  - `testEveryPageOpensAndReturns`: für jede der sieben Zeilen: tippen, ein Element der Seite existiert, zurück, die Übersicht steht.
  - `testMapLookAppliesToTheMap`: „Winter“ und „Dunkel“ → Status `base=winter dark=1`; `slope-opacity` und `relief-strength` existieren; nach Neustart ohne `-resetData` steht `dark=1`.
  - `testChoosingTripTiles`: `trip-choice-speed` abhaken, `trip-choice-clock` anhaken → nach `startRecording` und `raiseSheet(to: .half)` existiert `trip-tile-clock`, `trip-tile-speed` nicht; sechs gewählt → eine siebte ist nicht `isEnabled`; `trip-defaults` stellt die sechs der Voreinstellung her.
  - `testCustomizeLinkOpensTripTiles`: aufzeichnen, halbe Stufe, `trip-customize` → `sheet-step == full`, `trip-defaults` existiert.
  - `testSendWithoutPairingOpensConnections` (vorhanden in `TransferUITests`, anpassen): endet auf der Seite „Verbindungen“ im Reiter, `sheet-step == full`.
- [ ] **Step 2: Übersicht und Seiten schreiben.**
- [ ] **Step 3: Swift-Prüfung unter Linux;** `grep -rn "map-settings\|open-settings\|settings-done\|SettingsPresenter" apps/trail` → keine Treffer.
- [ ] **Step 4: Commit** – „Move all of Trail's settings into the fourth tab“.

---

### Task 7: Blickrichtung am Standortpunkt

**Files:**
- Create: `Map/HeadingDot.swift`, `Location/HeadingSource.swift`, `ZeroGridTrailTests/HeadingConeTests.swift`
- Modify: `Map/MapView.swift` (`MapController`), `ZeroGridTrailApp.swift` (Szenenphase), `AppStart.swift` (Startargument)

**Interfaces:**
- Produces:
  ```swift
  enum HeadingCone {
      static let maxAccuracy = 30.0                       // degrees
      static func degrees(trueHeading: Double, magneticHeading: Double, accuracy: Double) -> Double?
      static func rotation(heading: Double, mapDirection: Double) -> Double   // 0..<360
      static func wanted(mapVisible: Bool, locating: Bool) -> Bool
  }
  @MainActor protocol HeadingProviding: AnyObject { var onHeading: ((Double?) -> Void)? { get set }; func start(); func stop() }
  final class SystemHeading: NSObject, HeadingProviding   // CLLocationManager, headingFilter 3
  final class FakeHeading: HeadingProviding               // -fakeHeading <degrees>, for the simulator
  final class HeadingDotView: MLNUserLocationAnnotationView { var heading: Double? }
  ```
- `MapController.headingOnMap: Double?` (was gezeichnet wird) und im Status `heading=<Grad oder ->`.

Regeln:
- `degrees`: Genauigkeit `< 0` oder `> maxAccuracy` → `nil`; sonst `trueHeading`, wenn `>= 0`, sonst `magneticHeading`.
- `wanted`: nur wenn die Karte sichtbar ist (Szenenphase `.active`) und der Standortpunkt gezeigt wird (`location.running`). Sonst `stop()` und `heading = nil`.
- `HeadingDotView`: Punkt 18 pt in Akzent mit 3 pt weißem Rand; davor ein Fächer von 60°, 46 pt lang, Akzent mit 35 % Deckkraft, von der Mitte aus, gedreht um `rotation(heading, mapView.direction)`; ohne `heading` kein Fächer. Die Karte liefert die Ansicht in `mapView(_:viewFor:)` für `MLNUserLocation` (alle anderen Annotationen weiter an `route.view(for:)`); bei jeder Kartendrehung (`regionIsChanging`) wird die Drehung neu gesetzt. Der Genauigkeitskreis von MapLibre entfällt; die Genauigkeit steht weiter neben dem Standort-Knopf.
- In der Führung bleibt die Kartenausrichtung, wie sie ist; der Kegel zeigt weiter die Blickrichtung.
- Kein neuer Eintrag in `Info.plist` nötig (der Kompass braucht keine eigene Berechtigung).

- [ ] **Step 1: Tests.** `HeadingConeTests`: `degrees(90, 88, 10) == 90`; `degrees(-1, 88, 10) == 88`; `degrees(90, 88, -1) == nil`; `degrees(90, 88, 31) == nil`; `rotation(10, 350) == 20`; `rotation(350, 10) == 340`; `rotation(90, 0) == 90`; `wanted(true, true) == true`, sonst `false`. UI-Test `testHeadingCone` (`LocationUITests`): mit `-fakeHeading 120` und laufender Ortung steht im Status `heading=120`; ohne das Argument (Simulator ohne Kompass) `heading=-`; nach `XCUIDevice.shared.press(.home)` und Rückkehr wieder `heading=120`.
- [ ] **Step 2: Schreiben.**
- [ ] **Step 3: Swift-Prüfung unter Linux.**
- [ ] **Step 4: Commit** – „Show where the iPhone points as a cone at the position dot“.

---

### Task 8: Kamera, die offen bleibt

**Files:**
- Create: `Media/CaptureCamera.swift`, `ZeroGridTrailTests/CameraZoomTests.swift`
- Modify: `Media/CameraCapture.swift` (`SystemCamera` entfällt, `FakeCamera`), `Media/MediaController.swift`, `ZeroGridTrailApp.swift` (wo `SystemCamera()` gesetzt wird), `ZeroGridTrailTests/MediaControllerTests.swift`, `ZeroGridTrailUITests/MediaUITests.swift`

**Interfaces:**
- Consumes: `CameraSource` (Protokoll unverändert: `view(capture:cancel:)`).
- Produces:
  ```swift
  struct CaptureCamera: CameraSource                      // AVCaptureSession, replaces SystemCamera
  enum CameraZoom {
      /// The buttons to offer: (label, zoom factor of the device). `switchOvers`: virtualDeviceSwitchOverVideoZoomFactors.
      static func steps(hasUltraWide: Bool, switchOvers: [Double]) -> [(label: String, factor: Double)]
      /// Within what the device allows, and never beyond 10 × the wide lens (`wide`: its zoom factor).
      static func clamp(_ factor: Double, min: Double, max: Double, wide: Double) -> Double
  }
  ```
  `MediaController.capturePhoto` schließt die Kamera nicht mehr; `MediaController.shotsTaken: Int` (seit dem Öffnen, für die Anzeige und den Status `shots=<n>`).

Regeln:
- Aufnahmeansicht, schwarz, Hochformat: Vorschau; unten in der Mitte der Auslöser (72 pt, `camera-shutter`, Label „Auslösen“); unten links „Fertig“ (`camera-cancel`); unten rechts die Zahl der Fotos seit dem Öffnen („3 Fotos“, `camera-count`, leer bei 0); über dem Auslöser die Zoomstufen aus `CameraZoom.steps` (`camera-zoom-<label>`), Zwei-Finger-Zoom dazwischen. Beim Auslösen blitzt die Vorschau kurz dunkel; der Auslöser ist gesperrt, bis das Foto übergeben ist.
- Gerät: die Rückkamera, bevorzugt ein virtuelles Gerät (`builtInTripleCamera`, `builtInDualWideCamera`, `builtInDualCamera`), sonst `builtInWideAngleCamera`. JPEG in voller Auflösung, Blitz aus; die Ausrichtung des Geräts steht im EXIF (Querformat-Fotos liegen richtig). `capture` bekommt `fileDataRepresentation()` und `photo.metadata`.
- `steps`: ohne Ultraweitwinkel `[("1×", 1)]`, mit Teleobjektiv dazu `("2×", …)` bzw. das Verhältnis des zweiten Übergangs; mit Ultraweitwinkel ist der erste Übergang das Weitwinkel: `[("0,5×", 1), ("1×", switchOvers[0])]`, und ein zweiter Übergang wird `("<n>×", switchOvers[1])` mit `n = switchOvers[1] / switchOvers[0]`, gerundet auf eine ganze Zahl. Start auf „1×“.
- Jedes Foto wird sofort übernommen (`media.capturePhoto`), die Kamera bleibt offen; nur „Fertig“ schließt sie. Die Session läuft nur, solange die Ansicht zu sehen ist (`onAppear`/`onDisappear`, auch beim Wechsel in den Hintergrund).
- `capturePhoto` entscheidet je Foto neu, ob eine Aufzeichnung läuft: Endet sie bei offener Kamera, gehen die weiteren Fotos nur in die Mediathek. Fotos werden nacheinander gesichert (eine serielle Kette), „Fertig“ wartet nicht darauf und nichts geht verloren.
- **Frontkamera (Nutzer, 2026-12-08: nutzt sie regelmäßig):** oben rechts ein runder Knopf zum Wechseln (`camera-flip`, Zeichen `arrow.triangle.2.circlepath.camera`, Label „Kamera wechseln“, `accessibilityValue` „vorne“/„hinten“). Vorne: `builtInWideAngleCamera` an Position `.front`, nur die Stufe „1×“ (`steps(false, [])`), Zwei-Finger-Zoom im Bereich des Geräts. Die Vorschau ist vorne gespiegelt, das gesicherte Foto nicht (wie die Kamera-App in der Voreinstellung). Die Kamera öffnet immer mit der Rückkamera; der Wechsel behält den Zähler und ist gesperrt, solange ein Foto übergeben wird. Schlägt der Wechsel fehl (kein Gerät), bleibt die bisherige Kamera und der Knopf verschwindet.
- Nicht übernommen von der Systemkamera: Blitz, Live Photo, Bearbeiten vor dem Übernehmen.
- `FakeCamera`: bleibt offen, „Abbrechen“ heißt „Fertig“, zeigt `camera-count` und `camera-flip` (wechselt nur den Wert; vorne liefert sie ein Bild in anderer Farbe, `MediaFakes.jpeg(color: .systemOrange)`).

- [ ] **Step 1: Tests.**
  - `CameraZoomTests`: `steps(false, []) == [("1×",1)]`; `steps(true, [2]) == [("0,5×",1),("1×",2)]`; `steps(true, [2,6]) == [("0,5×",1),("1×",2),("3×",6)]`; `steps(false, [2]) == [("1×",1),("2×",2)]`; `clamp(0.3, 1, 30, wide: 1) == 1`; `clamp(50, 1, 123, wide: 2) == 20`; `clamp(50, 1, 6, wide: 2) == 6`. (Tupel-Felder vergleichen die Tests über `map(\.label)` und `map(\.factor)`.)
  - `MediaControllerTests`: `testCameraStaysOpenAfterAShot` (`cameraShown` bleibt `true`, `shotsTaken == 1`); `testThreeQuickShotsAreAllKept` (drei `capturePhoto` ohne `await` dazwischen, dann warten → drei Dateien in `media/`, drei Einträge beim Kern, mit `saveToLibrary` drei in `FakeLibrary`, keiner doppelt); `testShotAfterRecordingEndedGoesToLibraryOnly`; `testClosingWhileSavingKeepsThePhoto` (`cameraShown = false` direkt nach `capturePhoto` → das Foto ist da); `testOpeningResetsTheCount`.
  - `MediaUITests.testCameraStaysOpen`: aufzeichnen, `media-photo`, zweimal `camera-shutter` → `camera-count` „2 Fotos“, die Kamera ist noch da; `camera-cancel` → Status `media=2`.
  - `MediaUITests.testFrontCamera`: Kamera öffnen → `camera-flip` hat den Wert „hinten“; ein Foto, `camera-flip` (Wert „vorne“), ein Foto → `camera-count` „2 Fotos“; „Fertig“, neu öffnen → wieder „hinten“, Zähler leer.
- [ ] **Step 2: Schreiben.**
- [ ] **Step 3: Swift-Prüfung unter Linux;** `grep -rn "UIImagePickerController" apps/trail/ZeroGridTrail` trifft nur noch die Mediathek-Auswahl (`LibraryImport.swift`), falls sie ihn benutzt.
- [ ] **Step 4: Commit** – „Keep Trail's camera open with a capture view of its own“.

---

### Task 9: Abschluss, Doku, Übergabe an den Mac

**Files:**
- Modify: `README.md`, `PLAN.md`, `docs/superpowers/specs/2026-12-07-ui-runde-design.md` (Abschnitt „Beim Planen von Meilenstein 4 ergänzt“), `apps/trail/scripts/test.sh` (nur der Kommentar, falls Ports oder Namen sich ändern)
- Create: `docs/superpowers/plans/2026-12-08-uebergabe-ui-trail-mac.md`

- [ ] **Step 1: Tabelle „heute → neu“ abhaken:** je Zeile die Kennung im App-Code und in mindestens einem Test finden (`grep`); was fehlt, nachziehen. Gestrichen ist nur `recording-throttle`.
- [ ] **Step 2: Volle Prüfung.** `cargo fmt --all -- --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && python3 scripts/make-tokens.py --check` · Expected: Exit 0.
- [ ] **Step 3: Doku.** `README.md` (Bedienung von Trail: Blatt, Reiter, Einstellungen, Kamera, Kegel), `PLAN.md` (Stand), Spec: die „Festlegungen dieses Plans“ unten als Abschnitt „Beim Planen von Meilenstein 4 ergänzt“, ergänzt um das, was beim Bauen dazukam.
- [ ] **Step 4: Übergabe schreiben,** nach dem Muster von `2026-12-07-uebergabe-ui-grundlage-mac.md`:
  - Deutlich oben: Der Swift-Code wurde unter Linux geschrieben und nie gebaut; Übersetzungsfehler sind zu erwarten, jede Korrektur notieren. Der Kern hat sich geändert: **zuerst `apps/trail/scripts/build-core.sh`**, dann `apps/trail/scripts/test.sh`.
  - Nur Trail und der Kern ändern sich; Server, Base, Sky bleiben. Keine Migration; ein Zurück auf `main` geht jederzeit.
  - Was unter Linux geprüft ist (Kern-Tests) und was nicht (alles in Swift, das Aussehen, Kamera, Kompass).
  - Prüfliste am Gerät, Ergebnisse nach `docs/superpowers/plans/2026-12-08-ergebnis-ui-trail-mac.md`:
    1. Update über `main`: Kopplung, Adressen, Konto, Regionen (auch eine ausgeblendete), Routen, Touren, Hell/Dunkel, Relief, Rast-Werte, Schalter der Navigation sind noch da.
    2. Karte: Suche, Wegpunkte/Abschnitte darunter, rechts Standort und Kamera; nichts verdeckt die Notch oder den Griff des Blatts. Ganz hochgezogen und bei offener Suche sind beide Reihen weg.
    3. Aufzeichnung: Start aus dem Blatt; Foto · Sprachnotiz · Text liegen in der unteren und halben Stufe direkt über dem Blatt und wandern mit; mit Handschuh treffbar; Sprachnotiz halten und tippen/tippen; eine laufende Notiz bleibt beim Hochziehen erreichbar.
    4. Unterwegs-Daten: sechs Kacheln beim Aufzeichnen (Werte plausibel gegen die Tour danach), bei Führung ohne Aufzeichnung (Zähler ab Beginn der Führung, „Noch bis Ziel“ und „Ankunft etwa“ stimmen mit der Führungsleiste), beides zugleich mit dem Umschalter; „Anpassen“.
    5. Untere Stufe: passt die Zeile mit Profil, Führen, Rückgängig, Leeren, Aufzeichnen auf das schmalste Gerät? (Der Entwurf lässt die Aufteilung am Gerät entscheiden.)
    6. Reiter: Routen (aufklappen, Laden, Umbenennen, Löschen, Wischen), Touren (Ansehen, An Base senden, Löschen), Karten (Laden mit Fortschritt und Abbrechen, Aktualisieren, Ausblenden/Einblenden, Löschen; ohne Verbindung der Verweis).
    7. Einstellungen: jede der sieben Seiten, jeder Regler wirkt und bleibt nach einem Neustart; Scan eines Kopplungs- und eines Konto-Codes landet auf der richtigen Seite.
    8. Blickrichtung: Der Kegel folgt dem Drehen des iPhones, auch bei gedrehter Karte; neben einem Magneten oder ohne Kalibrierung verschwindet er; im Hintergrund kein Kompass (Akku).
    9. Kamera: mehrere Fotos hintereinander, Zoomstufen, Wechsel zur Frontkamera und zurück (Foto nicht gespiegelt), Querformat liegt richtig, „Fertig“; mit und ohne Aufzeichnung; Fotos in der Tour und (wenn eingeschaltet) in der Mediathek, keins doppelt.
    10. Hell und dunkel: alles lesbar, dunkel schwarz; die Frau des Nutzers bedient Karte, Aufzeichnung und Touren ohne Erklärung.
- [ ] **Step 5: Commit** – „Document Trail's new interface and hand it over to the Mac“. Danach **anhalten**: zeigen, was gebaut ist und dass Swift ungebaut ist, und fragen, ob der Branch für den Mac gepusht werden soll. Gemerged wird erst nach der Prüfliste am Gerät.

---

## Festlegungen dieses Plans (Claude), zum Gegenlesen

1. **Unterwegs-Daten kommen aus dem Kern** (`trip_status`), Swift fragt einmal je Sekunde. Bei Führung ohne Aufzeichnung zählt ein zweiter Zähler im Speicher ab Beginn der Führung; er läuft auch während einer Aufzeichnung weiter und endet mit der Führung oder der Ankunft (danach zeigen die Kacheln nichts mehr). Tempo gilt als unbekannt, wenn die letzte Position älter als 10 s ist.
2. **Untere Stufe ist 132 pt hoch** (heute 112), damit die Aufzeichnung zwei Zeilen hat. Rückgängig und Leeren bleiben unten (beim Planen auf der Karte braucht man sie dort); „Aufzeichnen“ steht daneben, mit Text, solange keine Wegpunkte gesetzt sind, sonst als runder Knopf.
3. **Das große Höhenprofil der obersten Stufe entfällt.** Ganz oben stehen jetzt die vier Reiter; das Profil gibt es in der halben Stufe auf „Route“ mit 140 pt.
4. **„Drosseln bei Rast“ steht nur noch in den Einstellungen,** nicht mehr zusätzlich in der Aufzeichnung.
5. **Eine laufende Sprachnotiz hält die Reihe Foto · Sprachnotiz · Text sichtbar,** auch wenn das Blatt ganz hochgezogen oder die Suche offen ist, damit „Stopp“ erreichbar bleibt. Der mittlere Knopf heißt „Sprachnotiz“ statt „Notiz“.
6. **Listen:** Ein Tipp auf eine Route lädt nicht mehr, sondern klappt auf (Laden, Umbenennen, Löschen); eine Tour: Ansehen, An Base senden, Löschen (mit Rückfrage). „Teilen“ steht weiter in der Tour-Ansicht. „Vom Desktop übernehmen“ heißt „Route von Base holen“ und steht am Ende, wie bisher nur ohne Konto.
7. **Standortpunkt:** eigener Punkt in Akzent mit Kegel (60°); der Genauigkeitskreis von MapLibre entfällt, die Zahl neben dem Standort-Knopf bleibt. Kein Kegel bei einer Kompass-Genauigkeit schlechter als 30°.
8. **Kamera:** Auslöser, „Fertig“, Zähler, Zoomstufen (0,5× / 1× / Tele, je nach Gerät) , Zwei-Finger-Zoom und der Wechsel zur Frontkamera (Nutzer). Sie öffnet immer mit der Rückkamera. Blitz und Live Photos gibt es in Trail nicht mehr; dafür nimmt man die Kamera-App.
9. **„Über ZeroGrid“** zeigt die Version und die Namensnennung der Kartendaten.
10. **Tests:** Regeln als reine Funktionen mit Unit-Tests, die Wege durch die Oberfläche als UI-Tests; alles in Swift läuft erst am Mac.
