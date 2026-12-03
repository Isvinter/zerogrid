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
7. **Fehler als Liste zurück nach Linux.** Jeden Fund mit Schritt, erwartetem und tatsächlichem
   Verhalten.

### Offene Punkte, die nur das Gerät beantwortet

- **Klartext-HTTP an den Server:** `NSAllowsLocalNetworking` erlaubt HTTP im lokalen Netz. Für eine
  IP-Adresse (wie im Test) sollte das reichen; ein Rechnername im VPN statt einer IP könnte von App
  Transport Security abgelehnt werden. Bitte notieren, falls die Liste dann „Server nicht
  erreichbar.“ zeigt.
- **Berechtigung für das lokale Netz:** Im Heimnetz greift sie wie bei Base. Ob iOS sie über ein
  VPN (später) auch verlangt, ist ungeprüft.
- **Texte, die nur „Desktop“ nennen:** „Laden fehlgeschlagen – läuft die Freigabe am Desktop noch?“
  (`region_download`) und „Der Desktop bietet diese Region nicht mehr an“ (`region_unknown`)
  erscheinen auch bei Regionen vom Server. Auf dem Gerät ansehen, ob das stört.
