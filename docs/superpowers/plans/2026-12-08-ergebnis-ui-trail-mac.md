# Ergebnis des Gerätetests: UI-Runde, Meilenstein 4 (Trail)

Stand: 2026-12-09 · Branch `feature/ui-trail`, geprüft ab `df1b5e4` · Übergabe
`docs/superpowers/plans/2026-12-08-uebergabe-ui-trail-mac.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2) und dem iPhone 13 Pro Max.
Trail als Build dieses Branchs über die installierte App von `main` gespielt (Daten blieben).
Server, Base und Sky unverändert (`main`).

**Zusammenfassung:** Der unter Linux geschriebene Swift-Code baute beim ersten Versuch ohne
einen Übersetzungsfehler; keine der Stellen aus „Worauf der erste Build am ehesten stößt“
brauchte eine Änderung. Von 333 Tests scheiterten im ersten Lauf 7 UI-Tests: einer zeigte einen
echten Fehler der App („An Base senden“ zu niedrig), die anderen sechs lagen am Test.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | Bestanden; `tripStatus(nowMs:)` steht in `apps/trail/Generated/`. |
| `xcodegen generate`, Build | Bestanden, ohne Änderung am Code. Nur Warnungen, die es schon auf `main` gab (`allowBluetooth`, nachlaufende Schließungen in `SearchControllerTests`). |
| `apps/trail/scripts/test.sh`, erster Lauf | 326 bestanden, 7 gescheitert (siehe Korrekturen). |
| `apps/trail/scripts/test.sh`, nach den Korrekturen | 331 bestanden, 2 gescheitert; beide wackeln (siehe unten), die 7 aus dem ersten Lauf sind grün. |
| Build für das iPhone, `devicectl device install app` | Bestanden, als Update über `main` installiert. |

## Korrekturen

1. **„An Base senden“ war bei gekoppeltem Trail nur 44 pt hoch statt 56** (Fehler der App).
   `ZeroGridTrail/Transfer/TransferViews.swift`, `SendTourButton`: Die Zeile der Liste gab dem
   Knopf weniger Höhe, und der Rahmen des Knopfstils gab nach; die Beschriftung selbst war 56 pt
   hoch und ragte heraus. Ungekoppelt (ohne Statuszeile darunter) trat es nicht auf. Neu:
   `.fixedSize(horizontal: false, vertical: true)` hinter `.buttonStyle(ZGButtonStyle(.primary))`.
   Am Bildschirmfoto bestätigt.
2. **Messen in der halben Stufe** (Test): iOS 27 zeigt das Blatt in der halben Stufe eingerückt
   und um 386/402 ≈ 0,96 verkleinert; aus 56 pt werden 53,8 pt, und der untere Rand schneidet ab.
   `TransferUITests.sendFirstTour` und `TracksUITests.testExportTourOpensShareSheet` ziehen das
   Blatt vor dem Messen ganz hoch; die Höhe von „An Base senden“ wird gerundet verglichen
   (55,99999…).
3. **„Tour exportieren“ unter dem Bildschirmrand** (Test): In der halben Stufe liegt der Knopf
   unterhalb des Bildschirms, und der Tipp traf nichts. `TracksUITests.testNoExportWhileRecording`
   zieht das Blatt vorher ganz hoch.
4. **Rast ohne Drosseln** (Test): Die Rast der Wiedergabe beginnt etwa 15 s nach dem Start und
   ist nach etwa 23 s vorbei; der Weg zur Seite „Aufzeichnung“ dauerte 14 s, der Test kam zu spät.
   `RecordingUITests.testRestWithoutThrottling` wählt „Aus“ jetzt vor dem Start der Aufzeichnung.
5. **Kegel und Hintergrund** (Test): `XCUIDevice.shared.press(.home)` lässt die App im Simulator
   von iOS 27 im Vordergrund. `LocationUITests.testHeadingCone` holt stattdessen die App
   „Einstellungen“ nach vorn.

**Wackelige Tests** (nicht geändert, keiner betrifft einen neuen Ablauf):

- `RecordingUITests.testSwitchActivityInBar`: in einem von drei Läufen gescheitert
  (Wartezeit 5 s für „Wandern ▾“).
- `MediaEditUITests.testDeletePhotoAsks`: in zwei von vier Läufen gescheitert, je an anderer
  Stelle: einmal kam die Rast nicht binnen 60 s (Foto und Sprachnotiz vorher dauern im Simulator
  lange), einmal traf der Tipp auf „Beenden“ nicht (Trefferpunkt {-1, -1}). Das passt zur
  Frage in Prüfung 3, ob „Beenden“ in der halben Stufe ohne Scrollen im Bild liegt.

## Prüfliste am Gerät

| Prüfung | Ergebnis |
|---|---|
| 1 Update über `main`: alles ist noch da | |
| 2 Karte | |
| 3 Aufzeichnung | |
| 4 Unterwegs-Daten | |
| 5 Untere Stufe | |
| 6 Die Reiter | |
| 7 Einstellungen | |
| 8 Blickrichtung | |
| 9 Kamera | |
| 10 Hell und dunkel | |
