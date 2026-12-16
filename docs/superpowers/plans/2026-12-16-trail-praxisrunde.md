# Trail: Verbesserungen aus der Praxis – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Trail steht unterwegs weniger im Weg: kein versehentlicher Wegpunkt mehr, ein aufgeräumtes Blatt, Fotos löschen in Auswahl, Voreinstellungen der Wegewahl je Sportart.

**Architecture:** Der Kern bekommt nur zwei kleine Ergänzungen der Schnittstelle (restlicher Aufstieg beim Führen, Tempi einer Tour). Alles andere ist Swift. Regeln, die sich ohne Oberfläche prüfen lassen, liegen in reinen Funktionen oder kleinen Typen mit Unit-Tests. Die zwei Modi der Karte (`MapMode`) bleiben innen bestehen; nur Start, Bedienung und Folgen ändern sich.

**Tech Stack:** Rust (`core-app`, `core-ffi`, UniFFI), Swift / SwiftUI (iOS 16.4), MapLibre, XcodeGen (neue Dateien müssen nirgends eingetragen werden), XCTest.

**Spec:** `docs/superpowers/specs/2026-12-16-trail-praxisrunde-design.md`

## Global Constraints

- Branch `feature/trail-praxisrunde`, aufgesetzt auf `feature/messages-wakeup` (1eb5e45), das noch auf seinen Gerätetest wartet (Entscheidung des Nutzers, 2026-12-16: jetzt schon bauen). Dateien des Weckrufs (`ZeroGridTrail/Wake/`, `ZeroGridTrailWake/`, `Shared/`, `crates/*/wake.rs`) bleiben unberührt, damit dessen Korrekturen sich leicht hereinholen lassen. Nach dem Merge des Weckrufs `main` in diesen Branch mergen, dann erst PR. Pushen nur nach Rückfrage beim Nutzer, Merge erst nach dem Gerätetest.
- Datenbankschema, Abgleich (`SYNC_LEVEL`), Server, Base und Sky bleiben unverändert. Voreinstellungen liegen in `UserDefaults` auf dem iPhone.
- Kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` grün.
- Texte der Oberfläche Deutsch, wörtlich wie im Entwurf; Code, Kommentare und Commits Englisch. Farben und Bausteine aus `Design/Tokens.swift` und `Design/Components.swift`. Jedes bedienbare Element hat eine `accessibilityIdentifier`.
- Unter Linux ist für Swift nur `swiftc -parse` möglich. Reine Logik, die ohne Apple-Bibliotheken auskommt, darf in einem Wegwerf-Ordner laufen. Nie behaupten, ein XCTest sei unter Xcode gelaufen oder eine Seite angesehen; was offen ist, steht in der Übergabe (Task 9).
- Der unversionierte Ordner/die Datei `zerogrid-server` gehört nicht dazu: nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen.
- Commits enden mit der `Co-Authored-By`-Zeile des Modells, das sie schreibt.

Alle Swift-Pfade unten sind relativ zu `apps/trail/`. „Parse“ heißt: `find apps/trail -name '*.swift' -not -path '*/build/*' -print0 | xargs -0 swiftc -parse`, erwartet: keine Ausgabe.

## Review Focus

1. Eine geladene Route ohne eigene Werte, während es eine Voreinstellung gibt → zeigt die Standardwerte des Kerns und „angepasst“, rechnet nicht mit der Voreinstellung (Task 4).
2. Tippen und Wischen auf der Karte direkt nach dem App-Start, ohne dass je ein Modus gewechselt wurde → Linien sind wählbar, kein Wegpunkt entsteht, kein Wegpunkt lässt sich ziehen (Task 2).
3. Ein gewähltes Foto verschwindet durch eine Abgleichrunde, bevor gelöscht wird → Zahl und Rückfrage stimmen, keine Fehlermeldung (Task 6).
4. Führung endet oder kommt an, während das Blatt ganz oben ist → „Ziel erreicht“ bzw. nichts, keine leere Leiste (Task 5).
5. Route mit Lücken in den Höhendaten oder einem gescheiterten Teilstück → keine falschen Resthöhenmeter (Task 1).

## File Structure

- `crates/core-app/src/guide/line.rs`, `guide.rs`: restlicher Aufstieg; `crates/core-ffi/src/guide.rs`, `track.rs`: neue Felder.
- `ZeroGridTrail/Map/WaypointToggle.swift` (neu): der runde Schalter.
- `ZeroGridTrail/Plan/RoutePresets.swift` (neu): Voreinstellungen je Sportart, ohne Oberfläche.
- `ZeroGridTrail/Settings/RoutePresetsPage.swift` (neu): ihre Seite und Zeile.
- `ZeroGridTrail/Map/LookSliders.swift` (neu): Regler für Relief und Hangneigung, an beiden Stellen benutzt.
- `ZeroGridTrail/Recording/TourFacts.swift` (neu): die Zeilen der Tourdaten, ohne Oberfläche.
- `ZeroGridTrail/Recording/PhotoChoice.swift` (neu): Auswahl, Texte und Leiste zum Löschen.
- `ZeroGridTrail/Pack/PackListsPage.swift` (neu): die Seite „Packlisten“.

---

### Task 1: Kern – restlicher Aufstieg und Tempi einer Tour

**Files:**
- Modify: `crates/core-app/src/guide/line.rs` (`LegSpan`, `from_plan`), `crates/core-app/src/guide/guide.rs` (`GuideStatus`, `status`), `crates/core-app/src/plan.rs` (`ELE_SMOOTH_M`, `ELE_THRESHOLD_M` als `pub(crate)`), `crates/core-ffi/src/guide.rs`, `crates/core-ffi/src/track.rs`
- Test: Testmodule in `line.rs`, `guide.rs` und `crates/core-ffi/src/guide.rs`; `crates/core-ffi/tests/ffi.rs`

**Interfaces:**
- Produces:
  - `RouteLine::ascent_left_m(&self, from_m: f64) -> Option<f64>`
  - `GuideStatus.ascent_left_m: Option<f64>` (immer ab `self.along_m`, auch abseits der Route)
  - `GuidanceInfo.ascent_left_m: Option<f64>`, direkt nach `to_destination_s` (Swift: `ascentLeftM`)
  - `TrackView.avg_moving_speed_mps: Option<f64>`, `TrackView.max_speed_mps: Option<f64>`, direkt nach `max_ele_m`. Aus derselben Quelle `stats` wie `descent_m`; `None` ohne Statistik und bei einem Wert von 0.

Rechenweg: Die Planung rechnet den Aufstieg je Teilstück. Der Rest ist deshalb der gespeicherte `ascent_m` aller späteren Teilstücke plus `elevation_gain` (mit denselben Konstanten) über die Proben des laufenden Teilstücks ab `from_m`, mit einer interpolierten Probe bei `from_m`. Die Entfernungen der Proben (`RoutePoint.distance_m`) werden je Teilstück auf dessen Spanne in der Linie (`LegSpan.from_m..to_m`) umgerechnet. Liegt `from_m` am Anfang eines Teilstücks, gilt dessen `ascent_m` unverändert. Für Teilstücke ohne Höhe und gescheiterte gilt dieselbe Regel wie bei `Totals.ascent_m`.

- [ ] **Step 1: Tests schreiben**
  - `line.rs`: `ascent_left_is_the_total_at_the_start` (zwei Teilstücke mit Höhen: `ascent_left_m(0.0) == plan.total.ascent_m`), `ascent_left_shrinks_to_zero` (über einen Berg in 25-m-Schritten: nie mehr als 1 m größer als zuvor, am Ende `Some(0.0)`; hinter dem Gipfel < 1 m), `ascent_left_needs_elevation` (eine Probe ohne Höhe im späteren Teilstück → `None`), `ascent_left_treats_a_failed_leg_as_the_totals` (Vergleich mit `total.ascent_m` bei 0).
  - `guide.rs`: `off_route_ascent_counts_from_the_last_progress` (Fortschritt vor dem Berg, dann Abweichung mit Rückweg: Wert unverändert).
  - `core-ffi/src/guide.rs`: in `guidance_info_carries_turn` zusätzlich `ascent_left_m: Some(412.0)` hinein und heraus.
  - `tests/ffi.rs`: `track_detail_carries_speeds` (aufgezeichneter Weg: `avg_moving_speed_mps` ist `distance_m / moving_s` auf 1 % genau, `max_speed_mps >= avg`; Track ohne Punkte, nur mit Notiz: beide `None`).
- [ ] **Step 2:** `cargo test -p core-app guide && cargo test -p core-ffi`, erwartet: übersetzt nicht bzw. schlägt fehl.
- [ ] **Step 3: Umsetzen**, alle Stellen mit `GuideStatus { … }` ergänzen.
- [ ] **Step 4:** `cargo test --workspace`, Clippy und `cargo fmt --check` grün.
- [ ] **Step 5: Commit** „Give the remaining ascent of the guidance and the speeds of a tour“.

### Task 2: Wegpunkte setzen als Schalter

**Files:**
- Create: `ZeroGridTrail/Map/WaypointToggle.swift`
- Modify: `ZeroGridTrail/Plan/PlanController.swift`, `Plan/RouteLayers.swift`, `Plan/WaypointViews.swift`, `Map/MapScreen.swift` (`MapModeSwitch` entfällt), `Map/MapChrome.swift` (`MapSideColumn`), `Sheet/SheetModel.swift` (`MapChrome.modeSwitch` → `waypointToggle`), `Sheet/SheetSummary.swift`, `ZeroGridTrailApp.swift`
- Test: `ZeroGridTrailTests/MapModeTests.swift`, `SheetLayoutTests.swift`, `ZeroGridTrailUITests/MapModeUITests.swift`, `PlanUITests.swift`, `SheetHelpers.swift` und jeder UI-Test, der Wegpunkte durch Tippen setzt

**Interfaces:**
- Produces:
  - `PlanController.mode` startet mit `.sections`. `func applyMode()` gibt den aktuellen Modus an Overlay und `onModeChanged`; `didSet` ruft es, und `ZeroGridTrailApp` ruft es einmal, nachdem `onModeChanged` verdrahtet ist.
  - `RouteOverlay.movesWaypoints: Bool` (Standard `false`), von `applyMode()` auf `mode == .waypoints` gesetzt.
  - `WaypointToggle(plan:)`, Kennung `waypoint-toggle`, Label „Wegpunkte setzen“, Wert „an“/„aus“.
  - UI-Testhelfer `XCUIApplication.setWaypointMode(_ on: Bool)` in `SheetHelpers.swift`: tippt den Schalter nur, wenn sein Wert abweicht, und wartet auf `mode=waypoints` oder `mode=sections` im Status.

Festlegungen:
- Der Schalter steht in `MapSideColumn` zuoberst, 48 × 48 wie die Kamera, Zeichen `mappin.and.ellipse`; an: Fläche `ZG.Color.accent`, Zeichen `ZG.Color.onAccent`.
- Verschieben sperren über `gestureRecognizerShouldBegin` der `WaypointView` (nicht `pan.isEnabled`): Das Verschieben der Karte wartet mit `require(toFail:)` auf diese Geste und muss weiterlaufen, auch wenn der Finger auf einem Wegpunkt beginnt.
- `overlay.onWaypointTap` prüft `picking` nicht mehr; das Menü öffnet sich in beiden Modi.
- Hinweis ohne Route: aus „Halte den Finger auf die Karte oder schalte „Wegpunkte setzen“ ein.“, an „Tippen auf die Karte setzt einen Wegpunkt.“ Er darf zwei Zeilen brauchen.

- [ ] **Step 1: Unit-Tests schreiben:** `SheetLayoutTests.testChrome` auf `waypointToggle` umstellen (sichtbar eingeklappt und halb, weg bei ganz oben und offener Suche); `MapModeTests.testSectionsAreChosenFromTheStart` (nach `applyMode()` ohne Moduswechsel: `overlay.choosesLegs == true`, `overlay.movesWaypoints == false`, Beobachter von `onModeChanged` hat `.sections` gehört) und `testWaypointModeLetsWaypointsMove`.
- [ ] **Step 2: UI-Tests anpassen:** `testSwitchIsAlwaysVisible` → Schalter sichtbar und „aus“ nach dem Start, während einer Aufnahme, mit offener Tour. Neu `testTapsSetNothingWhileOff` (Review Focus 2): fünf Tipps auf die Karte, dann Ziehen; `waypoints=0`. Neu `testWaypointStaysWhileOff`: Wegpunkt setzen, ausschalten, an ihm ziehen: `start=` unverändert, die Karte hat sich bewegt; Tipp darauf öffnet das Menü. Alle anderen Nutzungen von `mode-waypoints`/`mode-sections` auf `setWaypointMode` umstellen; `setWaypoints(_:)` schaltet selbst ein. Finden mit `grep -rn 'mode-waypoints\|mode-sections\|setWaypoints\|"waypoints"' apps/trail/ZeroGridTrailUITests`.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Parse ohne Ausgabe; `grep -rn 'MapModeSwitch\|modeSwitch\|mode-sections' apps/trail` ohne Treffer.
- [ ] **Step 5: Commit** „Set waypoints only while a switch on the map is on“.

### Task 3: „Hier starten“

**Files:**
- Modify: `ZeroGridTrail/Search/RouteHereFlow.swift`, `Search/ResultCard.swift`, `Search/SearchBridge.swift`, `ZeroGridTrailApp.swift`
- Test: `ZeroGridTrailTests/RouteHereFlowTests.swift`, `ZeroGridTrailUITests/PlanUITests.swift`

**Interfaces:**
- Consumes: `PlanController.mode` (Task 2).
- Produces:
  - `RouteHereFlow.guiding: () -> Bool` (Standard `{ false }`), verdrahtet mit `guide.active`; Wechsel von `guide.active` lösen `routeHere.objectWillChange` aus (doppelte Werte vorher entfernen, nicht je GPS-Punkt).
  - `RouteHereFlow.onStartHere: (() -> Void)?`, verdrahtet mit `plan.mode = .waypoints`.
  - `func startHere(_ at: CLLocationCoordinate2D, placed: Bool)` ersetzt `planFrom(_:)`: `placed` schließt nur die Karte; sonst `host.beginRoute(at:)`. `onStartHere` läuft in beiden Fällen, aber nicht, wenn `beginRoute` `false` liefert.
  - `static func startTitle(placed: Bool, hasRoute: Bool, guiding: Bool) -> String?`: `placed` → „Hier starten“; `guiding` → `nil`; `hasRoute` → „Neue Route ab hier“; sonst „Hier starten“.

Der Knopf (Kennung bleibt `plan-from-here`) steht unter „Route hierher“ / „Hierher führen“, dort im normalen Stil; ohne bekannten Standort ist er wie heute der hervorgehobene.

- [ ] **Step 1: Tests schreiben:** `testStartTitle` (die vier Fälle), `testStartHereBeginsTheRouteAndTurnsWaypointsOn`, `testStartHereAtAPlacedPointOnlyClosesTheCard` (Host bekommt keinen Aufruf, `point == nil`, `onStartHere` einmal), `testStartHereWhileReplacingDoesNothing`. UI: langes Drücken mit Standort → „Hier starten“ → `waypoints=1`, `mode=waypoints`.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3:** Parse ohne Ausgabe.
- [ ] **Step 4: Commit** „Offer to start the route at a place also with the position known“.

### Task 4: Wegewahl – Voreinstellungen je Sportart

**Files:**
- Create: `ZeroGridTrail/Plan/RoutePresets.swift`, `ZeroGridTrail/Settings/RoutePresetsPage.swift`
- Modify: `Plan/PlanController.swift`, `Plan/ProfilePicker.swift` (`OptionSlider` nicht mehr `private`), `Sheet/RoutePanel.swift`, `Settings/BaseCode.swift` (`SettingsPage.routePresets`), `Settings/SettingsScreen.swift`, `Sheet/SheetTabs.swift`, `ZeroGridTrailApp.swift` (Zurücksetzen für UI-Tests wie `RecordingController.resetSettings`)
- Test: `ZeroGridTrailTests/RoutePresetsTests.swift` (neu), `ZeroGridTrailUITests/SettingsUITests.swift`, `PlanUITests.swift`

**Interfaces:**
- Produces:

```swift
@MainActor final class RoutePresets: ObservableObject {
    static let storageKey = "routePresets"          // [profile: [key: Double]]
    @Published private(set) var values: [String: [String: Double]]
    var onChanged: ((_ profile: String) -> Void)?
    init(defaults: UserDefaults = .standard)
    /// Only what differs from the core's default; unknown keys dropped, values clamped to the spec.
    func options(for profile: String, specs: [OptionInfo]) -> [String: Double]
    func set(_ value: Double, for spec: OptionInfo, profile: String)   // the default removes the entry
    func reset(_ profile: String)
    /// The options of a leg differ from the preset; a missing value is the core's default.
    static func differs(_ options: [String: Double], preset: [String: Double], specs: [OptionInfo]) -> Bool
    /// "Standard" or "Angepasst: MTB, Wandern", in the given order.
    static func summary(_ names: [String]) -> String
}
```

  - `PlanController.init(core:map:presets:)`.

Wann `PlanController` die Voreinstellung in `options` übernimmt: im `init`; in `choose(profile:)`; in `clear()`; in `useRouteHereProfile()`, wenn sich die Sportart ändert; in `startRoute` und `beginRoute`, wenn vorher eine Route da war; über `onChanged`, wenn es die eigene Sportart betrifft und noch keine Wegpunkte gesetzt sind. Nie in `showInForm`, `load`, `reroute` oder beim Abgleich: dort gelten die Werte des Teilstücks, fehlende als Standard des Kerns. `formLeg` schreibt wie bisher alles aus `options` in das Teilstück; so trägt die Route ihre Werte selbst.

Oberfläche:
- `RoutePanel`: `ProfileOptions` steht in einer `DisclosureGroup` „Wegewahl“ (Kennung `route-options`), beim Öffnen der Seite zugeklappt, daneben „angepasst“ (Kennung `route-options-changed`), wenn `differs`. Ohne `optionSpecs` fehlt sie.
- Seite „Wegewahl“ (Zeile `settings-routePresets`, Zeichen `slider.horizontal.3`, unter „Darstellung“): je Profil aus `plan.profiles` mit Reglern ein Abschnitt mit `OptionSlider` und „Zurücksetzen“ (`preset-reset-<profil>`, aus ohne Abweichung). Regler heißen hier `preset-<profil>-<key>`, dafür bekommt `OptionSlider` einen Parameter `identifier`.

- [ ] **Step 1: Unit-Tests schreiben:** `testDefaultIsNotStored`, `testValuesSurviveARestart`, `testUnknownKeysAndWildValuesAreTamed` (gespeichert `use_hills: 7`, `foo: 1` → geklemmt auf das Maximum, `foo` weg), `testGarbageInTheDefaultsIsIgnored`, `testReset`, `testSummary`, `testALegWithoutValuesDiffersFromAPreset` (Review Focus 1: `options [:]`, Voreinstellung `use_hills 0.2`, Standard `0.8` → `differs == true`), `testALegWithThePresetDoesNotDiffer`.
- [ ] **Step 2: UI-Tests schreiben:** Voreinstellung für „Wandern“ ändern, Route setzen → kein „angepasst“; danach die Voreinstellung zurücksetzen → die Werte der offenen Route bleiben, „angepasst“ erscheint. Bestehende Tests mit `option-…` klappen erst `route-options` auf.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Parse ohne Ausgabe; `RoutePresets` mit einem Stellvertreter für `OptionInfo` unter Linux laufen lassen, wenn es ohne Änderung am Code geht.
- [ ] **Step 5: Commit** „Keep presets for the choice of ways per sport“.

### Task 5: Das Blatt – oben aufgeräumt, halb mit Relief und Hangneigung

**Files:**
- Create: `ZeroGridTrail/Map/LookSliders.swift`
- Modify: `Sheet/SheetModel.swift`, `Sheet/TrailSheet.swift`, `Sheet/RoutePanel.swift`, `Guide/GuideBar.swift`, `Map/MapScreen.swift`, `Settings/SettingsPages.swift`, `Settings/SettingsScreen.swift`
- Test: `ZeroGridTrailTests/SheetLayoutTests.swift`, `GuideControllerTests.swift`, `DeviationAlertTests.swift` (neues Feld), `ZeroGridTrailUITests/GuideUITests.swift`, `MapUITests.swift`, `SettingsUITests.swift`

**Interfaces:**
- Consumes: `GuidanceInfo.ascentLeftM` (Task 1), `RoutePanel` mit „Wegewahl“ (Task 4).
- Produces:
  - `enum SheetTop { case summary, guide, none }`, `SheetLayout.top(step: SheetStep, guiding: Bool) -> SheetTop`: unter `.full` immer `.summary`; bei `.full` `.guide` mit Führung, sonst `.none`. `guiding` ist `guide.info != nil || guide.arrived`.
  - `SheetLayout.halfPages(recording: Bool, guiding: Bool) -> [HalfPage]`: `[.trip, .route]` bei Aufnahme oder Führung, sonst `[.route]`. `hasRoute` entfällt.
  - `GuideBar(guide:, inSheet: Bool = false)`: im Blatt ohne „Position folgen“.
  - `LookSliders(controller: MapController)`: „Hangneigung“ bei Winter, „Relief“ bei Dunkel, sonst nichts; Kennungen bleiben `slope-opacity` und `relief-strength`.

Festlegungen:
- `.guide` zeigt `TurnBanner` (wenn es einen Hinweis gibt) und `GuideBar(inSheet: true)`. Auf der Karte erscheinen beide bei `.full` nicht, damit es jede Kennung nur einmal gibt.
- Zielzeile in `GuideBar.lines`: „Ziel: 1,00 km · ↑ 412 m · 5:10 h“; ohne `ascentLeftM` wie heute. Die Etappenzeile bleibt.
- `LookSliders` stehen auf der Seite „Route“ zuoberst und in `MapLookPage` an der Stelle der heutigen Regler.
- „Kartendarstellung“ → „Darstellung“ in Zeile und Titel; Kennung `settings-mapLook` bleibt.

- [ ] **Step 1: Tests schreiben:** `SheetLayoutTests.testTop` (alle sechs Fälle), `testHalfPages` neu; `GuideControllerTests`: Zeile mit `ascentLeftM: 412`, ohne, und mit Etappe (dort kein ↑). UI: mit Führung ganz hochziehen → `guide-bar` einmal da, `plan-profile` weg, `guide-stop` beendet und die Leiste geht; Ankunft bei ganz oben → `guide-arrived` (Review Focus 4); ohne Führung → weder `plan-totals` noch `record`; während einer Aufnahme ohne Route gibt es `half-route`; Dunkel → `relief-strength` auf dem halben Blatt. Tests, die bei ganz hochgezogenem Blatt `plan-totals`, `record`, `recording-*` oder `plan-undo` lesen, senken es vorher.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3:** Parse ohne Ausgabe; `grep -rn 'Kartendarstellung' apps/trail` ohne Treffer.
- [ ] **Step 4: Commit** „Leave the top step of the sheet to the tabs and the guidance“.

### Task 6: Fotos einer Tour löschen

**Files:**
- Create: `ZeroGridTrail/Recording/PhotoChoice.swift`
- Modify: `Recording/TracksList.swift` (`TracksController`), `Recording/TrackDetailView.swift`, `Media/MediaList.swift`, `Media/PhotoViewer.swift`, `Media/MediaController.swift`, `Sheet/TrailSheet.swift`
- Test: `ZeroGridTrailTests/PhotoChoiceTests.swift` (neu), `ZeroGridTrailUITests/MediaEditUITests.swift`

**Interfaces:**
- Produces, in `TracksController`:
  - `@Published private(set) var choosingPhotos: Bool`, `@Published private(set) var chosenPhotos: Set<String>`
  - `func startChoosing()`, `func toggle(photo id: String)`, `func endChoosing()`, `func deleteChosen()`
  - `var deleteMedia: (String) throws -> Void` (Standard `core.deleteMedia(id:)`), für den Test austauschbar
- In `PhotoTexts`: `static func question(count: Int, account: Bool) -> (title: String, message: String)`, `static func failed(_ count: Int) -> String`.
- `ViewedPhoto.editing` entfällt; „Löschen“ steht in der Vollansicht immer.

Festlegungen:
- „Auswählen“ (`photos-choose`) steht neben der Überschrift „Abschnitte“, sobald die Tour ein Foto hat; diese Überschrift erscheint dann schon heute.
- Beim Auswählen schaltet ein Tipp auf ein Bild, auch auf ein `PendingFile`, seine Wahl um; „Jetzt laden“ ist so lange nicht bedienbar. Gewählte tragen `checkmark.circle.fill` in der Ecke, Wert „gewählt“.
- Die Leiste unten im Blatt (`safeAreaInset`): „Fertig“ (`photos-done`) und „3 löschen“ (`photos-delete`, rot, aus bei 0).
- Titel: „Foto löschen?“ bzw. „3 Fotos löschen?“. Text: bei einer Tour mit Konto (`summary.sync` nicht leer) zuerst „Mit Konto wird es auf allen Geräten gelöscht.“ bzw. „Mit Konto werden sie auf allen Geräten gelöscht.“, immer danach „Bilder in deiner Mediathek werden nicht gelöscht.“ Die Vollansicht nutzt dieselbe Rückfrage.
- Vor Rückfrage und Löschen fallen Kennungen weg, die es in der Tour nicht mehr gibt; ändert sich `selected`, ebenso. Ist danach keine mehr übrig, kommt keine Rückfrage.
- Nach dem Löschen wird die Tour einmal neu gelesen, nicht je Foto. Scheitern einige: „2 Fotos konnten nicht gelöscht werden.“ (1: „1 Foto konnte nicht gelöscht werden.“) als `message`; sie erscheint auf der Karte wie die anderen Meldungen der Touren.
- Die Auswahl endet mit „Fertig“, nach dem Löschen, in `close()` und beim Öffnen einer anderen Tour.

- [ ] **Step 1: Unit-Tests schreiben:** `testChooseAndDelete` (Tour mit drei Fotos, zwei gewählt → eins bleibt, Auswahl aus, `onChanged` einmal), `testAPhotoGoneMeanwhileIsNotCounted` (Review Focus 3: gewähltes Foto über den Kern gelöscht, Tour neu gelesen → `chosenPhotos` ohne es, Löschen ohne Meldung), `testSomeCannotBeDeleted` (`deleteMedia` wirft für eine Kennung → die andere ist weg, Meldung nennt 1), `testClosingEndsTheChoice`, `testQuestionTexts` (1 und 3, mit und ohne Konto).
- [ ] **Step 2: UI-Test** `testDeleteSeveralPhotos`; `MediaEditUITests:70` anpassen: „Löschen“ ist jetzt auch ohne gewählten Abschnitt da.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Parse ohne Ausgabe. **Step 5: Commit** „Choose and delete several photos of a tour“.

### Task 7: Tourdaten zusammengefasst, Name beim Speichern

**Files:**
- Create: `ZeroGridTrail/Recording/TourFacts.swift`
- Modify: `Recording/TrackDetailView.swift` (`rows`), `Recording/RecordingController.swift`, `Recording/RecordingPanels.swift`
- Test: `ZeroGridTrailTests/TourFactsTests.swift` (neu), `RecordingControllerTests.swift`, `AttachmentRulesTests.swift` (neue Felder von `TrackView`), `ZeroGridTrailUITests/RecordingUITests.swift`, `TracksUITests.swift`

**Interfaces:**
- Consumes: `TrackView.avgMovingSpeedMps`, `maxSpeedMps` (Task 1).
- Produces:
  - `enum TourFacts { static func rows(_ track: TrackView) -> [(String, String)] }`, Reihenfolge und Namen: „Aktivität“, „Start“, „Distanz“, „Gesamt / in Bewegung“, „Aufstieg / Abstieg“, „Ø / Höchsttempo“, „Höchster Punkt“. Paare als „812 m / 790 m“; fehlt einer, „–“; fehlen beide, entfällt die Zeile. Tempi als `Format.kmhNumber` + „ km/h“.
  - `RecordingController.proposedName: String` (leer ohne `ended`) und `func save(name: String)` statt `save()`.

Festlegungen: `SaveTrackPanel` zeigt ein `TextField` (`save-track-name`), vorbelegt mit `proposedName`, darunter die Distanz; die Eingabetaste „Fertig“ schließt nur die Tastatur. `save(name:)` kürzt Leerraum, nimmt bei leerem Feld den Vorschlag und benennt nur um, wenn sich der Name ändert. Scheitert es, bleiben `ended` und der getippte Text stehen, `message` sagt „Der Name konnte nicht gespeichert werden: …“.

- [ ] **Step 1: Unit-Tests schreiben:** `TourFactsTests` mit vollständiger Tour, ohne Höhen, ohne Tempi, nur Aufstieg; `testSaveWithAName` (Track heißt „Herzogstand“), `testSaveTrimsAndFallsBack` („  “ → Vorschlag), `testAFailedRenameKeepsTheQuestion` (Track vorher über den Kern gelöscht → `ended != nil`, `message != nil`).
- [ ] **Step 2: UI-Tests:** Name ändern und in „Touren“ wiederfinden; `save-track-name` ist jetzt ein `textField`, sein `value` der Vorschlag.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Parse ohne Ausgabe. **Step 5: Commit** „Name a tour while saving it and sum up its figures“.

### Task 8: Packen – „Packlisten“ als eigene Seite, Zahl der Module

**Files:**
- Create: `ZeroGridTrail/Pack/PackListsPage.swift`
- Modify: `Pack/PackTab.swift` (`PackPage.lists`, `PackTab`, `PackPresenter`), `Pack/PackTexts.swift`, `Sheet/TrailSheet.swift`
- Test: `ZeroGridTrailTests/PackControllerTests.swift`, `ZeroGridTrailUITests/PackUITests.swift`

**Interfaces:**
- Produces: `PackPage.lists`; `PackListsPage(pack:, openList:)` mit „Fertig“ wie `GearPage`; `static func PackPresenter.after(closing: PackPage, fromLists: Bool, reason: PackClosed?) -> PackPage?`: `.lists` nur, wenn eine Liste geschlossen wurde, die von dort kam, und `reason == nil`.

Festlegungen: Reihenfolge der Zeilen „Packlisten“ (`pack-open-lists`), „Ausrüstung“, „Module“, alle mit Zahl rechts aus `pack.lists` und `pack.overview`; leer, solange nicht geladen. Hinweis ohne Module und `PackMessageLine` bleiben im Reiter. Die Seite zeigt Zeilen `pack-list-<n>` mit `shortProgress` und den Text `listsEmpty`; `PackMessageLine` steht auch dort. Von einer Route aus geöffnet, führt das Schließen wie heute zurück zu „Routen“. Ist die Route weg, kommt die Meldung und keine Seite.

- [ ] **Step 1: Tests schreiben:** `testWhereAClosedListLeads` (von Packlisten → `.lists`; von Routen → `nil`; Route weg → `nil`; Ausrüstung geschlossen → `nil`). UI: `PackUITests:209` öffnet erst `pack-open-lists`; Liste öffnen und schließen → wieder auf „Packlisten“; `pack-open-modules` zeigt „1“ nach dem Anlegen.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3:** Parse ohne Ausgabe. **Step 4: Commit** „Give the packing lists a page of their own“.

### Task 9: Gesamtprüfung und Übergabe an den Mac

**Files:**
- Create: `docs/superpowers/plans/2026-12-16-uebergabe-trail-praxisrunde.md` (Datum des Tages, an dem sie entsteht)
- Modify: Stellen in `README.md` und `PLAN.md`, die Trails Umschaltleiste beschreiben, falls vorhanden

- [ ] **Step 1:** `cargo test --workspace`, Clippy, `cargo fmt --check`, Parse; Ergebnisse mit Zahlen in die Übergabe.
- [ ] **Step 2: Übergabe schreiben** nach dem Vorbild `docs/superpowers/plans/2026-12-11-uebergabe-packlisten-trail-mac.md`: zuerst `apps/trail/scripts/build-core.sh`, dann `apps/trail/scripts/test.sh`; was unter Linux geprüft ist und was nicht; kein neues Schema, Server bleibt. Prüfliste für das iPhone:
  1. Zehnmal auf die Karte tippen: kein Wegpunkt. Schalter an: jeder Tipp setzt einen. App neu starten: aus.
  2. Schalter aus, mit dem Finger auf einem Wegpunkt beginnen und wischen: Die Karte bewegt sich, der Wegpunkt bleibt. Tipp darauf: Menü.
  3. Finger auf die Karte halten, „Hier starten“, weitertippen. Während des Führens fehlt „Neue Route ab hier“.
  4. Mit Führung ganz hochziehen: Abbiegehinweis, Reststrecke, Höhenmeter; ohne Führung nur die Reiter.
  5. Aufnahme ohne Route, halbes Blatt: „Unterwegs“ und „Route“; Relief bei Dunkel, Hangneigung bei Winter.
  6. Voreinstellung für eine Sportart ändern: neue Route nutzt sie, eine gespeicherte alte bleibt gleich.
  7. Drei Fotos löschen, auf dem zweiten Gerät nachsehen; in der Mediathek sind sie noch da.
  8. Aufnahme beenden, Namen ändern, speichern: Tastatur verdeckt nichts, der Name steht in „Touren“.
  9. Tourdaten: drei zusammengefasste Zeilen, Tempi plausibel.
  10. „Packen“: drei Zeilen mit Zahl; aus einer Liste zurück zu „Packlisten“.
  11. Vier Knöpfe am Kartenrand verdecken bei halbem Blatt nichts Wichtiges, auch mit offener Ortskarte.
- [ ] **Step 3: Commit** „Hand the Trail field round over to the Mac“. Danach anhalten und dem Nutzer zeigen.
