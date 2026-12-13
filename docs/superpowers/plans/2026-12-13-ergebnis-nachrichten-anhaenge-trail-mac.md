# Ergebnis des Gerätetests: Nachrichten, Meilenstein 3b (Anhänge in Trail)

Stand: 2026-12-13 · Branch `feature/messages-attachments-trail`, geprüft ab `5ddc258` · Übergabe
`docs/superpowers/plans/2026-12-13-uebergabe-nachrichten-anhaenge-trail-mac.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2) und dem iPhone 13 Pro Max.
Trail und Sky als Build dieses Branchs über die installierten Apps gespielt (Daten bleiben).
Der Server meldet `"messages":true` und `"attachments":true`. Base auf dem Linux-Rechner neu
gebaut aus diesem Branch.

**Abweichend von der Prüfliste:** Statt `alex` lief auf iPhone und in Base das eigene Konto des
Testers; unten steht weiter `alex` dafür.

**Zusammenfassung (vorläufig):** Der unter Linux geschriebene Swift-Code baute beim ersten
Versuch ohne einen Übersetzungsfehler, auch `PictureFile.swift` gegen das echte ImageIO und alle
nur auf Schreibweise geprüften Seiten. Keine Stelle aus „Worauf der erste Build am ehesten stößt“
brauchte eine Änderung. Zwei UI-Tests fanden die Karte eines Punkts nicht (Kennung, nicht App);
am Gerät fiel auf, dass ein Tipp auf die Karte beim Wählen eines Punkts nichts tat. Beides
korrigiert.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | Bestanden. In `apps/trail/Generated/outdoor_core.swift` stehen `AttachmentInfo`, `PointInput`, `SentMessageTourInfo`, `TourPreviewInfo`, `TakenOverInfo`, `messageSendPicture/Point/Route/Tour(…)`, `messageTakeOver(id:)`, `setTrackCounts(id:counts:)`, `messageTextOk(text:hasAttachment:)`. |
| `xcodegen generate`, Build | Bestanden, ohne Änderung am Code. Keine Warnung in den Dateien dieses Branchs; nur die bekannten von `main` (z. B. `SheetModel.swift:135`, `collapsed`). |
| `PictureFileTests` | 10 von 10 bestanden, im ersten Lauf, auch `testJPEGLosesItsPlace` und `testHEICLosesItsPlace`. |
| `testATruncatedJPEG` | **`read, 800 x 600`**: iOS liest einen Teil des halben JPEG; der ginge hinaus. |
| `JPEGMetadataTests`, `AttachmentTextsTests`, `AttachmentRulesTests`, `MessageTextsTests`, `MessagesControllerTests`, `SendToControllerTests`, `SyncGraceTests`, `FullPicturesTests`, `TrackCountsTests`, `HeldFingerTests` | 152 von 152 bestanden, im ersten Lauf. |
| `AttachmentsUITests` | Erster Lauf 11 von 13: `testSendsAPoint` und `testSendsTheOwnPosition` scheiterten (siehe „Korrekturen“, 1). Danach 13 von 13. |
| `MessagesUITests` | 3 von 3 bestanden. |
| Unit-Tests (`ZeroGridTrailTests`) | 479 von 479 bestanden. |
| Alle UI-Tests (`ZeroGridTrailUITests`) | 135 von 137. `MapModeUITests.testChooseSectionOnMap` (Zeile 73, im Helfer `recordingSections`) und `RecordingUITests.testSwitchActivityInBar` (Zeile 165, „Wandern ▾“ nicht nach 5 s) scheiterten im vollen Lauf und waren danach einzeln grün. Beide spielen eine Aufzeichnung ab, der Branch ändert keinen von beiden: wackelnde Tests. |
| Build für das iPhone, `devicectl device install app` | Bestanden, als Update über die vorhandene App installiert. |
| Sky: `cargo tauri ios build --debug --target aarch64 --ci`, Installation | Bestanden, als Update installiert. |

## Korrekturen

1. **`ZeroGridTrailUITests/AttachmentsUITests.swift`, `testSendsAPoint` und
   `testSendsTheOwnPosition`:** Die Karte des Punkts stand in der App richtig da, aber unter iOS 27
   gibt es kein Element mit der Kennung `message-attachment-5`: Die Karte
   (`.accessibilityElement(children: .contain)` in `AttachmentCardView`) geht in ihrer Blase
   `message-5` auf, ihre Texte und Knöpfe stehen direkt darin. Die Tests suchen jetzt
   `app.otherElements["message-5"]`. An der App nichts geändert. (`f5b3e1b`)
2. **Ein Tipp auf die Karte wählt beim Wählen eines Punkts die Stelle** (Fund am Gerät, siehe
   Schritt 24). `Messages/MessageMapPage.swift`, `MessageMap.init`: Beim Wählen bekommt die schon
   vorhandene `RouteOverlay` ein `onTap`. Ein Tipp gilt wie ein Verschieben von Hand (`moved`,
   `choice.drag()`), und die Karte gleitet die getippte Stelle unter die Nadel
   (`setCenter(animated: true)`). Der Doppeltipp zum Vergrößern bleibt, weil `RouteOverlay` ihn
   abwartet. `testSendsAPoint` tippt jetzt neben die Nadel und prüft, dass der gesendete Punkt
   nicht mehr in der Mitte liegt; ohne die Korrektur scheitert er dort.

## Prüfliste am Gerät

### Update

1. **Update und Schema.** Bestanden.
2. **Alte Anhänge erscheinen.** Bestanden.

### Bilder

3. **Ein Bild quer, eines hoch, eines aus der Kamera.** Bestanden.
4. **Zurück.** Noch offen (braucht `kim` im Simulator).
5. **Das Kamerabild bleibt im Gespräch.** Bestanden.
6. **Mehrere Bilder.** Bestanden.
7. **Kein Aufnahmeort im verkleinerten Bild.** Bestanden.
8. **In voller Auflösung.** Bestanden.
9. **ProRAW.** Bestanden.
10. **Panorama.** Bestanden.

### App verlassen und ohne Netz

11. **Senden und sofort sperren.** Bestanden.
12. **Mehrere Bilder und die App verlassen.** Bestanden: Alle kamen an, ohne Trail zu öffnen.
13. **Eine abgelehnte Nachricht hält nichts wach.** Teilweise: „Nicht gesendet – Empfänger nicht
    erreichbar“ erschien wie erwartet. Der Haltepunkt in `end(pausing:)` (Trail aus Xcode) wurde
    nicht geprüft.
14. **Flugmodus.** Bestanden.

### Route, Tour, übernehmen

15. **Route hin und zurück.** Offen.
16. **Tour hin und zurück.** Offen.
17. **Tour über Mobilfunk.** Offen.
18. **Eine Tour mit vielen Fotos.** Offen.
19. **Gleiche Herkunft überall.** Offen.
20. **Statistik.** Offen.
21. **Ein gelöschtes Foto bleibt weg.** Offen.
22. **Der Absender löscht gleich.** Offen.
23. **Direkt an ein Base ohne Konto.** Offen.

### Karte und Punkte

24. **Punkt von der Karte.** Fund: Ein Tipp auf die Karte setzte keinen Punkt; die Nadel blieb in
    der Mitte, und nur Verschieben wählte die Stelle. Funktioniert, ist aber ungewohnt. Korrigiert
    (Korrekturen, 2); am Gerät noch einmal zu prüfen.
25. **Mein Standort.** Offen.
26. **Der Ausschnitt beim Ansehen.** Offen.
27. **Langer Druck auf die Hauptkarte.** Offen.
28. **Langer Druck während der Suche.** Offen.
29. **„Senden an …“ überall.** Offen.

### Daneben

30. **Während einer Aufzeichnung und einer Führung.** Offen.
31. **Konto weg bei offener Kartenseite.** Offen.
32. **Kleines iPhone.** Offen.
33. **Hell und dunkel, in ganz Trail und in Sky.** Offen.
