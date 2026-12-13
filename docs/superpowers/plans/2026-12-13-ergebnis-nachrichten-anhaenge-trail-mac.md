# Ergebnis des Gerätetests: Nachrichten, Meilenstein 3b (Anhänge in Trail)

Stand: 2026-12-13 · Branch `feature/messages-attachments-trail`, geprüft ab `5ddc258` · Übergabe
`docs/superpowers/plans/2026-12-13-uebergabe-nachrichten-anhaenge-trail-mac.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2) und dem iPhone 13 Pro Max.
Trail und Sky als Build dieses Branchs über die installierten Apps gespielt (Daten bleiben).
Der Server meldet `"messages":true` und `"attachments":true`. Base auf dem Linux-Rechner neu
gebaut aus diesem Branch.

**Abweichend von der Prüfliste:** Statt `alex` lief auf iPhone und in Base das eigene Konto des
Testers; unten steht weiter `alex` dafür. `kim` lief im Simulator, gesteuert von einem
Wegwerf-UI-Test (anmelden, Befehlsliste abarbeiten, Bildschirm und Elementbaum ablegen), der nicht
Teil des Branchs ist. Im Simulator liegt keine Region: Karten erscheinen dort ohne Hintergrund.

**Zusammenfassung:** Der unter Linux geschriebene Swift-Code baute beim ersten Versuch ohne
einen Übersetzungsfehler, auch `PictureFile.swift` gegen das echte ImageIO und alle nur auf
Schreibweise geprüften Seiten. Keine Stelle aus „Worauf der erste Build am ehesten stößt“
brauchte eine Änderung. Vier Korrekturen: eine Kennung in zwei UI-Tests (nicht die App), ein Tipp
auf die Karte wählt jetzt den Punkt, der Ausschnitt einer Tour richtet sich nach ihrer Linie, und
ein groß geöffnetes Bild schaltet das helle Aussehen nicht mehr auf dunkel. Von der Prüfliste
bestanden 1–3, 5–12, 14–30 und 33; 13 teilweise (ohne Haltepunkt); nicht geprüft 4, 31 und 32.
Ein Wunsch für später: Fotos und Notizen in der Liste „Tour …“.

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

## Wünsche

- **Fotos und Notizen in der Liste „Tour …“** (beim Senden): Neben Datum, Sportart und Länge
  sollte jede Tour zeigen, ob und wie viele Fotos, Textnotizen und Sprachnotizen sie hat. Bisher
  sieht man das erst nach dem Senden, an der Karte im Gespräch. Ist der Platz knapp: je ein
  Zeichen (Bild, Text, Mikrofon) mit der Zahl. (Die Übergabe sagt dazu: „Die Liste nennt keine
  Zahl der Fotos.“)

3. **Der Ausschnitt einer Tour richtet sich nach ihrer Linie** (Fund in Schritt 16).
   `Messages/AttachmentRules.swift`: neu `MapArea(line:dots:)`, das nur die Linie nimmt und die
   Fotos und Notizen nur, wenn es keine Linie gibt. `Messages/MessageMapPage.swift`, `draw(_:)`,
   nimmt es für Touren. Fotos weit daneben erreicht man durch Verschieben. Die Punkte der Fotos
   bleiben über der Linie (Wunsch des Testers). Test: `AttachmentRulesTests`,
   `testTheLineOfATourDecidesTheArea`.

4. **Ein Bild groß zu öffnen schaltet das helle Aussehen nicht mehr auf dunkel** (Fund des
   Testers). Im hellen Aussehen wurde nach dem Öffnen eines Bildes im Gespräch die
   Nachrichtenseite dunkel und blieb es, bis man das Gespräch verließ. Ursache:
   `.preferredColorScheme(.dark)` an `MessageImagePage` (`Messages/PicturePages.swift`) gilt auch
   für die Präsentation darunter und wird nach dem Schließen nicht zurückgenommen. Ebenso am
   großen Foto einer Tour (`Media/PhotoViewer.swift`). Beide setzen jetzt
   `.environment(\.colorScheme, .dark)` und `.toolbarColorScheme(.dark, for: .navigationBar)`.
   Im Simulator geprüft (Foto einer Tour groß öffnen und schließen: das Blatt bleibt hell), am
   iPhone vom Tester bestätigt.
   `testLooksAtWhatCame`, `MediaUITests` und `MediaEditUITests` grün;
   `MediaEditUITests.testDeletePhotoAsks` scheiterte einmal im Aufbau (Zeile 12, wie am
   2026-12-11 `testInsertImageFromLibrary`) und war einzeln grün.

## Prüfliste am Gerät

### Update

1. **Update und Schema.** Bestanden.
2. **Alte Anhänge erscheinen.** Bestanden.

### Bilder

3. **Ein Bild quer, eines hoch, eines aus der Kamera.** Bestanden.
4. **Zurück.** Nicht geprüft (ein Bild von `kim` an `alex`; Bilder von `alex` an `kim` und aus Base liefen in Schritt 3).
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

15. **Route hin und zurück.** Bestanden. Hinweg (`alex` → `kim`, Route „MTB + Skitour …“, 37,7 km):
    „Ansehen“ zeigt die Linie frei zwischen den Feldern; zurück steht das Gespräch an derselben
    Stelle; „Übernehmen“ → „✓ Übernommen“, „Öffnen“; „Öffnen“ zeigt den Reiter „Routen“, die
    Zeile aufgeklappt und oben, mit „Übernommen von alex“. Die vorher vorhandene Route von `kim` ist
    unverändert. Rückweg: `kim` sendet die übernommene Route über „Senden an …“ in ihrer Zeile an
    `alex` (das Blatt zeigt Route, Kontakte und Textfeld; „An alex gesendet“, schließt von selbst).
    Auf dem iPhone angekommen, übernommen und geöffnet.
16. **Tour hin und zurück.** Bestanden nach Korrektur 3. Erster Versuch mit einer Tour ohne Strecke (0 m, 1 min,
    ohne Fotos und Notizen; deshalb stehen unter dem Titel nur „Wandern“ und keine Länge): `kim`
    „Ansehen“ öffnet die Kartenseite mit „Tour von alex: …“ und „Übernehmen“. Sie bleibt leer, weil
    im Simulator keine Region liegt und die Tour keine Linie hat. „Übernehmen“: Unter der
    Nachricht steht „✓ Übernommen“ und „Öffnen“. „Öffnen“ zeigt die Tour im Reiter „Touren“ mit
    „Übernommen von alex“, „Zählt in meiner Statistik“ aus, Distanz 0 m.
    Zweiter Versuch mit einer echten Tour (4,7 km, 842 hm, 15 Fotos, 2 Notizen, mit Fotos und
    Notizen gesendet): „Übernehmen“ → „✓ Übernommen“; „Öffnen“ zeigt die Tour auf der Hauptkarte
    (Linie vollständig) und im Blatt mit „Übernommen von alex“, Statistik aus, 4,69 km.
    **Fund beim „Ansehen“:** Die Kartenseite zeigt die Punkte der Fotos, aber die Linie ist nicht
    zu sehen. Zwei Fotos haben ihren Ort weit weg von der Tour (eines etwa 40 km nördlich, eines
    etwa 25 km östlich); der Ausschnitt nimmt alle Fotos mit und ist darum so weit, dass die
    Tour nur noch etwa 20 Punkte groß ist und unter dem Haufen der übrigen Fotos liegt (die
    beiden Fotos stammen aus einem früheren Test, aus der Mediathek). Korrigiert (Korrekturen, 3).
    Danach dieselbe Tour noch einmal mit Fotos: Die ganze Linie steht frei im Bild, die Punkte der
    Fotos liegen darauf. Ohne Fotos gesendet: „Wandern · 4,7 km · 842 hm“, übernommen und
    geöffnet wie oben. Rückweg: `kim` sendet die übernommene Tour mit Fotos über „Senden an …“ an
    `alex` (Schalter „mit Fotos und Notizen“ an; „An alex gesendet“, schließt von selbst). Auf dem
    iPhone angekommen, übernommen und geöffnet, auch „Öffnen“ bei schon gewählter Tour.
17. **Tour über Mobilfunk.** Bestanden (zweiter Versuch). Erster Versuch nicht aussagekräftig: Die Tour von `kim` hatte die 15
    Fotos, die das iPhone schon hatte (es war dieselbe Tour aus Schritt 16). Trail erkennt
    Dateien an ihrem Inhalt und lädt sie nicht noch einmal; es fehlte also nichts. Zweiter
    Versuch: `kim` fügt drei Beispielfotos des Simulators in die Tour ein und sendet sie (alle
    Dateien bei `kim` hochgeladen). Auf dem iPhone (Mobilfunk, VPN, Schalter für Mobilfunk aus)
    lief alles wie beschrieben.
18. **Eine Tour mit vielen Fotos.** Bestanden. `alex` sendet eine Tour mit 34 Fotos; während die
    Fotos hochgehen, kommen „Test“ (`alex` → `kim`) und „Antwort Schritt 18“ (`kim` → `alex`)
    sofort an. (Ein erster Versuch während Schritt 17 zählte nicht, weil keine Fotos unterwegs
    waren.)
19. **Gleiche Herkunft überall.** Bestanden.
20. **Statistik.** Bestanden.
21. **Ein gelöschtes Foto bleibt weg.** Bestanden.
22. **Der Absender löscht gleich.** Bestanden. `alex` sendet eine Tour (1,7 km, 1 Notiz) und löscht
    die Nachricht gleich danach „Bei mir löschen“ (beim ersten Versuch zu langsam, darum zweimal
    gesendet). Bei `kim` kommen beide an; die gelöschte übernimmt `kim`: „✓ Übernommen“ ohne
    „… fehlen noch“, die Notiz ist da, „Übernommen von alex“.
23. **Direkt an ein Base ohne Konto.** Bestanden.

### Karte und Punkte

24. **Punkt von der Karte.** Bestanden nach der Korrektur. Fund im ersten Durchgang: Ein Tipp auf die Karte setzte keinen Punkt; die Nadel blieb in
    der Mitte, und nur Verschieben wählte die Stelle. Funktioniert, ist aber ungewohnt. Korrigiert
    (Korrekturen, 2); danach am iPhone geprüft: Ein Tipp wählt die Stelle.
25. **Mein Standort.** Bestanden.
26. **Der Ausschnitt beim Ansehen.** Bestanden.
27. **Langer Druck auf die Hauptkarte.** Bestanden.
28. **Langer Druck während der Suche.** Bestanden.
29. **„Senden an …“ überall.** Bestanden.

### Daneben

30. **Während einer Aufzeichnung und einer Führung.** Bestanden.
31. **Konto weg bei offener Kartenseite.** Nicht geprüft (braucht eine zweite Base mit `kim`). Die
    Logik ist in `MessagesControllerTests` abgedeckt (`testAWishEndsWithTheAccount`,
    `testSignedOutShowsNothing` und die Fälle aus `7bf03bc`); offen bleibt nur, ob SwiftUI die
    offene Kartenseite dabei sauber schließt.
32. **Kleines iPhone.** Nicht geprüft.
33. **Hell und dunkel, in ganz Trail und in Sky.** Bestanden.
