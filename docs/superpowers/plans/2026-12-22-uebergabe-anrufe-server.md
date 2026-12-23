# Übergabe Anrufe, Meilenstein 1: Server, Relay und Prüfung

Stand: 2026-12-23 · Branch `feature/anrufe` · Plan
`docs/superpowers/plans/2026-12-22-anrufe-meilenstein-1-server-kern.md` · Entwurf
`docs/superpowers/specs/2026-12-21-anrufe-design.md`

Danach kann der Server Anrufe vermitteln, und das Relay (coturn) läuft dauerhaft statt nur für den
Versuch. Trail und Sky ändern sich nicht. Trail zeigt die Zeile eines Anrufs bis Meilenstein 2 als
„Anhang“. Base zeigt sie richtig, wenn es aus diesem Branch gebaut ist.

Reihenfolge: (a) bauen und hinüberkopieren, (b) Relay und Firewall, der Server läuft dabei weiter,
(c) Server sichern und ersetzen, (d) die neun Prüfungen. Zeit für (a) bis (c): etwa eine halbe Stunde.

## Platzhalter

Das Repository ist öffentlich, deshalb stehen hier keine echten Werte. Ersetze in jedem Block, was in
spitzen Klammern steht, **samt den Klammern**. Vergisst du einen, meldet meist die Shell einen Fehler.
Steht er in Anführungszeichen, merkt sie es nicht: B4 und C3 prüfen die Adresse deshalb selbst, und
`call-cli` meldet `no contact is called …`. In B5 und Prüfung 8 zeigt sich ein vergessener an einer `0`,
wo eine größere Zahl stehen soll.

| Platzhalter | Was du einsetzt |
|---|---|
| `<server>` | der Name, unter dem du den Server mit `ssh <server>` erreichst |
| `<server-ip>` | seine Adresse im Heimnetz, ohne Port (z. B. `192.0.2.45`) |
| `<name-von-außen>` | der DynDNS-Name, über den das VPN von unterwegs kommt |
| `<login>` | Anmeldename deines eigenen Kontos |
| `<Name>` | Anzeigename deines eigenen Kontos, wie ihn andere in „Nachrichten“ sehen |
| `<testlogin>` | Anmeldename des Testkontos |
| `<Testname>` | Anzeigename des Testkontos |

## So sind die Befehle gemeint

- Über jedem Block steht, wo er läuft: **auf dem Linux-Rechner** oder **auf dem Server**. Für den Server
  ein eigenes Fenster öffnen und dort einmal `ssh <server>` eingeben.
- Jeden Block als Ganzes kopieren, einfügen, Enter. Die meisten stehen in runden Klammern: Dann hört
  der Block beim ersten Fehler auf, und am Ende steht `fertig`, wenn alles geklappt hat. **Fehlt
  `fertig`, nicht weitermachen**, sondern die Ausgabe zurückmelden.
- `sudo` fragt nach deinem Passwort und merkt es sich eine Weile. Der Block mit `sudo -v` erledigt das
  vorab. Fragt ein späterer Block noch einmal, das Passwort eingeben; er läuft danach weiter.
- Das Geheimnis des Relays erscheint nirgends auf dem Bildschirm. Bitte die Dateien
  `/etc/zerogrid/turn-secret` und `/etc/turnserver.conf` nicht mit `cat` oder `nano` öffnen, wenn du die
  Ausgabe weitergeben willst.

## (a) Bauen und hinüberkopieren

**A1, auf dem Linux-Rechner:**

```sh
(
  set -e
  cd ~/Coding/zerogrid
  test "$(git branch --show-current)" = feature/anrufe
  cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl
  cargo build --release -p call-cli
  rm -rf ~/anrufe-neu
  mkdir ~/anrufe-neu
  cp target/x86_64-unknown-linux-musl/release/zerogrid-server ~/anrufe-neu/
  cp apps/server/deploy/turnserver.conf.example apps/server/deploy/coturn-zerogrid.conf ~/anrufe-neu/
  file ~/anrufe-neu/zerogrid-server
  scp -r ~/anrufe-neu <server>:
  echo fertig
)
```

Erwartet: Bei `file` steht `static-pie linked`, dann drei kopierte Dateien und `fertig`. Der
Doppelpunkt hinter `<server>` gehört dazu.

## (b) Relay und Firewall

**B1, auf dem Server** (fragt nach dem Passwort):

```sh
sudo -v
```

**B2, auf dem Server.** Nur nachsehen, nichts ändern:

```sh
(
  dpkg -s coturn | grep -E '^(Status|Version)'
  getent group turnserver zerogrid
  sudo grep -nE '^(listen|data|public_url|\[)' /etc/zerogrid/server.toml
  sudo grep -nE '^(flush ruleset|define)|dport \$SERVER_PORT' /etc/nftables.conf
  systemctl is-active zerogrid-server coturn nftables
)
```

Erwartet:

- `Status: install ok installed`, eine `Version: 4.6.1…`, und beide Gruppen.
- `listen` mit `<server-ip>:8770`, `data = "/var/lib/zerogrid/data"`, `[apple]`, aber **kein** `[calls]`.
- `flush ruleset`, darüber `define LAN` und `define SERVER_PORT`, dazu zwei Zeilen mit
  `tcp dport $SERVER_PORT`, die zweite mit `iifname "wg0"`.
- `active` für `zerogrid-server` und `nftables`. `coturn` darf auch `inactive` sein.

Sieht etwas anders aus, hier anhalten und die Ausgabe zurückmelden: Die nächsten Blöcke bauen darauf.

**B3, auf dem Server.** Das neue Geheimnis; das des Versuchs wird damit wertlos:

```sh
(
  set -e
  sudo sh -c 'umask 077; openssl rand -hex 32 > /etc/zerogrid/turn-secret.neu'
  sudo install -m 0640 -o root -g zerogrid /etc/zerogrid/turn-secret.neu /etc/zerogrid/turn-secret
  sudo rm /etc/zerogrid/turn-secret.neu
  sudo ls -l /etc/zerogrid/turn-secret
  sudo -u zerogrid test -r /etc/zerogrid/turn-secret
  echo fertig
)
```

Erwartet: `-rw-r----- 1 root zerogrid 65 …` und `fertig`. Die 65 sind 64 Zeichen und das Zeilenende.

**Nach jedem B3 muss B4 folgen**, denn coturn hat eine eigene Kopie. Läuft der neue Server schon (nach
C4), danach auch `sudo systemctl restart zerogrid-server`: Er liest das Geheimnis nur beim Start.

**B4, auf dem Server.** coturn bekommt seine Einstellungen (sie ersetzen die des Versuchs) und startet
künftig auch nach einem Neustart des Rechners zuverlässig. Die Zeile mit `sed` ist lang; sie ist ein
einziger Befehl. `<server-ip>` steht hier nur einmal, in der Zeile mit `IP=`:

```sh
(
  set -e
  IP='<server-ip>'
  if ! sudo grep -qE "^listen *= *\"$IP:8770\"" /etc/zerogrid/server.toml; then echo "$IP ist nicht die Adresse in server.toml"; exit 1; fi
  cd ~/anrufe-neu
  sudo sh -c 'umask 077; { sed -e "/^static-auth-secret=/d" -e "s/192\.0\.2\.45/$1/" turnserver.conf.example; printf "static-auth-secret="; cat /etc/zerogrid/turn-secret; } > /etc/turnserver.conf.neu' sh "$IP"
  sudo install -m 0640 -o root -g turnserver /etc/turnserver.conf.neu /etc/turnserver.conf
  sudo rm /etc/turnserver.conf.neu
  sudo install -D -m 0644 coturn-zerogrid.conf /etc/systemd/system/coturn.service.d/zerogrid.conf
  sudo systemctl daemon-reload
  sudo systemctl enable coturn
  sudo systemctl restart coturn
  echo fertig
)
```

Erwartet: am Ende `fertig`. Davor schreibt `enable` ein paar Zeilen, das ist in Ordnung.

**B5, auf dem Server.** Läuft coturn mit den neuen Einstellungen?

```sh
(
  sudo sh -c 'sed -n "s/^static-auth-secret=//p" /etc/turnserver.conf | cmp - /etc/zerogrid/turn-secret && echo gleich'
  sudo grep -E '^(listening-ip|relay-ip|allowed-peer-ip)=' /etc/turnserver.conf
  systemctl is-active coturn
  systemctl show coturn -p Restart
  ss -lun | grep -c '<server-ip>:3478'
  ss -ltn | grep -c ':3478'
  sudo journalctl -u coturn --since -5min --no-pager | grep -c 'Bad configuration'
)
```

Erwartet, in dieser Reihenfolge: `gleich`; dreimal deine `<server-ip>`; `active`; `Restart=always`;
eine Zahl größer als 0; `0`; `0`.

**B6, auf dem Server.** Was vom Versuch übrig ist, kommt weg (das kleine Programm auf Port 8771 und sein
Ordner mit dem alten Geheimnis):

```sh
(
  pkill -x anruf-signal
  rm -rf ~/anrufe-versuch
  sleep 1
  ss -ltn | grep -c ':8771'
  ls -d ~/anrufe-versuch
)
```

Erwartet: `0` und eine Meldung, dass es `anrufe-versuch` nicht gibt. Das Programm ist vermutlich schon
beendet; das ist in Ordnung, der Block läuft trotzdem durch.

**B7, auf dem Server.** Die Firewall-Regeln vorbereiten. Noch gilt nichts davon:

```sh
(
  set -e
  if sudo grep -q RELAY_PORTS /etc/nftables.conf; then echo "steht schon drin"; exit 1; fi
  sudo cp -p /etc/nftables.conf /etc/nftables.conf.vor-anrufe
  sudo sed -e '/^define SERVER_PORT/a define RELAY_PORTS = { 3478, 49160-49200 }' -e '/tcp dport \$SERVER_PORT iifname "wg0" accept/a \        udp dport $RELAY_PORTS ip saddr $LAN accept\n        udp dport $RELAY_PORTS iifname "wg0" accept' /etc/nftables.conf | sudo tee /etc/nftables.conf.neu > /dev/null
  test "$(sudo grep -c RELAY_PORTS /etc/nftables.conf.neu)" = 3
  sudo nft -c -f /etc/nftables.conf.neu
  sudo diff /etc/nftables.conf /etc/nftables.conf.neu || true
  echo fertig
)
```

Erwartet: genau drei neue Zeilen, jede mit `>` davor, und `fertig`:

```text
> define RELAY_PORTS = { 3478, 49160-49200 }
>         udp dport $RELAY_PORTS ip saddr $LAN accept
>         udp dport $RELAY_PORTS iifname "wg0" accept
```

(Die Einrückung kann anders aussehen, und dazwischen stehen Zeilen wie `9a10`.)

**B8, auf dem Server.** Die Regeln einschalten, mit Rücknahme: Sperrt dich ein Fehler aus, lädt der
Server nach 4 Minuten von selbst die alten Regeln.

```sh
(
  set -e
  sudo systemd-run --unit=fw-rollback --on-active=4min /usr/sbin/nft -f /etc/nftables.conf.vor-anrufe
  sudo install -m 0644 -o root -g root /etc/nftables.conf.neu /etc/nftables.conf
  sudo nft -f /etc/nftables.conf
  sudo rm /etc/nftables.conf.neu
  echo fertig
)
```

Erwartet: `Running timer as unit: fw-rollback.timer` und `fertig`. **Jetzt innerhalb der 4 Minuten**, auf
dem Linux-Rechner, ein **neues** Fenster öffnen und dort `ssh <server>` eingeben. Das alte Fenster offen
lassen.

- **Du kommst hinein:** weiter mit B9.
- **Du kommst nicht hinein:** nichts tun und 5 Minuten warten. Danach gelten wieder die alten Regeln.
  Dann im alten oder in einem neuen Fenster **auf dem Server** auch die Datei zurücksetzen, sonst käme
  der Fehler beim nächsten Neustart wieder, und die Ausgabe von B7 zurückmelden:

  ```sh
  sudo cp -p /etc/nftables.conf.vor-anrufe /etc/nftables.conf
  ```

**B9, auf dem Server.** Die Rücknahme abstellen und nachsehen:

```sh
(
  set -e
  sudo systemctl stop fw-rollback.timer
  sudo systemctl enable nftables
  sudo nft list ruleset | grep -E '3478|8770|8771'
  echo fertig
)
```

Erwartet: zwei Zeilen mit `udp dport { 3478, 49160-49200 }`, eine mit deinem Heimnetz und eine mit
`wg0`, zwei mit `8770`, **keine** mit `8771`, dann `fertig`. Meldet die erste Zeile, dass
`fw-rollback.timer` nicht geladen ist, waren die 4 Minuten um, und es gelten wieder die alten Regeln.
Dann diesen Block ausführen und danach B9 überspringen:

```sh
(
  set -e
  sudo nft -f /etc/nftables.conf
  sudo systemctl enable nftables
  sudo nft list ruleset | grep -E '3478|8770|8771'
  echo fertig
)
```

(Die Regeln sind dieselben, mit denen du dich eben anmelden konntest.)

## (c) Server sichern und ersetzen

**Beim ersten Start hebt der neue Server seine Datenbank auf Schema 6. Das alte Programm startet danach
nicht mehr, auch nicht mit einem `server.toml`, in dem `[calls]` steht. Zurück geht es nur mit der
Sicherung aus C2.** Ab C2 steht der Server still, bis C4 fertig ist; die Apps holen danach alles von
selbst nach.

**C1, auf dem Server:**

```sh
sudo -v
```

**C2, auf dem Server.** Stoppen, `data` sichern, altes Programm und alte Einstellungen aufheben:

```sh
(
  set -e
  if sudo test -e /var/lib/zerogrid/data.neu; then echo "data.neu IST NOCH DA"; exit 1; fi
  if sudo test -e /var/backups/zerogrid/vor-anrufe.tar; then echo "GIBT ES SCHON"; exit 1; fi
  sudo systemctl stop zerogrid-server
  sudo mkdir -p -m 0700 /var/backups/zerogrid
  sudo tar -C /var/lib/zerogrid -cf /var/backups/zerogrid/vor-anrufe.tar data
  sudo tar -tf /var/backups/zerogrid/vor-anrufe.tar > /dev/null
  sudo sh -c 'cd /var/backups/zerogrid && sha256sum vor-anrufe.tar > vor-anrufe.tar.sha256'
  sudo test -e /usr/local/bin/zerogrid-server.vor-anrufe || sudo cp -p /usr/local/bin/zerogrid-server /usr/local/bin/zerogrid-server.vor-anrufe
  sudo test -e /etc/zerogrid/server.toml.vor-anrufe || sudo cp -p /etc/zerogrid/server.toml /etc/zerogrid/server.toml.vor-anrufe
  sudo ls -l /var/backups/zerogrid/vor-anrufe.tar /usr/local/bin/zerogrid-server.vor-anrufe /etc/zerogrid/server.toml.vor-anrufe
  echo fertig
)
```

Erwartet: drei Dateien, die erste so groß, wie es zu deinen Daten passt, und `fertig`. **Ohne `fertig`
nicht weitermachen.** Der Server steht dann noch; mit `sudo systemctl start zerogrid-server` läuft der
alte wieder.

Steht da `GIBT ES SCHON`, hat der Block nichts getan: Du hast schon einmal gesichert. Läuft noch oder
wieder das alte Programm (C4 lief noch nie, oder der Weg zurück unten endete mit `fertig`), die Datei mit
`sudo rm /var/backups/zerogrid/vor-anrufe.tar` löschen und C2 wiederholen. Läuft seit C4 das neue,
**nicht** neu sichern: Die Datei enthielte dann die neue Datenbank.

Steht da `data.neu IST NOCH DA`, hat der Block auch nichts getan. Der [Weg
zurück](#zurück-zum-alten-programm) lief schon einmal:

- **Er endete mit `fertig`**, und dies ist ein zweiter Versuch: In `data.neu` liegen die Daten des ersten.
  Sie bekommen **auf dem Server** einen anderen Namen, damit ein zweiter Weg zurück Platz hat. Die alte
  Sicherung kommt weg, denn der alte Server lief seitdem weiter:

  ```sh
  (
    set -e
    sudo mv -T /var/lib/zerogrid/data.neu "/var/lib/zerogrid/data.versuch-$(date +%F-%H%M%S)"
    sudo rm /var/backups/zerogrid/vor-anrufe.tar
    echo fertig
  )
  ```

  Dann C2, C3 und C4 der Reihe nach.
- **Er endete ohne `fertig`**: `data.neu` nicht anfassen, darin liegen vielleicht die einzigen aktuellen
  Daten. Unter „Zurück zum alten Programm“ bei „Steht kein `fertig` da“ weitermachen.

Die tägliche Sicherung löscht nach etwa sieben Tagen, was `data-….tar` heißt; `vor-anrufe.tar` bleibt.

**C3, auf dem Server.** `[calls]` eintragen:

```sh
(
  set -e
  IP='<server-ip>'
  if ! sudo grep -qE "^listen *= *\"$IP:8770\"" /etc/zerogrid/server.toml; then echo "$IP ist nicht die Adresse in server.toml"; exit 1; fi
  if sudo grep -q '^\[calls\]' /etc/zerogrid/server.toml; then echo "steht schon drin"; exit 1; fi
  printf '\n[calls]\nturn_url = "turn:%s:3478?transport=udp"\nturn_secret_file = "/etc/zerogrid/turn-secret"\n' "$IP" | sudo tee -a /etc/zerogrid/server.toml > /dev/null
  sudo cp -p /etc/zerogrid/server.toml /etc/zerogrid/server.toml.mit-anrufen
  sudo tail -n 3 /etc/zerogrid/server.toml
  echo fertig
)
```

Erwartet, mit deiner Adresse:

```text
[calls]
turn_url = "turn:<server-ip>:3478?transport=udp"
turn_secret_file = "/etc/zerogrid/turn-secret"
fertig
```

Steht da `… ist nicht die Adresse in server.toml`, ist nichts geändert: Die Adresse in der Zeile mit `IP=`
fehlt oder ist falsch. Es muss die aus `listen` in B2 sein, ohne Port.

**C4, auf dem Server.** Das neue Programm einsetzen und starten:

```sh
(
  set -e
  if systemctl is-active --quiet zerogrid-server; then
    if cmp -s ~/anrufe-neu/zerogrid-server /usr/local/bin/zerogrid-server; then echo "C4 ist schon gelaufen"; else echo "DER ALTE SERVER LÄUFT: zurück zu C2"; fi
    exit 1
  fi
  sudo test -e /var/backups/zerogrid/vor-anrufe.tar
  sudo install -m 0755 -o root -g root ~/anrufe-neu/zerogrid-server /usr/local/bin/zerogrid-server.mit-anrufen
  sudo install -m 0755 -o root -g root ~/anrufe-neu/zerogrid-server /usr/local/bin/zerogrid-server
  sudo systemctl start zerogrid-server
  sleep 8
  systemctl is-active zerogrid-server
  curl -sS http://<server-ip>:8770/api/v1/status
  echo
  echo fertig
)
```

Erwartet: `active`, dann eine Zeile, in der unter anderem `"calls":true` und `"wake":true` steht, und
`fertig`. Damit ist Prüfung 1 erledigt.

Steht da `DER ALTE SERVER LÄUFT`, ist die Sicherung aus C2 vielleicht schon veraltet. Es ist nichts
geändert: die Datei mit `sudo rm /var/backups/zerogrid/vor-anrufe.tar` löschen und C2, C3 und C4 der Reihe
nach wiederholen. Meldet C3 `steht schon drin`, ist das hier in Ordnung; nach einem Weg zurück fehlt
`[calls]` wieder und kommt so neu hinein.

**Startet er nicht**, steht der Grund im Protokoll. **Auf dem Server:**

```sh
sudo journalctl -u zerogrid-server -n 30 --no-pager
```

- `cannot read the relay secret /etc/zerogrid/turn-secret: …`: B3 wiederholen, danach B4 (coturn braucht
  dasselbe Geheimnis), dann `sudo systemctl restart zerogrid-server`.
- `missing entry "calls.…"` oder `unknown field`: Ein Tippfehler in `[calls]`; C3 vergleichen, berichtigen
  und die [Kopie erneuern](#nach-einer-änderung-an-calls).
- `"calls":false`: `[calls]` fehlt (C3). Fehlt `calls` in der Antwort ganz, läuft noch das alte Programm.

### Nach einer Änderung an `[calls]`

Wer `[calls]` in `/etc/zerogrid/server.toml` später berichtigt, erneuert auch die Kopie. Das Wiedereinschalten
und die Rettung unten nehmen sie; sonst käme der Fehler zurück. **Auf dem Server:**

```sh
(
  set -e
  sudo grep -q '^\[calls\]' /etc/zerogrid/server.toml
  sudo cp -p /etc/zerogrid/server.toml /etc/zerogrid/server.toml.mit-anrufen
  sudo systemctl restart zerogrid-server
  echo fertig
)
```

### Zurück zum alten Programm

**Nur die Anrufe abschalten** geht jederzeit und ohne Sicherung. Der neue Server läuft dann ohne Anrufe
weiter (`"calls":false`). **Auf dem Server:**

```sh
(
  set -e
  sudo cp -p /etc/zerogrid/server.toml.vor-anrufe /etc/zerogrid/server.toml
  sudo systemctl restart zerogrid-server
  sudo systemctl disable --now coturn
  echo fertig
)
```

Wieder einschalten: dieselben Zeilen mit `server.toml.mit-anrufen` statt `server.toml.vor-anrufe` und
`enable` statt `disable`.

**Ganz zurück ist nur gefahrlos, solange seit C4 kein Gerät abgeglichen hat**, also vor allem, wenn der
neue Server gar nicht erst startet. Base, Trail und Sky gleichen von allein ab, sobald sie den Server
erreichen. Danach bitte erst fragen: Der Server zählt aus der Sicherung ab einem älteren Stand weiter.
Neue Änderungen kommen dann auf Geräten, die schon weiter waren, nicht an, ohne Fehlermeldung, und was
seit der Sicherung abgeglichen wurde, schicken sie nicht noch einmal.

Wenn es wirklich zurückgehen soll, **auf dem Server** (`<server-ip>` nur in der Zeile mit `IP=`):

```sh
(
  set -e
  IP='<server-ip>'
  if ! sudo grep -qE "^listen *= *\"$IP:8770\"" /etc/zerogrid/server.toml; then echo "$IP ist nicht die Adresse in server.toml"; exit 1; fi
  if sudo test -e /var/lib/zerogrid/data.neu; then echo "data.neu GIBT ES SCHON"; exit 1; fi
  sudo test -s /usr/local/bin/zerogrid-server.vor-anrufe
  sudo test -s /etc/zerogrid/server.toml.vor-anrufe
  sudo sh -c 'cd /var/backups/zerogrid && sha256sum -c vor-anrufe.tar.sha256'
  sudo tar -tf /var/backups/zerogrid/vor-anrufe.tar > /dev/null
  echo "Sicherung lesbar, jetzt zurück"
  sudo systemctl stop zerogrid-server
  sudo mv -T /var/lib/zerogrid/data /var/lib/zerogrid/data.neu
  sudo tar -C /var/lib/zerogrid -xpf /var/backups/zerogrid/vor-anrufe.tar
  sudo install -m 0755 -o root -g root /usr/local/bin/zerogrid-server.vor-anrufe /usr/local/bin/zerogrid-server
  sudo cp -p /etc/zerogrid/server.toml.vor-anrufe /etc/zerogrid/server.toml
  sudo systemctl start zerogrid-server
  sleep 8
  systemctl is-active zerogrid-server
  curl -sS "http://$IP:8770/api/v1/status"
  echo
  echo fertig
)
```

Erwartet: `vor-anrufe.tar: OK`, `Sicherung lesbar, jetzt zurück`, `active`, eine Antwort ohne `calls`, und
`fertig`. Alle drei
gehören zusammen: altes Programm, alte Einstellungen, alte Daten. `data.neu` aufheben; darin steht, was
seit C4 dazukam.

Steht kein `fertig` da:

- **Fehlt auch `Sicherung lesbar, jetzt zurück`**, ist nichts geändert, und der Server läuft oder steht wie
  vorher. Bei `… ist nicht die Adresse in server.toml` die Zeile mit `IP=` berichtigen und den Block
  wiederholen. Bei `data.neu GIBT ES SCHON` lief dieser Block schon einmal, und zwar seit dem letzten C2
  (das prüft es vorher): War er damals `fertig`, bist du schon zurück; sonst weiter mit dem nächsten Block.
  Bei jeder anderen Meldung (etwa `vor-anrufe.tar: FAILED` oder von `tar`) nichts weiter tun und sie
  zurückmelden.
- **Steht `Sicherung lesbar, jetzt zurück` da**, ist er mittendrin stehen geblieben. Dann stellt dieser
  Block den neuen Server wieder her, mit Programm, Einstellungen und Daten. **Auf dem Server:**

```sh
(
  set -e
  if ! sudo test -d /var/lib/zerogrid/data.neu; then
    if sudo test -d /var/lib/zerogrid/data; then echo "KEIN data.neu, data IST DA: nichts geändert"; else echo "WEDER data.neu NOCH data: NICHT STARTEN"; fi
    exit 1
  fi
  if sudo test -e /var/lib/zerogrid/data && sudo test -e /var/lib/zerogrid/data.halb; then echo "data.halb GIBT ES SCHON: nichts geändert"; exit 1; fi
  sudo test -s /usr/local/bin/zerogrid-server.mit-anrufen
  sudo test -s /etc/zerogrid/server.toml.mit-anrufen
  sudo systemctl stop zerogrid-server
  sudo install -m 0755 -o root -g root /usr/local/bin/zerogrid-server.mit-anrufen /usr/local/bin/zerogrid-server
  sudo cp -p /etc/zerogrid/server.toml.mit-anrufen /etc/zerogrid/server.toml
  if sudo test -e /var/lib/zerogrid/data; then sudo mv -T /var/lib/zerogrid/data /var/lib/zerogrid/data.halb; fi
  sudo mv -T /var/lib/zerogrid/data.neu /var/lib/zerogrid/data
  sudo systemctl start zerogrid-server
  sleep 8
  systemctl is-active zerogrid-server
  echo fertig
)
```

Erwartet: `active` und `fertig`. In `data.halb` liegt, was aus der Sicherung schon ausgepackt war.

- `KEIN data.neu, data IST DA`: Die Daten wurden nicht bewegt oder sind schon wieder an ihrem Platz. Dann
  genügt **auf dem Server** `sudo systemctl start zerogrid-server`.
- Bei jeder anderen Meldung, oder wenn gar nichts dasteht: anhalten und zurückmelden, nichts von Hand
  verschieben und den Server nicht starten. Ohne `data` legte er eine leere Datenbank an.

Relay und Firewall stören den alten Server nicht. Sollen auch sie zurück, **auf dem Server** (danach wie
bei B8 mit einem neuen Fenster prüfen, ob `ssh <server>` geht, bevor du das alte schließt):

```sh
(
  set -e
  sudo systemctl disable --now coturn
  sudo cp -p /etc/nftables.conf.vor-anrufe /etc/nftables.conf
  sudo nft -f /etc/nftables.conf
  echo fertig
)
```

## (d) Prüfen

Ausgerollt und geprüft am 2026-12-23, alle neun Prüfungen bestanden.

| Nr | Prüfung | Erwartet | Befehl | Ergebnis |
|---|---|---|---|---|
| 1 | Server meldet Anrufe | `"calls":true`, `"wake":true` | [C4](#c-server-sichern-und-ersetzen) | ✅ |
| 2 | Relay mit einem Zugang vom Server | kein Verlust | [Prüfung 2](#prüfung-2-das-relay-mit-einem-zugang-vom-server) | ✅ 0 verloren |
| 3 | dasselbe mit falschem Passwort | abgewiesen | [Prüfung 3](#prüfung-3-falsches-passwort) | ✅ |
| 4 | Zugang läuft nach 60 s ab, Verbindung hält 13 min | läuft weiter | [Prüfung 4](#prüfung-4-der-zugang-läuft-ab-während-die-verbindung-steht) | ✅ 786 s, 0 verloren |
| 5 | Relay von außen ohne VPN | keine Antwort | [Prüfung 5](#prüfung-5-von-außen-ohne-vpn) | ✅ (siehe [Ergebnis](#ergebnis)) |
| 6 | Anruf, angenommen | Gespräch, danach Zeile in Base mit Dauer | [Prüfung 6](#prüfung-6-ein-angenommener-anruf) | ✅ 20 s |
| 7 | Anruf, nicht angenommen | „Verpasster Anruf“ in Base, ungelesen; Mitteilung am iPhone (Text dort noch „Anhang“) | [Prüfung 7](#prüfung-7-ein-verpasster-anruf) | ✅ |
| 8 | Neustart des Servers | Server, coturn und Firewall sind von selbst wieder da | [Prüfung 8](#prüfung-8-neustart-des-rechners) | ✅ |
| 9 | Nachrichten, Abgleich, Live-Standort | wie vorher | [Prüfung 9](#prüfung-9-alles-andere) | ✅ |

### Vorbereitung: zwei Test-Geräte

`call-cli` ist ein Gerät ohne Ton, das anruft und angerufen wird. Du meldest zwei davon an: eines mit
deinem Konto, eines mit dem Testkonto. Hast du das Passwort des Testkontos nicht mehr, gibt es einen
neuen Code (**auf dem Server**; damit in Trail oder Base ein neues Passwort setzen):

```sh
sudo -u zerogrid /usr/local/bin/zerogrid-server --config /etc/zerogrid/server.toml user invite <testlogin>
```

Brichst du die Frage nach dem Passwort mit Strg-C ab und siehst danach nicht mehr, was du tippst: blind
`stty sane` eingeben und Enter drücken.

**D1, auf dem Linux-Rechner** (fragt nach dem Passwort **deines** Kontos; beim Tippen ist nichts zu sehen):

```sh
~/Coding/zerogrid/target/release/call-cli --data ~/call-cli/ich login <server-ip>:8770 <login>
```

**D2, auf dem Linux-Rechner** (fragt nach dem Passwort des **Testkontos**):

```sh
~/Coding/zerogrid/target/release/call-cli --data ~/call-cli/test login <server-ip>:8770 <testlogin>
```

Erwartet: jeweils eine Uhrzeit und `signed in`.

### Prüfung 2: das Relay mit einem Zugang vom Server

**Auf dem Linux-Rechner.** Holt mit dem Test-Gerät einen Zugang, wie ihn die App bekäme, und bringt ihn
auf den Server. Er gilt 2 Stunden:

```sh
(
  set -e
  umask 077
  python3 -I - ~/call-cli/test/call-cli.sqlite > ~/relay-zugang <<'ENDE'
import json, re, sqlite3, sys, urllib.request
db = sqlite3.connect(sys.argv[1])
server, token = db.execute("SELECT server, token FROM accounts WHERE token IS NOT NULL").fetchone()
frage = urllib.request.Request(server.rstrip("/") + "/api/v1/calls/turn", method="POST",
                               headers={"Authorization": "Bearer " + token})
zugang = json.load(urllib.request.urlopen(frage, timeout=10))
print("Relay:", *zugang["urls"], file=sys.stderr)
ziel = re.fullmatch(r"turn:([0-9.]+):3478\?transport=udp", zugang["urls"][0])
if not ziel:
    sys.exit("turn_url in server.toml ist falsch")
print(zugang["username"], zugang["credential"], ziel[1])
ENDE
  scp ~/relay-zugang <server>:
  rm ~/relay-zugang
  echo fertig
)
```

Erwartet: `Relay: turn:<server-ip>:3478?transport=udp` mit deiner Adresse, und `fertig`. Diese Adresse
bekommen die Apps; steht dort eine andere, C3 vergleichen: `turn_url` in `server.toml` berichtigen, dann
den Block bei [Nach einer Änderung an `[calls]`](#nach-einer-änderung-an-calls). Der nächste Block nimmt sie aus der Datei.

Dann **auf dem Server** (dauert etwa 10 Sekunden):

```sh
(
  read -r NAME WORT ZIEL < ~/relay-zugang
  turnutils_uclient -y -u "$NAME" -w "$WORT" "$ZIEL" | tail -n 4
)
```

Erwartet: `Total lost packets 0 (0.000000%)`. Das zeigt zugleich, dass Server und coturn dasselbe
Geheimnis haben. Steht dort `Cannot complete Allocation`, haben sie es nicht: B4, dann
`sudo systemctl restart zerogrid-server`, dann beide Blöcke noch einmal.

### Prüfung 3: falsches Passwort

**Auf dem Server:**

```sh
(
  read -r NAME WORT ZIEL < ~/relay-zugang
  turnutils_uclient -y -u "$NAME" -w falsch "$ZIEL" | tail -n 4
  rm ~/relay-zugang
)
```

Erwartet: `ERROR: Cannot complete Allocation`, keine Zeile mit `lost packets`.

### Prüfung 4: der Zugang läuft ab, während die Verbindung steht

Ein Zugang gilt 2 Stunden. Die Frage ist, ob ein längeres Gespräch danach abbricht. Hier läuft der Zugang
schon nach 60 Sekunden ab, und die Verbindung bleibt 13 Minuten stehen. Nach 10 Minuten verlangt coturn
von jeder Verbindung eine neue Anmeldung; deshalb reichen kürzere Zeiten nicht.

**Schritt 1, auf dem Server:**

```sh
sudo -v
```

**Schritt 2, auf dem Server.** Stellt mit dem Geheimnis einen kurzen Zugang aus (das Geheimnis bleibt in
der Datei) und startet die Verbindung im Hintergrund:

```sh
(
  set -e
  umask 077
  sudo python3 -I - /etc/zerogrid/turn-secret 60 > ~/relay-kurz <<'ENDE'
import base64, hashlib, hmac, sys, time
geheimnis = open(sys.argv[1]).read().strip().encode()
name = f"{int(time.time()) + int(sys.argv[2])}:pruefung"
wort = base64.b64encode(hmac.new(geheimnis, name.encode(), hashlib.sha1).digest()).decode()
print(name, wort)
ENDE
  read -r NAME WORT < ~/relay-kurz
  nohup turnutils_uclient -y -u "$NAME" -w "$WORT" -z 100 -n 7800 <server-ip> > ~/relay-pruefung.log 2>&1 &
  date +%T
  echo fertig
)
```

Erwartet: die Uhrzeit und `fertig`. **Jetzt 14 Minuten warten.** Die Prüfungen 5 bis 7 gehen
währenddessen, Prüfung 8 nicht.

**Schritt 3, auf dem Server, nach 14 Minuten:**

```sh
(
  if pgrep -x turnutils_uclie > /dev/null; then echo "läuft noch: eine Minute warten, wiederholen"; exit 1; fi
  tail -n 4 ~/relay-pruefung.log
  read -r NAME WORT < ~/relay-kurz
  echo "--- derselbe Zugang noch einmal:"
  turnutils_uclient -y -u "$NAME" -w "$WORT" <server-ip> | tail -n 1
)
```

Erwartet:

- `Total transmit time is` mit einer Zahl von etwa 780 und `Total lost packets 0 (0.000000%)`: Die
  Verbindung lief über den Ablauf und über die 10 Minuten hinaus.
- Nach `--- derselbe Zugang noch einmal:` steht `ERROR: Cannot complete Allocation`: Der Zugang war
  wirklich abgelaufen, neue Verbindungen gibt es damit nicht.

Gingen Pakete verloren, bitte die vier Zeilen zurückmelden und dazu, was dieser Block **auf dem Server**
zeigt (auch, wenn er nichts zeigt; coturn schreibt nur Fehler auf):

```sh
sudo journalctl -u coturn --since -20min --no-pager | grep -i 'error' | tail -n 20
```

Dann müsste die App den Zugang vor dem Ablauf erneuern. Das Ausrollen hält es nicht auf: Betroffen wären
nur Gespräche über 2 Stunden.

Danach aufräumen, **auf dem Server:**

```sh
rm -f ~/relay-kurz ~/relay-pruefung.log
```

### Prüfung 5: von außen ohne VPN

Das Relay darf aus dem Internet nicht antworten. Dafür muss der Linux-Rechner **von außen** kommen: am
iPhone unter **Einstellungen → Persönlicher Hotspot** „Zugriff für andere erlauben“, am iPhone WLAN
**aus**, dann den Linux-Rechner mit dem Hotspot verbinden (kein Netzwerkkabel). Das VPN
zum Server braucht der Linux-Rechner nicht. Statt des DynDNS-Namens geht auch die Adresse, die die
WireGuard-App am iPhone bei „Endpunkt“ zeigt, solange der letzte Handschlag höchstens ein paar Minuten her ist.

Der Block läuft **zweimal**: erst am Hotspot, dann als Gegenprobe wieder im Heimnetz.

**Auf dem Linux-Rechner:**

```sh
python3 -I - <name-von-außen> <server-ip> <<'ENDE'
import os, socket, sys
for ziel in sys.argv[1:]:
    adresse = socket.gethostbyname(ziel)
    frage = b"\x00\x01\x00\x00\x21\x12\xa4\x42" + os.urandom(12)
    ergebnis = "keine Antwort"
    for versuch in range(3):
        s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        s.settimeout(3)
        try:
            s.sendto(frage, (adresse, 3478))
            s.recv(1500)
            ergebnis = "ANTWORT"
            break
        except OSError:
            pass
    print(ziel, ergebnis)
ENDE
```

Erwartet:

- **Am Hotspot** zählt die erste Zeile: `<name-von-außen> keine Antwort`. Die zweite meldet ohne VPN
  ebenfalls `keine Antwort`; das ist in Ordnung.
- **Im Heimnetz** zählt die zweite Zeile: `<server-ip> ANTWORT`. Sie zeigt, dass coturn läuft und die
  Prüfung eine Antwort erkennt. Fehlt sie, sagt auch der erste Lauf nichts.

Meldet die erste Zeile am Hotspot `ANTWORT`: sofort im Router nachsehen, ob dort 3478 freigegeben ist,
und die Freigabe löschen. War der Rechner doch noch im Heimnetz, gilt die Prüfung nicht.

Für die Gegenprobe den Linux-Rechner wieder mit dem Heimnetz verbinden und am iPhone das WLAN
einschalten.

### Prüfung 6: ein angenommener Anruf

Base muss aus diesem Branch gebaut sein, sonst steht dort „Anhang“ statt der Zeile. Ein offenes Base
vorher schließen. **Auf dem Linux-Rechner**, in einem eigenen Fenster:

```sh
(
  set -e
  cd ~/Coding/zerogrid
  (cd apps/base/ui && pnpm install && pnpm build)
  cargo run --release -p zerogrid-base
)
```

Dann zwei weitere Fenster. **Fenster 1, auf dem Linux-Rechner** (das Testkonto nimmt an):

```sh
~/Coding/zerogrid/target/release/call-cli --data ~/call-cli/test wait --accept
```

Erwartet: `waiting`. Dann binnen 2 Minuten **Fenster 2, auf dem Linux-Rechner** (du rufst an und legst
nach 20 Sekunden auf):

```sh
~/Coding/zerogrid/target/release/call-cli --data ~/call-cli/ich call '<Testname>' --seconds 20
```

Erwartet in Fenster 2, jede Zeile mit Uhrzeit (`connecting` kann fehlen):

```text
calling
ringing
connecting
talking
over: hangup
line: answered, 20 s
```

In Fenster 1 stehen `incoming: <Name>`, `talking`, `over: hangup` und dieselbe letzte Zeile (eine Sekunde
mehr oder weniger ist in Ordnung). Zu hören ist nichts, das ist richtig. In Base steht in „Nachrichten“ im
Gespräch mit `<Testname>` eine Zeile „Anruf · 0:20“, ohne Zähler.

Beim ersten Mal lädt das Gerät mit deinem Konto auch Touren in seinen Ordner; das kann vor `calling` und
vor der letzten Zeile etwas dauern. Bricht es mit `the line of the call did not arrive` ab, den Anruf
wiederholen.

### Prüfung 7: ein verpasster Anruf

Trail am iPhone vorher schließen (wegwischen) und das iPhone sperren; in Base ein **anderes** Gespräch
oder die Karte zeigen. **Fenster 1, auf dem Linux-Rechner** (dein Konto lässt es klingeln):

```sh
~/Coding/zerogrid/target/release/call-cli --data ~/call-cli/ich wait --ignore
```

Nach `waiting` **Fenster 2, auf dem Linux-Rechner** (das Testkonto ruft an):

```sh
~/Coding/zerogrid/target/release/call-cli --data ~/call-cli/test call '<Name>'
```

Erwartet nach 45 Sekunden: in beiden Fenstern `over: no answer` und `line: no answer`. In Base steht
„Verpasster Anruf“ mit dem Zähler 1. Am iPhone kommt eine Mitteilung mit `<Testname>` und noch dem Text
„Anhang“. Es klingelt dort nicht; das kommt mit Meilenstein 3.

### Prüfung 8: Neustart des Rechners

Erst, wenn Prüfung 4 fertig ist. **Auf dem Server** (die Verbindung bricht dabei ab):

```sh
sudo systemctl reboot
```

Zwei Minuten warten, neu mit `ssh <server>` anmelden, nichts von Hand starten. Dann **auf dem Server:**

```sh
sudo -v
```

```sh
(
  uptime -p
  systemctl is-active zerogrid-server coturn nftables wg-quick@wg0
  ss -lun | grep -c '<server-ip>:3478'
  sudo nft list ruleset | grep 3478
  curl -sS http://<server-ip>:8770/api/v1/status
  echo
)
```

Erwartet: wenige Minuten Laufzeit; viermal `active`; eine Zahl größer als 0; die zwei Regeln mit
`3478`; `"calls":true`. Ist `coturn` noch nicht `active`, 10 Sekunden warten und den Block wiederholen: Er
versucht es alle 5 Sekunden neu.

### Prüfung 9: alles andere

Von Hand, mit dem iPhone und Base an deinem Konto:

1. Eine Nachricht vom Testkonto an dich und eine zurück: Beide kommen in Sekunden an; bei gesperrtem
   iPhone kommt die Mitteilung mit Name und Text.
2. In Trail den Namen einer Tour ändern: Der neue Name steht nach dem Abgleich in Base. Zurückändern.
3. In Trail „Live-Standort senden“ an das Testkonto, 15 Minuten; dort erscheint der Punkt. „Beenden“.

Hat ein Gerät einen Fehler beim Abgleich gemeldet, das Protokoll dazu, **auf dem Server:**

```sh
sudo journalctl -u zerogrid-server -n 50 --no-pager
```

## Aufräumen

Erst, wenn alle Prüfungen durch sind. **Auf dem Linux-Rechner:** Beide Test-Geräte abmelden, ihre Ordner
löschen.

```sh
(
  set -e
  ~/Coding/zerogrid/target/release/call-cli --data ~/call-cli/ich logout
  ~/Coding/zerogrid/target/release/call-cli --data ~/call-cli/test logout
  rm -rf ~/call-cli ~/anrufe-neu
  echo fertig
)
```

Erwartet: zweimal `signed out` und `fertig`. In Base steht unter „Konto“ danach kein Gerät `call-cli` mehr.
Deine Touren bleiben überall, wo sie waren.

**Auf dem Server:**

```sh
rm -rf ~/anrufe-neu
```

Die Dateien mit `vor-anrufe` und `mit-anrufen` im Namen ein paar Wochen aufheben, ebenso einen Ordner
`data.neu` oder `data.versuch-…` in `/var/lib/zerogrid`.

## Was geprüft ist und was nicht

**Unter Linux gelaufen, am 2026-12-23:**

- Zwei `call-cli` gegen einen Testserver: angenommen, abgelehnt, nicht angenommen (45 Sekunden), An- und
  Abmelden.
- coturn 4.6.1 mit der Vorlage dieser Übergabe, aus dem Paket von Ubuntu in einem Wegwerf-Ordner, ohne
  Installation (auf dem Server läuft dieselbe Version aus Debian 13): richtiger Zugang ohne Verlust,
  falsches Passwort und abgelaufener Zugang abgewiesen, und Prüfung 4 in voller Länge: 784 Sekunden mit einem Zugang für 60
  Sekunden, die neue Anmeldung nach 10 Minuten eingeschlossen, kein Paket von 31 200 verloren. Am Server
  ist dasselbe zu erwarten; geprüft wird es dort trotzdem, weil Paket und Einstellungen abweichen können.
- Die Befehle für das Geheimnis, die Einstellungen von coturn, `[calls]` und die Regeln der Firewall, das
  Sichern und der Weg zurück samt seinen Fehlerfällen, an Kopien und ohne
  `sudo`; dazu die Python-Stücke der Prüfungen 2, 4 und 5.

**Vor dem Ausrollen nur gelesen, nicht ausprobiert** (inzwischen siehe [Ergebnis](#ergebnis)): alles mit `systemctl`, `systemd-run`, `install -o` und `apt` auf dem
Server, das Laden der Firewall-Regeln (geprüft ist nur ihre Schreibweise), der Start von coturn nach
einem Neustart, und der Weg von außen. Ein echtes Gespräch mit Ton kommt erst mit
Meilenstein 2.

## Was bei einem Fehler zurückmelden

Die Nummer des Blocks oder der Prüfung, die ganze Ausgabe und was erwartet war. Nicht dabei: der Inhalt
von `/etc/zerogrid/turn-secret`, `/etc/turnserver.conf`, `~/relay-zugang` und `~/relay-kurz`. Das Protokoll
des Servers und das von coturn nennen nicht, wer wen anruft; bei einem Fehler kann in dem von coturn eine
Adresse stehen.

## Ergebnis

Am 2026-12-23 auf dem Server (Debian 13, coturn 4.6.1-2) ausgerollt. Die Blöcke B1 bis C4 liefen durch;
B4 brach einmal ab, weil B3 noch fehlte, und änderte dabei wie vorgesehen nichts an coturn.

- **Prüfung 4:** 786 Sekunden mit einem Zugang für 60 Sekunden, kein Paket verloren; derselbe Zugang
  danach abgewiesen. Die Apps müssen den Zugang während eines Gesprächs nicht erneuern.
- **Prüfung 5:** Am Hotspot keine Antwort von der öffentlichen Adresse, im Heimnetz antwortet das
  Relay. Die Prüfung setzte zuerst voraus, dass der Linux-Rechner im VPN des Servers ist; das ist er
  nicht. Der Ablauf oben ist berichtigt.
- **Prüfungen 6 und 7:** Die Zeilen der Anrufe stehen im laufenden Base richtig, die Mitteilung kam am
  gesperrten iPhone an.
- **Prüfung 8:** Nach dem Neustart kamen Server, coturn, Firewall und VPN von selbst wieder.

**Weiter offen, für Meilenstein 2 und 3:** das Relay durch das VPN mit den neuen Firewall-Regeln, ein
Gespräch mit Ton, der Anruf-Weckruf über Apple und der Bau des Kerns für iOS. Der Weg zurück zum alten
Programm wurde nicht gebraucht und ist am Server nicht ausprobiert.
