# Übergabe Server-Adresse in Trail (und Sky) an den Mac (Tasks 10 und 11)

Stand: 2026-12-03 · Branch `feature/server-library` (von `main`) · Plan
`docs/superpowers/plans/2026-12-03-server-kartenbibliothek.md` · Entwurf
`docs/superpowers/specs/2026-12-03-server-kartenbibliothek-design.md`

Das Vorhaben ist erst fertig, wenn ein echtes iPhone eine Region vom echten Server geladen hat.

## Trail

### Erledigt (Linux)

- Tasks 1 bis 8: `zerogrid-server`, Veröffentlichen aus Base, Zusammenführen zweier Kataloge in
  `core-maps` (siehe `git log main..feature/server-library`).
- Task 9: zweite Adresse im Kern und in der FFI (`crates/core-app/src/regions.rs`,
  `crates/core-ffi/src/share.rs`), unter Linux getestet.
- Task 10 (dieser Commit): die Swift-Seite in Trail und diese Übergabe.
  **Swift ließ sich auf Linux nicht bauen und wurde nicht kompiliert. Der Mac-Build steht aus; der
  erste Schritt unten ist der Build.** Geschrieben wurde gegen die Rust-Signaturen der FFI und gegen
  die vorhandenen Aufrufe für die Adresse von Base in denselben Dateien.

### Was neu in Swift ist

- `RegionsController.swift`: `serverSource` (veröffentlicht, wie `source`), `serverError` (aus
  `list?.serverError`), `setServerSource(_:)` (wie `setSource(_:)`: speichert über den Kern, leert
  die Liste, liest neu). `show(_:)` übernimmt `list.serverSource`. Der Status des Selbsttests hat
  zusätzlich `server_error=0|1` neben `catalog_error`.
- **Text zu `region_busy` geändert:** „Die Region wird gerade geladen.“ (vorher „Die Region wird
  bereits geladen“). Der Kern meldet `region_busy` jetzt auch, wenn eine Region während des Ladens
  gelöscht oder ausgeschaltet wird.
- `RegionsScreen.swift`: Abschnitt heißt jetzt „Vom Desktop und vom Server“. Unter der Zeile für
  Base (und deren Hinweis „Desktop nicht erreichbar“) eine Zeile „Server“: ohne Adresse „Noch keine
  Serveradresse.“, mit Adresse die Adresse (`server-source`), immer der Knopf „Adresse eingeben“
  (`server-type`). Kein QR-Scan. Der Knopf öffnet den Alert „Adresse des Servers“ (Platzhalter
  `10.8.0.1:8770`, „Übernehmen“/„Abbrechen“; leer übernehmen entfernt die Adresse). Kann der
  Server nicht gelesen werden: „Server nicht erreichbar.“ (`server-error`), darunter der Grund
  und „Erneut versuchen“ (`server-retry`). Beide Hinweise können gleichzeitig stehen; die Liste
  zeigt trotzdem alles Erreichbare.
- `AppStart.swift`: Startargument `-serverSource <url>` (nur mit `-selftest`, nur im Debug-Build),
  wie `-catalogSource`.
- Neuer Unit-Test `ZeroGridTrailTests/ServerSourceTests.swift`: Normalisieren und Löschen der
  Adresse über den Kern, die Adresse von Base bleibt unberührt, das Startargument, der neue Text zu
  `region_busy`.
- Routen von Base, Koppeln und Tour senden benutzen weiter nur die Adresse von Base; die Serveradresse
  geht dort nie hin.

### Namen

Aus der FFI abgeleitet (uniffi macht aus snake_case camelCase), beim ersten Lauf von
`build-core.sh` gegen `apps/trail/Generated/outdoor_core.swift` prüfen:

| Rust | Swift |
|---|---|
| `server_source()` | `serverSource() throws -> String` |
| `set_server_source(source)` | `setServerSource(source:) throws -> String` |
| `RegionList.server_source` | `RegionList.serverSource: String` |
| `RegionList.server_error` | `RegionList.serverError: String?` |

`RegionList` wird in Swift nirgends von Hand gebaut (keine Previews oder Fakes), nur vom Kern
geliefert.

### Schritte auf dem Mac

1. **Branch holen, Kern bauen, Bindings neu erzeugen.** `git fetch`, `git checkout
   feature/server-library`. Dann in `apps/trail`: `scripts/build-core.sh && xcodegen generate`
   (das erzeugt `Generated/outdoor_core.swift` neu, mit den Namen oben, und nimmt die neue
   Testdatei ins Projekt). Zur Sicherheit vorher `cargo test -p core-app -p core-ffi`.
2. **Bauen.** Swift-Fehler in `RegionsController.swift`, `RegionsScreen.swift`, `AppStart.swift`
   und `ServerSourceTests.swift` beheben. Jede Korrektur im Commit nennen.
3. **Tests.** `scripts/test.sh -only-testing:ZeroGridTrailTests/ServerSourceTests`, dann
   `scripts/test.sh` ganz (Unit- und UI-Tests; die UI-Tests der Regionen laufen wie bisher gegen
   `share-serve`). Neue UI-Tests gegen den Server gibt es nicht.
4. **Server für den Test auf dem Entwicklungsrechner.** `zerogrid-server` wie im README, Abschnitt
   „ZeroGrid Server“, mit eigener Konfiguration starten, `listen` auf der Heimnetz-Adresse des
   Rechners statt `127.0.0.1` (Port 8770). Aus Base unter Karten → Server eine kleine Region
   veröffentlichen, die auf dem iPhone noch nicht installiert ist. Den Schlüssel braucht nur Base;
   in Trail wird er nie eingegeben, Lesen braucht keinen.

### Prüfliste auf dem iPhone

1. **Feld setzen.** Regionen → „Adresse eingeben“ unter „Server“, die Heimnetz-Adresse des
   Rechners mit Port eingeben (kurz `host:port` genügt). Die Zeile zeigt danach die Adresse als
   `http://…/`. Neustart der App: die Adresse bleibt. Leer übernehmen: „Noch keine Serveradresse.“,
   danach wieder eintragen.
2. **Liste mit Base aus und an.** Base mit Freigabe an: Angebote von Base und vom Server stehen
   gemeinsam in der Liste. Freigabe in Base aus, herunterziehen: „Desktop nicht erreichbar“ steht,
   die Angebote des Servers trotzdem, nach höchstens etwa 5 s. Server aus, Base an: „Server nicht
   erreichbar.“ und die Angebote von Base. Beide aus: beide Hinweise.
3. **Laden vom Server.** Die nur dort veröffentlichte Region laden; sie erscheint unter „Auf dem
   iPhone“, Karte und Routing gehen dort.
4. **Unterbrechen und Fortsetzen.** Eine größere Region vom Server laden, mitten drin „Abbrechen“,
   dann erneut „Laden“: der Fortschritt beginnt nicht bei 0. Einmal auch durch kurzes Ausschalten
   des WLANs statt „Abbrechen“. Eine installierte Region löschen oder ausschalten, während ihr
   Update läuft: „Die Region wird gerade geladen.“
5. **Routen von Base gehen weiter.** Mit eingetragener Serveradresse „Vom Desktop übernehmen“: die
   Routen kommen von Base wie bisher. Im Protokoll des Servers erscheint dabei keine Anfrage nach
   `routes.json`.
6. **Tour senden geht weiter.** Eine Tour an die gekoppelte Base senden; im Protokoll des Servers
   erscheint dabei keine Anfrage.
7. **Laden über die VPN-Adresse.** Einmal mit der Adresse des Servers im VPN (Klartext-HTTP, etwa
   `10.8.0.1:8770`) statt der Heimnetz-Adresse, das iPhone im VPN: Liste und Laden einer Region
   gehen. Falls nicht: den Hinweis unter „Server“ wörtlich notieren, ob iOS nach dem lokalen Netz
   gefragt hat, ob eine IP oder ein Rechnername eingetragen war, und ob im Protokoll des Servers
   überhaupt eine Anfrage ankam (sonst blockiert iOS sie, App Transport Security oder Berechtigung).
8. **Neue Texte ansehen.** Ein Laden vom Server unterbrechen (Server beenden): „Laden fehlgeschlagen
   – Verbindung unterbrochen (…)“. Eine Region, die keine Quelle mehr anbietet: „Diese Region wird
   nicht mehr angeboten“. Löschen einer Region: „… Vom Desktop oder vom Server lässt sie sich wieder
   laden.“ Das Eingabefenster der Serveradresse: „Die Adresse des ZeroGrid-Servers, …“. Notieren,
   ob ein Text abgeschnitten wird oder nicht passt.
9. **Fehler als Liste zurück nach Linux.** Jeden Fund mit Schritt, erwartetem und tatsächlichem
   Verhalten.

### Offene Punkte, die nur das Gerät beantwortet

- **Klartext-HTTP an den Server:** `NSAllowsLocalNetworking` erlaubt HTTP im lokalen Netz. Für eine
  IP-Adresse (wie im Test) sollte das reichen; ein Rechnername im VPN statt einer IP könnte von App
  Transport Security abgelehnt werden. Bitte notieren, falls die Liste dann „Server nicht
  erreichbar.“ zeigt.
- **Berechtigung für das lokale Netz:** Im Heimnetz greift sie wie bei Base. Ob iOS sie über ein
  VPN (später) auch verlangt, ist ungeprüft.
- **Texte, die nur „Desktop“ nannten:** auf Linux nur als Zeichenketten geändert (Prüfliste,
  Schritt 8); ob sie in Swift so kompilieren und passen, zeigt erst der Mac.

## Sky

### Erledigt (Linux)

- Task 11 (Commit „Add the server address to Sky“): das Feld „ZeroGrid Server“ in Sky
  (`apps/sky`, Crate `vario-app`). Rust und die Web-Oberfläche sind auf Linux gebaut und getestet:
  `cargo test -p vario-app` (darunter neue Tests für zwei Quellen und die getrennte Datei der
  Adresse) und der Desktop-Selbsttest `VARIO_SMOKE_SERVER` gegen einen echten `zerogrid-server`
  auf `127.0.0.1:18770`, in den vorher die Testregion `mini` veröffentlicht wurde: Adresse über das
  Feld eingetragen, „Verbinden“, `mini` geladen und installiert, keine Skriptfehler; gegen einen
  Port ohne Server steht „Server nicht erreichbar.“ unter der Liste.
  **Die iOS-App von Sky wurde nicht gebaut** (geht nur am Mac); auf macOS und dem iPhone ist nichts
  davon geprüft.

### Was neu ist

- `src-tauri/src/share.rs`: Adresse in `map-server.txt` im Konfigurationsordner neben
  `map-source.txt`, gleiche Prüfung; leer speichern entfernt sie. Die Regionsliste liest beide
  Kataloge gleichzeitig (`core_maps::read_offers`, Verbindungs-Zeitlimit 5 s statt 20 s), je Region
  die neueste Version, bei Gleichstand Base; dieselbe Adresse in beiden Feldern zählt nur als Base.
  `RegionList` hat `serverSource` und `serverError` (JSON wie `catalogError`). „Laden“ liest die
  Kataloge noch einmal und lädt von der Quelle mit der neuesten Version; bietet keine erreichbare
  Quelle die Region an, kommt der Lesefehler (Base zuerst), sonst „unknown region“.
- `src-tauri/src/lib.rs`: Kommandos `get_map_server`, `set_map_server`; `download_region` ist
  jetzt `async`, weil es die Kataloge liest (bis zu 5 s, nicht mehr auf dem Hauptthread).
- `ui/index.html`, `ui/app.js`: Einstellungen → unter „ZeroGrid Base im WLAN“ (und dem Koppeln)
  das Feld „ZeroGrid Server“ (Platzhalter `10.8.0.1:8770`) mit „Verbinden“, ohne QR-Knopf. Unter
  der Regionsliste „Server nicht erreichbar. (<Grund>)“, wenn der Katalog des Servers nicht
  gelesen werden kann; die übrigen Regionen bleiben in der Liste.
- `src-tauri/src/smoke.rs`: `VARIO_SMOKE_SERVER=<adresse>` (Befehl in `apps/sky/CLAUDE.md`).
- Koppeln und Flüge senden (`send.rs`) benutzen weiter nur die Adresse von Base.

### Schritte auf dem Mac

1. **Branch holen.** `git fetch`, `git checkout feature/server-library`.
2. **Prüfungen wie in `apps/sky/CLAUDE.md`** (fmt, clippy, `cargo test` ohne die App,
   `cargo test -p vario-app`).
3. **Desktop-Selbsttest auf macOS** gegen einen Server auf dem Mac: `zerogrid-server` wie im
   README, Abschnitt „ZeroGrid Server“, mit Wegwerf-Ordnern auf `127.0.0.1:18770` starten, eine
   kleine Region veröffentlichen (aus Base oder mit `curl` wie im README), dann
   `cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_SERVER=127.0.0.1:18770 target/debug/vario-app`.
   Erwartet: `region download: … "state":"done"`, `region list: … serverError=null`,
   `script errors: []`.
4. **iOS bauen und aufs iPhone bringen** wie in `docs/sky/ios-test.md`.
5. **Server für das iPhone:** wie bei Trail (oben, Schritt 4), `listen` auf der Heimnetz-Adresse
   des Rechners, Port 8770; eine Region veröffentlichen, die auf dem iPhone noch nicht ist. In Sky
   wird kein Schlüssel eingegeben.

### Prüfliste auf dem iPhone

1. **Feld setzen.** Einstellungen → „ZeroGrid Server“: die Heimnetz-Adresse des Rechners mit Port
   (`host:port` genügt), „Verbinden“. Das Feld zeigt danach `http://…/`. App beenden und neu
   starten: die Adresse bleibt. Feld leeren, „Verbinden“: die Regionen des Servers verschwinden aus
   der Liste; danach wieder eintragen.
2. **Liste mit Base aus und an.** Freigabe in Base an: Regionen von Base und vom Server stehen
   gemeinsam in der Liste. Freigabe aus: „Desktop nicht erreichbar …“, die Regionen des Servers
   trotzdem, nach höchstens etwa 5 s. Server aus, Base an: „Server nicht erreichbar. (…)“ und die
   Regionen von Base. Beide aus: beide Hinweise, installierte Regionen bleiben.
3. **Laden vom Server.** Die nur dort veröffentlichte Region laden; sie erscheint als
   „installiert“, die Karte zeigt sie offline.
4. **Unterbrechen und Fortsetzen.** Eine größere Region vom Server laden, mitten drin „Abbrechen“,
   dann erneut „Laden“: der Fortschritt beginnt nicht bei 0. Einmal auch durch kurzes Ausschalten
   des WLANs statt „Abbrechen“.
5. **Koppeln und Flüge senden gehen weiter an Base.** Mit eingetragener Serveradresse mit Base
   koppeln (oder gekoppelt bleiben) und einen Flug senden: er kommt in Base an; im Protokoll des
   Servers erscheint dabei keine Anfrage.
6. **Unterwegs: Base aus, Server an.** Freigabe in Base aus (oder Base beendet), Server an:
   - Regionen, die nur der Server anbietet, zeigen „verfügbar“, neuere Versionen „Update
     verfügbar“ (nicht mehr „auf dem Desktop“).
   - Seite wechseln und die Einstellungen wieder öffnen (mehrmals): die Angebote des Servers
     bleiben stehen und verschwinden nicht kurz.
   - „Laden“ antippen: die Zeile zeigt sofort „wird geladen“ mit „Abbrechen“, auch wenn das Lesen
     der Kataloge noch bis zu 5 s dauert; kein englischer Text beim zweiten Tippen.
   - Server mitten im Laden beenden: „Verbindung unterbrochen. Nochmal laden setzt den Download
     fort.“
   - Ohne Region: der Hinweis lautet „Keine Region installiert. Regionen von ZeroGrid Base oder vom
     Server laden (unten) …“.
7. **Laden über die VPN-Adresse.** Wie bei Trail (Prüfliste, Schritt 7): Adresse im VPN über
   Klartext-HTTP, Liste und Laden müssen gehen. Falls nicht: „Server nicht erreichbar. (…)“
   wörtlich notieren, ob iOS nach dem lokalen Netz gefragt hat, IP oder Rechnername, und ob im
   Protokoll des Servers eine Anfrage ankam.
8. **Fehler als Liste zurück nach Linux**, mit Schritt, erwartetem und tatsächlichem Verhalten.

### Offene Punkte, die nur das Gerät beantwortet

- **Klartext-HTTP und lokales Netz:** wie bei Trail (oben). Sky lädt über `core-maps` (`ureq`),
  nicht über die Web-Ansicht; ob iOS über ein VPN die Berechtigung für das lokale Netz verlangt,
  ist ungeprüft.
- **Texte, die nur „Desktop“ nannten:** auf Linux geändert und mit dem Selbsttest unterwegs
  (`VARIO_SMOKE_BASE`, Befehl in `apps/sky/CLAUDE.md`) geprüft; auf dem Gerät ansehen (Prüfliste,
  Schritt 6).
