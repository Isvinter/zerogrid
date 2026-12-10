# Übergabe Statistik, Meilenstein 2 (Trail) an den Mac

Stand: 2026-12-10 · Branch `feature/statistik-trail` (von `main`) · Plan
`docs/superpowers/plans/2026-12-10-statistik-meilenstein-2-trail.md` · Entwurf
`docs/superpowers/specs/2026-12-10-statistik-design.md`

Meilenstein 2 ist erst fertig, wenn Trail auf dem Mac gebaut ist, seine Tests laufen und die
Prüfliste unten am iPhone durch ist. Gemerged wird erst danach.

**Wichtig: Der Swift-Code von Trail wurde unter Linux geschrieben und nie gebaut.** Kein
Swift-Test lief in Xcode, nichts davon wurde je gestartet. Übersetzungsfehler sind zu erwarten:
beheben und jede Korrektur notieren (Datei, Zeile, was geändert wurde). **Der Rust-Kern hat sich
geändert** (neu sind `tour_statistics` und `refresh_tour_values`), und die Swift-Anbindung dazu
entsteht erst auf dem Mac. Deshalb zuerst `apps/trail/scripts/build-core.sh`, danach
`apps/trail/scripts/test.sh`.

## Vorbereitung

- **Das ist der erste Trail-Build seit Meilenstein 1 der Statistik.** Beim ersten Start hebt die
  App die Datenbank des iPhones auf **Schema 13** (Meilenstein 1 hat es mit der Statistik in
  Base eingeführt). **Ein älteres Trail kann sie danach nicht mehr öffnen.** Ein Zurück auf einen
  Build von vor Meilenstein 1 geht also nicht; der Stand von `main` nach Meilenstein 1 ist die
  Grundlage.
- Ein Sichern in Base vorher ist nicht nötig: Dieser Meilenstein bringt kein neues Schema, nur
  das aus Meilenstein 1.
- **Nur Trail und der Kern ändern sich.** Server, Base und Sky bleiben, wie sie auf `main` sind.
- Das Repository ist öffentlich: in Fehlerberichten keine echten Namen, Adressen oder Schlüssel;
  als Beispielnamen `alex` und `kim`.

## Was unter Linux geprüft wurde und was nicht

**Geprüft (Linux):**

- **Der Kern:** `cargo fmt`, `cargo clippy` und `cargo test` für den ganzen Workspace, dazu die
  Tests der neuen Funktionen in `crates/core-ffi` (`tour_statistics`, `refresh_tour_values`).
- **Die reine Rechnung in Swift** (`Stats/StatsPeriods.swift`, `Stats/StatsTexts.swift`, die
  zwei neuen Funktionen in `Plan/Format.swift`): Die echten Testdateien liefen in einer
  Wegwerf-Umgebung ohne Apple-Bibliotheken, 29 von 29 Fällen. `NumberFormatter` der Linux-
  Bibliothek rundet anders als Apples; dafür lief dort eine Kopie von `Format` mit vorgerundetem
  Wert. Das sagt also nichts über Apples `NumberFormatter`.
- **Der Controller** (`Stats/StatsController.swift`): Die echte Testdatei lief mit XCTest von
  Linux und mit Ersatz für die erzeugten Typen und `CoreApp`, 17 von 17 Fällen, dreimal
  hintereinander; dazu eine Probe, in der jede Regel einzeln ausgebaut wurde und der zugehörige
  Test scheiterte.
- **Die Schreibweise** jeder Swift-Datei von Trail mit `swiftc -parse`. Er findet Syntaxfehler,
  aber keine Typfehler und keine falschen Namen aus SwiftUI, Charts oder der erzeugten Anbindung.
- **Die Kennungen** (`accessibilityIdentifier`): Jede Kennung, die `StatsUITests` sucht, kommt in
  der App vor (per Suche im Code geprüft, ohne dass ein Test lief).

**Nicht geprüft, nur am Mac und auf dem iPhone möglich:**

- **Alles, was für iOS gebaut wird:** gebaut wurde nichts. Kein XCTest in Xcode und keiner der
  beiden UI-Tests lief. Die Tests sind geschrieben, aber unter Xcode nie gelaufen.
- **Alles Sichtbare:** Aussehen der Seite, des Balkendiagramms, der Kacheln, hell und dunkel.
- **Das Zusammenspiel mit dem echten Kern:** wie sich das Nachrechnen mit echten Touren und dem
  Abgleich verhält.

## Was neu ist

- **Die Seite „Statistik“** (`Stats/StatsView.swift`, `Stats/StatsChart.swift`): Im Reiter
  „Touren“ steht ganz oben der Knopf „Statistik“. Die Seite zeigt Zeitraum („4 Wochen“, Jahr,
  „Gesamt“), Kacheln, „Aktivität“ als Balken, „Sportarten“, „Persönliche Rekorde“ und
  „Meilensteine“. Ein Tipp auf einen Rekord schließt die Seite und öffnet die Tour. Trail zeigt
  keine Flüge.
- **Nachrechnen im Hintergrund** (`Stats/StatsController.swift`): nach dem Start und nach jeder
  Abgleichrunde, die Touren ändert. „x Touren werden noch berechnet“ verschwindet von selbst.
- **Neue Funktionen im Kern**, aufrufbar aus Swift: `tourStatistics(query:)` und
  `refreshTourValues()`.
- **Neue Testdateien:** `ZeroGridTrailTests/StatsPeriodsTests.swift` (9 Fälle),
  `StatsTextsTests.swift` (12), `StatsControllerTests.swift` (17), dazu zwei neue Fälle in
  `FormatTests.swift` (`testTotalKilometres`, `testWhole`); `ZeroGridTrailUITests/StatsUITests.swift`
  (`testStatisticsOfARecordedTour`, `testEmptyStatistics`).
- **Kleine Änderungen daneben:** `TracksController.open(id:)` meldet, ob die Tour da ist (sonst
  „Diese Tour ist nicht mehr da.“); ein Abschnitt einer noch nicht abgeglichenen Tour bekommt eine
  verständliche Meldung statt der Kennung des Kerns.

## Schritte auf dem Mac

1. **Branch holen.** `git fetch`, `git checkout feature/statistik-trail`.
2. **Den Kern bauen:** `apps/trail/scripts/build-core.sh`. Das erzeugt das XCFramework und die
   Swift-Anbindung (`apps/trail/Generated/`). Fehlen danach `tourStatistics(query:)` und
   `refreshTourValues()` dort, ist das der erste Fehler, den es zu melden gilt.
3. **Projekt erzeugen:** `(cd apps/trail && xcodegen generate)`. Neue Swift-Dateien müssen nirgends
   eingetragen werden.
4. **Bauen und testen:** `apps/trail/scripts/test.sh`. Erst bauen lassen und die
   Übersetzungsfehler beheben, dann sollen die Unit-Tests und die UI-Tests im Simulator grün
   sein. Einzelne Gruppen gehen mit `-only-testing:ZeroGridTrailTests/StatsControllerTests` und
   ähnlich, die UI-Tests mit `-only-testing:ZeroGridTrailUITests/StatsUITests`.
5. **Als Update auf das iPhone installieren,** über die vorhandene App (nicht vorher löschen).

## Worauf der erste Build am ehesten stößt

Wo etwas anderes nötig ist, steht in Klammern, was zu versuchen ist.

- **Die erzeugte Anbindung** (`apps/trail/Generated/outdoor_core.swift`): Die Tests und
  `StatsPeriods.query` rufen die Initialisierer der Typen `StatsQuery`, `StatsBar` und der
  Antwort mit Beschriftungen in der Reihenfolge der Felder auf, in camelCase (`distanceM`,
  `firstTourMs`, …), und nehmen an, welche Felder optional sind. Weichen Namen, Reihenfolge oder
  Optionalität ab, meldet der Übersetzer es in `StatsPeriods.swift`, `StatsController.swift`,
  `StatsView.swift` und den drei Testdateien. (Die Namen an den Feldern der Typen in
  `crates/core-ffi/src/stats.rs` abgleichen; die Zahlen der Summen sind als `UInt32` angenommen.)
- **Swift Charts** (`Stats/StatsChart.swift`): `AxisMarks(values:)` mit Zeichenketten,
  `AxisMarks(position: .leading, values: .automatic(desiredCount: 3))`, `AxisValueLabel { … }`,
  `AxisGridLine().foregroundStyle(_:)`, `BarMark(x:y:)` mit einer Zeichenkette als Rubrik,
  `.cornerRadius(_:)` und `value.as(String.self)`. In `ProfileChart.swift` stehen schon
  `AreaMark`, `LineMark` und `RuleMark`; die Achsenaufrufe hier sind neu. Meldet der Übersetzer
  einen Typfehler an einer Achse, die Achse einfacher schreiben (`AxisMarks()` ohne Werte) und
  das notieren.
- **`Grid` und `GridRow`** in `Stats/StatsView.swift` für die vier Kacheln. Gibt es Probleme,
  genügen zwei `HStack` in einem `VStack`.
- **Mehrere `.sheet` an einer Kette** (`Sheet/TrailSheet.swift`): Neben den Blättern der
  Medien kommt `.sheet(isPresented: $showingStatistics, onDismiss:)` dazu. Öffnet sich die Seite
  nicht oder erscheint ein anderes Blatt, die Seite in eine eigene Hilfsansicht mit eigenem
  `.sheet` legen. Der Tipp auf einen Rekord ruft erst `dismiss()`; die Tour wird erst in
  `onDismiss` geöffnet. Öffnet sich die Tour nicht oder springt das Blatt, ist es die erste
  Stelle, die anzusehen ist.
- **`Format.totalKilometres`, `Format.whole`** und `totalKilometresParts` in `Plan/Format.swift`
  unter **Apples `NumberFormatter`**: Die Tests `testTotalKilometres` und `testWhole` sind unter
  Linux nur mit einer vorgerundeten Kopie gelaufen. Erwartet sind „12,4“ unter 100 km, „123“ ab
  100 km, „1.284“ mit Tausenderpunkt. Weichen sie ab, ist es eine Frage der Rundung (Apple rundet
  bei genau .5 zur geraden Zahl); dann den Wert im Test ändern, nicht die Rechnung.
- **`ObservableObject` mit `@Published`** und `Task.detached` im `@MainActor`-Controller:
  Unter Linux lief beides nur mit Ersatz. Meldet Swift Warnungen oder Fehler zu `Sendable`, im
  Controller notieren und nur so viel ändern, wie nötig ist (die Sprachstufe des Projekts ist
  Swift 5).

## Beim ersten Lauf der UI-Tests im Blick behalten

- `testStatisticsOfARecordedTour` zeichnet eine Tour auf und erwartet sie im laufenden Jahr und in
  den letzten 28 Tagen. Zählt die Wiedergabe der GPX-Datei eine andere Zeit, scheitert der Test
  bei „4 Wochen“ oder beim Jahr, ohne dass die App falsch ist; „Gesamt“ steht zuerst und ist
  davon unabhängig.
- Der Test liest die Zahl der Touren aus der zusammengefassten Beschriftung der Kachel
  (`stats-tile-tours`, Muster `^Touren\W+1…`). Trennt Apple die Teile anders, ist das Muster
  anzupassen.
- Vor dem Tipp auf den Rekord wischt der Test auf `stats-scroll` nach oben, solange der Rekord nicht
  erreichbar ist. Liegt er schon im Bild, entfällt das.
- Das Blatt in der halben Stufe ist kleiner als der Bildschirm (siehe die Ergebnisse der UI-Runde):
  Liegt „Statistik“ in der Liste zu nah am Rand, vorher das Blatt hochziehen.

## Prüfliste am Gerät

Nach jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden / nicht geprüft und was zu
sehen war), in `docs/superpowers/plans/2026-12-10-ergebnis-statistik-trail-mac.md`.

1. **Update und Schema.** Trail über die vorhandene App spielen; sie startet, Kopplung, Konto,
   Regionen, Routen und Touren sind noch da. (Danach kann keine ältere Trail-Version die
   Datenbank mehr öffnen.)
   - Ergebnis:
2. **Seite öffnen.** „Touren“ → „Statistik“ öffnet die Seite. „x Touren werden noch berechnet“
   verschwindet von selbst.
   - Ergebnis:
3. **Zahlen mit Base vergleichen.** Bei „Gesamt“ und im laufenden Jahr: Distanz, Zeit in Bewegung
   und Zahl der Touren; der Aufstieg ist gleich, sobald die Touren abgeglichen sind. Gleiches
   Konto in Base und Trail.
   - Ergebnis:
4. **Umschalten.** Zeitraum („4 Wochen“, Jahr, „Gesamt“) und Messgröße (Zeit, Distanz, Aufstieg)
   umschalten; ein Jahr zurück und wieder vor (bis zum ersten Jahr mit Touren ist „‹“ frei,
   dahinter gesperrt).
   - Ergebnis:
5. **Rekord tippen.** Die Seite schließt sich, die Tour öffnet sich im Blatt und auf der Karte.
   - Ergebnis:
6. **Hell und dunkel.** In beiden Darstellungen ist die Seite lesbar, auch das Diagramm.
   Querformat wird nicht verlangt.
   - Ergebnis:
7. **Konto wechseln.** Konto abmelden oder wechseln (nur mit einem Testkonto): Die Seite zeigt
   nichts vom vorigen Konto, auch nicht kurz.
   - Ergebnis:
8. **Flugmodus.** Mit eingeschaltetem Flugmodus öffnet sich die Seite und zeigt dieselben Zahlen
   (alles lokal).
   - Ergebnis:
9. **Flüssigkeit.** Das Öffnen der Seite und das Umschalten ruckeln mit allen echten Touren nicht
   spürbar; der Akku ist nach dem Nachrechnen nicht auffällig leer.
   - Ergebnis:
10. **Ruhe nach dem Start.** Nach dem Start der App mit Konto kommt der Abgleich zur Ruhe: Es
    laufen höchstens zwei Nachrechnen-Durchgänge hintereinander, keine endlose Folge. Zu sehen
    ist das an „x Touren werden noch berechnet“ (verschwindet und kommt nicht wieder) und daran,
    dass der Abgleich nach einigen Sekunden nicht erneut anläuft (Xcode-Konsole oder die
    Anzeige des Abgleichs in den Einstellungen).
    - Ergebnis:

## Danach

Funde und Korrekturen in `docs/superpowers/plans/2026-12-10-ergebnis-statistik-trail-mac.md`
schreiben (Muster: `2026-12-08-ergebnis-ui-trail-mac.md`), committen und pushen. Gemerged wird auf
dem Linux-Rechner, nachdem die Prüfliste durch ist.
