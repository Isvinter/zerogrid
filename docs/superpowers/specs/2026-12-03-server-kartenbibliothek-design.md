# Entwurf: ZeroGrid Server – Kartenbibliothek (erste Version)

Stand: 2026-12-03 · Status: Entwurf, wartet auf Freigabe

## Anlass und Ziel

Karten werden nur in Base gebaut. Heute kommen sie aufs Handy, solange Base läuft und das
Handy im selben WLAN ist („Im Heimnetz freigeben“). Unterwegs geht das nicht.

Ziel ist ein Server, der immer läuft und eine Bibliothek fertiger Kartenpakete bereithält.
Trail und Sky laden unterwegs Pakete von dort und löschen sie wieder. Base veröffentlicht
Pakete dorthin.

Der Server läuft beim Nutzer zu Hause (später auf einem alten Microsoft Surface mit Linux),
erreichbar nur über ein privates VPN. Vorerst nutzt ihn nur der Nutzer selbst. Entwickelt
und getestet wird zuerst auf dem Linux-Entwicklungsrechner.

### Das größere Bild (nicht Teil dieser Version)

Reihenfolge laut Nutzer: Server → Benutzerkonten → Trail für Android. Wenn alle drei fertig
sind, soll zwischen Endgerät und Server gehen:

- Kartenpakete herunterladen und aktualisieren,
- Touren hochladen und synchronisieren,
- nach Möglichkeit: Standort zwischen zwei Nutzern teilen und einen gewählten Punkt an einen
  oder mehrere Nutzer senden.

Nichts davon ist rechenintensiv; gerechnet wird auf den Endgeräten. Funktionen, die Netz
brauchen, sind ohne Netz in der App ausgegraut, mit kurzem Hinweis.

Das Server-Vorhaben selbst hat drei Teile, die nacheinander entworfen werden:

1. **Server und Veröffentlichen aus Base** (dieser Entwurf),
2. Zerlegung großer Gebiete (Europa) in ~1-GB-Pakete und regelmäßiger Neubau,
3. Abfragen in Trail und Sky: „Gibt es ein Paket für meinen Standort?“ und Update-Prüfung
   etwa alle zwei Wochen.

## Ziele

- Ein eigenständiges Programm `zerogrid-server` liefert eine Paketbibliothek aus, im selben
  Format (`catalog.json`, `manifest.json`, Dateien mit `Range`), das Trail, Sky und Base
  heute schon laden können.
- Base veröffentlicht einzelne Regionen auf den Server, ersetzt sie durch neue Versionen
  und entfernt sie wieder. Der Upload ist fortsetzbar und wird vom Server per SHA-256
  geprüft.
- Trail und Sky bekommen eine eigene Adresse für den Server, neben der Adresse von Base.
- Der Server ist so angelegt, dass Konten, Touren-Sync und Standort-Weiterleitung später im
  selben Programm dazukommen.
- Er läuft als Dienst auf einem schwachen Rechner (Surface von 2016/17) und ist als eine
  Datei dorthin kopierbar.

## Nicht-Ziele

- Benutzerkonten, Anmeldung der Handys, TLS. Das VPN verschlüsselt und lässt nur die Geräte
  des Nutzers durch.
- Touren, Flüge, Routen über den Server. Sie gehen weiter direkt zwischen Handy und Base.
- Standort teilen, Punkt senden.
- Das VPN selbst und die Einrichtung des Surface (kommt, wenn das Gerät bereit ist).
- Zerlegung großer Gebiete, automatischer Neubau, Bauen auf dem Server.
- Automatische Update-Prüfung und Standort-Abfrage in Trail/Sky (Teil 3). Die Handys zeigen
  in dieser Version nur, was der Katalog des Servers anbietet, so wie heute bei Base.
- Eine Datenbank. Die Bibliothek ist ein Ordner.
- Eine Weboberfläche des Servers.

## Anti-Ziele

- Der Server darf in dieser Version nicht offen im Internet stehen: Lesen ist ohne
  Anmeldung, alles ist unverschlüsselt. Die Anleitung sagt das deutlich; die
  Standard-Einstellung lauscht nur auf `127.0.0.1`.
- Ein Handy, das gerade lädt, darf durch eine Veröffentlichung kein kaputtes oder
  gemischtes Paket bekommen.
- Eine halb hochgeladene oder beschädigte Version erscheint nie im Katalog.
- Die Heimnetz-Freigabe von Base, das Koppeln und das Senden von Touren und Flügen an Base
  funktionieren unverändert weiter, auch wenn im Handy eine Serveradresse eingetragen ist.
- Ohne Schlüssel kann niemand etwas hochladen oder löschen.

## Betrachtete Wege

| Weg | Abwägung |
|---|---|
| **A: Heutige Freigabe (`core-share`) als eigenes Programm** | Keine neuen Abhängigkeiten, die iPhones sind dagegen getestet. Aber: nur `GET`, vier Threads, jede Verbindung wird geschlossen. Für Sync und Standort-Weiterleitung müsste er weitgehend neu geschrieben werden. |
| **B: Eigenes Programm auf Axum** (gewählt) | Übliches Web-Gerüst, wie in PLAN.md 8.2 skizziert. Konten, Sync, Weiterleitung und TLS lassen sich später im selben Programm ergänzen. Kostet neue Abhängigkeiten und einen Test mit echtem iPhone, weil Dateien anders ausgeliefert werden als von `core-share`. |
| **C: Fertiger Webserver (Caddy/nginx) plus Kopieren per SSH** | Am wenigsten Code. Für alles Spätere braucht es trotzdem ein eigenes Programm, und Base müsste SSH-Zugänge verwalten. |

Entscheidung des Nutzers (2026-12-03): **B**, weil ein Programm für alles gewünscht ist und
A beim nächsten Vorhaben (Konten) nicht mehr trägt.

Weitere Entscheidungen des Nutzers:

- Betrieb zu Hause über privates VPN, vorerst nur ein Nutzer. Der vorhandene VPS bei
  Hostinger wird für ZeroGrid nicht benutzt.
- Pakete kommen durch **Veröffentlichen pro Region aus Base** auf den Server (nicht durch
  automatisches Spiegeln, nicht durch Kopieren von Hand).
- Erste Version nur Kartenpakete.

Alles Übrige in diesem Entwurf sind Vorschläge von Claude, denen der Nutzer in der Summe
zugestimmt hat; Einzelheiten, die erst beim Schreiben entstanden sind, sind als
„Festlegung (Claude)“ markiert.

## Entwurf

### Überblick

```
  Base (Linux-Rechner)                Server (Surface, im VPN)             Trail / Sky
  ┌──────────────────┐   Upload      ┌───────────────────────┐   Download  ┌──────────┐
  │ Regionen         │ ────────────▶ │ zerogrid-server       │ ──────────▶ │ Karten   │
  │ „Veröffentlichen“│  /api/v1/…    │  Bibliothek (Ordner)  │ catalog.json│          │
  └──────────────────┘  mit Schlüssel│  catalog.json         │ + Dateien   └──────────┘
          ▲                          └───────────────────────┘                  │
          └──────────── Touren, Flüge, Routen: wie bisher direkt ───────────────┘
```

### Das Serverprogramm

- Neues Paket `apps/server`, Programmname `zerogrid-server`, im Workspace und in
  `default-members`. Rust, Axum auf Tokio. (Festlegung Claude: Ort und Name.)
- Es nutzt `core-maps` für `RegionManifest`, `Catalog` und deren Prüfungen, damit Server
  und Apps dasselbe Format und dieselben Namensregeln haben.
- **Eine statische Datei:** Das Programm muss sich für `x86_64-unknown-linux-musl` bauen
  lassen, weil der Entwicklungsrechner eine neuere glibc hat als ein frisches Debian 13.
  Abhängigkeiten sind entsprechend zu wählen; der musl-Bau wird in Meilenstein 1 einmal
  wirklich ausgeführt und gestartet. (Festlegung Claude.) `core-maps` zieht über `ureq`
  mit rustls das Paket `ring` herein, das für musl einen C-Compiler braucht (`musl-tools`).
  Ob das auf dem Entwicklungsrechner installiert wird, entscheidet der Nutzer; sonst wird
  der Server später auf dem Surface selbst gebaut und der musl-Bau entfällt.
- Konfiguration in einer TOML-Datei, Pfad als Argument (`zerogrid-server --config <datei>`):

  | Eintrag | Bedeutung | Standard |
  |---|---|---|
  | `listen` | Adresse und Port | `127.0.0.1:8770` |
  | `library` | Ordner der Bibliothek | – (Pflicht) |
  | `upload_key` | Schlüssel für Hochladen und Löschen | – (Pflicht, mindestens 32 Zeichen) |
  | `keep_old_hours` | wie lange eine ersetzte oder entfernte Version noch ausgeliefert wird | `24` |
  | `min_free_mb` | Platz, der auf dem Datenträger frei bleiben muss | `1024` |

  `zerogrid-server new-key` gibt einen zufälligen Schlüssel aus. Fehlt ein Pflichteintrag
  oder ist der Ordner nicht beschreibbar, startet der Server nicht und nennt den Grund.
- Er beendet sich auf `SIGTERM`/Strg-C sauber. Eine Beispiel-Unit für systemd liegt im
  Repository, die README beschreibt Start, Konfiguration und die Warnung „nicht ins
  Internet stellen“.
- Protokoll: eine Zeile pro Anfrage auf der Standardausgabe (Zeit, Methode, Pfad, Status,
  Bytes, Dauer), ohne den Schlüssel.

### Die Bibliothek auf der Platte

```
<library>/
  catalog.json                         was gerade angeboten wird
  packages/<id>/<version>/             eine fertige Version
      manifest.json
      basemap.pmtiles, … routing.tar, search.sqlite
  uploads/<id>/<version>/              ein laufender Upload
      manifest.json
      <datei>.part
```

- `catalog.json` hat das heutige Format (`format: 1`). `path` eines Eintrags ist
  `packages/<id>/<version>`; die Apps setzen ihn schon heute an die Adresse an und holen
  dort `manifest.json` und die Dateien. `template` und `group` kommen aus dem Manifest.
- Weil jede Version einen eigenen Ordner hat, ändert sich nie eine Datei, die ein Handy
  gerade lädt. Ein Download, der ohne Unterbrechung läuft, lädt die alte Version zu Ende.
  Ein unterbrochener Download liest beim Fortsetzen den Katalog neu (so arbeitet
  `core-maps` heute) und beginnt dann mit der neuen Version von vorn. Das ist gewollt;
  `core-maps` wird dafür nicht geändert. (Festlegung Claude.)
- Der Server speichert das hochgeladene `manifest.json` Byte für Byte, wie Base es hat.
  Die Apps vergleichen beim Fortsetzen den Text des Manifests; nur so lässt sich ein bei
  Base begonnener Download am Server fortsetzen und umgekehrt.
- `version` wird als Ordnername benutzt, aber von `RegionManifest::parse` nicht geprüft.
  Der Server lässt nur Versionen zu, die den Namensregeln für `id` genügen (heute zwölf
  Ziffern).
- Pro `id` steht genau eine Version im Katalog. Eine ersetzte oder entfernte Version bleibt
  `keep_old_hours` lang abrufbar und wird dann gelöscht (Aufräumen beim Start und
  stündlich). Uploads, an denen sieben Tage nichts passiert ist, werden ebenfalls gelöscht.
- `catalog.json` wird immer als Ganzes ersetzt (temporäre Datei, dann umbenennen). Fehlt
  sie oder ist sie unlesbar, baut der Server sie beim Start aus `packages/` neu: je `id`
  die höchste Version, deren Manifest gültig ist.

### Schnittstelle

Lesen, ohne Schlüssel:

| Anfrage | Antwort |
|---|---|
| `GET /catalog.json` | der Katalog |
| `GET /packages/<id>/<version>/<datei>` | Datei mit `Content-Length`; mit `Range: bytes=<n>-` Antwort `206` ab `n`, `416` wenn `n` hinter dem Ende liegt. Nur `manifest.json` und Dateien, die das Manifest nennt. |
| `GET /api/v1/status` | `{ "api": 1, "server": "<version>", "free_bytes": … }` |

Schreiben, nur mit `Authorization: Bearer <upload_key>` (sonst `401`; Vergleich in
konstanter Zeit):

| Anfrage | Bedeutung |
|---|---|
| `POST /api/v1/uploads` mit dem Manifest als Inhalt | Beginnt oder setzt einen Upload fort. Der Server prüft das Manifest wie die Apps und den freien Platz. Antwort: je Datei, wie viele Bytes schon da sind. `409`, wenn genau diese Version schon veröffentlicht ist (mit dem Hinweis, ob das Manifest gleich ist); `507`, wenn der Platz nicht reicht. |
| `PUT /api/v1/uploads/<id>/<version>/<datei>?offset=<n>` | Hängt Bytes ab `n` an. `n` muss gleich der Zahl der schon vorhandenen Bytes sein, sonst `409` mit der richtigen Zahl. Mehr Bytes, als das Manifest nennt, werden abgelehnt. |
| `POST /api/v1/uploads/<id>/<version>/commit` | Der Server prüft Größe und SHA-256 jeder Datei. Stimmt alles, wird die Version nach `packages/` verschoben und der Katalog ersetzt. Stimmt eine Datei nicht, wird sie gelöscht und in der Antwort genannt; der Upload bleibt offen. |
| `DELETE /api/v1/uploads/<id>/<version>` | Bricht einen Upload ab und löscht ihn. |
| `DELETE /api/v1/packages/<id>` | Nimmt die Region aus dem Katalog; die Dateien folgen nach `keep_old_hours`. |

- Für eine `id` läuft höchstens ein Upload; ein neuer Upload einer anderen Version derselben
  `id` verwirft den alten.
- Die Prüfsummen beim `commit` dauern bei 1 GB auf dem Surface spürbar. Die Anfrage darf so
  lange offen bleiben; Base zeigt dabei „Server prüft …“. (Festlegung Claude; der Bauende
  darf stattdessen Abfragen des Fortschritts vorsehen, wenn das Warten Probleme macht.)
- Der Server begrenzt Kopfgröße, Wartezeiten und die Zahl gleichzeitiger Verbindungen, so
  dass ein hängendes Gerät ihn nicht blockiert. Werte wählt der Bauende.

### Base: Veröffentlichen

Im Bereich „Karten“ kommt ein Abschnitt „Server“ dazu, in der Art der Heimnetz-Freigabe:

```
 Server
 Adresse:   [http://10.8.0.1:8770        ]
 Schlüssel: [••••••••••••••••            ]   [Verbindung prüfen]
 ✓ verbunden · 212 GB frei

 Regionen
 Südtirol              545 MB   Outdoor    Auf dem Server: aktuell          [Vom Server entfernen]
 Alpenraum Ost         1,1 GB   Outdoor    Auf dem Server: ältere Version   [Aktualisieren]
 Toskana (Urlaub)      180 MB   Urlaub     Nicht auf dem Server             [Veröffentlichen]
 Isarwinkel (Test)     107 MB   Outdoor    Wird hochgeladen … 43 %          [Abbrechen]
```

- Adresse und Schlüssel werden in den Einstellungen von Base gespeichert (der Schlüssel im
  Klartext in der lokalen Datenbank; Festlegung Claude).
- Ohne Adresse zeigt die Regionsliste keine Server-Spalte. Ist der Server nicht erreichbar,
  sind die Knöpfe ausgegraut, mit dem Hinweis „Server nicht erreichbar“.
- Zustände je Region, aus dem Katalog des Servers: nicht auf dem Server · aktuell · ältere
  Version auf dem Server · neuere Version auf dem Server. Im letzten Fall heißt der Knopf
  „Veröffentlichen“ und fragt nach („Auf dem Server liegt eine neuere Version. Ersetzen?“).
- Der Upload läuft im Hintergrund mit Fortschritt, lässt sich abbrechen und wird nach
  Abbruch, Netzverlust oder Neustart von Base beim nächsten „Veröffentlichen“ dort
  fortgesetzt, wo der Server steht. Es läuft ein Upload zur selben Zeit; weitere warten.
- Solange eine Region hochgeladen wird, lässt sie sich nicht neu bauen, aktualisieren oder
  löschen, und umgekehrt.
- Auch ausgeblendete Regionen lassen sich veröffentlichen. Regionen ohne Dateien (wie
  `fixture-tegernsee`) nicht.
- „Vom Server entfernen“ fragt nach und ändert nichts an der Region in Base.
- Regionen, die nur auf dem Server liegen (in Base gelöscht), stehen in einer eigenen
  kurzen Liste „Nur auf dem Server“ mit „Vom Server entfernen“. (Festlegung Claude.)
- Die Serveradresse von Base ist eine eigene Einstellung nur fürs Veröffentlichen. Base
  führt den Katalog des Servers **nicht** mit seiner Regionsliste zusammen: Regionen vom
  Server erscheinen in Base nicht als „herunterladbar“ oder „Update verfügbar“. Ein Paket
  vom Server nach Base zurückzuholen ist nicht Teil dieser Version. (Festlegung Claude.)
- Wird eine neuere Version auf dem Server durch eine ältere ersetzt, bekommen Handys, die
  die neuere schon haben, nichts angeboten (die Apps bieten nur höhere Versionen an). Das
  bleibt so. (Festlegung Claude.)

### Trail und Sky: zweite Adresse

Heute gibt es in beiden Apps genau eine Kartenadresse. In Trail holt sie auch die Routen
von Base (`routes.json`) und dient als Ausweichadresse beim Senden von Touren. Würde man sie
auf den Server umstellen, gingen die Routen verloren. Deshalb (Festlegung Claude):

- Trail (über `core-app`) und Sky (eigene Liste in `apps/sky/src-tauri/src/share.rs`,
  Adresse in `map-source.txt`) bekommen je eine zweite Einstellung „Serveradresse“. Die
  bisherige Adresse bleibt die von Base und behält alle ihre Aufgaben.
- Das Zusammenführen zweier Kataloge liegt in `core-maps`, weil Sky `core-app` nicht
  benutzt; beide Apps rufen es auf. Bietet beide Quellen dieselbe `id` an, gilt die höhere
  Version; bei gleicher Version Base. Ist eine Quelle nicht erreichbar, erscheinen die
  Angebote der anderen trotzdem, mit einem kurzen Hinweis, welche fehlt.
- Unterwegs ist Base der Normalfall „nicht erreichbar“. Beide Kataloge werden deshalb
  gleichzeitig gelesen, und für das Lesen eines Katalogs gilt eine Verbindungs-Wartezeit
  von 5 s statt der 20 s für Downloads. Die installierten Regionen stehen wie heute sofort
  da; die Angebote folgen nach höchstens etwa 5 s. Die Schnittstelle der Liste (ein Aufruf,
  ein Ergebnis) bleibt, damit Trail's Swift-Teil klein bleibt. (Festlegung Claude.)
- In Trail und Sky gibt es neben dem Feld für Base ein Feld „Server“ (Text; kein QR-Code in
  dieser Version). Routen, Koppeln und Senden fragen nie den Server.
- Trail (Swift) und Sky (iOS) lassen sich unter Linux nicht bauen. Der Kern und Sky's
  Rust-Teil werden unter Linux getestet; die Oberflächen prüft der Nutzer auf dem Mac und
  dem iPhone.

## Meilensteine

Nach jedem Meilenstein anhalten und zeigen. Arbeit auf einem Feature-Branch mit PR.

1. **Server:** Programm, Bibliothek, Lesen und Schreiben, Aufräumen, Konfiguration,
   systemd-Beispiel, README, musl-Bau. Prüfbar mit `curl` und den Tests.
2. **Base:** Abschnitt „Server“, Veröffentlichen, Aktualisieren, Entfernen, Zustände.
3. **Trail und Sky:** zweite Adresse, zusammengeführte Liste.

## Tests

- **Server, mit dem echten Download-Code der Apps** (`core-maps`, `DefaultFetcher` und
  `Store`): Region vom Server installieren; Download abbrechen und fortsetzen; während
  eines Downloads eine neue Version veröffentlichen – der Download der alten endet
  vollständig und geprüft, der Katalog zeigt die neue.
- **Upload:** vollständig; abgebrochen und fortgesetzt; falscher Offset; beschädigte Datei
  wird beim `commit` abgelehnt und danach erneut hochgeladen; zu viele Bytes; ohne und mit
  falschem Schlüssel; zu wenig Platz; Namen und Pfade, die aus dem Ordner herausführen.
- **Bibliothek:** Katalog wird nach Verlust neu aufgebaut; alte Versionen und liegen
  gebliebene Uploads werden nach Ablauf gelöscht, vorher nicht.
- **Base:** Selbsttest mit echten Mausereignissen gegen einen Server auf demselben Rechner
  in einem Wegwerf-Ordner: Adresse eintragen, veröffentlichen, Zustand „aktuell“, neu
  veröffentlichen nach geänderter Version, entfernen, Server nicht erreichbar.
- **Kern:** zwei Quellen zusammenführen, eine Quelle fehlt, Routen fragen nur Base.
- **Von Hand durch den Nutzer:** echtes iPhone lädt eine Region vom neuen Server
  (Entwicklungsrechner, Heimnetz, `listen` auf der Heimnetz-Adresse), mit Unterbrechen und
  Fortsetzen. Das ist die Prüfung, die Weg B verlangt.

## Dem Bauenden überlassen

- Wahl der Bibliotheken neben Axum (Dateiauslieferung selbst oder über `tower-http`,
  TOML-Leser, Protokollierung), solange der musl-Bau geht.
- Genaue JSON-Formen der Antworten unter `/api/v1` und der Fehler.
- Grenzen für Verbindungen und Wartezeiten.
- Aufteilung in Module und wo der Upload-Client liegt (`core-app` oder eigenes Crate).
- Wortlaut der Texte in Base, Trail und Sky (deutsch, im Stil der vorhandenen).

## Offene Punkte für später

- Surface einrichten (Debian, VPN, Dienst), sobald das Gerät bereit ist.
- Mit den Konten: Anmeldung, TLS, Datenbank, und die Frage, ob andere Nutzer ins VPN
  kommen oder der Server offen ins Internet geht.
- Teil 2 (Zerlegung, Neubau) und Teil 3 (Standort-Abfrage, Update-Prüfung).
