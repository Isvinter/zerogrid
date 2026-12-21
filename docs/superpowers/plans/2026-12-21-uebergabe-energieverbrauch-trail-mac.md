# Übergabe Trail: Energieverbrauch je Tour (Meilenstein 2), an den Mac

Stand: 2026-12-21 · Branch `feature/energieverbrauch-trail` (von `main` ab `10fadf3`, Meilenstein 1 ist darin) ·
Plan `docs/superpowers/plans/2026-12-20-energieverbrauch-meilenstein-2-trail.md` · Entwurf
`docs/superpowers/specs/2026-12-20-energieverbrauch-design.md`

**Reihenfolge:** Jetzt folgen Mac-Bau und Gerätetest, erst danach der Merge. Der Branch ist nicht
gepusht.

**Wichtig: Der Swift-Code wurde unter Linux geschrieben und nie gebaut.** Kein XCTest und kein
UI-Test lief, keine Seite wurde angesehen. Übersetzungsfehler beheben und jede Korrektur notieren
(Datei, Zeile, was geändert wurde).

**Der Kern und seine Schnittstelle zu Swift haben sich geändert.** Deshalb zuerst
`apps/trail/scripts/build-core.sh`, dann `apps/trail/scripts/test.sh`.

**Kein neues Schema und kein Ausrollen des Servers.** Das Schema 17 (Körperdaten, Zusatzgewicht)
kam mit Meilenstein 1; dieser Meilenstein ändert weder `crates/core-storage` noch den Server noch
`SYNC_LEVEL` (7) (`git diff --stat 10fadf3..HEAD -- crates/core-storage apps/server` ist leer). Base und
Sky müssen nicht neu gebaut werden.

**Vor dem ersten Start auf dem iPhone mit echten Daten:** Die App hebt die Datenbank auf Schema 17
und rechnet jede Tour, deren Punkte auf dem iPhone liegen, einmal nach. Das läuft im Hintergrund,
die App bleibt bedienbar. Vorher alle Geräte abgleichen.

## Geprüft unter Linux

| Prüfung | Ergebnis |
|---|---|
| `cargo fmt --all --check` | ohne Befund |
| `cargo clippy --workspace --all-targets -- -D warnings` | ohne Befund |
| `cargo test --workspace` | 3411 bestanden, 0 gescheitert, 4 übersprungen (199 Ergebniszeilen) |
| `node --test apps/base/ui/tests/*.test.mjs` | 155 bestanden, 0 gescheitert |
| `(cd apps/base/ui && pnpm build)` | gebaut (nur die Warnung zur Größe des Pakets) |
| `swiftc -parse` über alle Swift-Dateien von Trail | ohne Ausgabe |
| Android: `scripts/build-core.sh` | gelaufen (Kern und Kotlin-Anbindung erzeugt) |
| Android: `./gradlew testDebugUnitTest --offline` | **nicht gelaufen**: Auf diesem Rechner fehlt das Android-SDK (`~/Android/Sdk` ist leer, `android-36` nicht da) |

`swiftc -parse` findet Syntaxfehler, aber keine Typfehler und keine falschen Namen. Jede Aufgabe und
der ganze Branch wurden gegen die echten Definitionen gelesen. Das ist keine Übersetzung. Ein Teil
der reinen Logik (`EnergyTexts`, `BodyInput`, `LoadPresets`, `SyncTexts.unsynced`) lief in einem
Wegwerf-Ordner unter Linux gegen eine kleine XCTest-Attrappe (152 Prüfungen, 0 Fehler); das ersetzt
Xcode nicht.

## Was neu ist

- **Einstellungen → „Körperdaten“** (`settings-body`): Geschlecht, Geburtsjahr, Größe, Gewicht,
  Radgewicht; Zustandszeile zum Abgleich; „Passwort eingeben“ nur im Zustand „Passwort nötig …“.
  Körperdaten gelten auch ohne Konto (dann „Nur auf diesem Gerät“).
- **Speichern einer Aufzeichnung:** Bei Sportarten mit Energiemodell (Rad, MTB, Wandern, Skitour)
  fragt der Dialog nach dem **Zusatzgewicht** (`save-track-load`), vorbelegt mit dem letzten Wert
  dieser Sportart. Longboard fragt nicht.
- **An der Tour:** Zeile „Energie“ (`track-energy`): „ca. … kcal · … kJ“, darunter „zusätzlich zum
  Grundumsatz · gesamt ca. …“; je Abschnitt ein Wert (die Rast ohne). Ohne Körperdaten
  „Körperdaten fehlen“ mit Sprung zur Seite (`track-energy-body`). Das Zusatzgewicht der Tour
  (`track-load`) lässt sich dort ändern.
- **Abmelden:** Die Frage nennt die Körperdaten, wenn sie nicht sicher am Server liegen.
- Die Tour zieht nach, wenn Körperdaten kommen oder das Nachrechnen fertig wird, ohne sie neu zu
  öffnen.
- Docs: `docs/TRAIL-IOS.md` (Absatz „Energie“), `docs/SERVER.md`, `docs/ALGORITHMEN.md`, `README.md`.

**An der Schnittstelle (neue Namen im Kern, so in Swift):**

- Strukturen: `BodyFieldsInfo(sex:birthYear:heightCm:bikeKg:weightKg:)`,
  `BodyInfo(fields:complete:sync:)`, `TourEnergyInfo(status:netKcal:netKj:grossKcal:sections:partial:extraLoadG:asksLoad:loadActivity:)`.
- Aufrufe: `core.bodyState()`, `core.bodySave(fields:todayStartMs:)`, `core.bodyGivePassword(password:)`,
  `core.setTrackExtraLoad(id:grams:)`; `bodySave` und `bodyGivePassword` blockieren (Schlüsselableitung,
  Netz) und laufen deshalb nicht im Hauptthread.
- Neue Felder an Bestehendem: `TrackView.energy` (letztes Feld), `ValuesRefreshInfo.upgraded` (nach
  `recomputed`), `UnsyncedInfo.body` (letztes Feld). Von Hand gebaute Werte brauchen sie.
- Rückruf: `CoreListener.onBodyChanged()`; in Swift `CoreHost.bodyChanges` (Hauptthread).
- Fehlercodes: `body_birth_year`, `body_height`, `body_weight`, `body_bike`, `body_extra_load`,
  `body_damaged`; dazu die bekannten `wrong_password`, `unreachable`, `TooManyAttempts`.

Die Rust-Definitionen: `crates/core-ffi/src/body.rs`, `track.rs`, `stats.rs`, `sync.rs`, `lib.rs`.

**Bestehende UI-Tests, die eine Aufzeichnung speichern,** tippen jetzt über den Helfer
`XCUIApplication.tapSaveTrack()` (`RecordingUITests.swift`): Er wartet auf `track-save` und senkt das
Blatt (`lowerSheet`), wenn der Knopf nicht tippbar ist. Betroffen: `recordWalk`,
`testRecordPauseResumeStopSave`, `testStartAsksForActivity`, `testSwitchActivityInBar` (Recording),
`trackWithPhoto`, `recordingSections` (Tracks), die Aufnahme mit Foto in `TransferUITests`,
`LiveUITests.testTheBarAboveTheExportIsBelowTheStatusBar`. Neu: `EnergyUITests` (2 Tests).

## Schritte auf dem Mac

1. Branch holen: `git fetch`, `git checkout feature/energieverbrauch-trail`, `git pull`.
2. `apps/trail/scripts/build-core.sh`
3. `apps/trail/scripts/test.sh` (erzeugt das Xcode-Projekt selbst mit `xcodegen`). Erst die
   Unit-Tests: `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests`, dann alles.
4. Als Update auf das iPhone installieren, die vorhandene App nicht löschen. Vorher alle Geräte
   abgleichen (siehe oben).

## Stellen, an denen der Bau am ehesten hängt

Alles aus den Berichten der Aufgaben, was nicht prüfbar war. Zuerst hier suchen, wenn etwas nicht
übersetzt oder ein Test rot ist.

**Übersetzung**

S1. `ZeroGridTrail/Account/AccountController.swift` + `ZeroGridTrailTests/AccountSignOutTests.swift`:
   `UnsyncedInfo` wird in einem `@Sendable`-Closure (`readUnsynced`) mitgenommen. Das setzt voraus,
   dass die von UniFFI erzeugte Struktur `Sendable` ist. Scheitert es: den Closure-Typ ohne
   `@Sendable` schreiben oder das Ergebnis im Closure in einen eigenen Wert kopieren.
S2. `Energy/BodyController.swift`: `@MainActor`-Klasse, Kernaufrufe in `Task.detached` mit
   `@Sendable`-Closures, die `CoreApp` und ein `BodyFieldsInfo` mitnehmen (nach dem UniFFI-Muster
   `Sendable` erst unter Swift 6, wie `StatsQuery` unter `SWIFT_VERSION 5.9`). Bei
   Nebenläufigkeitsfehlern die Werte vorher in lokale `let` kopieren.
S3. `BodyController`: `@Published private(set) var fieldError: (field: String, text: String)?` (Tupel
   in `@Published`); `private var filled: [String: (text: String, value: Double)]` (Wörterbuch mit
   benannten Tupeln); `switch result { case .success: … }` ohne den Wert zu binden; in `save()` ein
   `return refuse(...)` aus einer `Void`-Methode. Bei Fehlern: Tupel durch kleine Strukturen ersetzen.
S4. `Energy/BodyPage.swift`: `@ObservedObject` über `_controller = ObservedObject(wrappedValue: body)`
   in `init(body:)`; `$controller.sex`-Bindungen an ein privates beobachtetes Objekt;
   `@FocusState private var focus: Field?` mit `.focused($focus, equals: field)` für ein nicht
   optionales `Field`; `UIKeyboardType` als Parametertyp (dafür `import UIKit`);
   `.onChange(of: controller.sync?.asksPassword ?? false) { asks in … }` in der Form mit einem
   Parameter (iOS 16.4; unter dem iOS-17-SDK nur eine Warnung).
S5. `Recording/RecordingController.swift`: `grams = value.flatMap { $0 > 0 ? $0 : nil }`
   (`UInt32?` nach `UInt32?`, Typableitung).
S6. `Recording/TracksList.swift`: `self.selected?.energy = energy` setzt voraus, dass UniFFI die Felder
   von `TrackView` als `var` erzeugt (der bestehende Code schreibt schon `selected?.summary.counts`).
   Die Aufnahmen von `self` in `DispatchQueue.main.async` und im Combine-Sink folgen dem Muster von
   `setCountsInStats`; mit strengerer Prüfung gäbe es dieselben Warnungen.
S7. Tests: `NSLock.withLock` (iOS 16+, schon in `StatsControllerTests` benutzt); in
   `BodyControllerTests` gibt der `lock.withLock`-Closure des Attrappen-Kerns ein Tupel
   `(DispatchSemaphore?, Result<BodyInfo, Error>)` mit ausdrücklicher Typangabe zurück.
   `other.weightKg = 72` in Tests ist erlaubt, wenn die Felder `var` sind.

**Verhalten (Tests und Oberfläche)**

S8. `ZeroGridTrailUITests/RecordingUITests.swift`, `tapSaveTrack()` mit `isHittable`: Die Annahme ist,
   dass `isHittable` falsch ist, wenn das halbe Blatt den Speichern-Knopf verdeckt. Meldet es trotzdem
   `true`, trifft der Tipp das Blatt. Die Zeile „Zusatzgewicht“ macht das Aufnahmefenster etwa 48 pt
   höher; knapp wird es auf kleinen Simulatoren und in `LiveUITests` (Leiste oben). Ausweg: in
   `tapSaveTrack()` immer vorher `lowerSheet` aufrufen.
S9. `Energy/LoadField.swift` und `TrackDetailView.swift`, **`.onDisappear { tracks.loadFieldGone() }`**:
   Angenommen wird, dass es feuert, wenn die Tourseite durch die Reiter ersetzt wird („Körperdaten
   fehlen“ → Einstellungen), und nicht beim Scrollen in der einen `List`-Zeile. Feuert es beim Scrollen
   mit Tastatur, wird der Wert nur früher gespeichert (harmlos). Feuert es gar nicht, geht das Getippte
   verloren, wenn man direkt zur Liste zurückgeht: Prüfliste 8 und 18.
S10. `LoadField` in der Zeile der Tourseite: Feuert `.onChange(of: typing)`, wenn die Tastatur durch
    Scrollen oder Tippen woanders im Blatt schließt? Bleibt „Fertig“ (`track-load-done`) über der
    Dezimaltastatur tippbar? Scrollt die `List` das Feld ins Bild? Wenn nicht: `Recording/TracksList.swift`
    `loadFocus(_:)`, `commitLoad()`.
S11. Der `.borderless`-Knopf `track-energy-body` in der `List`: Nur die Zeile soll tippbar sein, nicht die
    ganze Tour. Das Bedienelement muss „Körperdaten fehlen“ im Namen tragen (`EnergyUITests` verlässt
    sich darauf).
S12. `Energy/BodyPage.swift`, Tastatur-Leiste „Fertig“ (`body-keyboard-done`) im Blatt der Einstellungen:
    Bekannte iOS-Eigenheit, Leisten der Tastatur erscheinen in Blättern doppelt oder gar nicht.
    `EnergyUITests` benutzt den Knopf nur, wenn er da ist (`closeBodyKeyboard`). Prüfen: „Fertig“
    erscheint genau einmal. Der Fund, falls nicht: `scrollDismissesKeyboard(.immediately)` an der Seite
    bleibt als Ausweg.
S13. `LoadField`, eigenes „Fertig“ (`<id>-done`) neben dem Feld, nur solange getippt wird: Breite auf einem
    kleinen iPhone (Beschriftung + 72-pt-Feld + „kg“ + „Fertig“) im Aufnahmefenster.
S14. `EnergyUITests.testBodyDataGiveTheTourItsEnergy`: nimmt an, dass der abgespielte Gang
    (`recordWalk(seconds: 40)`, etwa 1 km) mindestens **10 kcal** gibt; sonst steht „unter 10 kcal“
    statt „ca. … kcal“ und der Test scheitert, ohne dass etwas kaputt ist (geschätzt 50–80 kcal netto).
    Auch: 10 kg Zusatzgewicht müssen die Zeile ändern (kJ ist auf 10 gerundet, das hilft). Der
    ungültige Eintrag ist dort „123456789“ (neun Ziffern, mehr als 8 Zeichen), weil die Dezimaltastatur
    keine Buchstaben hat.
S15. **`setTrackExtraLoad` für eine Tour, deren Punkte nicht auf dem iPhone liegen:** Der Kern rechnet es
    (`crates/core-app/tests/energy.rs`, `extra_load_raises_the_number_without_points`). Dass Trail dabei
    das Feld zeigt, speichert und danach die Tour mit `core.trackDetail` neu liest (`reloaded`), ist nur
    gelesen. Prüfliste 20. Außerdem schreibt `reloaded` nach jedem Speichern die GPX-Datei zum Teilen neu,
    wie schon bei Nachlesen nach dem Abgleich.

## Was auf keinen Fall passieren darf: Zuordnung zu Tests

Aus dem Entwurf, Abschnitt „Was auf keinen Fall passieren darf“, Zeilen 1 bis 4 (die Tests laufen unter
Xcode erst auf dem Mac; die Rust-Tests liefen unter Linux, siehe oben).

| Zeile | Test (Datei · Name) |
|---|---|
| 1. Körperdaten oder kcal lesbar auf dem Server, im Protokoll, im GPX-Export, in geteilter Tour oder Nachricht | Server: `crates/core-app/tests/sync_profile.rs` · `server_holds_no_readable_body`. Export, Tourpaket, Nachricht: `crates/core-app/tests/energy.rs` · `sent_and_exported_tours_carry_no_load`. Debug ohne Werte: `crates/core-ffi/src/body.rs` · `debug_shows_no_values`, `crates/core-ffi/src/track.rs` · `debug_shows_no_values`, `crates/core-track/src/body.rs` · `debug_shows_no_values`; Zugangsdaten: `crates/core-app/tests/accounts.rs` · `no_secret_in_errors_and_debug`. Fehlertexte nennen Bereich, nie die Eingabe: `EnergyTextsTests.testBodyErrorsNameTheRangeAndOthersGoToTheAccountTexts`, `TourEnergyTests.testARefusedLoadKeepsTheTextAndTellsTheRange`, `BodyControllerTests.testACoreErrorNamesTheFieldAndKeepsTheText` |
| 2. Die Zahl sieht genauer aus, als sie ist („ca.“, gerundet) | `EnergyTextsTests.testAValueShowsKcalAndKjAndTheGrossTotalBelow` („ca. 410 kcal · 1.720 kJ“), `testNumberGroupsThousandsWithAPoint`, `testATinyTourNeverShowsCaZero`; `TourFactsTests.testEnergyComesAfterTheHighestPointWithItsMeaningInTheNextRow`; Kern rundet: `crates/core-track/src/energy.rs` · `rounding` |
| 3. Hauptzahl enthält den Grundumsatz und wird in einer Bilanz doppelt gezählt | Kern: `crates/core-track/src/energy.rs` · `gross_adds_basal_over_total_time`, `rest_has_no_net_but_gross`, `net_is_never_negative`. Swift zeigt netto als Hauptzahl, „zusätzlich zum Grundumsatz · gesamt ca. …“ darunter: `EnergyTextsTests.testAValueShowsKcalAndKjAndTheGrossTotalBelow`, `testWithoutAGrossTotalTheSubLineHasNoTotal`, `TourFactsTests.testEnergyComesAfterTheHighestPointWithItsMeaningInTheNextRow`; Abschnitte: `TourEnergyTests.testSectionEnergyOnlyWhereThereIsOne` |
| 4. Ohne Körperdaten oder Modell 0 kcal statt „keine Angabe“; Summe sieht vollständig aus, obwohl Touren fehlen | Swift: `EnergyTextsTests.testStatesWithoutANumber`, `testAMissingNumberNeverShowsAsZero`, `testATinyTourNeverShowsCaZero`, `testNoModelNotCountedAndUnknownStatusHaveNoLine`, `testPartialSaysSectionsHaveNoValue` (Summe „ohne Abschnitte ohne Angabe“); `TourFactsTests.testWithoutAModelThereIsNoEnergyRow`, `testAStateWithoutNumberIsOneRow`; `EnergyUITests.testMissingBodyDataLeadToTheirPage`. Kern: `crates/core-app/tests/energy.rs` · `no_body_says_so`, `longboard_tour_has_no_model`, `tour_without_blocks_waits`, `bike_tour_without_times_is_unavailable`, `taken_tour_that_does_not_count_has_none` |

Zur Vollständigkeit die beiden weiteren Zeilen des Entwurfs, soweit Trail sie berührt: Das Nachrechnen
ändert nichts Bisheriges: `crates/core-app/tests/tour_values.rs` · `rules_1_tour_is_upgraded_not_recomputed`,
`crates/core-app/tests/energy.rs` · `track_detail_is_unchanged`, `track_detail_computes_no_blocks`. Ein
falsches Passwort löscht nichts: `BodyControllerTests.testAWrongPasswordKeepsTheDataAndClearsTheField`.

**Suche nach Protokollausgaben** in allen Swift-Dateien, die dieser Branch angefasst hat
(`git diff --name-only 10fadf3..HEAD -- apps/trail`, 38 Dateien): Muster `Logger`, `print(`, `os_log`,
`NSLog`. Es gibt vier Treffer, keiner gibt Körperdaten, Gewicht oder Energie aus; keiner ist neu in
diesem Branch:

- `Core/CoreHost.swift:18` legt den `Logger` an, `:39` schreibt `onError(message:)` des Kerns; das ist
  die Meldung des Kerns (Feld und Bereich, nie die Eingabe), unverändert.
- `Map/MapScreen.swift:400`, `:404`: `print("selftest: …")` mit dem Zustand der Karte, unverändert.
- `Stats/StatsController.swift:234`: `print("statistics: recomputing … failed: \(describe(error))")`, aus
  dem Statistik-Meilenstein; `describe` gibt nur die Meldung des Kerns aus.

In den neuen Dateien unter `ZeroGridTrail/Energy/` gibt es keinen Treffer. Kein
`accessibilityIdentifier` trägt einen Wert: Die zusammengesetzten Namen enthalten nur feste Kennungen
(`<id>-done`, `<id>-error`), Abschnitts- und Tour-Nummern.

## Prüfliste für das iPhone

1. Erster Start nach dem Update: Die App öffnet, die Touren sind da, Distanz und Höhenmeter einer
   bekannten Tour sind unverändert.
2. Einstellungen → „Körperdaten“: Die in Base eingetragenen Werte stehen nach einem Abgleich da.
   Zustandszeile lesen und notieren.
3. War das iPhone per Code angemeldet: Nur der Zustand „Passwort nötig, um mit dem Server abzugleichen“
   bietet „Passwort eingeben“ an (der Zustand „Die Körperdaten auf dem Server sind mit einem früheren
   Passwort verschlüsselt …“ zeigt nur den Text). Falsches Passwort: „Passwort falsch“, die Daten
   bleiben, das Feld ist leer. Richtiges Passwort: „Verschlüsselt auf dem Server · auf diesem Gerät
   lesbar“.
4. Gewicht ändern, speichern, in Base nachsehen: derselbe Wert; eine alte Tour zeigt dieselbe Energie
   wie vorher.
5. Ungültiges eintragen: Größe 30 → speichern: Hinweis unter dem Feld „Die Größe muss zwischen 80 und 250
   cm liegen.“ (`body-error-height`), die Eingabe „30“ bleibt. Danach die Größe berichtigen und
   Gewicht 5 → speichern: „Das Gewicht muss zwischen 20 und 300 kg liegen.“ (`body-error-weight`), die
   Eingabe bleibt. Es zeigt sich immer nur der Hinweis des ersten ungültigen Felds (Reihenfolge
   Geburtsjahr, Größe, Gewicht, Radgewicht); Buchstaben lassen sich auf den Zifferntastaturen nicht
   tippen.
6. Radtour aufzeichnen, beenden: Zeile „Zusatzgewicht“ ist da; „3,5“ eintragen. Das Feld hat neben sich
   einen eigenen Knopf „Fertig“, der die Tastatur schließt. Danach muss „Speichern“ erreichbar sein; das
   Blatt muss dazu womöglich nach unten gezogen werden (dann notieren, auf welchem iPhone). Speichern.
7. Dieselbe Tour öffnen: „Energie ca. … kcal · … kJ“, darunter „zusätzlich zum Grundumsatz · gesamt ca.
   …“; Zusatzgewicht „3,5“.
8. Zusatzgewicht an der Tour auf 10 ändern. Gespeichert wird mit „Fertig“ neben dem Feld, wenn das Feld
   verlassen wird, oder wenn die Tour geschlossen wird: Die Zahl steigt. Leeren: der alte Wert ohne Last.
   „101“: Hinweis „Das Zusatzgewicht muss zwischen 0 und 100 kg liegen.“, Zahl unverändert, Eingabe
   bleibt. Außerdem: einen Wert tippen und gleich ohne „Fertig“ zurück zur Liste gehen → nach dem
   erneuten Öffnen steht der Wert da.
9. Nächste Radaufzeichnung: Das Feld ist mit 3,5 vorbelegt; eine Wanderung hat ihre eigene Vorbelegung
   (beim ersten Mal leer).
10. Longboard aufzeichnen: keine Zeile „Zusatzgewicht“ im Dialog, keine Zeile „Energie“ an der Tour.
11. Tour mit zwei Sportarten und Rast: je Abschnitt ein Wert, die Rast ohne; die Summe passt zur
    Hauptzahl.
12. Dieselbe Tour in Base und auf dem iPhone: gleiche Zahl, gleiches Zusatzgewicht, nach Änderung auf
    einer Seite auch auf der anderen.
13. Tour offen lassen, in Base das Radgewicht ändern, abgleichen: Die Zahl auf dem iPhone ändert sich
    ohne Neuöffnen.
14. Übernommene Tour aus einer Nachricht: keine Energie, bis „Zählt in meiner Statistik“ an ist.
15. Abmelden, solange Körperdaten nicht am Server sind (Flugmodus, Gewicht ändern): Die Frage nennt die
    Körperdaten („… liegen nicht sicher lesbar am Server und gehen dabei verloren.“). Abbrechen.
16. Mit `Console.app` während Schritt 4 bis 8: kein Eintrag von Trail nennt Gewicht, Größe, Jahr oder
    kcal.
17. Android: Der Kern baut dafür (`scripts/build-core.sh` lief unter Linux). Die Kotlin-Prüfungen
    (`./gradlew testDebugUnitTest --offline`) liefen **nicht**, weil auf dem Linux-Rechner das Android-SDK
    fehlt; sie auf einem Rechner mit SDK (`android-36`) nachholen. Der Android-Zweig der Radfahr-App
    muss außerdem vor einer Energieanzeige auf Schema 17 und `SYNC_LEVEL` 7 gebracht werden; dieser
    Meilenstein zeigt dort nichts an.
18. Tour offen, ohne Körperdaten auf dem Gerät: „Energie: Körperdaten fehlen“ antippen. Die Seite
    „Körperdaten“ öffnet sich. Nach dem Speichern zurück zur Tour: Die Energie steht da, ohne dass die
    Tour neu geöffnet wurde. (Ein halb getipptes Zusatzgewicht wird beim Wegspringen gespeichert, siehe
    S9 in der Stellenliste.)
19. Eine Größe mit Dezimalstelle aus Base (zum Beispiel 178,5) eintragen und abgleichen: Auf dem iPhone
    steht „178,5“, und ein Speichern, bei dem nur das Gewicht geändert wurde, lässt sie unverändert
    (in Base nachsehen). Ebenso ein Gewicht wie 64,25: Es zeigt „64,3“, bleibt aber beim Speichern eines
    anderen Felds 64,25.
20. Eine Tour, deren Punkte nicht auf dem iPhone liegen (vom Abgleich nur als Zusammenfassung; die Tourseite zeigt „Track wird geholt …“): Das Feld „Zusatzgewicht“ ist da; Wert ändern, „Fertig“: die Energie ändert sich oder
    zeigt „wird berechnet“, nie eine falsche Zahl und keinen Fehler.

## Entscheidungen im Plan, zum Gegenlesen

1. „Körperdaten“ ist eine eigene Zeile in den Einstellungen, kein Block der Kontoseite: Sie gelten
   auch ohne Konto.
2. Das Tourpaket (Übertragung von Trail an Base ohne Konto) trägt weiterhin kein Zusatzgewicht; mit
   Konto reist es über den Abgleich.
3. Die Sportart der Vorbelegung kommt vom Kern (`load_activity`).
4. Leeres Feld und 0 heißen beide „kein Zusatzgewicht“ und löschen die Vorbelegung der Sportart.
5. „Passwort nötig“ steht in Trail nur auf der Seite „Körperdaten“. Ob es sichtbarer werden muss,
   zeigt der Gebrauch.
6. Die Tour-Ansicht rechnet keine Bausteine mit.
7. Nicht in diesem Meilenstein: Energie in der Statistik, Packlistengewicht, Android.

**Bekannte Kanten (bewusst gelassen):** Hat man auf der Seite „Körperdaten“ etwas getippt, füllt ein
Abgleich die Felder nicht neu; ein Speichern sendet für unberührte Felder den zuletzt gefüllten Wert
(wie in Base). Wird dieselbe Tour während eines laufenden Speicherns des
Zusatzgewichts wieder geöffnet, zeigt das Feld kurz den alten Wert.
