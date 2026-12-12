# Übergabe Nachrichten, Meilenstein 1 (Server und Base)

Stand: 2026-12-12 · Branch `feature/messages` (von `main`) · Plan
`docs/superpowers/plans/2026-12-11-nachrichten-meilenstein-1-server-base.md` · Entwurf
`docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md`

Meilenstein 1 ist gebaut und unter Linux geprüft: Der Server verteilt Textnachrichten zwischen
Konten, Base hat den Bereich „Nachrichten“. Der echte Server zu Hause läuft noch in der alten
Version; solange er nicht ausgerollt ist, bleiben Nachrichten in Base „wartend“ (die Uhr am
Eintrag). Diese Übergabe hat drei Teile: (a) ausprobieren ohne den echten Server, (b) den Server
auf dem Surface ausrollen, (c) mit einem zweiten Konto am echten Server prüfen.

In dieser Datei stehen absichtlich keine echten Adressen, Namen oder Schlüssel. `<server>` ist
der Rechner zu Hause (SSH), `<adresse>` die Adresse, die in Base unter „Verbindungen → Server“
steht (z. B. `192.0.2.45:8770`), `<name>` ein Anmeldename.

## Was unter Linux geprüft wurde und was nicht

**Geprüft:** `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
`cargo test --workspace`, `cargo check -p core-ffi`, `node --test` der Oberfläche,
`pnpm typecheck` und `pnpm build`, dazu die Selbsttests `OUTDOOR_SELFTEST_MESSAGES` (neu),
`OUTDOOR_SELFTEST_SYNC`, `OUTDOOR_SELFTEST_ACCOUNTS` und `OUTDOOR_SELFTEST_SHELL`. Der neue
Selbsttest startet einen eigenen Testserver mit drei Konten und geht mit echten Maus- und
Tastatureingaben durch alles, was Base kann: schreiben, Antwort in etwa einer Sekunde mit „1“ am
Knopf, Zeilenumbruch, leeres Feld, Scrollstelle, „Bei mir löschen“, „Empfänger nicht erreichbar“
mit „Erneut versuchen“, „Unterhaltung leeren“ und der Wechsel zu einem zweiten Konto im selben
Base und zurück. Er hat einen Fehler gefunden, der behoben ist: Eine vom Server abgelehnte
Nachricht stand in Base weiter als „wartend“ da, bis zufällig etwas anderes ankam.

**Nicht geprüft:**

- **Die Systembenachrichtigung.** Im Selbsttest ist das Fenster immer vorn, dann zeigt Base
  absichtlich keine. Ob sie auf diesem Linux erscheint, wenn Base im Hintergrund ist, steht in
  der Liste unten (Punkt 5).
- **Der echte Server zu Hause** mit der neuen Version und echte Geräte über das VPN.
- **Trail** kann noch keine Nachrichten (Meilenstein 2). Trail und Sky in ihrer jetzigen Version
  überspringen die neuen Eintragsarten; am Abgleich ihrer Touren, Routen und Flüge ändert sich
  nichts.

## (a) Ausprobieren ohne den echten Server

Mit einem Testserver auf diesem Rechner, in Wegwerf-Ordnern. **Nicht** den echten Datenordner
von Base nehmen und nicht die Adresse des Servers zu Hause.

```sh
cargo build -p zerogrid-base -p zerogrid-server
D=$(mktemp -d); K=$(target/debug/zerogrid-server new-key)
printf 'library = "%s/lib"\ndata = "%s/data"\nupload_key = "%s"\nlisten = "127.0.0.1:18774"\n' "$D" "$D" "$K" > "$D/server.toml"
target/debug/zerogrid-server --config "$D/server.toml" &
target/debug/zerogrid-server --config "$D/server.toml" user add alex --display Alex | head -1
target/debug/zerogrid-server --config "$D/server.toml" user add kim --display Kim | head -1
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" target/debug/zerogrid-base
```

(`target/` steht für den Zielordner von Cargo.) In Base:

1. **Einstellungen → Verbindungen → Server**: Adresse `127.0.0.1:18774`, „Verbindung prüfen“,
   dann „Einladung einlösen“ mit dem ersten Code und einem selbst gewählten Passwort → Alex.
2. **Konto → Abmelden**, auf der Anmeldeseite „Einladung einlösen“ mit dem zweiten Code → Kim.
3. **Nachrichten** (Leiste: „Nachr.“) → „Neue Nachricht“ → Alex → etwas schreiben, Enter.
4. Abmelden, als Alex anmelden: „1“ am Knopf, Kims Nachricht im Gespräch, antworten.

Zwei Konten im selben Base sehen sich nicht gleichzeitig; für „kommt in Sekunden an“ braucht es
zwei Geräte (Teil c). Danach Base schließen, `kill %1`, die Ordner `$D` und `$T` löschen.

Schneller geht es mit dem Selbsttest, der alles allein macht und mit einem Bericht endet:

```sh
cargo build -p zerogrid-base -p zerogrid-server
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_MESSAGES=1 target/debug/zerogrid-base
```

## (b) Den Server auf dem Surface ausrollen

Nach `apps/server/deploy/` und dem README, Abschnitt „Dauerbetrieb zu Hause mit VPN“. **Die
neue Version hebt die Datenbank im Ordner `data` beim ersten Start auf Schema 3. Eine ältere
Version startet danach nicht mehr mit diesem `data`; zurück geht es nur mit der Sicherung.**

1. **Bauen** (auf diesem Rechner, auf dem Branch bzw. nach dem Merge auf `main`):

   ```sh
   cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl
   file target/x86_64-unknown-linux-musl/release/zerogrid-server   # static-pie linked
   scp target/x86_64-unknown-linux-musl/release/zerogrid-server <server>:
   ```

2. **Dienst stoppen** und **`data` sichern** (auf `<server>`):

   ```sh
   sudo systemctl stop zerogrid-server
   sudo tar -C /var/lib/zerogrid -cf /var/backups/zerogrid/data-vor-nachrichten.tar data
   sudo ls -l /var/backups/zerogrid/data-vor-nachrichten.tar
   ```

   **Achtung:** Die tägliche Sicherung löscht alles, was `data-….tar` heißt, nach etwa sieben
   Tagen, also auch diese Datei. Wer sie behalten will, benennt sie um:

   ```sh
   sudo mv -n /var/backups/zerogrid/data-vor-nachrichten.tar /var/backups/zerogrid/vor-nachrichten.tar
   ```

3. **Binärdatei ersetzen** (die alte zur Sicherheit aufheben) und **starten**:

   ```sh
   sudo cp /usr/local/bin/zerogrid-server /usr/local/bin/zerogrid-server.alt
   sudo install -m 0755 zerogrid-server /usr/local/bin/
   sudo systemctl start zerogrid-server
   systemctl status zerogrid-server --no-pager
   ```

4. **Prüfen:**

   ```sh
   curl http://<adresse>/api/v1/status
   ```

   Die Antwort enthält `"messages":true` (und wie bisher `"accounts":true` und `"sync":true`).
   Direkt nach dem Start kann die Abfrage noch scheitern („Could not connect“): der Server hebt
   erst die Datenbank und lauscht dann. Nach ein paar Sekunden noch einmal fragen. Fehlt
   `"messages"`, läuft noch die alte Binärdatei (`sha256sum` beider Dateien vergleichen).
   Startet der Dienst nicht, steht der Grund in `journalctl -u zerogrid-server -n 50`.

**Zurück, falls etwas schiefgeht:** Dienst stoppen, `/var/lib/zerogrid/data` durch den Inhalt
der Sicherung ersetzen (Besitzer `zerogrid`), `zerogrid-server.alt` zurück nach
`/usr/local/bin/zerogrid-server`, starten. Die Sicherung heißt `vor-nachrichten.tar`, oder noch
`data-vor-nachrichten.tar`, wenn sie nicht umbenannt wurde (Schritt 2). Nachrichten, die
inzwischen geschrieben wurden, sind dann am Server weg. **Nur, solange noch kein Gerät mit dem
neuen Server abgeglichen hat**; sonst vorher fragen (warum, steht in
`2026-12-12-uebergabe-nachrichten-anhaenge.md`, „Zurück zur alten Version des Servers“).

**Base:** die neue Base (nach dem Merge) hebt ihren Datenordner beim ersten Start auf Schema 15.
Vorher den Datenordner von Base sichern, wie im README unter „Backup“; eine ältere Base öffnet
ihn danach nicht mehr. Trail und Sky müssen nicht neu gebaut werden.

## (c) Zweites Konto am echten Server und Prüfliste

Ein zweites Konto legst du auf `<server>` an, als Benutzer des Dienstes (sonst gehören neue
Dateien in `data` root, und der Server kann sie nicht schreiben):

```sh
sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user add <name> --display <Name>
```

Die erste Zeile ist der Einladungscode (gilt sieben Tage, einmal). Dieses Konto meldest du auf
einem zweiten Rechner mit der neuen Base an oder, zum Ausprobieren, im selben Base über
„Einladung einlösen“. Für „kommt in Sekunden an“ braucht es zwei Rechner mit Base (Trail kann es
erst mit Meilenstein 2).

Prüfliste zum Abhaken:

- [ ] **Text hin und zurück:** „Neue Nachricht“ zeigt das andere Konto; schreiben, Enter; die
      Nachricht ist kurz „wartend“ (Uhr am Eintrag), dann gesendet; beim anderen erscheint sie;
      die Antwort kommt zurück. Umschalt+Enter macht eine neue Zeile.
- [ ] **Zähler:** Ist bei dir ein anderer Bereich offen (z. B. „Planen“), steht nach der Antwort
      eine Zahl am Knopf „Nachr.“ und am Gespräch in der Liste. Gespräch öffnen: Zahl weg.
- [ ] **Zustellung in Sekunden:** zwischen zwei Rechnern ohne „Jetzt abgleichen“: die Antwort ist
      in wenigen Sekunden da, nicht erst nach einer Minute.
- [ ] **Löschen nur bei sich:** „Bei mir löschen“ an einer Nachricht (fragt nach) und
      „Unterhaltung leeren“ (fragt nach): bei dir weg, beim anderen noch da.
- [ ] **Systembenachrichtigung:** Ein anderes Fenster nach vorn holen (einmal auch Base
      minimieren), das andere Konto schreibt: Erscheint eine Meldung mit Name und Text? Wenn
      nicht, notieren, ob Base im Hintergrund oder minimiert war.
- [ ] **Base schließen und öffnen:** Gespräche, Zähler und Entwürfe? Gespräche und Zähler sind
      wieder da; ein angefangener, nicht gesendeter Text ist nach dem Neustart weg (Entwürfe
      bleiben nur, solange Base läuft).
- [ ] **Gesperrtes Konto** (wenn du magst): `user disable <name>` auf `<server>`, dann eine
      Nachricht an dieses Konto → „Nicht gesendet · Empfänger nicht erreichbar“, auch in einem
      schon bestehenden Gespräch; `user enable <name>`, „Erneut versuchen“ → gesendet, und das
      Konto bekommt sie.

Was dabei auffällt, bitte mit Schritt und Uhrzeit notieren; die Nachrichten selbst nicht
weitergeben.
