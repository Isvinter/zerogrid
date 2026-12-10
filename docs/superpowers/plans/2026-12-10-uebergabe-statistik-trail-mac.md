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
  Wegwerf-Umgebung ohne Apple-Bibliotheken, 31 von 31 Fällen. `NumberFormatter` der Linux-
  Bibliothek rundet anders als Apples; dafür lief dort eine Kopie von `Format` mit vorgerundetem
  Wert. Das sagt also nichts über Apples `NumberFormatter`.
- **Der Controller** (`Stats/StatsController.swift`): Die echte Testdatei lief mit XCTest von
  Linux und mit Ersatz für die erzeugten Typen und `CoreApp`, 18 von 18 Fällen, dreimal
  hintereinander; dazu eine Probe, in der jede Regel einzeln ausgebaut wurde und der zugehörige
  Test scheiterte.
- **Gegen die echte Anbindung übersetzt:** Aus diesem Branch wurde unter Linux die Swift-Anbindung
  (`outdoor_core.swift`) erzeugt. Gegen sie lassen sich die reinen Dateien (`StatsPeriods.swift`,
  `StatsTexts.swift`, `Plan/Format.swift`), der Controller und alle vier Testdateien der
  Unit-Tests (`StatsPeriodsTests`, `StatsTextsTests`, `StatsControllerTests`, `FormatTests`) ohne
  Fehler übersetzen (nur Typprüfung; für `Combine` und `Activity` mit Ersatz). Falsche
  Beschriftungen oder Optionalität an den erzeugten Typen sind damit **nicht mehr der erwartete
  erste Fehler**.
- **Die Schreibweise** jeder Swift-Datei von Trail mit `swiftc -parse`. Er findet Syntaxfehler,
  aber keine Typfehler und keine falschen Namen aus SwiftUI, Charts oder XCTest. **Nie
  typgeprüft** sind deshalb `Stats/StatsView.swift`, `Stats/StatsChart.swift`, die Änderungen an
  `ZeroGridTrailApp.swift`, `Sheet/TrailSheet.swift`, `Sheet/SheetTabs.swift`,
  `Recording/ToursList.swift`, `Recording/TracksList.swift` und `StatsUITests.swift`.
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
- **Nachrechnen im Hintergrund** (`Stats/StatsController.swift`): nach dem Start, nach jeder
  Abgleichrunde, die zur Ruhe kommt (nicht nur nach Runden, die Touren ändern), und nach einem
  Wechsel des Kontos. Der Durchgang läuft mit niedriger Priorität, ohne dass etwas auf dem
  Haupt-Thread auf ihn wartet. „x Touren werden noch berechnet“ verschwindet von selbst. Bringt
  oder löscht eine Runde Touren, lädt die offene Seite neu, auch wenn das Nachrechnen danach
  nichts schreibt.
- **Während des Ladens** (Commit b77c97f): Oben links in der Leiste der Seite steht dann ein
  Ladekreis (`stats-progress`, ein `ToolbarItem`, dessen Inhalt nur beim Laden da ist), und die
  Zahlen darunter sind auf 40 % abgeblendet, bis die Antwort für die neue Wahl da ist.
  „Erneut versuchen“ ist währenddessen gesperrt. Der UI-Test verlässt sich darauf, dass
  `stats-progress` nur während des Ladens da ist: Er wartet, bis es verschwunden ist, und prüft
  erst dann die Kachel „Touren“. Nach der abschließenden Durchsicht wurde der Test geändert (siehe
  „Beim ersten Lauf der UI-Tests“): Er wartet auch auf die Kachel und prüft die Notiz des
  Zeitraums davor.
- **Leere Seite:** „Noch keine Touren …“ steht genau dann, wenn das Konto keine erste Tour, keinen
  Rekord und keine wartende Tour hat (`StatsTexts.isEmpty`). Eine Tour ganz ohne positive Werte
  versteckt die Zeiträume also nicht.
- **Werteachse des Diagramms:** Die Balken werden in der angezeigten Einheit gezeichnet (Stunden,
  Kilometer, Meter; `StatsTexts.chartValue`), damit die Achse runde Schritte bekommt. Hat kein
  Balken einen Wert, hat die Achse keine Beschriftung.
- **Neue Funktionen im Kern**, aufrufbar aus Swift: `tourStatistics(query:)` und
  `refreshTourValues()`.
- **Neue Testdateien:** `ZeroGridTrailTests/StatsPeriodsTests.swift` (9 Fälle),
  `StatsTextsTests.swift` (14), `StatsControllerTests.swift` (18), dazu zwei neue Fälle in
  `FormatTests.swift` (`testTotalKilometres`, `testWhole`); `ZeroGridTrailUITests/StatsUITests.swift`
  (`testStatisticsOfARecordedTour`, `testEmptyStatistics`).
- **Kleine Änderungen daneben:** `TracksController.open(id:)` meldet, ob die Tour da ist (sonst
  „Diese Tour ist nicht mehr da.“; das Blatt geht dann nach unten, damit der Hinweis auf der Karte
  zu sehen ist); ein Abschnitt einer noch nicht abgeglichenen Tour bekommt eine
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

Wo etwas anderes nötig ist, steht in Klammern, was zu versuchen ist. Die erzeugte Anbindung ist
gegen die Logik und die Unit-Tests schon geprüft (siehe oben); die ersten Fehler sind in den nie
typgeprüften Dateien zu erwarten.

- **Swift Charts** (`Stats/StatsChart.swift`): `AxisMarks(values: [String])` mit Zeichenketten,
  `AxisMarks(position: .leading, values: .automatic(desiredCount: 3))`,
  `AxisValueLabel { if let … }` (ein `if` im Inhalt der Beschriftung),
  `AxisGridLine().foregroundStyle(_:)`, `BarMark(x:y:)` mit einer Zeichenkette als Rubrik,
  `.cornerRadius(_:)` und `value.as(String.self)`. In `ProfileChart.swift` stehen schon
  `AreaMark`, `LineMark` und `RuleMark`; die Achsenaufrufe hier sind neu. Meldet der Übersetzer
  einen Typfehler an einer Achse, die Achse einfacher schreiben (`AxisMarks()` ohne Werte) und
  das notieren.
- **`Grid` und `GridRow`** in `Stats/StatsView.swift` für die vier Kacheln, mit der lokalen
  Hilfsfunktion `before { … }` (ein Abschluss, der in `tiles` vor dem `Grid` steht und in den
  `GridRow` aufgerufen wird). Gibt es Probleme, genügen zwei `HStack` in einem `VStack`, oder die
  Notizen vorher in eigene `let` ziehen.
- **`Self.day`** in `StatsView.swift`: eine statische Funktion der Ansicht (die am Haupt-Thread
  hängt), übergeben als `(Int64) -> String` an `StatsTexts.recordName` und
  `StatsTexts.milestoneReached`. (Falls Swift das ablehnt: `{ Self.day($0) }` übergeben.)
- **Das bedingte `ToolbarItem`** in `StatsView.swift`: `ToolbarItem` mit einem `if stats.loading`
  im Inhalt. (Falls das nicht geht: `ProgressView().opacity(stats.loading ? 1 : 0)` und die
  Kennung nur beim Laden setzen, dann aber den UI-Test anpassen, der auf das Verschwinden von
  `stats-progress` wartet.)
- **`StatsControllerTests`:** In mehreren Tests steht `FakeStatsCore(stats(1))` vor
  `let stats = controller(core)`; der lokale Name `stats` verdeckt die Hilfsfunktion `stats(_:)`
  erst ab seiner Zeile. Unter Linux übersetzt das; beanstandet Xcode es, `self.stats(1)`
  schreiben.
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
  (`stats-tile-tours`, Muster `^Touren\W+1…`), zum Beispiel „Touren, 1, 2025: 0“. Nach dem
  Wechsel des Zeitraums steht die 1 schon vorher da; deshalb prüft er zusätzlich die Notiz des
  Zeitraums davor: beim Jahr „<Vorjahr>:“, bei „4 Wochen“ „davor:“, bei „Gesamt“ gar keinen
  Doppelpunkt. Trennt Apple die Teile anders, ist das Muster anzupassen.
- Der Rekord „Längste Tour“ muss da sein, mit dem Wert „… · yyyy-MM-dd HH:mm Wandern“ (der Name,
  den die Aufnahme bekommt); nach dem Tipp darauf muss `track-title` erscheinen. Der Spaziergang
  der Aufnahme dauert 8 s; er muss nach den Filtern des Kerns noch eine Distanz über 0 haben,
  sonst gibt es keinen Rekord.
- Vor dem Tipp auf den Rekord schiebt der Test den Inhalt mit `revealInSheet` hoch, bis der
  Rekord im Bild ist (wie in den anderen UI-Tests). Liegt er schon im Bild, entfällt das.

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
10. **Ruhe nach dem Start.** Nach dem Start der App mit Konto kommt alles zur Ruhe: Die Zeile
    „x Touren werden noch berechnet“ verschwindet und kommt nicht wieder, und der Abgleich läuft
    nach einigen Sekunden nicht erneut an (Xcode-Konsole oder die Anzeige des Abgleichs in den
    Einstellungen). Drei Nachrechnen-Durchgänge nach einem Start mit veralteten Touren sind
    normal; eine endlose Folge nicht.
    - Ergebnis:
11. **Werteachse.** Bei Zeit, Distanz und Aufstieg stehen an der Achse runde Werte („1:00 h“,
    „10,0 km“, „500 m“); ein Zeitraum ohne Touren (etwa ein leeres Jahr) zeigt keine Beschriftung
    an der Werteachse, auch nicht mehrmals „0:00 h“.
    - Ergebnis:
12. **Abblenden.** Beim Wechsel des Zeitraums und beim stillen Neuladen (nach dem Nachrechnen oder
    einem Abgleich) flackern die abgeblendeten Zahlen nicht störend.
    - Ergebnis:
13. **Leeres Konto.** Mit einem Konto ohne Touren (nur Testkonto) steht „Noch keine Touren …“;
    die Seite zeigt nichts vom vorigen Konto.
    - Ergebnis:
14. **Tour ohne Punkte.** Der Rekord einer Tour, deren Punkte noch nicht vom Server geholt sind:
    Der Tipp darauf schließt die Seite; die Tour öffnet sich (ohne Linie) oder ein verständlicher
    Hinweis ist zu sehen. Bleibt das Blatt oben stehen, ohne dass etwas zu sehen ist, das notieren
    (ein Fehler beim Öffnen steht auf der Karte, die das Blatt verdeckt).
    - Ergebnis:
15. **Kacheln und Monate.** Von den vier Kacheln sind die beiden einer Reihe gleich hoch; auf einem kleinen
    iPhone (etwa SE oder mini) stehen beim Jahr alle 12 Monatsnamen lesbar unter den Balken.
    - Ergebnis:

## Danach

Funde und Korrekturen in `docs/superpowers/plans/2026-12-10-ergebnis-statistik-trail-mac.md`
schreiben (Muster: `2026-12-08-ergebnis-ui-trail-mac.md`), committen und pushen. Gemerged wird auf
dem Linux-Rechner, nachdem die Prüfliste durch ist.
