# Ergebnis Trail: Energieverbrauch je Tour (Meilenstein 2), Mac und iPhone

Stand: 2026-12-21 · Branch `feature/energieverbrauch-trail` (ab `98164291`) · Übergabe
`docs/superpowers/plans/2026-12-21-uebergabe-energieverbrauch-trail-mac.md`

**Kurz:** Der Branch baut ohne eine Korrektur am Swift-Code, die Tests sind grün (zwei Testfehler
behoben, der Rest wackelt auch auf `main`). Auf dem iPhone waren im ersten Durchgang 19 von 24 Punkten grün; ein
echter Fehler (22) und zwei Layoutfunde (6, 11) sind mit `85652a3d` behoben und auf dem iPhone
nachgeprüft (Abschnitt „Zweiter Durchgang“). Damit sind 20 Punkte grün, 4 nicht getestet; aus Sicht
der Prüfung kann der Branch gemergt werden.

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | gebaut (rund 2 min) |
| Übersetzung (Korrekturen: Datei, Zeile) | **keine Korrektur nötig**; S1 bis S7 übersetzen wie geschrieben (nur Warnungen, keine neuen Fehler) |
| `test.sh -only-testing:ZeroGridTrailTests` | grün, alle bestanden |
| `test.sh` (alles) | UI: 160 Tests, 158 grün im ersten Lauf; die 2 roten (`MediaEditUITests.testDeleteSeveralPhotos`, `testInsertImageFromLibrary`) einzeln wiederholt grün. Vorher behoben: 2 Testfehler in `EnergyUITests` (unten) |
| Installation als Update | installiert auf iPhone 13 Pro Max, die bestehende App blieb, Daten vorher abgeglichen |
| iPhone 1 bis 24 | erster Durchgang: 19 grün, 1 rot (22), 2 mit Layoutfund (6, 11); nach `85652a3d`: 6, 11, 22 grün. 4 nicht getestet (17, 18, 20, 24) |

## Korrekturen an den Tests

Am Swift-Code der App wurde nichts geändert. An den UI-Tests:

- `ZeroGridTrailUITests/EnergyUITests.swift`, `testBodyDataGiveTheTourItsEnergy` (Zeilen 38 und 72):
  `clearAndType` löschte in den Körperdaten-Feldern nichts. Die Felder sind rechtsbündig
  (`.multilineTextAlignment(.trailing)` in `BodyPage.swift`); der Tipp in die Feldmitte setzt den Cursor
  vor die Zahl, aus „30“ wurde „17830“. Neu: `XCUIElement.replaceNumber(_:)` in `RecordingUITests.swift`
  (Doppeltipp markiert die Zahl, dann tippen). Benutzt für Größe und Zusatzgewicht. Auch ein Tipp an den
  rechten Rand des Felds half nicht.
- `EnergyUITests.swift`, `testTheLoadOfTheSaveQuestionStaysWithTheTourAndComesBack`: Die erste Radtour
  hatte den Replay-Track (`sylvenstein`) aufgebraucht; die zweite Aufzeichnung blieb bei „0 m“. Jetzt
  startet die App vor der zweiten Tour neu, ohne `-resetData` (sonst wäre die Vorbelegung weg) und ohne
  `-importFixture`; das Replay beginnt dann von vorn.

**Wackelt, auch auf `main`:** Ein Tipp in das offene Aktivitätsmenü (`recording-activity`, Einträge
`switch-*`, `Sheet/TripPanel.swift`) kommt im Simulator manchmal nicht an; das Menü bleibt offen.
Betroffen sind `RecordingUITests.testSwitchActivityInBar` und alles über den Helfer
`recordingSections` (`TracksUITests.swift`), vermutlich auch die zwei roten `MediaEditUITests` (Fehler: „Beenden“ nicht tippbar, wie wenn
das offene Menü es verdeckt). Gegenprobe auf `main` (`10fadf3`) in einem eigenen Worktree:
`testSwitchActivityInBar` 1× grün, 1× rot; auf dem Branch zuletzt 2× grün. Der Branch ändert das Menü
nicht. Eigener Punkt für später (z. B. Tipp wiederholen, bis das Menü zu ist).

## Prüfliste für das iPhone

| Nr. | Ergebnis |
|---|---|
| 1 | grün |
| 2 | grün |
| 3 | grün |
| 4 | grün |
| 5 | grün |
| 6 | **Fund (Layout):** funktioniert, aber die Felder der Frage „Track speichern?“ liegen hinter den schwebenden Knöpfen der Karte (Wegpunkt-Knopf u. a.) und werden teils verdeckt. Wunsch: die Frage in den Vordergrund. |
| 7 | grün |
| 8 | grün |
| 9 | grün |
| 10 | grün |
| 11 | grün, aber **Fund (Layout):** Die Zeile eines Abschnitts ist mit der Energie oft rechts abgeschnitten und nicht lesbar. |
| 12 | grün |
| 13 | grün |
| 14 | grün |
| 15 | grün |
| 16 | grün |
| 17 | nicht getestet (kein Android-Telefon zur Hand) |
| 18 | nicht getestet (zu dem Zeitpunkt waren schon Körperdaten auf dem iPhone) |
| 19 | grün |
| 20 | nicht getestet (hat sich nicht ergeben) |
| 21 | grün |
| 22 | **rot:** Nach dem Abmelden mit „Behalten“ zeigt die Seite „Körperdaten“ weiter die Werte. Sie lassen sich abgemeldet sogar ändern und speichern, und die Änderung ist nach dem erneuten Anmelden noch da. |
| 23 | grün |
| 24 | nicht getestet; beim nächsten Test von Trail im Simulator mitprüfen |

## Ursachen (erster Durchgang)

**22, Körperdaten abgemeldet.** Der Entwurf nimmt an, dass „abgemeldet“ im Kern `Scope::Nobody` heißt
(S18: `BodyController.load()` erkennt es am Fehler `not_signed_in`). Das Abmelden mit „Behalten“ setzt
aber nicht `Scope::Nobody`: `App::sign_out_device(keep_entries: true)` (`crates/core-app/src/accounts.rs`,
ab Zeile 735) löscht nur das Token des Kontos (`row.token = None`); der Scope bleibt `Owner(user)`. Darum
geben `state_of` und `save_body` (`crates/core-app/src/body/mod.rs`, Zeilen 58 und 86) die Körperdaten
weiter heraus und speichern sie; `save_body` meldet sogar eine lokale Änderung (`changed_locally`), die beim
nächsten Anmelden abgeglichen wird. Vorschlag: Im Kern gilt ein `Owner` ohne Token für die Körperdaten als
abgemeldet (`NotSignedIn` in `state_of` und `save_body`), mit einem Test in
`crates/core-app/tests/sync_profile.rs` oder `energy.rs` (abmelden mit Behalten → `body_state` und
`body_save` geben `not_signed_in`; wieder anmelden → die Werte sind die alten). Zu prüfen ist, ob Base
denselben Weg hat. Auf Swift-Seite bleibt S18 dann richtig.

**11, Abschnittszeile.** `SectionRow` (`Recording/TrackDetailView.swift`, ab Zeile 283) legt Sportart,
Uhrzeit, Zahlen und „ · ca. … kcal“ in ein `HStack` mit `.lineLimit(1)` und `.minimumScaleFactor(0.7)`. Mit
der Energie ist die Zeile zu lang. Vorschlag: die Energie in eine zweite Zeile unter die Zahlen.

**6, Frage nach dem Speichern.** Die Frage ist mit „Zusatzgewicht“ höher geworden (S8, S13). Die Karte
mit ihren schwebenden Knöpfen liegt darüber. Die Frage sollte über diesen Knöpfen liegen oder die
Knöpfe ausblenden, solange sie offen ist.

## Zweiter Durchgang (nach `85652a3d`)

Behoben auf dem Linux-Rechner: Körperdaten eines Kontos, das mit „Behalten“ abgemeldet ist, sind
verborgen und nicht änderbar (`signed_out` in `crates/core-app/src/body/mod.rs`, Test in
`crates/core-app/tests/sync_profile.rs`); die Energie eines Abschnitts steht in einer eigenen Zeile
(`TrackDetailView.swift`); die Fragen vor und nach einer Aufzeichnung liegen über den Knöpfen der Karte
(`zIndex` in `MapScreen.swift`).

| Prüfung | Ergebnis |
|---|---|
| `build-core.sh` | gebaut |
| `cargo test -p core-app --test sync_profile` (Mac) | 21 bestanden |
| `test.sh -only-testing:ZeroGridTrailTests` | grün |
| UI: Energy, Tracks, Recording, Map, Live, MediaEdit | 50 Tests, 49 grün; rot nur `testSwitchActivityInBar` (wackelt auch auf `main`, siehe oben) |
| Installation als Update | installiert |
| iPhone 6 | grün |
| iPhone 11 | grün |
| iPhone 22 | grün |
