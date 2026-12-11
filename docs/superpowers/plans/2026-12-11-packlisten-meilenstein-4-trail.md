# Packlisten, Meilenstein 4: Trail – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Trail bekommt den fünften Reiter „Packen“: Ausrüstung und Module anlegen und ändern, die Packliste einer gespeicherten Route öffnen, umschalten, abhaken, streichen, ergänzen – alles, was Base kann, auch ohne Netz.

**Architecture:** `core-ffi` reicht die vorhandenen Funktionen von `core-app` (`pack.rs`, `pack_list.rs`) als flache Records an Swift durch und meldet abgeglichene Änderungen über einen neuen Rückruf. In Trail hält ein `PackController` den Stand und ordnet Schreibschritte; die Seiten zeigen nur, was der Kern liefert. Reine Swift-Teile (Texte, Eingaben) sind ohne Apple-Bibliotheken testbar. Gebaut und angesehen wird Trail erst am Mac: dieser Meilenstein endet mit einer Übergabe wie bei der Statistik (`docs/superpowers/plans/2026-12-10-uebergabe-statistik-trail-mac.md`).

**Tech Stack:** Rust (UniFFI-Proc-Makros in `crates/core-ffi`), Swift 5.9 / SwiftUI (iOS 16.4), XcodeGen (`apps/trail/project.yml`, Ordner werden ganz übernommen, neue Dateien müssen nirgends eingetragen werden), XCTest.

**Spec:** `docs/superpowers/specs/2026-12-11-packlisten-design.md`, Abschnitte „Was der Nutzer sieht“, „Wo es sitzt“ und „Was auf keinen Fall passieren darf“. Vorbild in Trail: die Statistik (`apps/trail/ZeroGridTrail/Stats/`, `crates/core-ffi/src/stats.rs`, Plan `docs/superpowers/plans/2026-12-10-statistik-meilenstein-2-trail.md`) und der Reiter „Routen“ (`Plan/RoutesList.swift`).

## Global Constraints

- Branch `feature/packlisten-4`; nach diesem Meilenstein anhalten und dem Nutzer zeigen, nicht pushen ohne Nachfrage.
- Lints des Workspace: kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` grün.
- Base, Sky und der Server ändern sich nicht (außer wo eine Kernänderung aus Aufgabe 1 Base mitbetrifft; dann laufen Bases Tests und Selbsttests weiter grün).
- Trail enthält keine Fachlogik: Reihenfolge, Zähler, Gewicht, „ohne …“, der Zustand jedes Kästchens und jede Prüfung einer Eingabe kommen aus dem Kern. Swift hält keine eigene Kopie, die es fortschreibt: jeder Schreibschritt liefert die neue Sicht.
- Texte fest auf Deutsch im Swift-Code, gesammelt in `PackTexts` (wie `StatsTexts`, `PlanTexts`); Code und Kommentare Englisch. Dieselben Wörter wie in Base (`apps/base/ui/src/i18n/de.ts`, Schlüssel `gear.*`, `pack.*`, `error.pack_*`): Kategorien, Sportarten, Dauer, „Rucksack … · gesamt …“, „ohne: …“, „{n} von {m} gepackt“, „von Hand“, „Haken zurücksetzen“, „Packliste entfernen“, „Ohne Bedingung ist das Modul in jeder Packliste dabei.“
- FFI wie sonst: Kennungen als `String`, Aufzählungen als snake_case-Text (die serde-Namen von `core-pack`), Fehler als `CoreError::Failed { code, message }` mit den Codes des Kerns (`pack_*`, `pack_list_unreadable`, `not_found`). Jede exportierte Funktion sagt im Kommentar, dass sie nicht auf dem Hauptthread gerufen wird.
- Farben, Abstände und Bausteine aus `Design/Tokens.swift` und `Design/Components.swift` (`ExpandableRow`, `ZGButtonStyle`, `SegmentedBar`, `tileBackground`); keine neuen Farben. Jedes bedienbare Element hat eine `accessibilityIdentifier` (Schema `pack-…`, `gear-…`, `module-…`).
- Je Konto: nach einem Kontowechsel zeigt keine Seite mehr etwas vom alten Konto, und eine späte Antwort für das alte Konto wird verworfen.
- Schreibschritte einer Packliste laufen nacheinander; gezeichnet wird nur die Antwort des zuletzt verlangten Schritts (wie `Steps` in Base, `apps/base/ui/src/gear-logic.ts`). Nach einem fehlgeschlagenen Schritt wird einmal neu gelesen.
- Unter Linux wird nichts für iOS gebaut. Was geprüft werden kann, wird geprüft und benannt; was nicht, steht in der Übergabe. Nie behaupten, eine Seite sei angesehen oder ein XCTest sei unter Xcode gelaufen.
- Der unversionierte Ordner `zerogrid-server` im Wurzelverzeichnis gehört nicht dazu: nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen.
- Commit-Nachrichten Englisch, am Ende die `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Schnelles Abhaken vieler Gegenstände am Telefon → kein Haken geht verloren, die Anzeige springt nicht zurück (Tests des Controllers, Aufgabe 4).
2. Eine Abgleichrunde ändert Ausrüstung, Module oder die offene Liste, während ein Formular offen ist oder getippt wird → nichts Getipptes geht verloren; ein Formular, dessen Eintrag woanders gelöscht wurde, schließt mit Hinweis (Aufgabe 4 und 5).
3. Die Route der offenen Packliste verschwindet (gelöscht, Abgleich, Kontowechsel) → die Seite schließt sich, kein Fehlerdialog in Schleife (Aufgabe 4).
4. Zwei Geräte beginnen ohne Netz eine Liste für dieselbe Route, eines entfernt seine wieder, bevor es sie gesendet hat → danach zeigen beide dasselbe (Aufgabe 1).
5. Konto ohne Module oder ohne Ausrüstung → der Reiter erklärt, was zuerst zu tun ist, und führt dorthin; nichts ist eine leere Seite (Aufgabe 5).
6. Unlesbare oder neuere Packliste → die Seite sagt es und bietet nur „Packliste entfernen“ (Aufgabe 4 und 5).
7. Gewichtseingabe mit Komma, Leerzeichen, „kg“ oder leer; Anzahl 0 oder 100 → dieselbe Regel und derselbe Text wie in Base, die Meldung steht am Feld (Aufgabe 3 und 5).

## File Structure

- `crates/core-ffi/src/pack.rs` (neu): Records und Exporte für Ausrüstung, Module, Packliste.
- `apps/trail/ZeroGridTrail/Pack/PackTexts.swift`: alle Texte und Formatierungen (rein).
- `apps/trail/ZeroGridTrail/Pack/PackInput.swift`: Lesen der Eingabefelder (rein).
- `apps/trail/ZeroGridTrail/Pack/PackController.swift`: Stand, Laden, Schreibschritte, Abgleich, Kontowechsel.
- `apps/trail/ZeroGridTrail/Pack/PackTab.swift`: der Reiter.
- `apps/trail/ZeroGridTrail/Pack/GearPages.swift`: Liste und Formular der Gegenstände.
- `apps/trail/ZeroGridTrail/Pack/ModulePages.swift`: Liste und Formular der Module.
- `apps/trail/ZeroGridTrail/Pack/PackListPage.swift`: die Packliste einer Route.
- Tests: `apps/trail/ZeroGridTrailTests/PackTextsTests.swift`, `PackInputTests.swift`, `PackControllerTests.swift`; `apps/trail/ZeroGridTrailUITests/PackUITests.swift`.

---

### Task 1: Kern – Übersicht der Listen und zwei Lücken des Abgleichs

**Files:**
- Modify: `crates/core-app/src/pack_list.rs`, `crates/core-app/src/sync/store.rs`, `crates/core-storage/src/pack_sync.rs`, `crates/core-storage/src/pack.rs`
- Test: `crates/core-app/tests/pack_list.rs`, `crates/core-app/tests/sync_pack.rs`, `crates/core-storage/tests/pack_sync.rs`

**Interfaces:**
- Produces:
  - `pub struct PackListSummary { pub route_id: Uuid, pub route_name: String, pub packed: u32, pub total: u32 }` (`Serialize`) und `App::pack_lists(&self) -> Result<Vec<PackListSummary>, AppError>`: die gespeicherten (lebenden) Listen des Kontos, deren Route lebt und einen Plan hat, nach dem Namen der Route (Sortierung wie `core_pack::sort_key`); `packed` und `total` wie in `PackList`. Eine unlesbare Liste steht mit `packed = 0, total = 0` in der Übersicht (sie lässt sich dann öffnen und entfernen). Schreibt nichts.
  - Abgleich, Lücke 1 (abgeleitete Kennung): Für eine gelöschte Zeile von `gear`, `pack_modules`, `pack_lists`, die nie am Server war (`server_rev = 0`), meldet `AppStore::state` `changed: false`. Zeigt der Server unter dieser Kennung einen lebenden Eintrag, wird er damit übernommen (die Zeile lebt wieder), statt für immer abzuweichen.
  - Abgleich, Lücke 2: Eine lebende Liste wird erst gesendet, wenn ihre Route am Server ist (`routes.server_rev > 0`); `SyncBacklog.entries` zählt wie gesendet wird, `Unsynced.lists` zählt sie weiter als nicht am Server.

- [ ] **Step 1: Tests schreiben:**
  - `pack_list.rs`: `the_overview_names_stored_lists_with_their_state` (zwei Routen mit Liste, eine ohne; Reihenfolge nach Name; Zähler stimmen mit `pack_list(route).list`), `the_overview_is_per_account`, `the_overview_writes_nothing`, `an_unreadable_list_is_in_the_overview`.
  - `sync_pack.rs`: `a_list_removed_before_it_was_sent_takes_the_other_devices_list` (Review Focus 4: `a` und `b` beginnen ohne Runde eine Liste zur selben Route, `b` sendet, `a` entfernt seine und gleicht ab → beide zeigen `b`s Liste, `sync_backlog().entries == 0`, weitere Runden senden nichts).
  - `pack_sync.rs` (Speicher): `a_list_waits_until_its_route_is_at_the_server`.
- [ ] **Step 2:** laufen lassen, erwartet: schlagen fehl.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-storage -p core-app` grün (die bestehenden Abgleich-Tests unverändert), clippy, fmt.
- [ ] **Step 5: Commit** „List the packing lists of an account and close two gaps of their synchronisation“.

### Task 2: Ausrüstung, Module und Packliste über die FFI-Grenze

**Files:**
- Create: `crates/core-ffi/src/pack.rs`
- Modify: `crates/core-ffi/src/lib.rs` (`mod pack`, `pub use`, `CoreListener`), `crates/core-ffi/src/sync.rs` (`UnsyncedInfo`), `crates/core-ffi/Cargo.toml` (`core-pack`), alle Rust-Implementierungen von `CoreListener` in `crates/core-ffi` (Tests)
- Test: `crates/core-ffi/tests/pack.rs`

**Interfaces:**
- Consumes: `App::pack_overview`, `add_gear|update_gear|delete_gear`, `add_module|update_module|delete_module`, `pack_list`, `pack_lists`, `set_pack_length|set_pack_sport|set_pack_module|set_pack_checked`, `reset_pack_checks`, `remove_pack_item|restore_pack_item|add_pack_item`, `delete_pack_list`; `AppListener::on_sync_pack`.
- Produces (Swift sieht die Namen in camelCase):
  - Records, Feld für Feld wie die Sichten des Kerns, `Uuid` als `String`, Aufzählungen als Text:
    - `PackWeight { total_g: u64, pack_g: u64, missing: Vec<String>, gear_count: u32 }`
    - `PackGear { id, name, category: String, weight_g: Option<u32>, worn: bool, modules: u32 }`
    - `PackGearInput { name, category: String, weight_g: Option<u32>, worn: bool }`
    - `PackModuleItem { gear: String, count: u32 }`
    - `PackModule { id, name, sports: Vec<String>, duration: String, min_ele_m: Option<u32>, manual_only: bool, items: Vec<PackModuleItem>, weight: PackWeight }`
    - `PackModuleInput { name, sports: Vec<String>, duration: String, min_ele_m: Option<u32>, manual_only: bool, items: Vec<PackModuleItem> }`
    - `PackOverviewInfo { gear: Vec<PackGear>, modules: Vec<PackModule> }`
    - `PackSportState { sport: String, on: bool, from_route: bool }`, `PackModuleState { id, name, on, automatic, manual_only }`, `PackItem { id, name, weight_g: Option<u32>, worn, count: u32, checked, sources: Vec<String>, by_hand }`, `PackGroup { category: String, items: Vec<PackItem> }`, `PackRemoved { id, name }`
    - `PackListInfo { route_id, route_name, exists: bool, has_modules: bool, length: String, sports: Vec<PackSportState>, modules: Vec<PackModuleState>, groups: Vec<PackGroup>, removed: Vec<PackRemoved>, weight: PackWeight, packed: u32, total: u32 }`
    - `PackListSummaryInfo { route_id, route_name, packed: u32, total: u32 }`
  - Exporte an `CoreApp` (alle `Result<_, CoreError>`): `pack_overview() -> PackOverviewInfo`; `pack_add_gear(input) -> String`; `pack_update_gear(id, input)`; `pack_delete_gear(id)`; `pack_add_module(input) -> String`; `pack_update_module(id, input)`; `pack_delete_module(id)`; `pack_lists() -> Vec<PackListSummaryInfo>`; `pack_list(route) -> PackListInfo`; `pack_set_length(route, length)`, `pack_set_sport(route, sport, on)`, `pack_set_module(route, module, on)`, `pack_set_checked(route, gear, checked)`, `pack_reset_checks(route)`, `pack_remove_item(route, gear)`, `pack_restore_item(route, gear)`, `pack_add_item(route, gear, count)`, `pack_delete_list(route)` – jeweils `-> PackListInfo`. Die `add_*`-Funktionen geben die neue Kennung zurück, `update_*` und `delete_*` nichts; Swift liest danach `pack_overview`.
  - Unbekannter Text für Kategorie, Sportart, Dauer oder Länge: `CoreError::Failed { code: "pack_unknown_value", .. }`; ungültige Kennung: wie die vorhandenen Helfer (`route_id`).
  - `CoreListener::on_pack_changed()` (neu, ohne Inhalt), gerufen aus `AppListener::on_sync_pack`.
  - `UnsyncedInfo` bekommt `lists: u64` (der Kommentar „shown by Trail from milestone 4“ entfällt).

- [ ] **Step 1: Tests schreiben** (`tests/pack.rs`, Aufbau wie `tests/stats.rs`): `gear_and_modules_cross_the_boundary` (anlegen, ändern, löschen; Übersicht mit Zählern und Gewicht), `a_list_crosses_the_boundary_with_every_step` (Route mit Profil `manual`, jeder der neun Schreibschritte, die Antwort ist die neue Sicht), `lists_are_summarised`, `input_errors_keep_their_codes` (`pack_name_empty`, `pack_weight`, `pack_count`), `unknown_words_are_refused` (`pack_unknown_value`, nichts geschrieben), `an_unknown_route_is_not_found`, `the_listener_hears_of_synced_pack_entries` (zwei Kerne gegen den Testserver wie in `src/account.rs`-Tests).
- [ ] **Step 2:** laufen lassen, erwartet: schlagen fehl.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-ffi` grün; die Swift-Anbindung unter Linux erzeugen (`uniffi-bindgen` des Crates, Feature `bindgen`), wie die Übergabe der Statistik es beschreibt (`docs/superpowers/plans/2026-12-10-uebergabe-statistik-trail-mac.md`), in einen Ordner außerhalb des Repos, und den Pfad im Bericht nennen (Aufgabe 3–5 prüfen dagegen). clippy, fmt.
- [ ] **Step 5: Commit** „Expose gear, packing modules and packing lists to the mobile apps“.

### Task 3: Texte und Eingaben in Swift (rein)

**Files:**
- Create: `apps/trail/ZeroGridTrail/Pack/PackTexts.swift`, `apps/trail/ZeroGridTrail/Pack/PackInput.swift`
- Test: `apps/trail/ZeroGridTrailTests/PackTextsTests.swift`, `apps/trail/ZeroGridTrailTests/PackInputTests.swift`

**Interfaces:**
- Consumes: die erzeugten Typen aus Aufgabe 2 (`PackWeight`, `PackModule`, `PackItem`, …); `Plan/Format.swift` für Zahlen, falls passend.
- Produces:
  - `enum PackTexts`: `static let categories: [(id: String, name: String)]` (die neun Kategorien in der Reihenfolge von Base), `sports` (sechs), `durations` (drei Bedingungen), `lengths` (drei), `category(_:)`, `sport(_:)`; `weight(_ grams: UInt64) -> String` („310 g“, „1,2 kg“ wie `weight()` in `apps/base/ui/src/gear-logic.ts`), `itemWeight(_ item: PackItem) -> String` (Gewicht mal Anzahl, „–“ ohne Gewicht), `title(_ item: PackItem) -> String` („2 × Schlauch“), `sources(_ item: PackItem) -> String` (Quellen, dazu „von Hand“), `summary(_ weight: PackWeight) -> String` („Rucksack 7,4 kg · gesamt 9,1 kg“, bei gleichen Werten nur eines, wie Base), `missing(_ weight: PackWeight) -> String?` („ohne: a, b und 5 weitere“, höchstens drei Namen), `progress(packed:total:) -> String`, `conditions(_ module: PackModule) -> String` (wie `conditionParts` in Base: „immer“, „nur von Hand“, Sportarten, „Mehrtagestour“, „mit Zelt“, „ab 2000 m“), `error(_ error: Error) -> String` und `fieldError(_ error: Error) -> (field: PackField, text: String)?` für die Codes `pack_name_empty`, `pack_name_long`, `pack_weight`, `pack_count`, `pack_elevation`, `pack_too_many` mit den Texten von Base; die Rückfragen („Alle {n} Haken entfernen?“, „Packliste entfernen?“, Löschen eines Gegenstands in n Modulen) und die Hinweise („… auf einem anderen Gerät gelöscht.“).
  - `enum PackInput`: `grams(_ text: String) -> Parsed<UInt32?>` und `whole(_ text: String) -> Parsed<UInt32?>` mit `enum Parsed<T> { case value(T), invalid }`: leer → `nil`; nur Ziffern (nach Trimmen) → Zahl; alles andere ungültig – dieselbe Regel wie `parseGrams`/`parseWhole` in Base. Den Bereich prüft der Kern.

- [ ] **Step 1: Tests schreiben** mit festen Erwartungen, die Zahlenfälle aus `apps/base/ui/tests/gear-logic.test.mjs` übernommen (Gewichte, „ohne …“ mit 0, 3 und 8 Namen, Bedingungen in fester Reihenfolge, Eingaben „“, „ 310 “, „1,2“, „1 kg“, „-5“).
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen unter Linux:** die beiden Dateien und ihre Tests in einer Wegwerf-Umgebung außerhalb des Repos mit dem installierten Swift (`~/.local/share/swiftly/bin/swift`) und XCTest laufen lassen, gegen die erzeugte Anbindung typgeprüft (Vorgehen der Statistik-Übergabe). Formatiert Apples `NumberFormatter` anders als die Linux-Bibliothek, steht das im Bericht, nicht ein angepasster Test.
- [ ] **Step 4: Commit** „Texts and input rules of the packing pages in Trail“.

### Task 4: PackController

**Files:**
- Create: `apps/trail/ZeroGridTrail/Pack/PackController.swift`
- Test: `apps/trail/ZeroGridTrailTests/PackControllerTests.swift`

**Interfaces:**
- Consumes: die Exporte aus Aufgabe 2, über Closures eingespritzt wie in `Stats/StatsController.swift` (`init(calls: PackCalls, …)` und `convenience init(core: CoreApp)`).
- Produces: `@MainActor final class PackController: ObservableObject` mit
  - `@Published private(set) var overview: PackOverviewInfo?`, `lists: [PackListSummaryInfo]`, `list: PackListInfo?` (die offene Liste), `openRoute: (id: String, name: String)?`, `unreadable: Bool`, `loading: Bool`, `message: String?` (Fehler und Hinweise der Seiten), `closed: PackClosed?` (warum sich die Seite der Liste geschlossen hat; die Sicht schließt sie dann).
  - Lesen: `appeared()`, `disappeared()`, `refresh()` (Übersicht und Listen), `open(route:name:)`, `closeList()`.
  - Schreiben der Ausrüstung: `save(gear: PackGearInput, id: String?) async -> PackSaved` und `save(module:id:)`, `deleteGear(_:)`, `deleteModule(_:)`; `PackSaved` ist `.done(id)`, `.field(PackField, String)` (Eingabefehler des Kerns, das Formular zeigt ihn am Feld), `.failed` (Meldung steht in `message`), `.gone` (Eintrag woanders gelöscht).
  - Schreiben der Liste: `setLength`, `setSport`, `setModule`, `setChecked`, `resetChecks`, `removeItem`, `restoreItem`, `addItem(gear:count:) async -> PackSaved`, `deleteList`. Jeder Schritt geht durch eine Warteschlange: nacheinander, nur die Antwort des zuletzt verlangten wird `list`; nach einem Fehler einmal neu lesen; `not_found` beim Schreiben liest still neu, `not_found` beim Lesen schließt die Seite (`closed = .routeGone`); `pack_list_unreadable` setzt `unreadable`.
  - Abgleich und Konto: `packChanged()` (aus `on_pack_changed`), `routesChanged(_ ids: [String])` (liest neu, wenn die offene Route dabei ist oder die Übersicht offen ist), `settled()`, `reset()` (Kontowechsel: alles leer, offene Liste zu, späte Antworten verworfen).
- Die Aufrufe des Kerns laufen nie auf dem Hauptthread (`Task.detached` oder eine serielle Queue wie in `PlanController`).

- [ ] **Step 1: Tests schreiben** (Ersatz-Closures, keine echte Anbindung): Reihenfolge und Verwerfen bei zehn schnellen `setChecked`; ein gelungener Schritt gefolgt von einem gescheiterten zeigt am Ende den neu gelesenen Stand; `not_found` beim Schreiben vs. beim Lesen; `pack_list_unreadable`; `reset()` verwirft eine späte Antwort und leert alles; `packChanged()` liest die Übersicht neu, die offene Liste nur, wenn sie offen ist; Eingabefehler kommen als `.field` zurück und setzen keine `message`; `addItem` mit abgelehnter Anzahl; `open` einer zweiten Route verwirft Antworten der ersten.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen unter Linux** wie in Aufgabe 3 (XCTest von Linux, Ersatz für `Combine`/`ObservableObject`, soweit die Statistik-Übergabe das beschreibt); dazu die Probe, dass jeder Test scheitert, wenn seine Regel ausgebaut wird (im Bericht nennen).
- [ ] **Step 4: Commit** „Hold and order the packing state of Trail in a controller“.

### Task 5: Der Reiter „Packen“ und seine Seiten

**Files:**
- Create: `apps/trail/ZeroGridTrail/Pack/PackTab.swift`, `GearPages.swift`, `ModulePages.swift`, `PackListPage.swift`; `apps/trail/ZeroGridTrailUITests/PackUITests.swift`
- Modify: `apps/trail/ZeroGridTrail/Sheet/SheetModel.swift` (`SheetTab.pack`, Titel „Packen“, Reihenfolge Routen, Touren, Karten, Packen, Einstellungen), `Sheet/SheetTabs.swift`, `Sheet/TrailSheet.swift`, `Map/MapScreen.swift`, `ZeroGridTrailApp.swift` (Controller anlegen, durchreichen, an `sync.onSettled`, `sync.onRoutesChanged`, `account.onChanged` hängen), `Core/CoreHost.swift` (`onPackChanged` des Listeners als `PassthroughSubject`), `Sync/SyncController.swift` (`onPackChanged`; `SyncTexts.unsynced` nennt Gegenstände, Module und Packlisten), `Account/AccountController.swift` (die Frage zur Übernahme nennt Gegenstände und Module: die zwei bisher ignorierten Stellen des `ClaimNeeded`-Musters), `Plan/RoutesList.swift` (Aktion „Packliste“ an der Zeile einer Route, Kennung `route-pack-N`), `ZeroGridTrailUITests/SheetHelpers.swift` (Kommentar der Reiter)

**Interfaces:**
- Consumes: `PackController`, `PackTexts`, `PackInput`.
- Produces (Kennungen sind fest, die UI-Tests suchen sie):
  - **Reiter `PackTab`** (`List`): Abschnitt „Packlisten“ mit einer Zeile je `PackListSummaryInfo` (Name der Route, rechts „3 von 28“; `pack-list-N`), leer: „Noch keine Packliste. Öffne eine über „Packliste“ an einer Route im Reiter Routen.“ Darunter die Zugänge „Ausrüstung“ (`pack-open-gear`, rechts die Zahl der Gegenstände) und „Module“ (`pack-open-modules`). Ziehen zum Neuladen (`.refreshable`).
  - **Ausrüstung** (Seite als Sheet mit `NavigationStack`, „Fertig“): nach Kategorien, je Zeile Name, Gewicht bzw. „–“, „am Körper“, „in n Modulen“; `gear-add`, `gear-row-N`; Formular (Sheet): Name `gear-name`, Kategorie `gear-category` (Picker, merkt die letzte Wahl), Gewicht in Gramm `gear-weight` (Zifferntastatur), „trage ich am Körper“ `gear-worn`, „Speichern“ `gear-save`, bei vorhandenem Eintrag „Löschen“ `gear-delete` mit Rückfrage (nennt die Zahl der Module). Fehler des Kerns stehen unter dem betroffenen Feld (`gear-error`).
  - **Module**: Liste mit Name, Bedingungen (`PackTexts.conditions`), „n Gegenstände · Gewicht“, „ohne: …“; `module-add` (gesperrt ohne Ausrüstung, mit Hinweis), `module-row-N`; Formular: Name `module-name`, Sportarten `module-sport-<sport>`, Dauer `module-duration`, „ab … m“ `module-ele`, „nur von Hand anhaken“ `module-manual` (sperrt die drei davor), der Hinweis „Ohne Bedingung ist das Modul in jeder Packliste dabei.“ `module-always`, die Ausrüstung nach Kategorien zum Anhaken mit Anzahl (`module-pick-<gear id>`, `module-count-<gear id>`), `module-save`, `module-delete`.
  - **Packliste** (`PackListPage`, Sheet mit `NavigationStack`, Titel = Name der Route, „Fertig“): Sport (`pack-sport-<sport>`, die der Route gekennzeichnet), Dauer (`pack-length`), Module (`pack-module-<id>`), Zeile mit Gewicht (`pack-weight`), „ohne …“ (`pack-missing`), Stand (`pack-progress`) und „Haken zurücksetzen“ (`pack-reset`, Rückfrage); die Gegenstände nach Kategorien, je Zeile Kästchen, Titel, Quellen, Gewicht (`pack-item-<gear id>`, Tippen auf die Zeile hakt ab; Wischen: „Streichen“); „Gegenstand hinzufügen“ (`pack-add`) öffnet die Auswahl (Anzahl `pack-add-count`, Ausrüstung ohne die schon gelisteten `pack-add-<gear id>`, „Neuen Gegenstand anlegen“ `pack-add-new` mit dem Formular der Ausrüstung); „Gestrichene zeigen (n)“ (`pack-removed-toggle`) mit „Zurückholen“ (`pack-restore-<gear id>`); „Packliste entfernen“ (`pack-delete`, Rückfrage, nur wenn die Liste gespeichert ist). Ohne Module: der Hinweis in zwei Sätzen und „Zur Ausrüstung“ (`pack-to-gear`). Unlesbar: nur der Hinweis und „Packliste entfernen“.
  - Öffnen: aus dem Reiter (Zeile) und aus „Routen“ (Aktion „Packliste“ in der aufgeklappten Zeile, neben „Laden“). `closed` des Controllers schließt die Seite; ein Hinweis („Die Route gibt es nicht mehr.“) nur, wenn sie nicht durch den Nutzer selbst verschwand.
  - Meldungen der Seiten (`message`) stehen als Zeile oben auf der jeweiligen Seite (`pack-message`), nicht über der Karte: die Karte ist von den Seiten verdeckt.

- [ ] **Step 1: UI-Tests schreiben** (`PackUITests.swift`, Aufbau und Helfer wie `StatsUITests.swift`): Reiter öffnen; Gegenstand anlegen (auch mit ungültigem Gewicht: Text am Feld), Modul anlegen; eine Route planen und speichern wie die vorhandenen UI-Tests der Routen, „Packliste“ öffnen, Sport anhaken, abhaken („1 von n gepackt“), streichen und zurückholen, hinzufügen, „Haken zurücksetzen“, „Packliste entfernen“; die Übersicht im Reiter zeigt den Stand.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen unter Linux:** `swiftc -parse` für jede Swift-Datei von Trail; per Suche, dass jede Kennung, die `PackUITests` sucht, in der App vorkommt und umgekehrt jede oben genannte Kennung gesetzt ist; die geänderten nicht-SwiftUI-Teile (`SheetTab`, Texte) soweit möglich typgeprüft. Im Bericht ehrlich trennen: was typgeprüft ist, was nur geparst.
- [ ] **Step 4: Commit** „Add the tab "Packen" to Trail“.

### Task 6: Doku, Übergabe an den Mac, Gesamtprüfung

**Files:**
- Create: `docs/superpowers/plans/2026-12-11-uebergabe-packlisten-trail-mac.md`
- Modify: `README.md` (Abschnitt iOS: fünf Reiter, „Packen“; Abschnitte Ausrüstung/Packliste: Trail zeigt sie jetzt), `PLAN.md` (Stand Packlisten: Meilenstein 4)

- [ ] **Step 1: Übergabe schreiben**, Aufbau wie `docs/superpowers/plans/2026-12-10-uebergabe-statistik-trail-mac.md`: was unter Linux geprüft wurde und was nicht (nach Dateien), die Schritte am Mac (`apps/trail/scripts/build-core.sh`, `xcodegen generate`, `apps/trail/scripts/test.sh`, zuerst `-only-testing:ZeroGridTrailTests/PackTextsTests` usw.), die erwarteten ersten Fehlerarten (Typfehler in den nie typgeprüften SwiftUI-Dateien), was auf dem iPhone von Hand anzusehen ist (Liste mit Punkten: fünf Reiter passen in die Leiste – „Einstellungen“ ist das längste Wort –, hell/dunkel, Tastatur über den Feldern, Wischen zum Streichen, Abgleich mit Base in beide Richtungen, Verhalten ohne Netz), und was bei einem Fehler zurückgemeldet werden soll. Keine echten Namen, Adressen oder Schlüssel.
- [ ] **Step 2: README und PLAN.md** nachziehen.
- [ ] **Step 3: Gesamtprüfung**, Ergebnisse wie ausgegeben in den Bericht: `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `node --test apps/base/ui/tests/*.test.mjs`; Bases Selbsttests `OUTDOOR_SELFTEST_PACK=1` und `OUTDOOR_SELFTEST_GEAR=1`; `swiftc -parse` über alle Swift-Dateien von Trail; die Linux-Läufe der reinen Swift-Tests und des Controllers.
- [ ] **Step 4: Commit** „Document the packing tab of Trail and hand it over to the Mac“.
