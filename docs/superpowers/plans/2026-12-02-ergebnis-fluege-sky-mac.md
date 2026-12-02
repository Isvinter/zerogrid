# Ergebnis des Gerätetests: Flüge aus Sky an Base (Task 9)

Stand: 2026-12-02 · Branch `feature/sky-send`, geprüft ab `7a17a9c` · Übergabe
`docs/superpowers/plans/2026-12-02-uebergabe-fluege-sky-mac.md`

Getestet auf dem Mac (Xcode, iOS-SDK 27.2) und dem iPhone 13 Pro Max (iOS 27.2) gegen Base auf
Linux, beide als Build dieses Branchs. Testflüge waren erfunden (über dem Atlantik, Juni 2020,
je 1,5 MB, per `devicectl` in `Documents/flights` kopiert); dazu zwei echte Flüge des Nutzers,
die nicht im Repository liegen.

## Ergebnis je Schritt

| Schritt | Ergebnis |
|---|---|
| 1 Build | Bestanden. iOS-Build für Simulator und Gerät ohne Änderung am Swift-Code; `cargo test -p vario-app` 65 bestanden. Das erzeugte `gen/apple/vario-app_iOS/Info.plist` übernimmt den neuen Text zum lokalen Netz (in diesem Commit). |
| 2 Koppeln | Bestanden mit Fund 1: erst beim zweiten Scan gekoppelt. Base zeigt „iPhone (Sky)“. Die Kopplung übersteht einen Neustart von Sky. |
| 3 Flug vom 29.11. | Bestanden. War in Base schon importiert: Sky zeigt „1 gesendet“, Base keine Meldung, kein zweiter Flug. |
| 4 Sammeln und Unterbrechen | Bestanden, mit Network Link Conditioner „Edge“. Abbrechen: „0 gesendet. Abgebrochen.“ „Start“ hält das Senden an. Hintergrund: „0 gesendet. Unterbrochen; das nächste Senden macht dort weiter.“ Danach „3 gesendet“, drei Flüge in Base, keiner doppelt. Fund 4. |
| 5 Gelöschter Flug | Bestanden. „In Base bestätigen“, nach „Neu anlegen“ in Base „gesendet“, aber erst nach erneutem Öffnen der Flugseite (Fund 5). |
| 6 Ordner `transfer` | Bestanden. Nicht in der Dateien-App. Im lokalen Backup (`idevicebackup2`, `Manifest.db`) fehlt `transfer/` ganz, der übrige Ordner „Application Support“ von Sky (248 Einträge) und alle Flüge sind drin. |
| 7 Gegenprobe Trail | Bestanden. Tour mit der installierten Trail-App gesendet, dann mit einem neuen Build dieses Branchs (`build-core.sh`, `xcodegen`, `xcodebuild`): beide genau einmal in Base, die Kopplung blieb. |

## Funde (zurück nach Linux)

1. **Koppeln klappt erst beim zweiten Versuch** (Schritt 2). Erwartet: Der erste Scan koppelt.
   Tatsächlich: „Base ist nicht erreichbar. Läuft Base, und ist das Teilen an?“, beim zweiten Scan
   gekoppelt. Ursache im Code: `Client::request` (`core-transfer/src/client.rs`) gibt bei
   `Problem::Connection` sofort `Unreachable` zurück, solange Base noch nie geantwortet hat; beim
   Koppeln gibt es also keinen zweiten Versuch. Den genauen Netzwerkfehler zeigt das Gerätelog nicht
   (siehe Fund 2). Die Berechtigung für das lokale Netz hatte Sky schon (vom Laden der Karten).
   Vorschlag: vor `Unreachable` ein oder zwei weitere Versuche mit kurzer Pause.
2. **Kein Log beim Koppeln und Senden.** Sky gibt nur den Fehlercode an die Oberfläche; der
   eigentliche Fehler (I/O, Zeitüberschreitung …) geht verloren. Vorschlag: ihn in eine Logdatei
   schreiben oder mit `vario:` ins Gerätelog.
3. **Kamera-Text veraltet — auf dem Mac behoben.** `NSCameraUsageDescription` in
   `apps/sky/src-tauri/Info.ios.plist` nannte das Koppeln nicht. Jetzt: „Liest QR-Codes von
   ZeroGrid Base zum Laden von Karten und zum Koppeln.“ (auch im erzeugten `Info.plist`). Auf dem
   Gerät nicht mehr angesehen: iOS zeigt den Text nur bei der ersten Frage nach der Kamera.
4. *(klein)* **Fortschritt bleibt eine ganze Datei lang auf 0 %.** Der Fortschritt rückt erst nach
   einem ganzen Stück vor (`wire::MAX_CHUNK`, 4 MB), ein Flug ist also ein Stück. Bei echten
   Flügen (26–43 KB) unsichtbar, bei schlechtem WLAN wirkt das Senden hängend.
5. *(Vorschlag)* **„In Base bestätigen“ wird nicht von selbst zu „gesendet“.** So gebaut: Sky fragt
   nur beim Öffnen der Flugseite (`refresh_flight_transfers`). Möglich: nachfragen, solange die
   Seite offen ist und ein Flug auf Base wartet.

## Offene Punkte der Übergabe

- **Kamera und Kopplungscode:** Der Scanner hat den Code erkannt; Fund 1 lag am Netz, nicht am
  Scan. Die Eingabe von Hand wurde nicht geprüft.
- **Dialog „lokales Netzwerk“:** Nicht geprüft. Sky hatte die Berechtigung schon, iOS fragt nur
  einmal je Installation. Prüfbar nur nach Löschen und Neuinstallieren (Daten vorher sichern).
  Damit ist auch der Fokusverlust beim ersten Dialog weiter offen.
- **Hintergrund:** `WindowEvent::Focused(false)` kommt auf iOS beim Wechsel in den Hintergrund
  (Schritt 4). Ein Swift-Hook ist nicht nötig. Sperren des Bildschirms wurde nicht getrennt
  geprüft.
- **`UIDevice.current.name`:** liefert „iPhone“, Base zeigt „iPhone (Sky)“, wie erwartet.

## Aufräumen nach dem Test

Die drei Testflüge vom 1. bis 3. Juni 2020 liegen noch in Sky und in Base, ebenso die Testtour aus
Trail in Base.

## Behoben auf Linux

- **Fund 1:** Sky versucht es vor „nicht erreichbar“ nach 1 und 2 s noch zweimal
  (`Client::retry_first_contact`, nur für Sky; Trail bleibt beim ersten Versuch). Test
  `pairing_tries_again_before_base_counts_as_unreachable` in `core-share/tests/flight_send.rs`.
- **Fund 2:** `core-transfer::log` gibt den Grund jedes Fehlschlags (Fehler der Verbindung,
  nicht signierte Antwort, abgelehntes `hello`) an eine Senke; Sky schreibt sie mit Zeit (UTC)
  nach `transfer.log` im Datenordner der App, dazu Ergebnis von Koppeln, Senden und Nachfragen.
- **Fund 5:** Solange die Seite „Flüge“ offen ist und ein Flug auf Base wartet, fragt Sky alle
  5 s nach; „In Base bestätigen“ wird so von selbst zu „gesendet“.
- Fund 4 bleibt (Stückgröße des Protokolls, bei echten Flügen unsichtbar).

Auf Linux mit Tests und dem Desktop-Selbsttest gegen `share-serve --pair` geprüft, auch ohne
laufenden Server (zwei weitere Versuche, Grund im Log). Auf dem iPhone noch nicht geprüft.

## Zweiter Gerätetest (Stand `275b1aa`)

Sky und Trail neu gebaut (`cargo test -p vario-app`: 67 bestanden) und auf dem iPhone gegen Base
auf Linux geprüft:

- **Fund 5:** Bei offener Flugseite wechselt ein in Base neu angelegter Flug von selbst zu
  „gesendet“.
- **Fund 1:** Nach dem Aufheben der Kopplung koppelte Sky beim ersten Scan neu.
- **Fund 2:** `transfer.log` enthält Senden und Koppeln mit Ergebnis (`send ended after 1 flights:
  done`, `paired with http://…:8765/`), ohne Fehlversuch. Ein Fehlschlag auf dem Gerät kam in
  diesem Test nicht vor.
- **Trail:** Eine Tour mit dem neuen Build kam einmal in Base an.
- **Neuer Fund, auf dem Mac behoben:** „Kopplung aufheben“ tat auf dem iPhone nichts. Es fragte mit
  `window.confirm()`, und die Web-Ansicht von iOS zeigt den Dialog nicht und antwortet „Abbrechen“.
  Jetzt bestätigt ein zweites Tippen innerhalb von 3 s („Wirklich aufheben?“), wie beim Löschen
  eines Flugs. Auf dem iPhone geprüft. „Thermik-Speicher leeren“ hatte denselben Fehler (älter
  als dieser Branch) und ist genauso umgestellt („Wirklich löschen?“). Desktop-Selbsttest ohne
  Skriptfehler; auf dem iPhone erscheint die Nachfrage „Wirklich löschen?“. Das Löschen selbst
  (zweites Tippen) wurde auf dem iPhone noch nicht ausgeführt; der Nutzer meldet sich, wenn er es
  verwendet hat.
