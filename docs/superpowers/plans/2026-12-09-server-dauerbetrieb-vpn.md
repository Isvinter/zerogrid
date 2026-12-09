# Server im Dauerbetrieb und VPN: Plan

**Ziel:** Der ZeroGrid-Server läuft dauerhaft auf dem eigenen Rechner zu Hause und ist von
unterwegs über ein eigenes WireGuard erreichbar; die Vorlagen und die Anleitung dazu stehen im
Repository.

**Entwurf:** `docs/superpowers/specs/2026-12-09-server-dauerbetrieb-vpn-design.md`

**Ausführung:** Claude arbeitet die Schritte selbst per SSH ab (keine Unteragenten: Die Schritte
bauen aufeinander auf und laufen auf einem entfernten Rechner). Nach jedem Schritt steht die
Prüfung; was nicht besteht, wird behoben, bevor es weitergeht.

## Regeln für alle Schritte

- Adressen und Namen im Repository sind Beispiele (`192.0.2.45`, `zuhause.example.org`,
  `10.8.0.0/24`). Schlüssel, Token, `upload_key`, der echte Name und die echte Adresse stehen
  nur auf den Geräten. Vor jedem Commit: `git diff --cached` nach echten Werten durchsehen.
- Jede Vorlage wird erst auf dem Rechner erprobt und dann, mit Beispielwerten, ins Repository
  übernommen; nie umgekehrt aus dem Kopf.
- Vor jeder Änderung einer vorhandenen Datei auf dem Rechner: Kopie mit Endung `.orig` daneben.
- Nichts, was den SSH-Zugang kappen kann, ohne Rücknahme nach Zeit.
- Die leere Datei `zerogrid-server` im Wurzelordner des Repositorys gehört dem Nutzer und
  bleibt unberührt.

## Gefundener Stand des Rechners (2026-12-09)

Debian 13.8, Kernel 6.12, i5-7200U, 8 GB, 213 GB frei. Netz über einen USB-LAN-Adapter (nicht
WLAN), Adresse per DHCP (`ifupdown` mit `dhcpcd`). Installiert: `nftables` (Dienst nicht
aktiv), `systemd-timesyncd` (Uhr gestellt), `iw`. Es fehlen: `wireguard-tools`, `qrencode`,
`curl`, `rsync`, `unattended-upgrades`. `logind` steht auf den Vorgaben (Deckel zu = Ruhe).
Akku bei 49 %, lädt nicht weiter (Ladegrenze). `sudo` verlangt ein Passwort.

## Schritte

### 1 Zugang und Pakete

- [ ] `sudo` für die Dauer der Einrichtung (Entscheidung des Nutzers, siehe Übergabe im Chat).
- [ ] `apt update`, dann `wireguard-tools qrencode curl rsync unattended-upgrades`.
- **Prüfung:** `wg --version`, `qrencode -V`, `curl -V`, `rsync --version` antworten.

### 2 Dauerbetrieb

- [ ] `/etc/systemd/logind.conf.d/zerogrid.conf`: `HandleLidSwitch=ignore`,
  `HandleLidSwitchExternalPower=ignore`, `HandleLidSwitchDocked=ignore`, `IdleAction=ignore`.
- [ ] `systemctl mask sleep.target suspend.target hibernate.target hybrid-sleep.target`.
- [ ] `systemctl enable systemd-time-wait-sync`.
- [ ] `unattended-upgrades` einschalten (nur Sicherheitsupdates, die Vorgabe von Debian), kein
  selbsttätiger Neustart.
- [ ] Bildschirm aus bei zugeklapptem Deckel prüfen (`consoleblank`), nur falls er an bleibt.
- **Prüfung:** Deckel zu, fünf Minuten warten, SSH antwortet; `systemctl status sleep.target`
  ist „masked“.

### 3 Server und Umzug

- [ ] Auf dem Entwicklungsrechner: `cargo build --release -p zerogrid-server --target
  x86_64-unknown-linux-musl` aus `main`; `file` zeigt „static-pie linked“.
- [ ] Sicherung: `tar` von `~/zerogrid-server` nach `~/zerogrid-server-sicherung-<Datum>.tar`
  (der alte Server läuft nicht; vorher prüfen, dass Port 8770 hier frei ist).
- [ ] Auf dem Rechner nach README: Benutzer `zerogrid`, Programm, `/etc/zerogrid/server.toml`
  (bisheriger `upload_key`; `listen` und `public_url` mit der Heimnetz-Adresse;
  `library = /var/lib/zerogrid`, `data = /var/lib/zerogrid/data`), Unit.
- [ ] `data` und den Inhalt der Bibliothek (`lib`: `packages`, `uploads`) mit `rsync`
  übertragen, Besitzer `zerogrid:zerogrid`. Dateizahl und Größe von Quelle und Ziel vergleichen.
- [ ] Die Unit bekommt `RestartSec=5` wie in der Vorlage; startet sie vor der Adresse des
  USB-Adapters, hilft der Neustart nach Fehler. Reicht das nicht (Prüfung nach einem Neustart),
  kommt ein Drop-in mit `After=`/`BindsTo=` auf das Gerät dazu und wandert in die Vorlage.
- [ ] `systemctl enable --now zerogrid-server`.
- **Prüfung:** Vom Entwicklungsrechner den Katalog abrufen (derselbe Aufruf wie in den Tests
  des Servers); `zerogrid-server user list` zeigt das bisherige Konto; `journalctl -u
  zerogrid-server` ohne Fehler; nach `reboot` läuft der Dienst von selbst.
- **Prüfung mit dem Nutzer, bevor alle Geräte umgestellt werden:** In Base die Server-Adresse
  auf die neue stellen: Base bleibt angemeldet und gleicht ab. Erst dann Trail und Sky.
  Verliert Base die Anmeldung: anhalten, alte Adresse zurück, Ursache klären.

### 4 WireGuard

- [ ] `/etc/wireguard/wg0.conf` (Modus 0600): `Address = 10.8.0.1/24`, `ListenPort = 51820`,
  eigener Schlüssel; keine Weiterleitung, kein `PostUp`.
- [ ] Skript `zerogrid-vpn-peer` (wird Vorlage im Repository): `add <name>` erzeugt ein
  Schlüsselpaar und einen geteilten Zusatzschlüssel, vergibt die nächste freie Adresse, trägt
  den Abschnitt in `wg0.conf` ein (mit dem Namen als Kommentar), legt
  `/etc/wireguard/peers/<name>.conf` an (Modus 0600; `AllowedIPs = <Heimnetz-Adresse>/32`,
  `Endpoint = <Name>:51820`, `PersistentKeepalive = 25`, kein `DNS`) und lädt die Schnittstelle
  nach (`wg syncconf`); `show <name>` zeigt den QR-Code im Terminal; `remove <name>` nimmt den
  Abschnitt und die Datei weg; `list`.
- [ ] `systemctl enable --now wg-quick@wg0`.
- **Prüfung:** `wg show` zeigt die Schnittstelle; ein Zugang für den Entwicklungsrechner
  (`wg-quick up` mit `Endpoint` vorerst auf die Heimnetz-Adresse) erreicht den Katalog durch den
  Tunnel (`ip route get` zeigt `wg`), ein anderer Rechner des Heimnetzes ist durch den Tunnel
  nicht erreichbar. Danach `wg-quick down`.

### 5 Firewall

- [ ] `/etc/nftables.conf`: `policy drop` für `input`; erlaubt: `lo`, bestehende Verbindungen,
  ICMP und ICMPv6 (Nachbarsuche), DHCP-Antworten, SSH aus dem Heimnetz, TCP 8770 aus dem
  Heimnetz und von `wg0`, UDP 51820 von überall. `forward` verwirft alles, `output` erlaubt.
- [ ] Einspielen mit Rücknahme: `systemd-run --on-active=4min` lädt den alten Stand
  (`nft flush ruleset`) wieder; `nft -f` der neuen Regeln; neue SSH-Sitzung öffnen; klappt sie,
  den Timer stoppen und `systemctl enable nftables`.
- **Prüfung:** neue SSH-Sitzung; Katalog aus dem Heimnetz; von außen (nach Schritt 7) nur UDP
  51820; nach `reboot` gelten die Regeln.

### 6 Fester Name

- [ ] Nutzer: Konto bei deSEC, Name `…​.dedyn.io`, Token; Token nach
  `/etc/zerogrid/ddns.env` (Modus 0600, root).
- [ ] `zerogrid-ddns.service` + `.timer` (alle 5 min, und 1 min nach dem Start): fragt die
  eigene IPv4-Adresse ab (`https://checkipv4.dedyn.io/`), merkt sie sich unter `/run`, und
  meldet sie nur bei Änderung an `https://update.dedyn.io/` (höchstens einmal am Tag ohne
  Änderung).
- **Prüfung:** `dig +short <Name>` (bzw. `getent hosts`) gleich der abgefragten Adresse;
  zweiter Lauf meldet nichts.

### 7 Von außen

- [ ] Nutzer: im Router UDP 51820 auf den Rechner freigeben.
- [ ] `zerogrid-vpn-peer add iphone`, QR-Code scannen; in der WireGuard-App „Bei Bedarf“ für
  Mobilfunk und WLAN, Ausnahme: das heimische WLAN.
- **Prüfung (Nutzer, WLAN aus):** `wg show` zeigt einen frischen Handshake; Trail lädt Katalog
  und ein kleines Paket; Trail und Base gleichen eine Tour ab; Sky lädt den Katalog; zurück im
  WLAN schaltet das VPN ab, alles geht weiter.
- Scheitert HTTP durch den Tunnel an iOS (App Transport Security, Erlaubnis für das lokale
  Netz): Befund festhalten, anhalten; die Korrektur in den Apps ist ein eigener kleiner Schritt
  mit Mac-Build.

### 8 Sicherung

- [ ] `zerogrid-backup.service` + `.timer` (täglich 03:30, `Persistent=true`): Server stoppen,
  `tar` von `/var/lib/zerogrid/data` nach `/var/backups/zerogrid/data-<Datum>.tar` (Modus 0600),
  Server starten (auch wenn `tar` scheitert: `ExecStopPost`), Archive älter als sieben Tage
  löschen.
- **Prüfung:** einmal von Hand starten: Archiv da, `tar -tf` listet die Datenbank, der Server
  läuft wieder.

### 9 Repository

- [ ] `apps/server/deploy/` mit den erprobten Dateien in Beispielwerten: `wg0.conf.example`,
  `zerogrid-vpn-peer`, `nftables.conf.example`, `zerogrid-ddns.{service,timer,sh}`,
  `zerogrid-backup.{service,timer,sh}`, `logind-zerogrid.conf`.
- [ ] `shellcheck` über die Skripte (wenn vorhanden), `bash -n` in jedem Fall.
- [ ] README: Abschnitt „Dauerbetrieb zu Hause mit VPN“ (Reihenfolge, Router, DynDNS, Zugang
  anlegen und sperren, Sicherung zurückspielen); die Stelle mit `10.8.0.1:8770` als Beispiel
  für die Server-Adresse an die „eine Adresse“ anpassen.
- [ ] PLAN.md: Stand. Ergebnis der Prüfung: `docs/superpowers/plans/2026-12-09-ergebnis-server-vpn.md`.
- [ ] `sudo` wieder wie vorher (Nutzer), festhalten.
- [ ] Commit, dann anhalten: zeigen und nach PR, Merge und Push fragen.

## Was bewusst offen bleibt

Sicherung außer Haus; Zugänge für weitere Personen; IPv6 für den Tunnel; eine Anzeige in den
Apps, ob der Server erreichbar ist.
