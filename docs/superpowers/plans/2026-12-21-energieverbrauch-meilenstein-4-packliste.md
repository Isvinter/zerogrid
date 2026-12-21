# Energieverbrauch, Meilenstein 4: Packlistengewicht im Speichern-Dialog – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ist beim Beenden einer Aufzeichnung in Trail eine gespeicherte Route mit Packliste geladen, zeigt „Track speichern?“ das Rucksackgewicht der Liste als feste Zeile mit Haken, das Feld „Zusatzgewicht“ nimmt nur den Rest, und gespeichert wird die Summe als Zusatzgewicht der Tour.

**Architecture:** Nur Trail (Swift). Der Kern bietet schon `loadedRouteId()` und `packList(route:)` (rechnet die Liste aus, schreibt beim Lesen nichts; `PackListInfo.weight.packG`, `.missing`, `.total`). Ein kleiner reiner Typ `PackLoad` hält Name und Gewicht und rechnet Summe und Texte; `RecordingController` liest ihn beim Beenden und speichert die Summe über das bestehende `setTrackExtraLoad`; `SaveTrackPanel` zeigt die Zeilen.

**Tech Stack:** Swift / SwiftUI (iOS 16.4), XCTest. Kein Rust.

**Spec:** `docs/superpowers/specs/2026-12-21-energieverbrauch-meilenstein-4-packliste-design.md` (ergänzt `2026-12-20-energieverbrauch-design.md`, Abschnitt „Packliste (Meilenstein 4)“)

## Global Constraints

- Branch `feature/energieverbrauch-packliste` ab `main` (df8fd1bf), Entwurf-Commit 6d5bdc49. Pushen, PR und Merge erst nach Mac-Bau und Gerätetest und nach Rückfrage beim Nutzer.
- Keine Änderung an `crates/`, `apps/base`, `apps/server`, `apps/sky`, `apps/trail-android`: Schema (17), `SYNC_LEVEL` (7), Abgleich und FFI bleiben. Am Ende ist `git diff --stat df8fd1bf..HEAD -- crates apps/base apps/server apps/sky apps/trail-android` leer.
- Es zählt die ganze Liste ohne „am Körper“ (`weight.packG`), nicht nur Abgehaktes. Maßgeblich ist die Route, die beim Beenden geladen ist.
- Gespeichert wird `packG` (wenn der Haken an ist) + eingetippte Gramm, ohne Zwischenrundung. Die Summe darf höchstens 100 000 g sein (`MAX_EXTRA_LOAD_G`).
- `LoadPresets` merkt nur den eingetippten Teil, nie die Summe. Der Haken wird nicht gemerkt, jeder Dialog beginnt mit „an“.
- Ohne geladene gespeicherte Route, ohne Gegenstände in der Liste (`total == 0`), bei einem Fehler beim Lesen oder wenn `asksLoad` falsch ist: keine Packlistenzeile, Dialog wie heute (auch der Untertitel „Rucksack, Taschen, Einkauf“).
- Texte Deutsch, wörtlich wie unten; Code, Kommentare und Commits Englisch. Jedes neue Element hat einen `accessibilityIdentifier`, keiner enthält einen Wert. Gewichte nie in Protokolle.
- Unter Linux ist für Swift nur Parse möglich: `find apps/trail -name '*.swift' -not -path '*/build/*' -print0 | xargs -0 swiftc -parse`, erwartet: keine Ausgabe. Reine Logik (`PackLoad`) darf zusätzlich in einem Wegwerf-Ordner im Scratchpad gegen Attrappen von `PackWeight`/`PackListInfo` laufen. Nie behaupten, ein XCTest sei gelaufen.
- Die unversionierte Datei `zerogrid-server` nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen.
- Commits enden mit `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. Zusatzgewicht-Vorgabe nach einer Tour mit Packliste: Beim nächsten Mal steht im Feld nur der eingetippte Teil (z. B. „14,8“), nicht „41,1“; mit leerem Feld wird die Vorgabe gelöscht, auch wenn die Liste etwas wiegt (Task 2).
2. Summe über 100 kg (z. B. 26,3 kg Liste + 80 kg) → Hinweis unter „Zusammen“, nichts gespeichert, Dialog bleibt; Haken aus → dieselbe Eingabe geht durch (Task 2).
3. Tour hatte schon ein Zusatzgewicht gleich der Summe (zweites „Speichern“ nach einem Fehler beim Umbenennen) → kein zweiter Aufruf; Summe 0 (Liste 0 kg, Feld leer) speichert „kein Zusatzgewicht“ (`nil`), nie 0 (Task 2).
4. Liste mit Teilen ohne Gewicht → Zeile zeigt das Gewicht der übrigen und darunter „ohne: …“ wie in der Packliste; alle ohne Gewicht → „0 kg“ mit Hinweis, Zeile bleibt (Task 1, 3).
5. Eingabe „abc“ im Feld bei geladener Liste → „Zusammen –“ in der Anzeige, beim Speichern der bekannte Hinweis „Bitte eine Zahl in kg eingeben, zum Beispiel 3,5.“, nichts gespeichert (Task 1, 2).

## File Structure

- Create `apps/trail/ZeroGridTrail/Energy/PackLoad.swift`: reiner Typ, Summe, Texte, Lesen aus dem Kern.
- Create `apps/trail/ZeroGridTrailTests/PackLoadTests.swift`.
- Modify `apps/trail/ZeroGridTrail/Recording/RecordingController.swift`: `packLoad` veröffentlichen, Summe speichern.
- Modify `apps/trail/ZeroGridTrailTests/RecordingControllerTests.swift`.
- Modify `apps/trail/ZeroGridTrail/Recording/RecordingPanels.swift` (`SaveTrackPanel`), `apps/trail/ZeroGridTrail/Energy/LoadField.swift` (Untertitel als Parameter).
- Modify `docs/TRAIL-IOS.md` (Abschnitt „Zusatzgewicht beim Speichern“, ab Zeile ~421).
- Create `docs/superpowers/plans/2026-12-21-uebergabe-energieverbrauch-packliste-mac.md`.

---

### Task 1: `PackLoad`, der reine Teil

**Files:**
- Create: `apps/trail/ZeroGridTrail/Energy/PackLoad.swift`
- Test: `apps/trail/ZeroGridTrailTests/PackLoadTests.swift`

**Interfaces:**
- Consumes: `PackListInfo`, `PackWeight` (UniFFI: `packG: UInt64`, `totalG: UInt64`, `missing: [String]`, `gearCount: UInt32`), `CoreApp.loadedRouteId() -> String?`, `CoreApp.packList(route: String) throws -> PackListInfo`, `BodyInput.loadGrams(_:) -> Parsed<UInt32?>`, `BodyInput.kgText(_:) -> String`, `PackTexts.missing(_: PackWeight) -> String?`.
- Produces:
  - `struct PackLoad: Equatable { let routeName: String; let weight: PackWeight }`
  - `static func from(_ info: PackListInfo) -> PackLoad?` – `nil` wenn `info.total == 0`.
  - `static func read(_ core: CoreApp) -> PackLoad?` – `loadedRouteId()`, dann `try? packList(route:)`, dann `from`; jeder Fehler → `nil`.
  - `var title: String` – `"Packliste „\(routeName)“"`.
  - `var weightText: String` – `kgText(packG/1000) + " kg"` („26,3 kg“, „0 kg“).
  - `var missingText: String?` – `PackTexts.missing(weight)`.
  - `func totalGrams(typed: UInt32?, counted: Bool) -> UInt64` – `(counted ? packG : 0) + (typed ?? 0)`.
  - `func totalText(typed: String, counted: Bool) -> String` – Feld nicht lesbar → `"–"`, sonst `kgText(total/1000) + " kg"`.

- [ ] **Step 1: Write the failing tests** in `PackLoadTests.swift` (Hilfsfunktion `info(total:packG:missing:)` baut ein `PackListInfo` mit Routenname „Herzogstand“, leeren Gruppen):
  - `testAListWithoutItemsGivesNothing`: `PackLoad.from(info(total: 0, packG: 0, missing: []))` ist `nil`.
  - `testTitleAndWeight`: bei `packG: 26_300` → `title == "Packliste „Herzogstand“"`, `weightText == "26,3 kg"`, `missingText == nil`.
  - `testAllWithoutWeightShowsZeroAndTheHint`: `total: 2, packG: 0, missing: ["Zelt", "Kocher"]` → nicht `nil`, `weightText == "0 kg"`, `missingText == "ohne: Zelt, Kocher"`.
  - `testTotalAddsTheTypedPart`: `packG: 26_300` → `totalGrams(typed: 14_800, counted: true) == 41_100`, `totalGrams(typed: nil, counted: true) == 26_300`, `totalGrams(typed: 14_800, counted: false) == 14_800`.
  - `testTotalText`: `totalText(typed: "14,8", counted: true) == "41,1 kg"`, `totalText(typed: "", counted: false) == "0 kg"`, `totalText(typed: "abc", counted: true) == "–"`.

- [ ] **Step 2: Parse** – Befehl aus den Global Constraints; erwartet: Fehler, weil `PackLoad` fehlt (unter Xcode: Test scheitert am fehlenden Typ).

- [ ] **Step 3: Implement `PackLoad` in `PackLoad.swift`** mit den Signaturen aus „Produces“.

- [ ] **Step 4: Check** – Parse ohne Ausgabe. Dazu Wegwerf-Lauf: `PackLoad.swift`, `BodyInput.swift` und die Funktion `PackTexts.missing` mit Attrappen von `PackWeight`/`PackListInfo`/`CoreApp` in einem Ordner im Scratchpad mit `swiftc` übersetzen und die fünf Prüfungen als `assert`/`precondition` laufen lassen; erwartet: läuft durch. Ordner danach löschen.

- [ ] **Step 5: Commit**

```bash
git add apps/trail/ZeroGridTrail/Energy/PackLoad.swift apps/trail/ZeroGridTrailTests/PackLoadTests.swift
git commit -m "Add the packing-list weight of the loaded route for Trail's save question"
```

### Task 2: `RecordingController` liest die Liste und speichert die Summe

**Files:**
- Modify: `apps/trail/ZeroGridTrail/Recording/RecordingController.swift` (Init, `askForLoad`, `save`, `forgetEnded`)
- Test: `apps/trail/ZeroGridTrailTests/RecordingControllerTests.swift`

**Interfaces:**
- Consumes: `PackLoad` (Task 1).
- Produces:
  - `init(core:location:changes:defaults:packLoad:)` mit neuem letzten Parameter `packLoad: (() -> PackLoad?)? = nil`; `nil` heißt `{ PackLoad.read(core) }`. Der Aufruf in `ZeroGridTrailApp.swift:185` bleibt unverändert.
  - `@Published private(set) var packLoad: PackLoad?` – gesetzt in `askForLoad`, nur wenn gefragt wird; sonst und in `forgetEnded` `nil`.
  - `func save(name: String, load: String, countPack: Bool = true)` – Standardwert hält alle bisherigen Aufrufe und Tests gültig.
  - Fehlertext bei Summe über 100 kg in `loadError`: `"Zusammen höchstens 100 kg."`

- [ ] **Step 1: Write the failing tests** (Controller mit `packLoad: { PackLoad(routeName: "Herzogstand", weight: PackWeight(totalG: 27_000, packG: 26_300, missing: [], gearCount: 5)) }`, Rad-Aufzeichnung über das vorhandene `recordWalk`):
  - `testOffersThePackListOfTheLoadedRoute`: nach dem Beenden `recording.packLoad?.routeName == "Herzogstand"`, `proposedLoad` wie bisher aus der Vorgabe (z. B. `presets.remember(14_800, for: "bike")` → `"14,8"`).
  - `testNoPackListWhenNotAskedForALoad`: Longboard → `packLoad == nil`, und der Lese-Block wurde nicht aufgerufen (Zähler im Block bleibt 0).
  - `testSaveStoresTheSumAndRemembersOnlyTheTypedPart`: `save(name: "", load: "14,8")` → `trackDetail(...).energy.extraLoadG == 41_100`, `presets.grams(for: "bike") == 14_800`.
  - `testWithoutThePackListOnlyTheTypedPartCounts`: `save(name: "", load: "14,8", countPack: false)` → `extraLoadG == 14_800`.
  - `testAnEmptyFieldStoresTheListAndClearsThePreset`: Vorgabe 3 500, `save(name: "", load: "")` → `extraLoadG == 26_300`, `presets.grams(for: "bike") == nil`.
  - `testASumOverTheLimitStoresNothing`: `load: "80"` → `loadError == "Zusammen höchstens 100 kg."`, `ended != nil`, `extraLoadG == nil`, Vorgabe unverändert; danach `save(..., load: "80", countPack: false)` → gespeichert 80 000.
  - `testAZeroSumStoresNoLoad`: Block liefert `packG: 0` (mit `missing`), `load: ""` → `extraLoadG == nil`.
  - `testAnInvalidFieldWithAListStoresNothing`: `load: "abc"` → `loadError == "Bitte eine Zahl in kg eingeben, zum Beispiel 3,5."`, nichts gespeichert.
  - `testSavingClearsThePackList`: nach erfolgreichem `save` ist `packLoad == nil`.

- [ ] **Step 2: Parse** – erwartet: Fehler (unbekannter Parameter `packLoad`).

- [ ] **Step 3: Implement**
  - `askForLoad`: wenn gefragt wird, `packLoad = readPackLoad()`; im `guard`-Zweig `packLoad = nil`. Gelesen wird einmal, synchron wie das `trackDetail` davor (die bestehenden Kernaufrufe in `stop` laufen ebenfalls im Hauptfaden; Abweichung vom Entwurf „im Hintergrund“, bewusst so).
  - `save`: `typed` = bisherige Auswertung von `load` (nur der eingetippte Teil, `0` → `nil`). Ist `packLoad` gesetzt: `total = packLoad.totalGrams(typed:counted: countPack)`; `total > 100_000` → `loadError = "Zusammen höchstens 100 kg."`, `return` vor dem Umbenennen. `grams` für den Kern = `total == 0 ? nil : UInt32(total)`. Ohne `packLoad`: wie heute. `LoadPresets.remember(typed, ...)` statt `grams`. Vergleich mit `endedLoad` gegen die Summe.

- [ ] **Step 4: Check** – Parse ohne Ausgabe; die bisherigen Tests in `RecordingControllerTests` bleiben unverändert gültig (Standardwert von `countPack`, Block der Tests ohne Packliste: Sandbox hat keine geladene Route → `nil`).

- [ ] **Step 5: Commit**

```bash
git add apps/trail/ZeroGridTrail/Recording/RecordingController.swift apps/trail/ZeroGridTrailTests/RecordingControllerTests.swift
git commit -m "Store the packing list's weight with the typed extra load when a recording ends"
```

### Task 3: Die Zeilen im Dialog „Track speichern?“

**Files:**
- Modify: `apps/trail/ZeroGridTrail/Energy/LoadField.swift` (Untertitel als Parameter)
- Modify: `apps/trail/ZeroGridTrail/Recording/RecordingPanels.swift` (`SaveTrackPanel`)

**Interfaces:**
- Consumes: `RecordingController.packLoad`, `save(name:load:countPack:)`, `PackLoad.title/weightText/missingText/totalText` (Task 1, 2).
- Produces: `LoadField.init(text:error:id:hint: String = "Rucksack, Taschen, Einkauf", onTyping:)`; der Aufruf in `TrackDetailView.swift:53` bleibt unverändert.

Aussehen (aus dem Entwurf):

```
Packliste „Herzogstand“        26,3 kg  [✓]
  ohne: Zelt, Kocher
Zusatzgewicht            [ 14,8 ] kg
  zusätzlich zur Packliste
─────────────────────────────────────
Zusammen                       41,1 kg
  Zusammen höchstens 100 kg.
```

- [ ] **Step 1: `LoadField`** bekommt `hint` und zeigt ihn statt des festen Untertitels.
- [ ] **Step 2: `SaveTrackPanel`**: `@State private var countPack = true`. Wenn `recording.asksLoad`, `let pack = recording.packLoad`:
  - mit `pack`: Zeile `title` / `weightText` / `Toggle` (`.labelsHidden()`, `accessibilityLabel("Packliste mitzählen")`), darunter `missingText` in `.footnote` gedämpft; dann `LoadField(text: $load, error: nil, id: "save-track-load", hint: "zusätzlich zur Packliste")`; dann `Divider`, Zeile „Zusammen“ / `pack.totalText(typed: load, counted: countPack)` (`.monospacedDigit()`), darunter `recording.loadError` in `ZG.Color.danger` (`.footnote`).
  - ohne `pack`: wie heute.
  - „Speichern“ ruft `recording.save(name: name, load: load, countPack: countPack)`.
  - Bezeichner: `save-track-pack`, `save-track-pack-weight`, `save-track-pack-toggle`, `save-track-pack-missing`, `save-track-total`, `save-track-total-error`. Gewichte nur in `ZG`-Bausteinen und Abständen aus `Design/`.
- [ ] **Step 3: Check** – Parse ohne Ausgabe; `grep -n 'LoadField(' apps/trail/ZeroGridTrail -r` zeigt beide Aufrufe übersetzbar.
- [ ] **Step 4: Commit**

```bash
git add apps/trail/ZeroGridTrail/Energy/LoadField.swift apps/trail/ZeroGridTrail/Recording/RecordingPanels.swift
git commit -m "Show the packing list and the sum in Trail's save question"
```

### Task 4: Doku und Übergabe an den Mac

**Files:**
- Modify: `docs/TRAIL-IOS.md` (Abschnitt „Zusatzgewicht beim Speichern“)
- Create: `docs/superpowers/plans/2026-12-21-uebergabe-energieverbrauch-packliste-mac.md`

- [ ] **Step 1: `TRAIL-IOS.md`** um einen Absatz ergänzen: Ist eine gespeicherte Route mit Packliste geladen, steht ihr Rucksackgewicht (ganze Liste, ohne „am Körper“) als eigene Zeile mit Haken im Dialog; das Feld nimmt nur den Rest, „Zusammen“ wird gespeichert; gemerkt wird nur der eingetippte Teil; später an der Tour steht nur die Summe; höchstens 100 kg zusammen.
- [ ] **Step 2: Übergabe** nach dem Muster von `2026-12-21-uebergabe-energieverbrauch-statistik-mac.md`: kein Kernumbau (nur `scripts/test.sh`, kein `build-core.sh` nötig, schadet nicht), Tabelle „Geprüft unter Linux“ mit echten Ergebnissen, Liste der Dateien, dann iPhone-Prüfliste:
  1. Route mit Packliste laden, Rad aufzeichnen, beenden → Zeile mit Name und Gewicht wie auf der Packlistenseite, Haken an, Feld mit der letzten Vorgabe.
  2. „14,8“ tippen → „Zusammen“ läuft beim Tippen mit; speichern → an der Tour steht die Summe, Energie passt.
  3. Nächste Aufzeichnung → Feld zeigt „14,8“, nicht die Summe.
  4. Haken aus, speichern → nur das Getippte an der Tour.
  5. Summe über 100 kg → Hinweis unter „Zusammen“, nichts gespeichert; Haken aus → geht.
  6. Liste mit Teilen ohne Gewicht → „ohne: …“ unter der Zeile.
  7. Ohne geladene Route → Dialog wie vorher, Untertitel „Rucksack, Taschen, Einkauf“.
  8. Longboard mit geladener Route → keine Frage, keine Zeile.
  9. VoiceOver auf dem Haken liest „Packliste mitzählen“ (wenn eingerichtet).
  10. Bestehende `EnergyUITests` grün.
  Ergebnis in `2026-12-21-ergebnis-energieverbrauch-packliste-mac.md`.
- [ ] **Step 3: Endprüfung** – Parse ohne Ausgabe; `git diff --stat df8fd1bf..HEAD -- crates apps/base apps/server apps/sky apps/trail-android` leer; `git status` zeigt `zerogrid-server` weiter unversioniert.
- [ ] **Step 4: Commit**

```bash
git add docs/TRAIL-IOS.md docs/superpowers/plans/2026-12-21-uebergabe-energieverbrauch-packliste-mac.md
git commit -m "Describe the packing-list weight in Trail and hand it over to the Mac"
```
