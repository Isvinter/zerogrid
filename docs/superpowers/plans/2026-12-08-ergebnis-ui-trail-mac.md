# Ergebnis des Gerätetests: UI-Runde, Meilenstein 4 (Trail)

Stand: 2026-12-09 · Branch `feature/ui-trail`, geprüft ab `df1b5e4` · Übergabe
`docs/superpowers/plans/2026-12-08-uebergabe-ui-trail-mac.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2) und dem iPhone 13 Pro Max.
Trail als Build dieses Branchs über die installierte App von `main` gespielt (Daten blieben).
Server, Base und Sky unverändert (`main`).

**Zusammenfassung:** Der unter Linux geschriebene Swift-Code baute beim ersten Versuch ohne
einen Übersetzungsfehler; keine der Stellen aus „Worauf der erste Build am ehesten stößt“
brauchte eine Änderung. Von 333 Tests scheiterten im ersten Lauf 7 UI-Tests: einer zeigte einen
echten Fehler der App („An Base senden“ zu niedrig), die anderen sechs lagen am Test. Am Gerät
bestanden alle zehn Prüfungen, Prüfung 3 nach einer Korrektur: In der halben Stufe verdeckte das
Blatt die Reihe Foto · Sprachnotiz · Text und den Standort-Knopf. Nicht geprüft: die Bedienung
durch eine zweite Person (wird nachgereicht) und der Auslöser bei 48 Megapixeln. Offen für später:
Im Querformat verdeckt das Blatt die Karte, wie schon auf `main`.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | Bestanden; `tripStatus(nowMs:)` steht in `apps/trail/Generated/`. |
| `xcodegen generate`, Build | Bestanden, ohne Änderung am Code. Nur Warnungen, die es schon auf `main` gab (`allowBluetooth`, nachlaufende Schließungen in `SearchControllerTests`). |
| `apps/trail/scripts/test.sh`, erster Lauf | 326 bestanden, 7 gescheitert (siehe Korrekturen). |
| `apps/trail/scripts/test.sh`, nach den Korrekturen 1–5 | 331 bestanden, 2 gescheitert; beide wackeln (siehe unten), die 7 aus dem ersten Lauf sind grün. |
| `apps/trail/scripts/test.sh`, nach Korrektur 6 (335 Tests mit dem neuen) | 331 bestanden, 4 gescheitert: `testHeadingCone` (Korrektur 5 neu gefasst, danach dreimal grün) und drei Tests mit der Rast der Wiedergabe (`MediaEditUITests.testEditTranscribedText`, `testInsertImageFromLibrary`, `TracksUITests.testDetailListsSections`), die einzeln wiederholt grün waren; während dieses Laufs lief ein zweiter Simulator. |
| Build für das iPhone, `devicectl device install app` | Bestanden, als Update über `main` installiert; nach Korrektur 6 noch einmal. |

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
   „Einstellungen“ nach vorn und wartet, bis sie vorne ist. Den Zustand von Trail fragt er nicht
   mehr: Der blieb manchmal auf „runningForeground“ stehen, obwohl das Bildschirmfoto die
   Einstellungen vorne zeigte.
6. **Die halbe Stufe verdeckte die Reihe über dem Blatt** (Fehler der App, Prüfung 3).
   `SheetLayout.bottomInset` setzte die Reihe in der halben Stufe auf die halbe Höhe des
   Kartenbereichs (ohne den oberen sicheren Rand) + 10 pt; die Stufe `.medium`, deren Höhe iOS
   bestimmt, reicht aber höher (im Simulator: Griff bei y = 411, Reihe bis y = 458). Die halbe
   Stufe hat jetzt eine eigene Höhe wie die untere: `.height(0,45 × Bildschirmhöhe)`, die die Karte
   beim Erscheinen setzt (`SheetModel.halfHeight`, `halfDetent`, `setScreenHeight`), und die
   Reihe steht über `halfHeight + 10 + sicherer Rand unten`. Geändert:
   `Sheet/SheetModel.swift`, `Sheet/TrailSheet.swift`, `Map/MapScreen.swift`,
   `SheetLayoutTests`. Neuer UI-Test `RecordingUITests.testMediaRowAboveTheSheet`: Foto,
   Sprachnotiz, Text und Standort liegen in der unteren und der halben Stufe über dem Griff; gegen
   den alten Code scheitert er genau daran (458 > 411).

**Wackelige Tests** (nicht geändert, keiner betrifft einen neuen Ablauf):

- `RecordingUITests.testSwitchActivityInBar`: in einem von drei Läufen gescheitert
  (Wartezeit 5 s für „Wandern ▾“).
- Die Tests über `XCUIApplication.recordingSections` (`MediaEditUITests`,
  `TracksUITests.testDetailListsSections`): Sie warten bis zu 60 s auf die Rast der Wiedergabe,
  die nur einmal kommt; dauert davor etwas lange (Foto und Sprachnotiz im Simulator, ein zweiter
  Simulator), ist sie vorbei. `testDeletePhotoAsks` scheiterte in zwei von vier Läufen, einmal
  daran, einmal am Tipp auf „Beenden“ (Trefferpunkt {-1, -1}, vor Korrektur 6). Einzeln
  wiederholt waren alle grün.

## Prüfliste am Gerät

| Prüfung | Ergebnis |
|---|---|
| 1 Update über `main`: alles ist noch da | **Bestanden** (2026-12-09). Kopplung mit Base, Serveradresse, Konto, Regionen (auch die ausgeblendete), Routen, Touren, Hell/Dunkel, Relief, die Werte für die Rast und die Schalter der Navigation sind erhalten und unter „Einstellungen“ zu finden. |
| 2 Karte | **Bestanden** (2026-12-09). Suche oben, „Wegpunkte / Abschnitte“ darunter, Standort und Kamera rechts; nichts verdeckt Notch oder Griff; beide Reihen sind bei ganz hochgezogenem Blatt und bei offener Suche weg; Routenende und Suchtreffer liegen frei über dem Blatt. Der Standort-Knopf über der offenen Tastatur passt so. |
| 3 Aufzeichnung | **Bestanden nach Korrektur** (2026-12-09). Start aus dem Blatt, Reihe in der unteren Stufe über dem Blatt mit Lücke, mit Handschuh gut zu treffen, Sprachnotiz halten und Tippen–Tippen, „Stopp“ bei hochgezogenem Blatt: alles wie gewollt. **Fund:** In der halben Stufe verdeckte das Blatt die Reihe Foto · Sprachnotiz · Text und den Standort-Knopf. Korrigiert (Korrektur 6) und am Gerät nachgeprüft: Die Reihe wandert in der halben Stufe mit und bleibt sichtbar; „Pause“ und „Beenden“ liegen ohne Scrollen im Bild. |
| 4 Unterwegs-Daten | **Bestanden** (2026-12-09). (a) Beim Aufzeichnen sechs Kacheln mit plausiblen Werten; (b) bei Führung ohne Aufzeichnung beginnt der Zähler mit der Führung, „Noch bis Ziel“ und „Ankunft etwa“ stimmen mit der Führungsleiste; (c) beides zugleich mit „Unterwegs \| Route“, das Blatt bleibt beim Start der zweiten Sache ruhig; (d) „Anpassen“ wählt, sortiert und behält die Auswahl nach einem Neustart. Das Zahlenformat („1.284 m“, „7,30 km“) passt. |
| 5 Untere Stufe | **Bestanden** (2026-12-09). Die Zeile mit Profil, Führen, Rückgängig, Leeren und Aufzeichnen passt auf dem iPhone 13 Pro Max (ein schmaleres iPhone war nicht zur Hand). Ein Ziel außerhalb der geladenen Region: Der rote Hinweis oben auf der Karte kommt und ist in der unteren Stufe nicht zu übersehen. Anmerkung: Wegpunkte im Wasser oder (Auto) in einer Felswand lassen keine Route misslingen; das Routing legt den Wegpunkt auf den nächsten Weg, wie schon vor dieser Runde. |
| 6 Die Reiter | **Bestanden** (2026-12-09). Routen (Aufklappen, Laden, Umbenennen, Löschen, Wischen), Touren (Ansehen, An Base senden, Löschen mit Rückfrage), Karten (Laden mit Fortschritt und Abbrechen, Aktualisieren, Ausblenden/Einblenden, Löschen, Verweis ohne Verbindung) und die offene Zeile beim Laden im Hintergrund. Ein zweiter Tipp auf eine aufgeklappte Zeile klappt sie wieder zu. Nach Trennen der Kopplung mit Base: „An Base senden“ aus einer geöffneten Tour zieht die Reiter mit „Verbindungen“ darüber, und die App verhält sich wie gewünscht. Hinweis für spätere Prüflisten: Die Reiter über einer geöffneten Tour gibt es nur über diesen Verweis ohne Kopplung; der Weg dorthin gehört in die Prüfung. |
| 7 Einstellungen | **Bestanden** (2026-12-09). Alle sieben Seiten, jeder Regler wirkt und bleibt nach einem Neustart; Zurück heißt „Einstellungen“; die Seite der Kacheln scrollt, ohne dass das Blatt rutscht; Kopplungscode (neu gekoppelt per QR) und Konto-Code landen auf der richtigen Seite; der Reiter öffnet sich auf der zuletzt offenen Seite, das passt so. |
| 8 Blickrichtung | **Bestanden** (2026-12-09). Der Kegel folgt dem iPhone, auch bei gedrehter Karte, verschwindet ohne verlässlichen Kompass, wird nicht abgeschnitten, hat den Akzent und bleibt nach einer animierten Drehung richtig; im Hintergrund kein Kompass. **Fund (Querformat):** Die Karte ist im Querformat ganz verdeckt: Der Bildschirm ist schwarz, oben links stehen nur „Tippen auf die Karte setzt einen Wegpunkt.“, die Sportart und rechts „Aufzeichnen“; kein Standortpunkt. Siehe „Offene Funde“. |
| 9 Kamera | **Bestanden** (2026-12-09), alle Unterpunkte: Fotos hintereinander, Zoomstufen, Zwei-Finger-Zoom, Front- und Rückkamera, „Fertig“, mit und ohne Aufzeichnung; Querformat; Schließen während des Speicherns; schnelle Folge vor „Beenden“; Unterbrechung; gesperrter Auslöser; Zugriff verweigert. Auflösung: Das iPhone 13 Pro Max nimmt 12 MP auf, die Frage nach 48 MP stellte sich nicht; die volle Auflösung bleibt. Auf einem Pro-Modell mit 48 MP ist der Auslöser noch nicht geprüft. |
| 10 Hell und dunkel | **Bestanden** (2026-12-09). In beiden Darstellungen alles lesbar; dunkel reines Schwarz mit dünnem Rand, Knöpfe und Kacheln als solche zu erkennen. **Nicht geprüft:** die Bedienung durch eine zweite Person, die Trail nicht kennt; wird wie bei Base nachgereicht. |

## Offene Funde

- **Querformat der Karte** (Prüfung 8): Im Querformat verdeckt das Blatt die ganze Karte. iOS
  zeigt ein Blatt mit Stufen auf dem iPhone im Querformat über die volle Höhe; das Blatt war
  auf `main` schon so gebaut und das Querformat schon erlaubt. Entscheidung (2026-12-09): für
  später notiert, nicht in diesem Meilenstein. Wege: Trail nur im Hochformat (dann dreht sich
  auch die Kameraansicht nicht mehr) oder ein eigenes Querformat, etwa das Blatt als Seitenleiste.
  Bekannt ist dazu schon der Kegel, der im Querformat 90° daneben zeigt. Gegengeprüft im
  Simulator mit einem Wegwerf-Test, der Trail ins Querformat dreht: Auf `main` und auf diesem
  Branch füllt das Blatt den Bildschirm, nur seine obere Zeile ist zu sehen, keine Karte.
