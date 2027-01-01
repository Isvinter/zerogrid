# ZeroGrid Server

Teil von [ZeroGrid](../README.md).

`zerogrid-server` ist ein eigenes Programm (`apps/server`), das fertige Regionspakete aus einem
Ordner ausliefert und Uploads annimmt. Es ist für ein **privates Netz** gedacht (Heimnetz oder
VPN) und läuft später auf einem eigenen Rechner. Die Apps laden den Katalog und die Pakete wie
bei „Im Heimnetz freigeben“ (`catalog.json`, `packages/<id>/<version>/…`). Base veröffentlicht
Regionen dorthin (siehe [Auf den Server veröffentlichen](#auf-den-server-veröffentlichen)); Trail
und Sky laden sie über ihr Feld **Server** (siehe [Offline-Karten](BASE.md#offline-karten)). Daneben lässt
sich der Server mit `curl` bedienen.

**Nicht ins Internet stellen.** Der Server hat kein TLS, Lesen braucht keinen Schlüssel, und
er beendet keine Verbindung, deren Gegenstelle nichts mehr liest (kein Schreib-Zeitlimit). Das
Standard-`listen` ist deshalb `127.0.0.1:8770`. Für den Betrieb wird die Adresse des VPNs oder
Heimnetzes eingetragen, nie eine öffentliche. Der Schlüssel (`Authorization: Bearer …`) geht
unverschlüsselt über das Netz, wie alles andere auch.

## Bauen

Eine einzelne, statisch gebundene Datei, die auch auf einem frischen Debian 13 läuft
(braucht auf dem Rechner zum Bauen `musl-tools` und das Rust-Ziel):

```bash
sudo apt install musl-tools
rustup target add x86_64-unknown-linux-musl
cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl
file target/x86_64-unknown-linux-musl/release/zerogrid-server   # static-pie linked
```

Die Datei liegt im Cargo-Zielordner unter `x86_64-unknown-linux-musl/release/` (hier etwa
10 MB; darin auch TLS für den Weg zu Apple, ohne OpenSSL). Ohne `--target` entsteht eine normale Datei für den eigenen Rechner. Schlägt der Bau
an `ring` fehl, hilft `CC_x86_64_unknown_linux_musl=musl-gcc` vor dem `cargo build`; bei der
Prüfung dieses Meilensteins war das nicht nötig.

## Konfiguration

TOML-Datei, Vorlage `apps/server/server.example.toml`; Pfad mit `--config`:

| Eintrag | Bedeutung | Standard |
|---|---|---|
| `listen` | Adresse und Port | `127.0.0.1:8770` |
| `library` | Ordner der Bibliothek (wird angelegt) | – (Pflicht) |
| `upload_key` | Schlüssel für Hochladen und Löschen | – (Pflicht, mindestens 32 Zeichen) |
| `keep_old_hours` | wie lange eine ersetzte oder entfernte Version noch ausgeliefert wird | `24` |
| `min_free_mb` | Platz, der auf dem Datenträger frei bleiben muss | `1024` |
| `data` | Ordner der Konten-Datenbank (wird angelegt); ohne ihn gibt es keine Konten | – (aus) |
| `public_url` | Adresse, unter der die Apps den Server erreichen, z. B. `http://10.8.0.1:8770`; kommt in die Einladungslinks | – |
| `[apple]` | Abschnitt für den Weckruf von Trail über Apple: `key_file`, `key_id`, `team_id`, `topic` (siehe [Weckruf über Apple](#weckruf-über-apple)) | – (aus) |
| `[calls]` | Abschnitt für Sprachanrufe: `turn_url`, `turn_secret_file` (siehe [Anrufe](#anrufe)) | – (aus) |

Der Schlüssel in der Vorlage ist absichtlich zu kurz; der Server startet damit nicht. Einen
echten gibt der Server aus:

```bash
zerogrid-server new-key        # 64 Zeichen, in die Konfiguration als upload_key eintragen
```

Fehlt ein Pflichteintrag oder ist der Ordner nicht beschreibbar, startet der Server nicht und
nennt den Grund. Der Schlüssel erscheint nie im Protokoll.

Beim Start nimmt der Server eine Sperre auf `<library>/.lock`. Läuft schon ein Server auf
derselben Bibliothek, beendet sich der zweite mit Code 2 und
„another zerogrid-server already serves this library“. Ist `listen` weder Loopback noch eine
private Adresse (10/8, 172.16/12, 192.168/16, 100.64/10, 169.254/16, `fc00::/7`, `fe80::/10`),
schreibt er eine Warnung nach stderr; das gilt auch für `0.0.0.0` und `::`.

## Starten

```bash
zerogrid-server --config /etc/zerogrid/server.toml
```

`SIGTERM` oder Strg-C beenden ihn sauber. Das Protokoll steht auf der Standardausgabe: eine
Zeile pro Anfrage (Zeit, Methode, Pfad, Status, Bytes, Dauer in ms), ohne Kopfzeilen.

Als Dienst unter systemd (Benutzer `zerogrid`, Bibliothek `/var/lib/zerogrid`). Das Programm
`zerogrid-server` ist die unter [Bauen](#bauen) entstandene Datei (aus
`target/x86_64-unknown-linux-musl/release/`), `server.toml` eine Kopie von
`apps/server/server.example.toml` mit eigenem `upload_key` und eigenem `listen`:

```bash
sudo useradd --system --home /var/lib/zerogrid --create-home --shell /usr/sbin/nologin zerogrid
sudo install -m 0755 zerogrid-server /usr/local/bin/
sudo install -d /etc/zerogrid
sudo install -m 0640 -g zerogrid server.toml /etc/zerogrid/
sudo install -m 0644 apps/server/zerogrid-server.service /etc/systemd/system/
sudo systemctl enable --now zerogrid-server
```

Die Unit schreibt nur nach `/var/lib/zerogrid` (`ReadWritePaths=`). Dort liegen `library`
und, wie in der Vorlage, `data` (`/var/lib/zerogrid/data`); steht einer der beiden woanders,
muss die Zeile angepasst werden. Beim Start und stündlich löscht der Server Versionen, die
länger als `keep_old_hours` ersetzt oder entfernt sind, und Uploads, an denen sieben Tage
nichts passiert ist.
Die Unit startet erst nach `time-sync.target`: Mit leerer Uhrenbatterie bootet der Rechner mit
einer Uhr in der Vergangenheit, und der Sprung beim Stellen der Uhr ließe ersetzte Versionen
sofort statt nach `keep_old_hours` löschen und offene Uploads veraltet aussehen. Bis die Uhr
wirklich gestellt ist, wartet systemd nur mit `sudo systemctl enable systemd-time-wait-sync`.

## Dauerbetrieb zu Hause mit VPN

So läuft der Server dauerhaft auf einem eigenen Rechner (Debian) und ist von unterwegs über ein
eigenes WireGuard erreichbar. Die Vorlagen liegen in `apps/server/deploy/`; Adressen und Namen
darin sind Beispiele (`192.0.2.45` für den Rechner im Heimnetz, `zuhause.example.org`).

**Eine Adresse für überall.** Der Server lauscht auf der Heimnetz-Adresse des Rechners
(`listen = "192.0.2.45:8770"`, `public_url` dieselbe). Die Zugänge der Geräte leiten genau diese
eine Adresse durch den Tunnel; zu Hause geht sie direkt. In Trail, Sky und Base steht deshalb
immer `192.0.2.45:8770`. Der Rechner leitet nichts weiter: Über das VPN erreicht man ihn, nicht
das Heimnetz.

1. **Pakete:** `sudo apt install wireguard-tools qrencode curl rsync unattended-upgrades nftables`.
2. **Nicht einschlafen:** `logind-zerogrid.conf` nach `/etc/systemd/logind.conf.d/zerogrid.conf`
   (Zuklappen tut nichts), `sudo systemctl mask sleep.target suspend.target hibernate.target
   hybrid-sleep.target`, `sudo systemctl enable systemd-time-wait-sync`.
3. **Server** wie unter [Starten](#starten).
4. **WireGuard:** `/etc/wireguard/wg0.conf` nach `wg0.conf.example` (Modus 0600, eigener
   Schlüssel aus `wg genkey`), `sudo systemctl enable --now wg-quick@wg0`. Dazu
   `/etc/zerogrid/vpn.env` (Modus 0600):

   ```
   VPN_TARGET=192.0.2.45
   VPN_ENDPOINT=zuhause.example.org:51820
   VPN_NET=10.8.0
   ```

5. **Firewall:** `nftables.conf.example` nach `/etc/nftables.conf`, `LAN` anpassen. Erst mit
   Rücknahme ausprobieren, sonst sperrt ein Fehler SSH aus:

   ```bash
   sudo systemd-run --unit=fw-rollback --on-active=4min /usr/sbin/nft flush ruleset
   sudo nft -f /etc/nftables.conf
   # in einem neuen Terminal: klappt SSH noch? Dann:
   sudo systemctl stop fw-rollback.timer && sudo systemctl enable nftables
   ```

   Offen sind danach: SSH und Port 8770 aus dem Heimnetz, Port 8770 aus dem Tunnel, UDP 51820
   von überall; dazu UDP 3478 und 49160–49200 für [Anrufe](#anrufe), nur aus dem Heimnetz und dem
   Tunnel.
   **Antworten über den Router.** Manche Geräte erreichen den Server zeitweise nur auf dem Umweg über
   den Router, obwohl beide im Heimnetz sind (beobachtet am iPhone nach etwa einer Stunde im WLAN;
   WLAN aus und an behebt es für eine Weile). Der Server antwortet direkt, der Router sieht nur die
   halbe Verbindung und verwirft den Rest: Die Apps erreichen den Server nicht, ein Anruf klingelt
   nur als „ZeroGrid“ und endet nach 8 s. Mit diesen Regeln antwortet der Server auf demselben Weg.
   `router-way.nft.example` nach `/etc/zerogrid/router-way.nft`, `IF` (Netzwerkkarte aus `ip -br a`),
   `ROUTER` (MAC aus `ip neigh show <Adresse des Routers>`) und `LAN` anpassen,
   `zerogrid-router-way@.service` nach `/etc/systemd/system/`, dann mit dem Namen der Karte:

   ```bash
   sudo systemctl enable --now zerogrid-router-way@<Netzwerkkarte>.service
   ```

   Bei einem neuen Router die MAC anpassen und den Dienst neu starten.
6. **Fester Name:** Die öffentliche Adresse eines Anschlusses wechselt; ein DynDNS-Name folgt
   ihr. Die Vorlage meldet sie an [dynv6](https://dynv6.com) (Konto anlegen, **E-Mail-Adresse
   bestätigen**, sonst wird der Name nicht veröffentlicht; eine Zone anlegen, IPv4 und IPv6 leer
   lassen). `/etc/zerogrid/ddns.env` (Modus 0600) mit `DDNS_NAME=<Zone>` und `DDNS_TOKEN=<HTTP
   Token>`; `zerogrid-ddns.sh` nach `/usr/local/sbin/zerogrid-ddns`, Unit und Timer nach
   `/etc/systemd/system/`, `sudo systemctl enable --now zerogrid-ddns.timer`. Gemeldet wird nur
   bei geänderter Adresse und einmal am Tag.
7. **Router:** UDP 51820 auf den Rechner freigeben. Sonst nichts.
8. **Sicherung:** `zerogrid-backup.sh` nach `/usr/local/sbin/zerogrid-backup`, Unit und Timer
   nach `/etc/systemd/system/`, `sudo systemctl enable --now zerogrid-backup.timer`. Täglich um
   03:30 steht der Server kurz, `data` wird nach `/var/backups/zerogrid/data-<Datum>.tar`
   kopiert, sieben Tage bleiben liegen. Zurückspielen: Server stoppen, `data` durch den Inhalt
   des Archivs ersetzen (Besitzer `zerogrid`), Server starten. **Gefahrlos ist das nur, solange
   seit der Sicherung noch kein Gerät abgeglichen hat.** Sonst zählt der Server Änderungen neu ab
   einem älteren Stand: Neue kommen auf Geräten, die schon weiter waren, nicht an, ohne
   Fehlermeldung, und was seit der Sicherung abgeglichen wurde, schicken sie nicht noch einmal.

**Geräte zulassen und sperren** (`zerogrid-vpn-peer` nach `/usr/local/sbin/`, als root):

```bash
sudo zerogrid-vpn-peer add iphone-alex    # legt den Zugang an und zeigt ihn als QR-Code
sudo zerogrid-vpn-peer show iphone-alex   # QR-Code noch einmal
sudo zerogrid-vpn-peer file laptop-alex   # als Text, für `wg-quick` auf einem Rechner
sudo zerogrid-vpn-peer list
sudo zerogrid-vpn-peer remove iphone-alex # sperrt das Gerät sofort
```

Auf dem iPhone: WireGuard-App, „Aus QR-Code erstellen“, dann im Tunnel „Bei Bedarf aktivieren“
für Mobilfunk und für WLAN „außer“ dem heimischen WLAN. So ist das VPN zu Hause aus und
unterwegs von selbst an. Die Schlüssel der Geräte liegen unter `/etc/wireguard/peers/`, nur für
root lesbar.

**Der Server zieht um** (andere Adresse, derselbe Ordner `data`): Die Konten in den Apps hängen
an der Adresse, unter der sie angemeldet wurden. Nach dem Eintragen der neuen Adresse zeigt eine
App das Konto weiter an, gleicht aber nicht ab („Dieses Konto gehört zu einem anderen Server.“).
Jedes Gerät meldet sich einmal neu an; Touren und Stand bleiben:

- Base: „Konto → Abmelden“, dann **„Anderes Konto anmelden“** mit Anmeldename und Passwort (das
  eigene Konto in der Liste anzutippen öffnet es nur auf dem Rechner).
- Trail: **nicht** abmelden (das löscht die Touren vom iPhone), sondern den Code aus Base
  („Konto → Gerät hinzufügen“) scannen.
- Sky: unter „Konto“ neu anmelden.

Die alten Einträge der Geräte am Server lassen sich danach in Base unter „Konto“ entfernen.

## Konten

Mit dem Eintrag `data` richtet der Server Konten und den Abgleich der Touren, Routen und Flüge ein;
ohne ihn bleibt er eine reine Kartenbibliothek. Im Ordner `data` liegt die SQLite-Datenbank
`zerogrid.sqlite` mit Nutzern, Geräten und den abgeglichenen Einträgen (Touren, Fotos, Notizen,
Routen, Aufzeichnungen und Flugbuch). Unter `data/files/<Nutzer>/` liegen die Dateien dazu (Trackpunkte, Fotos, Routenpläne, IGC-Dateien), benannt nach ihrer
SHA-256; unter `data/incoming/` liegen angefangene Uploads. Datenbank und Dateien gehören
zusammen: **Zu sichern ist der Ordner `data` als Ganzes**, nie nur die Datenbank oder nur die
Dateien (am sichersten kopiert man ihn, während der Server gestoppt ist).
Unter systemd muss er innerhalb von `ReadWritePaths=` der Unit liegen, wie in der Vorlage
`/var/lib/zerogrid/data`; die Bibliothek fasst dort nur ihre Ordner `packages` und `uploads`
an. Am Server liegen von Passwörtern, Gerätezugängen und Codes nur Hashes.

**Den Ordner `data` nie verlieren oder ersetzen.** Die Konten in Base und Trail hängen an den
Nutzern in diesem Ordner. Startet der Server unter derselben Adresse mit einem anderen oder
leeren `data`, kennt er die Geräte nicht mehr: Base verliert den Zugang, und eine neue
Anmeldung legt einen neuen Nutzer mit anderer Kennung an. Was Base unter dem alten Konto
übernommen hat, lässt sich dann in der App nicht mehr öffnen. Für bestehende Konten deshalb nie
mit einem frischen `data` unter derselben Adresse starten, sondern die Sicherung zurückspielen.
Zum Ausprobieren einen Testserver nehmen, dessen `data` danach weggeworfen wird, und dazu eine
Kopie des Datenordners von Base.

**Auch Konten gehören nicht ins Internet.** Passwörter und Zugänge gehen ohne TLS über das
Netz; der Server gehört nur ins Heimnetz oder ins VPN.

Konten verwaltet der Betreiber auf der Kommandozeile, auch während der Server läuft:

```bash
zerogrid-server --config /etc/zerogrid/server.toml user add alex --display Alex
# ABCD-EFGH-JKLM
# zerogrid://invite?v=1&server=http%3A%2F%2F10.8.0.1%3A8770%2F&code=ABCDEFGHJKLM
# valid for 7 days
```

Die erste Zeile ist der Einladungscode, die zweite derselbe Code als Link (mit der Adresse aus
`public_url`, falls gesetzt). Der Code gilt einmal und sieben Tage. Alex gibt ihn in der App
unter **Konto** zusammen mit einem selbst gewählten Passwort (mindestens 8 Zeichen) ein; dabei
entsteht das erste Gerät. Ohne `--display` ist der Anzeigename der Anmeldename (`a-z`, `0-9`,
`.`, `_`, `-`, 2 bis 32 Zeichen).

| Befehl | Wirkung |
|---|---|
| `user add <name> [--display <Name>]` | legt das Konto an und gibt Code und Link aus |
| `user invite <name>` | neuer Code; frühere offene Codes des Kontos enden |
| `user list` | je Konto eine Zeile, durch Tabulator getrennt: Anmeldename, Anzeigename, Zahl der Geräte, belegter Platz der Dateien (dezimal, z. B. `12.3 MB`, ohne Dateien `0 B`), `disabled` und/oder `no password` |
| `user disable <name>` / `user enable <name>` | sperrt alle Zugänge des Kontos bzw. gibt sie wieder frei; gelöscht wird nichts |

**Passwort vergessen:** `user invite <name>` und den neuen Code weitergeben. Beim Einlösen
setzt der Nutzer ein neues Passwort; angemeldete Geräte bleiben angemeldet.

Fehler (unbekannter Name, Name vergeben, ungültiger Name, kein `data`) stehen als Satz auf
stderr, Exit-Code 2. Die Befehle nehmen die Sperre auf die Bibliothek nicht.

**Aufräumen:** Einmal in der Stunde löscht der Server Dateien, die seit 30 Tagen keine Tour und
kein Foto mehr braucht (etwa die Fotos einer gelöschten Tour) und auf die kein Empfänger einer
Nachricht mehr wartet, und Uploads, die vor 7 Tagen
begonnen und nicht abgeschlossen wurden. Eine gelöschte Tour samt Fotos gibt es danach nur noch in
einer älteren Sicherung von `data`. Eine Sicherung zurückzuspielen ist aber nur gefahrlos, solange
seit ihr noch kein Gerät abgeglichen hat (warum, steht unter „Dauerbetrieb zu Hause mit VPN“,
Punkt 8).

**Nachrichten:** Konten desselben Servers können sich schreiben (in Base der Bereich
„Nachrichten“, siehe [Abgleich](#abgleich)). Der Server nimmt eine Nachricht nur von ihrem
Absender, stempelt sie mit seiner Uhr und legt sie in einem Zug bei allen nicht gesperrten
Mitgliedern des Gesprächs ab; danach ändert sie sich nie mehr, jeder kann nur seine eigene Kopie
löschen. Bleibt außer dem Absender kein nicht gesperrtes Mitglied, lehnt er sie ab
(`no_recipient`, in Base „Empfänger nicht erreichbar“), bei der ersten Nachricht wie in einem
schon bestehenden Gespräch; nach dem Entsperren geht sie mit „Erneut versuchen“ durch. Ein Text hat
1 bis 4000 Zeichen.

**Anhänge:** Eine Nachricht kann ein Bild, einen Kartenpunkt, eine Route oder eine Tour tragen, mit
oder ohne Text. Was gesendet wurde, ist eine Kopie: Ändern oder Löschen des Originals ändert beim
Empfänger nichts, und umgekehrt. Eine Datei bekommt der Empfänger nur, wenn ihr Besitzer sie ihm in
einer angenommenen Nachricht geschickt hat; ihre Prüfsumme zu nennen gibt niemandem Zugriff. Sobald
sie beim Absender vollständig ist, legt der Server sie auch beim Empfänger ab, als Hardlink, also
ohne doppelten Platz (auf einem Dateisystem ohne Hardlinks als Kopie). Löscht der Absender seine
Nachricht vorher, kommt die Datei trotzdem an.

**Live-Standort:** Wer in Trail seinen Standort an Kontakte sendet, meldet ihn an den Server. Der hält
je Konto nur die **letzte** Position, nur im Arbeitsspeicher: Sie kommt weder auf die Platte noch ins
Protokoll, einen Verlauf gibt es nicht. Nur die gewählten Empfänger bekommen sie. Sie verfällt nach der
gewählten Zeit, beim Beenden, beim Abmelden des Geräts und spätestens 12 Stunden nach der letzten
Meldung. Nach einem Neustart des Servers ist sie weg, bis die nächste Meldung kommt. Je Konto sendet ein
Gerät; das zuletzt eingeschaltete gewinnt. Beginn und vorzeitiges Ende gehen als Nachricht ins
Gespräch, ohne Ort.

- `GET /api/v1/users` (mit dem Zugang eines Geräts): die anderen, nicht gesperrten Konten als
  `[{"id","display"}]`, nach Namen. Das sind die Kontakte in den Apps.
- `GET /api/v1/sync/changes?since=<n>&wait=<s>`: Mit `wait` (höchstens 30 Sekunden) hält der
  Server eine leere Antwort so lange offen und antwortet sofort, sobald für das Konto etwas
  ankommt (eine Änderung eines anderen Geräts oder eine Nachricht an das Konto). Base fragt so mit
  25 Sekunden und hat neue Nachrichten in etwa einer Sekunde. Ohne `wait` antwortet er wie bisher
  sofort.
- `GET /api/v1/status` meldet mit `"messages": true`, dass der Server Nachrichten verteilt. Nur an
  einen solchen Server sendet Base Nachrichten; an einen älteren bleiben sie „wartend“. Ebenso
  steht `"attachments": true` für Anhänge: Ohne sie bleibt nur eine Nachricht mit Anhang „wartend“.
  `"live": true` steht für den Live-Standort: Ohne ihn beginnt Trail nicht zu senden („Der Server ist zu
  alt für den Live-Standort“).
- `/api/v1/live` (mit dem Zugang eines Geräts): `PUT` meldet die eigene Position mit den Empfängern (1 bis
  50), `DELETE` mit `?share=<Kennung>` beendet, `GET` nennt die Positionen, die andere gerade an dieses
  Konto senden. Es reisen nur Zeitspannen (Alter, Rest), keine Uhrzeiten: Eine falsch gehende Uhr
  verfälscht nichts. Der Rest darf höchstens 24 Stunden sein. Eine Meldung nach dem Ende lehnt der Server
  ab (`live_ended`), auch wenn es durch 12 Stunden ohne Meldung kam, ebenso eine, die niemand mehr sehen
  kann (`no_recipient`).

**Vor dem Ausrollen dieser Version `data` sichern:** Beim ersten Start hebt der Server die
Datenbank auf Schema 6 (nur eine neue Tabelle, für den Weckruf bei [Anrufen](#anrufe); mit Schema 5
kamen die für den [Weckruf](#weckruf-über-apple) bei Nachrichten). Eine ältere Version des Servers
startet danach mit diesem `data` nicht mehr („database schema 6 is newer than this program knows“);
zurück geht es nur mit der Sicherung. Das gilt auch, wenn `[apple]` und `[calls]` gar nicht
eingetragen sind. Eine ältere Version startet außerdem nicht mit einem `server.toml`, in dem ein
Abschnitt steht, den sie nicht kennt (`[apple]`, `[calls]`).

## Weckruf über Apple

Mit dem Abschnitt `[apple]` weckt der Server das iPhone des Empfängers, wenn eine Nachricht für ihn
ankommt, auch wenn Trail geschlossen und das iPhone gesperrt ist. Über Apple geht dabei kein Inhalt:
Trail holt Name und Text selbst beim Server, durchs VPN (siehe [iOS](TRAIL-IOS.md), „Mitteilungen“). Ohne
den Abschnitt läuft der Server wie vorher, ohne Weckruf. Er braucht `data`.

```toml
[apple]
key_file = "/etc/zerogrid/AuthKey_XXXXXXXXXX.p8"
key_id = "XXXXXXXXXX"
team_id = "XXXXXXXXXX"
topic = "de.zeibig.zerogrid.trail"
```

**Schlüssel anlegen:** im Apple-Entwicklerkonto (bezahlte Mitgliedschaft) unter „Certificates,
Identifiers & Profiles → Keys“ einen neuen Schlüssel mit „Apple Push Notifications service (APNs)“.
Apple bietet die Datei `AuthKey_<Schlüssel-ID>.p8` **nur einmal** zum Herunterladen an: an einem
sicheren Ort aufheben, nie ins Repository (`.gitignore` schließt `*.p8` aus) und nicht nach `data`.
`key_id` ist die Schlüssel-ID (steht auch im Dateinamen), `team_id` die Team-ID des Kontos
(„Membership details“), `topic` die App-Kennung von Trail. Ein Schlüssel kann für Test- und
Produktionsumgebung zugleich gelten; ob er es tut, zeigt die Probe unten. Am Server gehört er nach `/etc/zerogrid/`, lesbar nur für root und den Dienst:

```bash
sudo install -m 0640 -o root -g zerogrid AuthKey_XXXXXXXXXX.p8 /etc/zerogrid/
```

Fehlt ein Eintrag, startet der Server nicht und nennt ihn (`missing entry "apple.key_id"`). Ist die
Datei nicht lesbar oder kein Schlüssel von Apple, startet er ebenfalls nicht und nennt nur den Pfad
(`cannot read the Apple key …` bzw. `… is not an Apple key …`), nie den Inhalt; die Zeile
`listening on …` steht dabei noch davor. Die Befehle `user …` lesen den Schlüssel nicht und gehen
auch dann. Ob der Schlüssel bei Apple gilt, zeigt eine Probe mit `curl` (Beispiel in
`docs/superpowers/plans/2026-12-15-uebergabe-weckruf.md`, Schritt 4). Der Server baut die Verbindung
zu Apple selbst auf (HTTPS, Port 443 nach außen); die Firewall-Vorlage lässt das zu.

**Was Apple erfährt:** dass und wann eine Nachricht für ein bestimmtes iPhone kam. Der Weckruf trägt
immer denselben Titel „ZeroGrid“ und Text „Neue Nachricht“, dazu eine Zufallszahl, die nur der Server
einer Nachricht zuordnen kann. Kein Name, kein Text, kein Konto, kein Gespräch, kein Ort, auch kein
Kennzeichen, an dem Apple sähe, welche Mitteilungen zu einem Gespräch gehören.

**Wann geweckt wird:** wenn eine Nachricht neu in das Konto eines anderen Mitglieds gelegt wird, auch
bei Beginn und vorzeitigem Ende eines Live-Standorts. Nicht bei wiederholter Sendung, Lesestand,
Löschen, nachkommenden Dateien und Tourfotos, nicht auf den eigenen anderen Geräten, nicht für
gesperrte Konten. Das Wecken läuft nebenher: Der Absender wartet nie auf Apple, und ein Fehler dort
hält keine Nachricht auf. Höchstens 8 Anfragen gehen zugleich hinaus, jede mit 20 Sekunden Zeit. Ist
Apple überlastet oder nicht erreichbar, versucht es der Server nach 5 Sekunden, 30 Sekunden und
4 Minuten noch einmal und gibt dann auf; dann steht `a wake-up was given up after 4 tries: <Grund>`
im Protokoll, höchstens einmal je Stunde. `<Grund>` ist Status und Grund von Apple (etwa
`503 ServiceUnavailable`), `no connection` oder `timeout`. Ein ungültiges oder abgemeldetes
Kennzeichen vergisst er, mit der Zeile `Apple no longer knows a device: <Status> <Grund>; its
registration is forgotten` (jedes Mal). Lehnt Apple ab (etwa wegen eines falschen Schlüssels), steht
`Apple refused a wake-up: <Status> <Grund>` im Protokoll, höchstens einmal je Stunde, mit einer
eigenen Uhr: Eine aufgegebene Zeile verdeckt keine Ablehnung. Das Kennzeichen des Geräts steht in
keiner dieser Zeilen. Warten mehr als
1000 Nachrichten auf ihren Weckruf, entfallen weitere. Wartende Weckrufe überleben keinen Neustart.

**Die Vorschau:** Der Server merkt sich 7 Tage, welche Zufallszahl zu welcher Nachricht gehört. Mit
ihr und dem Vorschau-Schlüssel des Geräts (32 zufällige Byte, die Trail selbst erzeugt; am Server
liegt nur der Hash) bekommt Trail Kennung und Anzeigenamen des Absenders, die Kennung des Gesprächs,
den Text (höchstens 500 Zeichen) und die Art des Anhangs (`image`, `point`, `route`, `tour`, `live`,
`live_end`). Keine Koordinaten, keine Namen von Touren oder Orten. Falscher Schlüssel, fremde oder
abgelaufene Zahl, gelöschte Nachricht und gesperrtes Konto geben alle dieselbe Antwort `404`
`not_found`. Der Vorschau-Schlüssel öffnet nichts anderes und reist nur im Kopf `Authorization`,
nie in der Adresse.

- `GET /api/v1/status` meldet `"wake": true` und mit `"wake_topic"` die App-Kennung, für die der
  Server weckt. Trail fragt nur nach der Erlaubnis, wenn sie zu seiner eigenen passt.
- `PUT /api/v1/push` (mit dem Zugang eines Geräts) meldet das Gerät an:
  `{"token","sandbox","topic","preview_key"}` (Kennzeichen von Apple als 32 bis 200 Hex-Zeichen,
  Testumgebung ja/nein, App-Kennung, Vorschau-Schlüssel als 64 Hex-Zeichen). Je Gerät gibt es eine
  Meldung, eine neue ersetzt sie; meldet ein anderes Gerät dasselbe Kennzeichen, verliert das frühere
  seines. Antworten: `204`; ohne `[apple]` `404` `not_found`; kein Gerät der Art Trail `403`
  `forbidden`; andere App-Kennung `409` `wrong_topic`; falsche Form `400` `bad_request`.
- `DELETE /api/v1/push` nimmt die Meldung zurück: `204`, auch ohne Meldung und ohne `[apple]`. Wird das Gerät abgemeldet oder
  entfernt, geht sie mit.
- `GET /api/v1/push/preview/<zahl>` mit `Authorization: Bearer <Vorschau-Schlüssel>`: die Vorschau
  als `{"from","name","chat","text","attachment"}`.

**TestFlight und fremde Entwicklerkonten:** Aus Xcode installiert nutzt Trail Apples Testumgebung,
aus TestFlight die Produktion; Trail erkennt das selbst und meldet es mit. Geprüft ist bisher nur die
Testumgebung. Ein Freund, der Trail mit seinem eigenen Entwicklerkonto baut, bekommt keinen Weckruf:
Sein Trail hat eine andere App-Kennung, und der Schlüssel gilt nur für die eigene. Trail sieht das an
`wake_topic` und zeigt dann keinen Schalter; alles andere geht. Für den Weckruf bräuchte er Trail über
TestFlight. Mit einem kostenlosen Entwicklerkonto lässt sich Trail nach heutigem Wissen gar nicht
signieren, solange `aps-environment` in `project.yml` steht; dann müsste er diese Berechtigung dort
herausnehmen.

## Anrufe

Mit dem Abschnitt `[calls]` können sich Konten desselben Servers anrufen. Der Server sagt den Geräten,
wer wen ruft, und schreibt am Ende eine Zeile in die Unterhaltung („Anruf · 3:12“, „Verpasster
Anruf“). Den Ton leitet ein zweites Programm auf demselben Rechner weiter, das Relay
[coturn](https://github.com/coturn/coturn); er ist zwischen den beiden Geräten verschlüsselt, das Relay
kann nicht mithören. Ohne den Abschnitt läuft der Server wie vorher, ohne Anrufe. Er braucht `data`.
Trail für iOS ruft an und klingelt, mit [`[apple]`](#weckruf-über-apple) auch bei geschlossener App, sonst
nur, solange es vorn ist (siehe [Trail](TRAIL-IOS.md)); Trail für Android und Base können es noch nicht. Ohne iPhone prüft man mit [`call-cli`](KOMMANDOZEILE.md).

**Neustart im Gespräch:** Ein Update oder die tägliche Sicherung unterbricht kein Gespräch, solange der Server
binnen 2 Minuten zurück ist. Beim Beenden
schreibt der Server die laufenden nach `data/calls.json`, beim Start liest und löscht er die Datei; älter als
2 Minuten zählt sie nicht (`the running calls could not be read: too old` im Log). Was gerade erst klingelt, geht verloren. Nach einem Absturz läuft der Ton weiter, aber
ohne den Server: Das Auflegen merkt der andere erst nach etwa 16 Sekunden, und die Zeile fehlt.

**Anrufe gehen nur mit einer `http`-Adresse des Servers**, wie im Heimnetz oder im VPN. Steht in der App
eine `https`-Adresse (etwa über einen vorgeschalteten Webserver), gelten Anrufe dort als nicht
vorhanden: Die Verbindung für Anrufe kann kein TLS.

```toml
[calls]
turn_url = "turn:192.0.2.45:3478?transport=udp"
turn_secret_file = "/etc/zerogrid/turn-secret"
```

`turn_url` ist die Adresse von coturn, wie die Apps sie erreichen: die Adresse aus `listen`, Port 3478.
`turn_secret_file` enthält das Geheimnis, das Server und coturn teilen, mindestens 32 Zeichen. Fehlt
ein Eintrag, startet der Server nicht und nennt ihn (`missing entry "calls.turn_url"`). Ist die Datei nicht
lesbar oder zu kurz, startet er ebenfalls nicht und nennt nur den Pfad (`cannot read the relay secret …`),
nie den Inhalt. Die Befehle `user …` lesen sie nicht und gehen auch dann.

### Einrichten

Die Befehle laufen auf dem Rechner des Servers, im Ordner mit den Vorlagen aus `apps/server/deploy/`.
`192.0.2.45` steht für seine Adresse im Heimnetz.

1. **coturn:** `sudo apt install coturn`. Er startet gleich mit der Vorgabe der Distribution; die
   nächsten Schritte ersetzen sie. Bis dahin hält ihn die Firewall von außen fern.
2. **Geheimnis:** Es entsteht direkt in der Datei und erscheint weder auf dem Bildschirm noch in der
   Befehlsliste. Lesen darf es nur root und der Dienst `zerogrid`.

   ```bash
   sudo sh -c 'umask 077; openssl rand -hex 32 > /etc/zerogrid/turn-secret.neu'
   sudo install -m 0640 -o root -g zerogrid /etc/zerogrid/turn-secret.neu /etc/zerogrid/turn-secret
   sudo rm /etc/zerogrid/turn-secret.neu
   ```

3. **Einstellungen von coturn:** coturn läuft als eigener Benutzer und darf die Datei nicht lesen; er
   bekommt eine Kopie in `/etc/turnserver.conf`. Der Befehl baut sie aus der Vorlage und dem Geheimnis;
   die eigene Adresse nur im zweiten `-e` eintragen:

   ```bash
   sudo sh -c 'umask 077; { sed -e "/^static-auth-secret=/d" -e "s/192\.0\.2\.45/192.0.2.45/" turnserver.conf.example; printf "static-auth-secret="; cat /etc/zerogrid/turn-secret; } > /etc/turnserver.conf.neu'
   sudo install -m 0640 -o root -g turnserver /etc/turnserver.conf.neu /etc/turnserver.conf
   sudo rm /etc/turnserver.conf.neu
   ```

   Nach einem neuen Geheimnis diesen Schritt wiederholen und beide Dienste neu starten.
4. **Neustart des Rechners überstehen:** `coturn-zerogrid.conf` nach
   `/etc/systemd/system/coturn.service.d/zerogrid.conf`. Ohne sie startet coturn womöglich, bevor es
   die Adresse im Heimnetz gibt, und bleibt aus.

   ```bash
   sudo install -D -m 0644 coturn-zerogrid.conf /etc/systemd/system/coturn.service.d/zerogrid.conf
   sudo systemctl daemon-reload
   sudo systemctl enable coturn
   sudo systemctl restart coturn
   ```

5. **Firewall:** UDP 3478 und 49160–49200 aus dem Heimnetz und von `wg0`, wie in
   `nftables.conf.example`; mit Rücknahme ausprobieren (siehe
   [Dauerbetrieb](#dauerbetrieb-zu-hause-mit-vpn), Punkt 5). Im Router nichts freigeben.
6. **Server:** `[calls]` in `server.toml` eintragen, `sudo systemctl restart zerogrid-server`.

coturn gibt nur Zugang mit einem Namen und Passwort, die der Server ausstellt, und leitet nur an
sich selbst weiter (`denied-peer-ip`, `allowed-peer-ip`): Über das Relay ist nichts anderes im Heimnetz
oder im Internet erreichbar. Ein Zugang darf 8 Verbindungen zugleich haben, alle zusammen 40. Eine
falsch geschriebene Zeile hält coturn nicht an; sie steht nur als `Bad configuration format` im
Protokoll.

### Prüfen

- `GET /api/v1/status` meldet `"calls": true`.
- `sudo journalctl -u coturn -n 50 --no-pager` zeigt kein `Bad configuration format`.
- Beide Seiten haben dasselbe Geheimnis (zeigt nur „gleich“, nie den Inhalt):

  ```bash
  sudo sh -c 'sed -n "s/^static-auth-secret=//p" /etc/turnserver.conf | cmp - /etc/zerogrid/turn-secret && echo gleich'
  ```

- Zwei [`call-cli`](KOMMANDOZEILE.md) rufen sich an; danach steht die Zeile in der Unterhaltung. Das
  prüft alles außer dem Ton.
- Der Weg des Tons, ein abgelaufener Zugang und der Blick von außen: Befehle in
  `docs/superpowers/plans/2026-12-22-uebergabe-anrufe-server.md`.

### Regeln

- Es klingelt höchstens 45 Sekunden, auf allen Geräten des Kontos, die verbunden sind oder geweckt werden.
  Annehmen oder Ablehnen auf einem gilt für alle. Verschwindet der Anrufer beim Klingeln, hört es nach
  10 Sekunden auf; hört der Server im Gespräch 30 Sekunden nichts von einem der beiden, endet es.
  Eine App, die mitten im Anruf neu gestartet wurde, kennt ihn nicht mehr und hält ihn auch nicht am
  Leben.
- Mit `[apple]` weckt der Server iPhones, die sich für Anrufe angemeldet haben und nicht binnen 1,5
  Sekunden klingeln, mit einem eigenen Weckruf. Er trägt gar nichts: keinen Namen, kein Konto, keine
  Kennung; Apple erfährt nur, dass und wann es klingeln soll. Wer ruft, fragt Trail beim Server.
- Laufende Gespräche überstehen einen normalen Neustart des Servers (`data/calls.json`, siehe oben „Neustart
  im Gespräch“) und bekommen am Ende ihre Zeile. Nur nach einem Absturz fehlt sie. Ein Anruf, der beim
  Neustart erst klingelt, geht verloren.
- Wer wen anruft, steht nicht im Protokoll, weder beim Server noch bei coturn; in der Unterhaltung der
  beiden steht es, wie eine Nachricht. coturn schreibt mit der Vorlage nur seinen Start und Fehler auf:
  bei einem falschen Zugang dessen Namen (Ablauf und Zufallszahl), bei einem verbotenen Ziel dessen
  Adresse. Das gilt nur ohne `verbose` in `/etc/turnserver.conf`: Damit stünde jede Verbindung mit der
  Adresse des Geräts im Protokoll.
- Ein gesperrtes Konto (`user disable`) verliert seinen Anruf binnen 10 Sekunden.

### Anfragen

Alle mit dem Zugang eines Geräts; ohne `[calls]` antworten `turn`, `socket` und das Anmelden mit `404`
`not_found`.

- `POST /api/v1/calls/turn`: ein Zugang zum Relay als `{"urls","username","credential","ttl_s"}`, 2
  Stunden gültig. Der Name besteht aus dem Ablauf und einer Zufallszahl, nicht aus dem Konto.
- `GET /api/v1/calls/socket`: WebSocket, über den ein Gerät anruft und angerufen wird, mit Botschaften
  in JSON (`crates/core-sync/src/call.rs`). Höchstens 200 zugleich, sonst `503`
  `too_many_connections`.
- `PUT /api/v1/calls/push` meldet ein iPhone für den Weckruf bei Anrufen an:
  `{"token","sandbox","topic"}`, mit denselben Antworten wie `PUT /api/v1/push`; auch ohne `[apple]`
  `404`. `DELETE /api/v1/calls/push` nimmt es zurück: immer `204`.

## Konten in Base

Solange Base kein Konto kennt, arbeitet es wie bisher ohne Anmeldung. Hat der Server unter
**Einstellungen → Verbindungen → Server** Konten, stehen unter der Statuszeile „Konto anmelden“
und „Einladung einlösen“; die Zeile **Konto** oben in den Einstellungen führt ohne Konto dorthin
und mit Konto zur Seite „Konto“. Die Adresse ist dieselbe wie zum Veröffentlichen; Konten nutzen davon nur Schema,
Rechner und Port.

- **Erste Anmeldung:** Liegen schon Touren, Routen, Flüge, Gegenstände oder Module auf dem Rechner, oder kennt
  Base schon [Fotoordner](BASE.md#fotoordner), fragt Base, ob sie künftig zu diesem Konto gehören
  („Übernehmen“). Dasselbe gilt für benannte [Personen](BASE.md#personen), für
  [Fotokalender](BASE.md#fotokalender), die Liste der Geburtstage und
  [Jahresrückblicke](BASE.md#jahresrückblick). Von den Fotoordnern geht nur das
  Wissen von Base über; die Fotos bleiben, wo sie sind, und nichts davon geht an den Server. **Das lässt sich nicht zurücknehmen;
  vorher den Datenordner sichern.** Ein zweites Konto übernimmt nichts.
- **Anmeldeseite:** Sobald es ein Konto gibt, beginnt Base mit „Wer bist du?“: Konto wählen,
  Passwort, Enter. Karte, Listen und Tasten dahinter sind gesperrt. „Anderes Konto anmelden“
  (Anmeldename und Passwort) und „Einladung einlösen“ fügen weitere Konten hinzu.
- **Wechseln:** Unten in der Leiste steht der Name der angemeldeten Person; ein Klick öffnet
  **Einstellungen → Konto** mit „Abmelden“. Abmelden
  speichert vorher Notizen, Flugbuch und Namen wie beim Schließen und fragt, wenn eine geplante
  Route nicht gespeichert ist. Danach ist niemand angemeldet; jeder sieht nur seine Touren,
  Flüge, Routen, Rückfragen, Fotoordner, Personen, Fotobücher, Fotokalender, Geburtstage,
  Rückblicke und gekoppelten Geräte.
- **Ohne Server:** Ist der Server nicht erreichbar, prüft Base das Passwort mit dem bei der
  letzten Anmeldung gespeicherten Prüfwert und sagt das unter **Konto**. Gehört das Konto zu
  einer anderen Adresse als der eingestellten, prüft Base nur hier und nennt den anderen
  Server.
- **Konto:** Name, Server, der Stand des [Abgleichs](#abgleich), die Geräte des Kontos (andere
  lassen sich abmelden), „Gerät hinzufügen“ (darunter „am Konto, über den Server“; QR-Code und
  Code für das Handy, gilt 10 Minuten; der Kasten sagt zuerst, wofür der Code ist, und nennt am
  Ende „Gerät verbinden“ für das Heimnetz),
  „Passwort ändern“ und „Dieses Konto von diesem Rechner entfernen“.

**Das Passwort ist Sichtschutz:** Die Daten beider Nutzer liegen unverschlüsselt im selben
Ordner. Wer die Dateien öffnen kann, sieht alles.

**Heimnetz-Freigabe:** Die [Freigabe im Heimnetz](BASE.md#im-heimnetz-freigeben) fragt nach keiner
Anmeldung. Jedes Handy im Heimnetz bekommt die Routen des Kontos, das gerade in Base angemeldet
ist, auch das Handy des anderen Nutzers. Ist niemand angemeldet, etwa nach jedem Start von
Base, bekommt es keine Routen. Karten gibt die Freigabe immer an alle.

Die Konten in Base hängen am Ordner `data` des Servers: Geht er verloren oder wird er ersetzt,
lässt sich das Übernommene nicht mehr öffnen (siehe [Konten](#konten)).

## Abgleich

Ist ein Konto angemeldet, gleicht Base dessen Touren, Routen, Flüge, Ausrüstung, Module und Packlisten von selbst mit dem Server ab: jede Minute,
3 Sekunden nach einer Änderung hier und ohne Server alle 30 Sekunden bis 15 Minuten wieder. Was
ein anderes Gerät desselben Kontos (Base, Trail oder Sky) geändert hat, kommt so hierher und umgekehrt.

- **Was abgeglichen wird:** Touren mit Namen, Track, Abschnitten, Fotos und Notizen (auch
  Sprachnotizen), gespeicherte Routen mit Namen und Plan und Flüge (siehe
  [Flüge](#flüge-im-abgleich)), Gegenstände, Module und die Packlisten der Routen (Angaben, Haken,
  Gestrichenes, von Hand Dazugenommenes), auch das Löschen, und die
  [Körperdaten](#körperdaten) verschlüsselt. Base holt alle Fotos und Sprachnotizen selbst.
  Eine Route erscheint auf einem anderen Gerät erst, wenn ihr Plan dort angekommen ist; eine
  Packliste erst mit ihrer Route. Wird eine Route gelöscht, geht ihre Packliste überall mit.
- **Ausrüstung und Packlisten gleichzeitig geändert:** Je Gegenstand, Modul und Packliste gilt
  ganz die später geänderte Fassung; es wird nichts gemischt (zwei Geräte, die ohne Netz an
  derselben Packliste abhaken, haben danach beide die Haken des Geräts, das zuletzt geändert hat).
- **Nachrichten:** Im Bereich **Nachrichten** (Leiste: „Nachr.“) schreibt man anderen Konten
  desselben Servers; Enter sendet, Umschalt+Enter beginnt eine neue Zeile, eine Nachricht kommt
  über die offen gehaltene Anfrage in etwa einer Sekunde an, und die Zahl am Knopf zählt die
  ungelesenen (ist das Fenster nicht vorn, meldet Base sie auch als Systembenachrichtigung).
  Werden gerade viele Dateien übertragen, geht sie zwischen zwei Dateien durch.
  Eine gesendete Nachricht ändert sich nie mehr: „Bei mir löschen“ und „Unterhaltung leeren“
  löschen nur im eigenen Konto (auch auf dessen anderen Geräten), beim anderen bleibt alles, und
  eine abgelehnte („Nicht gesendet“) lässt sich erneut versuchen oder ohne Rückfrage löschen.
  Gelesen ist ein Gespräch, sobald es offen und das Fenster vorn ist; der Lesestand geht an die
  eigenen anderen Geräte, der Absender sieht ihn nicht. Trail kann dasselbe, auch
  mit Anhängen (siehe [iOS](TRAIL-IOS.md), „Nachrichten“). Sky zeigt keine Nachrichten.
- **Live-Standort der anderen:** Sendet jemand aus Trail seinen Standort an dieses Konto, steht er auf der
  Karte als Punkt mit Name und Alter („Kim · vor 4 min“), ab 5 Minuten blasser. Ein Klick darauf zeigt
  Genauigkeit und Ende und bietet „Route hierher“. Im Gespräch steht solange ein fester Knopf an seinem
  Namen, der auf die Karte führt; Beginn und Ende sind leise Zeilen. In der Liste steht ein kleines Zeichen
  am Namen. Base fragt nur, solange sein Fenster zu sehen ist, etwa alle 15 Sekunden; ohne Netz bleibt der
  letzte Stand mit wachsendem Alter. Senden kann Base den eigenen Standort nicht.
- **Anhänge senden:** Das „+“ neben dem Textfeld sendet ein Bild, einen Punkt von der Karte, eine
  Tour oder eine gespeicherte Route; ein Text im Feld geht mit. **„Senden an …“** gibt es auch an
  der offenen Tour, am großen Foto einer Tour, an der gewählten Route und am Suchtreffer; ein Klick
  mit der rechten Maustaste auf die Karte bietet „Punkt senden an …“ und „Route hierher“. Bei
  Touren lassen sich Fotos und Notizen weglassen. Flüge lassen sich nicht senden. Ein Bild geht
  verkleinert (höchstens 2048 Pixel an der langen Kante, als JPEG) und ohne Aufnahmeort hinaus; mit
  **Einstellungen → „Bilder in voller Auflösung senden“** geht die Datei, wie sie ist, samt
  Aufnahmeort, falls er darin steht. Fotos einer Tour gehen immer, wie sie sind. Was von einer Tour
  nicht mitkonnte, sagt Base.
- **Anhänge bekommen:** Ein Bild öffnet ein Klick groß. Punkt, Route und Tour zeigt Base auf der
  Karte, ohne die geplante Route zu ändern. **„Übernehmen“** macht aus Route oder Tour eine eigene
  mit dem Vermerk „Übernommen von …“; fehlte dabei noch ein Foto, bietet **„Ergänzen“** es an,
  sobald es da ist. Was fehlt, rechnet der Kern, auf jedem Gerät des Kontos gleich. Wer ein Foto
  selbst gelöscht hat, bekommt es dabei nicht wieder (außer auf einem Gerät, das vom Löschen nie
  erfahren hat). Eine übernommene Tour zählt erst in Statistik und Rekorden, wenn an ihr
  **„Zählt in meiner Statistik“** eingeschaltet ist. Ist eine Datei nicht auf diesem Rechner, holt
  „Laden“ sie vom Server.
- **Was nicht:** das Startguthaben des Flugbuchs („Ändern“ bei der Summe) ist eine Einstellung
  dieses Rechners; auf einer neuen Base ist es neu einzutragen. Trail sieht keine Flüge.
- **Routen:** Dafür braucht es kein neues Serverprogramm, aber Base und Trail müssen beide in der
  neuen Version laufen, damit Routen zwischen ihnen wandern. Ist die Route, die gerade im Planer
  geladen ist, anderswo geändert worden, zeigt der Planer den neuen Plan, solange hier nichts an
  ihr geändert wurde und keine Führung läuft. Sonst bleibt alles, wie es ist, und es erscheint
  „Diese Route wurde auf einem anderen Gerät geändert. „Speichern“ legt deine Fassung als neue
  Route an.“ (bzw. „… gelöscht.“); ein älterer Plan überschreibt nie einen neueren. In Trail gibt
  es „Vom Desktop übernehmen“ nur, solange kein Konto auf dem iPhone ist, auch nicht nach
  „Abmelden → Behalten“; mit Konto kommen die Routen über den Abgleich.
- **Konto:** Unter Name und Server steht der Stand, z. B. „✓ abgeglichen vor 5 Minuten“,
  „Abgleich läuft …“ oder „Server nicht erreichbar – nächster Versuch von selbst“, darunter, was
  noch zu tun ist („2 Dateien werden noch geholt“ …) und wie viele Einträge ein Problem haben
  („1 Eintrag mit Problem – „Jetzt abgleichen“ versucht es erneut“). **Jetzt abgleichen** gleicht
  sofort ab und versucht dabei auch Dateien wieder, die nicht geholt werden konnten.
- **Zeichen in der Liste:** rechts in der Zeile jeder Tour, jedes Flugs und jeder Route, mit Tooltip: Haken „Am Server“, Pfeil
  nach oben „Wird hochgeladen“, Wolke mit Pfeil „Dateien noch nicht vollständig“, Ausrufezeichen
  „Abgleich fehlgeschlagen – siehe Konto“. Ohne Konto gibt es keine Zeichen.
- **Gleichzeitig geändert:** Eine Tour lädt sich in der Liste und in der Ansicht neu, ohne dass
  Auswahl, Scrollposition oder Filter verloren gehen. Ein Text, der gerade in eine Notiz oder in
  den Namen getippt wird, bleibt; sein Speichern gilt als die spätere Änderung. Wurde die offene
  Tour auf einem anderen Gerät gelöscht, schließt sie sich mit einem Hinweis.
- **Fotos, die noch fehlen:** Statt des Bilds steht „Foto wird geholt …“, „Foto noch nicht
  hochgeladen“ (kein Gerät hat es bisher hochgeladen) oder „Datei fehlt auf diesem Rechner“; die
  große Fotoansicht öffnet für sie nicht. Eine Tour, deren Track noch nicht geholt ist, lässt sich
  noch nicht exportieren („Diese Tour ist noch nicht vollständig geholt.“).
- **Konto entfernen:** **Konto → Dieses Konto von diesem Rechner entfernen** fragt nach dem
  Passwort und löscht dann alle Touren, Routen, Flüge und die Ausrüstung des Kontos von diesem
  Rechner; was am Server liegt, bleibt dort. Liegt etwas noch nicht am Server, sagt der Dialog
  vorher, was dabei verloren geht (etwa „2 Flüge“, „1 Gegenstand“ oder „3 Packlisten“). Ebenso
  warnt er, wenn die Körperdaten dieses Rechners nicht sicher lesbar am Server liegen: hier
  geändert, ohne Schlüssel auf diesem Rechner (etwa per Code angemeldet), oder der Eintrag am
  Server ist mit einem anderen Passwort verschlüsselt. **Auch die Fotobücher des Kontos werden
  gelöscht, und es gibt sie sonst nirgends**, auch nicht am Server; der Dialog nennt ihre Zahl (siehe
  [Kreativ in BASE.md](BASE.md#kreativ)). Dasselbe gilt für die Fotokalender und die Liste der Geburtstage
  (siehe [Fotokalender in BASE.md](BASE.md#fotokalender)) und für die Rückblicke, auch die Entwürfe (siehe
  [Jahresrückblick in BASE.md](BASE.md#jahresrückblick)). Auch die Fotoordner des Kontos vergisst Base dabei, samt allem,
  was es über ihre Fotos weiß; der Dialog nennt ihre Zahl. **Die Fotos selbst bleiben in ihren Ordnern.**
  Ebenso vergisst es die Personen des Kontos mit allen Namen und Gesichtern. Die gibt es nur auf diesem
  Rechner: Der Abgleich nimmt sie nicht mit, sie kommen also bei einer neuen Anmeldung nicht wieder.

Der erste Abgleich nach der Anmeldung lädt alle Touren mit ihren Fotos und alle Routen auf den
Server; dort muss genug Platz sein.

**Erster Abgleich vorhandener Daten** (Touren, die schon vor der Anmeldung auf mehreren Geräten
lagen, etwa direkt an Base gesendet):

- Löschungen von vor dem ersten Abgleich werden nicht übertragen; was auf einem anderen Gerät noch liegt, kommt zurück. Das gilt auch für Routen beim ersten Abgleich mit Routen: eine früher auf dem iPhone gelöschte Route, die in Base noch steht, kommt aufs iPhone zurück, und eine früher in Base gelöschte Route, die das iPhone noch hat, steht wieder in Base.
- Fotos, die schon auf beiden Geräten liegen, werden nicht neu übertragen.
- Liegt dieselbe Aufzeichnung auf zwei Geräten mit verschieden genauen Punkten (etwa nach direktem Senden an Base), behält das Gerät mit den reicheren Punkten sie und lädt sie hoch; das andere bekommt sie. Die frühere Anlagezeit bleibt.
- Flüge, die schon in Sky und in Base liegen (früher direkt gesendet oder als Datei importiert), bleiben je ein Flug; im Flugbuch ändert sich nichts. Ein Flug, der früher in Base gelöscht wurde und dessen Datei noch in Sky liegt, steht danach wieder in Base; was weg soll, noch einmal löschen.

### Flüge im Abgleich

Am Server liegen von einem Flug die originalen IGC-Dateien (Aufzeichnungen) und sein Eintrag im
Flugbuch. Den Track und die Flugdaten bildet jede Base selbst aus der gewählten Aufzeichnung; der
Track wird nie übertragen. Dafür braucht es kein neues Serverprogramm, aber Base in der neuen
Version (Schema 12).

- **Base:** Eine Aufzeichnung vom Server nimmt Base auf wie eine importierte Datei, mit denselben
  Rückfragen („derselbe Flug?“). Eintrag im Flugbuch (Felder, Aufzeichnungen, gewählte
  Aufzeichnung), Fotos und Notizen eines Flugs wandern zwischen den Bases eines Kontos. Was Base
  aus einer Datei importiert, geht an den Server und von dort auch an Sky. Ist die Aufzeichnung
  eines offenen Flugs noch nicht da, steht unter der Karte „Die Aufzeichnung wird noch geholt …“.
- **Löschen in Base** löscht den Flug überall, auch in Sky; die Rückfrage sagt dann „Er wird auch
  am Server und in Sky gelöscht.“
- **Mehrere Bases:** Zuerst die Base mit dem Flugbuch aktualisieren und einmal abgleichen lassen.
  Erst danach eine zweite Base am selben Konto anmelden. Gleicht eine neue Base zuerst ab, macht sie
  aus den Aufzeichnungen eigene, leere Flüge, und die Base mit dem Flugbuch gibt ihre Aufzeichnungen
  an diese ab: Flüge doppelt, der Track im einen, Felder und Fotos im anderen.
- **Sky** (Einstellungen → **Konto**; die Seite bietet die Anmeldung, wenn der Server unter
  „Verbindungen“ Konten hat, sonst sagt sie, was fehlt): anmelden mit Anmeldename und Passwort, mit **Code scannen** (QR-Code
  aus „Gerät hinzufügen“ in Base, nur auf dem iPhone) oder über **Einladungscode**: mit „Neues
  Passwort“ eine Einladung, ohne Passwort ein Code aus „Gerät hinzufügen“ (eine Einladung ohne
  Passwort: „Den Code gibt es nicht. Für eine Einladung bitte auch ein neues Passwort eingeben.“).
  Liegen schon Flüge mit erkanntem Start auf dem Gerät, fragt Sky danach, z. B. „Die 12 Flüge auf
  diesem Gerät gehören künftig zum Konto ‚Alex‘ und werden mit dem Server abgeglichen.“; „Nein“
  meldet das Gerät wieder ab, ebenso ein Beenden der App vor der Antwort (beim nächsten Start, vor
  jedem Abgleich). Nennt ein
  Code einen anderen Server als den eingetragenen, fragt Sky „Server … verwenden?“.
- **Was Sky abgleicht:** jeden lesbaren Flug mit erkanntem Start, in beide Richtungen, auch Flüge,
  die Base aus einer Datei hat. Ein Flug ohne erkannten Start bleibt „– nicht abgeglichen“ und
  lässt sich wie bisher einzeln an Base senden. Hat das Konto ihn schon (etwa weil er früher an
  Base gesendet wurde), steht er mit „✓ abgeglichen“ da und wird nicht noch einmal geholt. Mit Konto steht bei jedem Flug „✓ abgeglichen“,
  „↑ wartet“, „– nicht abgeglichen“ oder „! Problem“, neben dem Stand des Sendens an Base.
- **Wann Sky abgleicht:** nur, wenn Sky gestoppt ist: beim Öffnen, bei der Rückkehr in den
  Vordergrund, nach „Stop“, nach dem Löschen und alle 60 Sekunden, solange die App offen ist; nach
  Fehlern in wachsenden Abständen bis 10 Minuten. **Start** und der Wechsel in den Hintergrund
  brechen eine Runde sofort ab. **Jetzt abgleichen** gleicht sofort ab und versucht Einträge mit
  Problem noch einmal (im Flug: „Abgleich nur, wenn Sky gestoppt ist“). Der Stand steht unter dem Namen, etwa „✓ abgeglichen vor 2 Minuten“,
  „Server nicht erreichbar“ oder „Dieses Gerät wurde abgemeldet“.
- **Löschen in Sky** löscht den Flug überall, auch im Flugbuch in Base („Noch einmal tippen:
  löscht den Flug überall, auch im Flugbuch in Base.“). Hat der Flug in Base noch eine zweite
  Aufzeichnung, bleibt er dort mit ihr; ein von Hand eingetragener Flug bleibt ohne Track.
  Verschwindet eine Datei anders (Dateien-App, Backup), ist das keine Löschung: Sky holt sie
  wieder.
- **Abmelden** in Sky (zweimal tippen) lässt alle Flüge auf dem Gerät. Danach kann sich auch ein
  anderes Konto anmelden. Eine andere Serveradresse unter „Verbindungen“ meldet Sky ebenfalls ab.
- Das Senden an Base mit Kopplung bleibt daneben, wie unter [Touren von Trail empfangen](BASE.md#touren-von-trail-empfangen) beschrieben.

### Körperdaten

Die Körperdaten eines Kontos (Geschlecht, Geburtsjahr, Größe, Radgewicht und der Verlauf des
Gewichts, für die geschätzte Energie einer Tour) gehen nur verschlüsselt an den Server. Dafür
braucht es kein neues Serverprogramm; Base und Trail müssen in der neuen Version laufen (sie holen
beim ersten Abgleich danach alles noch einmal, um die Körperdaten nicht zu übersehen).

- **Was der Server sieht:** je Konto einen Eintrag mit Versionsnummer, einer kurzen Kennung des
  Schlüssels (16 Zeichen, aus dem Schlüssel abgeleitet, sie verrät weder ihn noch das Passwort),
  einer Zufallszahl und dem verschlüsselten Inhalt; dazu wie bei jedem Eintrag, wann er zuletzt
  geändert wurde. Weder Gewicht noch Geburtsjahr noch Größe stehen dort lesbar. Die errechnete
  Energie einer Tour wird nie gespeichert und nie übertragen; jedes Gerät rechnet sie selbst.
- **Der Schlüssel** entsteht auf dem Gerät aus dem Passwort des Kontos (Argon2id, wie der
  Prüfwert fürs Entsperren, XChaCha20-Poly1305 für den Inhalt), beim Anmelden mit Passwort, beim
  Einlösen einer Einladung und beim Entsperren in Base, wenn er noch fehlt oder (Passwort am
  Server geprüft) aus einem älteren Passwort stammt. Er liegt auf dem
  Gerät beim Konto, offen wie dessen Zugang; das Passwort selbst wird nicht gespeichert. Ohne
  Konto bleiben die Körperdaten auf dem Gerät; beim ersten Anmelden gehen sie mit ins Konto, wenn
  es noch keine hat.
- **Einmal nach dem Passwort fragen:** Ein Gerät, das per Code („Gerät hinzufügen“) angemeldet
  wurde oder schon vor dieser Version angemeldet war, hat keinen Schlüssel (Base bildet ihn beim
  nächsten Entsperren); die Seite der Körperdaten fragt einmal nach dem Passwort. Geprüft wird es wie beim Entsperren (am Server,
  ohne Verbindung am Prüfwert auf dem Gerät); ein falsches Passwort ändert nichts.
- **Passwort ändern** auf einem Gerät: Es bildet den neuen Schlüssel und lädt die Körperdaten neu
  verschlüsselt hoch. Die anderen Geräte können den neuen Eintrag nicht lesen, laden nichts hoch,
  rechnen mit ihren eigenen Körperdaten weiter (auch geänderte) und fragen einmal nach dem
  Passwort. Danach werden ihre und die Daten des Servers zusammengeführt: der Gewichtsverlauf als
  Vereinigung (je Tag gilt der später geänderte Eintrag), die übrigen Angaben vom später
  geänderten Stand. Ein Gerät lädt nur hoch, wenn es in derselben Runde den Stand des Servers
  geholt hat und dort kein Eintrag oder einer mit seinem Schlüssel liegt; einen Eintrag mit einem
  anderen Schlüssel ersetzt nur ein Gerät, dessen Schlüssel eben aus einem vom Server geprüften
  Passwort entstanden ist und das seither keinen zu ihm passenden Stand gesehen hat.
- **Passwort vergessen** (`user invite <name>`, neues Passwort beim Einlösen): Die Kopie am Server
  ist mit dem alten Passwort verschlüsselt und für niemanden mehr lesbar. Ein Gerät, das die
  Daten noch hat, fragt nach dem neuen Passwort und lädt sie dann neu hoch (zusammengeführt mit
  dem, was ein anderes Gerät inzwischen neu eingetragen hat). Hat keines sie mehr, sagt die Seite
  auf einem neuen Gerät, dass die Daten am Server nicht lesbar sind, und lässt sie neu eintragen.
- **Grenzen:** Die Verschlüsselung schützt vor dem, der nur an den Ordner `data` des Servers
  kommt, nicht vor dem Betreiber eines Servers, der das Programm verändert: Beim Anmelden geht das
  Passwort an den Server (wie heute zum Prüfen), ein verändertes Programm könnte es mitlesen. Auch
  wer im Netz mitlesen kann, sieht das Passwort beim Anmelden: Der Server spricht HTTP ohne
  Verschlüsselung (kein TLS); im eigenen Netz oder über das VPN ist das der Schutz, den es gibt. Auf
  den Geräten liegen die Körperdaten und der Schlüssel unverschlüsselt in der Datenbank; wer die
  Dateien eines Geräts öffnen kann, sieht sie (wie unter [Konten in Base](#konten-in-base)). Ein
  schwaches Passwort lässt sich durch Durchprobieren finden, auch wenn jeder Versuch teuer ist. Die
  Kennung des Schlüssels zeigt, ob ein Eintrag mit demselben Passwort gemacht ist wie ein
  früherer desselben Kontos, und die Zeit des Eintrags, wann die Körperdaten zuletzt geändert
  wurden. Die Länge des verschlüsselten Inhalts zeigt ungefähr, wie viele Gewichtseinträge es
  gibt.
- **Zusatzgewicht:** Das Zusatzgewicht einer Tour (Rucksack, Taschen, Einkauf) geht als Feld
  `extra_load_g` (Gramm) unverschlüsselt mit der Tour an die anderen Geräte des Kontos, wie ihr
  Name. Es verrät nichts über den Körper. Mit einer Nachricht, einem Tourpaket oder einer
  GPX-Datei geht es nicht mit; eine übernommene Tour beginnt ohne. Die fertige Energiezahl wird
  auf jedem Gerät neu gerechnet und nie gespeichert oder abgeglichen. Bekannte Grenze: Eine App,
  die aus einem Kern von vor dem Zusatzgewicht gebaut ist (Base, Trail für iPhone oder Android)
  und eine Tour ändert, lädt sie ohne das Feld hoch; danach hat die Tour überall keins mehr. Trail
  für Android nutzt denselben Kern und trägt das Feld mit, sobald es neu gebaut ist; es kann
  bisher keine Touren ändern. Alle Geräte eines Kontos sollten deshalb auf dem neuen Stand sein,
  bevor das Zusatzgewicht benutzt wird.

### Was zu sichern ist

- **Server:** der Ordner `data` als Ganzes (siehe [Konten](#konten)). Dort liegen jetzt auch die
  IGC-Dateien, das Flugbuch und die Nachrichten.
- **Base:** der ganze Datenordner (siehe [Daten und Backup](BASE.md#daten-und-backup)),
  mit Datenbank, `media/`, `flights/`, `photos.sqlite` (was Base über die Fotoordner und die Personen weiß; die Fotos
  darin sicherst du selbst), `photo-faces/` (die Bilder der Gesichter), `books/` (Fotobücher), `calendars/`
  (Fotokalender und Geburtstage) und `reviews/` (Jahresrückblicke). Bücher, Kalender und Rückblicke liegen nie am
  Server. Ab Schema 12 öffnet eine ältere Base ihn nicht mehr.
  Mit den Nachrichten geht die Datenbank auf Schema 15, mit ihren Anhängen auf Schema 16, mit
  den Körperdaten und dem Zusatzgewicht auf Schema 17, mit dem Einordnen der Fotos auf Schema 18;
  auch danach öffnet eine ältere Base sie nicht mehr. Die Dateien der Anhänge liegen im Ordner `chat/`.
  Für Trail gilt dasselbe: Mit den Anhängen geht seine Datenbank auf Schema 16, mit den
  Körperdaten auf Schema 17 und mit dem nächsten Bau auf Schema 18, auch wenn Trail die Fotos nicht
  einordnet. Ein älteres Trail öffnet sie danach nicht mehr.
- **Sky:** Die Flüge bleiben IGC-Dateien im Ordner `flights` (Dokumente der App, in der App
  „Dateien“ sichtbar) und sind im Backup des iPhones. Der Ordner `sync` mit Konto und Stand des
  Abgleichs ist wie `transfer` absichtlich **nicht** im Backup, weil dort der Zugang des Geräts
  liegt. Das schadet nicht: Nach dem Zurückspielen eines Backups ist Sky abgemeldet, man meldet
  sich neu an, und Sky erkennt die Flüge am Inhalt wieder. Nichts wird doppelt, nichts wird am
  Server oder in Base gelöscht.

Selbsttest mit einem Testserver (nur Debug-Programme, eigene Wegwerf-Ordner, freier Port):

```sh
cargo build -p zerogrid-base -p zerogrid-server
D=$(mktemp -d); K=$(target/debug/zerogrid-server new-key)
printf 'library = "%s/lib"\ndata = "%s/data"\nupload_key = "%s"\nlisten = "127.0.0.1:18773"\n' "$D" "$D" "$K" > "$D/server.toml"
target/debug/zerogrid-server --config "$D/server.toml" &
C=$(target/debug/zerogrid-server --config "$D/server.toml" user add alex --display Alex | head -1)
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" \
  OUTDOOR_SELFTEST_SYNC=127.0.0.1:18773 OUTDOOR_SELFTEST_SYNC_CODE="$C" target/debug/zerogrid-base
kill %1
```

## Auf den Server veröffentlichen

**Einstellungen → Verbindungen → Server**: Adresse des Servers (z. B.
`http://10.8.0.1:8770` oder kurz `10.8.0.1:8770`) und den Schlüssel aus der Konfiguration
(`upload_key`) eintragen, dann **Verbindung prüfen**. Das speichert beides und fragt den Server;
die Statuszeile der Karte sagt „● verbunden · … frei“, „○ nicht verbunden“ (keine Adresse), „Server nicht erreichbar“, „Unter dieser Adresse
antwortet kein ZeroGrid-Server“ oder „Schlüssel falsch“. Base speichert den Schlüssel im
Klartext in seiner Datenbank und zeigt ihn danach nicht mehr: Das Feld bleibt leer mit dem
Hinweis „gespeichert“. Ein leeres Feld behält den gespeicherten Schlüssel, ein neuer ersetzt ihn.
Die Adresse gilt nur fürs Veröffentlichen; sie hat nichts mit dem Katalog von Base zu tun.

Ist eine Adresse eingetragen, trägt unter **Karten → Meine Karten** jede installierte Region eine
Marke, was der Server von ihr hat; die Aktion dazu steht in der Leiste, wenn die Region gewählt ist:

| Marke | Aktion in der Leiste |
|---|---|
| nur hier | **Veröffentlichen** |
| auf dem Server | **Vom Server entfernen** unter „⋯“ (fragt nach; die Region in Base bleibt) |
| Server hat ältere Version | **Auf Server aktualisieren** |
| Server hat neuere Version | **Veröffentlichen** (fragt „Auf dem Server liegt eine neuere Version. Ersetzen?“) |
| (Zeile) Wird hochgeladen … 43 % | **Abbrechen** in der Zeile |
| (Zeile) Server prüft … | – |
| (Zeile) Wartet … | **Abbrechen** in der Zeile |

Eine Region zeigt nur eine Marke; „neuere Version verfügbar“ (im Katalog) und „ausgeblendet“
gehen vor, die Aktion für den Server steht trotzdem in der Leiste oder unter „⋯“.

Der Upload läuft im Hintergrund; es läuft immer einer, weitere warten. Nach Abbruch,
Netzverlust oder Neustart von Base setzt das nächste „Veröffentlichen“ dort fort, wo der Server
steht. Solange eine Region hochgeladen wird oder wartet, bietet die Leiste nur „Anzeigen“ und
„Ausblenden“; „Neu bauen“, „Aktualisieren“ und „Löschen“ fehlen; umgekehrt lässt sich eine Region, die gerade gebaut
oder geladen wird, nicht veröffentlichen. Fehler stehen in der Leiste der Region (die Zeile trägt „Fehler“), z. B. „Auf dem
Server ist nicht genug Platz“. Ist der Server nicht erreichbar oder der Schlüssel falsch, sind
die Aktionen für den Server ausgegraut; die Maus darauf nennt den Grund. Regionen ohne Dateien lassen sich nicht
veröffentlichen, ausgeblendete schon. Regionen, die nur noch auf dem Server liegen (in Base
gelöscht), stehen unter **Nur auf dem Server**; gewählt bietet die Leiste „Vom Server entfernen“.

Zum Ausprobieren auf einem Rechner, mit Wegwerf-Ordnern:

```sh
cargo build -p zerogrid-server
L=$(mktemp -d); K=$(target/debug/zerogrid-server new-key)
printf 'library = "%s"\nupload_key = "%s"\nlisten = "127.0.0.1:8770"\n' "$L" "$K" > "$L/server.toml"
target/debug/zerogrid-server --config "$L/server.toml" &
echo "$K"   # in Base als Schlüssel eintragen, Adresse 127.0.0.1:8770
```

(`target/` steht für den Zielordner von Cargo, siehe `cargo metadata`.)

## Anfragen mit `curl`

Mit `U=http://127.0.0.1:8770` und `KEY=<der Schlüssel aus der Konfiguration>`.

Lesen, ohne Schlüssel:

```bash
curl $U/api/v1/status        # {"accounts":true,"api":1,"attachments":true,"free_bytes":…,"live":true,"messages":true,"server":"0.1.0","sync":true}
curl $U/catalog.json
curl -O $U/packages/<id>/<version>/<datei>
curl -r 100- -o rest.bin $U/packages/<id>/<version>/<datei>   # ab Byte 100
```

Geliefert werden nur `manifest.json` und die Dateien, die das Manifest nennt. `Range:
bytes=<n>-` gibt `206` ab `n`; liegt `n` hinter dem Ende, kommt `416`. Andere Range-Formen
werden mit der ganzen Datei beantwortet.

Schreiben, nur mit Schlüssel (ohne: `401 unauthorized`):

```bash
H="Authorization: Bearer $KEY"
# 1. Upload beginnen oder fortsetzen; das Manifest Byte für Byte, so wie es in der Region liegt
curl -X POST -H "$H" $U/api/v1/uploads --data-binary @manifest.json
# 2. Jede Datei ab dem Stand "received" (am Anfang 0) anhängen
curl -X PUT -H "$H" "$U/api/v1/uploads/<id>/<version>/<datei>?offset=0" --data-binary @<datei>
# 3. Prüfen und veröffentlichen
curl -X POST -H "$H" $U/api/v1/uploads/<id>/<version>/commit
# Upload abbrechen / Region aus dem Katalog nehmen
curl -X DELETE -H "$H" $U/api/v1/uploads/<id>/<version>
curl -X DELETE -H "$H" $U/api/v1/packages/<id>
```

Die Antworten:

| Anfrage | Antwort |
|---|---|
| `POST /api/v1/uploads` | `200` mit `{"id","version","files":[{"name","received"}]}` – je Datei, wie viele Bytes schon da sind; so setzt ein unterbrochener Upload fort. `400 invalid_manifest` (mit `reason`, auch für eine Datei der Größe 0), `409 already_published`, `507 no_space` (mit `needed_bytes`, `free_bytes`), `413 too_large` (Manifest über 1 MB) |
| `PUT …/<datei>?offset=<n>` | `200 {"received":…}`. `n` muss gleich der Zahl der schon vorhandenen Bytes sein, sonst `409 wrong_offset` mit der richtigen Zahl in `received`. Mehr Bytes, als das Manifest nennt: `413 too_large`. Läuft für dieselbe Datei noch ein `PUT`: `409 upload_busy`. Kommt 60 Sekunden lang kein Byte: `408 timeout`. Unbekannter Upload oder Datei: `404 unknown_upload` / `unknown_file`. Bis dahin geschriebene Bytes bleiben |
| `POST …/commit` | Der Server prüft Größe und SHA-256 jeder Datei. `200 {"published":true}`, die Version liegt dann unter `packages/` und im Katalog. Stimmt eine Datei nicht: `422 files_rejected` mit den Namen; die Dateien werden gelöscht, der Upload bleibt offen. Bei großen Paketen dauert das Prüfen spürbar |
| `DELETE …/uploads/<id>/<version>` | `204`; `404 unknown_upload` |
| `DELETE …/packages/<id>` | `204`: Die Region verschwindet aus dem Katalog, ihre Dateien bleiben `keep_old_hours` lang abrufbar. `404 unknown_package` |

Pro `id` steht genau eine Version im Katalog; eine neuere ersetzt die alte, die noch
`keep_old_hours` lang abrufbar bleibt. Ein Upload derselben Version, die schon veröffentlicht
ist, wird mit `409 already_published` abgelehnt. Liegt die Version noch als ersetzte oder
entfernte Kopie auf dem Server, gilt: bei gleichem Manifest erscheint sie wieder im Katalog
(Antwort trotzdem `409`, mit `"same_manifest": true`); bei anderem Manifest bleibt es bei `409`
mit `"same_manifest": false`, bis die Kopie nach `keep_old_hours` gelöscht ist.

**Bekannte Grenzen:** kein TLS, Lesen ohne Anmeldung, kein Schreib-Zeitlimit für Leser, die
nichts mehr abnehmen; höchstens 64 gleichzeitige Verbindungen, Kopfzeilen bis 16 KB, ein
Anfragekopf muss binnen 30 Sekunden eintreffen. Genau deshalb nur im privaten Netz.
