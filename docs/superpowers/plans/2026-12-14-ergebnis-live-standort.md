# Ergebnis des Gerätetests: Nachrichten, Meilenstein 4 (Live-Standort)

Stand: 2026-12-14 · Branch `feature/live-location`, geprüft ab `5052e88` · Übergabe
`docs/superpowers/plans/2026-12-14-uebergabe-live-standort.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2). Der Server meldet
`"live":true` (dazu `"messages":true`, `"attachments":true`). Das iPhone bleibt bis nach Schritt 1
der Prüfliste auf dem alten Trail (3b).

**Zusammenfassung:** Der unter Linux geschriebene Swift-Code baute beim ersten Versuch ohne
einen Übersetzungsfehler und ohne neue Warnung. Keine Stelle aus „Worauf der erste Build am
ehesten stößt“ brauchte eine Änderung, auch nicht `isEnabled = false` in `LiveOverlay.swift`.
Alle Tests liefen im ersten Lauf grün. Nebenbei zwei kleine Änderungen am Aussehen, die nicht
zum Meilenstein gehören (siehe „Nebenbei“).

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | Bestanden. In `outdoor_core.swift` stehen `LiveInfo`, `LivePositionInfo`, `liveStart`, `liveStop`, `liveStatus`, `liveEnding`, `liveWatch`, `livePositions`, `onLive` (und `onLivePositions`). |
| `xcodegen generate`, Build | Bestanden, ohne Änderung am Code. Keine Warnung in den Dateien dieses Branchs; nur die bekannten von `main` (z. B. `SheetModel.swift:135`, `collapsed`). |
| `LiveTextsTests`, `LiveRulesTests`, `LiveControllerTests`, `LocationServiceTests`, `RouteHereFlowTests` | 12 + 7 + 41 + 19 + 14 = 93 bestanden, im ersten Lauf. |
| `AttachmentRulesTests`, `AttachmentTextsTests`, `MessageTextsTests`, `MessagesControllerTests` | 39 + 14 + 15 + 56 = 124 bestanden. |
| `LiveUITests` | 5 von 5 bestanden, im ersten Lauf. |
| `MessagesUITests`, `AttachmentsUITests` | 3 von 3 und 13 von 13 bestanden. |
| Unit-Tests (`ZeroGridTrailTests`) | 555 von 555 bestanden. |
| Alle UI-Tests (`ZeroGridTrailUITests`) | Alle bestanden, im ersten Lauf; diesmal wackelten auch `MapModeUITests.testChooseSectionOnMap` und `RecordingUITests.testSwitchActivityInBar` nicht. |

## Korrekturen

Keine am Live-Standort.

## Nebenbei

Zwei Wünsche, die mit dem Meilenstein nichts zu tun haben:

1. **Dünnerer, leiserer Rahmen um gesendete Anhänge** (Touren, Routen, Punkte, Bilder).
   `Messages/ChatPage.swift`: Die Blase legt nur noch 2 statt 4 pt um die Karte. Eigene Anhänge
   stehen nicht mehr auf dem vollen Akzent, sondern auf `ZG.Color.selected` mit einer dünnen
   Linie im Akzent (40 %); ein Text unter dem Anhang steht dort in `ZG.Color.text`. Eigene
   Textnachrichten bleiben im Akzent. `Messages/AttachmentViews.swift`: Ecken von Karte und Bild
   16 statt 14, passend zum schmaleren Ring.
2. **Der vierte Reiter heißt „Optionen“** statt „Einstellungen“ (`Sheet/SheetModel.swift`), damit
   das Wort nicht an den rechten Rand gedrückt wird. Die Seite selbst heißt weiter
   „Einstellungen“; die Tests finden den Reiter über `tab-settings`.

## Prüfliste am Gerät

Aufbau: **iPhone** mit Trail und `alex`, **Simulator** mit Trail und `kim`, **Base** mit `alex`.

1. **Altes Trail (3b) bekommt eine Live-Nachricht.**
   - Ergebnis: **bestanden.** `kim` (Simulator, neues Trail) sendete über „+“ → „Live-Standort“ an
     `alex` (17:31, „1 Stunde“), schrieb einen Text und beendete mit „Beenden“ (17:34). Im neuen
     Trail: Leiste „Du sendest deinen Standort an … · noch 1 h“, danach die Zeilen „Du:
     Live-Standort gestartet · 17:31, bis 18:31“ und „Du: Live-Standort beendet · 17:34“. Das alte
     Trail auf dem iPhone stürzte nicht ab und zeigte zweimal „Anhang“ mit „Diese Version von Trail
     kann ihn nicht zeigen.“, dazu den Text. Die Antwort vom iPhone kam bei `kim` an (17:35).
2. **Update.**
   - Ergebnis: **bestanden.** Als Update über die vorhandene App installiert (`devicectl device
     install app`). Konto, Touren, Routen und Gespräche sind da; aus den beiden Anhängen von
     Schritt 1 sind die leisen Zeilen „Kim: Live-Standort gestartet …“ und „… beendet …“ geworden.
     Der schmalere Rahmen um Anhänge und der Reiter „Optionen“ passen auch auf dem iPhone.
3. **Vom iPhone senden.**
   - Ergebnis: **bestanden.** Oben in „Nachrichten“ → „Live-Standort“ → Kim → „1 Stunde“ →
     „Senden“ (17:41). Bei `kim` (Simulator) nach wenigen Sekunden: Zeile „Stephan: Live-Standort
     gestartet · 17:41, bis 18:41“, der feste Knopf „Live-Standort · gerade eben, bis 18:41“ mit „Auf
     Karte“, das Zeichen neben dem Namen in der Liste und der Punkt „S · Stephan · gerade eben“ auf
     der Karte (der Knopf führt hin und stellt ihn in die Mitte). Beobachtung: Die Zeile vom Beginn
     zählt in der Liste als ungelesen („1“).
4. **Zum iPhone und zu Base.**
   - Ergebnis: **bestanden.** `kim` sendete aus dem Gespräch über „+“ → „Live-Standort“ (Stephan
     schon angehakt) mit City Run. iPhone und Base zeigen den Punkt, er wandert weiter, das Alter
     steht bei „gerade eben“. Nebenbei: Nach dem Beenden der App (Treiber) und neuem Öffnen stand die
     Leiste wieder da („noch 59 min“) und es wurde weiter gemeldet.
5. **Knopf, Punkt und „Route hierher“.**
   - Ergebnis: **bestanden** auf iPhone und in Base. `kim` lief durch `isarwinkel-achensee`
     (`simctl location … start`).
6. **Alter und Ende.**
   - Ergebnis: **bestanden.** Trail im Simulator beendet (18:13, `simctl terminate`): iPhone und Base
     zeigten weiter die letzte Position, das Alter wuchs, ab 5 Minuten waren Punkt und Knopf blasser.
     Wieder geöffnet (18:21): Leiste von selbst zurück („noch 22 min“), der Punkt wurde frisch.
     „Beenden“ (18:23): Punkt, Knopf und Zeichen verschwanden, „Kim: Live-Standort beendet · 18:23“
     steht im Gespräch.
