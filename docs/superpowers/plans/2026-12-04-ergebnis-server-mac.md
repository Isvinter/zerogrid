# Ergebnis des Gerätetests: Regionen vom ZeroGrid Server in Trail und Sky (Tasks 10 und 11)

Stand: 2026-12-04 · Branch `feature/server-library`, geprüft ab `22004b7` · Übergabe
`docs/superpowers/plans/2026-12-03-uebergabe-server-mac.md`

Getestet auf dem Mac (Xcode 27.2) und dem iPhone 13 Pro Max, beide Apps als Build dieses Branchs
über die installierten Apps gespielt (Daten blieben). Server: `zerogrid-server` (Debug-Build dieses
Branchs) auf dem Mac, `listen` auf der Heimnetz-Adresse, Port 8770, Wegwerf-Bibliothek. Base auf
Linux, ebenfalls dieser Branch.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `cargo test -p core-app -p core-ffi`, `cargo fmt --check` | Bestanden. |
| Trail: `build-core.sh`, `xcodegen generate` | Die erzeugten Namen stimmen mit der Tabelle der Übergabe (`serverSource()`, `setServerSource(source:)`, `RegionList.serverSource`, `RegionList.serverError`). |
| Trail: Build | **Ohne eine Änderung am Swift-Code**; keine Warnungen in den geänderten Dateien. |
| Trail: `scripts/test.sh` | Bestanden: 171 Unit-Tests (darunter die 4 neuen `ServerSourceTests`), 94 UI-Tests. |
| Sky: `cargo clippy -p vario-app --all-targets -D warnings`, `cargo test -p vario-app` | Bestanden (66 Tests). Clippy und Tests über den ganzen Workspace nicht auf dem Mac (Base braucht cmake). |
| Sky: Desktop-Selbsttest `VARIO_SMOKE_SERVER` auf macOS | Bestanden gegen einen Server auf `127.0.0.1:18770` mit `isarwinkel-achensee` (per `curl` veröffentlicht): `state: done`, `serverError=null`, `script errors: []`. |
| Sky: Selbsttest unterwegs (`VARIO_SMOKE_BASE` geschlossener Port) | Bestanden: „Desktop nicht erreichbar …“, Angebot „verfügbar“, `fewest offers listed 1`, sofort „wird geladen 0 %“, Region installiert. |
| Sky: iOS-Build (`cargo tauri ios build --debug --target aarch64`) | Bestanden. |

## Veröffentlichen aus Base

Bestanden. Base (Linux) hat `noerdliches-alpenvorland-nordtirol` (Version `202612031416`, mit
`search.sqlite`) auf den Server am Mac veröffentlicht: Upload, sieben Dateien je einmal mit
`offset=0`, Commit `200`, danach im Katalog. Der Schlüssel des Testservers hatte 32 Zeichen ohne
verwechselbare Zeichen, weil er in Base abgetippt werden musste.

Erster Versuch mit `isarwinkel-achensee` vom Mac: Paket vom 18.11. ohne Suche (das Manifest nennt
kein `search.sqlite`). Trail meldete zu Recht „nicht durchsuchbar, neu bauen“; kein Fehler.

## Trail

| Schritt | Ergebnis |
|---|---|
| 1 Feld setzen | Bestanden (Adresse, Neustart, leer übernehmen). |
| 2 Liste mit Base aus und an | Bestanden, alle vier Fälle (Server aus vom Mac aus beendet). |
| 3 Laden vom Server | Bestanden. Karte (auch Hausnummern), Routing und Suche gehen. |
| 4 Unterbrechen und Fortsetzen | „Abbrechen“ und „Laden“: bestanden, Fortsetzung per Range (`206`). **WLAN aus: Fund 1.** |
| 5 Routen von Base | Bestanden; keine Anfrage nach `routes.json` am Server. |
| 6 Tour senden | Bestanden; keine Anfrage am Server. |
| 7 VPN | Nicht geprüft (noch kein VPN). |
| 8 Texte | Bestanden, nichts abgeschnitten. „Laden fehlgeschlagen – Verbindung unterbrochen (…)“ durch Beenden des Servers wurde in Trail nicht ausdrücklich bestätigt (in Sky schon). |

## Sky

| Schritt | Ergebnis |
|---|---|
| 1 Feld setzen | Bestanden. |
| 2 Liste mit Base aus und an | Bestanden. |
| 3 Laden vom Server | Bestanden. |
| 4 Unterbrechen und Fortsetzen | Bestanden (Abbrechen und WLAN aus). |
| 5 Koppeln und Flüge senden | Bestanden; keine Anfrage am Server. |
| 6 Unterwegs | Bestanden. Server mitten im Laden beendet (vom Mac aus): „Verbindung unterbrochen. Nochmal laden setzt den Download fort.“ sofort; nach dem Neustart des Servers setzte „Laden“ fort, ohne fertige Dateien noch einmal anzufordern. |
| 7 VPN | Nicht geprüft (noch kein VPN). |

## Funde (zurück nach Linux)

1. **Download bleibt nach WLAN aus/an ohne Meldung stehen** (Trail, Schritt 4). Erwartet: Nach
   dem Wiedereinschalten läuft der Download weiter oder bricht mit „Verbindung unterbrochen“ ab.
   Tatsächlich: Er lief nach dem Wiedereinschalten kurz weiter, blieb dann nach einigen Sekunden
   bei „wird geladen x %“ stehen, ohne Fehler. Erst Schließen und Öffnen des Regionsblatts zeigte
   „Server nicht erreichbar.“ (siehe Fund 2); „Erneut versuchen“ ging, danach setzte der Download
   an der alten Stelle fort. Im Protokoll des Servers: `dem.pmtiles` um 11:03:51 begonnen, die
   Fortsetzung mit `206` (noch 93 MB) erst um 11:05:24.
   Ursache im Code: `DefaultFetcher` (`crates/core-maps/src/fetch.rs`) setzt nur
   `timeout_connect` (20 s) und `timeout_recv_response` (30 s); für den laufenden Datenstrom gibt
   es kein Zeitlimit. Eine halb tote Verbindung nach dem Wechsel des WLANs blockiert das Lesen so
   lange, bis iOS sie aufgibt. Betrifft Trail und Sky und das Laden von Base genauso, ist also
   älter als dieser Branch. Vorschlag: Zeitlimit, wenn eine Weile kein Byte kommt (etwa 30 s), als
   `connection`-Fehler, damit die bekannte Meldung „Verbindung unterbrochen“ erscheint;
   `ureq::timeout_recv_body` passt nicht, weil es für den ganzen Körper gilt.
2. *(klein, unklar)* **Einmal „Server nicht erreichbar.“ direkt nach Fund 1**, obwohl Server und
   WLAN liefen; „Erneut versuchen“ ging sofort. Möglich: Folge der hängenden Verbindung oder iOS
   kurz nach dem Wiedereinschalten des WLANs noch nicht bereit. Mit dem Fix für Fund 1 erneut
   ansehen.

## Offene Punkte der Übergabe

- **VPN** (Trail und Sky, je Schritt 7): Klartext-HTTP über eine VPN-Adresse, App Transport
  Security bei einem Rechnernamen, Berechtigung „lokales Netz“ über das VPN. Ungeprüft, bis ein
  VPN steht.

## Behoben auf Linux und Nachtest (Stand `9931c91`)

- **Fund 1:** `DefaultFetcher` liest den Körper einer Antwort auf einem eigenen Thread
  (`IdleReader`, `crates/core-maps/src/fetch.rs`); kommt 30 s lang kein Byte, endet der Download
  mit `region_download` („Verbindung unterbrochen“). Test `crates/core-maps/tests/fetch_idle.rs`.
- Am Mac: `cargo fmt`, `clippy -D warnings` und die Tests von `core-maps`, `core-app`, `core-ffi`,
  `vario-app` bestanden; Trail 171 Unit-Tests und die 7 UI-Tests der Regionen (unterbrochenes
  Laden gegen das gebremste `share-serve`) bestanden. Trail und Sky neu gebaut und auf das iPhone
  gespielt.
- Auf dem iPhone: **Fund 1 und Fund 2 nachgetestet, bestanden** (WLAN aus/an beim Laden vom
  Server; kein dauerhaftes Stehenbleiben mehr, Fortsetzen an der alten Stelle, kein grundloses
  „Server nicht erreichbar.“).
- **Trail Schritt 8 nachgeholt:** Server mitten im Laden beendet (vom Mac aus): „Laden
  fehlgeschlagen – Verbindung unterbrochen (…)“ sofort; damit bestanden.
- Nicht eigens geprüft: „Abbrechen“ während eines Hängers. Der Kern prüft das Abbrechen nur
  zwischen zwei Datenstücken, im Hänger greift es also erst nach höchstens 30 s (vorher nie).
- Offen bleibt nur das **VPN** (Trail und Sky, je Schritt 7).
