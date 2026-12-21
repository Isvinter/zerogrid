# Übergabe Trail: Energieverbrauch je Tour (Meilenstein 2), an den Mac

Stand: 2026-12-21 · Branch `feature/energieverbrauch-trail` (von `main` ab `10fadf3`, Meilenstein 1 ist darin) ·
Plan `docs/superpowers/plans/2026-12-20-energieverbrauch-meilenstein-2-trail.md` · Entwurf
`docs/superpowers/specs/2026-12-20-energieverbrauch-design.md`

**Reihenfolge:** Jetzt folgen Mac-Bau und Gerätetest, erst danach der Merge. Der Branch ist nicht
gepusht; das geschieht erst mit deinem Okay (Schritt 0 unten).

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

**Nach der Schlussprüfung (Korrekturrunde vom 21.12.2026)** kamen Änderungen an `BodyController`,
`BodyPage`, `EnergyTexts`, `LoadPresets`, `RecordingController.resetSettings`, `StatsController` und
der Verdrahtung in `ZeroGridTrailApp.swift` dazu, mit Tests. Rust ist seitdem unverändert
(`git diff --stat 64632df6..HEAD -- crates apps/server apps/base` ist leer); die Zeilen zu `cargo`,
`node` und `pnpm` oben gelten deshalb weiter. Danach geprüft: `swiftc -parse` über alle Swift-Dateien
ohne Ausgabe. Unter Linux liefen in einem Wegwerf-Ordner `BodyController` (mit einer kleinen
Attrappe für Combine und die Typen des Kerns) in den acht Fällen der neuen und geänderten
`BodyControllerTests`, `EnergyTexts` mit Zahlen, die keine sind (NaN, unendlich), und
`LoadPresets.forgetAll`: alles bestanden. Nach der Nachprüfung kamen zwei Fälle dazu (kein Speichern,
solange das Lesen scheitert; das Passwort, während die Seite verlassen wird), ebenfalls bestanden.
Der neue Test des Hakens `SheetModel.onBodyPageLeft` (`SheetLayoutTests`) braucht SwiftUI und lief
nicht. Auch das ersetzt Xcode nicht.

## Was neu ist

- **Einstellungen → „Körperdaten“** (`settings-body`): Geschlecht, Geburtsjahr, Größe, Gewicht,
  Radgewicht; Zustandszeile zum Abgleich; „Passwort eingeben“ nur im Zustand „Passwort nötig …“.
  Ohne Konto gelten Körperdaten nur auf einem Gerät, das nie ein Konto hatte (dann „Nur auf diesem
  Gerät“); nach dem Abmelden zeigt die Seite nur „Niemand ist angemeldet.“. Die Zeile in den
  Einstellungen zeigt „Passwort nötig“, solange der Schlüssel fehlt, „Noch nicht eingetragen“,
  solange Werte fehlen, abgemeldet keinen Wert. Was auf der Seite getippt und nicht gespeichert ist,
  ist weg, sobald man von ihr zurückgeht (ein anderer Reiter oder ein heruntergezogenes Blatt
  lassen es stehen).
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
  `core.setTrackExtraLoad(id:grams:)`. Nur `bodyGivePassword` geht ins Netz und leitet einen Schlüssel
  ab: Es prüft das Passwort am Server (kann der Server nicht antworten, gegen das auf dem iPhone
  gespeicherte) und macht daraus den Schlüssel. `bodySave` schreibt nur in die Datenbank des iPhones
  und meldet eine lokale Änderung; die Abgleichrunde läuft danach für sich. Beide laufen trotzdem
  außerhalb des Hauptthreads.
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
`LiveUITests.testTheBarAboveTheExportIsBelowTheStatusBar`. Neu: `EnergyUITests` (3 Tests).

## Schritte auf dem Mac

0. **Der Branch muss auf GitHub sein**, sonst findet ihn der Mac nicht. Wann er hochgeladen wird,
   entscheidest du. Auf dem **Linux-Rechner** im Terminal:

   ```sh
   cd ~/Coding/zerogrid
   git push -u origin feature/energieverbrauch-trail
   ```

   Das Repository ist öffentlich: in Fehlerberichten und Bildschirmfotos keine echten Namen,
   Adressen, Körperdaten oder Schlüssel.
1. Branch holen: `git fetch`, `git checkout feature/energieverbrauch-trail`, `git pull`.
2. `apps/trail/scripts/build-core.sh`
3. `apps/trail/scripts/test.sh` (erzeugt das Xcode-Projekt selbst mit `xcodegen`). Erst die
   Unit-Tests: `apps/trail/scripts/test.sh -only-testing:ZeroGridTrailTests`, dann alles.
4. Als Update auf das iPhone installieren, die vorhandene App nicht löschen. Vorher alle Geräte
   abgleichen (siehe oben). Wie gebaut, signiert und installiert wird, steht in
   `docs/TRAIL-IOS.md` im Absatz ab „Voraussetzungen: ein Mac mit Apple-Chip …“ und in den Absätzen zur
   Signatur darunter.
5. Ergebnis eintragen (siehe „Ergebnis eintragen“ unten).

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

**Aus der Korrekturrunde nach der Schlussprüfung**

S16. Der Entwurf der Seite „Körperdaten“ geht nur, wenn die Seite den Navigationspfad verlässt:
    `SheetModel.settingsPath` meldet das in seinem `didSet` über `onBodyPageLeft`, das in
    `ZeroGridTrailApp.swift` `bodyData.dropDraft()` ruft. Angenommen wird, dass `NavigationStack` beim
    Zurück den Pfad über die Bindung `$sheet.settingsPath` verkürzt und dass `didSet` an der
    `@Published`-Eigenschaft dabei läuft. Ein anderer Reiter oder ein heruntergezogenes Blatt lassen
    den Pfad und den Entwurf stehen (`.onDisappear` schließt nur noch das Passwortfeld). Prüfliste 23.
    Läuft gerade ein Speichern oder das Passwort, wird es zu Ende geführt; danach geht der Entwurf,
    ein gescheitertes Speichern zeigt dann keinen Fehler unter einem Feld (`dropAfterSave`).
S17. `BodyPage`: Der Inhalt der `List` steht jetzt in `if controller.signedOut { Section … } else { form }`;
    `form` ist eine `@ViewBuilder private var` mit mehreren `Section` und einem `if let`. Scheitert die
    Typprüfung, `form` in eine `Group { … }` legen.
S18. `BodyController.load()`: „abgemeldet“ heißt Fehler `CoreError.Failed` mit dem Code `not_signed_in`
    (der Kern gibt ihn bei `Scope::Nobody`, `crates/core-ffi/src/lib.rs` Zeile 218). Jeder Lesefehler
    leert jetzt unberührte Felder (auch `body_damaged`); Getipptes bleibt.
S19. Die Zeile „Körperdaten“ zeigt „Passwort nötig“ auch dann, wenn die Daten vollständig sind (vorher stand
    dort die lange Zustandszeile). Das ist eine Auslegung der Schlussprüfung; Entscheidung 5 unten.
S20. Hinweise zum Format unter den Feldern (`BodyController.hint`): Gewicht „… zum Beispiel 72,5.“,
    Radgewicht „… zum Beispiel 12,5.“ (nicht 72,5: das läge außerhalb von 0–50 kg), Größe „Bitte eine Zahl
    in cm eingeben, zum Beispiel 172.“, Geburtsjahr „Bitte das Jahr als Zahl eingeben, zum Beispiel
    1985.“ (nur mit eingefügtem Text erreichbar). Eine reine Ziffernfolge, die zu lang zum Lesen ist,
    bekommt weiter den Bereich.
S21. `EnergyUITests.testTheLoadOfTheSaveQuestionStaysWithTheTourAndComesBack` nimmt an: Ein leeres
    Textfeld meldet `value` als `""` (oder gar nicht); nach `track-back` und `raiseSheet(to: .half)` ist
    `record` da; „4“ statt „4,5“, weil die Dezimaltaste von der Sprache des Simulators abhängt. Steht
    `save-track-load` beim ersten Mal nicht leer, hat `-resetData` die Vorbelegung nicht gelöscht
    (`LoadPresets.forgetAll` in `RecordingController.resetSettings`).
S22. `LoadPresets.forgetAll` sucht die Schlüssel `energy.load.*` über
    `UserDefaults.dictionaryRepresentation()`; das schließt Schlüssel anderer Bereiche ein, gelöscht wird
    nur, was mit `energy.load.` beginnt.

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
   bekannten Tour sind unverändert. Gleich nach dem Start eine Wanderung oder Radtour öffnen: Es
   steht „Körperdaten fehlen“. „Wird berechnet“ ist auf diesem iPhone vor Schritt 3 nicht zu sehen,
   weil der Kern fehlende Körperdaten zuerst meldet; erst mit Körperdaten zeigt eine Tour, die noch
   nachgerechnet wird, „wird berechnet“ und wechselt ohne Neuöffnen zur Zahl.
   grün
2. Einstellungen → „Körperdaten“: Das iPhone war schon vor diesem Update angemeldet und hat deshalb
   keinen Schlüssel für die Körperdaten, gleich ob es per Passwort oder per Code angemeldet wurde.
   Erwartet: leere Felder (Radgewicht 14), darunter „Passwort nötig, um mit dem Server abzugleichen“
   und der Knopf „Passwort eingeben“. Zurück in den Einstellungen zeigt die Zeile „Körperdaten“
   „Passwort nötig“. Eine Wanderung oder Radtour zeigt „Körperdaten fehlen“. Die Werte aus Base
   stehen noch nicht da.
   grün
3. „Passwort eingeben“: Erst ein falsches Passwort → „Passwort falsch“, die Felder bleiben, wie sie
   sind, das Passwortfeld ist leer. Dann das richtige → die Zustandszeile wird „Verschlüsselt auf dem
   Server · auf diesem Gerät lesbar“, und die in Base eingetragenen Werte stehen in den Feldern (wenn
   nicht sofort, dann nach der nächsten Abgleichrunde, siehe 13). Die Zeile in den Einstellungen zeigt
   dasselbe; die Touren zeigen ihre Energie. (Der Zustand „Die Körperdaten auf dem Server sind mit
   einem früheren Passwort verschlüsselt …“ zeigt nur den Text, ohne „Passwort eingeben“.)
   grün
4. Gewicht ändern, speichern, in Base nachsehen: derselbe Wert. Eine alte Tour behält ihre Energie
   nur, wenn das bisherige Gewicht an einem früheren Tag eingetragen wurde; ein zweites Speichern am
   selben Tag ersetzt das Gewicht dieses Tages, und war es das erste überhaupt, rechnen auch die alten
   Touren mit dem neuen Wert.
   grün
5. Ungültiges eintragen: Größe 30 → speichern: Hinweis unter dem Feld „Die Größe muss zwischen 80 und 250
   cm liegen.“ (`body-error-height`), die Eingabe „30“ bleibt. Danach die Größe berichtigen und
   Gewicht 5 → speichern: „Das Gewicht muss zwischen 20 und 300 kg liegen.“ (`body-error-weight`), die
   Eingabe bleibt. Es zeigt sich immer nur der Hinweis des ersten ungültigen Felds (Reihenfolge
   Geburtsjahr, Größe, Gewicht, Radgewicht); Buchstaben lassen sich auf den Zifferntastaturen nicht
   tippen. Gewicht „64,55“ → „Bitte eine Zahl in kg eingeben, zum Beispiel 72,5.“ (nicht der Bereich).
   grün
6. Radtour aufzeichnen, beenden: Zeile „Zusatzgewicht“ ist da; „3,5“ eintragen. Das Feld hat neben sich
   einen eigenen Knopf „Fertig“, der die Tastatur schließt. Danach muss „Speichern“ erreichbar sein; das
   Blatt muss dazu womöglich nach unten gezogen werden (dann notieren, auf welchem iPhone). Speichern.
   funktioniert prinzipiell, allerdings liegen die felder im hintergrund und werden von dem wegpunktebutton, etc. teils verdeckt. felder in den vordergrund würde das problem läsen. 
7. Dieselbe Tour öffnen: „Energie ca. … kcal · … kJ“, darunter „zusätzlich zum Grundumsatz · gesamt ca.
   …“; Zusatzgewicht „3,5“.
   grün
8. Zusatzgewicht an der Tour auf 10 ändern. Gespeichert wird mit „Fertig“ neben dem Feld, wenn das Feld
   verlassen wird, oder wenn die Tour geschlossen wird: Die Zahl steigt. Leeren: der alte Wert ohne Last.
   „101“: Hinweis „Das Zusatzgewicht muss zwischen 0 und 100 kg liegen.“, Zahl unverändert, Eingabe
   bleibt. Außerdem: einen Wert tippen und gleich ohne „Fertig“ zurück zur Liste gehen → nach dem
   erneuten Öffnen steht der Wert da.
   grün
9. Nächste Radaufzeichnung: Das Feld ist mit 3,5 vorbelegt; eine Wanderung hat ihre eigene Vorbelegung
   (beim ersten Mal leer).
   grün
10. Longboard aufzeichnen: keine Zeile „Zusatzgewicht“ im Dialog, keine Zeile „Energie“ an der Tour.
    grün
11. Tour mit zwei Sportarten und Rast: je Abschnitt ein Wert, die Rast ohne. Jeder Wert ist für sich
    gerundet: Die Summe passt nur ungefähr zur Hauptzahl.
    grün, nur ist die zeile des jeweiligen abschnitts wie die energie angegeben ist oft rechts abgeschnitten und nicht lesbar. 
12. Dieselbe Tour in Base und auf dem iPhone: gleiche Zahl, gleiches Zusatzgewicht, nach Änderung auf
    einer Seite auch auf der anderen.
    grün
13. Eine **Rad- oder MTB-Tour** offen lassen (das Radgewicht zählt nur dort), in Base das Radgewicht
    ändern und dort abgleichen. Auf dem iPhone eine Abgleichrunde auslösen, ohne die Tour zu
    schließen: Trail kurz in den Hintergrund schicken (zum Home-Bildschirm wischen) und wieder öffnen;
    das Zurückkommen in den Vordergrund startet eine Runde (sonst läuft sie spätestens nach einer
    Minute). Die Zahl ändert sich ohne Neuöffnen. („Jetzt abgleichen“ unter Einstellungen →
    Konto geht auch, dafür muss die Tour aber geschlossen werden.)
    grün
14. Übernommene Tour aus einer Nachricht: keine Energie, bis „Zählt in meiner Statistik“ an ist.
    grün
15. Abmelden, solange Körperdaten nicht am Server sind (Flugmodus, Gewicht ändern): Die Frage nennt die
    Körperdaten („… liegen nicht sicher lesbar am Server und gehen dabei verloren.“). Abbrechen.
    grün
16. Mit `Console.app` während Schritt 4 bis 8: kein Eintrag von Trail nennt Gewicht, Größe, Jahr oder
    kcal.
    grün
17. Android: Der Kern baut dafür (`scripts/build-core.sh` lief unter Linux). Die Kotlin-Prüfungen
    (`./gradlew testDebugUnitTest --offline`) liefen **nicht**, weil auf dem Linux-Rechner das Android-SDK
    fehlt; sie auf einem Rechner mit SDK (`android-36`) nachholen. Der Android-Zweig der Radfahr-App
    muss außerdem vor einer Energieanzeige auf Schema 17 und `SYNC_LEVEL` 7 gebracht werden; dieser
    Meilenstein zeigt dort nichts an.
    nicht getestet, android-handy aktuell nich tzur verfügung
18. Am besten zwischen Schritt 2 und 3, solange noch keine Körperdaten auf dem iPhone sind: eine
    Wanderung oder Radtour öffnen, „Energie: Körperdaten fehlen“ antippen. Die Seite „Körperdaten“
    öffnet sich über der Tour, das Blatt ganz oben. Dort Schritt 3 machen (Passwort geben; keine
    eigenen Werte speichern, die Werte aus Base sollen kommen). Zurück zur Tour: das Blatt an seinem
    Griff auf die mittlere Stufe herunterziehen; die Tour ist noch gewählt und steht wieder da. Die
    Energie steht da, ohne dass die Tour neu geöffnet wurde. (Ein halb getipptes Zusatzgewicht wird
    beim Wegspringen gespeichert, siehe S9 in der Stellenliste.)
    nicht getestet, da zum dem zeitpunkt schon körperdaten drauf waren
19. Eine Größe mit Dezimalstelle aus Base (zum Beispiel 178,5) eintragen und abgleichen: Auf dem iPhone
    steht „178,5“, und ein Speichern, bei dem nur das Gewicht geändert wurde, lässt sie unverändert
    (in Base nachsehen). Ebenso ein Gewicht wie 64,25: Es zeigt „64,3“, bleibt aber beim Speichern eines
    anderen Felds 64,25.
    grün
20. **Nur wenn es sich ergibt (sonst überspringen):** Eine Tour, deren Punkte nicht auf dem iPhone
    liegen (die Tourseite zeigt „Track wird geholt …“): Das Feld „Zusatzgewicht“ ist da; Wert ändern,
    „Fertig“: die Energie ändert sich oder zeigt „wird berechnet“, nie eine falsche Zahl und keinen
    Fehler.
    nicht getestet
21. Radtour aufzeichnen und beenden. Im Reiter „Touren“ die gerade beendete Tour öffnen, während
    „Track speichern?“ über der Karte steht; dann in der Frage ein Zusatzgewicht eintragen und
    speichern. Feld „Zusatzgewicht“ und Energie der offenen Tour ziehen nach, ohne sie neu zu öffnen.
    grün
22. Abmelden (Einstellungen → Konto) **erst, wenn die Zustandszeile „Verschlüsselt auf dem Server ·
    auf diesem Gerät lesbar“ zeigt** (sonst gehen die Körperdaten verloren), und in der Frage
    „Behalten“ wählen. Danach Einstellungen → „Körperdaten“: Die Seite zeigt nur „Niemand ist
    angemeldet.“, keine Felder und kein „Speichern“; die Zeile „Körperdaten“ in den Einstellungen hat
    keinen Wert. Wieder mit Passwort anmelden: Die Werte stehen wieder da, die Zustandszeile ist
    „Verschlüsselt auf dem Server · auf diesem Gerät lesbar“.
    negativ, körperdaten wurden auch abgemeldet angezeigt. es ließen sichgar daten im abgemeldeten zustand ändern, die auch nach dem neu anmelden noch da waren.
23. Auf der Seite „Körperdaten“ das Gewicht ändern, **nicht** speichern, zurück zu den Einstellungen
    und die Seite wieder öffnen: Der gespeicherte Wert steht da, kein Hinweis unter einem Feld.
    Dagegen bleibt das Getippte stehen, wenn man das Blatt auf die mittlere Stufe zieht und wieder
    hoch, einen anderen Reiter wählt und zurückkommt, die Tastatur öffnet und schließt oder scrollt
    (S16).
    grün
24. **Nur mit einem zweiten Konto und einem iPhone ohne eigene Touren (oder im Simulator), sonst
    überspringen:** Ein anderes Konto lässt sich erst anmelden, wenn die Touren des ersten vom iPhone
    gelöscht sind. Nach dem Wechsel zeigt die Seite „Körperdaten“ die Werte des neuen Kontos (oder leere
    Felder), nichts vom alten; eine offene Tour des alten Kontos schließt sich.
    nicht getestet, kann ich beim nächsten mal wenn trail im simulator getestet wird mit testen

## Entscheidungen im Plan, zum Gegenlesen

1. „Körperdaten“ ist eine eigene Zeile in den Einstellungen, kein Block der Kontoseite: Auf einem
   Gerät, das nie ein Konto hatte, gelten sie auch ohne Konto.
2. Das Tourpaket (Übertragung von Trail an Base ohne Konto) trägt weiterhin kein Zusatzgewicht; mit
   Konto reist es über den Abgleich.
3. Die Sportart der Vorbelegung kommt vom Kern (`load_activity`).
4. Leeres Feld und 0 heißen beide „kein Zusatzgewicht“ und löschen die Vorbelegung der Sportart.
5. „Passwort nötig“ steht in Trail auf der Seite „Körperdaten“ und, seit der Schlussprüfung, kurz als
   Wert ihrer Zeile in den Einstellungen; sonst nirgends. Ob es sichtbarer werden muss, zeigt der
   Gebrauch.
6. Die Tour-Ansicht rechnet keine Bausteine mit.
7. Nicht in diesem Meilenstein: Energie in der Statistik, Packlistengewicht, Android.

**Bekannte Kanten (bewusst gelassen):** Hat man auf der Seite „Körperdaten“ etwas getippt, füllt ein
Abgleich die Felder nicht neu, solange man auf der Seite bleibt; ein Speichern sendet für unberührte Felder den zuletzt gefüllten Wert
(wie in Base). Wird dieselbe Tour während eines laufenden Speicherns des
Zusatzgewichts wieder geöffnet, zeigt das Feld kurz den alten Wert.

## Ergebnis eintragen

Die Datei gibt es noch nicht: Sie entsteht in der Sitzung am Mac gemeinsam mit Claude, wie bei den
Thermikpunkten, aus den Ergebnissen der Schritte und der Prüfliste. Sie heißt
`docs/superpowers/plans/2026-12-21-ergebnis-energieverbrauch-trail-mac.md` und enthält die Tabelle
unten (ausgefüllt), jede Korrektur am Swift-Code (Datei, Zeile, was geändert wurde) und die Funde
der Prüfliste. Wenn sie da ist, auf dem Mac:

```sh
cd ~/Coding/zerogrid
git add docs/superpowers/plans/2026-12-21-ergebnis-energieverbrauch-trail-mac.md
git commit -m "Record the Mac and iPhone check of the energy expenditure in Trail"
git push
```

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | |
| Übersetzung (Korrekturen: Datei, Zeile) | |
| `test.sh -only-testing:ZeroGridTrailTests` | |
| `test.sh` (alles) | |
| Installation als Update | |
| iPhone 1 bis 24 (Prüfliste oben, je Zeile) | |
