# ZeroGrid

ZeroGrid ist ein Ökosystem für draußen, das ohne Netz auskommt: Karten, Routen, Touren und
Flüge liegen auf den eigenen Geräten, und was die Geräte austauschen, läuft über das eigene
Heimnetz oder einen eigenen Server. Es ist ein privates Projekt ohne Cloud-Dienst und ohne
Konto bei einem Anbieter.

## Die Teile

| Teil | Wofür | Plattform | Dokument |
|---|---|---|---|
| **ZeroGrid Base** | Planen am großen Bildschirm, Touren und Flugbuch, Statistik, Ausrüstung und Packlisten; baut die Offline-Karten und verteilt sie | Desktop (Linux) | [docs/BASE.md](docs/BASE.md) |
| **ZeroGrid Trail** | Karte, Routenplanung, Führung und Aufzeichnung für Rad, Longboard, MTB, Wandern und Skitouren; Nachrichten | iPhone, Android im Aufbau | [docs/TRAIL-IOS.md](docs/TRAIL-IOS.md), [docs/TRAIL-ANDROID.md](docs/TRAIL-ANDROID.md) |
| **ZeroGrid Sky** | Flugcomputer für Gleitschirme: Vario, Aufzeichnung, Flugkarte, Lufträume, Thermikhilfen | iPhone | [docs/SKY.md](docs/SKY.md) |
| **ZeroGrid Server** | Kartenbibliothek, Konten, Abgleich zwischen den Geräten und Nachrichten, zu Hause betrieben | Linux | [docs/SERVER.md](docs/SERVER.md) |

So greifen sie ineinander:

- **Karten:** Base baut Regionspakete aus OpenStreetMap und Höhendaten. Trail und Sky laden sie
  im WLAN von Base oder über das eigene VPN vom Server und zeigen sie danach ohne Netz.
- **Touren und Flüge:** Trail zeichnet Touren auf, Sky Flüge. Beide kommen im Heimnetz direkt zu
  Base oder über ein Konto am Server auf alle eigenen Geräte.
- **Ohne Server** gehen Karten, Touren und Flüge im Heimnetz genauso. Konten, der Abgleich von
  unterwegs und Nachrichten brauchen ihn.

## Stand (Dezember 2026)

- **Base:** Offline-Karte (Sommer- und Winterstil, Hangneigung, Höhenlinien, Lufträume),
  Routenplanung ohne Netz, Touren, Flugbuch, Statistik, Ausrüstung und Packliste; Fotobücher,
  Fotokalender und Jahresrückblicke mit KI auf dem eigenen Rechner; baut Regionen, gibt sie im
  Heimnetz frei, nimmt Touren von Trail und Flüge von Sky an.
- **Trail für iOS:** Karte, Routenplanung und Führung ohne Netz, Aufzeichnung von Touren
  mit geschätzter Energie, Nachrichten mit Anhängen und Live-Standort, Sprachanrufe,
  auch bei geschlossener App.
- **Trail für Android:** Die erste Stufe (die Karte) ist gebaut, die weiteren folgen.
- **Sky:** Vario mit Ton, Aufzeichnung als IGC, Flugkarte mit Lufträumen und Warnungen,
  Gleitzahl, Wind und Landepunkt, Thermikkarte, Thermikassistent und Thermikpunkte. Bisher wenig
  im Flug erprobt; **kein zertifiziertes Instrument**.
- **Server:** läuft zu Hause und ist über ein eigenes VPN erreichbar: Kartenbibliothek, Konten,
  Abgleich von Touren, Routen und Flügen, Nachrichten.

Flugbuch und Statistik sind eine eigene Auswertung und kein amtlicher Nachweis. Die
Luftraumdaten sind zum Lernen gedacht; für den Flug gelten die amtlichen Karten und NOTAMs.

## Schnellstart: Base auf Linux

```sh
(cd apps/base/ui && pnpm install && pnpm build)   # Oberfläche, wird in die App eingebettet
cargo run --release -p zerogrid-base
```

Was vorher zu installieren ist (Rust, Node.js, pnpm, Systempakete) und wie es ohne die
Routing-Engine Valhalla geht, steht in [docs/ENTWICKELN.md](docs/ENTWICKELN.md). Eine Karte gibt
es erst mit einer Region: [docs/BASE.md, Offline-Karten](docs/BASE.md#offline-karten).

Die anderen Teile haben ihre eigene Anleitung: Trail für
[iOS](docs/TRAIL-IOS.md) und [Android](docs/TRAIL-ANDROID.md), Sky in
[docs/sky/ios-test.md](docs/sky/ios-test.md), der Server in
[docs/SERVER.md](docs/SERVER.md).

## Dokumente

**Bedienung und Betrieb**

| Dokument | Inhalt |
|---|---|
| [docs/BASE.md](docs/BASE.md) | Base: Oberfläche, Daten und Backup, Touren, Fotos, Fotoordner und Personen, Flugbuch, Statistik, Ausrüstung, Packliste, Offline-Karten und Regionen, Freigabe im Heimnetz, Routenplanung |
| [docs/TRAIL-IOS.md](docs/TRAIL-IOS.md) | Trail auf dem iPhone: Bedienung, Bau und Installation |
| [docs/TRAIL-ANDROID.md](docs/TRAIL-ANDROID.md) | Trail auf Android: Stand, Bau und Installation |
| [docs/SKY.md](docs/SKY.md) | Sky: Instrumente, Karte, Lufträume, Thermikassistent, Thermikpunkte, was Netz braucht |
| [docs/SERVER.md](docs/SERVER.md) | Server: Bau, Konfiguration, Dauerbetrieb mit VPN, Konten, Abgleich, Sicherung, Schnittstelle |
| [docs/KOMMANDOZEILE.md](docs/KOMMANDOZEILE.md) | Werkzeuge für die Kommandozeile (Statistik, Regionen, Testprogramme) |

**Hintergrund**

| Dokument | Inhalt |
|---|---|
| [docs/ALGORITHMEN.md](docs/ALGORITHMEN.md) | wie Statistik, Höhenmeter, Hangneigung, Routen und die Flugwerte von Sky berechnet werden |
| [docs/DATENQUELLEN.md](docs/DATENQUELLEN.md) | Kartendaten, Lizenzen, Attribution, verwendete Software |
| [docs/MESSPROTOKOLL.md](docs/MESSPROTOKOLL.md) | Startzeit, CPU, Speicher, Bildrate, Rechenzeiten |
| [PLAN.md](PLAN.md) | Architektur, Entscheidungen, Meilensteine, Risiken |

**Entwicklung**

| Dokument | Inhalt |
|---|---|
| [docs/ENTWICKELN.md](docs/ENTWICKELN.md) | Voraussetzungen, Bauen, Tests und Prüfungen, Selbsttests von Base, Aufbau des Repositorys |
| [apps/sky/CLAUDE.md](apps/sky/CLAUDE.md) | Sky: Aufbau, Arbeitsweise, Befehle und Selbsttests |
| [design/README.md](design/README.md) | gemeinsame Farben, Abstände und Bausteine der Apps |
| `docs/superpowers/` | Entwürfe (`specs/`) und Umsetzungspläne mit Testergebnissen (`plans/`) je Vorhaben |

## Daten und Lizenzen der Quellen

Die Karten beruhen auf OpenStreetMap (ODbL) und offenen Höhendaten, die Lufträume auf openAIP
(CC BY-NC 4.0), Thermikkarte und Thermikpunkte auf thermal.kk7.ch (CC BY-NC-SA 4.0). Die
letzten beiden erlauben nur nicht-kommerzielle Nutzung. Alle Quellen, ihre Bedingungen und die
Regeln, an die sich die Apps beim Abrufen halten, stehen in
[docs/DATENQUELLEN.md](docs/DATENQUELLEN.md).
