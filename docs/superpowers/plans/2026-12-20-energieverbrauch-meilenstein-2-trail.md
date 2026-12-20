# Energieverbrauch, Meilenstein 2: Trail (iPhone) – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Trail auf dem iPhone kennt die Körperdaten des Kontos, fragt beim Speichern einer Aufzeichnung nach dem Zusatzgewicht und zeigt Energie und Zusatzgewicht an der Tour.

**Architecture:** Der Kern rechnet schon alles (Meilenstein 1, PR #60). Dieser Meilenstein reicht es über `core-ffi` an Swift durch und baut drei Stellen der Oberfläche. Alles, was sich ohne Oberfläche prüfen lässt (Texte, Eingaben lesen, Vorbelegung), liegt in reinen Swift-Typen mit Unit-Tests, die dieselben Fälle prüfen wie `apps/base/ui/tests/body-logic.test.mjs`. Controller bekommen ihre Aufrufe in den Kern als Closures und sind so mit Attrappen prüfbar (Muster `StatsController`).

**Tech Stack:** Rust (`core-app`, `core-ffi`, UniFFI), Swift / SwiftUI (iOS 16.4), XcodeGen (neue Dateien müssen nirgends eingetragen werden), XCTest, XCUITest.

**Spec:** `docs/superpowers/specs/2026-12-20-energieverbrauch-design.md` (Abschnitte „Zusatzgewicht“, „Was gezeigt wird“, „Körperdaten“, „Was auf keinen Fall passieren darf“)

## Global Constraints

- Branch `feature/energieverbrauch-trail` ab `main` (10fadf3). Pushen, PR und Merge erst nach Mac-Bau und Gerätetest und nach Rückfrage beim Nutzer.
- Datenbankschema (17), `SYNC_LEVEL` (7), Abschnittsregeln (Version 2), Server und die Formeln bleiben unverändert. Echte Touren tragen schon Bausteine der Version 2.
- Körperdaten, Zusatzgewicht, Passwort, Schlüssel und kcal-Werte erscheinen in keinem Protokoll (`Logger`, `print`), keiner `Debug`-Ausgabe, keiner Fehlermeldung und keinem Namen einer `accessibilityIdentifier`. Neue FFI-Typen mit solchen Werten bekommen ein von Hand geschriebenes `Debug` ohne Werte. Fehlertexte nennen Feld und Bereich, nie die Eingabe.
- GPX-Export, Tourpaket (`export_tour`, Übertragung an Base) und Nachrichten tragen weiterhin weder Zusatzgewicht noch Energie (Tests aus Meilenstein 1 bleiben grün).
- Jede Energiezahl trägt „ca.“ und ist vom Kern gerundet; Swift rundet und rechnet nichts selbst. Nie „ca. 0 kcal“, nie 0 für „keine Angabe“.
- Texte der Oberfläche Deutsch, wörtlich wie unten; wo Base denselben Text hat (`apps/base/ui/src/i18n/de.ts`, Schlüssel `energy.*`, `body.*`, `error.body_*`), gilt dessen Wortlaut. Code, Kommentare und Commits Englisch. Farben und Bausteine aus `Design/Tokens.swift` und `Design/Components.swift`. Jedes bedienbare Element hat eine `accessibilityIdentifier`.
- Kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --all --check` grün.
- Unter Linux ist für Swift nur `swiftc -parse` möglich. Reine Logik ohne Apple-Bibliotheken darf in einem Wegwerf-Ordner laufen. Nie behaupten, ein XCTest sei unter Xcode gelaufen oder eine Seite angesehen; was offen ist, steht in der Übergabe (Task 7).
- Base nie ohne eigene Datenordner starten (`OUTDOOR_DATA_DIR`, `OUTDOOR_DATA` auf einen `mktemp -d`); ein laufendes Base des Nutzers nicht anfassen.
- Die unversionierte Datei `zerogrid-server` gehört nicht dazu: nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen.
- Commits enden mit `Co-Authored-By: Claude Fable 5.2 <noreply@anthropic.com>`.

Alle Swift-Pfade unten sind relativ zu `apps/trail/`. „Parse“ heißt: `find apps/trail -name '*.swift' -not -path '*/build/*' -print0 | xargs -0 swiftc -parse`, erwartet: keine Ausgabe.

## Review Focus

1. Speichern-Dialog, während das Zusatzgewicht nicht gespeichert werden kann (Kern meldet einen Fehler) → Dialog bleibt offen, Name und Eingabe bleiben, die Aufzeichnung ist nicht verloren, die Vorbelegung wird nicht überschrieben (Task 4).
2. Eingabe „3,5“, „3.5“, „ 3 “, „3,55“, „abc“, „-1“, „101“ im Zusatzgewicht → 3500 g, 3500 g, 3000 g, ungültig, ungültig, ungültig, Fehlertext des Bereichs; die Eingabe bleibt im Feld stehen (Task 3, 4, 5).
3. Tour offen, während eine Abgleichrunde Körperdaten bringt oder das Nachrechnen fertig wird → die Zeile „Energie“ zieht ohne Neuöffnen nach; was gerade im Feld „Zusatzgewicht“ getippt wird, bleibt (Task 5).
4. Gerät per Code angemeldet (kein Schlüssel) → Körperdaten lassen sich eintragen und gelten sofort für die Touren; die Seite sagt „Passwort nötig, um mit dem Server abzugleichen“; ein falsches Passwort löscht nichts und lässt das Feld leer zurück (Task 4).
5. Tour ohne Körperdaten, Tour mit Longboard, übernommene Tour, die nicht zählt, Radtour ohne Zeiten → „Körperdaten fehlen“ mit Sprung, keine Zeile, keine Zeile, „nicht berechenbar“; in keinem Fall eine Zahl und kein Feld „Zusatzgewicht“, wo `asksLoad` falsch ist (Task 3, 5).

## File Structure

- `crates/core-app/src/energy.rs`: `TourEnergyView.load_activity`; `crates/core-app/src/app.rs`: Tour-Ansicht rechnet keine Bausteine mehr mit.
- `crates/core-ffi/src/body.rs` (neu): Körperdaten an der Schnittstelle. `crates/core-ffi/src/track.rs`, `stats.rs`, `sync.rs`, `lib.rs`: neue Felder, Aufrufe, Rückruf.
- `ZeroGridTrail/Energy/EnergyTexts.swift` (neu): Zeilen der Energie, ohne Oberfläche.
- `ZeroGridTrail/Energy/BodyInput.swift` (neu): Eingaben lesen (kg, cm, Jahr, Zusatzgewicht), ohne Oberfläche.
- `ZeroGridTrail/Energy/LoadPresets.swift` (neu): letzter Wert je Sportart in `UserDefaults`.
- `ZeroGridTrail/Energy/BodyController.swift`, `BodyPage.swift` (neu): die Seite „Körperdaten“.
- `ZeroGridTrail/Energy/LoadField.swift` (neu): das Feld „Zusatzgewicht“, im Speichern-Dialog und an der Tour benutzt.
- Geändert: `Core/CoreHost.swift`, `Settings/SettingsScreen.swift`, `Settings/BaseCode.swift` (`SettingsPage`), `Recording/RecordingPanels.swift`, `RecordingController.swift`, `TourFacts.swift`, `TrackDetailView.swift`, `TracksList.swift`, `Sync/SyncController.swift`, `apps/trail-android/.../core/CoreHost.kt`.

---

### Task 1: Kern – Sportart der Vorbelegung, Tour-Ansicht ohne Bausteine

**Files:**
- Modify: `crates/core-app/src/energy.rs`, `crates/core-app/src/app.rs` (`track_detail`, `dem_stats`), `apps/base/ui/src/api.ts` (Typ `TourEnergyView`)
- Test: `crates/core-app/tests/energy.rs`, Testmodul in `app.rs` oder `crates/core-app/tests/tour_values.rs`

**Interfaces:**
- Produces: `TourEnergyView.load_activity: Option<Activity>` (serde wie die anderen Sportarten, in TypeScript `load_activity: string | null`): die Sportart des ersten Abschnitts, der keine Rast ist und ein Modell hat (`has_model`). `Some` genau dann, wenn `asks_load` wahr ist. Bleibt aus dem `Debug` heraus.

- [ ] **Step 1: Tests schreiben** in `tests/energy.rs`: `load_activity_is_the_first_section_with_a_model` (Abschnitte Longboard, Rast, Rad, Wandern → `Some(Bike)`), `load_activity_is_none_without_a_model` (nur Longboard → `None`, `asks_load == false`), `load_activity_is_none_for_a_tour_that_does_not_count` (übernommene Tour mit `counts == false`). Dazu `track_detail_computes_no_blocks`: `dem_stats` bekommt ein Argument, ob Bausteine gewünscht sind. Der Test ruft es für eine Tour mit Geländekarte einmal mit und einmal ohne: Gesamtwerte und Abschnittswerte sind gleich, die Bausteine sind ohne `None`. Ein zweiter Test `track_detail_is_unchanged` hält fest, dass `track_detail` derselben Tour vor und nach der Änderung dieselben Werte liefert (Distanz, Zeiten, Auf- und Abstieg aus Gelände, Abschnitte, Energie).
- [ ] **Step 2:** `cargo test -p core-app --test energy`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** `refresh_tour_values` verlangt die Bausteine weiterhin; nur die Ansicht einer Tour nicht. `api.ts`: Feld ergänzen (Base benutzt es nicht).
- [ ] **Step 4:** `cargo test --workspace`, Clippy, `cargo fmt --all --check`, `(cd apps/base/ui && pnpm build)`, `node --test apps/base/ui/tests/*.test.mjs` grün.
- [ ] **Step 5: Commit** „Tell the activity the extra load is preset by and keep building blocks out of the view of a tour“.

### Task 2: Schnittstelle – Körperdaten, Energie und Zusatzgewicht an Swift

**Files:**
- Create: `crates/core-ffi/src/body.rs`
- Modify: `crates/core-ffi/src/lib.rs` (`mod body`, Exporte, `CoreListener`, der Adapter auf `AppListener`), `track.rs`, `stats.rs`, `sync.rs`
- Modify: `ZeroGridTrail/Core/CoreHost.swift`, `apps/trail-android/app/src/main/kotlin/de/zeibig/zerogrid/trail/core/CoreHost.kt` und jede Test-Attrappe in `apps/trail-android`, die `CoreListener` umsetzt
- Test: `crates/core-ffi/tests/ffi.rs`, Testmodule in `body.rs`, `track.rs`

**Interfaces:**
- Consumes: `App::body_state`, `App::save_body(&BodyFields, today_start_ms)`, `App::give_body_password(&str)`, `App::set_tour_extra_load(track, Option<u32>) -> TourEnergyView`, `TrackDetail.energy`, `ValuesRefresh.upgraded`, `Unsynced.body`, `AppListener::on_body_changed`.
- Produces (Swift-Namen in Klammern):
  - `BodyFieldsInfo { sex: String, birth_year: Option<i32>, height_cm: Option<f64>, bike_kg: f64, weight_kg: Option<f64> }`; `sex` ist `"female" | "male" | "unspecified"` (über `serde_name`, wie die anderen Namen der Schnittstelle).
  - `BodyInfo { fields: Option<BodyFieldsInfo>, complete: bool, sync: String }`; `sync` ist `"device_only" | "ready" | "needs_password" | "unreadable"`.
  - `CoreApp::body_state() -> Result<BodyInfo, CoreError>` (`bodyState()`), `body_save(fields: BodyFieldsInfo, today_start_ms: i64) -> Result<BodyInfo, CoreError>` (`bodySave(fields:todayStartMs:)`), `body_give_password(password: String) -> Result<BodyInfo, CoreError>` (`bodyGivePassword(password:)`). Ein unbekanntes `sex` ist `CoreError::Failed` mit Code `bad_input`.
  - `TourEnergyInfo { status: String, net_kcal: Option<f64>, net_kj: Option<f64>, gross_kcal: Option<f64>, sections: Vec<Option<f64>>, partial: bool, extra_load_g: Option<u32>, asks_load: bool, load_activity: Option<String> }`; `status` ist `"value" | "no_body" | "no_model" | "waiting" | "unavailable" | "not_counted"`.
  - `TrackView.energy: TourEnergyInfo`, als letztes Feld.
  - `CoreApp::set_track_extra_load(id: String, grams: Option<u32>) -> Result<TourEnergyInfo, CoreError>` (`setTrackExtraLoad(id:grams:)`).
  - `ValuesRefreshInfo.upgraded: u32`, nach `recomputed`.
  - `UnsyncedInfo.body: bool`, als letztes Feld.
  - `CoreListener::on_body_changed()` (`onBodyChanged()`), als letzte Methode.
  - Swift: `CoreHost` bekommt `bodyChanged: PassthroughSubject<Void, Never>`, gesendet auf dem Hauptthread wie `packChanged`.
  - Fehlercodes des Kerns kommen unverändert als `CoreError.Failed(code:message:)` an: `body_birth_year`, `body_height`, `body_weight`, `body_bike`, `body_extra_load`, `body_damaged`, dazu die der Passwortprüfung (`wrong_password`, `unreachable`, `too_many_attempts` als eigene Variante).

`BodyFieldsInfo`, `BodyInfo` und `TourEnergyInfo` bekommen ein `Debug` von Hand ohne Werte (nur `sync` bzw. `status`, `partial`, `asks_load`); `TrackView` leitet `Debug` weiter ab und zeigt damit nichts davon.

- [ ] **Step 1: Tests schreiben**
  - `tests/ffi.rs`: `body_round_trip` (speichern, `body_state` liefert dieselben Felder, `complete`), `body_without_an_account_stays_on_the_device` (ohne Konto speichern: gelingt, `sync == "device_only"`), `body_error_keeps_its_code_and_hides_the_value` (Größe 30: Code `body_height`, die Meldung enthält „30“ nicht), `body_rejects_an_unknown_sex`, `track_detail_carries_energy` (Radtour, Körperdaten 64 kg: `status == "value"`, `net_kcal > 0`, `asks_load`, `load_activity == Some("bike")`; ohne Körperdaten `"no_body"` und alle Zahlen `None`), `extra_load_raises_the_energy` (10 000 g: `net_kj` größer als ohne; `None` stellt den alten Wert her; 100 001 g: Code `body_extra_load`, Wert unverändert), `listener_hears_body_changes` (ein Rückruf nach `body_save`, keiner nach einem Speichern ohne Änderung).
  - `body.rs`, `track.rs`: `debug_shows_no_values` je neuem Typ (Ausgabe enthält weder „64“ noch „168“ noch den kcal-Wert).
  - `sync.rs`, `stats.rs`: die vorhandenen Umwandlungstests um `body` und `upgraded` ergänzen.
- [ ] **Step 2:** `cargo test -p core-ffi`, erwartet: übersetzt nicht.
- [ ] **Step 3: Umsetzen.** Swift: `Listener.onBodyChanged()` und das Subject in `CoreHost.swift`. Kotlin: leere Umsetzung von `onBodyChanged()` in `CoreHost.kt` und in den Attrappen, damit Android weiter baut.
- [ ] **Step 4:** `cargo test --workspace`, Clippy, `cargo fmt --all --check`; Parse; den Android-Bau so prüfen, wie `docs/TRAIL-ANDROID.md` es nennt (mindestens das Übersetzen des Kotlin-Codes; geht das hier nicht, steht es in der Übergabe).
- [ ] **Step 5: Commit** „Hand body data, the energy of a tour and its extra load to the apps“.

### Task 3: Swift – Texte, Eingaben und Vorbelegung ohne Oberfläche

**Files:**
- Create: `ZeroGridTrail/Energy/EnergyTexts.swift`, `ZeroGridTrail/Energy/BodyInput.swift`, `ZeroGridTrail/Energy/LoadPresets.swift`
- Modify: `ZeroGridTrail/Recording/TourFacts.swift`, `ZeroGridTrail/Sync/SyncController.swift` (`SyncTexts.unsynced`)
- Test: `ZeroGridTrailTests/EnergyTextsTests.swift`, `BodyInputTests.swift`, `LoadPresetsTests.swift`, ergänzt: `TourFactsTests.swift` und der vorhandene Test von `SyncTexts.unsynced`

**Interfaces:**
- Consumes: `TourEnergyInfo`, `BodyInfo`, `UnsyncedInfo.body` aus Task 2; `Parsed<T>` aus `Pack/PackInput.swift`.
- Produces:
  - `enum EnergyTexts`:
    - `static func line(_ energy: TourEnergyInfo) -> (main: String, sub: String?)?` nach der Regel von `energyLine` in `apps/base/ui/src/body-logic.ts`: `value` → „ca. 410 kcal · 1.720 kJ“ und darunter „zusätzlich zum Grundumsatz · gesamt ca. 540 kcal“, bei `partial` mit „ · ohne Abschnitte ohne Angabe“; unter 10 kcal „unter 10 kcal“ (ohne kJ) bzw. „gesamt unter 10 kcal“; `no_body` → „Körperdaten fehlen“; `waiting` → „wird berechnet“; `unavailable` → „nicht berechenbar“; `no_model`, `not_counted` und jeder unbekannte Status → `nil`.
    - `static func section(_ kcal: Double?) -> String?` → „ca. 120 kcal“, „unter 10 kcal“, `nil`.
    - `static func number(_ value: Double) -> String`: ganze Zahl mit Punkt als Tausendertrenner („1.720“), unabhängig von der Sprache des Geräts.
    - `static func sync(_ sync: String) -> (text: String, asksPassword: Bool)` mit den Texten `body.sync.*` aus `de.ts`; `needs_password` und `unreadable` fragen nach dem Passwort.
    - `static func error(_ error: Error) -> String`: `error.body_*` aus `de.ts` (in `body_damaged` „auf diesem iPhone“ statt „auf diesem Rechner“), sonst `AccountTexts.error(_:account:)` bzw. `describe`.
  - `enum BodyInput`:
    - `static func kg(_ text: String) -> Parsed<Double?>` nach `parseKg` in `body-logic.ts`: Leerzeichen am Rand weg; leer → kein Wert; Ziffern, höchstens ein Komma oder Punkt, höchstens eine Nachkommastelle; sonst ungültig.
    - `static func loadGrams(_ text: String) -> Parsed<UInt32?>`: `kg` × 1000, gerundet; leer → `nil`.
    - `static func whole(_ text: String) -> Parsed<Int32?>` für Geburtsjahr; `static func cm(_ text: String) -> Parsed<Double?>` (ganze Zahl).
    - `static func kgText(_ kg: Double) -> String` („64,0“ → „64“, „64,5“ → „64,5“; Komma) und `static func loadText(_ grams: UInt32?) -> String` (`nil` und 0 → „“).
    - `static func todayStartMs(_ now: Date, calendar: Calendar) -> Int64`: Beginn des lokalen Tages.
  - `struct LoadPresets { init(defaults: UserDefaults = .standard); func grams(for activity: String) -> UInt32?; func remember(_ grams: UInt32?, for activity: String) }`: Schlüssel `energy.load.<activity>`; `nil` oder 0 löscht den Eintrag.
  - `TourFacts.rows(_:)`: nach „Höchster Punkt“ die Zeile `("Energie", main)` und, wenn es sie gibt, eine Zeile `("", sub)`; keine Zeile, wenn `line` `nil` liefert. Das Zusatzgewicht ist keine Zeile von `TourFacts` (es ist ein Feld, Task 5).
  - `SyncTexts.unsynced`: mit `body == true` zusätzlich der Satz „Die Körperdaten auf diesem iPhone liegen nicht sicher lesbar am Server und gehen dabei verloren.“; er steht auch allein, wenn sonst nichts fehlt.

- [ ] **Step 1: Tests schreiben.** Die Fälle aus `apps/base/ui/tests/body-logic.test.mjs` für `energyLine`, `sectionEnergy`, `parseKg`, `loadGrams`, `kgText`, `syncLine` übernehmen (gleiche Eingaben, gleiche erwartete Texte), dazu: `number` mit 999, 1000, 1720, 12500; kein Text enthält „ca. 0“; `todayStartMs` in zwei Zeitzonen; `LoadPresets` mit einem eigenen `UserDefaults(suiteName:)` (merken, lesen, je Sportart getrennt, 0 löscht); `TourFacts` mit und ohne Energie; `SyncTexts.unsynced` mit `body` allein und zusammen mit Touren.
- [ ] **Step 2:** Die reinen Typen (`EnergyTexts` ohne `error`, `BodyInput`) mit ihren Fällen in einem Wegwerf-Ordner unter Linux laufen lassen, mit kleinen Stellvertretern für die FFI-Typen. Erwartet: zuerst rot, nach Step 3 grün. In den Bericht schreiben, was so lief und was nicht.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Parse.
- [ ] **Step 5: Commit** „Word the energy of a tour and read body data and extra load in Trail“.

### Task 4: Swift – Seite „Körperdaten“ und Zusatzgewicht beim Speichern

**Files:**
- Create: `ZeroGridTrail/Energy/BodyController.swift`, `ZeroGridTrail/Energy/BodyPage.swift`, `ZeroGridTrail/Energy/LoadField.swift`
- Modify: `ZeroGridTrail/Settings/BaseCode.swift` (`SettingsPage.body`), `Settings/SettingsScreen.swift` (Zeile und Ziel), die Stelle, an der die Controller entstehen (dort, wo `StatsController(core:)` gebaut wird), `Recording/RecordingController.swift`, `Recording/RecordingPanels.swift` (`SaveTrackPanel`)
- Test: `ZeroGridTrailTests/BodyControllerTests.swift`, ergänzt: `RecordingControllerTests.swift`

**Interfaces:**
- Consumes: Task 2 und 3.
- Produces:
  - `@MainActor final class BodyController: ObservableObject` mit `init(state:save:givePassword:changes:now:calendar:)` (Closures, `changes: AnyPublisher<Void, Never>`) und `convenience init(core: CoreApp, host: CoreHost)`. Veröffentlicht: `info: BodyInfo?`, `sex`, `birthYear`, `height`, `weight`, `bike` (Texte der Felder), `fieldError: (field: String, text: String)?`, `message: String?`, `saved: Bool`, `working: Bool`, `passwordError: String?`. Methoden: `load()`, `save()`, `givePassword(_:)`.
  - `struct BodyPage: View` (`init(body: BodyController)`), erreichbar über `SettingsPage.body`.
  - `struct LoadField: View` (`init(text: Binding<String>, error: String?, id: String)`): Zeile „Zusatzgewicht [ ] kg“ mit dem Hinweis „Rucksack, Taschen, Einkauf“, Dezimaltastatur.
  - `RecordingController`: `asksLoad: Bool` und `proposedLoad: String` für die beendete Aufzeichnung (aus `trackDetail(id).energy` beim Beenden; `proposedLoad` aus `LoadPresets` für `loadActivity`); `save(name: String, load: String)`.

Regeln der Seite „Körperdaten“:
- Zeile „Körperdaten“ in den Einstellungen, im ersten Block unter dem Konto (`settings-body`), immer sichtbar; als Wert „Noch nicht eingetragen“, solange `complete` falsch ist. Sie steht dort und nicht auf der Kontoseite, weil sie auch ohne Konto gilt (Entscheidung 1 unten).
- Kopf „nur für die Energieberechnung“; Felder Geschlecht (Auswahl „weiblich“, „männlich“, „keine Angabe“), Geburtsjahr, Größe (cm), Gewicht (kg), Radgewicht (kg, leer vorbelegt mit 14); Knopf „Speichern“; danach kurz „Gespeichert“. Kennungen `body-sex`, `body-birth-year`, `body-height`, `body-weight`, `body-bike`, `body-save`, `body-saved`, `body-error`, `body-sync`, `body-password-open`, `body-password`, `body-password-submit`, `body-password-error`.
- Ungültige Eingabe (`Parsed.invalid`) oder ein Fehler des Kerns: der Text unter dem Feld, die Eingabe bleibt stehen, nichts ist gespeichert.
- Was während eines Speicherns getippt wird, bleibt. Ein `changes`-Signal lädt nur neu, wenn seit dem letzten Laden nichts getippt wurde.
- Letzte Zeile: `EnergyTexts.sync`. Mit `asksPassword` der Knopf „Passwort eingeben“; er öffnet ein `SecureField` „Passwort des Kontos“ mit „Übernehmen“ und „Abbrechen“. Das Feld wird nach jedem Versuch geleert. „Passwort falsch“, „Server nicht erreichbar“ und die Wartezeit nach zu vielen Versuchen stehen unter dem Feld (Texte von `AccountTexts`).

Regeln des Speichern-Dialogs:
- `LoadField` (`save-track-load`) zwischen Distanz und Knöpfen, nur wenn `asksLoad`; vorbelegt mit `proposedLoad`. Die Tastatur lässt sich schließen, ohne dass sie „Speichern“ verdeckt (wie beim Namen).
- „Speichern“: zuerst das Gewicht lesen. Ungültig → Text unter dem Feld („Bitte eine Zahl in kg eingeben, zum Beispiel 3,5.“), nichts geschieht. Sonst Name wie bisher, dann `setTrackExtraLoad` (leer und 0 → `nil`, kein Aufruf nötig, wenn die Tour keins hat). Scheitert das: Meldung „Das Zusatzgewicht konnte nicht gespeichert werden: …“ bzw. der Bereichstext, der Dialog bleibt. Erst nach Erfolg `LoadPresets.remember` und Schließen.
- „Verwerfen“ merkt sich nichts.

- [ ] **Step 1: Tests schreiben**
  - `BodyControllerTests` (Attrappen als Closures): `loads_the_fields`, `saves_what_was_typed` (übergibt `todayStartMs` des lokalen Tages), `an_invalid_weight_is_not_sent`, `a_core_error_names_the_field_and_keeps_the_text` (Code `body_height`), `typing_survives_a_change_signal`, `a_change_signal_reloads_untouched_fields`, `a_wrong_password_keeps_the_data_and_clears_the_field`, `the_right_password_shows_ready`.
  - `RecordingControllerTests`: `asks_for_the_load_of_a_bike_tour` (mit Vorbelegung aus `LoadPresets`), `does_not_ask_for_a_longboard_tour`, `save_stores_the_load_and_remembers_it`, `an_empty_load_stores_nothing_and_clears_the_preset`, `a_failing_load_keeps_the_question` (Name bleibt gespeichert, `ended` bleibt, Vorbelegung unverändert), `an_invalid_load_stores_nothing`, `discard_remembers_nothing`.
- [ ] **Step 2:** Parse der Tests; laufen können sie erst auf dem Mac.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Parse. Jede benutzte Stelle der Schnittstelle gegen die Definitionen aus Task 2 lesen (Namen, Reihenfolge der Felder, Optionalität).
- [ ] **Step 5: Commit** „Enter body data in Trail and ask for the extra load when a recording is saved“.

### Task 5: Swift – Energie und Zusatzgewicht an der Tour

**Files:**
- Modify: `ZeroGridTrail/Recording/TracksList.swift` (`TracksController`), `Recording/TrackDetailView.swift`, die Stelle, an der `TracksController` seine Signale bekommt, `Stats/StatsController.swift` nur, falls dort das Ergebnis von `refreshTourValues` weitergereicht werden muss
- Test: ergänzt `ZeroGridTrailTests/TrackCountsTests.swift` oder neu `TourEnergyTests.swift`; `ZeroGridTrailUITests/EnergyUITests.swift` (neu)

**Interfaces:**
- Consumes: `TrackView.energy`, `setTrackExtraLoad`, `CoreHost.bodyChanged`, `ValuesRefreshInfo.upgraded`, `EnergyTexts`, `BodyInput`, `LoadField`, `SettingsPage.body`.
- Produces: `TracksController.loadText: String` (veröffentlicht, an das Feld gebunden), `loadError: String?`, `func commitLoad()`, `func energyChanged()` (liest die offene Tour neu), `var onWantsBody: (() -> Void)?`.

Regeln:
- Die Zeilen „Energie“ kommen aus `TourFacts.rows` (Task 3) und stehen damit in den Tourdaten. Solange die Punkte fehlen (`pointsMissing`), zeigt die Seite sie ebenfalls: Die Zahl braucht keine Punkte.
- Bei `no_body` ist die Zeile ein Knopf (`track-energy-body`), der die Einstellungen auf der Seite „Körperdaten“ öffnet (`sheet.settingsPath`, wie „open-connections“).
- Unter den Tourdaten `LoadField` (`track-load`), nur wenn `energy.asksLoad`. Gespeichert wird mit „Fertig“ der Tastatur und beim Verlassen des Felds, über eine eigene Warteschlange wie `setCountsInStats`; die Antwort des Kerns ersetzt `selected.energy`. Ungültig oder Fehler: Text unter dem Feld, Eingabe bleibt.
- `energyChanged()` läuft bei `bodyChanged` und nach einem Durchlauf von `refreshTourValues` mit `recomputed + upgraded + terrain > 0`. Es ersetzt `selected` über den vorhandenen Weg (`reloaded`), ohne die Karte neu zu zeichnen, wenn die Linien gleich sind, und lässt `loadText` stehen, solange das Feld den Fokus hat oder ein Speichern läuft. Reagiert Trail heute nach einem solchen Durchlauf gar nicht auf die Tourliste, kommt das hier dazu.
- Abschnitte: In `SectionRow` hängt an der Zahlenzeile „ · ca. 120 kcal“ (`EnergyTexts.section(energy.sections[index])`); Rasten und Abschnitte ohne Wert zeigen nichts. Fehlt der Eintrag (Liste kürzer als die Abschnitte), zeigt die Zeile nichts.
- Wechselt die Sportart eines Abschnitts oder der Tour, kommt die neue Energie mit der Antwort, die die Seite ohnehin neu liest.

- [ ] **Step 1: Tests schreiben**
  - Unit: `commit_stores_the_load_and_takes_the_answer`, `an_invalid_load_is_not_sent`, `a_refused_load_keeps_the_text_and_tells_the_range` (Code `body_extra_load` → „Das Zusatzgewicht muss zwischen 0 und 100 kg liegen.“), `a_body_change_rereads_the_open_tour`, `typing_survives_a_reread`, `another_tour_opened_meanwhile_gets_no_stale_answer`.
  - `EnergyUITests` (nach dem Muster von `TracksUITests` und `RecordingUITests`, mit deren Startargumenten und Beispieltour): Körperdaten eintragen → Tour öffnen → „Energie“ zeigt „ca.“ und „kcal“; Zusatzgewicht „10“ → die Zeile ändert sich; „abc“ → Hinweis, Zeile unverändert; Tour ohne Körperdaten → „Körperdaten fehlen“ führt zur Seite. Geschrieben, nicht gelaufen.
- [ ] **Step 2:** Parse der Tests.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** Parse; Stellen der Schnittstelle gegen Task 2 lesen.
- [ ] **Step 5: Commit** „Show the energy of a tour in Trail and let its extra load be changed“.

### Task 6: Abmelden warnt, Dokumentation

**Files:**
- Modify: `ZeroGridTrail/Account/AccountController.swift` nur, falls die Warnung dort gekürzt oder gefiltert wird (sonst reicht Task 3), `docs/TRAIL-IOS.md`, `docs/SERVER.md` (der Satz zur Grenze „noch nicht aktualisierte App“: Trail für iPhone kann es jetzt), `README.md` nur, falls es Trails Funktionen aufzählt (eine Zeile, das README bleibt kurz)
- Test: ergänzt `ZeroGridTrailTests/AccountTextsTests.swift` oder der Test der Abmeldefrage

- [ ] **Step 1: Test** `sign_out_question_warns_about_body_data`: `accountUnsynced` liefert nur `body == true` → die Frage vor dem Abmelden enthält den Satz aus Task 3; mit `body == false` und sonst nichts bleibt die Warnung leer.
- [ ] **Step 2: Umsetzen**, falls der Test nicht schon durch Task 3 hält.
- [ ] **Step 3: `docs/TRAIL-IOS.md`:** Abschnitt „Energie“: wo die Körperdaten stehen, was die Zustandszeile sagt und wann nach dem Passwort gefragt wird; die Frage nach dem Zusatzgewicht beim Speichern mit Vorbelegung je Sportart; die Zeilen an der Tour mit allen Zuständen; dass die Zahl eine Schätzung ist und wie sie zu lesen ist (netto, „gesamt“ mit Grundumsatz); Verweis auf `docs/ALGORITHMEN.md` Abschnitt 14 und `docs/SERVER.md`. Bekannte Grenzen: Statistik folgt (Meilenstein 3); Android folgt (Meilenstein 5); ein Android-Gerät mit altem Stand, das eine Tour ändert, lässt ihr Zusatzgewicht fallen.
- [ ] **Step 4:** Parse.
- [ ] **Step 5: Commit** „Warn about body data before signing out of Trail and describe the energy in the docs“.

### Task 7: Gesamtprüfung und Übergabe an den Mac

**Files:**
- Create: `docs/superpowers/plans/<Datum>-uebergabe-energieverbrauch-trail-mac.md` (Datum des Tages, an dem sie entsteht)

- [ ] **Step 1:** `cargo fmt --all --check`, Clippy, `cargo test --workspace`, `node --test apps/base/ui/tests/*.test.mjs`, `(cd apps/base/ui && pnpm build)`, Parse; Ergebnisse mit Zahlen in die Übergabe.
- [ ] **Step 2:** Jede Zeile von „Was auf keinen Fall passieren darf“ im Entwurf, die Trail berührt (Zeilen 1 bis 4), einem Test dieses Zweigs zuordnen; für die erste zusätzlich `grep` über die neuen Swift-Dateien nach `Logger`, `print(`, `os_log`, `NSLog`: kein Treffer, der einen Wert der Körperdaten, ein Gewicht oder eine Energie ausgibt. Lücken schließen.
- [ ] **Step 3: Übergabe schreiben** nach dem Vorbild `docs/superpowers/plans/2026-12-16-uebergabe-trail-praxisrunde.md`: zuerst `apps/trail/scripts/build-core.sh`, dann `apps/trail/scripts/test.sh`; der Swift-Code wurde unter Linux geschrieben und nie gebaut; die Schnittstelle hat sich geändert (Liste der neuen Namen aus Task 2); kein neues Schema, kein Ausrollen des Servers; **vor dem ersten Start auf dem iPhone mit echten Daten:** Die App hebt die Datenbank auf Schema 17 und rechnet jede Tour, deren Punkte auf dem iPhone liegen, einmal nach (läuft im Hintergrund, die App bleibt bedienbar); vorher alle Geräte abgleichen. Prüfliste für das iPhone:
  1. Erster Start nach dem Update: Die App öffnet, die Touren sind da, Distanz und Höhenmeter einer bekannten Tour sind unverändert.
  2. Einstellungen → „Körperdaten“: Die in Base eingetragenen Werte stehen nach einem Abgleich da. Zustandszeile lesen und notieren.
  3. War das iPhone per Code angemeldet: „Passwort nötig …“, „Passwort eingeben“, falsches Passwort („Passwort falsch“, Daten bleiben), richtiges Passwort („Verschlüsselt auf dem Server …“).
  4. Gewicht ändern, speichern, in Base nachsehen: derselbe Wert; eine alte Tour zeigt dieselbe Energie wie vorher.
  5. Ungültiges eintragen (Größe 30, Gewicht „abc“): Hinweis unter dem Feld, die Eingabe bleibt.
  6. Radtour aufzeichnen, beenden: Zeile „Zusatzgewicht“ ist da; „3,5“ eintragen, speichern. Die Tastatur verdeckt „Speichern“ nicht.
  7. Dieselbe Tour öffnen: „Energie ca. … kcal · … kJ“, darunter „zusätzlich zum Grundumsatz · gesamt ca. …“; Zusatzgewicht „3,5“.
  8. Zusatzgewicht an der Tour auf 10 ändern: Die Zahl steigt sofort. Leeren: der alte Wert ohne Last. „101“: Hinweis, Zahl unverändert.
  9. Nächste Radaufzeichnung: Das Feld ist mit 3,5 vorbelegt; eine Wanderung hat ihre eigene Vorbelegung (beim ersten Mal leer).
  10. Longboard aufzeichnen: keine Zeile „Zusatzgewicht“ im Dialog, keine Zeile „Energie“ an der Tour.
  11. Tour mit zwei Sportarten und Rast: je Abschnitt ein Wert, die Rast ohne; die Summe passt zur Hauptzahl.
  12. Dieselbe Tour in Base und auf dem iPhone: gleiche Zahl, gleiches Zusatzgewicht, nach Änderung auf einer Seite auch auf der anderen.
  13. Tour offen lassen, in Base das Radgewicht ändern, abgleichen: Die Zahl auf dem iPhone ändert sich ohne Neuöffnen.
  14. Übernommene Tour aus einer Nachricht: keine Energie, bis „zählt in der Statistik“ an ist.
  15. Abmelden, solange Körperdaten nicht am Server sind (Flugmodus, Gewicht ändern): Die Frage nennt die Körperdaten. Abbrechen.
  16. Mit `Console.app` während Schritt 4 bis 8: kein Eintrag von Trail nennt Gewicht, Größe, Jahr oder kcal.
  17. Android baut noch (falls unter Linux nicht geprüft).
- [ ] **Step 4:** Anhalten und dem Nutzer zeigen. Kein Push, kein PR, kein Merge ohne seine Freigabe; der Merge folgt dem Gerätetest.

## Entscheidungen in diesem Plan, zum Gegenlesen

1. „Körperdaten“ ist in Trail eine eigene Zeile in den Einstellungen statt eines Blocks auf der Kontoseite: Sie gelten auch ohne Konto, und die Kontoseite ist im abgemeldeten Zustand das Anmeldeformular.
2. Das Tourpaket (Übertragung von Trail an Base ohne Konto) trägt weiterhin kein Zusatzgewicht: Dasselbe Paket wird auch an andere Personen gegeben, und der Entwurf verbietet das Feld dort. Mit Konto reist es über den Abgleich.
3. Die Sportart der Vorbelegung kommt vom Kern (`load_activity`), damit Swift die Liste der Sportarten mit Modell nicht doppelt führt.
4. Leeres Feld und 0 heißen beide „kein Zusatzgewicht“ und löschen die Vorbelegung der Sportart.
5. Der Hinweis „Passwort nötig“ steht in Trail nur auf der Seite „Körperdaten“ (wie in Base auf der Kontoseite). Ob er sichtbarer werden muss, zeigt der Gebrauch.
6. Die Tour-Ansicht rechnet keine Bausteine mehr mit (Fund des Abschluss-Reviews, auf dem Telefon spürbar).
7. Nicht in diesem Meilenstein: Energie in der Statistik (3), Packlistengewicht (4), Android (5; dort muss der Rad-Zweig vorher auf Schema 17 und `SYNC_LEVEL` 7 gebracht werden).
