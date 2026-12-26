# Sprachanrufe zwischen Nutzern

Stand: 2026-12-21 · baut auf `2026-12-11-nachrichten-teilen-design.md` und
`2026-12-15-nachrichten-weckruf-design.md` auf.

## Worum es geht

Das Ökosystem ersetzt im Alltag schon WhatsApp für Text, Bilder, Touren und Live-Standort. Es
fehlen Anrufe. Der Nutzer will **Sprachanrufe zu zweit** in den Nachrichten von Trail und später
Base, wie bei WhatsApp, im eigenen System. Das deckt nach seiner Einschätzung über 90 % der Fälle.
Privatsphäre und Unabhängigkeit sind Gründe für das ganze Projekt.

Die Hauptperson am anderen Ende, die Frau des Nutzers, hat ein Android-Handy. Trail für Android ist
im Bau, aber Gerätetests brauchen ihr Handy, das selten und kurz verfügbar ist. Deshalb sollen
Server, gemeinsamer Kern und das iPhone jetzt fertig werden, und zwar so, dass Android später
nur noch Ton, Anruf-Oberfläche und Klingeln ergänzen muss. Base gehört ins fertige System (der
Nutzer telefoniert dann auch vom Rechner aus), hat aber keine Priorität.

## Ziele

- Ein Konto ruft ein anderes Konto des Servers an, aus der Unterhaltung heraus.
- Das iPhone klingelt mit der Anruf-Oberfläche von iOS, auch gesperrt und mit weggewischter App.
- Klare Sprache auch über Mobilfunk; ein Wechsel zwischen WLAN und Mobilfunk bricht das Gespräch
  nicht ab.
- Anrufe hinterlassen ruhige Zeilen in der Unterhaltung.
- Der Ablauf eines Anrufs (Klingeln, Annehmen, Auflegen, besetzt, Zeitüberschreitung) liegt im
  Server und im Rust-Kern, damit Android und Base ihn nicht neu bauen.

## Nicht-Ziele

- Video, Gruppenanrufe, Weiterleiten, Halten, Mailbox.
- Anrufe in Sky.
- Android und Base in den ersten Meilensteinen (sie folgen, siehe Meilensteine).
- Anrufe zu Telefonnummern oder zu Nutzern eines anderen Servers.

## Was auf keinen Fall passieren darf

- Ton läuft unverschlüsselt oder an einen Dritten. Apple erfährt mehr als „ein Anruf-Weckruf kam“:
  kein Name, kein Konto, kein Gespräch.
- Anrufe landen in der Anrufliste von iOS und damit in iCloud (Entscheidung des Nutzers
  2026-12-21: abschalten).
- Das Relay ist aus dem Internet ohne VPN erreichbar oder lässt sich ohne Konto benutzen.
- Ein Fehler bei Anrufen stört Nachrichten, Abgleich oder Touren.
- Ein abgemeldetes Gerät klingelt weiter.
- iOS entzieht Trail die Anruf-Weckrufe, weil ein Weckruf ohne angezeigten Anruf ankam (Apples
  Regel, siehe unten).

## Was wir wissen

- Der Server läuft auf dem Surface (i5-7200U, 4 Threads, 7,7 GB RAM, Last fast null), Glasfaser
  500/100 Mbit/s. Ein Sprachanruf braucht etwa 50 kbit/s je Richtung; selbst über das Relay ist das
  für den Server unbedeutend.
- Das VPN leitet nur die LAN-Adresse des Servers. Zwei Geräte im Mobilfunk erreichen sich nicht
  direkt, nur über den Server. Im Heim-WLAN ist das VPN des iPhones aus; dort ist die LAN-Adresse
  direkt erreichbar. Das Handy der Frau hat das VPN immer an.
- WireGuard behält beim Wechsel zwischen Mobilfunknetzen die innere Adresse. Beim Verlassen des
  Heim-WLANs ändert sich die Adresse des iPhones aber (VPN geht an).
- Der Weckruf-Spike (2026-12-15) zeigte: Im Mobilfunk war der Tunnel bei einem Weckruf nach
  0,1–0,2 s da; einmal brauchte es einen zweiten Versuch nach 5 s.
- Apple: Ein Weckruf der Art „VoIP“ (PushKit) muss **sofort** einen Anruf bei CallKit melden, sonst
  beendet iOS die App und stellt nach Wiederholung keine solchen Weckrufe mehr zu. Derselbe
  `.p8`-Schlüssel wie für den Nachrichten-Weckruf gilt, mit dem Thema `<Bundle-ID>.voip`.
- WebRTC verschlüsselt Ton immer zwischen den beiden Geräten (DTLS-SRTP), auch über ein Relay.
- Base läuft unter Linux in WebKitGTK 2.52. Die Bibliothek kennt `RTCPeerConnection`, WebRTC ist
  in WebKitGTK aber normalerweise abgeschaltet und hängt vom Bau der Distribution ab. Ungeprüft.

## Was der Versuch gezeigt hat (2026-12-21/22, echtes iPhone + Simulator, Branch `spike/anrufe`)

Alle elf Prüfungen bestanden; Einzelheiten in `spikes/anrufe/ANLEITUNG.md` auf dem Versuchs-Branch.

- **Relay:** coturn 4.6.1 leitet mit `allowed-peer-ip` an die eigene private Adresse weiter; alles
  andere ist mit `denied-peer-ip` gesperrt. Zeitbegrenzte Zugangsdaten (HMAC-SHA1) funktionieren,
  ein falsches Passwort wird abgewiesen. Die Paketgröße im Tunnel machte keine Probleme.
- **Klang im Mobilfunk:** 20 min 30 s ohne Aussetzer, RTT 40–60 ms (zuletzt bis 89), Jitter 2–10 ms,
  kein Paket von rund 60 700 verloren.
- **Netzwechsel** WLAN → Mobilfunk: etwa 3,6 s ohne Ton, dann weiter. Die Grenze von 20 s bleibt.
- **Weckruf:** vom Senden bis zum iPhone 0,5 bis 3,9 s, auch nach 62 min Sperre und mit weggewischter
  App. CallKit war 0,04–0,17 s nach dem Eintreffen gemeldet, der Anrufer nach höchstens etwa 1 s
  bekannt. Die Grenze von 8 s bleibt. Ein Weckruf ohne Anruf schadete den folgenden nicht.
- **Verbindungsaufbau** nach dem Annehmen: 0,45–0,8 s. Die im Protokoll genannten etwa 2 s bis zum
  ersten Ton sind eine obere Grenze, denn der Versuch sah nur alle 2 s nach. Einmal waren es 6 s,
  Ursache offen; Meilenstein 2 misst genauer.
- Besetzt, Ablehnen, Bluetooth, Lautsprecher, Stumm: in Ordnung. Die Anrufliste von iOS blieb leer.
- Der Simulator taugt als zweites Gerät. Auf dem Mac des Nutzers hat er kein Fenster; Tests brauchen
  dort eine Fernbedienung über Darwin-Benachrichtigungen (`simctl spawn … notifyutil -p …`).
- Gebaut wurde mit WebRTC 125.0.0. Das ist alt; Meilenstein 2 nimmt eine aktuelle feste Version.

## Wege, die in Frage kamen

1. **Googles WebRTC-Bibliothek in jeder App, coturn als Relay auf dem Surface (vom Nutzer
   gewählt).** Echo-Unterdrückung, Ausgleich von Aussetzern, Anpassen an das Netz und Wiederverbinden
   sind erprobt eingebaut; iOS und Android nutzen dieselbe Bibliothek. Der Ablauf liegt im
   Rust-Kern. Nachteil: Die Bibliothek macht Trail etwa 10 MB größer.
2. **LiveKit auf dem Surface mit dessen Bausteinen.** Fertige Teile für iOS, Android und Rust; Video
   und Gruppen wären später leicht. Verworfen: ein ganzes fremdes System mit eigenem Dienst und
   eigenem Raum-Modell, viel mehr als für zwei Personen nötig, Abhängigkeit von dessen Plänen.
3. **Alles selbst in Rust** (aufnehmen, Opus, über unser Relay). Verworfen: Echo-Unterdrückung,
   Jitter-Ausgleich und Netzwechsel selbst gut zu bauen ist das größte Risiko, kaum Gewinn
   gegenüber Weg 1.

## Entwurf

### Überblick

```
 Trail (A)                         Server (Surface)                        Trail (B)
┌──────────┐ Anruf an B ┌───────────────────────────────┐ Weckruf VoIP ┌──────────┐
│ CallKit  │ ─────────▶ │ Anrufe (nur im Speicher)       │ ─▶ Apple ─▶ │ CallKit  │
│ WebRTC   │ ◀─ Signale▶│ Signale: Angebot, Antwort, ICE │ ◀─ Signale ▶│ WebRTC   │
└────┬─────┘            │ Zugang zum Relay ausstellen    │             └────┬─────┘
     │                  │ Zeile „Anruf · 4:32“ ─▶ Chat   │                  │
     │  Ton (DTLS-SRTP) └───────────────────────────────┘                  │
     └──────────────────▶  coturn 192.0.2.45:3478  ◀────────────────────────┘
```

Drei Teile: **Signale** (wer ruft wen, Angebot/Antwort, Netz-Kandidaten, Auflegen) laufen über den
ZeroGrid-Server. **Ton** läuft immer über coturn auf demselben Rechner. **Spuren** schreibt der
Server als Nachricht in die Unterhaltung.

### Relay (coturn)

- coturn läuft als eigener Dienst auf dem Surface, lauscht nur auf der LAN-Adresse, UDP 3478, und
  vergibt Relay-Ports aus einem kleinen Bereich (Vorschlag 49160–49200). nftables lässt beides nur
  aus dem LAN und aus `wg0` zu, nie aus dem Internet; der Speedport leitet nichts davon weiter.
- Zugang nur mit Zeit-begrenzten Zugangsdaten nach dem üblichen Verfahren (`use-auth-secret`): Der
  ZeroGrid-Server und coturn teilen ein Geheimnis; der Server stellt angemeldeten Geräten für
  einen Anruf Benutzername (Ablaufzeit + Zufall, kein Kontoname) und Passwort (HMAC) aus, gültig
  etwa 2 Stunden. Kein Zugang ohne Konto.
- Die Apps nutzen **nur** das Relay (`iceTransportPolicy = relay`). Direktverbindungen gingen im
  Mobilfunk ohnehin nicht; so verhält sich jeder Anruf gleich, und keine Geräteadresse geht an
  die Gegenseite.
- Vorlagen kommen nach `apps/server/deploy/` (`turnserver.conf.example`, Ergänzung von
  `nftables.conf.example`), Schritte in `docs/SERVER.md`. Keine echten Adressen oder Geheimnisse
  ins Repo.

### Server

**Einrichten.** Neuer Abschnitt in `server.toml`:

```toml
[calls]
turn_url = "turn:192.0.2.45:3478?transport=udp"
turn_secret_file = "/etc/zerogrid/turn-secret"
```

Fehlt er, gibt es keine Anrufe, und alles läuft wie heute. Ist er unvollständig oder die Datei
unlesbar, startet der Server nicht und nennt den Grund ohne das Geheimnis. Ist er da, meldet
`GET /api/v1/status` zusätzlich `"calls": true`. Die Apps zeigen den Anruf-Knopf nur dann.

**Anrufe leben nur im Speicher,** wie Live-Standorte. Ein Anruf hat eine Kennung (vom Anrufer
gewürfelt), Anrufer (Konto + Gerät), Angerufenen (Konto), Zustand (`ringing`, `active`, `ended`),
das annehmende Gerät und Zeiten. Einen gewöhnlichen Neustart überstehen laufende Gespräche seit 2026-12-24
(`2026-12-24-anrufe-neustart-design.md`). Ein Absturz beendet sie aus Sicht des
Servers; der Ton über coturn läuft weiter, bis jemand auflegt. Antwortet der Server nach dem
Wiederverbinden mit „nicht gefunden“, läuft das Gespräch in den Apps einfach weiter, ohne Server;
die 30-s-Regel greift dann nicht, ein Netzwechsel lässt sich aber nicht mehr retten. Für so einen
Anruf schreibt der Server keine Zeile.

**Regeln.**
- Anrufen darf jedes nicht gesperrte Konto jedes andere nicht gesperrte Konto, wie bei Nachrichten.
- Je Konto höchstens ein Anruf, der klingelt oder läuft. Ruft jemand ein Konto an, das schon in
  einem Anruf ist oder selbst gerade anruft, bekommt er sofort **besetzt**.
- Ausnahme: Ruft A B an, während B gerade A anruft und es bei A noch klingelt, gilt das als
  Annahme von Bs Anruf durch dieses Gerät von A; As neuer Anruf entsteht gar nicht.
- Es klingeln **alle** Geräte des Angerufenen, die Anrufe können (Trail mit Anruf-Weckruf, Geräte
  mit offener Anruf-Verbindung). Das erste, das annimmt, gewinnt; die anderen hören auf („auf einem
  anderen Gerät angenommen“). Lehnt ein Gerät ab, endet der Anruf für alle.
- Nach **45 s** Klingeln ohne Antwort endet der Anruf (`no_answer`).
- Steht ein laufender Anruf 30 s ohne Lebenszeichen eines Beteiligten (Verbindung zum Server weg
  und nicht wieder da), endet er.
- Gesperrte oder entfernte Konten und Geräte beenden ihre Anrufe sofort.

**Signale.** Für die Zeit eines Anrufs hält jedes beteiligte Gerät eine **WebSocket-Verbindung**
zum Server (`/api/v1/calls/socket`, mit dem Gerätezugang wie jede andere Anfrage). Darüber gehen in
beide Richtungen kleine JSON-Botschaften: Anruf beginnen, klingelt, Angebot/Antwort (SDP),
Netz-Kandidaten, annehmen, ablehnen, auflegen, Neuverbindung (ICE-Neustart), Ende mit Grund. Der
Server reicht SDP und Kandidaten nur zwischen den beiden Geräten dieses Anrufs weiter und liest sie
nicht. Wer keine Anruf-Verbindung offen hat, erfährt von einem eingehenden Anruf auf drei Wegen:
- **iPhone:** über den Anruf-Weckruf (unten).
- **Gerät mit offener Anruf-Verbindung** (Trail im Vordergrund, Base, später Android mit
  dauerhafter Verbindung): direkt über diese Verbindung. Trail öffnet sie, solange es vorn ist und
  angemeldet ist, Base solange ein Konto angemeldet ist.
- Die Verbindung ersetzt nicht den Abgleich; Nachrichten bleiben, wie sie sind.

So kann ein Android-Gerät ohne Google später einfach eine dauerhaft offene Anruf-Verbindung durch
sein ständig eingeschaltetes VPN halten. Ob das reicht oder Android einen eigenen Weckweg braucht,
entscheidet der Entwurf für Android; der Server muss dafür nichts Neues können.

**Anruf-Weckruf über Apple.** Trail meldet zusätzlich zu seinem Nachrichten-Kennzeichen ein
**VoIP-Kennzeichen** (PushKit), auf demselben Weg und mit denselben Regeln (eine Meldung je Gerät,
geht beim Abmelden mit, Umgebung Test/Produktion, Thema `<topic>.voip`). Was zu Apple geht: Art
„voip“, Priorität 10, Haltbarkeit **0** (ein später Anruf ist sinnlos) und eine Zufallszahl, die
der Anruf-Kennung nicht entspricht. Kein Name, kein Konto. Geweckt werden alle iPhones des
Angerufenen beim Beginn des Klingelns, nicht beim Ende (Apple-Regel: jeder Weckruf muss einen
Anruf melden). Der Anrufer wartet nie auf Apple. Ohne `[apple]`-Abschnitt klingeln nur Geräte mit
offener Verbindung.

**Wer ruft?** Mit seinem normalen Gerätezugang und der Zufallszahl fragt Trail
`GET /api/v1/calls/<zahl>`: Kennung des Anrufs, Anrufer (Kennung, Anzeigename), Zustand. Fremde,
abgelaufene oder beendete Zahl: „nicht gefunden“. (Anders als die Nachrichten-Vorschau läuft hier
die App selbst, nicht eine Erweiterung; sie hat ihren Zugang.)

**Spuren in der Unterhaltung.** Endet ein Anruf, legt der Server **eine** Nachricht in die
Unterhaltung der beiden, als hätte sie der Anrufer geschickt, mit Anhang `call`:

| Feld | Inhalt |
|---|---|
| `call` | Kennung des Anrufs |
| `outcome` | `answered`, `no_answer`, `declined`, `busy`, `cancelled`, `failed` |
| `duration_s` | Dauer ab Annehmen, nur bei `answered` |

Die Apps zeigen sie als ruhige Zeile wie beim Live-Standort, je nach Seite:

| Ergebnis | beim Anrufer | beim Angerufenen |
|---|---|---|
| answered | „Anruf · 4:32 min“ | „Anruf · 4:32 min“ |
| no_answer, cancelled, busy | „Anruf · nicht angenommen“ | „Verpasster Anruf“ (ungelesen) |
| declined | „Anruf · abgelehnt“ | „Anruf abgelehnt“ |
| failed | „Anruf · fehlgeschlagen“ | „Anruf · fehlgeschlagen“ |

Uhrzeit wie bei jeder Nachricht. Nur „Verpasster Anruf“ zählt als ungelesen; die eigene Zeile des
Anrufers gilt wie eine eigene Nachricht als gelesen. Das regelt die Zählung der ungelesenen
Nachrichten im Kern: Eine Nachricht mit Anhang `call` zählt beim Angerufenen nur bei `no_answer`,
`cancelled` oder `busy`. Der Server weckt für Nachrichten nur bei diesen drei Ergebnissen, sonst
nicht. Ältere Apps ohne Anrufe zählen jede Zeile als ungelesen; das nehmen wir hin, weil alle
Geräte des Haushalts zusammen aktualisiert werden.

Der Anhang `call` ist eine neue Anhang-Art. Ein Trail oder Base ohne Anrufe zeigt ihn als „Anhang“,
den es nicht zeigen kann (wie beim Live-Standort, Punkt 14 im Nachrichten-Entwurf). Die Nachricht
ist unveränderlich und lässt sich wie jede andere bei sich löschen.

**Schema.** Die VoIP-Meldung braucht eine Spalte oder Tabelle bei den Weckruf-Meldungen; das Schema
des Servers steigt um eins. Anrufe selbst stehen nie in der Datenbank.

### Rust-Kern (`core-sync`, `core-ffi`)

Alles, was nicht Ton oder Oberfläche ist, liegt im Kern und ist über `core-ffi` für Swift und Kotlin
gleich:

- Die Botschaften der Anruf-Verbindung (in `core-sync::wire`, vom Server mitbenutzt).
- Ein **Anruf-Automat** je Gerät: Zustände (frei, ruft an, klingelt, verbindet, im Gespräch,
  verbindet neu, beendet mit Grund), Zeitgrenzen, Umgang mit „auf anderem Gerät angenommen“,
  gleichzeitiges Anrufen, Aufbau und Wiederaufbau der Anruf-Verbindung. Die App gibt ihm Ereignisse
  (Knopf, Netz da/weg, WebRTC verbunden/getrennt, SDP, Kandidaten) und bekommt Aufträge zurück
  (Angebot erzeugen, Antwort setzen, Kandidat hinzufügen, ICE neu starten, Ton beenden, Oberfläche
  zeigen). WebRTC selbst bleibt in der App.
- Zugangsdaten für das Relay holen (`POST /api/v1/calls/turn`) und bei Ablauf erneuern.
- Die Zeile in der Unterhaltung (Text je Ergebnis und Seite) kommt aus dem Kern, wie die Zeilen des
  Live-Standorts.
- Prüfbar ohne Gerät: Ein nachgebauter Server und eine nachgebaute Gegenseite treiben den Automaten
  durch alle Fälle (Tests in Rust). Ein kleines Kommandozeilen-Werkzeug, das einen Anruf annehmen
  oder beginnen kann (nur Signale, Ton optional), hilft beim Gerätetest ohne zweites Gerät.

### Trail (iPhone)

**Bibliothek.** Googles WebRTC als fertiges Paket (Swift Package, z. B. die verbreiteten
vorgebauten Builds). Der Bauende wählt eine gepflegte Quelle und eine feste Version.

**Anrufen.** In der Unterhaltung steht rechts neben dem Namen ein Telefon-Knopf (neben dem Knopf des
Live-Standorts, falls der da ist). Nur bei einem Server mit `calls`, nicht im Gespräch mit einem
gesperrten Konto. Tipp: Trail fragt beim ersten Mal nach dem Mikrofon und meldet den Anruf bei
CallKit an (ausgehend). Ohne Netz: Hinweis „Kein Netz – Anruf nicht möglich“, kein Anruf.

**Angerufen werden.** CallKit zeigt den Anruf: gesperrt mit der Oberfläche von iOS, entsperrt als
Banner, in Trail vorn ebenfalls über CallKit. Name ist der Anzeigename des Anrufers. Kam der Anruf
über den Weckruf, meldet Trail ihn **sofort** als „ZeroGrid“ und setzt den Namen nach, sobald
„Wer ruft?“ antwortet. Antwortet der Server nach zwei Versuchen in insgesamt höchstens 8 s nicht,
oder ist der Anruf dort schon beendet, beendet Trail den gemeldeten Anruf gleich wieder (zählt
nicht als Annahme, keine Zeile).
- `includesCallsInRecents = false`: keine Einträge in der Anrufliste von iOS.
- Klingelton: der von iOS für CallKit; ein eigener ist Sache des Bauenden.
- Kopfhörer, Bluetooth, Auto, Stummschalten, Lautsprecher und ein normaler Anruf dazwischen
  regelt CallKit/iOS.

**Im Gespräch.** Eine eigene Seite in Trail, wenn Trail vorn ist (Name, Dauer, Stumm, Lautsprecher,
Auflegen, Hinweis „Verbindung wird wiederhergestellt …“). Sonst nur die Oberfläche von iOS. Das
genaue Aussehen entscheidet der Nutzer an einem Mockup im Plan. Eine schmale Leiste oben (wie beim
Live-Standort) führt zurück auf die Gesprächsseite, solange der Anruf läuft und eine andere Seite
offen ist.

**Netzwechsel.** Ändert sich das Netz (z. B. Heim-WLAN verlassen, VPN geht an), stellt Trail die
Anruf-Verbindung neu her und startet ICE neu. Bis zu **20 s** zeigt es „Verbindung wird
wiederhergestellt …“; danach endet der Anruf als `failed`, falls er nicht wieder steht.

**Abmelden / Kontowechsel.** Beendet einen laufenden Anruf, nimmt die VoIP-Meldung zurück (auch ohne
Netz, wie beim Nachrichten-Weckruf nachgeholt) und meldet sich bei PushKit ab.

### Android (später)

Android bekommt dieselbe Bibliothek, denselben Kern und dieselben Botschaften. Zu bauen bleiben dort:
Ton und WebRTC, Anruf-Oberfläche (`ConnectionService`/Telecom oder eigene Vollbild-Benachrichtigung),
Klingeln ohne Google (Vorschlag: dauerhafte Anruf-Verbindung durch das VPN in einem
Vordergrund-Dienst). Das entscheidet ein eigener kurzer Entwurf, sobald Trail für Android die
Nachrichten hat.

### Base (später)

Base klingelt über seine offene Anruf-Verbindung und eine Mitteilung des Desktops. Vorher klärt ein
Versuch, ob WebRTC in der Oberfläche von Base (WebKitGTK) mit Mikrofon zuverlässig läuft. Wenn nicht,
kommt WebRTC über Rust in den Tauri-Teil (Bindung an dieselbe Google-Bibliothek). Kern und Server
bleiben dabei gleich.

## Prüfen

- **Server:** Rust-Tests mit zwei bis drei nachgebauten Geräten: alle Regeln oben (besetzt,
  gleichzeitig, mehrere Geräte, Ablehnen, 45 s, 30 s ohne Lebenszeichen, gesperrtes Konto,
  Neustart), genau eine Zeile je Anruf mit richtigem Ergebnis, was zu Apple geht (nachgebauter
  Apple-Dienst), Zugangsdaten fürs Relay (Ablauf, Form, ohne Konto keine), Server ohne `[calls]`.
- **Kern:** Automat durch alle Fälle mit nachgebautem Server.
- **coturn:** nach dem Einrichten von außen ohne VPN nicht erreichbar, mit falschem Passwort
  abgewiesen.
- **Trail:** Unit-Tests für Zeilen und Knopf-Sichtbarkeit; UI-Tests mit nachgebauten Anrufen.
- **Von Hand:** iPhone (eigenes Konto) und Simulator auf dem Mac (Testkonto). Anruf in beide
  Richtungen im Heim-WLAN und im Mobilfunk; gesperrt, weggewischt; ablehnen, nicht annehmen,
  besetzt; WLAN verlassen während des Gesprächs; Bluetooth-Kopfhörer; normaler Anruf dazwischen;
  Abmelden; Anrufliste von iOS bleibt leer; 20 Minuten Gespräch ohne Aussetzer.

## Meilensteine

0. **Versuch (zum Wegwerfen, bestanden 2026-12-22):** coturn auf dem Surface, kleinster Anruf zwischen iPhone und Simulator
   über das Relay, im Mobilfunk durch das VPN; Klangqualität und Verzögerung anhören; prüfen, dass
   der Simulator das Mikrofon des Mac benutzt; ein Anruf-Weckruf bei gesperrtem iPhone mit sofortigem
   CallKit-Anruf. Dabei auch prüfen, dass coturn an seine eigene private Adresse weiterleitet
   (Regeln für erlaubte Gegenstellen) und dass die Paketgröße im Tunnel passt. Der Versuch braucht
   keinen Plan; erst danach entsteht der Plan für Meilenstein 1, mit den Ergebnissen. Ergebnisse
   fließen in diesen Entwurf zurück.
1. **Server + Kern + coturn:** alles Serverseitige, Automat, Zugangsdaten, Zeilen, Vorlagen zum
   Einrichten; ausgerollt auf dem Surface. Prüfbar mit dem Kommandozeilen-Werkzeug.
2. **Trail: Anrufe bei offener App** (CallKit für ein- und ausgehend, Gesprächsseite, Zeilen,
   Netzwechsel).
3. **Trail: Klingeln bei geschlossener App** (PushKit, „Wer ruft?“, Abmelden).
4. **Android** (nach der Nachrichten-Stufe von Trail für Android, eigener kurzer Entwurf).
5. **Base** (Versuch WebKitGTK, dann Bau).

Jeder Meilenstein eigener Branch und PR, Push erst nach dem Meilenstein.

## Was man wissen muss

- Der Nachrichten-Weckruf und der Anruf-Weckruf sind zwei verschiedene Kennzeichen bei Apple; ein
  Freund, der Trail selbst baut, bekommt beide nicht (wie im Weckruf-Entwurf).
- Ist das iPhone ohne Netz oder das VPN langsam, klingelt es nicht oder zu spät; der Anrufer sieht
  dann „nicht angenommen“, der Angerufene später „Verpasster Anruf“ als Nachricht.
- Zwischen einem Neustart des iPhones und dem ersten Entsperren kann Trail den Zugang aus dem
  Schlüsselbund nicht lesen, wenn er nur nach dem ersten Entsperren freigegeben ist; dann endet der
  gemeldete Anruf sofort (Verpasster Anruf). Der Bauende prüft, welche Schutzklasse der Zugang hat.
- Ton geht immer über das Surface. Fällt der Server oder das Internet daheim aus, gibt es keine Anrufe.

## Dem Bauenden überlassen

- Genaue Form der Botschaften und Adressen; Bibliotheken für WebSocket in Server (axum hat sie) und
  Apps.
- Quelle und Version des WebRTC-Pakets für iOS; Audio-Einstellungen (Opus, Echo-Unterdrückung an).
- Portbereich von coturn, solange er klein bleibt und nur LAN und `wg0` offen sind.
- Wie der Kern die Anruf-Verbindung über `core-ffi` anbietet (eigener Hintergrund-Task im Kern oder
  die App hält den WebSocket und reicht Botschaften durch).
- Aussehen der Gesprächsseite und der Leiste (Mockup, der Nutzer entscheidet).

## Festlegungen von Claude zum Gegenlesen

- Ton nur über das Relay, nie direkt.
- Relay-Zugang zeitbegrenzt per gemeinsamem Geheimnis, etwa 2 Stunden.
- Signale über eine WebSocket-Verbindung je Anruf bzw. solange Trail vorn ist, Anrufe nur im
  Speicher des Servers.
- Zeitgrenzen: 45 s Klingeln, 30 s ohne Lebenszeichen am Server, 20 s Wiederverbinden in der App,
  8 s für „Wer ruft?“.
- Die Zeile schreibt der Server, als Nachricht des Anrufers mit Anhang `call`; nur „Verpasster
  Anruf“ ist ungelesen.
- Gleichzeitiges Anrufen: Wer anruft, während der andere ihn gerade anruft, nimmt damit an.
- Ein Ablehnen auf einem Gerät beendet den Anruf für alle Geräte.
- Neustart des Servers im Gespräch: Das Gespräch läuft weiter; nur nach einem Absturz gibt es keine Zeile.
- Nur „Verpasster Anruf“ zählt als ungelesen und weckt. Ältere Apps zählen alle Zeilen; hingenommen.
- Erst der Versuch, danach der Plan für Meilenstein 1.
- Telefon-Knopf am Namen in der Unterhaltung; kein eigener Reiter.
- Android später mit dauerhafter Verbindung statt Google (Vorschlag, endgültig im Android-Entwurf).

## Beim Planen von Meilenstein 1 geändert

Plan: `docs/superpowers/plans/2026-12-22-anrufe-meilenstein-1-server-kern.md`. Wo er abweicht, gilt er:

1. Statt „Wer ruft?“ (`GET /api/v1/calls/<zahl>`) nennt der Server einen klingelnden Anruf samt Name in der
   ersten Botschaft der Anruf-Verbindung. Der Weckruf an Apple trägt deshalb auch keine Zufallszahl.
2. Ein verbundenes iPhone wird nur geweckt, wenn es sich nicht binnen 1,5 s als klingelnd meldet.
3. Verschwindet der Anrufer während des Klingelns, endet es nach 10 s als `cancelled`.
4. `failed` gilt nur, wenn nie Ton floss; sonst `answered` mit der Dauer bis zum Abriss.
5. Die Texte der Zeilen liegen in den Apps, wie beim Live-Standort; der Kern liefert Ergebnis und Dauer.
6. Sperren wirkt binnen 10 s, denn die Kommandozeile läuft neben dem Dienst.

## Beim Bauen von Meilenstein 2 ergänzt

Plan: `docs/superpowers/plans/2026-12-23-anrufe-meilenstein-2-trail.md`. Am 2026-12-24 am iPhone
geprüft, Ergebnis `docs/superpowers/plans/2026-12-23-ergebnis-anrufe-trail-mac.md`. Aussehen: der Nutzer hat am Mockup die ganze Seite gewählt (Bild 3).

Festlegungen aus dem Plan:

1. Während eines Gesprächs spricht die Führung keine Abbiegehinweise; Vibration und Mitteilung bleiben. Was in
   dieser Zeit kam, wird nicht nachgeholt.
2. Sprachnotizen gehen im Gespräch nicht. Eine laufende endet beim Anrufen und schon beim Klingeln
   (iOS nimmt dann das Mikrofon weg) und bleibt gespeichert.
3. Der Anrufer hört ein leises Freizeichen.
4. Bei „Nicht stören“ bleibt Trail still und lehnt nicht ab; danach steht „Verpasster Anruf“ in der
   Unterhaltung.
5. Wer auf den Telefon-Knopf tippt, während genau dieser Kontakt anruft, nimmt damit an.
6. Hält iOS ein gesperrtes iPhone beim Klingeln an, bevor 45 s um sind, hört es dort früher auf. Ob das
   vorkommt, zeigt der Gerätetest; Meilenstein 3 weckt dann über Apple.
7. Nach diesem Meilenstein klingelt es nur, solange Trail vorn ist. Sonst sieht der Anrufer „Nicht
   angenommen“. (Seit Meilenstein 3 überholt, siehe unten.)
8. Messwerte zu Verbindung und Ton stehen im Systemlog des iPhones, ohne Namen; eine Anzeige in Trail gibt es
   nicht.

Beim Bauen entschieden:

9. Der Kern erfährt auch dann von einem Netzwechsel, wenn nach einem Ausfall dasselbe Netz zurückkommt, und sei
   der Ausfall noch so kurz: Die alten Verbindungen können weg sein. Das kostet höchstens ein neues Verbinden.
10. Läuft bei einem eigenen, noch nicht angenommenen Anruf die Zeit im Hintergrund ab, die iOS gewährt, legt
    Trail sofort am Kern auf und meldet CallKit nur noch das Ende. Der Umweg über CallKit käme womöglich zu
    spät.
11. Ist die Gesprächsseite weggelegt, bleibt die Leiste nach dem Ende noch 2 s mit dem Grund stehen, ohne
    „Auflegen“.
12. Ob der Server Anrufe kann, fragt Trail, wenn es nach vorn kommt, und auch beim Öffnen eines Gesprächs, denn
    das VPN steht oft erst nach dem Start.

Am Gerät gefunden:

13. Nach einem Neustart des Servers im Gespräch läuft der Ton weiter, aber das Auflegen geht nur über den Server
    und kommt nicht an. Die andere Seite endet erst über den Abriss, nach etwa 16 s. Behoben am
    2026-12-24 im Server: Er merkt sich laufende Gespräche über den Neustart. Nach einem Absturz bleibt es so.
14. Ein eigener Anruf ohne Freizeichen (beim anderen ist Trail zu) endet auf dem gesperrten iPhone schon nach
    etwa 30 s, weil iOS nicht mehr Zeit gibt. Hingenommen; mit Meilenstein 3 klingelt es dann meist.

## Beim Bauen von Meilenstein 3 ergänzt

Plan: `docs/superpowers/plans/2026-12-24-anrufe-meilenstein-3-klingeln.md`. Gebaut am 2026-12-24, noch nicht am iPhone
geprüft; Übergabe `docs/superpowers/plans/2026-12-24-uebergabe-anrufe-klingeln-mac.md`. Server und Kern blieben
unverändert.

Festlegungen aus dem Plan:

1. Kein eigener Schalter für Anrufe: Wer angemeldet ist, bei dem klingelt es. Ruhe schafft „Nicht stören“ oder ein
   Fokus von iOS.
2. Anrufe klingeln auch, wenn die Mitteilungen für Nachrichten aus sind.
3. Für den ersten Moment, meist unter einer Sekunde, steht „ZeroGrid“ statt des Namens.
4. Gibt iOS dem gesperrten iPhone weniger als 45 s, hört es dort früher auf zu klingeln (vermutlich nach etwa 30 s).
   Der Anrufer hört das Freizeichen dann noch bis zum Ende der 45 s.
5. Nach einem Neustart des iPhones klingelt es erst nach dem ersten Entsperren richtig; vorher blitzt der Anruf nur
   kurz auf.
6. Wurde das Mikrofon noch nie erlaubt und nimmt man gesperrt an, hört der andere nichts, bis Trail vorn ist und iOS
   fragen darf.

Beim Bauen entschieden:

7. Annehmen und Ablehnen gelten auch, solange noch „ZeroGrid“ dasteht. Trail merkt es sich und gibt es weiter, sobald
   der Kern den Anruf nennt. Meldet sich der Kern 10 s nicht (seine eigene Grenze ist 8 s), endet die Anzeige.
8. **Der nächste Anruf nach einem nicht angenommenen:** iOS kann Trail anhalten, bevor es vom Ende eines Anrufs erfährt.
   Der nächste Weckruf trifft dann auf den alten Anruf. War der hier schon still, zeigt Trail ihn ohne Namen. Stellt er
   sich als beendet heraus, fragt Trail einmal nach, ob ein anderer klingelt. Der alte Name kann dabei kurz zu sehen sein.
   Für CallKit bekommt der stille Anruf dabei eine neue Kennung, ebenso ein Weckruf nach dem Ablehnen: Eine beendete oder von
   CallKit abgewiesene Kennung meldet Trail nie wieder, denn sonst bliebe das iPhone womöglich still.
9. Kommt ein Weckruf während eines anderen Gesprächs, zeigt Trail kurz einen Anruf und beendet ihn sofort, denn Apple
   verlangt für jeden Weckruf eine Anzeige. Das Gespräch läuft weiter.
10. Klingelt es noch ohne Namen und tippt man auf das Telefon, beginnt kein eigener Anruf; es steht „Du bist schon in
    einem Anruf“ da. Sobald der Name bekannt ist, nimmt der Knopf den Anruf an wie bisher.
11. Trail meldet sich auch vor dem ersten Entsperren bei PushKit an. Die eigenen Einstellungen sind dann vermutlich noch
    nicht lesbar, und der Weckruf ginge sonst verloren. Der gemeldete Anruf endet, weil der Kern sich nicht öffnen
    lässt.
12. Hat iOS die Oberfläche vor dem ersten Entsperren angelegt und steht dort „Die App kann nicht starten“, versucht Trail
    es neu, sobald es nach vorn kommt.
13. Hat der Server seit dem Start noch nicht gesagt, ob er Anrufe kann, fragt Trail nach der Rückkehr aus dem
    Kontrollzentrum noch einmal, denn dort schaltet man das VPN ein, und auch, sobald sich das Netz ändert, während Trail
    vorn ist. Ein gescheitertes Anmelden für den Weckruf versucht es bei denselben Gelegenheiten wieder.
14. Ist niemand angemeldet, schaltet Trail PushKit aus, auch wenn eine frühere Anmeldung es eingeschaltet hatte. Weckt der
    Server für eine andere App-Kennung, versucht Trail das Anmelden erst beim nächsten Start oder mit einem anderen
    Konto wieder.
