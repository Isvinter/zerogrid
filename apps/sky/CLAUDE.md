# ZeroGrid Sky – Gleitschirm-Flugcomputer in Rust

Private Flugcomputer-App für das iPhone (Vario-Ton, IGC-Tracking, Karte, Instrumente,
Lufträume). Bis November 2026 hieß sie „Vario“; Crate- und Ordnernamen (`vario-*`,
`apps/sky`) bleiben so. Zielgerät ist ein iPhone 13 Pro Max. Kein zertifiziertes
Instrument. Die ursprüngliche Aufgabenstellung steht in `STARTPROMPT.md`.

Familie „ZeroGrid“ (ein gemeinsames Repository): **ZeroGrid Sky** (`apps/sky`, iOS),
**ZeroGrid Trail** (`apps/trail`, iOS), **ZeroGrid Base** (`apps/base`, Linux-Desktop:
Regionen bauen und per WLAN verteilen). Die Sky-Crates liegen in `crates/` des Repositorys.

Eine eigene Linux-App von ZeroGrid Sky gibt es nicht mehr (Entscheidung vom 22.11.2026):
Was am Desktop gebraucht wird (z. B. Flüge, Lufträume), kommt später in ZeroGrid Base.
Die Kern-Crates (`flight-core`, `vario-audio`, `sensor-sim` …) müssen dafür ohne die App
nutzbar bleiben. Der Desktop-Build der App bleibt nur als Entwicklungswerkzeug auf dem Mac
(simulierter Flug, Selbsttest).

## Kommunikation

- Mit dem Nutzer Deutsch sprechen.
- Code, Kommentare, Commit-Messages und Doku im Code auf Englisch.
- Der Nutzer ist Rust-Einsteiger: Entscheidungen und nicht offensichtliche Rust-Konzepte
  (Ownership/Lifetimes, Traits, `Send`/`Sync`, Atomics, Feature-Flags …) kurz erklären.

## Phasen

Phasen strikt nacheinander, nach jeder Phase auf Freigabe warten.

| Phase | Inhalt | Status |
|-------|--------|--------|
| 0 | Prüfen und planen, `CLAUDE.md` | freigegeben |
| 1 | Workspace, `flight-core` (Sensor-Traits, IGC), `sensor-sim` | freigegeben |
| 2 | Vario-Filter, `vario-audio`, CLI auf Linux | freigegeben |
| 2b | Früher iOS-Test am Mac: minimale Tauri-App, Ton + Sensoren bei gesperrtem Bildschirm | freigegeben (Tauri bleibt; Anruftest nicht bestanden → Phase 5; Akku offen; Ergebnisse: `docs/sky/ios-test.md`) |
| 3 | App auf Linux (Instrumente, Einstellungen, Karte) | freigegeben (geprüft auf macOS und im iOS-Simulator; auf Linux seit Phase 2b nicht mehr geprüft) |
| 4 | Aufzeichnung, Flugliste | freigegeben (geprüft auf macOS und im iOS-Simulator; auf Linux nicht geprüft) |
| 5 | iOS (Sensorbrücke, Hintergrund, Audio-Session) – auf dem Mac | in Arbeit (Sensorbrücke, Hintergrund, Audio-Session aus 2b; Audio-Unterbrechungen behoben, auf dem iPhone mit Anruf, Wecker und Timer geprüft; offen: Akku über eine Stunde und mehr, Vario-Gefühl im echten Flug) |
| 6 | Offline-Karten: Regionspakete von ZeroGrid Base (`core-maps`), Kachel-Schema `tiles://`, Topo-Stil | freigegeben (Anzeige offline und Flugkarte auf dem iPhone geprüft; Stromleitungen, Seilbahnen und Start-/Landeplätze mit Phase 6b) |
| 6b | Fertiger Flugstil mit dem neuen Flug-Layer des Region-Builders (Stromleitungen dünn gestrichelt, Seilbahnen dicker und durchgehend, Start-/Landeplätze); Regionen per WLAN von der outdoor_app (Linux-Desktop, `core-share`) auf ZeroGrid Sky (iOS) übertragen | freigegeben (Flugstil und WLAN-Übertragung auf dem iPhone geprüft: Aktualisieren, Abbrechen und Fortsetzen gegen `share-serve` am Mac; am 23.11.2026 gegen die echte Freigabe von ZeroGrid Base auf Linux: Verbinden per QR-Code, Laden, Abbrechen, Fortsetzen, Offline-Anzeige und Seilbahnen; Aktualisieren gegen Base noch nicht ausdrücklich bestätigt; Regionen ohne `flying` zeigen keine Seilbahnen mehr, also neu bauen) |
| 7 | Lufträume: OpenAir einlesen (`flight-core`), Anzeige auf der Karte, später Warnungen; Daten zuerst von openAIP (Deutschland, Österreich; die Länderliste bietet jetzt de, at, ch, it, fr, si aus dem gemeinsamen Crate `airspace-store`, fr und si noch nicht auf dem iPhone geprüft), nicht im Repository | freigegeben (OpenAir-Parser fertig, liest die openAIP-Dateien (OpenAir 2) für Deutschland und Österreich ohne Meldung; Anzeige auf der Karte, Dateiliste und Filter in den Einstellungen auf macOS und dem iPhone geprüft (flüssig auch mit ganz Deutschland und Österreich im Bild); Antippen der Karte listet die Lufträume an der Stelle, auf macOS und dem iPhone geprüft (Scrollen einer langen Liste nicht); Warnungen (Vorwarnung/Alarm, Ton, Banner, Hervorhebung, Quittieren, Einstellungen, Gelände aus `dem.pmtiles` für AGL) gebaut, mit Tests und im Desktop-Simulator geprüft, auf dem iPhone draußen mit erfundenen Testlufträumen vom Nutzer geprüft; danach: Warnungen enden nach 30 s ohne GPS, Testknöpfe für den Warnton, beides nur mit Tests und auf macOS geprüft) |
| – | OLED-Dunkelmodus: Hell/Dunkel und Relief (Schattierung) an/aus in den Einstellungen; Höhenlinien bleiben im Dunkelmodus immer sichtbar | freigegeben (Linux- und macOS-Selbsttest; am 23.11.2026 auf dem iPhone mit Sky und Trail geprüft, auch die Höhenlinien ohne Relief; Ergebnisse: `docs/sky/ios-test.md`) |
| – | Gleitzahl, Landepunkt, Wind: Gleitzahl über Grund (Zeitraum 10/20/30/60 s einstellbar), Landepunkt gegen das Gelände aus `dem.pmtiles` (Kreuz auf der Karte, Hinweis am Rand), Wind aus ganzen Kreisen (Windbox mit Pfeil, km/h und Sternen); Kacheln „GZ“ und „Wind“ auf der Instrumente-Seite | gebaut, mit Tests und im Desktop-Simulator geprüft; am 26.11.2026 auf macOS geprüft (Selbsttests mit und ohne Region, mit Testlufträumen, Zeitraum 10/20/60 s, ungültigem Zeitraum, Dunkelmodus), im iOS-Simulator gestartet (Wind dort nicht prüfbar: `simctl` liefert konstante Geschwindigkeit, kein Barometer), auf dem iPhone gestartet und angesehen; nicht im Flug geprüft |
| – | Start-/Landeerkennung nach dem Vorbild des Flymaster GPS M: Start ab 20 m über Gelände (gezählt ab der im Stand gemessenen Höhe, damit eine Abweichung von GPS und Geländemodell keinen Start auslöst; ohne Gelände ab Startgeschwindigkeit, Standard 15 km/h) für 5 s, Landung nach 30 s (ohne Gelände 60 s) Ruhe am Boden, beides zurückdatiert; Flüge vom Start bis zur Landung (mehrere pro Sitzung), Sitzung ohne Start mit Bewegung als markierter Flug; „Ton erst ab Start“ (Standard an) für Vario- und Warnton; Gleitzahl und Landepunkt nur in der Luft; Anzeige „Bereit / In der Luft / Gelandet“. Spezifikation: `docs/superpowers/specs/2026-11-26-start-landeerkennung-design.md` | gebaut, mit Tests und im Desktop-Simulator geprüft (26.11.2026: ganzer Flug vom Brauneck bis zur Landung im Isartal, mit und ohne Region, Ton erst ab Start aus); auf dem iPhone am Schreibtisch vom Nutzer geprüft (Bereit, kein Ton vor dem Start, Testton spielt, Herumgehen startet keinen Flug, nach Stopp kein neuer Flug); nicht an einem echten Start geprüft |
| – | Thermikkarte: kk7-Kacheln halb durchsichtig auf der Karte, Knopf „Thermik“ (voreingestellt aus), Deckkraft-Regler mit eigenem Wert für hell und dunkel, Layer automatisch nach Jahreszeit und Tageszeit (Sonnenaufgang) oder fest gewählt, Speicher auf dem Gerät mit Ersatz-Layer ohne Netz. Spezifikation: `docs/superpowers/specs/2026-11-28-thermikkarte-design.md` | gebaut, mit Unit-Tests und dem Desktop-Selbsttest auf Linux geprüft (Knopf an/aus mit echten Mausereignissen, Quelle da/weg, keine Anfragen nach dem Ausschalten; einmal gegen kk7 mit leerem HOME: 6 Kacheln geholt); am 28.11.2026 auf macOS (Unit-Tests, Selbsttest) und vom Nutzer auf dem iPhone geprüft (echte kk7-Kacheln, Aussehen hell/dunkel, Deckkraft, Layer-Wahl, ohne Netz, Speicher leeren: „funktioniert alles“); nicht im Flug geprüft |

| – | Flüge an Base senden: Koppeln mit ZeroGrid Base per QR-Code, „Neue an Base senden“ und „An Base senden“ je Flug auf der Seite „Flüge“, Status je Flug, Sperre während des Flugs. Spezifikation: `docs/superpowers/specs/2026-12-01-fluege-sky-nach-base-design.md` | gebaut, mit Unit-Tests und dem Desktop-Selbsttest auf Linux gegen `share-serve --pair` geprüft (Koppeln über den Knopf, Senden, Status „gesendet“); am 2.12.2026 auf dem iPhone gegen die echte Base geprüft (Koppeln per Kamera, Senden einzeln und gesammelt, Abbrechen, Start und Hintergrund halten an, gelöschter Flug, `transfer` nicht im Backup, Trail alt und neu). Funde (u. a. Koppeln erst beim zweiten Versuch) und Offenes (Dialog „lokales Netzwerk“ nicht geprüft): `docs/superpowers/plans/2026-12-02-ergebnis-fluege-sky-mac.md` |
| – | Regionen vom eigenen ZeroGrid Server (`apps/server`, über das VPN): zweites Feld „ZeroGrid Server“ unter „ZeroGrid Base im WLAN“ (`map-server.txt`), Regionsliste aus beiden Katalogen (`core_maps::read_offers`, je Region die neueste Version, bei Gleichstand Base), Hinweis „Server nicht erreichbar.“. Plan: `docs/superpowers/plans/2026-12-03-server-kartenbibliothek.md` | gebaut, mit Unit-Tests und am 3.12.2026 mit dem Desktop-Selbsttest auf Linux gegen einen echten `zerogrid-server` auf 127.0.0.1 geprüft (Adresse über das Feld, Region `mini` nur vom Server geladen; Server nicht erreichbar: Hinweis); am 4.12.2026 auf macOS (Unit-Tests, Selbsttest mit Server und unterwegs) und auf dem iPhone gegen einen echten Server im Heimnetz geprüft, mit einer aus Base veröffentlichten Region: alle Schritte bestanden, auch Server mitten im Laden beendet; VPN noch nicht geprüft. Fund (hängender Download nach WLAN aus/an) in `core-maps` behoben (30 s ohne Daten → „Verbindung unterbrochen“) und am selben Tag auf dem iPhone nachgetestet. Ergebnis: `docs/superpowers/plans/2026-12-04-ergebnis-server-mac.md` |
| – | Konto und Abgleich der Flüge mit dem ZeroGrid Server (Meilenstein 4 von Konten und Abgleich): Abschnitt „Konto“ in den Einstellungen, Crate `sky-sync`, Zeichen je Flug, Löschen überall. Spec: `docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md`, Plan: `docs/superpowers/plans/2026-12-06-flug-abgleich-meilenstein-4.md` | gebaut, mit Unit-Tests (`sky-sync`, `vario-app`) und dem Desktop-Selbsttest mit Konto auf Linux gegen einen echten `zerogrid-server` in einem Wegwerf-Ordner geprüft (Anmelden mit Rückfrage, Runde, Zeichen, Löschen überall, „Start“ während einer Runde); iOS-Build, Scanner und Backup noch nicht geprüft. Übergabe: `docs/superpowers/plans/2026-12-06-uebergabe-fluege-mac.md` |
| – | UI-Runde, Meilenstein 1 (Grundlage): gemeinsame Werte und Bausteine aus `design/` (`ui/design/tokens.css`, `components.css`, erzeugt von `scripts/make-tokens.py`), Einstellungen beginnen mit „Konto“ und „Verbindungen“ als Unterseiten, ein Scan-Knopf für alle Codes (`scan_code`), ein Kopplungscode setzt auch die Adresse von Base. Spec: `docs/superpowers/specs/2026-12-07-ui-runde-design.md`, Plan: `docs/superpowers/plans/2026-12-07-ui-runde-meilenstein-1-grundlage.md` | gebaut, mit Unit-Tests und dem Desktop-Selbsttest auf Linux geprüft (ohne alles; mit `VARIO_SMOKE_PAIR` gegen `share-serve --pair`: Code ersetzt die Adresse, Aufheben lässt sie stehen; mit `VARIO_SMOKE_ACCOUNT` gegen einen Wegwerf-Server); iOS-Build, Kamera und Aussehen auf dem iPhone noch nicht geprüft. Übergabe: `docs/superpowers/plans/2026-12-07-uebergabe-ui-grundlage-mac.md` |
| – | UI-Runde, Meilenstein 2 (Sky): Instrumente mit fester Assistenzzeile (`#assist`: fehlende Berechtigung, unterbrochene Aufzeichnung, Landepunkt) und Kacheln im neuen Aussehen; Einstellungen als Übersicht mit neun Unterseiten und „Standardwerte“ je Unterseite; Flüge, Regionen und Luftraumdateien als Zeilen, die beim Antippen aufklappen (`.zg-list-row`); Statuszeile auf „Flüge“; Standortpunkt mit Kegel für den Kurs; Reiterleiste und Überlagerungen der Karte im neuen Aussehen. Rechenbares in `ui/logic.js` mit Tests (`node --test`). Plan: `docs/superpowers/plans/2026-12-07-ui-runde-meilenstein-2-sky.md` | gebaut, mit `node --test`, Unit-Tests und dem Desktop-Selbsttest auf Linux geprüft (ohne alles, dunkel, mit `VARIO_SMOKE_PAIR`, `VARIO_SMOKE_ACCOUNT`, `VARIO_SMOKE_SERVER` mit Region); das Aussehen nur als Bild aus Chromium mit Platzhalterdaten angesehen, nicht in WebKit; der Landepunkt in der Assistenzzeile nur mit gesetztem Wert (ohne Region gibt es keinen); iOS-Build und alles am iPhone noch nicht geprüft, nicht im Flug. Übergabe: `docs/superpowers/plans/2026-12-07-uebergabe-ui-sky-mac.md` |
| – | Statistik der Flüge (Statistik, Meilenstein 3): Knopf „Statistik“ auf „Flüge“ öffnet eine Unterseite mit Kacheln, Aktivität (Flugzeit oder Zahl der Flüge), Rekorden und Meilensteinen; gerechnet in `src-tauri/src/stats.rs` aus den IGC-Dateien des Geräts mit `core-stats`, Zeiträume und Texte in `ui/logic.js`. Spec: `docs/superpowers/specs/2026-12-10-statistik-design.md`, Plan: `docs/superpowers/plans/2026-12-10-statistik-meilenstein-3-sky.md` | gebaut, mit Unit-Tests (`cargo test -p vario-app`, `node --test`) und dem Desktop-Selbsttest nur auf Linux (WebKitGTK) geprüft, das Aussehen nur als Bild, teils aus Chromium mit Platzhalterdaten; späte Antwort, Fehler und leerer Zustand im Selbsttest über eine Prüfstelle erzwungen; am 11.12.2026 auf macOS (Unit-Tests, Selbsttest mit 30 s und 450 s, iOS-Build) und auf dem iPhone geprüft: 10 von 13 Prüfungen bestanden, am Code nichts geändert; offen: ein laufender Flug mit erkanntem Start zählt mit (am Boden nicht prüfbar), die Statistik nach einem Abgleich, der einen Flug bringt oder löscht, und der leere Zustand am Gerät (nur im Selbsttest); nicht im echten Flug geprüft. Ergebnis: `docs/superpowers/plans/2026-12-10-ergebnis-statistik-sky-mac.md` |
| – | Thermikassistent: Kreisbild des letzten Kreises statt der Kacheln Tempo, Kurs und Gleitzahl (Punkte nach Steigen, Pfeil zum Steig-Schwerpunkt, Flugrichtung oben), Assistenzzeile „Verlagern“ / „Zentriert · Ø +1,4“ / „Bart +1,8 · 240 m“, Bärte des Flugs als Punkte auf der Karte, Unterseite „Thermikassistent“ (Ein/Aus, „Kreisansicht bleibt“ 10/20/30/60 s, „Zurück zum Bart“ Aus/2/5/10 min). Rechnung in `flight-core` (`thermal`, `thermal_memory`), Verzug aus der Dämpfung in `vario-engine`; der erste Bart des Desktop-Flugs ist ein Steigfeld (`sensor-sim`, `Thermal`). Spec: `docs/superpowers/specs/2026-12-18-thermikassistent-design.md`, Plan: `docs/superpowers/plans/2026-12-18-thermikassistent.md` | gebaut, mit Unit-Tests gegen synthetische Flüge mit Bart, `node --test` und dem Desktop-Selbsttest nur auf Linux (WebKitGTK) geprüft (150 s, 300 s, dunkel, 450 s: Bild, Verlagern, versteckte Kacheln, Haltezeit, „Zurück zum Bart“, Kartenpunkt; nach der Schlussprüfung auch die zurückgekehrten Kacheln und Luftraumwarnung über dem Kreisbild); nach der Schlussprüfung: vorläufiges Wiedereindrehen in der Haltezeit (S-Kurven halten das Bild nicht mehr), eigene Drift ohne Windschätzung, kein Pfeil bei GPS-Ausfall oder 2D-Fix (`docs/ALGORITHMEN.md`, Abschnitt 12); das Aussehen nur als Bild aus Chromium und im Selbsttest; iOS-Build, WebKit am iPhone, Karte mit Glyphen und alles im echten Flug noch nicht geprüft (Verzug von Barometer und GPS am Gerät unbekannt). Übergabe: `docs/superpowers/plans/2026-12-18-uebergabe-thermikassistent-mac.md` |
| – | Thermikpunkte von kk7 (Schritt 2 des Thermikassistenten): Punkte mit Wahrscheinlichkeit von `thermal.kk7.ch`, am Boden geholt und auf dem Gerät gespeichert (Einstellung „Thermikpunkte“, Vorgabe aus, Reserve 100/150/200/300 m, Vorgabe 150 m); in der Zeile „Thermik 1,8 km“ der nächste Punkt, den der Schirm mit Reserve erreicht (Gleitzahl je Richtung, Gleitbahn mindestens 50 m über Gelände), Ring um ihn auf der Karte, kleine Marker mit dem Knopf „Thermik“, Namensnennung von kk7. Rechnung in `flight-core` (`hotspots`), Wahl auf eigenem Thread in `vario-engine` (`hotspot_worker`), Bestand und Anfragen in `src-tauri/src/hotspot_store.rs`. Spec: `docs/superpowers/specs/2026-12-18-thermikpunkte-design.md`, Plan: `docs/superpowers/plans/2026-12-18-thermikpunkte.md`, Rechenweg: `docs/ALGORITHMEN.md`, Abschnitt 13, Quelle und Regeln: `docs/DATENQUELLEN.md` | gebaut, mit Unit-Tests (falsches `Fetch`, erfundenes Gelände), `node --test` und dem Desktop-Selbsttest nur auf Linux (WebKitGTK) geprüft, mit drei Testpunkten, ohne Netz und mit erfundenem Gelände (150 s, 300 s, dunkel, 450 s); von Linux aus **nie eine echte Anfrage an kk7**; am 19.12.2026 auf macOS (Unit-Tests, Selbsttests, iOS-Build) und auf dem iPhone am Boden geprüft, mit echten Anfragen an kk7 (Abruf am Standort und für Kartenausschnitte, auch im Haus, weitere Layer bei leerer Antwort, Aus/An, Speicher leeren); nur im Flug prüfbar und offen: Ring um den gewählten Punkt, Tippen mit Handschuh, die Zeit einer Wahl und alle Flugwerte. Übergabe: `docs/superpowers/plans/2026-12-18-uebergabe-thermikpunkte-mac.md`, Ergebnis: `docs/superpowers/plans/2026-12-18-ergebnis-thermikpunkte-mac.md` |
| – | 3D-Replay eines gespeicherten Flugs (Stufe 2 nach Base): Knopf „3D“ im Kasten des gezeigten Flugs, Leiste mit Abspielen, Tempo, Schieber, „Verfolgen“/„Frei“ und Werten, Gesten (ein Finger → „Frei“, zwei Finger zoomen, drehen, kippen), Linie am Boden leise; nicht während das Vario läuft. Kern als Kopie aus `ui-shared/replay/` (Regel unten), Punkte mit Gelände aus `flight_replay`, Bedienung in `app.js`/`map.js`, Rechenbares in `SkyLogic` (`replayPoints`, `replayRefusal`, `replayValues`). Spec: `docs/superpowers/specs/2026-12-19-flug-replay-3d-design.md`, Plan: `docs/superpowers/plans/2026-12-20-flug-replay-3d-sky.md`, Gerätetest: `docs/sky/replay-geraetetest.md` | gebaut, mit `node --test`, `cargo test -p vario-app` und dem Desktop-Selbsttest mit `VARIO_SMOKE_REPLAY` auf Linux (WebKitGTK, MapLibre 5.24) geprüft; am 20.12.2026 auf macOS (Tests, Selbsttest, iOS-Build) und auf dem iPhone geprüft: alle 22 Punkte grün, nachdem am Mac ein Fehler im Kern behoben war (Zwei-Finger-Gesten bei „Verfolgen“ während des Abspielens wurden von `jumpTo` zurückgesetzt); Akku etwa 23 % pro Stunde, warm, nicht heiß; Base' `pnpm build` und Selbsttest nach dieser Korrektur am 20.12.2026 auf Linux bestanden. Ergebnis: `docs/superpowers/plans/2026-12-20-ergebnis-flug-replay-3d-sky-mac.md` |

Den Status hier nach jeder Freigabe aktualisieren.

## Architektur

Cargo-Workspace. Kernlogik ist strikt von Plattform und Oberfläche getrennt; die Oberfläche
muss austauschbar bleiben, ohne dass sich die Kern-Crates ändern.

```
Cargo.toml               workspace root
crates/
  flight-core/           platform independent: sensor traits (GPS, pressure, acceleration),
                         vario filter, track recording, IGC read/write, flight summary,
                         settings
  vario-audio/           tone synthesis (climb rate -> pitch/cadence); the synth itself is
                         pure and testable, the audio device backend sits behind a feature
  sensor-sim/            sensor source for development: IGC replay (real time or
                         accelerated) and synthetic profiles
  vario-cli/             small command line program
  sensor-bridge/         C entry point (`vario_push_*`) through which native code pushes
                         sensor samples into a channel; the only crate allowed `unsafe`
  vario-engine/          background thread: channel -> filter -> tone, statistics, logs,
                         flight recording; also lists/loads/deletes recorded flights
  sky-sync/              account of Sky and the synchronisation of its flights with the
                         ZeroGrid Server (store over the flights folder for `core-sync`);
                         follows the workspace lints, must compile for iOS and Android
apps/
  sky/
    src-tauri/           Tauri app: glue only (commands, audio thread, desktop simulator)
    plugins/vario-sensors/  Tauri plugin; `ios/Sources` holds the Swift sensor bridge
    ui/                  web UI (plain HTML/JS, no bundler); `vendor/` holds MapLibre GL JS 5
                         as unmodified files (version 6 needs ES modules and a worker file);
                         `map/fonts/` the map glyphs (Noto Sans, from ZeroGrid Base)
    src-tauri/map-styles/  offline topo style (copy of the repository's styles/topo-summer.json)
    (flight style: the repository's styles/flying.json, shared with ZeroGrid Base)
docs/sky/ios-test.md         build and test instructions for the iOS test
docs/sky/handover-linux.md   handover: region transfer from the Linux desktop (next step)
testdata/sky/                real IGC files provided by the user
```

Regeln:

- `flight-core` hat keine UI-, OS- oder Audio-Abhängigkeiten und kein `std::time::Instant`/
  Systemuhr in der Logik: Zeit kommt immer als Zeitstempel mit den Sensorwerten herein.
  So laufen Simulator, beschleunigte Wiedergabe und Tests deterministisch.
- Abfragbare Sensorquellen (Simulator) implementieren die Traits aus `flight-core`.
  Quellen, die von sich aus liefern (iOS-Callbacks), schieben `SensorEvent`s über
  `sensor-bridge` in einen Kanal. Die Engine liest immer aus diesem Kanal, auf dem Desktop
  speist ihn der Simulator. Hinter dem Kanal ist alles plattformgleich.
- Der Vario-Filter fusioniert Luftdruck und Beschleunigung (Kalman) und muss mit
  unterschiedlichen, unregelmäßigen Abtastraten umgehen (iOS-Barometer nur ca. 1 Hz).
- Alles Zeitkritische (Filter, Ton, Aufzeichnung) liegt in Rust und darf nicht von der
  Oberfläche abhängen – auf iOS ist die Oberfläche bei gesperrtem Bildschirm angehalten.
- Im Audio-Callback: keine Allokation, keine Locks, kein I/O. Parameter kommen lock-frei
  herein; Frequenz- und Lautstärkewechsel werden geglättet (kein Knacken).
- Spätere Features nicht verbauen: Flugbuch, Offline-Karten, Lufträume (openAIP),
  Start-/Landeerkennung, externes Bluetooth-Vario (wäre nur eine weitere Sensorquelle).

Technik (mit Phase 0 freigegeben):

- UI: Tauri 2 + MapLibre GL JS.
- Audio: `cpal` (ALSA/PipeWire auf Linux, CoreAudio auf iOS).
- iOS-Sensoren: kleine Swift-Brücke (CoreLocation, CoreMotion), die Messwerte per C-FFI
  direkt an Rust gibt – nicht über JavaScript.
- Offline-Karten: Regionspakete (Ordner mit `manifest.json` und PMTiles) aus dem
  Region-Builder von ZeroGrid Base, gelesen mit der gemeinsamen Crate `core-maps`
  (lokaler Pfad im Workspace). Regionen liegen im Ordner `maps` neben `flights`; auf dem iPhone per Finder
  kopiert. Sind Regionen da, gewinnt die Offline-Karte.
- Online-Kartenkacheln: Anbieter mit passender Nutzungsbedingung (Standard: OpenFreeMap),
  Kachel-URL konfigurierbar. Kein Massendownload, keine Nutzung von
  `tile.openstreetmap.org` als Bulk-Quelle. Attribution immer anzeigen.

## Arbeitsweise

- Kleine, überprüfbare Schritte, je ein Commit.
- Vor jedem Commit müssen sauber durchlaufen:
  ```
  cargo fmt --all -- --check
  cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings
  cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors
  cargo test -p vario-app
  node --test apps/sky/ui/tests/*.test.js
  ```
  Die Sky-App gehört nicht zu den `default-members` und noch nicht zur CI.
- Exit-Status der Prüfungen nicht durch Pipes (`| tail`) verdecken.
- Kernlogik hat Tests. Filter-Tests prüfen gegen synthetische Profile mit bekanntem
  Steigwert; IGC-Tests prüfen den Roundtrip (lesen → schreiben → inhaltsgleich).
- Vor größeren Abhängigkeiten oder Abweichungen von der Architektur den Nutzer fragen.
- Klar benennen, was nur auf Linux bzw. nur im Simulator geprüft wurde. Keine Aussagen über
  das Verhalten auf dem echten Gerät, die dort nicht getestet wurden.
- Das Repository auf GitHub (`origin`) ist öffentlich: keine Wohnort-Koordinaten (GPS-Zeilen
  aus Sensorlogs von zu Hause entfernen), keine Zugangsdaten committen. Nur nach
  Rückfrage pushen.
- Fehlen Testdaten: mit synthetischen Profilen arbeiten, bis IGC-Dateien in `testdata/sky/`
  liegen.

## Nützliche Befehle

```
# Flug durch die simulierten Sensoren abspielen (Profile: demo, climb, thermal, sink)
cargo run -p sensor-sim --example replay -- --synthetic demo --speed 10
cargo run -p sensor-sim --example replay -- testdata/sky/flug.igc --fast --out /tmp/kopie.igc
```

```
# Vario hören: Flug durch Filter und Ton abspielen
cargo run -p vario-cli -- --synthetic demo
cargo run -p vario-cli -- testdata/sky/flug.igc --speed 4 --climb-threshold 0.5 --volume 0.4
# Ton ohne Soundkarte in eine WAV-Datei schreiben
cargo run -p vario-cli -- --synthetic demo --noise --wav /tmp/demo.wav
# Luftraumwarnung über dem Vario-Ton anhören (near oder alarm)
cargo run -p vario-cli -- --synthetic demo --alert near
```

```
# OpenAir-Datei prüfen: Lufträume je Kategorie und alle Meldungen
cargo run -p flight-core --example airspace -- ~/Downloads/de_asp_v2.txt
```

```
# App auf dem Desktop starten (simulierter Flug)
cargo run -p vario-app
# Selbsttest: drückt selbst auf Start, öffnet die Karte, gibt Seiteninhalt, Anzahl der
# Track-Punkte und Skriptfehler aus und beendet sich
VARIO_SMOKE_TEST=1 cargo run -p vario-app
# Länger fliegen lassen (Sekunden): nach 150 s in der ersten Thermik (Wind, keine
# Gleitzahl), nach 450 s im Gleitflug (Gleitzahl, Wind, Landepunkt); der ganze Flug vom
# Startplatz bis 60 s nach der Landung dauert gut 20 min (1240 s). Der Bericht nennt
# die Flugphase und ob die gespeicherten Flüge einen erkannten Start haben.
VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=450 cargo run -p vario-app
# Thermikassistent: Der erste Bart des Desktop-Flugs (Kreisen von 50 s bis 250 s) ist ein
# Steigfeld mit dem Kern 20 m östlich der Kreismitte. Die Zeile `thermal: view … | shift … |
# hold … | back … | tiles hidden … | tiles back … | map points <n> | circle svg dots <n>` sagt,
# was im Flug zu sehen war. Ab 150 s schlägt der Lauf fehl (Exit 1), wenn Kreisbild,
# „Verlagern“ oder die versteckten Kacheln fehlen; ab 300 s auch Haltezeit, die nach ihr
# zurückgekehrten Kacheln, „Zurück zum Bart“ und ein Kartenpunkt. Jeder Lauf zeigt außerdem
# mit gesetztem Zustand Kreisbild und Luftraumwarnung zugleich (`banner with circle: clear
# ja|nein`, dazu die Lagen von Balken, Kreis, Höhe, Wind und Steigwert); bei `nein` schlägt er
# fehl.
# Jeder Lauf prüft die drei Zeilen des Assistenten mit gesetztem Zustand (`assist thermal: …`,
# `assist thermal as expected: ja`) und schaltet ihn unter „Thermikassistent“ aus und wieder
# ein (`assistant: …`). Ausschalten vergisst die Bärte: `assist:` im Schlussbericht zeigt
# danach keinen Bart mehr, `thermal:` behält, was vorher zu sehen war.
# Thermikpunkte: Der Selbsttest schaltet „Thermikpunkte“ unter „Thermikassistent“ über den
# echten Knopf ein und holt die Punkte von einem falschen Abruf (`SmokeHotspots`, drei
# Testpunkte um die Mitte des angefragten Rechtecks, nie das Netz; nur mit `VARIO_SMOKE_KK7=1`
# ginge er wirklich zu kk7, das niemand tut). Er hat dafür ein erfundenes Gelände
# (`sim::SmokeGround`, nur mit `VARIO_SMOKE_TEST`, eine installierte Region gewinnt dort, wo sie
# das Gelände kennt): Hang vom Startplatz (1470,9 m) mit 0,5 m je m bis zum flachen Tal
# (719,6 m). Folgen: der Start wird nach der Höhe erkannt, es gibt einen Landepunkt, die
# Landung wird nach 30 s erkannt. Die Zeile
#   hotspots: stock 3 | requests 1 | next ja | cycle ja | picked landing ja | map markers 3 |
#   chosen ring ja | off clears ja
# heißt: `stock` Punkte im Bestand; `requests` Aufrufe des falschen Abrufs (1 bis 3 erlaubt);
# `next` die Zeile zeigte „Thermik …“; `cycle` „⇄“ war zu sehen, solange „Thermik“ eine der
# Zeilen war; `picked landing` die Tipps
# auf die Zeile (echte Zeigerereignisse) führten bis zum Landepunkt und zurück; `map markers`
# die meisten Marker auf einmal; `chosen ring` der Ring war zu sehen; `off clears` nach dem
# Ausschalten von „Thermikpunkte“ sind Marker, Ring und die Zeile „Thermik“ weg und es kommt
# keine Anfrage mehr (3 s lang beobachtet; das geschieht im Flug, wo die Sperre „am Boden“
# ohnehin jede Anfrage verbietet: dass Ausschalten und Sperre Anfragen verhindern, beweisen
# die Unit-Tests von `hotspot_store.rs`), danach wird wieder eingeschaltet. Ab 300 s
# geschieht das im Gleitflug bei etwa 281 s, wenn Bart, Thermik und Landepunkt zugleich in der
# Zeile stehen, und `off clears` gilt nur, wenn davor Marker (mindestens 1), Ring und die Zeile
# „Thermik“ alle da waren; unter 300 s wird erst am Ende ausgeschaltet und nur geprüft, dass nichts
# bleibt. Die Zeile `hotspots off: in the glide|at the end at page <s> | present before
# all|not all | …` nennt Zeit, Ort und davor/danach von Marken, Ring, Zeile und Anfragen. Der
# Sammler der Seite (`hotspotSeen`) läuft nur im Selbsttest (`window.smokeTest`). Dazu `hotspots
# shown: …` und `hotspots shown before a thermal: …` (welche Testpunkte die Engine nach und
# vor dem ersten Bart wählte: danach nur `reachable`; davor nie `weak` und nie ein fremder
# Ort, `own thermal` ist vor dem ersten Bart eine gültige Wahl) und `hotspots taps:`. Ab 150 s
# schlägt der Lauf fehl, wenn Bestand (mindestens 3), Anfragen (1 bis 3) oder `off clears`
# fehlen; ab 300 s auch `next`, `cycle`, `picked landing`, ein Marker oder der Ring. Die drei
# Testpunkte (`SMOKE_POINTS` in `hotspot_store.rs`): `reachable` (0,5), `weak` (0,10, unter
# 0,15) und `own thermal` (0,65, 425 m vom ersten
# Bart, also dessen Steigen); jeder hat eine eigene Wahrscheinlichkeit, damit der Test am
# Bestand erkennt, welcher gewählt wurde. Der Bestand liegt im Selbsttest in
# `$TMPDIR/vario-smoke-hotspots` und wird zu Beginn geleert; mit Wegwerf-`HOME` bleiben auch die
# Einstellungen des Rechners unberührt.
cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=150 target/debug/vario-app
cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=300 target/debug/vario-app
# Region per WLAN laden: Freigabe von ZeroGrid Base nachstellen (share-serve;
# --seed-region verschiebt den Ordner, also eine Kopie
# angeben) und den Selbsttest mit leerem HOME dagegen laufen lassen, damit der echte
# maps-Ordner unberührt bleibt
cargo run --release -p core-share --bin share-serve -- --data /tmp/share --port 8765 --seed-region /tmp/kopie-der-region
cargo build -p vario-app && HOME=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_SHARE=127.0.0.1:8765 target/debug/vario-app
# Region vom ZeroGrid Server laden: Server mit Wegwerf-Ordnern auf 127.0.0.1:18770 starten
# und eine Region veröffentlichen (`docs/SERVER.md`: per Base oder curl);
# der Selbsttest trägt die Adresse über das Feld „ZeroGrid Server“ ein, drückt „Verbinden“,
# lädt die erste angebotene Region und gibt danach `region list: …` (beide Kataloge,
# `serverError`), die gezeigte Liste und `server message:` aus
cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_SERVER=127.0.0.1:18770 target/debug/vario-app
# Unterwegs (Base nicht erreichbar, Server schon): VARIO_SMOKE_BASE mit einem geschlossenen
# Port dazu; der Selbsttest gibt die Liste vor dem Laden (Zustand „verfügbar“), ob beim
# erneuten Öffnen der Einstellungen ein Angebot verschwand (`fewest offers listed`) und die
# Zeile direkt nach „Laden“ („wird geladen“) aus
cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_BASE=127.0.0.1:<geschlossener Port> VARIO_SMOKE_SERVER=127.0.0.1:18770 target/debug/vario-app
# Flüge an Base senden: share-serve --pair (freier Port, nicht 8765, eigener Ordner)
# gibt `pair <code>` aus; der Selbsttest stoppt am Ende den Flug, trägt eine andere Adresse
# ein, koppelt über „QR-Code in Base scannen“ (Einstellungen → Verbindungen), sendet über
# „Neue an Base senden“, hebt die Verbindung auf und gibt `map source: <vorher> -> <nachher>`,
# `unpaired: …`, `sent: <n>` und den Status der Flüge aus. Der Code gilt einmal: für jeden
# Lauf share-serve neu starten.
cargo run --release -p core-share --bin share-serve -- --data "$(mktemp -d)" --port 18765 --pair
cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_PAIR='<code>' target/debug/vario-app
# Konto und Abgleich: Server mit Wegwerf-Ordnern (library und data in einem mktemp-Ordner,
# freier Port, z. B. 18774; `docs/SERVER.md`, Abschnitt „Abgleich“), ein Nutzer, die Einladung vorher
# einlösen (setzt das Passwort). Der Selbsttest stoppt den Flug, meldet sich unter „Konto“ an,
# lädt die Seite bei offener Rückfrage neu (danach abgemeldet, kein Flug am Server: `after the
# restart: …`), meldet sich wieder an (Rückfrage zu den Flügen: „Ja“), gibt Stand und Zeichen der Flüge aus, löscht den Flug über
# die Liste und prüft, dass er am Server gelöscht ist, dann „Jetzt abgleichen“ und sofort
# „Start“. Ohne Region-Download (dafür einen eigenen Lauf ohne VARIO_SMOKE_ACCOUNT).
# VARIO_SMOKE_RUN_S=30, damit der Flug sicher einen erkannten Start hat (sonst keine Rückfrage).
# Das Passwort steht nie in der Ausgabe.
cargo build -p vario-app -p zerogrid-server
D=$(mktemp -d); K=$(target/debug/zerogrid-server new-key)
printf 'library = "%s/lib"\ndata = "%s/data"\nupload_key = "%s"\nlisten = "127.0.0.1:18774"\n' "$D" "$D" "$K" > "$D/server.toml"
target/debug/zerogrid-server --config "$D/server.toml" &
C=$(target/debug/zerogrid-server --config "$D/server.toml" user add alex --display Alex | head -1)
curl -s -H 'Content-Type: application/json' -d "{\"code\":\"$C\",\"password\":\"<passwort>\",\"device\":{\"name\":\"curl\",\"app\":\"base\"}}" http://127.0.0.1:18774/api/v1/invites/redeem >/dev/null
HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=30 VARIO_SMOKE_SERVER=127.0.0.1:18774 VARIO_SMOKE_ACCOUNT='alex:<passwort>' target/debug/vario-app
kill %1
# Lufträume von openAIP laden (zweimal: erst neu, dann „aktuell“), mit leerem HOME
cargo build -p vario-app && HOME=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_OPENAIP=1 target/debug/vario-app
# 3D-Replay: kopiert die Region in den maps-Ordner (vor dem Laden der Seite; hat sie einen
# Unterordner, endet der Lauf sofort mit Exit 1) und am Ende den Flug in den Flugordner des
# Selbsttests, öffnet ihn über die Flugliste und geht mit den echten Knöpfen (und einem
# Mausziehen) durch das Replay. Die Zeile
#   replay: open ok | play ok | pause ok | still ok | drag ok | follow ok | dark ok | live ok |
#   close ok | start ok | errors ok
# heißt: `open` Gelände, Layer `replay-flight`, Neigung über 60°, Leiste da, Kasten des Flugs
# weg, eine offene Luftraumliste zu; `play` der Schieber läuft; `pause` er steht; `still` nach
# `idle` 1 s lang kein `render`; `drag` Ziehen schaltet auf „Frei“; `follow` „Frei“ →
# „Verfolgen“, der Schirm danach höchstens 5 m neben der Kartenmitte; `dark` Dunkel bei offenem
# Replay (neuer Stil, Replay, Layer und die Höhe der Kamera am Schirm bleiben) und zurück;
# `live` mit „Thermik“ an: während des Replays ist der Layer der Thermikkarte verborgen (auch
# nach dem neuen Stil), der Kachel-Handler bekommt keine Anfrage, es gibt keine Abfrage der
# Thermikpunkte des Ausschnitts und der Kasten „– m/s · – m“ ist weg; danach sind Layer, Kasten
# und „Folgen“ wie vorher; `close` kein Gelände, kein Layer, Neigung und Richtung 0, Drehen
# per Geste aus, Kasten wieder da; `start` erneut öffnen, dann „Start“ (mit einem Kern, der
# beim Schließen einen Fehler wirft): Replay zu, Vario läuft, Knopf „Stopp“; `errors` keine
# Skriptfehler. Ein Punkt ohne `ok` steht als `FAIL (<was zu sehen war>)` da und lässt den
# Lauf fehlschlagen (Exit 1). Die Region `mini` hat Höhen nur bis Zoom 2: Das Gelände ist
# dort flach, für die Prüfungen reicht das; das Aussehen braucht eine echte Region.
cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_REPLAY='fixtures/regions/mini;fixtures/flights-map/sylvenstein.igc' target/debug/vario-app
```

**3D-Replay, der Kern ist eine Kopie:** `apps/sky/ui/replay/replay-core.js` und `replay-view.js`
sind Kopien von `ui-shared/replay/` (Base nutzt dieselben Dateien mit MapLibre 6, Sky mit 5.24).
Nie die Kopie ändern: die Quelle in `ui-shared/replay/` ändern und kopieren
(`cp ui-shared/replay/*.js apps/sky/ui/replay/`; sonst schlägt `replay-copy.test.js` fehl), dann
Base prüfen: `node --test apps/base/ui/tests/*.test.mjs`, `(cd apps/base/ui && pnpm build)` und
Base' Selbsttest `OUTDOOR_SELFTEST_FLIGHTMAP=fixtures` (`docs/ENTWICKELN.md`). Kein Sonderzweig für
Sky im Kern; er nutzt nur, was MapLibre 5.24 und 6 beide haben.

Offline-Kartenregionen liegen im Ordner `maps` (Desktop: Datenordner der App; zum Testen
reicht dort ein Symlink auf eine Region von ZeroGrid Base). Der Desktop-Simulator fliegt über
dem Brauneck, also in deren Testregion.
Die Einstellungen sind eine Übersicht aus zehn Zeilen mit ihrem aktuellen Wert („Konto“,
„Verbindungen“; Fliegen: „Vario und Ton“, „Luftraumwarnung“, „Start und Landung“,
„Thermikassistent“; Karte: „Karten
und Darstellung“, „Thermikkarte“, „Luftraumdaten“; „Sensoren und Protokoll“). Jede öffnet ihre
Unterseite (`showSettings(sub)` und `SETTINGS_PAGES` in `app.js`, `#settings-<name>`,
`#sub-<name>`), „‹ Einstellungen“ führt zurück; die offene Unterseite wird nicht gemerkt. Die
Werte der Zeilen schreibt `showRowValues()` aus `SkyLogic.rowValues`. „Standardwerte“ gibt es auf
„Vario und Ton“, „Luftraumwarnung“, „Start und Landung“ und „Thermikassistent“ und setzt nur die Werte der eigenen
Seite zurück (`SkyLogic.resetPage`). Jeder Selbsttest prüft das (`settings rows: …` bis
`row values: …`).
Listen (Flüge, Regionen unter „Karten und Darstellung“, Luftraumdateien unter „Luftraumdaten“)
bestehen aus Zeilen ohne Knöpfe (`listRow` in `app.js`, `.zg-list-row` aus `design/components.css`):
Titel, eine Zeile Fakten, höchstens eine Marke. Antippen klappt die Zeile auf und zeigt ihre
Aktionen; höchstens eine Zeile je Liste ist offen und bleibt es, wenn die Liste neu gezeichnet
wird (`openRows`). Löschen braucht zwei Tipps. Eine installierte Region hat die Aktion
„Ausblenden“ / „Einblenden“: ausgeblendet bleibt sie auf dem Gerät (blass, Marke „ausgeblendet“;
gemerkt in `maps/.disabled.json` von `core-maps`, bleibt über Neustart und Aktualisieren); die
Karte und das Gelände nutzen sie dann nicht. Ein laufender Download zeigt Fortschritt und
„Abbrechen“ in der Zeile.
Die Seite „Instrumente“ hat zwischen Vario und Kacheln die Assistenzzeile (`#assist`, immer 56 px
hoch). Sie zeigt das Wichtigste nach `SkyLogic.assistLine`, in dieser Rangfolge: fehlende
Berechtigung (mit „Einstellungen“), unterbrochene Aufzeichnung (mit „OK“), den Hinweis „Standort
nur beim Verwenden“; solange gekreist wird der Thermikassistent („Verlagern“ mit Pfeil relativ
zur Flugrichtung durch die Luft, keine Meterzahl; „Zentriert · Ø +1,4“; oder leer); nach dem
Kreisen „Zurück zum Bart“ („Bart +1,8 · 240 m“, Pfeil relativ zum Kurs, ab 50 m, bis die
eingestellte Zeit um ist); sonst Richtung (Pfeil relativ zum Kurs) und Entfernung zum
nächsten Thermikpunkt („Thermik 1,8 km“, nur mit „Thermikpunkte“ an und einem erreichbaren
Punkt) und zum Landepunkt, sonst nichts. **Reihenfolge der Zeile:** Berechtigung,
Unterbrechung, Hinweis, Zentrierhilfe, dann Bart, Thermik, Landepunkt (`ASSIST_ORDER` in
`logic.js`; die erste vorhandene zeigt die Zeile). Gibt es mehr als eine der drei, steht „⇄“
in der Zeile, und ein Tipp wechselt reihum (`#assist-cycle`); die Wahl gilt, bis ein neuer
Bart erkannt wird oder ihre Zeile fehlt. Der Landepunkt bleibt so immer einen Tipp entfernt. Der Pfeil ist ein gezeichneter Pfeil mit Schaft (`#assist-arrow`, ein
`<span>` mit Inline-SVG), weil das alte ▲ schräg gedreht wie eine andere Richtung aussah. Beim
Kreisen und in der Haltezeit danach („Kreisansicht bleibt“; was ein Wiedereindrehen in der
Haltezeit, S-Kurven und ein GPS-Ausfall damit machen: `docs/ALGORITHMEN.md`, Abschnitt 12)
ersetzt das Kreisbild
(`#circle-view`, `renderThermal` in `app.js`, gerechnet in `SkyLogic.circlePicture`) die
Kacheln Tempo, Kurs und Gleitzahl (`.tiles.circling`, `.not-circling`); Höhe und Wind bleiben.
Das Bild ist nur `--ink` auf `--paper`: Punkte je Fix, groß bei starkem Steigen, hohl bei
Sinken, Pfeil von der Mitte zum Steig-Schwerpunkt, das eigene Dreieck, Flugrichtung oben. Weil
es den Platz der Kacheln nimmt, liegen „Stopp“, die Zeile der Aufzeichnung und die Infozeile
dann unter dem sichtbaren Teil von „Instrumente“ und brauchen ein Scrollen. Mit hoher Dämpfung
(„Vario und Ton“) werden die Unterschiede im Steigen rund um den Kreis flach, und die
Zentrierhilfe sagt nur noch „Zentriert“ (bei 10 s Dämpfung im Simulator 0,30 m/s Unterschied,
nötig sind 0,5 m/s; `docs/ALGORITHMEN.md`, Abschnitt 12). Die Bärte des Flugs stehen als Punkte
mit dem mittleren Steigen auf der Karte (`FlightMap.setThermals`); die Zahl nur, wo der
Kartenstil Glyphen hat. `render` zeichnet den Assistenten zuletzt, nach den Luftraumwarnungen:
Ein Fehler darin kann keine Warnung verhindern. Die ausführlichen Kästen `#permissions` und
`#interrupted` stehen nur noch bei gestopptem Vario unter den Kacheln. „Instrumente“ und die Karte
behalten Skys kontraststarke Farben (`--ink` auf `--paper`, 7:1); „Flüge“, „Einstellungen“, die
Reiter und „Start“ nehmen die gemeinsamen Werte (`--zg-*`).
Thermikpunkte (Aufbau; die Rechenregeln stehen in `docs/ALGORITHMEN.md`, Abschnitt 13):
`crates/flight-core/src/hotspots.rs` rechnet rein (Gleitzahl je Richtung, Ankunftshöhe, die
Wahl des Punkts mit Abhaken und Ruhe-Regeln, `HotspotChooser`). `vario-engine` hat in
`processor.rs` die Aufträge (`HotspotJob`: Reset, Punkte, eigener Bart, Kreisen, Wahl) und
`hotspot_worker.rs`: einen eigenen Thread `vario-hotspots`, der die Aufträge der Reihe nach
ausführt und höchstens alle 0,9 s wählt (die Geländeprüfung ist teuer; eine Vorprüfung mit dem
Gelände am Punkt, je Punkt einmal gelesen, wirft zu tief liegende Punkte vorher hinaus, mit
demselben Ergebnis). Jede Antwort trägt die Fix-Zeit ihrer Wahl; der Prozessor zeigt einen
Punkt nur, solange sie höchstens 5 s alt ist (ein hängender Thread lässt nichts stehen). Der
Layer eines Flugs bleibt offen, bis ein Layer einen Punkt bis 15 km um den Startplatz hat; eine
Liste, die erst im Flug kommt, zählt also noch. Das gemerkte Sinken zählt nie günstiger als
1,2 m/s (`glide_model_from`), und mit Wind ist die Gleitzahl in jeder Richtung nie besser als
die des Schulschirms (EN-A, 10 m/s, 1,2 m/s) im selben Wind (`ratio_towards`). `src-tauri/src/
hotspot_store.rs` ist der Bestand auf dem Gerät (`thermals/hotspots/<layer>.json` im
Datenordner) und der **einzige Weg zu kk7** (`HotspotStore::request`: Sperre, Bedarf, Takt,
erst dann `Fetch::get`). Befehle an die Seite: `hotspots_tick(latitude, longitude)` (mit jedem
Fix, auch im Flug: reicht die Layer an die Engine und holt am Standort, wenn die Sperre es
erlaubt, also nur am Boden), `hotspots_in_view(…)` (Punkte des Kartenausschnitts, höchstens 300,
und holt den Ausschnitt ab Zoom 9, nur mit „Thermik“ an; der Ausschnitt wird vorher nach außen
auf ein Raster von 0,05° erweitert) und
`hotspots_info` (Zahl der Punkte, Zeit des letzten Abrufs für die Zeile unter der Einstellung);
nur im Selbsttest `smoke_hotspot_names`. Ereignis `hotspots-changed` (ohne Inhalt) kommt nach
jedem Abruf mit neuen Punkten und nach „Thermik-Speicher leeren“; die Seite liest dann neu.
Die Seite ruft `hotspots_tick` sofort auf, wenn ein Status zum ersten Mal einen Fix hat, danach
alle 10 s, solange es einen gibt (am Boden und in der Luft), und einmal beim Einschalten
(`SkyLogic.hotspotTickPlace`, `SkyLogic.hotspotTickStep`). Bei „Start“ bekommt die Engine die
gespeicherten Layer schon in Rust (`hand_layers_at_start`, gewählt für den Ort des letzten
Abrufs), ohne auf die Seite zu warten; Übergeben ist nie eine Anfrage. Folgt die Karte dem
eigenen Standort, liest die Seite die Punkte des Ausschnitts spätestens alle 2 s, auch am
Boden; das Raster von 0,05° sorgt dafür, dass das GPS-Zittern dabei keine Anfragen in Folge
auslöst. Eine leere Antwort für die Umgebung sperrt dort 30 Tage lang eine neue Anfrage;
„Thermik-Speicher leeren“ ist der Ausweg. Hat am Standort kein Layer der Liste einen Punkt im
Umkreis von 15 km, holt `fetch_around` danach den ganzen Tag der Jahreszeit und dann das ganze
Jahr (`wider_layers`, je Aufruf eine Anfrage). „Am Boden“ (`Status::ground_still`) heißt: nicht
in der Luft und seit 10 s kein Fix mit 2 m/s oder mehr und kein Steigen oder Sinken ab 0,7 m/s; Fixe braucht es nicht (im Haus gibt es
kaum welche).
`status.thermal` trägt `next` (Punkt mit Entfernung) und `hotspotLayer`; die Karte zeigt Marker
(`FlightMap.setHotspots`, Deckkraft nach `SkyLogic.hotspotOpacity`) und den Ring. Die Seite
„Thermikassistent“ der Einstellungen hat den Knopf „Thermikpunkte“, die Reserve und darunter die
Zeile „412 Punkte · Umgebung zuletzt heute 9:40“ (`SkyLogic.hotspotInfoText`).

Die Statistik der Flüge (Knopf „Statistik“ neben der Überschrift von „Flüge“, Unterseite
`#flights-stats`, „‹ Flüge“ führt zurück; `showFlightStats`, `loadStats`) gilt für das Gerät: alle
lesbaren IGC-Dateien im Flugordner, gleich von welchem Konto, nur Aufzeichnungen mit erkanntem Start;
überlappen sich zwei zeitlich, zählt nur die längere. Kein Startwert, keine von Hand eingetragenen
Flüge, keine Startplätze (das Flugbuch mit Startwert steht in Base). `src-tauri/src/stats.rs` liest
je Datei die Fakten (`facts_of`; Start und Landung ohne Gelände erkannt, die Flugzeit kann also leicht
von Base abweichen) und füttert `core-stats` (Befehl `flight_statistics`). Die Fakten je Datei
werden nur im Speicher gemerkt, solange Name, Größe und Änderungszeit gleich sind (`Cache`); das erste
Öffnen nach dem Start der App liest alle Dateien einmal, verschwundene Dateien werden vergessen. Eine
laufende Aufzeichnung zählt mit dem Stand ihrer Datei. Die Oberfläche rechnet nichts: Zeitgrenzen und
Texte kommen aus `SkyLogic.stats*`, Summen, Rekorde und „noch x“ aus dem Kern. Ein Tipp auf einen
Rekord geht zur Flugliste zurück und klappt diesen Flug auf (gibt es ihn nicht mehr: „Dieser Flug ist
nicht mehr da.“). Der Selbsttest prüft das in den Zeilen `stats page`, `stats year`, `stats late
answer`, `stats failure`, `stats empty state`, `stats metric`, `stats step`, `stats record`,
`stats missing flight` und `stats errors`; späte Antwort, Fehler und leerer Zustand werden über die
Prüfstelle `statsCall` in `app.js` erzwungen. Der Schritt stoppt das Vario nicht selbst und
nennt in `stats page: vario=…`, ob es noch läuft; in jedem Lauf, in dem er vorkommt (ohne
`VARIO_SMOKE_SHARE`, `_SERVER`, `_PAIR`, `_ACCOUNT`, `_OPENAIP`), hat die Prüfung der Flugliste
davor schon „Stopp“ gedrückt (`vario=stopped`): Die Statistik liest dann die fertige Datei.
Was den Flug beschreibt, nimmt der Selbsttest vorher auf, noch während das Vario läuft
(`keep_flight` in `smoke.rs`, direkt vor dem ersten Schritt, der stoppt: Flugliste, Koppeln oder
Konto): Die Zeilen `airspace warning`, `warned on map`, `glide/wind/landing`, `marker`, `assist`,
`flight phase` und `thermal` des Schlussberichts zeigen diesen Stand im Flug, die Seite „Instrumente“
steht zweimal darin („(instruments page in flight, before the stop)“ und „(instruments page at
the end)“). Alles andere (Flugliste, `takeoff detected`, die übrigen Seiten) ist der Stand am Ende.
Eine Datei, die über das Konto kam und nicht von Sky geschrieben wurde, zählt mit ihrer ganzen
Länge, wenn in ihr kein Start erkannt wird; nur Skys Vermerk „ohne erkannten Start“ nimmt eine
Datei heraus. Mit `VARIO_SMOKE_RUN_S=30` sinkt der simulierte Flug
nur (4 Rekorde, kein „Bestes Steigen“), mit `VARIO_SMOKE_RUN_S=200` erscheinen alle 5.
Auf der Karte ist die eigene Position ein runder Punkt mit einem Kegel in Richtung des Kurses über
Grund; ohne Kurs gibt es keinen Kegel (`FlightMap.markerState()` für den Selbsttest).
Was sich rechnen lässt, steht ohne DOM in `ui/logic.js` (`SkyLogic`) und wird mit
`node --test apps/sky/ui/tests/*.test.js` geprüft (auch in der CI); alles andere prüft der
Desktop-Selbsttest (`assist: …`, `flight row: …`, `marker: …`).
Regionen kommen von zwei Adressen, beide unter „Verbindungen“: Karte „Base zu Hause“
(`map-source.txt`) und Karte „Server“ (`map-server.txt`, der eigene `zerogrid-server` über das
VPN, nur getippt, kein QR-Code, Lesen ohne Schlüssel; leer + „Verbinden“ entfernt die Adresse).
Die Felder stehen hinter „Adresse eingeben“ / „Adresse ändern“. Beide liegen im
Konfigurationsordner, geprüft wie die von Base. Die Liste liest beide Kataloge gleichzeitig mit
5 s Verbindungs-Zeitlimit (`CATALOG_CONNECT_TIMEOUT`); je Region gewinnt die höhere Version, bei
Gleichstand Base; dieselbe Adresse in beiden Feldern zählt nur als Base. „Laden“ liest die
Kataloge noch einmal und lädt von der Quelle mit der neuesten Version; bietet keine erreichbare
Quelle die Region an, kommt der Lesefehler (der von Base zuerst). Koppeln und Flüge senden
(`send.rs`) benutzen nur die Adresse von Base, nie die des Servers.

Lufträume liegen im Ordner `airspace` neben `maps`: OpenAir-Dateien (`.txt`) oder
openAIP-Exporte (`<land>_asp.geojson`). „Lufträume aktualisieren“ in den Einstellungen lädt
die gewählten Länder aus dem öffentlichen Export von openAIP
(`https://storage.openaip.net/openaip-system-exports/`), nur auf Knopfdruck und nur wenn sich
die Versionskennung (ETag, gemerkt in `airspace-etags.txt`) geändert hat. Lizenz CC BY-NC 4.0,
private Nutzung erlaubt; openAIP als Quelle immer nennen (Einstellungen und Karte). Die
Dateien kommen nicht ins Repository.
Zum Testen der Warnungen mit dem Desktop-Simulator `testdata/sky/airspace/brauneck-test.txt`
(erfundene CTR und TMA am Flugweg) in diesen Ordner kopieren; der Selbsttest gibt dann
den Text des Warnbanners aus. Warn-Einstellungen liegen in `airspace-warning.txt`.

Thermikkarte: Die Kacheln von kk7 (CC BY-NC-SA 4.0, nur nicht-kommerziell) liegen als
`thermals/<layer>/<z>/<x>/<y>.png` im Datenordner der App (nicht im Cache-Ordner, den iOS
leeren darf) und werden nie automatisch gelöscht; nur „Thermik-Speicher leeren“ in den
Einstellungen tut es. Es gibt keinen Abruf bei ausgeschalteter Thermikkarte, kein Vorabladen
und keine Nachbarkacheln (kk7-Regeln, Details in `docs/DATENQUELLEN.md`). Anfragen tragen
`?src=ZeroGrid`, höchstens 10 je Sekunde. Der Selbsttest läuft ohne Netz: Er liefert eine eingebaute Testkachel (rote Streifen, `SmokeTiles`) aus einem eigenen Ordner `$TMPDIR/vario-smoke-thermals` und prüft, dass Kacheln als Bild auf der Karte ankommen (`tilesLoaded`) und welche Deckkraft gilt;
nur mit `VARIO_SMOKE_KK7=1` geht er wirklich an kk7, das nur selten und mit leerem HOME tun:
`cargo build -p vario-app && HOME=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_KK7=1 target/debug/vario-app`.
Der Selbsttest stellt den Zustand der Thermikkarte von vor dem Test wieder her; `thermal report` zählt
Aufrufe des Kachel-Handlers (`requests`) und echte Netzabrufe (`fetches`, ohne
`VARIO_SMOKE_KK7` immer 0).

Flüge liegen als IGC-Dateien im Ordner `flights` (iOS: Dokumente-Ordner der App, in der
App „Dateien“ sichtbar; Desktop: Datenordner der App), Sensorlogs daneben in `logs`. Jeder
Flug reicht vom erkannten Start bis zur erkannten Landung (Abschnitt 9 in
`docs/ALGORITHMEN.md`); mehrere Flüge pro Sitzung sind möglich. Daneben läuft die ganze
Sitzung in einer versteckten Datei `.session-….igc` mit, die bei „Stopp“ verschwindet; ohne
erkannten Start, aber mit Bewegung wird sie zum Flug mit Vermerk „ohne erkannten Start“. Die
Dateien werden alle 10 s vollständig neu geschrieben.
Der Selbsttest schreibt seine Flüge in einen temporären Ordner
(`$TMPDIR/vario-smoke-test-flights`), der ohne eigenes `TMPDIR` von allen Läufen geteilt
wird. Für saubere Flugliste und Start-/Landeerkennung jedem Lauf ein eigenes `TMPDIR` geben
und nie zwei Läufe mit demselben Ordner gleichzeitig starten: Beim Start räumt die App
übrig gebliebene Sitzungsdateien auf.

Flüge an ZeroGrid Base senden: Unter „Einstellungen → Verbindungen“ scannt „QR-Code in Base
scannen“ den Code, den Base unter „Gerät verbinden“ zeigt (`zerogrid://pair?…`). Es gibt nur
noch diesen einen Scanner (`scan_code` in `send.rs`, `handleScanned` in `app.js`): Er nimmt
auch eine reine Adresse (`http(s)://…`, nur Karten) und Codes für ein Konto (öffnet „Konto“).
Koppeln setzt nach der Bestätigung von Base auch die Adresse der Karten. Danach steht dort
„● verbunden · <Adresse>“ mit „Verbindung aufheben“ (zweiter Tipp, nicht während des Sendens
und nicht im Flug); Aufheben lässt die Adresse stehen („◐ nur Karten – …“). Base
zeigt Sky als „<Gerätename> (Sky)“. Auf der Seite „Flüge“ sendet „Neue an Base senden (n)“
alle Flüge mit erkanntem Start, die noch nicht gesendet sind (der Knopf steht nur da, wenn Sky
gekoppelt ist; mit Konto steht darunter „Server: <Stand des Abgleichs>“, ohne Base und ohne Konto
ein Satz mit „Verbindungen öffnen“); „An Base senden“ in der aufgeklappten Zeile sendet einen
Flug einzeln, auch einen ohne erkannten Start oder einen, der in Base gelöscht wurde (Base
fragt dann). Gleicht ein Konto einen Flug mit dem Server ab, zählt der Abgleich
(`SkyLogic.sendView`): kein „nicht gesendet“, der Flug zählt nicht für „Neue an Base senden“
(mit Konto ist der Knopf weg, solange nichts wartet), und der Knopf in der Zeile heißt „Direkt
an Base senden“. Je Flug steht sonst der Status („nicht gesendet“, „gesendet“, „In Base bestätigen“,
„In Base gelöscht“, „kann nicht gesendet werden“), beim Öffnen der Seite und danach alle 5 s,
solange sie offen ist, fragt Sky Base nach Flügen, die dort auf eine Antwort warten
(`refresh_flight_transfers`). Bevor Base als nicht erreichbar gilt, versucht Sky es nach
1 und 2 s noch zweimal (Trail nicht). Koppeln, Senden und Nachfragen schreiben ein Log mit
dem genauen Grund eines Fehlers nach `transfer.log` im Datenordner der App (iOS:
`Library/Application Support/de.zeibig.zerogrid.sky/transfer.log`, holen mit `devicectl
device copy from … --domain-type appDataContainer`; über 256 KB wird es zu
`transfer.log.1`; Selbsttest: `$TMPDIR/transfer.log`). Fehler kommen aus
Rust als Code (`transfer_…`) und bekommen ihren Text in `app.js`. Pairing und Status liegen
in `transfer` im Datenordner der App (iOS: „Application Support“, nicht „Dokumente“, und
ohne Backup, weil dort der Schlüssel liegt: Sky nimmt den Ordner bei jedem Start und vor und
nach dem Koppeln aus dem Backup); der Selbsttest nimmt
`$TMPDIR/vario-smoke-test-transfer`. **Sperre:** Gesendet wird nur, während das Vario
gestoppt ist („Senden geht nur, wenn Sky gestoppt ist.“). „Start“ und das Verlassen der App
halten ein laufendes Senden sofort an; das nächste Senden macht dort weiter. Auf dem Desktop
hält schon jeder Fokusverlust des Fensters an: Beim Selbsttest mit `VARIO_SMOKE_PAIR` das
Fenster nicht anklicken oder wegschalten. Das Senden selbst steht in `src-tauri/src/send.rs`
und `crates/core-transfer`.

Konto und Abgleich mit dem ZeroGrid Server: Unterseite „Konto“ der Einstellungen (die Anmeldung
nur, wenn der Server unter „Verbindungen“ Konten hat oder Sky ein Konto hat; sonst ein Satz, was
fehlt). Die Kommandos
und die Sperre („höchstens eine Runde, nie während das Vario läuft“, `SyncGate`) stehen in
`src-tauri/src/sync.rs`, Konto, Stand und Lager in `crates/sky-sync`. Abgeglichen wird jede
lesbare IGC-Datei mit erkanntem Start als Eintrag `recording` (Kennung aus dem Inhalt, wie beim
Senden an Base), in beide Richtungen; Sky liest das Flugbuch (`flight`) nicht. Konto und Stand
liegen in `sync` im Datenordner der App (`account.json` mit dem Zugang, `state.json`, `parts/`
für angefangene Downloads; iOS: „Application Support“, wie `transfer` ohne Backup, bei jedem
Start und vor und nach dem Anmelden ausgenommen); der Selbsttest nimmt
`$TMPDIR/vario-smoke-test-sync`. Die Seite fragt alle 10 s nach einer Runde, `sky-sync` lässt
nur alle 60 s eine laufen (nach Fehlern länger, bis 10 min); „Stop“, Löschen und „Jetzt
abgleichen“ erzwingen eine. „Start“, Fokusverlust und eine neue Serveradresse brechen eine Runde
sofort ab; im Flug-Ordner liegt nie eine halbe Datei. Eine neue Serveradresse unter „Verbindungen“
meldet das Konto ab, die Flüge bleiben. Nur „Löschen“ in Sky löscht überall; verschwindet eine
Datei anders, holt Sky sie wieder. Passwort und Zugang stehen in keinem Log und keiner
Fehlermeldung. Der Scanner (`VarioSensorsPlugin.swift`) lässt dafür auch `zerogrid://invite`
und `zerogrid://login` durch.

Einstellungen liegen als Textdatei (`settings.txt`, Kartenstil in `map-style.txt`, Hell/Dunkel und Relief in `map-look.json`) im
Konfigurationsordner der App; das Format definiert `flight-core`.

Prüfen auf dem iPhone am Kabel: Gerätelog live mit `idevicesyslog` (Meldungen aus Swift
beginnen mit `vario:`), Absturz nachstellen mit `devicectl … process terminate --kill`,
Regionen kopieren mit `devicectl … copy to`; Befehle in `docs/sky/ios-test.md`, Abschnitt 5.

Rust ist per `rustup` im Home-Verzeichnis installiert (`~/.cargo/bin`). Auf dem Mac läuft
die Shell von Claude Code unter Rosetta; die Toolchain ist trotzdem nativ arm64
(`aarch64-apple-darwin`). `timeout` gibt es auf macOS nicht.
Bei Selbsttests mit leerem `HOME=$(mktemp -d)` erst bauen und dann die fertige Datei
starten (wie oben): `cargo` unter einem leeren `HOME` findet `rustup` nicht mehr.

## Fachliche Leitplanken

- Standardwerte Vario-Ton: Steigton ab +0,2 m/s, Sinkton ab −2,5 m/s, dazwischen Stille.
  Schwellen, Lautstärke und Dämpfung sind einstellbar und werden dauerhaft gespeichert.
- Tracking: 1 Hz, Ausgabe als IGC. Die Dateien sind nicht signiert (kein gültiger G-Record),
  also nicht für Wettbewerbe/Rekorde gedacht.
- Einheiten intern SI (m, m/s, Pa, s); Umrechnung nur in der Anzeige.
- iOS später: Standortberechtigung „Immer“, Background-Modes `location` und `audio`,
  Audio-Session-Kategorie `playback` (Ton trotz Stummschalter) mit `mixWithOthers`: Der Ton
  mischt sich mit anderen Apps; nur so darf iOS ihn nach einem Anruf im Hintergrund
  wieder starten.
