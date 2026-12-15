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

3. **Ein Tipp auf die Leiste öffnet „Live-Standort senden“** (Wunsch am Gerät, Schritt 7). Bisher
   ging es zu den Empfängern nur über Nachrichten → Gespräch → „+“ → „Live-Standort“. Jetzt ist der
   Textteil der Leiste ein Knopf (`live-change`, VoiceOver-Hinweis „Empfänger und Dauer ändern“). Er
   öffnet dasselbe Blatt mit den bisherigen Empfängern, auf jeder Seite mit Leiste und über der
   Karte. `Live/LiveViews.swift`, `LiveChanger`: Das Blatt wird über die vorderste Seite gelegt
   (`UIHostingController`), weil die Karte ihr Blatt immer zeigt und ein `.sheet` der Leiste dort
   nicht erschiene. Das Aussehen (hell/dunkel) kommt von der Seite davor. Auf dem Blatt selbst
   öffnet die Leiste nichts (`liveChangeable`). Neuer Test
   `LiveUITests.testTheBarOpensTheSheet`: über einem Gespräch und über der Karte, „Abbrechen“ dort
   beendet nichts, eine zweite Person dazu.

4. **Die Leiste über dem Export einer Tour lag auf der Statusleiste** (Schritt 26). Ganz hochgezogen
   reicht das Blatt mit dem Fenster von iOS bei iOS 27 bis an den oberen Rand und hat dort keinen
   sicheren Bereich; die Leiste stand auf Uhr, WLAN und Akku. `Live/LiveViews.swift`,
   `ClearOfStatusBar`: Über einer Seite von iOS (`liveBarAbove`) rückt die Leiste so weit nach unten,
   wie die Statusleiste in sie hineinragt; der Hintergrund reicht bis oben. Neuer Test
   `LiveUITests.testTheBarAboveTheExportIsBelowTheStatusBar` (ohne die Änderung rot, „Beenden“ bei
   y = 5 und nicht antippbar). `LiveUITests`, `TracksUITests`, `AttachmentsUITests`: 8 + 28 bestanden.

5. **Quer gehalten war „Beenden“ nicht zu sehen** (Schritt 27). `Sheet/TrailSheet.swift`,
   `coversLiveBar`: Bei wenig Höhe (iPhone quer) zeigt das Blatt die Leiste jetzt bei jeder Stufe,
   nicht nur bei halbem Blatt. Neuer Test `LiveUITests.testTheBarShowsOnAnIPhoneOnItsSide` (ohne die
   Änderung rot, mit ihr grün, auf dem iPhone SE). Alle UI-Tests: 145, davon 23 übersprungen und 5
   rot. Keiner davon kommt von dieser Änderung. `MediaEditUITests.testDeletePhotoAsks` und
   `TracksUITests.testDetailListsSections` waren einzeln grün. `RecordingUITests.testSwitchActivityInBar`
   wackelt wie früher, einmal grün, einmal rot. `RoutesUITests.testSaveButtonsReachableAtHalfStep`
   ist auch mit dem App-Stand von `5e27a7f` rot, liegt also an Test oder Simulator.
   `RegionsUITests.testTypedAddress` scheitert ohne `SHARE_URL`, weil `URL(string: "")` schon vor der
   Prüfung zum Überspringen `nil` ergibt. Alle drei sind fürs Erste nur notiert.

## Beobachtungen für die Linux-Seite

- **Ersetzen schreibt „beendet“ und „gestartet“ an alle, auch an die, die bleiben.** `begin_live`
  in `crates/core-app/src/live/mod.rs` beendet das laufende Senden mit `LiveEnd::Stopped` und
  beginnt ein neues. Bei `kim`, der Empfänger blieb, standen so zweimal je zwei Zeilen zur selben
  Minute („Stephan: Live-Standort beendet · 18:39“, „… gestartet · 18:39, bis 19:39“). Für wen
  herausfällt, ist „beendet“ richtig; für die Übrigen wäre wohl eine Zeile „geändert“ oder nur die
  neue Zeile „gestartet“ ruhiger. Nicht geändert, weil Kern und Rust-Tests unter Linux laufen.
  **Unter Linux geändert:** Wer beim Ersetzen bleibt, bekommt nur noch „gestartet“ mit dem neuen
  Ende; „beendet“ geht nur an die, die herausfallen (`begin_live`, Test
  `a_new_start_tells_only_those_left_out_that_it_ended`). Nicht noch einmal am Gerät geprüft.
- Die Zeile vom Beginn zählt in der Liste als ungelesen.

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
7. **Mehrere Empfänger, ein dritter sieht nichts.**
   - Ergebnis: **bestanden.** Nur an `kim`: bei `lea` (zweite Base) weder Punkt noch Nachricht, bei
     `kim` Zeile und Knopf. Lea dazu: Leiste mit „und 1 weitere Person“, `lea` sieht den Punkt, bei
     `kim` läuft es weiter. Ohne Lea ersetzt: bei `lea` ist der Punkt weg, bei `kim` bleibt er („bis
     19:41“). Siehe die Beobachtung zum Ersetzen oben, und den Wunsch „Tipp auf die Leiste“.
8. **Gesperrt, 30 Minuten zu Fuß.**
   - Akku vorher / nachher, Dauer: 94 % / 93 %, etwa 21:04 bis 21:35 (iPhone 13 Pro Max, Akku rund
     6 Jahre alt). Keine Aufzeichnung dabei.
   - Ergebnis: **bestanden.** „4 Stunden“ an `kim` über einen Tipp auf die Leiste (Ersetzen, „bis
     01:04“), gesperrt, eingesteckt. `kim` (Simulator) schaute alle 5 Minuten nach (21:07, 21:12,
     21:17, 21:22, 21:27, 21:32): Der Knopf im Gespräch und der Punkt auf der Karte zeigten jedes Mal
     „gerade eben“. Dem Weg folgen ließ sich im Simulator nicht prüfen, weil dort für die Gegend keine
     Karte liegt (der Punkt steht auf Schwarz).
9. **Gleich nach „Senden“ sperren.**
   - Ergebnis: **bestanden.** Über die Leiste „1 Stunde“ an `kim`, „Senden“ und sofort gesperrt
     (21:39), das iPhone blieb liegen. Bei `kim`: Zeilen „Stephan: Live-Standort beendet · 21:38“ und
     „… gestartet · 21:39, bis 22:39“. Der Knopf zeigte um 21:39 „gerade eben“, um 21:41 „vor 1 min“
     (liegendes iPhone, gedrosselt), um 21:43 wieder „gerade eben“; also unter 2 Minuten.
10. **Beim Ersetzen sperren.**
    - Ergebnis: **bestanden.** Während „1 Stunde“ (bis 22:39) lief: „4 Stunden“, „Senden“, sofort
      gesperrt. Bei `kim`: „Stephan: Live-Standort beendet · 21:43“ und „… gestartet · 21:44, bis
      01:44“. Der Knopf zeigte das neue Ende: um 21:44 „gerade eben, bis 01:44“, um 21:46 „vor 1 min“,
      um 21:48 „gerade eben“.
11. **Gesperrt und stillliegend über das Ende hinaus.**
    - Ergebnis: **bestanden.** „1 Stunde“ an `kim` (21:50, bis 22:50), gesperrt, auf dem Tisch, ohne
      Aufzeichnung. `kim` sah alle 10 Minuten nach (21:51 bis 22:41): jedes Mal „gerade eben“. Um 22:51
      und 23:01 war der Knopf weg, ohne Zeile „beendet“. Am iPhone, ohne es vorher anzufassen: das
      Ortungszeichen von iOS war aus. Trail geöffnet: „Dein Live-Standort ist abgelaufen.“, ein Tipp
      blendete es aus.

### Netz und Neustart

12. **Flugmodus unterwegs.**
    - Ergebnis: **bestanden.** „1 Stunde“ an `kim` (08:11, bis 09:11), dann Flugmodus und gegangen,
      etwa bis 08:24. Am iPhone: Leiste rot umrandet mit „Kein Netz – deine letzte Position ist … alt“,
      danach wieder normal. Bei `kim` (alle 90 Sekunden): das Alter wuchs von „vor 2 min“ (08:13) bis
      „vor 12 min“ (08:23), um 08:25 „gerade eben“, danach „vor 1 min“. Keine neue Zeile. Den Sprung
      zur neuen Stelle sah `kim` im Simulator nicht, dort liegt für die Gegend keine Karte.
13. **Im Flugmodus beenden.**
    - Ergebnis: **bestanden.** Flugmodus an, „Beenden“ (08:33): Leiste weg, die Zeile „beendet“
      wartete, an Stelle der Leiste „Beendet. Deine letzte Position ist noch sichtbar, bis wieder Netz
      da ist.“ Bei `kim` war der Punkt da noch („vor 2 min, bis 09:11“), ohne Zeile „beendet“. Trail
      geschlossen, Flugmodus aus, Trail geöffnet: bei `kim` (08:35) Knopf und Zeichen weg, „Stephan:
      Live-Standort beendet · 08:33“ angekommen.
14. **Im Flugmodus beenden und sperren.**
    - Ergebnis: **bestanden.** Gesendet (08:38, bis 09:38), Flugmodus an, „Beenden“, „Beendet. …“
      abgewartet, gesperrt, Flugmodus im Kontrollzentrum aus, Trail nicht geöffnet. Bei `kim` war der
      Punkt bei der ersten Prüfung, etwa 20 Sekunden danach, schon weg, „Stephan: Live-Standort
      beendet · 08:39“ war da. Ohne Flugmodus (08:41 gesendet und beendet): der Satz „Beendet. …“
      erschien nicht, bei `kim` beide Zeilen, kein Knopf.
15. **Ohne Netz einschalten.**
    - Ergebnis: **bestanden.** Flugmodus an, „Senden“: das Blatt blieb offen und zeigte den Fehler,
      keine Zeile im Gespräch.
16. **Wechsel des Netzes.**
    - Ergebnis: **bestanden.** „1 Stunde“ an `kim` (10:24, bis 11:24), aus dem WLAN hinaus und zurück
      (bis etwa 10:27). Die Leiste zeigte kurz „Kein Netz“ und lief dann von selbst weiter. Bei `kim`
      (jede Minute, 10:25 bis 10:27) stand der Knopf immer auf „gerade eben“.
17. **App wegwischen und wieder öffnen.**
    - Ergebnis, erster Teil: **bestanden.** Beim Senden (bis 11:24) weggewischt: Ortungszeichen aus.
      Wieder geöffnet: Leiste von selbst da, bei `kim` um 10:29 „gerade eben, bis 11:24“.
    - Ergebnis, zweiter Teil: **bestanden.** „1 Stunde“ an `kim` (17:53), gleich weggewischt, erst
      um etwa 19:00 wieder geöffnet, nach dem Ende um 18:53: keine Leiste. Bei `kim` stand in der Liste
      kein „Sendet den Live-Standort“ mehr; im Gespräch nur „Stephan: Live-Standort gestartet · 17:53,
      bis 18:53“, ohne „Auf Karte“.
18. **Server neu starten.**
    - Ergebnis: **bestanden.** iPhone sendete (bis 11:24), `kim` sendete (10:30, City Run). Server um
      etwa 10:32 neu gestartet. Bei `kim` stand um 10:32:36 „Live-Standort, Noch keine Position“
      (ausgegraut), um 10:33:11 wieder „gerade eben, bis 11:24“; also unter einer Minute, das Ende
      blieb. Die Leiste von `kim` lief durch („noch 58 min“, dann 57, 56). Am iPhone war Kims Punkt
      kurz weg und kam von selbst wieder.
19. **Mit Aufzeichnung und Führung.**
    - Ergebnis: **bestanden.** Aufzeichnung, Führung und „1 Stunde“ an `kim` (11:46). (a) Live-Standort
      beendet: Aufzeichnung und Führung liefen weiter, bei `kim` um 11:48 kein Knopf, „beendet · 11:47“.
      (b) Neu gesendet (11:48), Führung beendet: bei `kim` um 11:49 „gerade eben, bis 12:48“, die
      Aufzeichnung lief weiter. (c) Aufzeichnung gespeichert, das Senden lief weiter. Die Tour hat
      keine Lücke. Das Ortungszeichen ging erst nach dem letzten Ende aus.
20. **Rast mit Drosselung.**
    - Ergebnis: **bestanden.** „Rast nach“ auf den kleinsten Wert, „Drosseln bei Rast“ auf die stärkste
      Stufe, aufgezeichnet und „1 Stunde“ an `kim` (11:53, bis 12:53), sitzen geblieben. Trail zeigte
      die Rast (genauer Beginn nicht notiert, vor 12:06). Bei `kim` jede Minute von 11:54 bis 12:09:
      immer „gerade eben“.
21. **Standortzugriff entziehen.**
    - Ergebnis: **bestanden.** Beim Senden (12:20, bis 13:20) in iOS → Trail → Standort „Nie“: In Trail
      war die Leiste weg, der Hinweis „Ohne Standortzugriff …“ stand da. Bei `kim` um 12:21 kein Knopf,
      Zeile „beendet · 12:21“. Mit „Nie“ war „Senden“ ausgegraut. Nach dem Erlauben lief nichts von
      selbst weiter, das Senden musste neu gestartet werden (so gewollt: es war beendet).
22. **„Einmal erlauben“.**
    - Ergebnis: **bestanden.** Standort auf „Nächstes Mal fragen“, gesendet (12:27, bis 13:27), „Einmal
      erlauben“, gesperrt. Bei `kim`: 12:28 „vor 2 min“, 12:29 „gerade eben“, 12:30 „vor 1 min“. Nach
      wenigen Minuten wieder geöffnet: die Leiste lief weiter, iOS fragte nicht noch einmal. Die
      Erlaubnis war in dieser Zeit also nicht abgelaufen.
23. **Abmelden** (Simulator, `kim`).
    - Ergebnis: **bestanden.** `kim` sendete an `alex` (12:32) und meldete sich mit „Behalten“ ab
      (12:36): Leiste und der Punkt von Stephan weg, „Nicht mehr mit dem Server verbunden“. Am iPhone
      verschwanden Kims Punkt und Zeichen. Neu angemeldet: es lief nichts von selbst weiter. Noch einmal
      mit offener Karte von Stephans Punkt („Stephan · gerade eben“, „Route planen“) und laufendem
      Senden (12:42): nach dem Abmelden (12:44) waren Leiste, Punkt und Karte weg, am iPhone Kims Punkt
      auch. Neu angemeldet: das eigene Senden lief nicht weiter, und Stephans Senden war bei `kim`
      sofort wieder da („vor 1 min, bis 13:42“). Kein hängendes „Noch keine Position“.
    - Abmelden schickt „beendet“ (12:44) an den Empfänger.
24. **Ein zweites Gerät übernimmt.**
    - Ergebnis: **bestanden.** Zweiter Simulator (iPhone 18 Pro), ebenfalls als `kim` angemeldet, an
      einem anderen Ort. Beide Apps offen: Der erste sendete („noch 53 min“), der zweite schaltete um
      12:59:17 ein. Um 12:59:56 stand beim ersten „Du sendest deinen Standort jetzt von einem anderen
      Gerät.“, die Leiste war weg; der zweite sendete weiter. Am iPhone ein Punkt von Kim, an der Stelle
      des zweiten.
    - Beobachtung: Ein erster Versuch, bei dem der Treiber jede App nach ihrem Lauf beendete (es lief
      also immer nur eine), endete verkehrt herum: Der zweite (zuletzt eingeschaltet, 12:52, nach 4
      Sekunden beendet) zeigte beim nächsten Öffnen (12:57) „… von einem anderen Gerät“, der erste
      (dazwischen 12:53 bis 12:56 offen) sendete weiter. Aus Kern und Server nicht zu erklären, weil
      ein ersetztes Senden dort abgewiesen wird. Vielleicht kam die erste Meldung des zweiten nie beim
      Server an, bevor die App beendet war. Für Linux zum Nachsehen.
25. **Empfänger gesperrt.**
    - Ergebnis: **bestanden.** iPhone sendete nur an `kim`, `user disable kim` auf dem Server: das Senden
      endete mit „Es ist niemand mehr da, der deinen Standort sehen kann.“ `kim` sendete zu der Zeit
      (zweiter Simulator): am iPhone verschwanden Kims Punkt und Zeichen. `user enable kim`: beide
      Simulatoren blieben angemeldet.
    - Beobachtung: Der zweite Simulator merkte vom Sperren nichts. Er zeigte weiter „Du sendest deinen
      Standort an Stephan, noch 45 min“, meldete nach dem Entsperren weiter, und am iPhone war Kims
      Punkt wieder da. Der Server blendet ein gesperrtes Konto offenbar nur aus und beendet sein Senden
      nicht. Ob das so gewollt ist, steht nicht in der Übergabe; für Linux zum Entscheiden.

### Aussehen

26. **Die Leiste überall.**
    - Ergebnis: **bestanden, mit einer Korrektur.** Alle Seiten hell und dunkel: die Leiste mit
      „Beenden“ ist da und verdeckt nichts; nicht in Kamera, Scannen und Rückfragen. Nur über dem
      Fenster von iOS beim Export einer Tour lag sie ganz oben auf WLAN- und Akkuzeichen; korrigiert,
      siehe „Nebenbei“, 4.
27. **Große Schrift und kleines iPhone.**
    - Ergebnis: **bestanden, mit einer Korrektur.** Am iPhone bei größter Schrift ist „Beenden“ ganz zu
      lesen. Im Simulator mit iPhone SE hochkant passen Leiste, Suche und das Zeichen am Namen. Quer
      gehalten war die Leiste nicht zu sehen: Bei iOS 27 füllt das Blatt quer bei jeder Stufe den
      ganzen Bildschirm, auch zusammengeklappt, und die Leiste stand nur auf der verdeckten Karte;
      korrigiert, siehe „Nebenbei“, 5. Das Querformat ist in Trail sonst noch nicht gebaut (die Karte
      ist quer nie zu sehen); das ist eine eigene Aufgabe für später.
28. **Punkte auf der Karte.**
    - Ergebnis: **in Trail bestanden, zum Teil offen.** `kim` (Simulator) fuhr auf der Teststrecke am
      Achensee hin und her und sendete an das iPhone. Dort bewegte sich Kims Punkt. Die Karte ließ
      sich mit dem Finger auf dem Punkt verschieben und aufziehen wie sonst. Über einer Route
      öffnete ein Tipp auf den Punkt Kim, nicht die Route.
    - **Zwei Leute nah beieinander:** bestanden. Ein zweites Konto (`Test`, dritter Simulator) sendete
      ebenfalls an das iPhone und bewegte sich auf ein paar Metern in der Mitte von Kims Strecke. Kim
      kam nah vorbei: Die Schilder überlappten nicht, und jeder Punkt öffnete beim Antippen die
      richtige Person.
    - Nicht geprüft: **VoiceOver** (wird bei Gelegenheit nachgeliefert). **Base** wurde unter Linux
      geprüft (siehe 29–31).
    - Beobachtung: Ein Simulator auf einem festen Punkt (`simctl location set`) liefert nach dem
      ersten Wert keine neuen; dort wächst das Alter des Punkts dann, obwohl die App läuft. Ein
      echtes iPhone liefert auch im Stehen neue Werte.
    - Beobachtung: Beendet der Treiber die App gleich nach dem Einschalten, bevor der Simulator
      eine Position hat, steht Kim am iPhone nur ausgegraut da, bis eine Position kommt. Das ist so
      zu erwarten.

### Base daneben

29. **Base nicht zu sehen.**
    - Ergebnis: **bestanden** (unter Linux geprüft).
30. **Base startet, während `kim` sendet.**
    - Ergebnis: **bestanden** (unter Linux geprüft).
31. **Abmelden in Base bei offenem Menü eines Punkts.**
    - Ergebnis: **bestanden** (unter Linux geprüft).

### Aus früheren Meilensteinen

32. **Konto weg bei offener Kartenseite** und **kleines iPhone** (Schritte 31 und 32 der Übergabe
    vom 2026-12-13).
    - Kleines iPhone: **bestanden.** iPhone SE (3rd generation) im Simulator, geleert und als `Test`
      angemeldet. Im Gespräch passen „+“, „Nachricht …“ und „Senden“ nebeneinander, die Knöpfe der
      Karten („Ansehen“, „Übernehmen“) sind ganz lesbar. Beim Wählen eines Punkts steht die Nadel
      frei in der Mitte, über dem Feld „Name des Punkts“ mit „Senden“.
    - Konto weg bei offener Kartenseite: **bestanden.** `kim` (iPhone 17) hatte einen Punkt aus dem
      Gespräch auf der Karte offen. In Base unter Linux wurde als `kim` das Gerät „iPhone 17“
      abgemeldet. Etwa eine Minute später schlossen sich Kartenseite und Gespräch von selbst, ohne
      Absturz; die Hauptkarte stand da. „Nachrichten“ zeigte „Melde dich an einem Server an, um
      Nachrichten zu schreiben.“, und die Seite blieb offen. Unter Konto abgemeldet („Behalten“) und
      wieder angemeldet: Die Liste zeigte nur das Gespräch, im Gespräch nichts von vorher, keine
      offene Seite. Dasselbe mit offenem Blatt „Senden an …“ über einer Tour: Es schloss sich etwa eine
      Minute nach dem Abmelden, die Tour darunter blieb offen (sie liegt auf dem iPhone). Wieder
      angemeldet: kein Blatt, nichts von vorher.

**Zum Schluss:** Am iPhone keine Leiste (nach Schritt 17). In allen vier Simulatoren (iPhone 17 und
18 Pro als `kim`, 18 Pro Max und SE als `Test`) keine Leiste und kein „Du sendest …“. Offen bleibt
nur VoiceOver aus Schritt 28.
