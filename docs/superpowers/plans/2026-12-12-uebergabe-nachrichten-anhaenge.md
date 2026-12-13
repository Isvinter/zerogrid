# Übergabe Nachrichten, Meilenstein 3a (Anhänge: Server und Base)

Stand: 2026-12-12 · Branch `feature/messages-attachments` (von `main`) · Plan
`docs/superpowers/plans/2026-12-12-nachrichten-meilenstein-3a-anhaenge-base.md` · Entwurf
`docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md`

Nachrichten können jetzt ein Bild, einen Kartenpunkt, eine Route oder eine Tour tragen. Gebaut sind
Server und Base. Solange der Server zu Hause in der alten Version läuft, bleiben Nachrichten mit
Anhang in Base „wartend“; Text geht weiter wie bisher.

Reihenfolge: (a) ohne den echten Server ausprobieren, (b) sichern und ausrollen, (c) Prüfliste.

In dieser Datei stehen absichtlich keine echten Adressen, Namen oder Schlüssel. `<server>` ist der
Rechner zu Hause (SSH), `<adresse>` die Adresse aus „Verbindungen → Server“ (z. B.
`192.0.2.45:8770`). Die beiden Konten heißen hier `alex` (du, in Base) und `kim`.

## Ergebnis am Gerät (2026-12-13)

Der Server zu Hause ist ausgerollt, die Prüfliste (c) ist durchgegangen: **alles in Ordnung**, mit dem
echten Konto und einem Testkonto gegen den echten Server.

- Beide Konten liefen in **einer** Base, mit schnellem Ab- und Anmelden, auch bei den Schritten
  während einer laufenden Übertragung. Zwei Rechner gleichzeitig sind nicht geprüft.
- Ausgelassen: „Server kurz stoppen“ (freiwillig) und „Hinweis auf fehlende Fotos“ (nur mit dem
  Testserver).

Der Abschnitt darunter und die Liste (c) zeigen den Stand vor dieser Prüfung.

## Was geprüft ist und was nicht

**Geprüft** unter Linux: alle Tests von Kern, Server und Oberfläche und die Selbsttests für
Nachrichten, Abgleich, Konten, Statistik und Aufbau. Der Selbsttest der Nachrichten schickt
Bild, Punkt, Route und Tour zwischen Base und einem zweiten Gerät hin und her, gegen einen eigenen
Testserver.

**Nicht geprüft**, deshalb in der Liste unten:

- der echte Server und zwei echte Rechner über das VPN,
- ein HEIC-Foto von einem echten iPhone (nur Testbilder),
- eine echte Maus: Der Test erzeugt seine Klicks selbst,
- wie Vorschau und Dialoge auf einer echten Karte aussehen (der Test hat keine Karte),
- die Dateiauswahl hinter „+ → Bild“ (im Test durch einen festen Pfad ersetzt).

**Trail zeigt Anhänge noch nicht.** Bis Meilenstein 3b gilt:

- Eine Nachricht mit Anhang erscheint in Trail gar nicht, auch ihr Text nicht.
- Eine Tour, die du in Base übernimmst, kommt über den Abgleich auch nach Trail und **zählt dort in
  der Statistik mit**. In Base zählt sie erst, wenn du es einschaltest.
- Benenne eine übernommene Tour bis dahin nicht in Trail um. Sonst geht am Server verloren, dass sie
  übernommen ist.

## (a) Ausprobieren ohne den echten Server

Zuerst nachsehen, ob noch ein früherer Testserver läuft:

```sh
pgrep -ax zerogrid-server
```

Kommt eine Zeile, den Prozess mit `kill <Nummer>` beenden. Sonst startet der neue Server nicht
(„Address already in use“), Base redet mit dem alten, und der kennt die neuen Codes nicht („Den Code
gibt es nicht“).

Dann mit einem Testserver auf diesem Rechner, in Wegwerf-Ordnern:

```sh
cargo build -p zerogrid-base -p zerogrid-server
D=$(mktemp -d); K=$(target/debug/zerogrid-server new-key)
printf 'library = "%s/lib"\ndata = "%s/data"\nupload_key = "%s"\nlisten = "127.0.0.1:18774"\n' "$D" "$D" "$K" > "$D/server.toml"
target/debug/zerogrid-server --config "$D/server.toml" &
target/debug/zerogrid-server --config "$D/server.toml" user add alex --display Alex | head -1
target/debug/zerogrid-server --config "$D/server.toml" user add kim --display Kim | head -1
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" target/debug/zerogrid-base
```

In Base unter **Einstellungen → Verbindungen → Server** die Adresse `127.0.0.1:18774` eintragen,
„Verbindung prüfen“, „Einladung einlösen“ mit dem ersten Code. Für ein zweites Fenster als Kim
denselben letzten Befehl in einem zweiten Terminal noch einmal starten (er legt einen eigenen
Ordner an) und den zweiten Code einlösen.

Wer den Block noch einmal ausführt, beendet vorher den laufenden Testserver. Einen neuen Code für
den laufenden gibt `target/debug/zerogrid-server --config "$D/server.toml" user invite alex`.

Danach beide Fenster schließen, `kill %1`, die Ordner löschen.

Der Selbsttest macht alles allein (etwa eine halbe Minute, dabei Maus und Tastatur in Ruhe lassen):

```sh
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_MESSAGES=1 target/debug/zerogrid-base
```

Am Ende steht ein Bericht mit `"ok":true`.

## (b) Sichern und ausrollen

**Server und Base heben beim ersten Start ihre Datenbank an (Server auf Schema 4, Base auf Schema
16). Die alten Versionen starten damit nicht mehr. Zurück geht es nur mit der Sicherung.**

### Server auf dem Surface

1. **Bauen** (auf diesem Rechner):

   ```sh
   cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl
   file target/x86_64-unknown-linux-musl/release/zerogrid-server   # static-pie linked
   scp target/x86_64-unknown-linux-musl/release/zerogrid-server <server>:
   ```

2. **Dienst stoppen, `data` sichern, die Sicherung prüfen** (auf `<server>`):

   ```sh
   sudo systemctl stop zerogrid-server
   sudo test -e /var/backups/zerogrid/vor-anhaengen.tar && echo "GIBT ES SCHON" || sudo tar -C /var/lib/zerogrid -cf /var/backups/zerogrid/vor-anhaengen.tar data
   sudo tar -tf /var/backups/zerogrid/vor-anhaengen.tar > /dev/null && echo ok
   sudo ls -l /var/backups/zerogrid/vor-anhaengen.tar
   ```

   **Nur weitermachen, wenn `ok` dasteht** und die Größe zu deinen Daten passt. Sonst die Datei
   löschen und die Schritte noch einmal, solange Schritt 3 noch nicht gemacht ist.

   Steht da `GIBT ES SCHON`, hast du schon gesichert. Ist das von einem früheren Versuch, seit dem
   der alte Server wieder lief, die Datei löschen und neu sichern. War Schritt 3 aber schon gemacht,
   **nicht** neu sichern: Dann enthielte die Datei die neue Datenbank.

   Den Namen bitte so lassen: Die tägliche Sicherung löscht nach etwa sieben Tagen alles, was
   `data-….tar` heißt.

3. **Ersetzen und starten:**

   ```sh
   sudo cp -n /usr/local/bin/zerogrid-server /usr/local/bin/zerogrid-server.vor-anhaengen
   sudo install -m 0755 zerogrid-server /usr/local/bin/
   sudo systemctl start zerogrid-server
   systemctl status zerogrid-server --no-pager
   ```

   `-n` überschreibt nichts: Auch wenn du den Schritt wiederholst, bleibt das alte Programm
   erhalten. `zerogrid-server.alt` vom letzten Ausrollen ist noch älter und passt nicht zu dieser
   Sicherung.

4. **Prüfen:** `curl http://<adresse>/api/v1/status` enthält `"attachments":true`. Direkt nach dem
   Start kann die Abfrage ein paar Sekunden lang scheitern. Fehlt `attachments`, läuft noch die alte
   Datei. Startet der Dienst nicht, steht der Grund in `journalctl -u zerogrid-server -n 50`.

### Zurück zur alten Version des Servers

**Gefahrlos ist das nur, solange seit Schritt 3 noch kein Gerät abgeglichen hat**, also vor allem,
wenn der neue Server gar nicht erst startet. Base, Trail und Sky gleichen von allein ab, sobald sie
den Server erreichen.

**Hat schon ein Gerät abgeglichen, bitte erst fragen, nicht zurückgehen.** Der Grund:

- Der Server nummeriert alle Änderungen. Jedes Gerät merkt sich die letzte Nummer, die es gesehen
  hat, und fragt nur nach höheren. Die Sicherung ist älter und zählt ab ihrem Stand weiter. Neue
  Änderungen bekommen dann Nummern, die ein Gerät für schon gesehen hält: **Sie kommen dort nicht
  an, ohne Fehlermeldung.**
- Was seit der Sicherung abgeglichen wurde, fehlt am Server. Die Geräte schicken es nicht noch
  einmal, denn für sie ist es schon oben.
- Einen sicheren Weg, ein Gerät alles neu holen zu lassen, gibt es bisher nicht. Ab- und wieder
  anmelden hilft in Base und Trail nicht, die Nummer bleibt. **Das Konto nicht von einem Gerät
  entfernen**: Das löscht dort auch, was am Server fehlt.

Ist der neue Server nur kurz gestört, lieber stoppen und fragen: Ohne Server arbeiten die Geräte
weiter und gleichen später ab.

Wenn es wirklich zurückgehen soll, Zeile für Zeile, und bei einer Fehlermeldung anhalten:

```sh
sudo systemctl stop zerogrid-server
sudo tar -tf /var/backups/zerogrid/vor-anhaengen.tar > /dev/null && echo ok
sudo mv -T /var/lib/zerogrid/data /var/lib/zerogrid/data.neu
sudo tar -C /var/lib/zerogrid -xpf /var/backups/zerogrid/vor-anhaengen.tar
sudo install -m 0755 /usr/local/bin/zerogrid-server.vor-anhaengen /usr/local/bin/zerogrid-server
sudo systemctl start zerogrid-server
systemctl status zerogrid-server --no-pager
curl http://<adresse>/api/v1/status
```

Nach der zweiten Zeile muss `ok` dastehen. Scheitert das Entpacken (vierte Zeile), die Daten des neuen
Servers zurückholen und ihn wieder starten; das alte Programm ist dann noch nicht eingesetzt:

```sh
sudo mv -T /var/lib/zerogrid/data /var/lib/zerogrid/data.halb
sudo mv -T /var/lib/zerogrid/data.neu /var/lib/zerogrid/data
sudo systemctl start zerogrid-server
```

`data.halb` ist nur der halb entpackte Rest; gibt es noch kein `data`, scheitert die erste Zeile, das
macht nichts. Hat alles geklappt: Am Ende läuft der Dienst (`active (running)`), und die
Antwort enthält `"messages":true`, aber kein `attachments`. `data.neu` aufheben: Darin steht alles,
was seit dem Ausrollen dazukam. Die neue Base kann bleiben; einmal beenden und neu starten, damit sie
merkt, dass der Server keine Anhänge mehr nimmt.

### Base

Vor dem ersten Start der neuen Base: Base beenden und den **ganzen** Datenordner kopieren (README,
„Backup“). Trail und Sky müssen nicht neu gebaut werden.

## (c) Prüfliste

Mit zwei Rechnern oder zwei Konten im selben Base (dann zum Nachsehen jeweils ummelden).

**Bilder**

- [ ] „+“ → Bild: ein Foto im Querformat und eines im Hochformat. Bei Kim stehen beide richtig
      herum; ein Klick zeigt sie groß, Esc schließt.
- [ ] Ein **HEIC-Foto von einem echten iPhone**: kommt als Bild an, richtig gedreht.
- [ ] **Einstellungen → „Bilder in voller Auflösung senden“** einschalten, dasselbe Foto noch einmal:
      Es kommt in voller Größe an. Den Schalter danach wieder ausschalten (an geht auch der
      Aufnahmeort mit).

**Punkt, Route, Tour – jeweils hin und zurück**

- [ ] „+“ → Punkt von der Karte, mit Namen. Bei Kim: „Auf Karte“ zeigt die Nadel an der richtigen
      Stelle, „Route hierher“ öffnet „Planen“.
- [ ] Eine gespeicherte Route senden. Kim: „Ansehen“, zurück, „Übernehmen“. Sie steht in den Routen
      mit „Übernommen von Alex“, Kims geplante Route ist unverändert.
- [ ] Eine Tour mit Fotos senden und dieselbe ohne Fotos (Haken weg). Beide kommen so an.
- [ ] Eine **große Tour** mit vielen Fotos. Schon „Übernehmen“, bevor alle Fotos da sind: Base sagt,
      wie viele fehlen. Später „Ergänzen“: Die fehlenden kommen dazu, keines ist doppelt. („Ergänzen“
      gibt es nur auf dem Rechner, auf dem übernommen wurde.)
- [ ] Solange die Fotos dieser Tour noch unterwegs sind, schreibt ihr euch: Text kommt in beide
      Richtungen an, ohne auf die Fotos zu warten (spätestens nach der Datei, die gerade läuft).
- [ ] Ein Foto in der übernommenen Tour löschen, danach „Ergänzen“, falls angeboten: Das gelöschte
      kommt nicht wieder.
- [ ] An der übernommenen Tour **„Zählt in meiner Statistik“** ein- und ausschalten: Die Zahlen unter
      „Statistik“ ändern sich mit.

**„Senden an …“**

- [ ] An einer offenen Tour, an einem großen Foto, an einer gewählten Route und an einem Suchtreffer.
- [ ] **Rechte Maustaste** auf der Karte: Ein Klick öffnet das Menü mit „Punkt senden an …“ und
      „Route hierher“. Mit gedrückter rechter Taste ziehen dreht die Karte und öffnet **kein** Menü.

- [ ] **An ein gesperrtes Konto:** auf `<server>`
      `sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user disable kim`,
      dann gleich einen Punkt über „Senden an …“ an Kim. Der Dialog sagt „An Kim gesendet“, im
      Gespräch steht kurz darauf „Nicht gesendet · Empfänger nicht erreichbar“. Dasselbe mit
      `user enable kim`, dann „Erneut versuchen“: Es kommt an. (Base liest die Kontakte etwa alle
      zehn Minuten neu; danach steht ein gesperrtes Konto nicht mehr zur Auswahl.)

**Löschen**

- [ ] Eine Tour mit vielen Fotos senden und die Nachricht **gleich danach** „Bei mir löschen“. Bei Kim
      kommt trotzdem alles an, auch alle Fotos.
- [ ] Kim löscht ihre Nachricht: Bei dir ist sie noch da. Deine Tour ist unverändert.

**Beide Konten in einem Base**

- [ ] Als Alex eine Tour senden, abmelden, als Kim anmelden, übernehmen, abmelden, wieder als Alex
      anmelden. Jedes Konto sieht nur seine Touren und seine Gespräche.

**Aussehen**

- [ ] Die Seite hinter dem Dialog „Senden an …“ ist abgedunkelt.
- [ ] Die Vorschau von Tour, Route und Punkt ist auf deiner echten Karte gut zu erkennen, auch auf der
      Online-Karte und bei vielen Höhenlinien.

**Wenn du magst**

- [ ] Server kurz stoppen, ein Bild senden: Es bleibt „wartend“ und geht nach dem Start von allein
      hinaus.
- [ ] Trail: Eine Nachricht mit Bild erscheint dort nicht, Text danach schon.

**Ganz zuletzt** (beendet den Testserver)

- [ ] **Hinweis auf fehlende Fotos**, nur mit dem Testserver aus (a), nie im echten Datenordner: als
      Alex angemeldet den Testserver mit `kill %1` beenden (im Terminal, in dem er gestartet wurde),
      das Tourpaket `fixtures/tours/zugspitze-mini.zip` in „Touren“ importieren, in `$T/media/` genau
      eine `.jpg`-Datei löschen und die Tour mit Fotos an Kim senden. Base sagt „An Kim gesendet.
      1 Foto oder Notiz konnte nicht mitgeschickt werden.“ Wer danach weiter ausprobieren will,
      startet den Testserver im selben Terminal wieder:
      `target/debug/zerogrid-server --config "$D/server.toml" &`

Was auffällt, bitte mit Schritt und Uhrzeit notieren; die Nachrichten selbst nicht weitergeben.
