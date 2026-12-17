# Ergebnis des Gerätetests: Nachrichten, Meilenstein 5 (Weckruf über Apple)

Stand: 2026-12-16 · Branch `feature/messages-wakeup`, geprüft ab `1eb5e45` · Übergabe
`docs/superpowers/plans/2026-12-15-uebergabe-weckruf.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2, iPhone 13 Pro Max).

**Zusammenfassung:** Der unter Linux geschriebene Swift-Code baute samt der neuen Erweiterung
`ZeroGridTrailWake` für das iPhone beim ersten Versuch, mit Signatur. Einen einzigen
Übersetzungsfehler gab es, und nur in einem Test (siehe „Korrekturen“). Danach liefen alle Tests im
ersten Lauf grün.

Am Gerät (2026-12-17): 28 von 31 Schritten bestanden, davon 22 abgewandelt (in Base nicht als
`alex` angemeldet) und 17 auf anderem Weg (die Übergabe erwartete ein Banner, wo Trail richtig
den Hinweis zeigt). **Ein Fehler gefunden und behoben:** Ein Antippen wechselte von einem offenen
Gespräch in ein anderes und nahm dabei den Entwurf mit (Schritt 15, „Korrekturen“, 2). **Nicht
bestanden, Ursache offen:** Schritt 26, nach dem Abmelden ohne Netz kam im Simulator noch „Neue
Nachricht“ (siehe „Beobachtungen für die Linux-Seite“). Schritt 8 ohne Netz vor dem ersten
Entsperren nur teilweise prüfbar. **Offen:** Schritt 28 (Führung), unterwegs auf dem iPhone.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | Bestanden. `pushServer`, `pushRegister`, `pushUnregister`, `pushWanted`, `pushSetWanted` stehen in `outdoor_core.swift`. |
| `xcodegen generate` | Ändert nichts: `Info.plist` der Erweiterung und beide `.entitlements` bleiben wie unter Linux geschrieben. |
| Signatur (`xcodebuild … -allowProvisioningUpdates build` für das iPhone) | Bestanden, ohne Fehler. Trail: `aps-environment` = `development`, `keychain-access-groups` = `<team>.de.zeibig.zerogrid.trail.shared`. `ZeroGridTrailWake.appex` liegt unter `PlugIns`, mit derselben Gruppe im Schlüsselbund. |
| Warnungen | Neu nur drei in `Wake/AppDelegate.swift`: Zeile 2 (`@preconcurrency` für `UserNotifications` vorgeschlagen), Zeilen 155 und 165 (`UNUserNotificationCenter` ist nicht `Sendable`, im Rückruf von `getDeliveredNotifications`). Nur notiert; Trail baut im Modus Swift 5. Die übrigen Warnungen sind die bekannten von `main`. |
| `WakePreviewTests`, `WakeControllerTests`, `WakeNoticesTests`, `WakeTidyTests`, `OpenPagesTests` | 11 + 28 + 9 + 2 + 19 = 69 bestanden (nach der Korrektur). |
| `AttachmentRulesTests`, `AttachmentTextsTests`, `MessageTextsTests`, `LiveTextsTests` | 40 + 14 + 15 + 12 = 81 bestanden. |
| `MessagesUITests`, `AttachmentsUITests`, `LiveUITests`, `SettingsUITests` | 3 + 13 + 8 + 4 = 28 bestanden, im ersten Lauf. |
| Unit-Tests (`ZeroGridTrailTests`) | 625 von 625 bestanden. |
| Alle UI-Tests (`ZeroGridTrailUITests`) | 146 ausgeführt, 0 gescheitert, im ersten Lauf (etwa 1 h 38). Auch `MapModeUITests.testChooseSectionOnMap` und `RecordingUITests.testSwitchActivityInBar` wackelten diesmal nicht. |

Keine Stelle aus „Worauf der erste Build am ehesten stößt“ brauchte eine Änderung: weder
`assumeIsolated` noch `nonisolated(unsafe)` an `TapHold`, kein zu großer Körper.

## Korrekturen

1. `apps/trail/ZeroGridTrailTests/WakeNoticesTests.swift:83` (`WakeTidyTests.chat`): `error: missing
   argument for parameter 'lastAttachment' in call`. Der Initialisierer ohne `lastAttachment` steht
   als `private extension ChatInfo` in `MessagesControllerTests.swift` und gilt nur dort. Geändert:
   `lastAttachment: nil` ergänzt. Commit `1ff5388`.

2. `apps/trail/ZeroGridTrail/Messages/MessagesPages.swift`, `destination(_:)`: **Der Entwurf eines
   Gesprächs wanderte in ein anderes** (Prüfliste, Schritt 15). Ein angetippter Weckruf tauscht
   den Pfad von `[.chat(lea)]` gleich auf `[.chat(kim)]`; SwiftUI behielt dieselbe `ChatPage` an
   derselben Stelle und änderte nur `peer`. Der Entwurf in `@State text` wird nur in `.onAppear`
   geladen, das dabei nicht noch einmal lief: Leas Text stand in Kims Feld und ging beim Senden an
   Kim. Geändert: `ChatPage(…).id(peer)`, so dass jedes Gespräch eine eigene Seite mit eigenem
   Zustand bekommt. Vorher kam dieser Wechsel nicht vor (der Hinweis auf der Karte öffnet ein
   Gespräch nur, wenn keines offen ist). Am Gerät geprüft; ein UI-Test dafür fehlt, weil sich ein
   Antippen einer Mitteilung dort nicht nachstellen lässt. Danach `MessagesUITests`,
   `AttachmentsUITests`, `LiveUITests`: 3 + 13 + 8 = 24 bestanden.

## Server

- Vor (a): `GET /api/v1/status` meldet `"live":true`, aber noch kein `wake`.
- Am 2026-12-17 mit einem neuen Schlüssel ausgerollt (der vom Versuch war nicht mehr auffindbar
  und wurde durch einen neuen ersetzt). `/status` meldet `"wake":true`, `"wake_topic":"de.zeibig.zerogrid.trail"`.
- Schlüsselprobe nach (c) Schritt 4:

## Beobachtungen für die Linux-Seite

- **Nach dem Abmelden ohne Netz weckt der Server weiter** (Schritt 26). Apple stellte im Simulator
  trotz `unregisterForRemoteNotifications()` zu; die Erweiterung zeigte richtig nur „Neue
  Nachricht“. Solange der Server vom Abmelden nichts weiß, bleibt die Anmeldung dort stehen. Zu
  klären: Erfährt der Server es später (etwa wenn Trail wieder Netz hat, im Zustand „Nicht mehr
  mit dem Server verbunden“)? Und gilt das Abmelden bei Apple auf einem echten iPhone sofort? Ohne
  das kommt „Neue Nachricht“ auf ein abgemeldetes Trail, bis der Server es erfährt.
- **Hinweis statt Banner bei vorn liegender Karte** (Schritt 17): Die Übergabe erwartete beim
  Sprechen einer Notiz ein Banner, Trail zeigt dort richtig nur den Hinweis. Ein Tipp auf den Hinweis
  öffnet das Gespräch sofort, auch über einer laufenden Notiz (bewusster Tipp, kein Fehler).
- Ein Antippen, das wegen eines offenen Formulars wartet, zeigt nichts an (Schritt 14); beim ersten
  Mal sah das wie ein Fehler aus. Vielleicht später ein kleiner Hinweis („Gespräch öffnet sich nach
  dem Schließen“).

- **Nachtrag zu Schritt 26 (2026-12-17):** Auf dem echten iPhone ohne Netz den Schalter unter
  **Konto** ausgeschaltet (derselbe Weg bei Apple wie beim Abmelden), Trail weggewischt, Netz wieder
  an, `kim` schrieb: Es kam **keine** Mitteilung. Der Befund zeigte sich also nur im Simulator.
  Ursache auf unserer Seite: Trail sagt dem Server nur einmal Bescheid, beim Abmelden wie beim
  Ausschalten, und holt es ohne Netz nicht nach. Das wird in der nächsten Trail-Runde behoben.

## Prüfliste am Gerät

Aufbau: **iPhone** mit Trail und `alex`, **Simulator** mit Trail und `kim`, **Base** mit `alex`.

### Einschalten

1. **Frage beim ersten Öffnen (Simulator).**
   - Ergebnis: **bestanden.** Vorher war Trail im Simulator gelöscht und neu installiert: `test.sh`
     setzt nur die Daten zurück, die Erlaubnis für Mitteilungen von früheren Läufen (Navigation)
     blieb stehen, und beim ersten Versuch fragte deshalb niemand. Frisch installiert: Beim Start,
     beim Eintragen des Servers und beim Anmelden von `kim` (Passwort) fragte iOS nicht. Unter
     **Konto** stand der Schalter „Mitteilungen bei neuen Nachrichten“ schon vor der Frage, an.
     Erst beim Öffnen von „Nachrichten“ (11:29) kam „„ZeroGrid Trail“ möchte dir Mitteilungen
     senden“ mit „Nicht erlauben“ / „Erlauben“; „Erlauben“. Danach keine weitere Frage, der Schalter
     steht an. Den Satz darunter hat der Treiber nicht erfasst (unter dem Rand der Liste).
2. **Erstes Öffnen auf dem iPhone.**
   - Ergebnis: **bestanden.** Update über die vorhandene App (`devicectl device install app`).
     Beim Öffnen von „Nachrichten“ fragte iOS nicht: Trail hatte die Erlaubnis schon von der
     Navigation. Unter **Konto** steht der Schalter mit dem Satz „Apple erfährt nur, dass und wann
     eine Nachricht kam.“
3. **Schalter einschalten, ohne dass iOS je gefragt wurde (Simulator).**
   - Ergebnis: **bestanden.** Trail im Simulator gelöscht (`simctl uninstall`), neu installiert,
     `kim` mit Passwort angemeldet, „Nachrichten“ nicht geöffnet. Unter **Konto** stand der Schalter
     an, ohne Frage. Ausgeschaltet (11:39): keine Frage, Schalter aus. Wieder eingeschaltet: sofort
     „„ZeroGrid Trail“ möchte dir Mitteilungen senden“; „Erlauben“. Der Schalter blieb an.

### Ankommen

4. **Mobilfunk, gesperrt.**
   - Ergebnis: **bestanden.** iPhone im Mobilfunk (WLAN aus), WireGuard „Bei Bedarf“, Trail im
     Hintergrund, gesperrt. `kim` (Simulator) schrieb „Test 4“ (12:43:11) und „Test 4b“ (12:45:56).
     Beide Male kam die Mitteilung sofort, mit Ton. Gesperrt stand dort „ZeroGrid Trail“ und
     „Mitteilung“ („Vorschauen zeigen“ stand auf „Wenn entsperrt“); sobald Face ID erkannte, ohne
     Wischen, „kim“ oben und „Test 4b“ darunter. Der Name stand klein geschrieben („kim“, nicht „Kim“), vermutlich wie im
     Kontakt von `alex`; nicht nachgesehen.
5. **App weggewischt.**
   - Ergebnis: **bestanden.** Wie 4 (Mobilfunk, „Bei Bedarf“, gesperrt), Trail vorher weggewischt.
     „Test 5“ (12:48:56): sofort, mit Ton; gesperrt „ZeroGrid Trail“ / „Mitteilung“, nach Face ID
     „kim“ und „Test 5“.
6. **Heim-WLAN.**
   - Ergebnis: **bestanden.** Im Heim-WLAN, Tunnel aus, gesperrt. „Test 6“ (12:51:31): sofort, mit
     Ton, nach Face ID „kim“ und „Test 6“. Die Erweiterung erreicht den Server also auch im lokalen
     Netz.
7. **Tunnel aus.**
   - Ergebnis: **bestanden.** Mobilfunk, Tunnel von Hand aus, gesperrt. „Test 7“ (12:53:38): nach
     etwa 10 Sekunden „ZeroGrid“ mit „Neue Nachricht“. Antippen öffnete Trail mit der Liste der
     Gespräche.
8. **Nach einem Neustart, vor dem ersten Entsperren.**
   - Ergebnis: **gar nichts, wie erlaubt, aber ohne Netz.** Nach dem Neustart verlangt das iPhone
     erst den Code des Geräts, bevor die SIM-PIN eingegeben werden kann; das WLAN verband sich vor
     dem ersten Entsperren auch nicht (kein Symbol). Ohne jedes Netz kam auf „Test 8“ (13:02:03)
     nichts. Nach dem Entsperren (Code, SIM-PIN) kam die Mitteilung „kim“ / „Test 8“ mit Name und
     Text, ohne dass Trail geöffnet war; in Trail stand die Nachricht im Gespräch. Wie sich die
     Erweiterung vor dem ersten Entsperren **mit** Netz verhält („Neue Nachricht“), ließ sich so
     nicht prüfen.
9. **Anhänge ohne Text.**
   - Ergebnis: **bestanden** (gesperrt, Trail im Hintergrund). `kim` sandte ein Bild aus dem
     Simulator ohne Text (13:07:41): „kim“ mit „📷 Bild“. Dann einen Punkt von der Karte, als
     „Treffpunkt“ benannt, ohne Text (13:08:18): „kim“ mit „📍 Kartenpunkt“; der Name des Punkts
     stand nicht da. Route und Tour hat `kim` im frisch installierten Simulator nicht: Dafür schickte
     `alex` je eine an ein weiteres Testkonto, und von dort ging sie ohne Text zurück an `alex`;
     beide kamen mit „Route“ und „Tour“ an. Ein Bild **mit** Text wurde nicht eigens geschickt
     (Text kommt wie in 4 bis 6).
10. **Live-Standort.**
   - Ergebnis: **bestanden**, ohne den Ablauf von selbst. `kim` sandte „1 Stunde“ an `alex`
     (13:21:20) und beendete nach 35 Sekunden mit „Beenden“ (13:21:55). Auf dem gesperrten iPhone
     kamen beide sofort: „kim“ mit „📍 Live-Standort“ und „kim“ mit „Live-Standort beendet“. Dass
     beim Ablauf von selbst keine Mitteilung kommt, wurde am Gerät nicht abgewartet (am Server
     geprüft: nur Beginn und vorzeitiges Ende wecken).

### Antippen

11. **Trail offen im Hintergrund.**
   - Ergebnis: **bestanden.** Trail mit der Karte vorn, dann Home-Bildschirm. „Test 11“ (13:26:15),
     Banner angetippt: Trail kam nach vorn mit dem offenen Gespräch mit Kim, „Test 11“ stand darin.
12. **Trail ruhend.**
   - Ergebnis: **bestanden.** Trail mit der Karte im Hintergrund, iPhone gesperrt, gut 10 Minuten
     gewartet. „Test 12“ (13:42:37), Mitteilung auf dem gesperrten Bildschirm angetippt und
     entsperrt: das Gespräch mit Kim, „Test 12“ darin.
13. **Trail geschlossen.**
   - Ergebnis: **bestanden.** Trail weggewischt, gesperrt, „Test 13a“ (13:44:05): auf dem gesperrten
     Bildschirm angetippt, entsperrt; Trail startete und öffnete das Gespräch mit Kim, „Test 13a“
     darin. Direkt nach dem Wegwischen, ohne Sperren, „Test 13b“ (13:45:26), Banner sofort
     angetippt: wieder das Gespräch mit Kim. Mobilfunk mit Tunnel aus, weggewischt, gesperrt,
     „Test 13c“ (13:47:15): nach etwa 10 Sekunden „ZeroGrid“ / „Neue Nachricht“, angetippt und
     entsperrt: Trail startete mit der Liste der Gespräche.
14. **Statistik, Packliste, Ausrüstung offen.**
   - Ergebnis: **bestanden.** Trail vorn, je ein Banner **ohne Ton**; angetippt schloss sich die
     Seite von selbst und das Gespräch mit Kim öffnete sich: Statistik („Test 14a“, 13:49:19),
     Packliste („Test 14b“, 13:50:38), Ausrüstung („Test 14c“, 13:52:22). Mit offenem Formular
     eines Gegenstands in „Ausrüstung“ („Test 14d“, 13:54:04): Das Banner verschwand beim Antippen,
     sonst geschah nichts, das Formular blieb offen. Erst nach dem Schließen des Formulars schloss
     sich „Ausrüstung“, und das Gespräch mit Kim öffnete sich. (Beim ersten Versuch wurde das
     Formular nicht geschlossen; das Verschwinden des Banners sah zuerst wie ein Fehler aus.)
15. **Kamera in einem anderen Gespräch.**
   - Ergebnis: **bestanden nach einer Korrektur** (siehe „Korrekturen“, 2). Gespräch mit Lea, „+“ →
     „Kamera“, „Test 15“ (13:59:51): Banner ohne Ton; angetippt blieb die Kamera offen. Bild
     aufgenommen: die Seite vor dem Senden mit dem Bild, das Gespräch mit Kim kam noch nicht. An Lea
     gesendet: erst jetzt das Gespräch mit Kim. Das Bild kam bei Lea an.
     **Entwurf:** Mit einem Entwurf im Feld von Lea öffnete das Antippen das Gespräch mit Kim, aber
     **der Entwurf wanderte mit** in Kims Feld und ging, unbemerkt, an Kim („Gestrüpp“, die
     Autokorrektur des Entwurfs für Lea). Nach der Korrektur („Test 15e“, 14:08:40): Kims Feld leer,
     zurück bei Lea stand der Entwurf noch da.
16. **Kamera über der Karte.**
   - Ergebnis: **bestanden.** Kamera-Knopf über der Karte, ohne Aufzeichnung. „Test 16“ (14:10:04),
     Banner angetippt: Die Kamera blieb. Kamera geschlossen: das Gespräch mit Kim öffnete sich.
17. **Laufende Sprachnotiz.**
   - Ergebnis: **bestanden, auf anderem Weg als beschrieben.** Mit der Karte vorn gibt es kein Banner
     von iOS, nur den Hinweis „kim: …“ in Trail (wie Schritt 19); so stand es auch hier
     („Test 17“, 14:11:30). Ein Tipp auf diesen Hinweis öffnete das Gespräch über der laufenden
     Notiz; das ist ein bewusster Tipp in der App und wartet nicht, kein Fehler. Die Notiz lief dabei
     weiter und ließ sich nach dem Schließen des Gesprächs mit einem Tipp beenden. Die Übergabe
     beschreibt hier ein Banner, das es so nicht geben kann.
     Der eigentliche Fall: Aufzeichnung läuft, Sprachnotiz mit einem Tipp gestartet, dann zum
     Home-Bildschirm, ohne zu sperren. „Test 17b“ (14:18:33): Banner von iOS, angetippt: Trail kam
     nach vorn, die Notiz lief weiter, nichts öffnete sich. „Stopp“: Jetzt öffnete sich das
     Gespräch mit Kim.
18. **Rückfrage zum Löschen offen.**
   - Ergebnis: **bestanden.** Gespräch mit Lea, lange gedrückt → „Bei mir löschen“, Rückfrage
     offen, dann Home-Bildschirm. „Test 18“ (14:20:09), Banner angetippt: Trail vorn, die Rückfrage
     blieb, sonst nichts. „Abbrechen“: das Gespräch mit Kim öffnete sich; bei Lea wurde nichts
     gelöscht.

### Trail vorn

19. **Karte vorn.**
   - Ergebnis: **bestanden.** Karte vorn, Blatt unten: „Test 19“ (14:21:37), keine Mitteilung von
     iOS, nur der Hinweis „kim: Test 19“ unter der Suche. Blatt ganz hochgezogen: „Test 19b“
     (14:22:53), wieder keine Mitteilung von iOS, nur der Hinweis in Trail.
20. **Gespräch vorn.**
   - Ergebnis: **bestanden.** Gespräch mit Kim offen, „Test 20“ (14:24:15): keine Mitteilung, die
     Nachricht erschien im Gespräch.
21. **Andere Seiten vorn.**
   - Ergebnis: **bestanden.** Je ein Banner ohne Ton mit der Statistik („Test 21a“, 14:25:23), dem
     Gespräch mit Lea („Test 21b“, 14:26:45) und der Liste der Gespräche („Test 21c“, 14:27:29)
     vorn. Mit **Einstellungen → Konto** im Blatt („Test 21d“, 14:28:20): kein Banner, nur der
     Hinweis in Trail.

### Aufräumen

22. **In Base gelesen.**
   - Ergebnis: **abgewandelt bestanden; „in Base gelesen“ nicht geprüft.** Base am Linux-Rechner ist
     mit einem anderen Testkonto angemeldet, nicht mit `alex`; es dafür umzustellen, lohnte nicht.
     Stattdessen: Trail weggewischt, gesperrt, „Test 22a“ (14:32:12) und „Test 22b“ (14:32:22):
     zwei Mitteilungen. Trail geöffnet, das Gespräch mit Kim geöffnet (gelesen), zurück zur Karte;
     nach ein paar Sekunden waren beide Mitteilungen aus der Mitteilungszentrale verschwunden. Dass
     ein Lesen auf einem anderen Gerät ebenso aufräumt, ist am Gerät offen.
23. **„Neue Nachricht“ verschwindet.**
   - Ergebnis: **bestanden.** Mobilfunk, Tunnel aus, weggewischt, gesperrt, „Test 23“ (14:35:00):
     „ZeroGrid“ / „Neue Nachricht“, nicht angetippt. Tunnel wieder an, Trail über das Symbol
     geöffnet, Karte vorn, „Nachrichten“ nicht geöffnet: Die Mitteilung war weg.

### Schalter und Konto

24. **Schalter aus und an.**
   - Ergebnis: **bestanden.** Schalter aus, weggewischt, gesperrt, „Test 24a“ (14:37:52): keine
     Mitteilung (30 Sekunden gewartet). Schalter wieder an, weggewischt, gesperrt, „Test 24b“
     (14:39:48): Mitteilung „kim“ / „Test 24b“.
25. **Abgelehnt in den iOS-Einstellungen.**
   - Ergebnis: **bestanden.** Mitteilungen von Trail in den Einstellungen von iOS ausgeschaltet:
     unter **Konto** „In den iPhone-Einstellungen ausgeschaltet“ und „Einstellungen öffnen“; der
     Knopf führte zu den Mitteilungen von Trail. Wieder eingeschaltet: der Schalter war zurück.
     Weggewischt, gesperrt, „Test 25“ (14:42:54): Mitteilung „kim“ / „Test 25“.
26. **Abmelden ohne Netz, danach schreiben (nur Simulator, `kim`).**
   - Ergebnis: **nicht bestanden, Ursache offen.** Ohne Netz im Simulator abgemeldet (WLAN des Macs
     aus, **Konto** → „Abmelden“ → „Behalten“; danach „Nicht mehr mit dem Server verbunden“), Mac
     wieder online, Trail geschlossen (der Treiber beendet die App). Das iPhone schrieb an Kim
     (14:50 und 14:51): Im Simulator erschien um 14:51:03 ein Banner **„ZeroGrid“ / „Neue
     Nachricht“**. Name und Text fehlten (der Schlüssel der Erweiterung war also gelöscht), aber
     Apple stellte zu, obwohl Trail beim Abmelden `unregisterForRemoteNotifications()` aufruft
     (`WakeController.silence()`), und der Server weckte weiter, weil er vom Abmelden nichts
     erfahren hatte. Ein erster Durchgang (14:45 bis 14:47) zählt nicht, weil die Nachricht erst
     danach kam.
     Gegenprobe: `kim` mit Passwort wieder angemeldet (14:53), ohne neue Frage, der Schalter an.
     „Test 26b“ vom iPhone: um 14:54:37 im Simulator „Stephan“ / „Test 26b“. Der Simulator bekommt
     also echte Mitteilungen; der Befund oben ist keine Lücke des Simulators im Allgemeinen.
     Offen: ob ein echtes iPhone nach `unregisterForRemoteNotifications()` ebenso noch zustellt
     (am iPhone nicht geprüft, weil dort dein eigenes Konto angemeldet ist). Siehe „Beobachtungen
     für die Linux-Seite“.
27. **Gesperrtes Konto (das Testkonto `kim`, nie dein eigenes).**
   - Ergebnis: **bestanden.** `kim` am Server gesperrt (`user disable kim`), Trail im Simulator
     geschlossen. Das iPhone schrieb „Test 27“: dort „Nicht gesendet – Empfänger nicht
     erreichbar“; im Simulator in zwei Minuten keine Mitteilung. `kim` entsperrt (`user enable kim`),
     auf dem iPhone zweimal „Erneut versuchen“: im Simulator um 15:05:41 „Stephan“ / „Test 27“.
     Danach im Simulator **Konto** → „Jetzt abgleichen“: „✓ abgeglichen gerade eben“, beide
     „Test 27“ stehen im Gespräch.

### Neben anderem

28. **Führung wie bisher.**
   - Ergebnis: **noch nicht geprüft.** Braucht eine geführte Route mit Abweichung; `kim` im
      Simulator hat weder Route noch Karte. Wird auf dem iPhone unterwegs nachgeholt.
29. **Senden bleibt schnell, wenn der Server Apple nicht erreicht.**
   - Ergebnis: **bestanden.** Am Server Port 443 nach außen gesperrt (`nft`, 10 Minuten).
     iPhone im Heim-WLAN, Gespräch mit Kim offen. `kim` schrieb „Test 29a/b/c“ (15:11:31, :40, :49):
     Im Simulator stand „Wartet auf den Server“ schon beim ersten Blick (nach 1 bis 2 Sekunden)
     nicht mehr; auf dem iPhone kamen alle drei so schnell wie sonst. Trail auf dem iPhone
     weggewischt, gesperrt, „Test 29d“ (15:13:15): keine Mitteilung. Im Protokoll danach
     `a wake-up was given up after 4 tries: timeout`, ohne Kennzeichen. Weg wieder offen,
     „Test 29e“ (15:19:00): Mitteilung sofort. Die späte Mitteilung für „Test 29d“ kam nicht (wie
     erwartet, da erst nach dem Aufgeben geöffnet).

### Antippen über zwei besondere Seiten

30. **„Live-Standort senden“ aus der Leiste offen.**
   - Ergebnis: **bestanden.** Live-Standort vom iPhone an Lea, Karte vorn, Tipp auf die
      Leiste: „Live-Standort senden“ offen. „Test 30b“ (15:22:09; „Test 30a“ verpasst), Banner
      angetippt: Die Seite blieb, nichts schloss oder öffnete sich. „Abbrechen“: das Gespräch mit Kim.
      Mit der Statistik offen und darüber „Live-Standort senden“ aus der Leiste, „Test 30c“
      (15:24:28): Beide Seiten blieben. Nach „Abbrechen“ schloss sich die Statistik von selbst, und
      das Gespräch mit Kim öffnete sich.
31. **GPX teilen offen.**
   - Ergebnis: **bestanden.** Tour geöffnet, „Als GPX teilen“, Teilen-Blatt offen, dann
      Home-Bildschirm. „Test 31“ (15:26:19), Mitteilung angetippt: Trail kam nach vorn, das
      Teilen-Blatt blieb, sonst nichts. Blatt weggewischt: das Gespräch mit Kim öffnete sich.
