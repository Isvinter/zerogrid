# Server im Dauerbetrieb und Zugang von unterwegs (VPN)

Stand: 2026-12-09 · vom Nutzer freigegeben und umgesetzt; Abweichungen stehen am Ende

Adressen und Namen in diesem Dokument sind Beispiele (`192.0.2.45` für den Rechner im
Heimnetz, `zuhause.example.org` für den festen Namen). Die echten Werte, alle Schlüssel und
Zugangsdaten stehen nur auf den Geräten, nie im Repository.

## Worum es geht

Der ZeroGrid-Server lief bisher als Testserver auf dem Entwicklungsrechner und nur, wenn der
eingeschaltet war. Er zieht auf einen eigenen kleinen Rechner zu Hause um (Debian 13, feste
Adresse im WLAN), läuft dort dauerhaft, und Trail, Sky und Base erreichen ihn auch von
unterwegs. Vorerst nutzt ihn eine Person; später kommen weitere dazu.

Damit werden auch die Prüfungen möglich, die seit dem Server- und dem Konten-Meilenstein offen
sind: Karten laden und Touren abgleichen über Mobilfunk.

## Ziele

- Der Server läuft als Dienst, startet nach einem Neustart von selbst und bleibt bei
  zugeklapptem Deckel an.
- Von unterwegs ist er über ein eigenes VPN erreichbar, ohne fremdes Konto und ohne
  Vermittler.
- In den Apps steht eine einzige Adresse, die zu Hause und unterwegs gilt.
- Das iPhone schaltet das VPN selbst: im heimischen WLAN aus, sonst an.
- Konto und abgeglichene Daten ziehen mit um; kein Gerät muss sich neu anmelden.
- Der Datenordner wird täglich gesichert.

## Nicht Teil davon

- TLS oder ein Server, der offen im Internet steht.
- Zugänge für weitere Personen (der Weg dorthin ist vorbereitet: ein Zugang je Gerät,
  einzeln sperrbar).
- Änderungen an den Apps oder am Server-Programm, solange die Prüfung keinen Fehler zeigt.
- Sicherung auf einen zweiten Rechner oder außer Haus (später).

## Was nicht passieren darf

- Ein Schlüssel, ein Zugangscode, der echte Name oder die echte Adresse gelangt ins
  Repository.
- Der Server startet mit leerem Datenordner unter der Adresse, die die Geräte kennen.
- Über das VPN ist mehr vom Heimnetz erreichbar als der ZeroGrid-Server.
- Die Einrichtung sperrt den SSH-Zugang zum Rechner aus.

## Wege, die zur Wahl standen

1. **Eigenes WireGuard auf dem Rechner, ein freigegebener UDP-Port im Router, fester Name über
   DynDNS.** Alles in eigener Hand; einmalig mehr Einrichtung. **Gewählt** (Nutzer,
   2026-12-09): Der Anschluss (Glasfaser mit eigener öffentlicher IPv4-Adresse) gibt es her.
2. **Tailscale.** In Minuten eingerichtet, braucht aber ein Konto bei einem fremden Dienst, der
   die Verbindungen vermittelt und die Mitglieder verwaltet; jede weitere Person ebenso.
3. Verworfen: der Server offen im Internet mit TLS (er ist bewusst ohne TLS gebaut, Zugang nur
   über VPN ist entschieden); ein eigener Vermittler (bräuchte einen öffentlichen Rechner).

## Aufbau

```
iPhone / Laptop unterwegs
   │  WireGuard (UDP 51820) an zuhause.example.org
   ▼
Router ── Portfreigabe UDP 51820 ──► Rechner zu Hause (192.0.2.45)
                                       ├─ wg0: 10.8.0.1/24
                                       ├─ zerogrid-server lauscht auf 192.0.2.45:8770
                                       └─ Firewall: nur SSH (Heimnetz), 8770 (Heimnetz + VPN), 51820/udp
Geräte im heimischen WLAN ───────────► 192.0.2.45:8770 direkt, ohne VPN
```

**Eine Adresse.** Der Server lauscht auf der Heimnetz-Adresse des Rechners. Die VPN-Zugänge
leiten genau diese eine Adresse durch den Tunnel (`AllowedIPs = 192.0.2.45/32`). Zu Hause geht
dieselbe Adresse direkt. Der Rechner leitet nichts weiter (`ip_forward` bleibt aus): Über das
VPN erreicht man ihn, nicht das Heimnetz dahinter.

**VPN nach Bedarf.** In der WireGuard-App des iPhones: „Bei Bedarf aktivieren“ für Mobilfunk
und WLAN, mit dem heimischen WLAN als Ausnahme. Das lässt sich nicht im QR-Code mitgeben und
wird einmal von Hand gesetzt. Ohne die Ausnahme liefe zu Hause der Verkehr über die öffentliche
Adresse zurück ins eigene Netz, was nicht jeder Router kann.

**Zugänge.** Ein Schlüsselpaar je Gerät, erzeugt auf dem Rechner, als QR-Code im Terminal
gezeigt (iPhone) oder als Datei (Laptop). Die Dateien bleiben dort nur für root lesbar, damit
ein Zugang erneut gezeigt werden kann; gesperrt wird ein Gerät, indem sein Eintrag entfällt.
Zuerst: iPhone und Entwicklungsrechner/Mac nach Bedarf.

**Fester Name.** Ein DynDNS-Name bei deSEC (gemeinnützig, kostenlos); ein Timer auf dem Rechner
meldet alle paar Minuten die öffentliche IPv4-Adresse. Das Zugangstoken liegt in einer Datei,
die nur root liest. Nur IPv4: Das genügt, auch aus Mobilfunknetzen.

**Server.** Wie im README beschrieben: Benutzer `zerogrid`, Programm unter `/usr/local/bin`,
`/etc/zerogrid/server.toml`, Daten unter `/var/lib/zerogrid`. Das Programm wird auf dem
Entwicklungsrechner statisch gebaut (musl) und kopiert. `listen` ist die Heimnetz-Adresse,
`public_url` dieselbe, damit Einladungen die richtige Adresse tragen.

**Dauerbetrieb.** Zuklappen des Deckels und Leerlauf lösen keinen Ruhezustand aus; der
Stromsparmodus des WLANs ist aus; Sicherheitsupdates spielt Debian selbst ein
(`unattended-upgrades`); die Uhr wird vor dem Start des Servers gestellt
(`systemd-time-wait-sync`).

**Firewall** (nftables): eingehend erlaubt sind SSH aus dem Heimnetz, Port 8770 aus dem Heimnetz
und aus dem VPN, UDP 51820 von überall, dazu Antworten und ICMP; alles andere wird verworfen.
Eingespielt wird sie mit einer Rücknahme nach Zeit: Bestätigt niemand innerhalb weniger Minuten
über eine neue SSH-Sitzung, gilt wieder der alte Stand.

**Sicherung.** Täglich nachts hält ein Timer den Server kurz an, kopiert `data` als Archiv
nach `/var/backups/zerogrid` und startet ihn wieder; sieben Tage bleiben liegen. Die
Kartenbibliothek wird nicht gesichert (sie lässt sich aus Base neu veröffentlichen).

## Umzug

1. Sicherung von `~/zerogrid-server` auf dem Entwicklungsrechner (bleibt dort liegen).
2. Der alte Server ist gestoppt und bleibt es.
3. `data` und die Bibliothek auf den neuen Rechner kopieren, Besitzer `zerogrid`; `server.toml`
   mit dem bisherigen `upload_key`, neuem `listen` und `public_url`.
4. Dienst starten, Katalog und Anmeldung von einem Gerät im Heimnetz prüfen.
5. In Trail, Sky und Base die Server-Adresse umstellen. Die Geräte bleiben angemeldet, weil
   die Konten am Datenordner hängen, nicht an der Adresse. (Zeigt die Prüfung, dass eine App
   beim Wechsel der Adresse doch ihre Anmeldung verliert, wird angehalten und entschieden.)

## Prüfung

Auf dem Rechner: Dienst läuft nach einem Neustart; Deckel zu, Dienst läuft weiter; der Name
zeigt auf die aktuelle Adresse; die Firewall lässt von außen nur UDP 51820 durch.

Am iPhone, WLAN aus (Mobilfunk): VPN schaltet sich ein; Trail lädt den Katalog und ein kleines
Kartenpaket; Trail und Base gleichen eine Tour ab; Sky lädt den Katalog. Zurück im heimischen
WLAN: VPN schaltet sich aus, alles geht weiter. Das sind zugleich die offenen Punkte aus
`2026-12-03-uebergabe-server-mac.md` (Schritt 7) und aus dem Touren-Abgleich (Prüfungen 6 und 7).

Ein Gerät in einem fremden WLAN, das zufällig denselben Adressbereich nutzt wie das Heimnetz:
Die eine Adresse geht trotzdem durch den Tunnel (wird geprüft, wenn sich die Gelegenheit ergibt).

## Was im Repository landet

- `apps/server/deploy/`: Vorlagen mit Beispielwerten (WireGuard für Server und Gerät,
  nftables-Regeln, Timer für den Namen und für die Sicherung, die Einstellungen für den
  Dauerbetrieb) und ein kleines Skript, das einen Gerätezugang anlegt und als QR-Code zeigt.
- README: Abschnitt „Dauerbetrieb zu Hause mit VPN“ mit den Schritten in Reihenfolge, auch
  denen im Router und beim DynDNS-Anbieter.
- PLAN.md: Stand.
- Das Ergebnis der Prüfung als eigene Datei unter `docs/superpowers/plans/`.

## Wer was tut

- **Claude per SSH:** alles auf dem Rechner (Pakete, Dienst, WireGuard, Firewall, Timer,
  Umzug der Daten), jeder Eingriff mit `sudo` einzeln bestätigt.
- **Nutzer:** SSH-Zugang für den Entwicklungsrechner einrichten; Konto und Name bei deSEC
  anlegen und das Token auf dem Rechner hinterlegen; Portfreigabe UDP 51820 im Router; QR-Code
  am iPhone scannen und „Bei Bedarf“ setzen; Adressen in den Apps umstellen; die Prüfung am
  iPhone.

## Festlegungen dieses Entwurfs (Claude), zum Gegenlesen

1. Die Apps nutzen die Heimnetz-Adresse des Rechners, nicht eine VPN-Adresse wie `10.8.0.1`.
2. Über das VPN ist nur der Rechner selbst erreichbar.
3. deSEC als DynDNS-Anbieter; der Rechner meldet sich selbst, nicht der Router.
4. Die Schlüssel der Geräte entstehen auf dem Rechner und bleiben dort liegen.
5. Tägliche Sicherung von `data` auf demselben Rechner, sieben Tage; der Server steht dafür
   nachts kurz.
6. Der alte Datenordner auf dem Entwicklungsrechner bleibt als Sicherung liegen, bis der
   Nutzer ihn löscht.
7. Port 51820/UDP für WireGuard, Netz `10.8.0.0/24`.

## Beim Umsetzen geändert (2026-12-09)

- **DynDNS bei dynv6 statt deSEC:** deSEC nahm keine neuen Namen unter `dedyn.io` an. Die
  öffentliche Adresse fragt das Skript weiter bei `checkipv4.dedyn.io` ab.
- **Der Rechner hängt am Kabel** (USB-LAN), nicht im WLAN; der Punkt „Stromsparmodus des WLANs“
  entfällt.
- **Die Annahme zum Umzug war falsch:** Ein Konto hängt in jeder App an der Adresse, unter der
  es angemeldet wurde (der Zugang geht nur an diese Adresse). Nach dem Wechsel der Adresse
  blieb jede App scheinbar angemeldet, glich aber nicht ab. Jedes Gerät musste sich einmal neu
  anmelden; Touren und Stand blieben. Der Weg steht im README („Der Server zieht um“). Ein
  eigener Schritt „Server ist umgezogen“ in den Apps wäre eine spätere Verbesserung.
