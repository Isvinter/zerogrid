# ZeroGrid

Offline-Ökosystem für draußen, mit drei Apps in einem Repository:

- **ZeroGrid Base** (`apps/base`, Desktop): Planung, Karten bauen und für die mobilen Apps bereitstellen.
- **ZeroGrid Trail** (`apps/trail`, iOS; `apps/trail-android`, Android, im Aufbau): Karte und Routenplanung für Rad, Longboard, MTB, Wandern und Skitouren.
- **ZeroGrid Sky** (`apps/sky`, iOS): Flugcomputer für Gleitschirme, siehe [ZeroGrid Sky](#zerogrid-sky).

Dazu kommt der **ZeroGrid Server** (`apps/server`) für zu Hause: Kartenbibliothek, Konten, Abgleich
und Nachrichten, siehe [ZeroGrid Server](#zerogrid-server).

| Dokument | Inhalt |
|---|---|
| [PLAN.md](PLAN.md) | Architektur, Entscheidungen, Meilensteine, Risiken |
| [docs/ALGORITHMEN.md](docs/ALGORITHMEN.md) | wie Statistik, Höhenmeter, Hangneigung, Routen und die Flugwerte von Sky berechnet werden |
| [docs/DATENQUELLEN.md](docs/DATENQUELLEN.md) | Kartendaten, Lizenzen, Attribution, verwendete Software |
| [docs/MESSPROTOKOLL.md](docs/MESSPROTOKOLL.md) | Startzeit, CPU, Speicher, Bildrate, Rechenzeiten |

**Stand (Dezember 2026):**

- **Base** (Desktop, Linux): Offline-Karte aus Regionen (Sommer- und Winterstil, Hangneigung,
  Höhenlinien, Lufträume), Routenplanung ohne Netz, [Touren](#touren), [Flugbuch](#flugbuch),
  [Statistik](#statistik), [Ausrüstung](#ausrüstung) und [Packliste](#packliste); baut Regionen
  und gibt sie im Heimnetz frei, nimmt Touren von Trail und Flüge von Sky an.
- **Trail** (iPhone): Karte, Routenplanung und Führung ohne Netz, Aufzeichnung von Touren,
  Nachrichten mit Anhängen und Live-Standort, siehe [iOS](#ios). Für Android ist die erste
  Stufe (die Karte) gebaut, siehe [Android](#android).
- **Sky** (iPhone): Vario mit Ton, Aufzeichnung als IGC, Flugkarte mit Lufträumen und
  Warnungen, Gleitzahl, Wind und Landepunkt, Thermikkarte, Thermikassistent und Thermikpunkte,
  siehe [ZeroGrid Sky](#zerogrid-sky). Bisher wenig im Flug erprobt.
- **Server** (zu Hause, erreichbar über ein VPN): Kartenbibliothek, Konten, Abgleich von Touren,
  Routen und Flügen zwischen den Geräten, Nachrichten.

Alle Apps arbeiten draußen ohne Netz; was Netz braucht, steht jeweils dabei.

## Voraussetzungen (Ubuntu 24.04 / 26.04)

```sh
sudo apt install build-essential curl git pkg-config \
  libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev \
  libssl-dev libxdo-dev \
  clang cmake libboost-dev libprotobuf-dev protobuf-compiler zlib1g-dev   # für Valhalla (Routing)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust ≥ 1.90
# Node.js ≥ 22 und pnpm ≥ 10 für das Frontend:
curl -fsSL https://get.pnpm.io/install.sh | sh -
```

Für GPS-Hardware zusätzlich `sudo apt install gpsd` (optional; ohne Empfänger genügt die
GPX-Simulation).

Die Routing-Engine Valhalla (C++) wird beim ersten Bauen mitkompiliert (einige Minuten).
Ohne die Valhalla-Pakete baut die App mit `--no-default-features`; dann gibt es nur manuelle
Routen (gerade Linien mit Höhenprofil).

## Bauen und starten

```sh
(cd apps/base/ui && pnpm install && pnpm build)   # Frontend, wird in die App eingebettet
cargo run --release -p zerogrid-base
cargo run --release -p zerogrid-base --no-default-features   # ohne Valhalla
```

Nach Änderungen am Frontend `pnpm build` wiederholen. Die rechenbaren Teile der Oberfläche
(Breite der Seitenleiste, Marke und Aktionen einer Region) prüft ohne Bauen und ohne Fenster:

```sh
node --test apps/base/ui/tests/*.test.mjs
```

In der App wählt die Leiste links einen von sechs Bereichen (Planen, Touren, Statistik,
Ausrüstung, Karten, Einstellungen), jeder mit Symbol und Namen
(„Einstellungen“ heißt dort „Einstell.“ und „Ausrüstung“ „Packen“, wenn das ganze Wort unter dem
Symbol keinen Platz hat).
Base startet immer mit „Touren“. Unter „Einstellungen“ steht in der Leiste der Name der
angemeldeten Person; ein Klick darauf öffnet **Einstellungen → Konto**, dort steht auch
„Abmelden“. „Karten“ und „Einstellungen“ sind Übersichten aus Zeilen; jede Zeile
öffnet ihre Seite, „‹ Karten“ bzw. „‹ Einstellungen“ führt zurück. „Statistik“ zeigt die Zahlen der
Touren und, wenn das Konto Flüge hat, auf einem eigenen Reiter die der Flüge; ein Rekord öffnet
seine Tour bzw. seinen Flug in „Touren“.

Die Seitenleiste lässt sich an ihrem rechten Rand ziehen, zwischen 280 px und der halben
Fensterbreite (mit dem Rand im Fokus auch mit den Pfeiltasten, `Home` stellt zurück). Ein
Doppelklick auf den Rand stellt die Standardbreite von 340 px her; Base merkt sich die Breite.
Je Ansicht ist höchstens ein Knopf grün hinterlegt: die Hauptaktion.

**Listen** (Regionen, Routen): Ein Klick wählt eine Zeile, unten in der Seitenleiste erscheint
dann eine Leiste mit ihrem Namen, der Hauptaktion, bis zu zwei weiteren Aktionen und „⋯“ für
Seltenes und Löschen. Ein zweiter Klick auf die Zeile oder `Escape` nimmt die Auswahl zurück.
Was gerade läuft (Laden, Hochladen, Bauen), zeigt seinen Fortschritt mit „Abbrechen“ in der
Zeile selbst. Touren und Flüge sind die Ausnahme: Ein Klick öffnet sie.

Die Karte gehört allen Bereichen: geplante Route und laufende Aufzeichnung sind
überall zu sehen, Suchtreffer nur in „Planen“, die Tracks der gewählten und der angehakten
Touren nur in „Touren“.
Kartenstil, Hangneigung und Legende stehen im Menü **Kartenansicht** oben links auf der Karte.

- **Planen** – Suche mit „Route hierher“ und **Route planen**: Profil wählen, „Wegpunkte
  setzen“, in die Karte klicken (siehe [Routenplanung](#routenplanung)). Wer den Bereich
  verlässt, beendet das Setzen von Wegpunkten.
- **Touren** – Liste (neueste zuerst; Häkchen blenden weitere Touren auf der Karte
  ein: die gewählte ist violett, die anderen haben andere Farben, alle einen weißen Rand). Ein
  Klick öffnet die Tour an Stelle der Liste: oben „‹“ (zurück zur Liste), der Name (zum
  Umbenennen hineinklicken) und „⋯“ mit „Löschen“; darunter Sportart (bei Touren eine Auswahl) · Datum · Person (bei Flügen
  der Pilot, sonst das angemeldete Konto), vier Kacheln mit Strecke, Aufstieg, Dauer und Tempo
  (bei Flügen Flugzeit, Höchster Punkt, Höhenunterschied, Strecke), eingeklappt „Alle Werte“,
  die Reiter **Fotos (n)**, **Notizen** und **Abschnitte** (ein Klick hebt einen Abschnitt auf
  der Karte hervor; bei Flügen steht **Flugbuch** davor) und unten „Als GPX exportieren …“.
  Rückfragen zu empfangenen Touren und zu Flügen stehen über der Liste und über einer offenen
  Tour. „Importieren …“ oder Dateien auf das Fenster ziehen: Tourpakete aus
  Trail (ZIP), GPX-Dateien und Fotos in die gewählte Tour. Ein zweiter Import desselben Pakets
  übernimmt nur neue Fotos und Notizen. Die Fotos aller angezeigten Touren (der gewählten und der
  angehakten) stehen als Pins auf der Karte (die Fotos einer Pause an einem Pin, nahe Pins je
  nach Zoom zusammengefasst; die Maus über einem Pin zeigt Vorschaubilder),
  die der gewählten Tour auch im Filmstreifen unter der Karte und im Reiter „Fotos“. Ein Klick öffnet das Foto groß
  rechts neben der Karte; die Pfeile oder die Pfeiltasten blättern, Escape schließt, der
  Papierkorb löscht nach Rückfrage. Notizen lassen sich lesen, anhören, transkribieren
  und bearbeiten (siehe [Touren](#touren)). Liegt der Track in einer installierten Region, erscheinen zusätzlich Auf- und Abstieg mit Höhen aus dem
  Geländemodell („Gelände“) – GPS-Höhen rauschen; der Track selbst bleibt unverändert.
  Auch die Flüge stehen hier: IGC-Dateien importieren, Flüge von Hand eintragen, nach „Flüge“ und
  Zeitraum filtern, Summe ansehen (siehe [Flugbuch](#flugbuch)).
- **Karten** – drei Zeilen: **Meine Karten** (Regionen herunterladen, anzeigen, aus- und
  einblenden, löschen, auf den eigenen Server veröffentlichen; darunter „Nur auf dem Server“ und
  eingeklappt der Katalog), **Neue Karte bauen** (Gebiet auf der Karte wählen, Vorlage, bauen)
  und **Lufträume** (siehe [Offline-Karten](#offline-karten) und
  [Auf den Server veröffentlichen](#auf-den-server-veröffentlichen)).
- **Einstellungen** – oben **Konto** und **Verbindungen**, an derselben Stelle wie in Trail und
  Sky. „Verbindungen“ hat zwei Karten: **Server** (Adresse, Schlüssel, Zustand) und **Geräte im
  Heimnetz** (Freigabe, „Gerät verbinden“, gekoppelte Geräte; siehe
  [Im Heimnetz freigeben](#im-heimnetz-freigeben)). Jede Karte sagt in einem Satz, wofür sie da
  ist, und zeigt ihren Zustand („● verbunden“, „○ nicht verbunden“). Es gibt zwei Codes zum
  Scannen: „Gerät verbinden“ („im Heimnetz, ohne Server“) und unter **Konto** „Gerät
  hinzufügen“ („am Konto, über den Server“); jeder Dialog sagt im ersten Satz, wofür sein Code
  ist, und nennt am Ende den anderen.
- **Einstellungen → Erweitert**
  - **Aufzeichnung → Start / Pause / Fortsetzen / Stopp.** Jeder Punkt wird sofort
    gespeichert. Wird die App während einer Aufzeichnung beendet, bietet sie beim nächsten
    Start „Fortsetzen“ oder „Abschließen“ an. Solange eine Aufzeichnung läuft oder
    unterbrochen ist, trägt das Symbol der Einstellungen einen Punkt, und die Zeile
    „Erweitert“ sagt es.
  - **Position → „GPX-Simulation …“** spielt eine GPX-Datei als GPS-Empfänger ab (1× bis
    100×). Beispiele liegen in `fixtures/gpx/real/`.
- **Einstellungen → Spracherkennung** – zeigt, ob `whisper-cli` und das Sprachmodell da sind,
  lädt das Modell und stellt die Sprache ein (siehe [Touren](#touren)).
- **Einstellungen → Über ZeroGrid** – Attribution der installierten Regionen und der
  Software.

Die Daten liegen unter `~/.local/share/de.zeibig.zerogrid.base/`: Datenbank `outdoor.sqlite`,
Kartenregionen in `regions/`, Beschreibungen der in der App gebauten Regionen in
`region-defs/`, das Protokoll des letzten Baus je Region in `region-build/<id>/build.log`,
Fotos und Sprachnotizen in `media/`, die originalen IGC-Dateien der Flüge in `flights/`, das
Sprachmodell in `models/`.

**Backup:** Base beenden und den **ganzen** Datenordner kopieren. Datenbank, `media/` und
`flights/` gehören zusammen, auch beim Zurückspielen. Beim Öffnen entfernt Base von den
Originalen nur die, deren Flug in der Datenbank als gelöscht steht, außerdem eigene unfertige
Zwischendateien in `flights/`. Originale, die die Datenbank nicht kennt, bleiben;
importiert man eine solche Datei noch einmal, kommt ihre Aufzeichnung als neuer Flug zurück,
ohne die früheren Einträge, Fotos und Notizen (überschneidet er sich mit einem anderen Flug, fragt Base
vorher, ob es derselbe ist). Eine Ausnahme: Wird nur eine
ältere Datenbank zurückgespielt, in der ein Flug noch als gelöscht steht, den man später durch
einen neuen Import wieder angelegt hat, entfernt Base beim Öffnen sein Original. Ab Schema 8 kann
eine ältere Version von Base die Datenbank nicht mehr öffnen. Vorsicht nach dem Empfang von
Flügen aus Sky: Das Schema bleibt dasselbe, aber eine ältere Version von Base kann gespeicherte
Übertragungen von Flügen womöglich nicht lesen. Solange Flüge von Sky noch übertragen werden oder
in Base auf eine Antwort warten, also nicht zu einer älteren Version von Base zurückkehren.

| Umgebungsvariable | Wirkung |
|---|---|
| `OUTDOOR_DATA_DIR=<ordner>` | anderes Datenverzeichnis (z. B. zum Testen) |
| `OUTDOOR_FPS_PROBE=1` | bewegt die Karte 10 s, gibt Bildraten als JSON aus, beendet die App |
| `OUTDOOR_STARTUP_PROBE=1` | gibt aus, wann die Seite bereit und die Karte gezeichnet war, beendet die App |
| `OUTDOOR_SELFTEST=<datei.gpx>` | bedient die Oberfläche selbst unter **Einstellungen → Erweitert** (Simulation, Start, Pause, Fortsetzen, Stopp, der Wert der Zeile „Erweitert“), gibt das Ergebnis als JSON aus, beendet die App; `OUTDOOR_SELFTEST_SPEED=<faktor>` stellt das Tempo der Simulation ein (Standard 100) |
| `OUTDOOR_SELFTEST_SHELL=1` | öffnet jeden Bereich über die Leiste, prüft Anzeige und Layout, dass die Karte dem aktiven Bereich gehört (Wegpunkte, Gebietswahl, Suchtreffer, Track), das Kartenmenü und den Kontrast, die Breite der Seitenleiste (Ziehen am Rand mit Grenzen, Loslassen über der Karte, Doppelklick, Pfeiltasten und `Home`, gespeichert, ein ungültiger gespeicherter Wert nach dem Neuladen), die Beschriftung der Leiste, die drei Zeilen von „Karten“ mit ihren Unterseiten und „‹ Karten“, dass Base mit „Touren“ startet, je Bereich und Unterseite höchstens eine Hauptaktion in Akzent (`primary_per_view`, ohne „Konto“) und kein Layoutfehler bei 280 px, 340 px und halber Fensterbreite, eingestellt durch Ziehen am Rand (`layout_at_widths`), gibt das Ergebnis als JSON aus, beendet die App |
| `OUTDOOR_SELFTEST_TOURS=<tourpaket.zip>` | importiert das Tourpaket in „Touren“ zweimal, prüft Liste (keine Verdopplung, keine Rückfrage), die offene Tour an Stelle der Liste (Zeile unter dem Namen, vier Kacheln, „Alle Werte“, Reiter „Fotos (n)“ mit Raster in drei Spalten und „+ Foto hinzufügen“, keine Hauptaktion in Akzent, „‹“ zurück, der Fokus auf „‹“ und danach auf der Zeile der Tour), Abschnitte mit Pause, Hervorhebung, Linie auf der Karte und dass sie in „Planen“ verschwindet, Filmstreifen, Foto-Pins (Pause als ein Pin, Zusammenfassen beim Herauszoomen, auch nach Wechsel des Kartenstils), große Fotoansicht neben der Karte mit Blättern, Hover-Fenster mit echter Maus, Löschen eines Fotos und die Tasten (Pfeiltasten am Rand der Seitenleiste blättern nicht, `Escape` schließt erst das Menü „⋯“, dann das Foto), Notizen (Liste, Pins, Abspielen, Transkribieren, „Audio löschen“, neue Notiz, Speichern, Löschen) und „Spracherkennung“, Farben und Rand der Touren und die Legende, die Größe der Fotoansicht (auch nach dem Neuladen der Seite), löscht die Tour und legt sie nach der Rückfrage neu an, gibt das Ergebnis als JSON aus, beendet die App (z. B. `fixtures/tours/zugspitze-mini.zip`). Dazu gehört `OUTDOOR_WHISPER=apps/base/src-tauri/tests/fixtures/fake-whisper.sh` und eine leere Datei `models/ggml-large-v3-turbo.bin` im Datenordner. Mit `OUTDOOR_WHISPER=/nonexistent` prüft der Test stattdessen, dass „Transkribieren“ ausgegraut ist und die Einstellungen den Grund nennen. Ohne Modelldatei lädt er das Modell über die Einstellungen (einmal abgebrochen, einmal ganz), aber nur, wenn `OUTDOOR_WHISPER_MODEL_URL` auf einen (langsamen) Testserver auf diesem Rechner zeigt (`127.0.0.1`, `[::1]` oder `localhost`). Sonst lädt er nichts, meldet `skipped` und prüft, dass „Transkribieren“ ausgegraut ist. **Dieser Test ändert und löscht Touren.** Er läuft deshalb nur, wenn `OUTDOOR_DATA_DIR` und `OUTDOOR_DATA` gesetzt sind und keiner der beiden Ordner zu den echten Daten gehört (auch nicht über Links). Sonst meldet die App `ok: false` mit dem Grund und beendet sich mit Code 1, bevor sie Daten öffnet, z. B. `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" …` |
| `OUTDOOR_SELFTEST_CLOSE=<tourpaket.zip>;<modus>` | tippt in eine Notiz und schließt sofort das Fenster; die App muss sich selbst beenden, der Text steht danach in der Datenbank. Modi: `saved`, `recording` (während einer Aufzeichnung), `hang` (Speichern hängt: schließt nach etwa 3 s), `fail` (Speichern scheitert: bleibt einmal offen, der zweite Versuch nach über 5 s schließt), `again` (jeder neue Fehler hält das Fenster einmal offen; in der Datenbank steht am Ende „Zweiter Text“), `blocked` (die Oberfläche hängt: schließt 5 s nach dem ersten Versuch von selbst; nur mit `OUTDOOR_BUILD_SCRIPT=crates/region-builder/tests/fixtures/fake-build.sh`, weil dabei ein Bau läuft, der aufgeräumt werden muss), `wait` (tippt weiter, bis das Fenster von außen geschlossen wird). Dazu kommen drei Modi für das Flugbuch; `flight` und `flight_fail` lesen die ZIP nicht, `flight_times` nimmt nur ihren Pfad, um `fixtures/flights/` zu finden (sie muss in `fixtures/tours/` liegen): `flight` (trägt einen Flug von Hand ein, tippt Startplatz und Namen und schließt sofort; beides steht danach in der Datenbank), `flight_fail` (dasselbe mit nur dem Startplatz, aber das Speichern scheitert: das Fenster bleibt einmal offen und sagt es, der zweite Versuch nach über 5 s schließt) und `flight_times` (importiert `fixtures/flights/gaggle.igc`, tippt neue Zeiten für Start und Landung der Aufzeichnung, ohne „Zeiten ändern“ zu drücken, und verlässt den Flug: das Fenster bleibt einmal offen und nennt den Flug; nach einer neuen Eingabe noch einmal, dann schließt der nächste Versuch; gespeichert bleiben die alten Zeiten). Für die Ordner gilt dasselbe wie bei `OUTDOOR_SELFTEST_TOURS` |
| `OUTDOOR_SELFTEST_FLIGHTS=<ordner>` | `fixtures/flights`: importiert die IGC-Dateien des Ordners in „Touren“, geht durch Liste, Filter, Summe, Startwert, Rückfragen nach demselben Flug, Aufzeichnungen eines Flugs (wählen, trennen, Zeiten ändern), Flüge von Hand („Speichern“ ist dabei die einzige Hauptaktion), unbestätigte Flüge, einen geöffneten Flug (Flugbuch zuerst, vier Kacheln des Flugs, keine Hauptaktion in Akzent), die Rückfragen über einem offenen Flug, den Bereich unter der Karte, „IGC speichern …“ und das Löschen samt Neuanlegen durch erneuten Import, lädt dabei die Seite neu, gibt das Ergebnis als JSON aus, beendet die App. Das Foto `fixtures/tours/src/a.jpg` gehört dazu. **Dieser Test ändert und löscht Flüge und Touren und legt Dateien im Datenordner an.** Er braucht deshalb eigene Datenordner: Er läuft nur, wenn `OUTDOOR_DATA_DIR` und `OUTDOOR_DATA` gesetzt sind und keiner der beiden Ordner zu den echten Daten gehört, sonst wie bei `OUTDOOR_SELFTEST_TOURS` mit `ok: false` und Code 1, z. B. `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_FLIGHTS=fixtures/flights …` |
| `OUTDOOR_SELFTEST_GEAR=1` | öffnet **Ausrüstung** mit einem Klick in der Leiste und prüft mit echten Maus- und Tastatureingaben: die leere Seite („Modul hinzufügen“ gesperrt), drei Gegenstände in drei Kategorien in fester Reihenfolge (einer ohne Gewicht mit „–“, einer „am Körper“, die gemerkte Kategorie), `Escape` auf einer Auswahlliste lässt das Formular offen, das Gewicht „1,2 kg“ und ein leerer Name bleiben mit dem Text des Fehlers im Formular, den Hinweis im Formular eines Moduls ohne Bedingung („in jeder Packliste dabei“), das Modul „MTB“ (drei Gegenstände, einer mit Anzahl 2, „610 g“, „ohne: Schlauch“) und ein Modul „nur von Hand“ (Sportart, Dauer und Höhe gesperrt; der Gegenstand zeigt „in 2 Modulen“), das Löschen eines Gegenstands in zwei Modulen (die Rückfrage nennt „2 Modulen“, die Module rechnen ohne ihn) und das Löschen eines Moduls, ein offenes Formular eines neuen Moduls, das einen inzwischen unter „Gegenstände“ angelegten Gegenstand anbietet und Name, Haken und Anzahl behält, die Anordnung der Seite und dass ein Wechsel des Kontos ein offenes Formular schließt und mit „Gegenstände“ neu liest (dass ein anderes Konto nichts davon sieht, prüft der Test `overview_is_per_account` in `core-app`). Gibt das Ergebnis als JSON aus, beendet die App. Er legt Einträge an und braucht deshalb eigene Datenordner wie `OUTDOOR_SELFTEST_FLIGHTS`, z. B. `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_WHISPER=/nonexistent OUTDOOR_SELFTEST_GEAR=1 …`. Danach zeigen `OUTDOOR_SNAPSHOT_STYLE=window:gear`, `window:gear-modules` und `window:gear-module-form` im selben Datenordner die Seite |
| `OUTDOOR_SELFTEST_PACK=1` | plant in **Planen** über die Oberfläche eine Route aus zwei Punkten und speichert sie: mit einer installierten Region per MTB in deren Mitte, ohne Region mit „Manuell“ (gerade Linien, die Route liefert dann keine Sportart; der Bericht nennt in `pack_route_way`, welcher Weg lief). Öffnet dann ihre **Packliste** über die Leiste und prüft mit echten Maus- und Tastatureingaben: ohne Module den Hinweis und „Zur Ausrüstung“; mit fünf Gegenständen und vier Modulen (über den Kern angelegt) „Basis“ von selbst an und noch nichts gespeichert, mit MTB „Regenjacke, Helm, 2 × Schlauch“ (Quellen „Basis, MTB“, „Rucksack 310 g · gesamt 610 g“, „ohne: Schlauch“, „0 von 3 gepackt“), „Mehrtagestour mit Zelt“ (Modul „Zelt“ von selbst) und zurück, ein Modul „nur von Hand“, Abhaken („2 von 4 gepackt“, zehn schnelle Klicks auf ein Kästchen enden wie im Kern), Streichen und Zurückholen (der Fokus geht zum „ד der nächsten Zeile, sonst der davor), Hinzufügen aus der Ausrüstung und eines neuen Gegenstands („von Hand“), ein Klick auf einen inzwischen gelöschten Gegenstand im Hinzufügen-Feld (er verschwindet daraus, keine Meldung), ein in **Ausrüstung** geändertes Modul (die Haken bleiben), die Anordnung der Seite, „Haken zurücksetzen“ und „Packliste entfernen“ mit ihren Rückfragen, ein Klick in die Karte bei offener Packliste (er ändert die Route nicht, das Setzen von Wegpunkten ist beendet), eine beschädigte Packliste (nur der Hinweis und „Packliste entfernen“, danach eine frische Liste) und eine Route, die gelöscht wird, während ihre Packliste offen ist (zurück nach „Planen“ ohne Fehlermeldung). Gibt das Ergebnis als JSON aus, beendet die App. Er braucht eigene Datenordner wie `OUTDOOR_SELFTEST_GEAR`, z. B. `T=$(mktemp -d); mkdir -p "$T/regions"; cp -r data/template-test/cusco-urlaub "$T/regions/"; OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_WHISPER=/nonexistent OUTDOOR_SELFTEST_PACK=1 …`. Mit `OUTDOOR_SNAPSHOT` steht der Bericht im Protokoll (`[ui:info]`), und das Bild zeigt die Seitenleiste im Zustand von `OUTDOOR_SELFTEST_PACK_SHOT`: `fresh` (frisch geöffnet), `modules` (Module angehakt), `ticked` (zwei abgehakt), `removed` (Gestrichene offen), `add` (Hinzufügen offen) oder `list` (die volle Liste, Standard) |
| `OUTDOOR_SELFTEST_STATS=<tourpaket.zip>;<ordner>` | `fixtures/tours/zugspitze-mini.zip;fixtures/flights`: importiert das Tourpaket (eine Tour von 2027), `../gpx/synthetic_two_segments.gpx` von dort aus (eine Tour von 2024) und die IGC-Dateien des Ordners in „Touren“, liest die Strecke jeder Tour in ihrer offenen Ansicht und die Summenzeile der Flüge, öffnet **Statistik** mit einem Klick in der Leiste und prüft mit echten Mausereignissen: „Gesamt“ (Balken je Jahr, mindestens einer gefüllt, Distanz gleich der Summe der Strecken, zwei Touren, Wandern unter „Sportarten“, Zahl und Einheit getrennt in den Kacheln), „4 Wochen“ (28 Balken), das Jahr mit „‹“ zurück bis 2024 (dort „‹“ gesperrt, gefüllter Balken, Vorjahr unter den Kacheln), Messgröße „Distanz“ (die Seite bleibt gefüllt), die Anordnung der Seite, „Längste Tour“ öffnet die Tour in „Touren“; dann den Reiter „Flüge“ (bis die Zahlen da sind, bleiben Hinweiszeile und Messgrößen die der Touren, dann steht „Eigene Auswertung, kein amtlicher Flugnachweis“ darüber), Zahl der Flüge bei „Gesamt“ gleich der Summenzeile, einen Startwert über das Feld der Flugliste („davon 10 Startwert“ nur bei „Gesamt“, nicht im Jahr), den Wechsel zurück zu „Touren“ und „Größte Höhe“ (Datum vor dem Startplatz) öffnet den Flug; ein Klick auf eine Messgröße der Touren, während die Flüge noch laden, bleibt ohne Wirkung. Zuletzt stellt er im Reiter „Abschnitte“ der Tour aus dem Paket den letzten Abschnitt auf „Rad“ (die Tour zeigt dann „Gemischt“, die Statistik hat seine Distanz unter „Rad“ und so viel weniger unter „Wandern“) und im Kopf die ganze Tour auf „Skitour“ (alle Abschnitte außer der Pause). Gibt das Ergebnis als JSON aus, beendet die App. Er legt Touren und Flüge an und braucht deshalb eigene Datenordner wie `OUTDOOR_SELFTEST_FLIGHTS`, z. B. `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_WHISPER=/nonexistent OUTDOOR_SELFTEST_STATS='fixtures/tours/zugspitze-mini.zip;fixtures/flights' …`. Danach zeigt `OUTDOOR_SNAPSHOT_STYLE=window:stats` im selben Datenordner die gefüllte Seite |
| `OUTDOOR_SELFTEST_FLIGHTMAP=<ordner>` | `fixtures`: kopiert die Region `mini` und die erfundenen Lufträume `fixtures/flights-map/sylvenstein-test.txt` in den Datenordner, prüft die Regeln der automatischen Flugkarte, den Hinweis „Noch keine Lufträume geladen“, das Zeichnen der Lufträume, das Fenster nach einem Klick in die Kontrollzone (ohne die Kategorie `other`), dass in „Planen“ der Wegpunkt vor dem Fenster gilt, und die automatische Umschaltung beim Wählen eines Flugs in „Touren“ (zurück in „Karten“, kein Wechsel außerhalb der Regionen, Wahl von Hand gewinnt, Schalter aus), gibt das Ergebnis als JSON aus, beendet die App. Es lädt nichts aus dem Netz. Er legt Flüge und Dateien im Datenordner an und braucht deshalb eigene Datenordner wie `OUTDOOR_SELFTEST_FLIGHTS`, z. B. `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_FLIGHTMAP=fixtures …` |
| `OUTDOOR_WHISPER=<programm>` | anderes Programm statt `whisper-cli` aus dem PATH |
| `OUTDOOR_WHISPER_MODEL_URL=<url>` | andere Adresse für den Download des Sprachmodells (Tests) |
| `OUTDOOR_SELFTEST_REGIONS=<katalog>` | unter **Karten → Meine Karten**: wählt die erste Region des Katalogs (Leiste mit „Herunterladen“), lädt sie (Fortschritt und „Abbrechen“ in der Zeile), prüft die Karte und die Leiste („Anzeigen“, im „⋯“-Menü „Ausblenden“ und „Löschen“), dass Auswahl und offenes Menü ein Neuzeichnen der Liste überstehen, bedient „⋯“ mit der Tastatur (Enter öffnet es mit dem Fokus auf dem ersten Eintrag, Pfeiltasten, `Home` und `End` wandern, `Escape` und `Tab` schließen und geben den Fokus an „⋯“ zurück), blendet die Region über „⋯“ mit Pfeiltasten und Enter aus („ausgeblendet“, Karte ohne Offline-Quellen) und wieder ein, löscht sie nach der Rückfrage (der Fokus steht danach in der Liste), nimmt die Auswahl mit einem zweiten Klick und mit `Escape` zurück, gibt das Ergebnis als JSON aus, beendet die App |
| `OUTDOOR_SELFTEST_BUILD=<west>,<süd>,<ost>,<nord>;<name>[;urlaub]` | wählt unter **Karten → Neue Karte bauen** das Gebiet über die Oberfläche, mit `;urlaub` die Vorlage Urlaub (sonst Outdoor), baut und installiert es, gibt das Ergebnis als JSON aus, beendet die App |
| `OUTDOOR_REPO=<ordner>` | Projektordner mit `scripts/build-region.sh` für „Region bauen“ (Standard: der Ordner, aus dem die App gebaut wurde) |
| `OUTDOOR_BUILD_SCRIPT=<datei>` | anderes Bauskript (Tests, z. B. `crates/region-builder/tests/fixtures/fake-build.sh`) |
| `OUTDOOR_SELFTEST_ROUTE=<lat>,<lon>;<lat>,<lon>[;…]` | plant über die Oberfläche eine Wanderroute durch die Punkte, speichert sie, gibt das Ergebnis als JSON aus, beendet die App (zusammen mit `OUTDOOR_SNAPSHOT` zeigt das Bild die Route). Danach die Liste: keine Knöpfe in der Zeile, ein Klick wählt nur (Leiste mit „Laden“ als einziger Hauptaktion, „⋯ → Löschen“), „Laden“ und Doppelklick laden, die Auswahl übersteht ein Neuzeichnen, `Escape` in einem Feld behält sie, sonst nimmt es sie zurück. Ab vier Punkten: letztes Teilstück MTB, Etappenende am zweiten Punkt über das Menü, danach „Letzten entfernen“ |
| `OUTDOOR_SELFTEST_SEARCH=<text>;<lat>,<lon>` | sucht um diesen Ort, prüft mit echten Mausereignissen Trefferpunkte, Einpassen und „Zurück“, geht durch „Route hierher“ (Auswahl, Anhängen, Warten auf GPS, Start antippen, gerade Linie), prüft, dass bei offener Trefferkarte „Route hierher“ die einzige Hauptaktion ist und danach wieder „Wegpunkte setzen“, und mit einer gespeicherten Route, dass bei jeder Kombination aus Auswahl bei „Route hierher“, Trefferkarte und gewählter Route genau ein Knopf in Akzent steht, nach der Reihe Auswahl – „Route“ – „Laden“ – „Wegpunkte setzen“ (`main_action_order`), gibt das Ergebnis als JSON aus, beendet die App |
| `OUTDOOR_SELFTEST_CONNECTIONS=1` | prüft mit echten Mausereignissen den Aufbau der Einstellungen: nur Zeilen („Konto“, „Verbindungen“, „Spracherkennung“, „Erweitert“, „Über ZeroGrid“), jede öffnet ihre Seite mit allen ihren Bedienelementen, „‹ Einstellungen“ führt zurück; die zwei Karten mit ihren Sätzen, „Gerät verbinden“ bei ausgeschalteter Freigabe (schaltet sie ein und öffnet den Code, der sagt, wofür er ist), die Zustände in Karte und Übersicht und dass es den QR-Code mit der bloßen Adresse nicht mehr gibt. Gibt das Ergebnis als JSON aus, beendet die App. Die Selbsttests geben auf Port 38765 frei, damit eine daneben laufende Base auf 8765 nicht stört |
| `OUTDOOR_SELFTEST_SHARE=1` | schaltet unter „Einstellungen → Verbindungen“ „Im Heimnetz freigeben“ per Klick ein, liest `catalog.json` und `routes.json` über die gezeigte Adresse, schaltet per Klick aus, prüft, dass nichts mehr antwortet, gibt das Ergebnis als JSON aus, beendet die App. Mit `OUTDOOR_SNAPSHOT` steht der Bericht im Protokoll (`[ui:info]`), und das Bild zeigt den Bereich der Freigabe statt der Karte |
| `OUTDOOR_SELFTEST_PUBLISH=<adresse>` | mit `OUTDOOR_SELFTEST_PUBLISH_KEY=<schlüssel>`: kopiert die Region `fixtures/regions/mini` in den Datenordner und bedient mit echten Mausereignissen **Einstellungen → Verbindungen → Server** und **Karten → Meine Karten** (Zeile wählen, Aktionen in der Leiste und unter „⋯“): Adresse und Schlüssel eintippen, „Verbindung prüfen“ (verbunden, Schlüssel nicht mehr zu sehen), „Veröffentlichen“ (Marke „nur hier“; sofort „Wartet …“ in der Leiste und kein „Löschen“ im Menü, dann „auf dem Server“), liest `catalog.json` des Servers, installiert `mini` mit höherer Version neu („Server hat ältere Version“), „Auf Server aktualisieren“ („auf dem Server“, der Katalog nennt die neue Version), „Vom Server entfernen“ unter „⋯“ mit Rückfrage („nur hier“), dann ein falscher Schlüssel („Schlüssel falsch“, die Aktion grau mit dem Grund) und Port 1 dieses Rechners („Server nicht erreichbar“); zuletzt veröffentlicht er, löscht die Region hier mit Rückfrage und entfernt sie unter „Nur auf dem Server“. Gibt das Ergebnis als JSON aus (ohne Adresse und Schlüssel), beendet die App. Er braucht einen laufenden `zerogrid-server` (siehe [Auf den Server veröffentlichen](#auf-den-server-veröffentlichen)) und eigene Datenordner wie `OUTDOOR_SELFTEST_FLIGHTS`, z. B. `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_PUBLISH=127.0.0.1:8770 OUTDOOR_SELFTEST_PUBLISH_KEY="$K" …`. Mit `OUTDOOR_SNAPSHOT` steht der Bericht im Protokoll (`[ui:info]`), und das Bild zeigt „Meine Karten“ mit der gewählten Region bei „Server hat ältere Version“ |
| `OUTDOOR_SELFTEST_TRANSFER=<tourpaket.zip>` | prüft Kopplung und Empfang mit einem zweiten „iPhone“ (eine zweite App im Unterordner `phone` des Datenordners) und einem „Sky“ (der Sender von Sky im Unterordner `sky`). Er schaltet dafür die Freigabe ein, gibt das Ergebnis als JSON aus (ohne Adressen, Schlüssel und Ordner), lässt die Freigabe aus und beendet die App. **Kopplung:** der echte Dialog „Gerät verbinden“ mit Code und Ablauf, der Name als Text, die Geräteliste, das Entfernen, und dass geschlossene oder bei „Freigabe aus“ offene Codes nicht mehr gelten. **Empfang:** die Tour in der Liste und die Meldung mit „Anzeigen“ (auch aus „Karten“); dass Bereich, Auswahl, Häkchen, Kartenausschnitt und offenes Foto bleiben; dass ein Text, der gerade in einer Notiz derselben Tour getippt wird (auch während er gespeichert wird und während die Tour geladen wird), mit Cursor und Fokus bleibt; fehlende Fotos; zwei Touren auf einmal. **Rückfragen:** Sie stehen über der Liste und über einer offenen Tour, ohne Dialog und ohne den Fokus zu nehmen; sie bleiben nach dem Neuladen der Seite und werden durch eine neuere ersetzt; ein doppelt geklicktes „Ja“ gibt genau eine Antwort, und beide Knöpfe sind sofort gesperrt; scheitert das „Ja“, weil der Ordner `media` schreibgeschützt ist, steht die Frage danach wieder da, und ein zweites „Ja“ geht. Die Tour und die Rückfragen stammen von dem „iPhone“, das dafür Fotos und Notizen ergänzt und Tracks ändert. **Flüge:** Danach koppelt sich der „Sky“ über den Dialog und sendet den erfundenen Flug `sky.igc`. Mit echten Mausereignissen öffnet „Anzeigen“ ihn unter „Flüge“ mit Höhenprofil (`flight_received`, `flight_shown`). Eine zweite Datei desselben Flugs wartet auf die Frage „derselbe Flug?“; „Anzeigen“ führt dorthin, und „Nein, eigener Flug“ wird geklickt (auch `flight_shown`). Dann wird der Flug gelöscht und noch einmal gesendet; die Frage „Neu anlegen?“ erscheint, und „Nein“ wird geklickt (`flight_question`). **Voraussetzungen:** das Foto `src/a.jpg` im Ordner der ZIP (bei `fixtures/tours/zugspitze-mini.zip` also `fixtures/tours/src/a.jpg`), die Datei `../flights/sky.igc` von dort aus (also `fixtures/flights/sky.igc`) und ein Benutzer, der in schreibgeschützte Ordner nicht schreiben kann, also nicht `root`. Für die Ordner gilt dasselbe wie bei `OUTDOOR_SELFTEST_TOURS`. Mit `OUTDOOR_SELFTEST_TRANSFER_PHASE=prepare` koppelt der Test das „iPhone“, lässt zwei Rückfragen entstehen (Track geändert, Tour in Base gelöscht), gibt eine eigene JSON-Zeile aus und beendet die App; danach prüft derselbe Aufruf im selben Ordner mit `verify`, dass beide Rückfragen den Neustart überstanden haben und gezeigt werden (`questions_after_restart`). `prepare` lehnt einen Ordner ab, der schon Touren, Geräte oder Rückfragen enthält, `verify` einen ohne gekoppeltes Gerät; jeder andere Wert wird abgelehnt, auch ohne `OUTDOOR_SELFTEST_TRANSFER` |
| `OUTDOOR_SELFTEST_ACCOUNTS=<adresse>` | mit `OUTDOOR_SELFTEST_ACCOUNTS_CODES=<code alex>,<code kim>` (zwei Einladungen eines Servers mit Konten): importiert zwei Touren ohne Besitzer und bedient mit echten Maus- und Tastatureingaben **Einstellungen → Verbindungen → Server** (Adresse, „Verbindung prüfen“), „Einladung einlösen“ mit der Frage zur Übernahme („Übernehmen“), den Namen unten in der Leiste, der **Einstellungen → Konto** öffnet, (ein Gerät „(dieser Rechner)“, „Gerät hinzufügen“), „Abmelden“ direkt nach dem Tippen in eine Notiz (der Text ist danach gespeichert), die gesperrte Liste hinter der Anmeldeseite, ein falsches Passwort, die zweite Einladung ohne Frage, den Wechsel zurück, die Anmeldung, während die Adresse auf Port 1 zeigt (Hinweis „anderer Server“), und zuletzt eine Sperre ohne Wechsel des Bereichs bei offener Tour mit offenem „⋯“ (dahinter bleibt nichts offen). Die Passwörter denkt er sich selbst aus; das Ergebnis (JSON) enthält weder Adresse noch Codes noch Passwörter. Die App heißt am Server „Base“. Für die Ordner gilt dasselbe wie bei `OUTDOOR_SELFTEST_TOURS`. Mit `OUTDOOR_SNAPSHOT` ein Bild von **Konto**, zusätzlich mit `OUTDOOR_SELFTEST_ACCOUNTS_SHOT=signin` eines der Anmeldeseite |
| `OUTDOOR_SELFTEST_SYNC=<adresse>` | mit `OUTDOOR_SELFTEST_SYNC_CODE=<einladung für alex>` (ein Server mit Konten und Abgleich): prüft den [Abgleich](#abgleich) mit einem zweiten Gerät, einer zweiten App der Art Trail im Unterordner `peer` des Datenordners, die sich mit dem im Test getippten Passwort am selben Konto anmeldet. Mit echten Maus- und Tastatureingaben: Adresse eintragen und Einladung einlösen, **Konto** zeigt „Noch nicht abgeglichen“ oder „✓ abgeglichen …“; eine Tour mit Foto vom zweiten Gerät erscheint ohne Neuladen mit dem Zeichen „Am Server“, das Foto ist kurz danach zu sehen; Umbenennen und eine neue Notiz in Base kommen beim zweiten Gerät an; benennt das zweite Gerät die Tour um, während in Base in ihre Notiz getippt wird, ändert sich der Name, und der getippte Text bleibt mit Cursor und Fokus (und kommt danach beim zweiten Gerät an); löscht es die Tour, verschwindet sie mit dem Hinweis „Diese Tour wurde auf einem anderen Gerät gelöscht.“; legt das zweite Gerät drei Gegenstände, ein Modul und an einer abgeglichenen Route eine Packliste mit einem Haken an, erscheinen sie in **Ausrüstung**, während dort in ein neues Formular getippt wird (Text, Cursor und Fokus bleiben), das Modul unter „Module“; löscht es einen Gegenstand, dessen Formular in Base mit getipptem Text offen ist, schließt sich das Formular mit „Dieser Gegenstand wurde auf einem anderen Gerät gelöscht.“ und der Fokus steht auf „Gegenstand hinzufügen“; die Liste zeigt den Haken; ein zweiter Haken in Base kommt beim zweiten Gerät an; löscht es einen Gegenstand, während in Base „Gegenstand hinzufügen“ ihn anbietet, verschwindet er dort ohne Meldung und die Liste bleibt offen; „Jetzt abgleichen“ (danach „✓ abgeglichen gerade eben“); zuletzt eine Tour in Base anlegen, bis sie am Server ist, und „Dieses Konto von diesem Rechner entfernen“, erst mit falschem Passwort („Passwort falsch“), dann mit dem richtigen: Base ist ohne Konto, die Liste leer, und das zweite Gerät hat die Tour. In diesem Test gleichen beide jede Sekunde ab statt alle 5 Minuten. Das Ergebnis (JSON) enthält weder Adresse noch Code noch Passwort; die App heißt am Server „Base“. Für die Ordner gilt dasselbe wie bei `OUTDOOR_SELFTEST_TOURS`, z. B. `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_SYNC=127.0.0.1:18773 OUTDOOR_SELFTEST_SYNC_CODE="$C" …` (siehe [Abgleich](#abgleich)). Mit `OUTDOOR_SNAPSHOT` ein Bild von **Konto** mit dem Stand, mit zusätzlich `OUTDOOR_SELFTEST_SYNC_SHOT=tours` eines der Tourliste mit den Zeichen |
| `OUTDOOR_PAIR_CODE_COPY=1` | genau `1`: „Gerät verbinden“ zeigt zusätzlich „Code kopieren“. Der Kopplungsschlüssel steht sonst nur im QR-Code, nie als Text auf der Seite |
| `OUTDOOR_SELFTEST_MESSAGES=1` | prüft den Bereich **Nachrichten** gegen einen Testserver, den Base selbst startet: das `zerogrid-server` aus demselben Zielordner wie Base (vorher `cargo build -p zerogrid-base -p zerogrid-server`), im Unterordner `server` des Datenordners auf einem freien Port von `127.0.0.1`, mit den Konten Anna, Ben und Carla; beim Beenden stoppt Base ihn. Base löst Annas Einladung ein, ein zweites Gerät (eine App der Art Trail im Unterordner `peer`) Bens. Mit echten Maus- und Tastatureingaben: leere Liste, „Neue Nachricht“ bietet Ben und Carla; Ben wählen öffnet ein leeres Gespräch ohne Fehler, „Hallo“ und Enter ist erst „wartend“, dann gesendet, und kommt beim zweiten Gerät an; in **Planen** ist die Karte wieder ganz da, Bens Antwort zeigt binnen 5 Sekunden „1“ am Knopf (ohne verkürzte Abgleichzeiten: das macht die offen gehaltene Anfrage), im Gespräch ist sie zu sehen und der Zähler weg; Umschalt+Enter macht eine neue Zeile und sendet nicht, `<b>x</b>` erscheint als Text; leeres Feld: „Senden“ gesperrt; kommt eine Nachricht, während weiter oben gelesen wird, bleibt die Stelle; „Bei mir löschen“ (mit Rückfrage) nimmt sie nur hier weg; an die gesperrte Carla: „Nicht gesendet · Empfänger nicht erreichbar“, nach dem Entsperren „Erneut versuchen“ → gesendet; „Unterhaltung leeren“ leert nur hier; als Ben in Base anmelden (Bens Gespräch mit seinem eigenen Zähler) und zurück zu Anna (ihre Liste wie vorher). Danach die Anhänge (die Bilder brauchen `ffmpeg`): ein HEIC-Bild über „+“ kommt bei Ben als Bild an, Bens Bild erscheint, öffnet sich groß und schließt mit Esc; ist seine Datei von der Platte verschwunden, holt „Laden“ sie wieder; ein Punkt von der Karte hin, einer mit dem Namen `<b>x</b>` zurück (als Text), mit „Auf Karte“ und „Route hierher“; Bens Route „Ansehen“ und „Übernehmen“, die geplante Route bleibt; Bens Tour mit Foto „Übernehmen“, in der Statistik erst mit „Zählt in meiner Statistik“; eine Tour mit fehlendem Foto übernehmen und „Ergänzen“; „Senden an …“ ohne Fotos, wobei ein zu langer Text und ein Wechsel des Bereichs Text und Person stehen lassen; rechte Maustaste auf der Karte (Ziehen öffnet kein Menü, ein Klick schon) und „Punkt senden an …“; Getipptes, während etwas gesendet wird; der Schalter für volle Auflösung; ein Kontowechsel bei offener Vorschau (nichts vom alten Konto bleibt). Zuletzt der Live-Standort (Schritte `live_…`, Base fragt dabei so oft wie sonst auch, der ganze Test dauert deshalb etwa zwei Minuten): Ben beginnt, ohne Position ist der Knopf an seinem Namen gesperrt; mit Position erscheinen Punkt, Knopf und Zeichen in der Liste, der Knopf rollt nicht mit und führt auf die Karte; ein Klick auf den Punkt öffnet das Menü mit „Route hierher“, setzt keinen Wegpunkt und geht mit Ben mit; das Alter wächst von selbst, ab 5 Minuten blasser; Ben endet; Abmelden nimmt alles weg, und Ben sieht in Base nichts davon; nach einem neuen Laden der Seite ist Ben gleich wieder da (`live_at_start`). Den Datenordner wie bei `OUTDOOR_SELFTEST_TOURS`, frisch, z. B. `T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" OUTDOOR_SELFTEST_MESSAGES=1 target/debug/zerogrid-base`. Das Ergebnis (JSON) enthält weder Adresse noch Codes noch Passwörter. Mit `OUTDOOR_SNAPSHOT` ein Bild des ganzen Fensters, welches, sagt `OUTDOOR_SELFTEST_MESSAGES_SHOT`: `thread` (Bens gefülltes Gespräch, voreingestellt), `live-thread` (der Knopf an Bens Namen) oder `live-map` (Bens Punkt mit seinem Menü); der Schritt `live_at_start` entfällt dabei. Ist ein anderes Fenster vorn, blendet der Test seines kurz aus und wieder ein, denn gelesen ist ein Gespräch nur im vorderen Fenster. Nicht von ihm gefahren, im Bericht unter `not_driven`: der Dialog zur Dateiauswahl (ein fester Pfad ersetzt ihn), eine echte Maus, ob der Lesestand beim zweiten Gerät desselben Kontos ankommt (das prüft der Kerntest `read_marks_travel_between_own_devices`) und ob die Systembenachrichtigung erscheint (das Fenster ist im Test immer vorn; von Hand, siehe Übergabe) |
| `OUTDOOR_SNAPSHOT=<datei.png>` | speichert ein Bild der Karte und beendet die App; mit `OUTDOOR_SNAPSHOT_VIEW=<lon>,<lat>,<zoom>` für einen bestimmten Ausschnitt und `OUTDOOR_SNAPSHOT_STYLE=topo\|winter\|online` für einen Stil. Mit `OUTDOOR_SNAPSHOT_STYLE=window:<was>` ist es ein Bild des ganzen Fensters (Leiste, Seitenleiste, Karte), nachdem `<was>` mit echten Klicks geöffnet wurde: ein Bereich oder eine Unterseite (`plan`, `tours`, `stats`, `gear`, `maps`, `maps-regions`, `maps-build`, `maps-airspace`, `settings`, `connections`, `speech`, `advanced`, `about`), `tour` bzw. `flight` (die erste Tour bzw. der erste Flug der Liste, geöffnet; `tour-sections` mit dem Reiter „Abschnitte“), `region` (die erste Zeile von „Meine Karten“ gewählt), `region-menu` (dazu „⋯“ offen), `route` (die erste gespeicherte Route gewählt), `pair` (der Dialog „Gerät verbinden“; schaltet die Freigabe auf Port 38765 ein), `stats-flights` (die Statistik auf dem Reiter „Flüge“; `stats` ist die auf „Touren“; beide gehen mit „‹“ zurück bis zum letzten Jahr mit Balken), `messages` (der Bereich „Nachrichten“ ohne gewähltes Gespräch), `gear` bzw. `gear-modules` (die Ausrüstung auf dem Reiter „Gegenstände“ bzw. „Module“) oder `gear-module-form` (dort das erste Modul geöffnet, ohne Module das Formular für ein neues). Mit `/light`, `/base` oder `/oled` dahinter (z. B. `window:stats/light`) zeigt das Bild die Seite im hellen, dunklen oder OLED-Farbschema; Base selbst nutzt immer das dunkle. Die Daten dafür kommen aus dem Datenordner, z. B. aus einem vorher darin gelaufenen Selbsttest. Fotos aus dem Datenordner erscheinen im Bild nur als ihr Text |

## Touren

- **Import:** „Importieren …“ oder Dateien auf das Fenster ziehen. Ein Tourpaket aus Trail (ZIP)
  legt die Tour mit Abschnitten, Fotos und Notizen an. Nach dem ersten Import gilt, was in Base
  steht: Ein zweiter Import bringt nur neue Fotos und Notizen dazu. Base fragt, bevor es einen
  geänderten Track ersetzt oder eine gelöschte Tour neu anlegt. GPX-Dateien werden eigene Touren.
  Fotos kommen in die Tour, die mit ihnen importiert wird, sonst in die gerade gezeigte. Eine
  Datei mit Fehler hält die anderen nicht auf; am Ende steht da, welche fehlen.
- **Löschen:** „⋯ → Löschen“ in der offenen Tour fragt vorher und nennt, wie viele Fotos und
  Notizen die Tour enthält.
- **Sportart:** In der offenen Tour steht die Sportart als Auswahl vor dem Datum; sie stellt
  alle Abschnitte außer den Pausen auf einmal um. Haben die Abschnitte verschiedene Sportarten,
  zeigt sie „Gemischt“. Im Reiter „Abschnitte“ hat jeder Abschnitt außer den Pausen seine eigene
  Auswahl. Base rechnet die Werte der Tour neu, der Abgleich bringt die Änderung auf die anderen
  Geräte, die Statistik zieht nach. Ein Name oder eine Notiz, die gerade getippt wird, wird
  vorher gespeichert. Sind die Punkte einer abgeglichenen Tour noch nicht auf diesem Rechner,
  sind beide Auswahlen gesperrt, bis der Abgleich sie geholt hat. Flüge haben keine Auswahl.
- **Fotos:** Die Fotos der offenen Tour stehen im Reiter „Fotos (n)“ als Raster und im
  Filmstreifen über der Karte, die aller angezeigten Touren als Pins auf der Karte. Ein Klick auf
  ein Foto im Raster oder im Filmstreifen öffnet dieselbe große Fotoansicht; das offene Foto ist
  in beiden gleich markiert. „+ Foto hinzufügen“ (letzte Kachel im Raster) und ＋ im Filmstreifen
  fügen der offenen Tour Fotos hinzu; ihr Ort kommt aus dem Foto oder aus der Aufnahmezeit und dem Track.
  Die große Fotoansicht lässt sich am linken und unteren Rand oder an der Ecke dazwischen ziehen;
  Base merkt sich die Größe, ein Doppelklick auf die Ecke setzt sie zurück.
  Vorschaubilder und HEIC-Fotos brauchen `ffmpeg` mit `ffprobe` (für HEIC aus Kacheln, wie vom
  iPhone, getestet mit Version 8).
- **Notizen:** Der Reiter „Notizen“ zeigt Sprach- und Textnotizen nach Zeit. Ein Klick öffnet
  eine Notiz im Textfeld; gespeichert wird nach einer kurzen Tipppause, beim Verlassen des
  Felds, beim Wechsel zu einer anderen Notiz oder Tour und beim Schließen des Fensters. „＋ Neue Notiz“ gehört zum Abschnitt, der im Reiter „Abschnitte“
  gewählt ist, sonst zur ganzen Tour. Mikrofon und Stift in der Liste zeigen, ob es eine Aufnahme und
  einen Text gibt. Notizen mit Ort stehen als Pins über ihrer Stelle auf der Karte mit
  denselben Symbolen; ein Klick darauf öffnet die Notiz.
- **Transkription:** „Transkribieren“ wandelt eine Sprachnotiz auf diesem Rechner in Text um.
  „Audio löschen“ entfernt danach nach Rückfrage die Aufnahme, der Text bleibt. Nötig sind
  `ffmpeg`, whisper.cpp und das Sprachmodell.

whisper.cpp mit CUDA bauen (braucht Git, CMake, einen C++-Compiler und das CUDA-Toolkit):

```sh
git clone https://github.com/ggml-org/whisper.cpp && cd whisper.cpp
cmake -B build -DGGML_CUDA=1 && cmake --build build -j --config Release
```

CUDA 12.8 und eine neuere glibc (aufgefallen mit 2.43) vertragen sich nicht: CMake bricht mit „exception
specification is incompatible“ bei `sinpi`, `cospi` und `rsqrt` ab. Dann im Ordner `whisper.cpp`
mit einer angepassten Kopie der CUDA-Header bauen; das installierte CUDA bleibt unverändert.
CUDA 12.8 braucht außerdem GCC 14 oder älter (hier `g++-14`). `120` steht für die RTX-50-Reihe:

```sh
CUDA=/usr/local/cuda/targets/x86_64-linux/include
mkdir -p cuda-headers/crt
ln -s "$CUDA"/*.h "$CUDA"/*.hpp cuda-headers/
cp "$CUDA"/crt/* cuda-headers/crt/
sed -i -E '/^extern __DEVICE_FUNCTIONS_DECL__ __device_builtin__ (double|float) +(sinpi|cospi|rsqrt)f?\((double|float) x\);/ s/\);/) noexcept(true);/' cuda-headers/crt/math_functions.h
cmake --fresh -B build -DGGML_CUDA=1 -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_CUDA_HOST_COMPILER=/usr/bin/g++-14 -DCMAKE_CUDA_ARCHITECTURES=120 \
  -DCMAKE_CUDA_FLAGS="-I$PWD/cuda-headers"
cmake --build build -j
```

Danach `build/bin/whisper-cli` in den PATH legen (am besten als Link, damit das Programm seine
Bibliotheken im Ordner `build` findet) oder `OUTDOOR_WHISPER` auf das Programm setzen. Das
Sprachmodell (1,6 GB) lädt Base einmalig unter **Einstellungen → Spracherkennung**; danach geht
alles offline. Dort steht auch die Sprache: Deutsch oder automatisch erkennen.

## Flugbuch

Flüge stehen in „Touren“ neben den Touren. Das Flugbuch ist **kein amtlicher Nachweis**; Base
behauptet das nirgends.

- **Import:** „Importieren …“ oder Dateien auf das Fenster ziehen, wie bei Touren; IGC-Dateien werden
  Flüge (höchstens 16 MiB je Datei). Base erkennt Start und Landung selbst, dabei hilft das Gelände
  einer installierten Region; steht im Dateikopf, dass die GPS-Höhe über dem Ellipsoid gemessen
  ist, nutzt es kein Gelände. Pilot und Schirm kommen aus der Datei, sonst vom zuletzt bearbeiteten
  Flug. Dieselbe Datei ein zweites Mal ändert nichts („schon vorhanden“). Eine Datei ohne gültiges
  Datum oder mit weniger als zwei gültigen Punkten lehnt Base ab, beschädigte Zeilen überspringt es
  und nennt ihre Zahl.
- **Originale:** Base legt die Datei unverändert in `flights/` ab. „IGC speichern …“ schreibt eine
  Kopie an einen Ort nach Wahl, aber nie in `flights/` selbst.
- **Von Hand:** „+ Flug“ trägt einen Flug ohne Track ein: Datum, dazu optional Startzeit und Dauer
  (bis 24 Stunden). Er zählt und wird im Reiter „Flugbuch“ ergänzt. Trägt man einen Flug von Hand
  ein, fragt Base dabei nicht, auch wenn zur selben Zeit schon ein anderer eingetragen ist. Eine
  später importierte Aufzeichnung fragt nach ihm, wenn er Startzeit und Dauer hat und beide sich
  genug überschneiden (siehe „Derselbe Flug?“).
- **Reiter „Flugbuch“:** Pilot, Schirm, Startart (Hangstart, Windenschlepp oder eigener Text), Startplatz
  und Landeplatz. Änderungen speichert Base beim Verlassen des Felds, auch beim Schließen des
  Fensters; ein unvollständiges Datum oder eine unvollständige Uhrzeit nimmt es nicht an, und
  „Gespeicherter Wert“ geht zum gespeicherten zurück.
- **Filter und Summe:** Über der Liste wählt „Tourart“ Alle, Flüge oder eine Aktivität, „Zeitraum“ den
  gesamten Zeitraum, dieses oder das letzte Jahr oder „Von – bis“. Bei „Flüge“ steht darunter die
  Summe aus Zahl und Flugzeit der bestätigten Flüge im Zeitraum; fehlt bei einem die Dauer, steht
  „mindestens“. **Ändern** setzt den **Startwert**: Flüge und, wenn bekannt, Flugzeit vor dem
  Flugbuch. Er zählt nur im gesamten Zeitraum und steht dort als „davon … vor dem Flugbuch“. Er sagt
  nichts darüber, wie viele Flüge in den letzten 24 Monaten dabei waren.
- **Derselbe Flug?** Überschneidet sich eine neue Aufzeichnung mit einem bestätigten Flug um mindestens
  die Hälfte der kürzeren, fragt Base über der Liste: „Ja, derselbe Flug“ legt sie zu seinen
  Aufzeichnungen, „Nein, eigener Flug“ macht einen eigenen Flug. Bis dahin ist sie importiert, aber
  noch kein Flug und zählt nicht. Die Fragen bleiben auch nach einem Neustart.
  **Zurück:** Ein falsches „Ja“ macht „Vom Flug trennen“ rückgängig (Fotos und Notizen bleiben beim
  alten Flug). Bei einem falschen „Nein“ oder einem doppelten Eintrag den überzähligen Flug löschen
  und seine IGC-Datei noch einmal importieren („Neu anlegen“); dann fragt Base wieder. **Das Löschen
  entfernt auch die Eingaben, Fotos und Notizen dieses Flugs und das Original in Base.** Die
  IGC-Datei vorher sichern, etwa mit „IGC speichern …“; die gespeicherte Datei ist das Original,
  Byte für Byte, und gilt beim Importieren als dieselbe Aufzeichnung. Hat der überzählige Flug
  mehrere Aufzeichnungen, jede einzeln wählen und speichern oder sie vorher abtrennen. Ein von
  Hand eingetragener Flug hat keine Datei; löscht man ihn, sind seine Eingaben endgültig weg.
- **Mehrere Aufzeichnungen:** Im Reiter „Flugbuch“ listet „Aufzeichnungen“ die zu einem Flug. Der
  Punkt wählt, welche seinen Track und seine Daten liefert; „Vom Flug trennen“ macht eine Aufzeichnung
  nach Rückfrage zu einem eigenen Flug (Fotos, Notizen und Felder bleiben beim alten). Start und
  Landung der gewählten lassen sich ändern („Zeiten ändern“, „Verwerfen“, „Erkannte Zeiten“ zurück);
  Base weist Zeiten außerhalb der Aufzeichnung ab. Getippte, aber nicht übernommene Zeiten
  hält Base beim Schließen des Fensters einmal auf, statt sie zu verlieren.
- **Unbestätigte Flüge:** Hat Sky eine Datei als Sitzung ohne Start markiert, wird sie ein Flug
  „Kein Start erkannt“. Er zählt erst nach „Als Flug bestätigen“. Bis dahin sind Name, Felder und
  Zeiten gesperrt; Fotos und Notizen gehen und ziehen mit um, wenn sich beim Bestätigen
  herausstellt, dass es derselbe Flug wie ein anderer ist.
- **Unter der Karte** zeigt ein Flug mit Track das Höhenprofil und seine Daten (Flugzeit, Start und
  Landung, Höhen, höchster Punkt, Strecke, Geschwindigkeit, größtes Steigen und Sinken) und in einem
  zweiten Reiter die Fotos. Der Bereich lässt sich einklappen; Base merkt es sich.
- **Löschen:** fragt vorher und nennt Fotos, Notizen und die originalen IGC-Dateien, die mit dem Flug
  verschwinden. Importiert man danach eine dieser Dateien noch einmal, fragt Base, ob es den Flug neu
  anlegen soll; nur diese Aufzeichnung kommt zurück, als neuer Flug ohne die früheren Einträge, Fotos und Notizen,
  nicht die anderen Aufzeichnungen des Flugs (jede kommt mit ihrer eigenen Datei zurück; dann kann
  Base fragen, ob es derselbe Flug ist).

Die Sicherung der Flüge steht bei den Daten oben. Mit einem Konto gleicht Base die Flüge mit dem
Server und mit Sky ab (siehe [Flüge im Abgleich](#flüge-im-abgleich)); das ersetzt keine
Sicherung.

## Statistik

„Statistik“ in der Leiste zeigt die Zahlen des angemeldeten Kontos (auf einem Rechner, der nie
angemeldet war, die aller Touren und Flüge). Base rechnet sie aus den gespeicherten Werten der Touren und Flüge; es braucht
dafür weder Netz noch die Punkte jeder Tour.

- **Reiter:** „Touren“ und „Flüge“; „Flüge“ erscheint nur, wenn das Konto Flüge oder einen
  Startwert hat.
- **Zeitraum:** „4 Wochen“ (die letzten 28 Tage, Balken je Tag), ein Jahr (Balken je Monat; mit
  „‹ ›“ zwischen dem ersten Jahr mit Daten und diesem Jahr) oder „Gesamt“ (Balken je Jahr).
  Das laufende Jahr zählt bis heute; Monate, die noch nicht begonnen haben, bleiben leer.
  Unter den Kacheln steht klein der Wert des Zeitraums davor („2025: …“, „davor: …“).
- **Touren:** Kacheln Distanz, Aufstieg (mit Abstieg), In Bewegung (mit Pausen) und Touren;
  „Aktivität“ als Balken, umschaltbar zwischen Zeit, Distanz und Aufstieg; „Sportarten“ mit
  den Summen je Sportart, nach der gewählten Messgröße geordnet. Eine Tour mit mehreren
  Sportarten zählt je Abschnitt bei dessen Sportart; Rasten zählen nur zu den Pausen.
  Höhenmeter kommen aus dem Gelände, wenn eine installierte Region mit Höhendaten die ganze Tour
  abdeckt, sonst vom GPS.
- **Flüge:** darüber „Eigene Auswertung, kein amtlicher Flugnachweis“; Kacheln Flüge,
  Flugzeit, Längster Flug und Startplätze; „Aktivität“ mit Flugzeit oder Zahl der Flüge. Es
  zählen nur bestätigte Flüge, von Hand eingetragene an ihrem Datum. Der Startwert aus dem
  Flugbuch zählt nur bei „Gesamt“ und steht dort als „davon … Startwert“. Er gehört zum Konto
  auf diesem Rechner: Wird das Konto unter einer anderen Serveradresse neu angelegt, muss er
  dort noch einmal eingetragen werden.
- **Rekorde und Meilensteine** gelten immer über alles („immer gesamt“). Ein Klick auf einen
  Rekord öffnet seine Tour bzw. seinen Flug in „Touren“.
- **„x Touren werden noch berechnet“:** Nach dem Start, nach jedem Abgleich und nach einem
  Import rechnet Base im Hintergrund Touren nach, deren Werte fehlen oder nach älteren Regeln
  gerechnet sind, und ergänzt dabei Geländehöhen, wenn eine installierte Region die Tour
  inzwischen abdeckt; die Seite zieht von selbst nach. Dabei bekommen alte Touren auch in „Touren“ die Werte nach den heutigen
  Regeln; Distanz, Höhenmeter und Zeiten können sich dadurch leicht ändern. Touren, deren
  Punkte noch nicht vom Server geholt sind, warten. **Vor dem ersten Start einer Version mit
  Statistik den Datenordner sichern** (siehe Backup oben).

Wie die Zahlen entstehen, steht in [docs/ALGORITHMEN.md](docs/ALGORITHMEN.md), Abschnitt 11.

**Statistik in Sky:** Auch Sky zeigt eine Statistik der Flüge („Flüge“ → „Statistik“, gleiche Zeiträume,
Kacheln, Rekorde und Meilensteine wie hier). Sie unterscheidet sich von der in Base: Sie gilt für das
Gerät und rechnet nur die dort aufgezeichneten Flüge (alle IGC-Dateien im Flugordner, gleich von
welchem Konto), und zwar nur solche mit erkanntem Start; überlappen sich zwei Aufzeichnungen,
zählt die längere. Es gibt keinen Startwert, keine von Hand eingetragenen Flüge und keine Startplätze;
das vollständige Flugbuch steht in Base. Start und Landung erkennt Sky je Datei ohne Gelände, die
Flugzeit kann daher leicht von der in Base abweichen. Die Werte je Datei merkt Sky nur im Speicher:
Das erste Öffnen nach dem Start der App liest alle Dateien einmal.

## Ausrüstung

„Ausrüstung“ in der Leiste (dort „Packen“) hält die eigene Ausrüstung des angemeldeten Kontos und
die Module, aus denen später die Packlisten an den Routen entstehen. Eine neue Datenbank hat
keine Gegenstände und keine Module; alles legt man selbst an. Ein Klick auf eine Zeile öffnet ihr
Formular an ihrer Stelle; „Speichern“, „Abbrechen“ (oder `Escape`) und „Löschen“ stehen darunter.

- **Gegenstände:** Name, Kategorie, Gewicht in Gramm (frei lassen, wenn es noch unbekannt ist;
  die Zeile zeigt dann „–“) und „trage ich am Körper“. Die Liste ist nach den festen Kategorien
  geordnet: Bekleidung, Schuhe, Schutz & Sicherheit, Sportgerät, Werkzeug & Ersatzteile, Technik,
  Übernachtung, Verpflegung, Sonstiges. Unter dem Namen steht „am Körper“ und, in wie vielen
  Modulen der Gegenstand steckt („in 2 Modulen“). Ein neuer Gegenstand beginnt mit der Kategorie
  des zuletzt angelegten. Das Gewicht sind nur Ziffern („1,2 kg“ geht nicht, sondern „1200“),
  zwischen 1 g und 100 kg.
- **Module:** eine Auswahl von Gegenständen mit der Angabe, wann sie mitkommt. Das Formular hat
  den Namen, die **Bedingungen** und die Gegenstände nach Kategorie zum Anhaken, jeder mit einer
  Anzahl (1 bis 99). Bedingungen: Sportarten (Rennrad, Trekkingrad, MTB, Longboard, Wandern,
  Skitour; keine angehakt heißt jede), Dauer („egal“, „Mehrtagestour“, „Mehrtagestour mit Zelt“)
  und Höhe („ab … m“, leer heißt egal). „nur von Hand anhaken“ schließt die anderen Bedingungen
  aus (sie werden grau); ein solches Modul kommt nur in eine Packliste, wenn man es dort selbst
  wählt. Ohne Gegenstände ist „Modul hinzufügen“ gesperrt.
- **Gewicht eines Moduls:** Die Zeile zeigt die Bedingungen, die Zahl der Gegenstände (jeder
  Gegenstand einmal, gleich welche Anzahl) und das Gewicht aller Gegenstände mit Gewicht, mal ihrer
  Anzahl, die am Körper getragenen eingeschlossen. Gegenstände ohne Gewicht zählen nicht mit und
  stehen in einer zweiten Zeile: „ohne: Schlauch“, bei mehr als drei „ohne: a, b, c und 2 weitere“.
- **Löschen:** Ein Gegenstand verschwindet nach einer Rückfrage, die nennt, in wie vielen Modulen er
  steht, auch aus diesen Modulen (ihre Zeilen zählen ihn dann nicht mehr). Ein gelöschtes Modul
  lässt seine Gegenstände in der Ausrüstung.
- **Konto:** Jedes Konto hat seine eigene Ausrüstung und seine eigenen Module; nach einem Wechsel
  des Kontos zeigt die Seite die des neuen. Ohne Konto bleibt alles auf diesem Rechner. Mit Konto
  wandern Gegenstände und Module über den [Abgleich](#abgleich) zu den anderen Geräten des Kontos;
  die Seite liest nach einer Runde von selbst neu, ein offenes Formular bleibt mit dem Getippten.
  Wurde sein Gegenstand oder Modul auf einem anderen Gerät gelöscht, schließt es sich; das
  Getippte geht verloren, und es erscheint „Dieser Gegenstand wurde auf einem anderen Gerät
  gelöscht.“ bzw. „Dieses Modul wurde auf einem anderen Gerät gelöscht.“
- **Trail:** Ausrüstung und Module stehen dort im Reiter „Packen“, mit denselben Regeln (siehe
  [iOS](#ios)).

**Vor dem ersten Start dieser Version den Datenordner sichern** (siehe Backup oben): Die Datenbank
geht auf Schema 14 (nur neue Tabellen); eine ältere Base öffnet sie danach nicht mehr.

## Packliste

Jede gespeicherte Route hat eine Packliste: in **Planen** die Route in der Liste wählen und in der
Leiste „Packliste“ klicken; „‹ Planen“ führt zurück. Ohne Module zeigt die Seite nur einen Hinweis
und „Zur Ausrüstung“. Die Packliste wird erst mit der ersten Änderung gespeichert; bis dahin
rechnet sie sich bei jedem Öffnen neu aus Route und Modulen.

- **Angaben:** Oben stehen Sport, Dauer und Module. Die Sportarten der Route (aus den Profilen ihrer
  Teilstücke) sind angehakt, die Dauer ist zuerst „Tagestour“. Module, deren Bedingungen passen,
  sind von selbst an („Mehrtagestour“ greift auch bei „Mehrtagestour mit Zelt“); jedes lässt sich
  von Hand an- und abhaken, auch die „nur von Hand“.
- **Liste:** Die Gegenstände der angehakten Module nach Kategorie, jeder genau einmal, mit der
  größten Anzahl („2 × Schlauch“), darunter die Module, aus denen er kommt, und „von Hand“, wenn er
  dazugenommen wurde. Darüber das Gewicht („Rucksack 310 g · gesamt 610 g“; am Körper Getragenes
  zählt nur zum Gesamtgewicht), „ohne: …“ für Gegenstände ohne Gewicht und „2 von 4 gepackt“.
- **Abhaken:** Ein Klick auf das Kästchen hakt ab; die Haken bleiben, auch wenn sich ein Modul in
  „Ausrüstung“ ändert. „Haken zurücksetzen“ nimmt nach einer Rückfrage alle Haken weg.
- **Streichen und Hinzufügen:** Das × streicht einen Gegenstand nur aus dieser Liste, ohne Rückfrage;
  „Gestrichene zeigen (n)“ holt ihn mit „Zurückholen“ wieder. „Gegenstand hinzufügen“ bietet die
  Ausrüstung an, die die Liste noch nicht zeigt, mit einer Anzahl, oder legt mit „Neuen Gegenstand
  anlegen“ einen neuen an, der dann auch in „Ausrüstung“ steht.
- **Entfernen:** „Packliste entfernen“ löscht nach einer Rückfrage alle Angaben und Haken dieser
  Liste; die Route bleibt. Wird die Route gelöscht, verschwindet ihre Packliste mit ihr.

Mit Konto wird die Packliste mit abgeglichen (siehe [Abgleich](#abgleich)): Haken und Angaben
eines anderen Geräts erscheinen nach der Runde ohne Neuladen; was hier gerade offen ist (etwa
„Gegenstand hinzufügen“), bleibt offen, und ein dort gelöschter Gegenstand verschwindet ohne
Meldung aus dem Angebot. Trail zeigt und bearbeitet Packlisten im Reiter „Packen“ (siehe
[iOS](#ios)).

## Offline-Karten

Die App zeigt Karten aus **Regionspaketen**, die einmal heruntergeladen werden und danach ohne
Netz funktionieren. Ein Paket besteht aus Basiskarte, Outdoor-Overlay (Wege mit
Schwierigkeit, markierte Wander-/Rad-/MTB-Routen, Pisten, Gipfel, Hütten), Höhendaten,
Hangneigung, Höhenlinien (für die Handy-Apps) und Routingdaten.
Einen öffentlichen Server mit fertigen Paketen gibt es noch nicht (Phase 3) – Pakete werden
lokal gebaut und aus einem Ordner (oder von einem eigenen Webserver) geladen. Für das private
Netz gibt es ein eigenes Programm, den [ZeroGrid Server](#zerogrid-server); Base veröffentlicht
Regionen dorthin (siehe [Auf den Server veröffentlichen](#auf-den-server-veröffentlichen)).
Trail und Sky haben dafür neben der Adresse von Base ein zweites Feld **Server** (Trail: unter
„Regionen“, Sky: „ZeroGrid Server“ in den Einstellungen; getippt, z. B. `10.8.0.1:8770`, ohne
QR-Code und ohne Schlüssel, leer entfernt es die Adresse). Die Regionsliste zeigt dann die
Angebote beider zusammen; bieten beide eine Region an, wird die neuere Version geladen, bei
gleicher die von Base. Ist eine der beiden nicht erreichbar, steht das unter der Liste („Server
nicht erreichbar.“), die Angebote der anderen bleiben ladbar. Routen, Koppeln, Touren und Flüge
gehen weiter nur an Base.

### Lufträume

Base zeigt Lufträume von openAIP auf der Karte, im Kartenmenü an- und abschaltbar. Sie liegen im
Ordner `airspace` des Datenordners: OpenAir-Dateien (`.txt`) oder openAIP-Exporte
(`<land>_asp.geojson`). Unter **Karten → Lufträume** lädt „Lufträume laden“ die gewählten Länder aus dem öffentlichen
Export von openAIP (`https://storage.openaip.net/openaip-system-exports/`), nur auf Knopfdruck und
nur, wenn sich die Version (ETag, gemerkt in `airspace-etags.txt`) geändert hat; ein zweiter Klick
meldet dann „aktuell“. Ein Klick auf die Karte erklärt die Lufträume an der Stelle. Die Anzeige ist
zum Lernen gedacht; für den Flug gelten die amtlichen Luftfahrtkarten und NOTAMs. Lizenz
CC BY-NC 4.0 (nur nicht-kommerzielle Nutzung), die Quelle „openAIP“ steht an der Karte. Die Dateien
gehören nicht ins Repository.

Ist „Bei Flügen Flugkarte zeigen“ an, zeigt Base beim Wählen eines Flugs in „Touren“ den Kartenstil
„Flugkarte (offline)“, sofern der Flug in den installierten Regionen liegt, und danach wieder den
vorherigen Stil. Ein Stil von Hand gewinnt für diesen Flug.

### Region bauen

Braucht zusätzlich Docker, Java ≥ 21, curl und python3. Lädt beim ersten Mal rund 2,5 GB
Quelldaten nach `data/sources/` (OSM-Auszüge, Küstenlinien, Natural Earth); `data/` ist nicht
Teil des Repositories.

```sh
scripts/build-region.sh isarwinkel-achensee      # Testregion, Ergebnis ~90 MB, Dauer ~3 min
scripts/build-region.sh isarwinkel-achensee --steps outdoor,manifest --force   # einzelne Schritte neu
scripts/build-region.sh isarwinkel-achensee --steps contours,manifest   # vorhandenes Paket um Höhenlinien ergänzen
```

Schritte: `osm,basemap,outdoor,dem,slope,contours,routing,manifest`. Ein vorhandenes Paket lässt
sich so um einzelne Schritte ergänzen; fehlt `routing.json` (installierte Pakete), übernimmt
der Schritt `manifest` die Routing-Angaben aus dem bisherigen Manifest.

Ergebnis: `data/regions/<id>/` (vier `.pmtiles`-Dateien, `routing.tar` und `manifest.json`) sowie
`data/regions/catalog.json` mit allen gebauten Regionen. Weitere Regionen entstehen aus einer
Beschreibung in `regions/<id>.json` (Name, Begrenzung, OSM-Auszüge, Zoomstufen).

Weitere Schalter: `--config <datei>` nimmt die Beschreibung von dort, `--package-dir <ordner>`
schreibt das Paket nach `<ordner>/<id>/` (ohne den Katalog in `data/regions` zu ändern),
`--refresh-osm` lädt die OSM-Auszüge neu. Jeder Schritt wird als
`== step <name> (<n>/<gesamt>)` angekündigt.

### Region in der App bauen

Am Desktop geht das auch ohne Terminal, solange die App aus diesem Projektordner gebaut wurde
und Docker, Java ≥ 21, python3, curl und cargo vorhanden sind (sonst nennt die App, was fehlt):

1. **Karten → Neue Karte bauen → Gebiet auf Karte wählen.** Die Karte wechselt dafür auf den
   Online-Stil. Rechteck aufziehen, danach an Ecken und Kanten anpassen.
2. Namen eintragen und die **Vorlage** wählen: **Outdoor** (alles, mit Höhen und Wanderkarte)
   oder **Urlaub** (Karte, Suche und Routing; etwa halb so groß). Die Liste zeigt die Vorlage
   jeder Region, Varianten desselben Gebiets stehen untereinander. Die App zeigt Kantenlängen, geschätzte Paketgröße und wie viele
   OSM-Auszüge sie lädt; die passenden Geofabrik-Auszüge sucht sie selbst, auch über
   Ländergrenzen. Ab geschätzten 5 GB fragt sie nach.
3. **Bauen.** Die Region steht mit „Schritt n/7“ in **Meine Karten** und lässt sich dort in der
   Zeile abbrechen; ein
   neuer Versuch setzt bei den fertigen Schritten fort. Am Ende wird das Paket geprüft, in
   `regions/` verschoben (nicht kopiert) und angezeigt.

Selbst gebaute Regionen haben in der Leiste zusätzlich **Neu bauen** (frische OSM-Daten);
**Löschen** (unter „⋯“, mit Rückfrage) entfernt auch ihre Beschreibung. Downloads und Zwischendateien teilt die App mit dem Skript
(`data/` im Projektordner). Schlägt ein Bau fehl, zeigt die Leiste der gewählten Region die letzten Zeilen der
Ausgabe; das ganze Protokoll liegt in `region-build/<id>/build.log`.

Jede installierte Region hat unter „⋯“ **Ausblenden** bzw. **Einblenden**; **Anzeigen** (die
Hauptaktion) zoomt die Karte auf sie. Ausgeblendet bleibt sie installiert und
in der Liste (blass, „ausgeblendet“), liefert aber keine Kacheln, kein Routing, keine Höhen und
keine Suchtreffer mehr; die Wahl bleibt über Neustart, Aktualisieren und „Neu bauen“ erhalten. Im Heimnetz
bietet Base sie weiter an; iPhone und Sky haben ihren eigenen Schalter.

### Region in der App laden

1. Unter **Karten → Meine Karten**, eingeklappt am Ende unter **Katalog**, den Ordner
   `data/regions` wählen („Ordner …“) oder die Adresse eines Webservers eintragen, der diesen
   Ordner ausliefert, und „Laden“ drücken.
2. Die Region in der Liste wählen und in der Leiste **Herunterladen** drücken. Der Download lässt sich abbrechen und wird beim
   nächsten Mal fortgesetzt; jede Datei wird per SHA-256 geprüft, bevor die Region erscheint.
3. Kartenstil **Topo Sommer (offline)** – ab jetzt wird kein Netz mehr gebraucht.

### Im Heimnetz freigeben

**Einstellungen → Verbindungen → Geräte im Heimnetz**: Der Schalter „Im Heimnetz freigeben“ startet einen kleinen Server, der die installierten
Regionen und die gespeicherten Routen ausliefert. Ohne gekoppeltes Gerät und ohne offene
Kopplung ist das alles: nur lesen, nur `GET`. Mit einem gekoppelten Gerät oder einer offenen
Kopplung nimmt er außerdem Touren und Flüge von diesem Gerät an, siehe
[Touren von Trail empfangen](#touren-von-trail-empfangen). Er lauscht auf
allen Schnittstellen auf dem Port aus dem Feld **Port** (Standard 8765, nur bei ausgeschaltetem
Schalter änderbar; ein geänderter Port wird gespeichert). Die App zeigt die Adresse als Text;
hat der Rechner mehrere Heimnetz-Adressen, lässt sich die gezeigte wählen. Einen QR-Code gibt es
nur noch einen: den von **Gerät verbinden**. Er koppelt das Gerät und trägt dort zugleich diese
Adresse für Karten und Routen ein. Wer nur Karten laden will, tippt die Adresse am Gerät ein. Lässt die
Firewall den Port nicht durch, nennt die App den passenden Befehl, z. B.
`sudo ufw allow from 192.168.x.0/24 to any port 8765 proto tcp`. Ist der Port belegt, bleibt der
Schalter aus. Schalter aus oder App beenden stoppt den Server sofort, auch laufende Downloads.
Das iPhone holt sich von dort Regionen und Routen, siehe „iOS“ weiter unten.

### Touren von Trail empfangen

Base nimmt Touren von gekoppelten Geräten an: von Trail auf dem iPhone (siehe [iOS](#ios)) und
vom Testprogramm `tour-send` (siehe unten). Von Sky nimmt es Flüge an, siehe **Flüge von Sky**
weiter unten; `tour-send --sky` sendet wie Sky.

**Einrichten:** Unter **Einstellungen → Verbindungen** auf **Gerät verbinden** klicken (darunter
steht „im Heimnetz, ohne Server“). Ist die Freigabe aus, schaltet der Knopf sie ein. „Beim Start von
Base einschalten“ lässt sie bei jedem Start von Base an; sonst bleibt sie nach einem Neustart aus.
Der Dialog sagt zuerst, wofür der Code ist (Trail oder Sky mit dieser Base im selben WLAN
verbinden, ohne Server), und nennt am Ende den anderen Code („Gerät hinzufügen“ unter
**Konto**). Er zeigt einen QR-Code, den Trail oder Sky unter „Einstellungen → Verbindungen“ mit
**QR-Code in Base scannen** liest. Der Code koppelt das Gerät und setzt dort die Adresse von Base
für die Karten; eine andere Adresse, die dort stand, wird ersetzt, aber erst, wenn Base die
Kopplung bestätigt hat. Er gilt für ein Gerät und 10 Minuten;
„Neuer Code“ macht einen neuen, „Schließen“ schließt den Dialog und macht einen noch
nicht benutzten Code ungültig. Danach steht „Gekoppelt mit
„Name““ da, und das Gerät erscheint unter „Gekoppelte Geräte“ mit dem Tag der Kopplung und
dem letzten Senden. Ein Sky steht dort mit „(Sky)“ hinter seinem Namen, etwa „Mein iPhone (Sky)“. **Entfernen** (nach Rückfrage) nimmt es wieder heraus; es kann dann nichts mehr
senden. Der QR-Code enthält den Schlüssel des Geräts. Er steht sonst nirgends als Text; nur mit
`OUTDOOR_PAIR_CODE_COPY=1` kommt „Code kopieren“ dazu (für Tests), und `share-serve --pair` gibt ihn aus.

**Empfangen:** Eine neue oder aktualisierte Tour erscheint in „Touren“, mit einer Meldung
(„Tour „…“ von „…“ empfangen“) und dem Knopf **Anzeigen**. Konnten Fotos oder Notizen nicht
übernommen werden, steht auch das dort. Eine unfertige oder abgebrochene Übertragung hinterlässt
keine halbe Tour.

**Rückfragen:** Base ersetzt nichts ohne Rückfrage. Hat sich der Track einer Tour in Trail
geändert, fragt es „Track aus Trail übernehmen? Fotos und Notizen bleiben.“. Bei einer Tour, die in
Base gelöscht wurde, fragt es, ob es sie neu anlegen soll. Die Fragen stehen über der Liste, bis
man **Ja** oder **Nein** wählt, auch nach einem Neustart von Base. Bei einem geänderten Track gilt:
Bei „Nein“ fragt Base dieselbe Änderung nicht noch einmal, übernimmt aber neue Fotos und Notizen.
Bei einer gelöschten Tour bedeutet „Nein“, dass sie gelöscht bleibt und Base auch keine neuen Fotos
übernimmt; Trail zeigt sie als „In Base gelöscht“. Das Sammelsenden überspringt sie; sendet man sie
einzeln, fragt Base erneut.

**Flüge von Sky:** Base nimmt eine IGC-Datei von Sky ins Flugbuch auf wie einen Import von Hand.
Dazu kommt eine Meldung („Flug vom <Tag>, <Uhrzeit> von „<Gerät>“ empfangen“) mit dem Knopf
**Anzeigen**. Er öffnet den Flug in „Touren“ mit dem Filter „Flüge“. Überschneidet sich die
Aufzeichnung mit einem Flug, den Base schon hat, ist sie noch kein Flug: Sie wartet auf die Frage
„derselbe Flug?“ über der Liste (siehe [Flugbuch](#flugbuch)), und **Anzeigen** führt dorthin.
Kennt Base die Datei schon, gibt es keine Meldung; nur „zuletzt gesendet“ ändert sich. Wurde ihr
Flug in Base gelöscht, fragt Base über der Liste: „Der Flug vom … von „…“ wurde in Base gelöscht.
Neu anlegen?“. **Neu anlegen** holt nur diese Aufzeichnung als neuen Flug zurück, ohne die
früheren Einträge, Fotos und Notizen, wie beim erneuten Import. **Nein** lässt den Flug gelöscht.

**Senden aus Sky:** In Sky unter **Einstellungen → Verbindungen**, Karte „Base zu Hause“, scannt
**QR-Code in Base scannen** den Code aus „Gerät verbinden“ in Base. Danach steht dort
„● verbunden · <Adresse>“ mit **Verbindung aufheben** (zweimal tippen; nicht während des Sendens
und nicht im Flug). Aufheben beendet nur das Senden: Die Adresse bleibt, die Karte zeigt dann
„◐ nur Karten – zum Senden den QR-Code in Base scannen“. Auf der Seite **Flüge** sendet
**Neue an Base senden (n)** alle Flüge mit erkanntem Start, die noch nicht gesendet sind (Flüge, die ein
Konto mit dem Server abgleicht, zählen nicht dazu und zeigen kein „nicht gesendet“; ihr Knopf in der
Zeile heißt „Direkt an Base senden“, und mit Konto verschwindet der Sammelknopf, solange nichts wartet); ohne Kopplung
heißt der Knopf „Mit Base koppeln“ und führt zu „Verbindungen“. **An Base senden** sendet einen
Flug einzeln, auch einen ohne erkannten Start oder einen, der in Base gelöscht wurde (dann fragt
Base wieder). Bei jedem Flug steht, ob er „nicht gesendet“, „gesendet“, „In Base bestätigen“
(wartet in Base auf die Antwort auf „… wurde in Base gelöscht. Neu anlegen?“; auf „derselbe Flug?“
wartet Sky nicht, der Flug gilt dann schon als „gesendet“) oder „In Base gelöscht“ ist; eine Datei, die Sky nicht lesen
kann oder die zu groß ist, „kann nicht gesendet werden“. Beim Senden stehen dort der Fortschritt und
**Abbrechen**, am Ende eine Zusammenfassung wie „3 gesendet, 1 in Base gelöscht, 1 Fehler“ mit dem Grund, falls es
vorher aufgehört hat. **Gesendet wird nur, während das Vario gestoppt ist** („Senden geht nur, wenn
Sky gestoppt ist.“): **Start** oder das Verlassen der App hält ein laufendes Senden sofort an, das
nächste Senden macht dort weiter. Zum Testen ohne iPhone sendet `tour-send --sky` wie Sky (siehe
[Kommandozeile](#kommandozeile)); der Desktop-Selbsttest von Sky koppelt und sendet gegen
`share-serve --pair` (siehe [apps/sky/CLAUDE.md](apps/sky/CLAUDE.md)).

**Keine Verschlüsselung:** Wie bei Karten und Routen geht alles im Heimnetz **unverschlüsselt**
über das Netz; wer im selben Netz mitliest, kann Touren und Fotos sehen. Die Signaturen schützen
anderes: Base nimmt nur Anfragen von gekoppelten Geräten an, jede Anfrage ist mit dem Schlüssel
des Geräts bestätigt und lässt sich nicht wiederholen, und Trail sendet erst, wenn sich Base mit
demselben Schlüssel ausgewiesen hat. Ein anderes Gerät unter der alten Adresse von Base bekommt
deshalb keine Tour von Trail. Das Mitlesen verhindern sie nicht. Ein kleiner Rest bleibt:
Übernimmt ein anderes Gerät die Adresse von Base, unmittelbar nachdem sich Base ausgewiesen hat,
kann es den Inhalt von höchstens einer Anfrage bekommen (höchstens 4 MiB), nie den einer zweiten. **Schalte die Freigabe in Netzen aus, die nicht deine
eigenen sind.**

Kartenstil: Wanderwege nach SAC-Skala (braun gestrichelt = Wanderweg, rot = Bergwanderweg,
blau gepunktet = alpin), MTB-Trails farbig hinterlegt nach Singletrail-Skala (grün S0, blau
S1, orange S2, schwarz ab S3), markierte Routen als breite Linien (rot Wandern, blau Rad,
orange MTB).

**Topo Winter (offline)** zeigt statt der Sommerrouten die Hangneigung in den Klassen der
Lawinenkarten (gelb 30–35°, orange 35–40°, rot 40–45°, violett über 45°; Deckkraft per
Regler), dazu Pisten nach Schwierigkeit, Loipen (türkis gestrichelt) und Skirouten (magenta
gestrichelt). Die Hangneigung wird beim Bau der Region mit `tools/slope-tiles` aus den
Höhendaten berechnet (Gradient nach Horn auf Zoom 13, ca. 6,5 m je Pixel; gröbere Stufen
gemittelt). Sie ist eine Planungshilfe aus einem Geländemodell und ersetzt weder
Lawinenlagebericht noch Beurteilung im Gelände.

```sh
cargo run --release -p slope-tiles -- dem.pmtiles slope.pmtiles   # einzeln aufrufen; --help zeigt Optionen
```

**Höhenlinien** zeichnet die Desktop-App selbst aus den Höhendaten (`maplibre-contour`). Für
MapLibre Native auf dem Handy, das das nicht kann, berechnet `tools/contour-tiles` sie beim Bau
als Vektorkacheln (`contours.pmtiles`, Zoom 11–14, Abstände wie am Desktop; darüber vergrößert
die Karte).

```sh
cargo run --release -p contour-tiles -- dem.pmtiles contours.pmtiles   # --bounds w,s,o,n für einen Ausschnitt
```

Die Stile werden aus `scripts/make-style.py` erzeugt (`styles/topo-summer.json`,
`styles/topo-winter.json`).

**Dunkelmodus für OLED:** Trail und Sky schalten Karte und Bedienung zwischen Hell und Dunkel
um. `core-maps` färbt die hellen Stile dafür zur Laufzeit um (`crates/core-maps/src/dark.rs`),
der Grund ist echt schwarz. Das Relief ist zuschaltbar, in Trail als Regler, in Sky als
Schalter. Die Hangneigungsfarben der Winterkarte bleiben unverändert. Eine neue Farbe in
einem Stil braucht einen Eintrag in der Palette, sonst schlägt der Test fehl. Base hat keinen
Umschalter: Die Bedienung ist nur dunkel, die Karte behält die hellen Stile.

Kartendaten: © OpenStreetMap-Mitwirkende (ODbL), Schema © OpenMapTiles (CC BY), Höhendaten
über Mapterhorn (u. a. Bayerische Vermessungsverwaltung, geoland.at, Copernicus); die genauen
Angaben stehen im Manifest jeder Region und in der Karte unten rechts.

## ZeroGrid Server

`zerogrid-server` ist ein eigenes Programm (`apps/server`), das fertige Regionspakete aus einem
Ordner ausliefert und Uploads annimmt. Es ist für ein **privates Netz** gedacht (Heimnetz oder
VPN) und läuft später auf einem eigenen Rechner. Die Apps laden den Katalog und die Pakete wie
bei „Im Heimnetz freigeben“ (`catalog.json`, `packages/<id>/<version>/…`). Base veröffentlicht
Regionen dorthin (siehe [Auf den Server veröffentlichen](#auf-den-server-veröffentlichen)); Trail
und Sky laden sie über ihr Feld **Server** (siehe [Offline-Karten](#offline-karten)). Daneben lässt
sich der Server mit `curl` bedienen.

**Nicht ins Internet stellen.** Der Server hat kein TLS, Lesen braucht keinen Schlüssel, und
er beendet keine Verbindung, deren Gegenstelle nichts mehr liest (kein Schreib-Zeitlimit). Das
Standard-`listen` ist deshalb `127.0.0.1:8770`. Für den Betrieb wird die Adresse des VPNs oder
Heimnetzes eingetragen, nie eine öffentliche. Der Schlüssel (`Authorization: Bearer …`) geht
unverschlüsselt über das Netz, wie alles andere auch.

### Bauen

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

### Konfiguration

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

### Starten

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

### Dauerbetrieb zu Hause mit VPN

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
   von überall.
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

### Konten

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
Datenbank auf Schema 5 (nur neue Tabellen, für den [Weckruf](#weckruf-über-apple)). Eine ältere
Version des Servers startet danach mit diesem `data` nicht mehr („database schema 5 is newer than
this program knows“); zurück geht es nur mit der Sicherung. Das gilt auch, wenn `[apple]` gar nicht
eingetragen ist. Eine ältere Version startet außerdem nicht mit einem `server.toml`, in dem
`[apple]` steht.

### Weckruf über Apple

Mit dem Abschnitt `[apple]` weckt der Server das iPhone des Empfängers, wenn eine Nachricht für ihn
ankommt, auch wenn Trail geschlossen und das iPhone gesperrt ist. Über Apple geht dabei kein Inhalt:
Trail holt Name und Text selbst beim Server, durchs VPN (siehe [iOS](#ios), „Mitteilungen“). Ohne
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

### Konten in Base

Solange Base kein Konto kennt, arbeitet es wie bisher ohne Anmeldung. Hat der Server unter
**Einstellungen → Verbindungen → Server** Konten, stehen unter der Statuszeile „Konto anmelden“
und „Einladung einlösen“; die Zeile **Konto** oben in den Einstellungen führt ohne Konto dorthin
und mit Konto zur Seite „Konto“. Die Adresse ist dieselbe wie zum Veröffentlichen; Konten nutzen davon nur Schema,
Rechner und Port.

- **Erste Anmeldung:** Liegen schon Touren, Routen, Flüge, Gegenstände oder Module auf dem Rechner, fragt Base, ob
  sie künftig zu diesem Konto gehören („Übernehmen“). **Das lässt sich nicht zurücknehmen;
  vorher den Datenordner sichern.** Ein zweites Konto übernimmt nichts.
- **Anmeldeseite:** Sobald es ein Konto gibt, beginnt Base mit „Wer bist du?“: Konto wählen,
  Passwort, Enter. Karte, Listen und Tasten dahinter sind gesperrt. „Anderes Konto anmelden“
  (Anmeldename und Passwort) und „Einladung einlösen“ fügen weitere Konten hinzu.
- **Wechseln:** Unten in der Leiste steht der Name der angemeldeten Person; ein Klick öffnet
  **Einstellungen → Konto** mit „Abmelden“. Abmelden
  speichert vorher Notizen, Flugbuch und Namen wie beim Schließen und fragt, wenn eine geplante
  Route nicht gespeichert ist. Danach ist niemand angemeldet; jeder sieht nur seine Touren,
  Flüge, Routen, Rückfragen und gekoppelten Geräte.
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

**Heimnetz-Freigabe:** Die [Freigabe im Heimnetz](#im-heimnetz-freigeben) fragt nach keiner
Anmeldung. Jedes Handy im Heimnetz bekommt die Routen des Kontos, das gerade in Base angemeldet
ist, auch das Handy des anderen Nutzers. Ist niemand angemeldet, etwa nach jedem Start von
Base, bekommt es keine Routen. Karten gibt die Freigabe immer an alle.

Die Konten in Base hängen am Ordner `data` des Servers: Geht er verloren oder wird er ersetzt,
lässt sich das Übernommene nicht mehr öffnen (siehe [Konten](#konten)).

### Abgleich

Ist ein Konto angemeldet, gleicht Base dessen Touren, Routen, Flüge, Ausrüstung, Module und Packlisten von selbst mit dem Server ab: jede Minute,
3 Sekunden nach einer Änderung hier und ohne Server alle 30 Sekunden bis 15 Minuten wieder. Was
ein anderes Gerät desselben Kontos (Base, Trail oder Sky) geändert hat, kommt so hierher und umgekehrt.

- **Was abgeglichen wird:** Touren mit Namen, Track, Abschnitten, Fotos und Notizen (auch
  Sprachnotizen), gespeicherte Routen mit Namen und Plan und Flüge (siehe
  [Flüge](#flüge-im-abgleich)), Gegenstände, Module und die Packlisten der Routen (Angaben, Haken,
  Gestrichenes, von Hand Dazugenommenes), auch das Löschen. Base holt alle Fotos und Sprachnotizen selbst.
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
  mit Anhängen (siehe [iOS](#ios), „Nachrichten“). Sky zeigt keine Nachrichten.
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
  vorher, was dabei verloren geht (etwa „2 Flüge“, „1 Gegenstand“ oder „3 Packlisten“).

Der erste Abgleich nach der Anmeldung lädt alle Touren mit ihren Fotos und alle Routen auf den
Server; dort muss genug Platz sein.

**Erster Abgleich vorhandener Daten** (Touren, die schon vor der Anmeldung auf mehreren Geräten
lagen, etwa direkt an Base gesendet):

- Löschungen von vor dem ersten Abgleich werden nicht übertragen; was auf einem anderen Gerät noch liegt, kommt zurück. Das gilt auch für Routen beim ersten Abgleich mit Routen: eine früher auf dem iPhone gelöschte Route, die in Base noch steht, kommt aufs iPhone zurück, und eine früher in Base gelöschte Route, die das iPhone noch hat, steht wieder in Base.
- Fotos, die schon auf beiden Geräten liegen, werden nicht neu übertragen.
- Liegt dieselbe Aufzeichnung auf zwei Geräten mit verschieden genauen Punkten (etwa nach direktem Senden an Base), behält das Gerät mit den reicheren Punkten sie und lädt sie hoch; das andere bekommt sie. Die frühere Anlagezeit bleibt.
- Flüge, die schon in Sky und in Base liegen (früher direkt gesendet oder als Datei importiert), bleiben je ein Flug; im Flugbuch ändert sich nichts. Ein Flug, der früher in Base gelöscht wurde und dessen Datei noch in Sky liegt, steht danach wieder in Base; was weg soll, noch einmal löschen.

#### Flüge im Abgleich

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
- Das Senden an Base mit Kopplung bleibt daneben, wie unter [Touren von Trail empfangen](#touren-von-trail-empfangen) beschrieben.

#### Was zu sichern ist

- **Server:** der Ordner `data` als Ganzes (siehe [Konten](#konten)). Dort liegen jetzt auch die
  IGC-Dateien, das Flugbuch und die Nachrichten.
- **Base:** der ganze Datenordner (siehe „Backup“ unter [Bauen und starten](#bauen-und-starten)),
  mit Datenbank, `media/` und `flights/`. Ab Schema 12 öffnet eine ältere Base ihn nicht mehr.
  Mit den Nachrichten geht die Datenbank auf Schema 15, mit ihren Anhängen auf Schema 16; auch
  danach öffnet eine ältere Base sie nicht mehr. Die Dateien der Anhänge liegen im Ordner `chat/`.
  Für Trail gilt dasselbe: Mit den Anhängen geht seine Datenbank auf Schema 16, ein älteres Trail
  öffnet sie danach nicht mehr.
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

### Auf den Server veröffentlichen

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

### Anfragen mit `curl`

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

## Routenplanung

Routen werden vollständig auf dem Gerät berechnet (Valhalla im Prozess, Routingdaten aus dem
Regionspaket). Eine Route besteht aus **Teilstücken** zwischen je zwei Wegpunkten; jedes
Teilstück hat sein eigenes Profil und muss in einer installierten Region liegen. So lassen
sich lange und gemischte Touren planen (z. B. mit dem Rad zum Berg, dann zu Fuß weiter).

1. Unter **Route planen** ein Profil wählen. Die Regler darunter gehören zum Profil
   (z. B. Wandern: Schwierigkeit bis T1–T6 nach SAC-Skala, Steigungen meiden ↔ egal).
2. **Wegpunkte setzen** drücken und in die Karte klicken: erster Klick Start, weitere Klicks
   Zwischenziele und Ziel. Jeder neue Punkt bekommt ein Teilstück mit dem gewählten Profil;
   ein Wechsel von Profil oder Reglern gilt für das letzte Teilstück und alle neuen.
   Nur geänderte Teilstücke werden neu berechnet; **Letzten entfernen** nimmt nur das
   letzte Teilstück weg.
3. Punkte lassen sich ziehen. Ein Klick auf einen Punkt öffnet ein Menü: **Etappenende**
   (z. B. ein Nachtlager; eckiger Marker) oder **Entfernen** (die Nachbarn werden mit dem
   Profil des Teilstücks davor verbunden).
4. Angezeigt werden Distanz, Zeit, Auf- und Abstieg, niedrigster/höchster Punkt, bei mehreren
   Etappen eine Zeile je Etappe, und das Höhenprofil (Zeiger über dem Profil zeigt die Stelle
   in der Karte). Karte und Höhenprofil sind nach Profil eingefärbt, darunter steht die
   Legende; Etappengrenzen sind gestrichelt. Höhen kommen aus dem Geländemodell der Region,
   nicht aus dem Router. Ein Teilstück, das sich nicht berechnen lässt, erscheint als
   gestrichelte rote Luftlinie und zählt nicht mit; die übrigen bleiben stehen.
5. **Speichern** legt die Route in der Liste darunter ab. Ein Klick wählt sie, in der Leiste
   lädt **Laden** sie wieder (ein Doppelklick auf die Zeile ebenso), „⋯ → Löschen“ löscht sie
   (mit Konto nach Rückfrage, weil sie dann auf allen Geräten verschwindet).
   **Als GPX exportieren** schreibt sie mit Höhen: je Etappe ein Track, je Aktivität ein
   Abschnitt, Etappenenden als Wegpunkte. Routen aus älteren Versionen werden beim Öffnen neu
   berechnet.

Valhalla begrenzt je Anfrage die Summe der Luftlinien (Wandern 250 km, Rad 500 km, Auto
5 000 km). Weil jedes Teilstück einzeln gerechnet wird, gilt das nur noch je Teilstück.

| Profil | Rechnet mit |
|---|---|
| Wandern | Fußwege bis zur gewählten SAC-Schwierigkeit; Gehzeit zusätzlich nach DIN 33466 (4 km/h, 300 Hm/h auf, 500 Hm/h ab) – die Zeit des Routers ist im Gebirge zu kurz |
| MTB | unbefestigte Wege und Pfade, wenig Straße |
| Trekkingrad | Radwege und ruhige Straßen, mäßig schlechter Belag |
| Rennrad | Asphalt |
| Longboard | wie ein Rad, nur wo Räder fahren dürfen: meidet Steigungen und schlechten Belag, bevorzugt Radwege; Zeit mit 15 km/h |
| Auto | Straßen |
| Skitour (manuell) | gerade Linien zwischen den Wegpunkten, Höhenprofil und DIN-Gehzeit aus dem Gelände; braucht keine Routingdaten |

**MTB-Schwierigkeit:** Wege schwerer als S2 (`mtb:scale` ≥ 3) sind für alle Radprofile
gesperrt. Die Grenze wird beim Bau der Routingdaten festgelegt, nicht pro Route:

```sh
scripts/build-region.sh isarwinkel-achensee --steps routing,manifest --max-mtb-scale 3 --force
```

Danach die Region in der App aktualisieren. Was Valhalla für MTB kann und was nicht (keine
aktive Bevorzugung von Trails, keine Schwierigkeitsgrenze pro Route), steht mit Beispielrouten
in [PLAN.md](PLAN.md), Abschnitt 3.3.

## Kommandozeile

```sh
cargo run --release -p track-cli -- stats tour.gpx                  # Aktivität aus <type>
cargo run --release -p track-cli -- stats tour.gpx --activity mtb   # bike | longboard | mtb | hike | ski_tour
cargo run --release -p track-cli -- stats tour.gpx --json
cargo run --release -p track-cli -- stats tour.gpx --set ele_threshold_m=5   # Parameter überschreiben
cargo run --release -p track-cli -- record tour.gpx --db test.sqlite         # GPX in eine Datenbank aufzeichnen
```

Eine Sportart in allen Touren eines Kontos einmalig umstellen (etwa „Rad“ auf „Longboard“; nur
Abschnitte dieser Sportart, keine Pausen, keine Flüge; eine Tour, deren Name auf die alte
Sportart endet wie „2026-12-09 13:24 Rad“, heißt danach nach der neuen). Vorher alle Geräte abgleichen, Base
schließen und den Datenordner sichern; alle Geräte brauchen eine Version, die die neue Sportart
kennt, bevor Base wieder abgleicht. Ohne `--apply` listet der Lauf nur auf:

```sh
cargo run -p core-app --example retag_activity -- ~/.local/share/de.zeibig.zerogrid.base/outdoor.sqlite bike longboard --login <name>
cargo run -p core-app --example retag_activity -- ~/.local/share/de.zeibig.zerogrid.base/outdoor.sqlite bike longboard --login <name> --apply
```

**Touren senden ohne iPhone:** Zwei Testprogramme aus `crates/core-share` ersetzen Trail und Base.
Beide arbeiten nur in einem Ordner, den man angibt; nimm dafür immer einen neuen Ordner aus
`mktemp -d`, nie den Datenordner von Base.

- `share-serve --data <ordner> --port <port> --pair` ist eine Base ohne Oberfläche. Es gibt
  `serving <adresse>` und `pair <code>` aus, wartet dann und nimmt Touren an. **Der Code enthält den
  Schlüssel und gilt einmal und 10 Minuten.** Die Adresse im Code ist `127.0.0.1`: Er taugt für
  `tour-send` auf demselben Rechner, nicht für ein echtes iPhone. Der Server lauscht auf allen
  Schnittstellen, also nicht in fremden Netzen laufen lassen.
- `tour-send --data <ordner>` ist ein „iPhone“ mit eigenem Ordner. `--pair <code>` koppelt; besser
  steht der Code in `ZEROGRID_PAIR_CODE`, dann taucht der Schlüssel nicht in der Liste der Prozesse
  auf (jeder Aufruf mit dem Code koppelt neu). `--import <tour.zip>` legt eine Tour im Ordner des
  „iPhone“ an, `--send-all` sendet alle Touren, die für das Sammelsenden zählen, und
  `--stop-after <bytes>` hält an, sobald Base so viele Bytes bestätigt hat. Ein zweiter Aufruf setzt
  das Unterbrochene fort. Ein leerer `--data`-Wert wird bei beiden Programmen abgelehnt, bevor etwas
  angelegt wird.
- `tour-send --data <ordner> --sky` ist stattdessen ein „Sky“ und sendet IGC-Dateien; sein Ordner ist
  `<ordner>/sky`. `--flight <datei.igc>` (mehrmals möglich) sendet die Dateien einzeln, mit
  `--send-all` alle zusammen als Sammelsenden; `--pair`, der Code in `ZEROGRID_PAIR_CODE` und
  `--stop-after` gelten wie oben, `--import` nicht; `--send-all` braucht mindestens ein `--flight`.
  Je Datei steht `<name>: <status>` da, bei einem Fehler mit seinem Code in Klammern. Eine Datei, die
  fehlt oder keine normale Datei ist, wird nicht gesendet und steht als `<name>: not_sent (flight_file)`
  da. Nach einem Halt (`--stop-after`) oder einem Fehler wird keine weitere Datei gesendet. Nimm nur
  erfundene IGC-Dateien.

Beide Terminals starten im Projektordner (der Pfad der ZIP ist relativ). Jedes legt seinen eigenen
Ordner an und löscht ihn am Ende; ohne gesetzte Variable bricht der Befehl ab, bevor ein Programm
startet. Jeder Block unten ist ein Schritt, wird für sich kopiert (ohne den Text drumherum) und lässt sich als
Ganzes einfügen; Erklärungen stehen zwischen den Blöcken, weil Kommentare in einer interaktiven zsh nicht
gelten. Wer von vorn beginnt, führt zuerst die Blöcke „am Ende“ aus; sonst bleibt der alte Ordner, in dem
der Schlüssel liegt, auf der Platte. Läuft ein Block nach dem Einfügen nicht los, einmal Enter drücken
(nicht bei der Frage nach dem Code).

**Terminal 1 (Base).** Dieser Block legt den Ordner an und startet den Server. Er läuft im Vordergrund und
zeigt `serving …` und `pair …`:

```sh
ZEROGRID_TEST_BASE_DIR=$(mktemp -d)
cargo run --release -p core-share --bin share-serve -- --data "${ZEROGRID_TEST_BASE_DIR:?}" --port 18765 --pair
```

Strg-C beendet den Server. Erst danach, am Ende, den Ordner löschen (ein Befehl, der während des Servers
schon eingefügt wäre, ginge mit Strg-C verloren):

```sh
rm -rf "${ZEROGRID_TEST_BASE_DIR:?}"
unset ZEROGRID_TEST_BASE_DIR
```

**Terminal 2 („iPhone“).** Zuerst der Ordner:

```sh
ZEROGRID_TEST_PHONE_DIR=$(mktemp -d)
```

Dann koppeln und senden. Dieser Block prüft zuerst den Ordner und fragt dann nach dem Code. Erst wenn die
Zeile „Code einfügen, dann Enter …“ dasteht, den Code aus der Zeile `pair …` von Terminal 1 kopieren,
einfügen und Enter drücken; er wird nicht angezeigt. `--stop-after 1` hält an, sobald Base ein Byte
bestätigt hat:

```sh
(
  : "${ZEROGRID_TEST_PHONE_DIR:?}"
  printf 'Code einfügen, dann Enter (er wird nicht angezeigt): '
  read -r -s ZEROGRID_PAIR_CODE
  echo
  export ZEROGRID_PAIR_CODE
  cargo run --release -p core-share --bin tour-send -- --data "${ZEROGRID_TEST_PHONE_DIR:?}" \
    --import fixtures/tours/zugspitze-mini.zip --send-all --stop-after 1
)
```

Der Block läuft in einer Subshell `( … )`: Der Code steht nur dort in der Variablen. Er kommt weder in die
Befehlsliste (History) noch in die Argumentliste der Prozesse; solange die Programme laufen, steht er in
deren Umgebung, und derselbe Benutzer kann ihn dort lesen (`ps e`, `/proc/<pid>/environ`). Wenn die
Subshell endet, auch mit Strg-C, ist er weg; ein `unset` braucht es nicht. Jeder Aufruf mit dem Code koppelt
neu, deshalb bekommt der zweite Aufruf ihn nicht.

Ein zweiter Aufruf setzt das Unterbrochene fort:

```sh
cargo run --release -p core-share --bin tour-send -- --data "${ZEROGRID_TEST_PHONE_DIR:?}" --send-all
```

Am Ende den Ordner löschen:

```sh
rm -rf "${ZEROGRID_TEST_PHONE_DIR:?}"
unset ZEROGRID_TEST_PHONE_DIR
```

Statt `share-serve` lässt sich auch Base selbst nehmen
(`OUTDOOR_DATA_DIR=$(mktemp -d)`, „Einstellungen → Verbindungen → Gerät verbinden“, mit
`OUTDOOR_PAIR_CODE_COPY=1` auch „Code kopieren“).

## ZeroGrid Sky

Sky ist ein Flugcomputer für Gleitschirme auf dem iPhone: Vario mit Ton, Aufzeichnung, Flugkarte
und Hilfen für Thermik und Landung. **Sky ist kein zertifiziertes Instrument** und ersetzt weder
Luftfahrtkarten noch NOTAMs noch den eigenen Blick. Vieles ist bisher nur am Boden, in Tests und
im Simulator geprüft und kaum im Flug; die Werte sind als Hilfe gedacht, nicht als Entscheidung.

Die App hat vier Seiten: **Instrumente**, **Karte**, **Flüge** und **Einstellungen**. „Start“ auf
„Instrumente“ schaltet das Vario ein, „Stopp“ beendet die Sitzung. Vario, Ton und Aufzeichnung
laufen bei gesperrtem Bildschirm weiter; dafür braucht Sky die Standortberechtigung „Immer“
(fehlt etwas, sagt es die Assistenzzeile).

- **Vario und Ton:** Der Steigwert kommt aus Luftdruck und Beschleunigung. Steigton ab +0,2 m/s,
  Sinkton ab −2,5 m/s, dazwischen Stille; Schwellen, Lautstärke und Dämpfung sind einstellbar.
  Der Ton spielt trotz Stummschalter und mischt sich mit anderen Apps. Mit „Ton erst ab Start“
  (Vorgabe an) bleibt er am Boden stumm.
- **Instrumente:** Steigwert, Höhe, Tempo, Kurs, Gleitzahl über Grund und Wind. Den Wind schätzt
  Sky aus geflogenen Kreisen, die Sterne daneben sagen, wie sicher die Schätzung ist. Zwischen
  Vario und Kacheln steht die **Assistenzzeile** mit dem gerade Wichtigsten (siehe unten).
- **Start und Landung** erkennt Sky selbst: Start ab 20 m über dem Gelände einer installierten
  Region, gezählt ab der Höhe, die im Stand gemessen wurde; ohne Gelände ab 15 km/h. Landung nach
  30 s Ruhe am Boden (ohne Gelände 60 s). Eine Sitzung kann mehrere Flüge enthalten. Sky zeigt dazu
  „Bereit“, „In der Luft“ oder „Gelandet“. Bekannte Grenzen: In der
  Seilbahn entsteht ein Scheinflug, und wo GPS-Höhe und Geländemodell 20 m und mehr
  auseinanderliegen, wird die Landung nicht erkannt; der Flug endet dann mit „Stopp“.
- **Aufzeichnung:** Jeder Flug wird eine IGC-Datei (1 Punkt je Sekunde, alle 10 s gesichert) im
  Ordner `flights`, sichtbar in der App „Dateien“. Die Dateien sind nicht signiert, also nichts
  für Wettbewerbe oder Rekorde. „Flüge“ listet sie, „Statistik“ dort zählt sie zusammen (siehe
  [Statistik](#statistik)).
- **Karte:** die Flugkarte aus installierten Regionen, ohne Netz, hell oder dunkel (echtes Schwarz
  für OLED), mit Stromleitungen, Seilbahnen, Start- und Landeplätzen, dem eigenen Weg und dem
  Landepunkt. Regionen lädt Sky von Base im WLAN oder vom eigenen Server (siehe
  [Offline-Karten](#offline-karten)). Ohne Region zeigt Sky eine Online-Karte, aber kein
  Gelände: Dann fehlen Landepunkt und Thermikpunkte, und Start und Landung gehen nach der
  Geschwindigkeit.
- **Landepunkt:** Mit der aktuellen Gleitzahl rechnet Sky, wo der Schirm in Flugrichtung das
  Gelände erreicht, zeigt ein Kreuz auf der Karte und Richtung und Entfernung in der
  Assistenzzeile.
- **Lufträume:** „Lufträume aktualisieren“ lädt die gewählten Länder von openAIP (CC BY-NC 4.0,
  nur auf Knopfdruck). Die Karte zeigt sie, ein Tipp listet die Lufträume an der Stelle. Im Flug
  warnt Sky in zwei Stufen (Vorwarnung, Alarm) mit Ton und Banner; Abstände und Vorwarnzeit sind
  einstellbar. Die Daten sind zum Lernen gedacht, maßgeblich bleiben die amtlichen Karten.
- **Thermikkarte:** Der Knopf „Thermik“ auf der Karte legt die Thermikkarte von
  [thermal.kk7.ch](https://thermal.kk7.ch) halb durchsichtig darüber (Vorgabe aus). Den Layer
  wählt Sky nach Jahreszeit und Tageszeit oder man legt ihn fest. Kacheln, die einmal zu sehen
  waren, bleiben auf dem Gerät und sind danach ohne Netz da.

### Thermikassistent

Unter „Einstellungen → Thermikassistent“ ein- und ausschaltbar.

- **Beim Kreisen** ersetzt ein Kreisbild die Kacheln Tempo, Kurs und Gleitzahl: ein Punkt je
  GPS-Messung des letzten Kreises, groß bei starkem Steigen, hohl bei Sinken, die Flugrichtung oben,
  ein Pfeil zum Schwerpunkt des Steigens. Die Assistenzzeile sagt „Verlagern“ mit Pfeil oder
  „Zentriert · Ø +1,4“. Wie lange das Bild nach dem Kreisen bleibt, ist einstellbar (10 bis 60 s).
- **Nach dem Kreisen** zeigt die Zeile den Weg zurück, etwa „Bart +1,8 · 240 m“ mit Pfeil, für
  die eingestellte Zeit (2, 5 oder 10 Minuten, oder aus). Die Bärte des Flugs stehen als Punkte
  mit ihrem mittleren Steigen auf der Karte.
- **Thermikpunkte** (eigener Schalter, Vorgabe aus): Orte, an denen laut kk7 oft Thermik steht.
  Die Zeile zeigt den nächsten Punkt, den der Schirm mit Reserve erreicht, etwa „Thermik 1,8 km“
  mit Pfeil; auf der Karte hat er einen Ring. Gerechnet wird mit der gemessenen Gleitzahl je
  Richtung und dem Wind, nie besser als ein Schulschirm, mit der eingestellten Reserve über dem
  Punkt (Vorgabe 150 m) und einer Gleitbahn mindestens 50 m über dem Gelände. Was Sky nicht sicher
  rechnen kann, zeigt es nicht.
- **Umschalten:** Gibt es mehrere Zeilen (Bart, Thermik, Landepunkt), steht „⇄“ in der Zeile,
  und ein Tipp wechselt reihum. Der Landepunkt ist so immer einen Tipp entfernt.

**Wann Sky die Thermikpunkte holt:** nur am Boden und nie im Flug. Mit laufendem Vario holt Sky
einmal die Umgebung des Standorts (30 km in jede Richtung) und dazu die Ausschnitte, die man sich
mit „Thermik“ auf der Karte ansieht. Die Punkte bleiben 30 Tage auf dem Gerät. Wer in einem
Fluggebiet ohne Netz startet, sieht sich die Gegend also vorher zu Hause auf der Karte an oder
startet das Vario einmal dort, wo es Netz gibt. „Thermik-Speicher leeren“ löscht Kacheln und
Punkte. Die Daten von kk7 stehen unter CC BY-NC-SA 4.0 (nur nicht-kommerziell); Quelle und
Regeln: [docs/DATENQUELLEN.md](docs/DATENQUELLEN.md).

### Netz, Daten und Bau

- **Ohne Netz** gehen Vario, Aufzeichnung, Karte aus Regionen, Lufträume, Warnungen und alle
  Rechnungen. **Netz brauchen** nur das Laden von Regionen, Lufträumen, Thermikkacheln und
  Thermikpunkten, das Senden an Base und der Abgleich mit dem Server.
- **Flüge weitergeben:** direkt an Base im WLAN (siehe
  [Touren von Trail empfangen](#touren-von-trail-empfangen), „Flüge von Sky“) oder über ein Konto
  am eigenen Server (siehe [Abgleich](#abgleich)). Beides nur, während das Vario gestoppt ist.
- **Wie gerechnet wird:** [docs/ALGORITHMEN.md](docs/ALGORITHMEN.md), Abschnitte 8 (Gleitzahl,
  Landepunkt, Wind), 9 (Start und Landung), 10 (Thermikkarte), 12 (Thermikassistent) und 13
  (Thermikpunkte).
- **Bauen und testen:** Sky ist eine Tauri-App (Rust, Oberfläche in HTML und JavaScript). Der Bau
  für das iPhone geschieht auf einem Mac, siehe [docs/sky/ios-test.md](docs/sky/ios-test.md). Auf
  dem Desktop läuft Sky nur als Entwicklungswerkzeug mit einem simulierten Flug; Aufbau, Befehle
  und Selbsttests stehen in [apps/sky/CLAUDE.md](apps/sky/CLAUDE.md).

## iOS

Die iOS-App (`apps/trail/`, SwiftUI und MapLibre Native) zeigt die Sommer- und Winterkarte
samt Hangneigung und Höhenlinien offline aus installierten Regionen, dazu die eigene
Position. Routen plant sie ohne Netz, mit Valhalla in der App (valhalla-mobile) und der
Planungslogik des Rust-Kerns. Regionen und Routen holt sie im Heimnetz vom Desktop, ohne
Kabel. Touren zeichnet sie mit Abschnitten je Sportart und erkannten Rasten auf und sendet sie
im Heimnetz an Base.

**Das Blatt:** Unten liegt ein Blatt in drei Stufen, das sich hochziehen lässt. **Unten** steht
eine Zeile (zwei bei der Aufzeichnung: Art und Dauer, darunter Strecke, Aufstieg und Tempo; sonst
die Summen der Route oder ein Hinweis) mit Profil, Führen, Rückgängig, Leeren und „Aufzeichnen“.
**Halb** zeigt darunter „Unterwegs“ (sechs Kacheln, Pause und Beenden), solange aufgezeichnet
oder geführt wird, und immer „Route“ (Relief und Hangneigung, Wegewahl, Höhenprofil, Zahlen,
Etappen, Speichern), auch bei einer Aufzeichnung ohne Route; gibt es beides, wählt ein
Umschalter. **Ganz oben** gehört das Blatt den fünf Reitern **Routen**, **Touren**, **Karten**,
**Packen** und **Einstellungen**; die Zeile mit Werten und Knöpfen fehlt dort, auch während einer
Aufzeichnung und über einer offenen Tour. Solange geführt wird, steht über den Reitern die
Führungsleiste mit denselben Angaben wie auf der Karte und dem Beenden. Über dem Blatt liegen
rechts „Wegpunkte setzen“, der Knopf der Nachrichten, der Kamera- und der Standort-Knopf; bei
laufender Aufzeichnung steht statt der Kamera die Reihe **Foto · Sprachnotiz · Text**, die mit dem
Blatt wandert und bei ganz hochgezogenem Blatt oder offener Suche verschwindet (eine laufende
Sprachnotiz bleibt sichtbar, damit „Stopp“ erreichbar ist; ganz oben steht sie unten im Blatt).

**Unterwegs-Daten:** Sechs Kacheln, die Aufzeichnung oder Führung zeigt: Tempo, Ø Tempo, Höhe,
Aufstieg, Abstieg, Strecke, Zeit, Zeit in Bewegung, „Noch bis Ziel“, „Ankunft etwa“ und Uhrzeit
stehen zur Wahl (Voreinstellung: Tempo, Höhe, Aufstieg, Ø Tempo, Strecke, Noch bis Ziel). Unter
den Kacheln führt „Anpassen“ zu **Einstellungen → Unterwegs-Daten**: bis zu sechs anhaken, zum
Sortieren ziehen; die Auswahl gilt für alle Aktivitäten. Ein Wert, den es gerade nicht gibt,
zeigt „–“. Bei Führung ohne Aufzeichnung zählen die Kacheln ab Beginn der Führung, gespeichert
wird davon nichts. Gerechnet wird im Rust-Kern (`trip_status`), Swift fragt einmal je Sekunde.

**Blickrichtung:** Der Standortpunkt hat einen Kegel, der zeigt, wohin das iPhone zeigt (Kompass).
Ohne verlässlichen Kompasswert (schlechter als 30°, oder neben einem Magneten) gibt es keinen
Kegel; der Kompass läuft nur, solange die Karte sichtbar ist. Im Querformat zeigt der Kegel noch
90° daneben.

**Kamera:** Der runde Knopf rechts über dem Blatt und „Foto“ in der Reihe öffnen eine eigene
Aufnahmeansicht, die nach jedem Foto offen bleibt, bis man „Fertig“ tippt. Sie hat Zoomstufen
(0,5×, 1× und Tele, je nach Gerät), Zwei-Finger-Zoom, den Wechsel zur Frontkamera (das Foto ist
nicht gespiegelt) und zählt die Fotos. Sie nimmt in der größten Auflösung des Geräts. Blitz und
Live Photos gibt es dort nicht; dafür die Kamera-App.

**Statistik:** Im Reiter „Touren“ öffnet der Knopf **„Statistik“** ganz oben in der Liste eine
Seite mit den Zahlen aller Touren (mit Konto die des Kontos; übernommene nur, wenn sie mitzählen
sollen), wie in Base (siehe [Statistik](#statistik)); gerechnet wird aus den gespeicherten Werten
der Touren, ohne Netz. Trail zeigt nur Touren, keine Flüge.

- **Zeitraum:** „4 Wochen“ (Balken je Tag), das Jahr (Balken je Monat, mit „‹ ›“ zwischen dem
  ersten Jahr mit Touren und diesem Jahr) oder „Gesamt“ (Balken je Jahr). In den Kacheln steht
  klein der Wert des Zeitraums davor.
- **Kacheln** Distanz, Aufstieg (mit Abstieg), In Bewegung (mit Pausen) und Touren; darunter
  „Aktivität“ als Balken, umschaltbar zwischen Zeit, Distanz und Aufstieg, und „Sportarten“ mit
  den Summen je Sportart.
- **Rekorde und Meilensteine** gelten immer über alles („immer gesamt“). Ein Tipp auf einen
  Rekord schließt die Seite und öffnet die Tour auf der Karte.
- **„x Touren werden noch berechnet“:** Nach dem Start, nach jedem Abgleich und nach einem
  Kontowechsel rechnet Trail im Hintergrund Touren nach, deren Werte fehlen oder nach älteren
  Regeln gerechnet sind; die Seite zieht von selbst nach. Dabei können sich Distanz, Höhenmeter
  und Zeiten alter Touren leicht ändern. Touren, deren Punkte noch nicht vom Server geholt sind,
  warten.

**Packen:** Der vierte Reiter hat drei Zeilen mit Zahl: **Packlisten**, **Ausrüstung** und
**Module**, mit denselben Regeln und Wörtern wie in Base (siehe [Ausrüstung](#ausrüstung) und
[Packliste](#packliste)); gerechnet wird im Rust-Kern, alles geht ohne Netz. „Packlisten“ öffnet
eine Seite mit den Packlisten des Kontos (je Route „3 von 28“). Ohne Module erklärt der Reiter,
dass zuerst Gegenstände und Module nötig sind, und führt dorthin.

- **Packliste einer Route:** im Reiter „Routen“ die Route aufklappen und „Packliste“ tippen; eine
  Liste, die es schon gibt, öffnet auch ihre Zeile auf der Seite „Packlisten“, und „Fertig“ oder
  Wegwischen führt dorthin zurück. Schließt eine angetippte Mitteilung die Liste, öffnet sich das
  Gespräch statt der Packlisten. Oben Sportarten (die der
  Route mit einem kleinen Kartenzeichen), Dauer und Module, dann Gewicht, „ohne: …“ (höchstens
  drei Namen, nicht aufklappbar) und „n von m gepackt“. Ein Tipp auf eine Zeile hakt ab; nach
  links wischen (oder lange drücken) bietet „Streichen“, „Gestrichene zeigen (n)“ holt mit
  „Zurückholen“ zurück. Dazu „Gegenstand hinzufügen“ (mit Anzahl, auch „Neuen Gegenstand
  anlegen“), „Haken zurücksetzen“ und „Packliste entfernen“.
- **Ausrüstung und Module** wie in Base, je mit Formular („Speichern“, „Abbrechen“, „Löschen“
  mit Rückfrage). Ein Gegenstand mit einer Kategorie, die Trail nicht kennt, steht ganz unten
  (Base blendet ihn aus).
- **Abgleich:** Nach einer Runde lesen die Seiten neu, ein offenes Formular behält das Getippte;
  wurde sein Eintrag woanders gelöscht, schließt es mit Hinweis. Verschwindet die Route der
  offenen Liste, schließt die Seite und meldet „Die Route gibt es nicht mehr.“ Nach einem
  Kontowechsel zeigt der Reiter nichts vom alten Konto; von Hand ist dabei keine Packseite offen
  (sie liegen über dem Blatt mit „Einstellungen“), wäre doch eine offen, schließt sie ohne
  Meldung.

**Nachrichten:** Der runde Knopf mit Sprechblase rechts über der Karte (über Kamera und
Standort-Knopf, bei Blatt unten und halb, auch während einer Aufzeichnung) öffnet die
Nachrichten des Kontos, mit denselben Regeln und Wörtern wie in Base (siehe
[Abgleich](#abgleich)); an ihm steht die Zahl der ungelesenen. Gerechnet wird im Rust-Kern, Trail
zeigt nur an.

- **„Nachrichten“:** die Gespräche, neueste zuerst, mit Name, Vorschau, Zeit und Zahl;
  **„Neue Nachricht“** bietet die Konten des Servers, mit denen es noch kein Gespräch gibt.
  Abgemeldet (oder ohne Zugang) steht dort, dass man sich anmelden muss, mit „Zum Konto“.
- **Das Gespräch:** Nachrichten nach Tagen, eigene rechts; wartende mit „Wartet auf den Server“,
  abgelehnte mit „Nicht gesendet“, „Erneut versuchen“ und „Löschen“. Das Feld hat bis zu fünf
  Zeilen, die Eingabetaste macht einen Zeilenumbruch, gesendet wird mit „Senden“. Langes Drücken
  auf eine Nachricht: „Bei mir löschen“; „⋯“: „Unterhaltung leeren“ (beides mit Rückfrage, beides
  nur im eigenen Konto). Entwürfe bleiben je Gespräch, solange die App läuft.
- **Ankunft:** Bei offener App kommt eine Nachricht über die offen gehaltene Anfrage in etwa einer
  Sekunde an; eine fremde zeigt 8 Sekunden einen Hinweis „Kim: …“ unter der Suche (bei ganz
  hochgezogenem Blatt oben im Blatt), Antippen öffnet das Gespräch. Gelesen ist ein Gespräch nur,
  solange es offen und die App vorn ist; der Lesestand geht an die anderen Geräte des Kontos.
- **Mitteilungen:** Weckt der Server über Apple (siehe [Weckruf über Apple](#weckruf-über-apple)),
  kommt eine neue Nachricht auch bei geschlossener App und gesperrtem iPhone als Mitteilung: oben der
  Name, darunter der Text; ohne Text die Art des Anhangs wie in der Liste („📷 Bild“,
  „📍 Kartenpunkt“, „Route“, „Tour“, „📍 Live-Standort“, „Live-Standort beendet“). Die Erweiterung
  `ZeroGridTrailWake` holt beides beim Server, höchstens 3 Sekunden je Versuch und 15 Sekunden
  insgesamt; erreicht sie ihn nicht, steht dort „ZeroGrid“ und „Neue Nachricht“. Serveradresse und
  Vorschau-Schlüssel liest sie aus einem gemeinsamen Schlüsselbund, lesbar nach dem ersten
  Entsperren und nur auf diesem iPhone; den Kern und die Datenbank benutzt sie nicht. Ob der Text bei
  gesperrtem Bildschirm zu sehen ist, regelt „Vorschauen zeigen“ in den iOS-Einstellungen.
  - **Erlaubnis:** Trail fragt beim ersten Öffnen von „Nachrichten“, nie beim Start, und nur, wenn der
    Server für Trail weckt. Hat Trail die Erlaubnis schon (von der Navigation), meldet es sich ohne
    Frage an, danach bei jedem Start neu.
  - **Schalter:** **Einstellungen → Konto → „Mitteilungen bei neuen Nachrichten“**, je Gerät,
    voreingestellt an; darunter „Apple erfährt nur, dass und wann eine Nachricht kam.“ Aus nimmt die
    Meldung am Server zurück. Wurde iOS noch nie gefragt, fragt das Einschalten. Hat iOS die
    Erlaubnis nicht, steht dort „In den iPhone-Einstellungen ausgeschaltet“ mit „Einstellungen
    öffnen“. Weckt der Server nicht für Trail, fehlt die Zeile.
  - **Antippen** öffnet das Gespräch, bei „Neue Nachricht“ die Liste, auch wenn Trail dabei erst
    startet. Seiten, die nur etwas zeigen (Statistik, Packliste, Ausrüstung, Module, „Routen von
    Base“, ein Foto oder Bild groß, die Kartenseite einer Nachricht), schließen sich. Seiten mit
    Eingabe, Kamera, Fotoauswahl, eine laufende Sprachnotiz und jede offene Rückfrage halten das
    Gespräch zurück, bis man sie schließt; so geht nichts verloren. Aus einem anderen Gespräch wird
    gewechselt, sein Entwurf bleibt.
  - **Trail vorn:** keine Mitteilung, wenn das Gespräch offen ist oder der Hinweis zu sehen sein kann
    (Karte und Blatt); verdeckt eine andere Seite ihn, ein Banner ohne Ton. Mitteilungen der Führung
    bleiben wie bisher.
  - **Aufräumen,** solange Trail vorn ist: Mitteilungen eines Gesprächs verschwinden, wenn es gelesen
    ist (auch in Base) und Trail das nach ihrem Eintreffen bei einem Abgleich erfahren hat;
    „Neue Nachricht“ verschwindet, sobald Trail vorn ist.
  - **Abmelden, Kontowechsel, entzogener Zugang:** Trail löscht den Eintrag im Schlüsselbund und
    seine Mitteilungen und meldet sich bei Apple ab, auch ohne Netz. Ein Start ohne Konto tut
    dasselbe, denn der Schlüsselbund überlebt das Löschen der App.
- **Anhänge senden:** Das „+“ neben dem Feld bietet „Kamera“,
  „Bilder …“ (höchstens 10 auf einmal), „Mein Standort“, „Punkt von der Karte“, „Tour …“ und
  „Route …“. Bilder zeigt Trail vor dem Senden noch einmal; jedes wird eine eigene Nachricht, der
  Text im Feld geht mit dem ersten mit. Ein Bild aus der Kamera landet weder in „Fotos“ noch in einer
  laufenden Aufzeichnung. Ein Bild geht verkleinert (höchstens 2048 Pixel an der langen Kante, als
  JPEG) und ohne Aufnahmeort hinaus; mit **Einstellungen → Konto → „Bilder in voller Auflösung
  senden“** geht die Datei, wie sie ist, samt Aufnahmeort. Rohbilder (ProRAW/DNG) kann Base dann
  nicht zeigen.
- **„Senden an …“** gibt es auch an der Tour, in der aufgeklappten Zeile einer Route, am Suchtreffer,
  am Punkt der Karte und am großen Foto einer Tour.
- **Anhänge bekommen:** Ein Tipp öffnet ein Bild groß. „Auf Karte“ und „Ansehen“ zeigen Punkt, Route
  oder Tour auf einer eigenen Kartenseite; geplante Route, Aufzeichnung und Führung bleiben, wie sie
  sind. „Übernehmen“, „Öffnen“ und „Ergänzen“ wie in Base. Fotos einer Tour warten unterwegs auf
  WLAN, „Jetzt laden“ holt sie trotzdem. Eine übernommene Tour zeigt „Übernommen von …“ und zählt erst
  mit „Zählt in meiner Statistik“.
- **Live-Standort senden:** über „+“ → „Live-Standort“ im Gespräch oder die Zeile ganz oben in
  „Nachrichten“; einen oder mehrere Kontakte und 1 Stunde, 4 Stunden oder „Bis ich ausschalte“ wählen.
  Zum Einschalten muss der Server erreichbar sein. Trail ortet dann auch mit gesperrtem iPhone (auf etwa
  10 m genau, das kostet Akku) und meldet alle 15 Sekunden, wenn man sich mindestens 15 m bewegt hat, sonst
  jede Minute; ohne Netz wird nichts nachgereicht. Solange gesendet wird, steht oben über der Karte und auf
  jeder Seite, die sie verdeckt (nicht in der Kamera), eine Leiste mit „Beenden“. Ein Tipp auf die Leiste
  öffnet das Blatt mit den bisherigen Empfängern; „Senden“ ersetzt dann das laufende Senden. Wer dabei
  bleibt, bekommt nur die Zeile „gestartet“ mit dem neuen Ende, wer herausfällt, „beendet“. Nach der gewählten Zeit
  endet es von selbst, auch nach 12 Stunden, in denen keine Meldung durchkam. Wird die App weggewischt,
  meldet sie nichts mehr; beim nächsten Öffnen geht es sichtbar weiter, wenn die Zeit noch nicht um ist.
  Erfährt der Server ohne Netz nichts vom Beenden, steht statt der Leiste „Beendet. Deine letzte Position
  ist noch sichtbar, bis wieder Netz da ist.“ Eine Aufzeichnung läuft davon unberührt.
- **Live-Standort der anderen:** wie in Base (siehe [Abgleich](#abgleich)): ein Punkt mit Name und Alter auf
  der Karte, solange die App vorn ist, und ein fester Knopf am Namen im Gespräch. Antippen des Punkts bietet
  „Route hierher“, „Hierher führen“ und „Hier starten“ bzw. „Neue Route ab hier“ (siehe „Routen
  planen auf dem iPhone“ weiter unten).
- **App verlassen:** Eigene Nachrichten und ihre Dateien gehen in der Zeit weiter hinaus, die iOS
  gewährt (etwa eine halbe Minute); der Rest beim nächsten Öffnen.
- **Konto:** Nach einem Kontowechsel schließen die Seiten, und nichts vom alten Konto bleibt
  sichtbar, auch kein Entwurf. Die Rückfrage beim Abmelden nennt Nachrichten, die noch nicht am
  Server sind.

Voraussetzungen: ein Mac mit Apple-Chip, Xcode, `brew install xcodegen` und
`rustup target add aarch64-apple-ios aarch64-apple-ios-sim`.

```sh
apps/trail/scripts/build-core.sh               # Rust-Kern als XCFramework und Swift-Bindings (nach jeder Änderung am Kern)
(cd apps/trail && xcodegen generate)           # erzeugt ZeroGridTrail.xcodeproj, dann in Xcode das Schema „ZeroGridTrail“ starten
apps/trail/scripts/test.sh                     # Unit- und UI-Tests im Simulator (iPhone 17)
```

Die Tests mit echten Routingdaten (Referenzwanderung, Abnahme) brauchen ein Paket von
`isarwinkel-achensee`. `test.sh` nimmt `data/regions/isarwinkel-achensee` oder den Pfad in
`ISARWINKEL_PACKAGE`. Liegt dort nur die `routing.tar`, baut das Skript daraus ein Paket nur
mit Routing (die Karte bleibt dann leer). Ohne Paket werden diese Tests übersprungen. Auf dem
iPhone läuft die Abnahme mit der dort installierten Region:
`DEVICE=<udid> apps/trail/scripts/test.sh -only-testing:ZeroGridTrailUITests/AcceptanceUITests`.

Die Tests der Regionsverwaltung und der Routen vom Desktop laden über echtes HTTP: `test.sh`
startet dafür zweimal `share-serve` (die Freigabe ohne Desktop-App, aus `crates/core-share`)
mit der Testregion `mini` und einer Route, auf Port 8766 und gedrosselt auf 8767
(`SHARE_PORT` wählt einen anderen ersten Port). Für die Tests des Sendens an Base startet es je
Test einen eigenen `share-serve --pair` mit eigenem Ordner, ab Port `SHARE_PORT + 2` (8768), und
gibt den Kopplungscode nur an diesen Test weiter. Im Simulator geht das von selbst; mit
`DEVICE` werden diese Tests übersprungen. Diese Tests beginnen mit `-resetData` und
löschen damit Regionen und Routen der App. Im Simulator ist das gewollt, auf einem iPhone mit
eigenen Daten nicht: dort nur gezielt mit `-only-testing:` laufen lassen.

Die UI-Tests der Nachrichten (`MessagesUITests`) starten die App mit `-messageFakes` (nur mit
`-selftest` im Debug-Build): Die Nachrichten kommen dann ohne Server aus einem Ersatz im
Arbeitsspeicher, angemeldet, mit den Kontakten Kim und Sam und einem Gespräch mit Kim. Ankunft,
Lesestand und gesperrte Konten prüft man von Hand gegen einen echten Server. Die Tests der Anhänge
(`AttachmentsUITests`) nehmen `-messageAttachmentFakes`, dazu ein Gespräch mit Lea mit Bild, Punkt,
Route und Tour; `-accountFake` zeigt die Seite „Konto“ angemeldet, ohne Server. Die Tests des
Live-Standorts (`LiveUITests`) nehmen `-liveFakes` (schließt `-messageFakes` ein): Kim sendet, und der eigene
Live-Standort läuft ohne Server. Gesperrtes iPhone, Netz und Ende prüft man von Hand.

Signiert wird mit dem Team aus `project.yml` (`DEVELOPMENT_TEAM`). Auf dem iPhone muss der
Entwickler einmal unter Einstellungen → Allgemein → VPN & Geräteverwaltung vertraut werden. Zwei
Ziele werden signiert: die App (`de.zeibig.zerogrid.trail`, mit „Push Notifications“ und „Keychain
Sharing“) und die Erweiterung für die Mitteilungen (`de.zeibig.zerogrid.trail.wake`, mit „Keychain
Sharing“), beide mit der Gruppe `de.zeibig.zerogrid.trail.shared`. Xcode meldet die beiden Kennungen
mit „Automatically manage signing“ selbst bei Apple an. „Push Notifications“ gibt es nur mit einem
bezahlten Entwicklerkonto, nicht mit einem „Personal Team“. Die Dateien `Info.plist` und
`.entitlements` beider Ziele schreibt `xcodegen` aus `project.yml`; sie sind eingecheckt, und was
`xcodegen generate` daran ändert, gilt.

**Einstellungen:** Der fünfte Reiter des Blatts (das „…“-Menü der Karte und das Zahnrad in
„Regionen“ gibt es nicht mehr). Es ist eine Übersicht mit acht Seiten, oben wie in Sky und
Base **Konto** und **Verbindungen**, dann unter „Diese App“ **Darstellung** (Sommer/Winter,
Hell/Dunkel, Hangneigung, Relief), **Wegewahl** (je Sportart mit Reglern dieselben Regler wie
beim Planen und „Zurücksetzen“ auf die Standardwerte; in der Übersicht „Standard“ oder etwa
„Angepasst: MTB, Wandern“), **Navigation** (Signalton, Mitteilung, Ansage), **Aufzeichnung**
(Rast nach, Rastumkreis, Drosseln bei Rast, Fotos auch in der Mediathek sichern),
**Unterwegs-Daten**, und ganz unten **Über ZeroGrid** (Version, Namensnennung der Kartendaten). „Verbindungen“ hat zwei Karten
mit je einem Satz und einem Zustand: **Server** („Für unterwegs: gleicht Touren mit deinem Konto
ab und bietet Karten zum Laden an.“) und **Base zu Hause** („Im selben WLAN: lädt Karten und
Routen direkt vom Rechner und schickt Touren hin – ohne Server.“). Der eine Scan-Knopf nimmt jeden
Code von ZeroGrid und reicht ihn weiter: Ein Code für ein Konto, unter „Verbindungen“ gescannt,
öffnet „Konto“, und umgekehrt.

**Regionen vom Desktop laden:** In Base unter **Einstellungen → Verbindungen** „Gerät verbinden“
wählen und in Trail unter **Einstellungen → Verbindungen** mit **„QR-Code in Base scannen“**
lesen: Das koppelt und trägt die Adresse ein. Wer nur Karten will, nimmt **„Adresse eingeben“**
(`192.0.2.20:8765` genügt); die Karte zeigt dann „◐ nur Karten – zum Senden den QR-Code in
Base scannen“. Beim ersten Mal fragt iOS nach dem Zugriff auf das lokale Netzwerk und auf die
Kamera. Danach den Reiter **Karten** öffnen: über den Knopf im Hinweis auf der Karte, solange noch
keine Region da ist, sonst im ganz hochgezogenen Blatt. Ohne Adresse steht dort
„Noch keine Verbindung. Einstellungen → Verbindungen.“ mit dem Knopf „Verbindungen öffnen“.

- **Vom Desktop:** die Regionen, die der Desktop anbietet. „Laden“ holt eine, mit
  Fortschrittsbalken. „Abbrechen“ oder ein ausgeschalteter Desktop verwirft nichts: Das
  nächste „Laden“ setzt dort fort. Ist der Desktop nicht erreichbar, steht das dort mit dem
  Grund. Karte und Planung laufen davon unberührt weiter.
- **Auf dem iPhone:** die geladenen Regionen mit Größe und Stand. Ein Tipp klappt die Zeile auf.
  „Ausblenden“ nimmt eine Region aus Karte, Höhen und Routing heraus, ohne sie zu löschen, auch
  über ein Update hinweg (Marke „ausgeblendet“, dann „Einblenden“). „Aktualisieren“ erscheint,
  wenn der Desktop eine neuere Fassung hat. „Löschen“ fragt nach.
- **Server:** Unter **Einstellungen → Verbindungen** nimmt die Karte „Server“ über **„Adresse
  eingeben“** die Adresse des eigenen [ZeroGrid Servers](#zerogrid-server) (z. B.
  `10.8.0.1:8770`, über das VPN; leer entfernt sie). Seine Regionen stehen mit denen von Base unter „Vom Desktop und vom Server“; geladen
  wird jeweils die neueste Version. Ist er nicht erreichbar, steht „Server nicht erreichbar.“
  mit dem Grund da. Routen und Touren gehen weiter nur an Base.
- Den Katalog liest die App nur, wenn „Regionen“ geöffnet oder die Liste heruntergezogen
  wird. Der Start und die Karte brauchen nie ein Netz.

**Routen von Base holen:** Im Reiter „Routen“ steht am Ende
**„Route von Base holen“**, solange kein Konto auf dem iPhone ist (mit Konto kommen die
Routen über den [Abgleich](#abgleich)). Die Liste zeigt je Route, was „Übernehmen“ täte: „Neu“,
„Aktuell“ (kein Knopf), „Am Desktop geändert“ (ersetzt die Fassung auf dem iPhone), „Auf dem
iPhone gelöscht“ (holt sie zurück) oder „Auf dem iPhone geändert“. Im letzten Fall kommt die
Desktop-Fassung als Kopie „… (Desktop)“ dazu, und die eigene Fassung bleibt.

**Touren an Base senden:** Einmal verbinden, wie oben: In Base „Gerät verbinden“, in Trail unter
**Einstellungen → Verbindungen** **„QR-Code in Base scannen“**. Danach steht in der Karte „Base zu
Hause“ „● verbunden“ mit der Adresse. „Verbindung aufheben“ (nach Rückfrage, nicht während des
Sendens) beendet das Senden; Adresse, Karten und Routen bleiben.

- **Einzeln:** In der aufgeklappten Zeile im Reiter „Touren“ und in der Tour selbst sendet
  **„An Base senden“** diese eine Tour. Ohne Kopplung öffnet der Knopf „Einstellungen →
  Verbindungen“; nach dem Scan noch einmal tippen.
- **Gesammelt:** Über der Liste „Touren“ sendet **„Neue an Base senden (n)“** alle Touren, die
  noch nicht gesendet sind oder seit dem Senden Neues haben. Eine Tour mit offener Rückfrage
  nimmt es nur mit, wenn sie seit der Frage Neues hat. In Base gelöschte Touren überspringt es.
  Danach steht eine Zusammenfassung da, etwa „3 gesendet · 1 in Base bestätigen“.
- **Mit Konto zählt der Abgleich:** Eine Tour, die ein Konto mit dem Server abgleicht, kommt
  von selbst zu Base. Sie zeigt nur das Zeichen des Abgleichs (nicht mehr „nicht gesendet“ oder
  „Neues seit dem Senden“), zählt nicht für „Neue an Base senden“ (der Knopf erscheint nur,
  solange es Touren ohne Abgleich gibt) und hat in der Liste kein „An Base senden“. In der Tour
  selbst bleibt, wenn Trail gekoppelt ist, der Nebenweg **„Direkt an Base senden“** für den
  Betrieb ohne Server. Das Paket einer übernommenen Tour nennt ihre Herkunft; kennt Base die Tour
  schon, bleiben dort Herkunft und Schalter, wie sie sind. Trail weiß, dass eine Tour am Server
  liegt, nicht, ob Base sie schon geholt hat.
- **Während des Sendens** zeigt Trail die Phase („Wird mit Base abgeglichen …“, „Paket wird
  gebaut …“, „Wird gesendet … 42 %“, „Base importiert …“) und „Abbrechen“. Der Bildschirm bleibt
  an. Im Hintergrund nutzt Trail die Zeit, die iOS gewährt, und pausiert dann. Eine
  unterbrochene Tour (WLAN weg, App im Hintergrund, Base neu gestartet) setzt beim nächsten
  Senden dort fort, wo sie stand. Nach dem Abschalten des WLANs dauert es etwa 10–20 s, bis
  Trail die Unterbrechung meldet.
- **Stand je Tour** (nur mit Kopplung, in der Liste und in der Tour): „nicht gesendet“,
  „gesendet“, „Unvollständig gesendet“ (in der Tour mit der Zahl der Fotos oder Notizen, die
  Base nicht übernommen hat), „Neues seit dem Senden“, „In Base bestätigen“ (Base wartet auf
  „Ja“ oder „Nein“) und „In Base gelöscht“.
- **Fehler** stehen unter dem Knopf, etwa wenn Base nicht erreichbar ist, das Gerät in Base
  entfernt wurde (dann neu koppeln) oder der Zugriff aufs lokale Netzwerk verboten ist (dann in
  den Einstellungen von iOS erlauben).
- Die Pakete im Ausgang landen nicht im iCloud-Backup. Es geht unverschlüsselt durchs Heimnetz,
  siehe [Touren von Trail empfangen](#touren-von-trail-empfangen).

Mit einem echten iPhone und Base getestet sind Touren bis etwa 250 MB; größere Pakete (ab
1 GB) sind noch nicht getestet.

**Region per Kabel aufs iPhone bringen:** Das iPhone anschließen und im Finder unter dem Gerät →
Dateien → Outdoor den Regionsordner (mit `manifest.json` und allen dort genannten Dateien)
in den Ordner `Import` ziehen, oder die Dateien direkt hinein. Das geht auch in der App „Dateien“ unter Auf meinem iPhone → Outdoor → Import.
Dann die App beenden (im App-Umschalter wegwischen) und neu starten: Sie prüft die Dateien,
installiert die Region und entfernt den Ordner. Schlägt die Prüfung fehl, meldet die App das, und der Ordner bleibt liegen.

**Routen planen auf dem iPhone:** Unten liegt ein Bereich, der sich in drei Stufen hochziehen
lässt. Ein Tipp auf die Karte ändert die Route nur, wenn der runde Knopf **„Wegpunkte setzen“**
(Stecknadel, rechts über dem Blatt, über dem Knopf der Nachrichten) an ist; an ist er in der
Akzentfarbe gefüllt. Nach jedem Start ist er aus. Ganz hochgezogen und bei offener Suche fehlt er.

- **Aus:** Ein Tipp auf die Route wählt ein Teilstück (eigene Sportart, „In der Mitte teilen“),
  ein Tipp auf einen Track einen Abschnitt, ein Tipp auf einen Menschen mit Live-Standort öffnet
  seine Karte; Tippen daneben hebt die Wahl auf und tut sonst nichts. Ohne Route sagt das Blatt
  „Halte den Finger auf die Karte oder schalte „Wegpunkte setzen“ ein.“
- **An:** Jeder Tipp setzt einen Wegpunkt, auch auf der Route oder einem Track (etwa für den
  Rückweg auf demselben Weg); ohne Route sagt das Blatt „Tippen auf die Karte setzt einen
  Wegpunkt.“ Beim ersten Punkt bietet die App mit bekannter Position „Route hierher“, „Hierher
  führen“ und „Hier starten“ an; „Hier starten“ schließt nur die Karte, und man tippt weiter.
  Wählt man einen Abschnitt in der Liste einer Tour, geht der Knopf aus.
- **Langer Druck** auf eine freie Stelle öffnet „Punkt auf der Karte“ mit „Punkt senden an …“,
  „Hier starten“ und, mit bekannter Position, „Route hierher“ und „Hierher führen“, ob der Knopf
  an oder aus ist.
  Er setzt keinen Wegpunkt. Solange die Suche benutzt wird, gibt es ihn nicht.
- **„Hier starten“** auf der Karte eines Ortes (langer Druck, Suchtreffer, Mensch), mit und ohne
  bekannte Position, beginnt dort eine neue Route und schaltet „Wegpunkte setzen“ ein. Gibt es
  schon eine Route, heißt der Knopf „Neue Route ab hier“ und ersetzt sie ohne Rückfrage, wie
  „Route hierher“. Solange geführt wird, fehlt er.
- Einen Wegpunkt **ziehen** verschiebt ihn, nur wenn „Wegpunkte setzen“ an ist. **Tippen** auf
  einen Wegpunkt öffnet immer ein Menü mit „Etappenende hier“ (nur innere Punkte), „Ab hier
  führen“ (mit berechneter Route) und „Entfernen“.
- Das **Sportart-Menü** und die Regler gelten für das letzte und alle neuen Teilstücke, ist ein
  Teilstück gewählt, für dieses. ↶ nimmt den letzten Punkt weg, ⌫ leert die Planung und beginnt
  eine neue Route.
- **Wegewahl:** Nimmt die Planung eine Sportart neu an (Wechsel der Sportart, neue Route, „Route
  hierher“, „Hier starten“), bekommt das Teilstück die Voreinstellung aus **Einstellungen →
  Wegewahl**, soweit sie von den Standardwerten abweicht. Die Route trägt diese Werte selbst: Eine
  geänderte Voreinstellung ändert keine gespeicherte, geladene oder gerade geplante Route.
- Ein Teilstück, das sich nicht berechnen lässt, ist rot gestrichelt und zählt in der
  Statistik nicht mit. Oben steht der Grund.
- Halb hochgezogen zeigt der Bereich (Seite „Route“) oben die Regler „Relief“ (nur bei
  „Dunkel“) und „Hangneigung“ (nur bei „Winter“), auch ohne Route, mit demselben Wert wie unter
  **Einstellungen → Darstellung**. Darunter die zugeklappte Zeile „Wegewahl“ mit den Reglern für
  Belag, Steigungen, Straßen und Wanderschwierigkeit (mit „angepasst“, wenn ein Wert von der
  Voreinstellung abweicht; bei „Manuell“ fehlt sie), dann Höhenprofil, Statistik und Etappen. Ein
  Finger auf dem Profil setzt eine Marke auf die Karte. Sie bleibt stehen, bis sich die Route
  ändert.
- **„Speichern“** überschreibt die geladene oder zuletzt gespeicherte Route, **„Als neue Route
  speichern“** legt eine neue an. Ganz hochgezogen steht der Reiter „Routen“: Tippen klappt eine
  Route auf („Laden“, „Packliste“, „Umbenennen“, „Löschen“, darunter „Senden an …“),
  Wischen nach links bietet „Umbenennen“ und „Löschen“ wie bisher. Mit Konto zeigt jede Zeile
  das Zeichen ihres [Abgleichs](#abgleich).

**Touren aufzeichnen:** „Aufzeichnen“ in der unteren Stufe des Blatts fragt nach der Sportart und
startet. In der halben Stufe wechselt die Auswahl über den Kacheln die Sportart; jeder Wechsel
beginnt einen Abschnitt. „Pause“ und „Beenden“ stehen unter den Kacheln. Nach „Beenden“ zeigt
„Track speichern?“ ein Feld mit dem Namen, gefüllt mit dem Vorschlag (etwa „2026-12-12 09:14
Wandern“); „Speichern“ übernimmt ihn ohne Leerzeichen am Rand, ein leeres Feld nimmt den
Vorschlag. Gespeichert ist der Track schon vorher; scheitert das Umbenennen, bleibt die Frage
offen und sagt es. „Verwerfen“ fragt noch einmal nach. Bleibt man 5 min innerhalb von 50 m, beginnt ein Rast-Abschnitt, und
das GPS wird gedrosselt („Stark“, „Mäßig“ oder „Aus“; nie während der Führung); „Drosseln bei
Rast“, „Rast nach“ und „Rastumkreis“ stehen unter **Einstellungen → Aufzeichnung**. Im Track
(Reiter „Touren“) stehen die Abschnitte; ist „Wegpunkte setzen“ aus, sind
Grenzen und Rasten auf der Karte eingezeichnet, ein Abschnitt lässt sich dort oder in der Liste
wählen und seine Sportart ändern.

- **Werte einer Tour:** Aktivität, Start, Distanz, „Gesamt / in Bewegung“, „Aufstieg / Abstieg“,
  „Ø / Höchsttempo“ (Ø ist Distanz durch Zeit in Bewegung) und „Höchster Punkt“. Fehlt ein Wert
  eines Paares, steht dort „–“; fehlen beide, fehlt die Zeile.
- **Fotos löschen:** In der offenen Tour steht bei den Fotos „Auswählen“, sobald sie eines hat.
  Dann wählt ein Tipp Fotos an und ab, über alle Abschnitte hinweg, auch solche, deren Datei nicht
  auf dem iPhone ist; unten stehen „Fertig“ und etwa „3 löschen“. Die Rückfrage nennt die Zahl, mit
  Konto „Mit Konto werden sie auf allen Geräten gelöscht.“, und immer „Bilder in deiner Mediathek
  werden nicht gelöscht.“ Ein einzelnes Foto löscht man auch in der großen Ansicht. Scheitert das
  Löschen bei einem Teil, nennt eine Meldung die Zahl der nicht gelöschten.

## Android

Die Android-App (`apps/trail-android/`, Kotlin, Jetpack Compose und MapLibre Native) ist in
Stufe 1 gebaut: die Karte. Sie braucht keine Google-Dienste (keine Abhängigkeit aus
`com.google.android.gms`, `com.google.firebase`, `com.google.mlkit`). Mindestens Android 13
(API 33), Bau gegen API 36; die Bibliotheken sind für 16-KB-Seiten ausgerichtet. Gebaut wird für
`arm64-v8a` (Handys) und `x86_64` (Emulator). Der Versuch auf dem echten Handy (Samsung Galaxy
S23) steht noch aus; die Prüfliste dafür steht in
`docs/superpowers/plans/2026-12-18-uebergabe-trail-android-1.md`. Die weiteren Stufen sind
Radfahren (2), Nachrichten (3), Touren (4), Statistik und Packen (5) und Push (6); Entwurf:
`docs/superpowers/specs/2026-12-17-trail-android-design.md`.

**Bedienung (Stufe 1):**

- **Karte** offline aus den installierten Kartenpaketen: Sommer, Winter, Hell, Dunkel, Relief,
  Hangneigung und Höhenlinien. Das Blatt unten hat drei Höhen und die Reiter „Karten“ und
  „Optionen“; Reiter von Stufen, die es noch nicht gibt, fehlen.
- **Optionen → Darstellung** stellt die Karte ein; **Verbindungen** nimmt die Adresse von Base
  oder eines Servers an, getippt oder per QR-Code (Kamera; fremde Codes geben einen Hinweis,
  gekoppelt wird dabei nichts); **Über ZeroGrid** zeigt die Version.
- **Karten:** Pakete von Base (im selben WLAN, ohne Server) oder vom Server laden,
  aktualisieren, ausblenden, einblenden und löschen. Der Download läuft als Vordergrunddienst
  mit Mitteilung („Abbrechen“) weiter, auch bei gesperrtem Bildschirm, und setzt nach einem
  Abbruch dort fort, wo er war.
- **Eigene Position** mit Blickrichtung (Kegel); ohne Standortfreigabe oder mit nur „ungefährem
  Standort“ gibt die App einen Hinweis. Die Höhe über dem Meer zeigt Stufe 1 nirgends; die App
  nimmt sie aber schon in der richtigen Form (die geoidbezogene von Android, nicht den Rohwert
  über dem Ellipsoid, der in den Alpen 45 bis 50 m zu hoch wäre) für spätere Stufen auf.
- **Suche** nach Orten, Adressen und Kategorien, ohne Netz, und die Karte zu einem Ort. Sie
  braucht ein Kartenpaket mit Suchindex (siehe Testen).
- Die Routenplanung (Valhalla 0.6.4 ist eingebunden) hat noch keine Oberfläche; sie kommt mit
  Stufe 2.

**Werkzeuge:** JDK 21 oder neuer, Rust mit `rustup target add aarch64-linux-android
x86_64-linux-android`, dazu das Android SDK mit Plattform 36, Build-Tools 36.0.0, NDK und
Emulator. SDK, Emulator-Abbild (`trail`) und Gradle-Cache liegen nicht auf der Systemplatte,
sondern unter `/mnt/data_ssd/Coding/zerogrid/android/` (`sdk`, `avd`, `gradle`);
`apps/trail-android/scripts/env.sh` setzt die Pfade, jedes Skript lädt es selbst. Für eigene
Befehle: `source apps/trail-android/scripts/env.sh`. Der Ort lässt sich mit der
Umgebungsvariable `ZEROGRID_ANDROID_ROOT` ändern. Die SDK-Lizenzen nimmt man einmal an, und das
neue Kommandozeilenwerkzeug `android` immer mit `--no-metrics` aufrufen, damit nichts an Google
gesendet wird:

```bash
source apps/trail-android/scripts/env.sh
sdkmanager --licenses            # Lizenzen lesen und mit y annehmen
android --no-metrics <Befehl>    # das neue Werkzeug nie ohne --no-metrics
```

**Bauen:**

```bash
cd apps/trail-android
scripts/build-core.sh            # Rust-Kern für Android und diesen Rechner, Kotlin-Bindung
./gradlew assembleDebug          # Debug-Bau (Kennung de.zeibig.zerogrid.trail.debug)
./gradlew lintDebug assembleRelease
```

Erzeugtes (`build/`, `jniLibs`, die Bindung) liegt nicht im Repository. Die Stile und Schriften
der Karte werden beim Bau aus `styles/` und `assets/map/fonts/` kopiert.

**Testen:** `scripts/test.sh` startet den Emulator `trail` ohne Fenster (läuft schon einer, nimmt
es den), schiebt das Kartenpaket `data/regions/isarwinkel-achensee` hinzu und führt die
Gerätetests aus. Es braucht dafür:

- den Emulator und das Abbild `trail` (siehe Werkzeuge),
- `share-serve`: `scripts/test.sh` baut es selbst (`cargo build -p core-share --bin share-serve`)
  und startet zwei Kopien auf den Ports 8766 und 8767 des Rechners; ist einer der Ports belegt,
  bricht es ab,
- das Kartenpaket `data/regions/isarwinkel-achensee` (`scripts/build-region.sh`, siehe
  Offline-Karten) und für die Suchtests **ein Paket mit Suchindex** (`search.sqlite`). Ein
  Paket, das vor der Suche gebaut wurde, hat keinen; die Suchtests werden dann übersprungen,
  nicht als Fehler gezählt. Den Index fügt man einem vorhandenen Paket so hinzu (am Rechner, im
  Ordner des Repositorys; das dauert und lädt Daten, `--steps` lässt alles andere unberührt):

  ```bash
  scripts/build-region.sh isarwinkel-achensee --steps osm,search,manifest
  ```

`./gradlew testDebugUnitTest` testet ohne Gerät (dafür vorher `scripts/build-core.sh`, das auch
`share-serve` baut). Vor einem Commit läuft außerdem das Übliche des Repositorys: `cargo fmt`,
`cargo clippy`, `cargo test`, `python3 scripts/make-tokens.py --check` (die Gestaltungswerte der
App, `Tokens.kt`, sind daraus erzeugt) und `./gradlew lintDebug assembleRelease`. Ein
angeschlossenes Handy rühren die Skripte nicht an, denn sie sprechen den Emulator über seine
Kennung an.

**Schlüssel:** Das Handy nimmt ein Update nur an, wenn es mit demselben Schlüssel signiert ist wie
die installierte App. Den Schlüssel macht man einmal selbst, er liegt außerhalb des Repositorys.
Am Rechner (Linux, im Terminal) genügt dieser Block. Er macht ein zufälliges Passwort, zeigt es
nie an, schreibt beide Dateien nur für den eigenen Benutzer lesbar (Modus 600) und ändert
nichts, wenn es schon einen Schlüssel gibt:

```bash
K=~/.config/zerogrid/android
[ -e "$K/trail.jks" ] && echo "Schlüssel gibt es schon, nichts geändert" || (
  umask 077; mkdir -p "$K"; export PW=$(openssl rand -hex 24)
  keytool -genkeypair -keystore "$K/trail.jks" -alias trail -keyalg RSA -keysize 4096 -validity 10000 -dname "CN=ZeroGrid Trail" -storepass:env PW &&
  printf 'storeFile=trail.jks\nstorePassword=%s\nkeyAlias=trail\nkeyPassword=%s\n' "$PW" "$PW" > "$K/keystore.properties" &&
  keytool -list -keystore "$K/trail.jks" -storepass:env PW && echo "Schlüssel ist fertig" )
```

Danach den ganzen Ordner `~/.config/zerogrid/android/` auf einen zweiten Ort kopieren (etwa
einen USB-Stick): beide Dateien zusammen genügen, damit jeder Updates signieren kann.

Wer den Schlüssel anders macht, legt `~/.config/zerogrid/android/keystore.properties` selbst an
(bei einem PKCS12-Speicher ist `keyPassword` gleich `storePassword`) und schützt die Dateien mit
`chmod 600`:

```properties
storeFile=trail.jks
storePassword=<Passwort>
keyAlias=trail
keyPassword=<Passwort>
```

Ein anderer Ordner lässt sich mit der Umgebungsvariable `ZEROGRID_ANDROID_KEYS` wählen; ein
relatives `storeFile` gilt von diesem Ordner aus. Ohne diese Dateien baut Release unsigniert
(`app-release-unsigned.apk`) und `install-phone.sh` bricht ab. Fehlt in der Datei einer der vier
Einträge oder die Schlüsseldatei selbst, bricht nur der Release-Bau ab und nennt die Datei und
den fehlenden Eintrag (nie einen Wert); Debug-Bau und Tests gehen weiter.

**Wichtig: eine zweite Kopie.** Geht der Schlüssel oder sein Passwort verloren, lässt sich die App
auf dem Handy nie wieder aktualisieren; man müsste sie deinstallieren, und mit ihr gingen alle
Daten darin verloren. Der ganze Ordner `~/.config/zerogrid/android/` gehört deshalb zusätzlich an
einen zweiten Ort (etwa einen USB-Stick oder einen Passwortmanager), nie ins Repository. Die
Versionsnummer (`versionCode`) ist die Zahl der Commits, jeder Bau geht also über den vorigen.

**Aufs Handy:**

1. Am Handy: **Einstellungen → Über das Telefon → Softwareinformationen**, siebenmal auf
   „Build-Nummer“ tippen, dann **Einstellungen → Entwickleroptionen → USB-Debugging** einschalten.
   Bei Samsung gibt es außerdem den **Auto Blocker** (auf manchen Geräten **Automatische Sperre**
   genannt; je nach Version unter **Einstellungen → Sicherheit und Datenschutz → Auto Blocker**).
   Am schnellsten findet man ihn mit der Suche in den Einstellungen. Er verbietet, Apps vom
   Computer aus zu installieren; solange man installiert, ausschalten, danach wieder an.
2. Handy per Kabel anstecken, die Frage „USB-Debugging zulassen?“ bestätigen.
3. Am Rechner: `apps/trail-android/scripts/install-phone.sh`. Es baut den Kern und die signierte
   App, installiert sie über eine vorhandene (deinstalliert nie, löscht keine Daten) und startet
   sie. Karten lädt man danach in der App aus Base oder vom Server. Es nimmt das
   eine angeschlossene Handy, keinen Emulator; bei keinem, mehreren oder einem noch nicht
   freigegebenen Handy sagt es, was zu tun ist. Eine Kennung als Argument wählt ein bestimmtes
   Gerät (`adb devices` zeigt sie).

**WireGuard auf Android:** Unterwegs erreicht das Handy den Server nur durch das VPN
des Heimnetzes. Der Zugang wird wie für das iPhone angelegt, am Server (als root, siehe „Geräte
zulassen und sperren“ unter ZeroGrid Server):

```bash
sudo zerogrid-vpn-peer add handy-s23      # zeigt den Zugang als QR-Code
```

Am Handy: die WireGuard-App (aus F-Droid oder dem Play Store), **+ → QR-Code scannen**, dem
Tunnel einen Namen geben und einschalten. Dann in der WireGuard-App den Tunnel öffnen und im
Android-Menü **Einstellungen → Verbindungen → Weitere Verbindungseinstellungen → VPN →
WireGuard** (die Wege heißen je nach Hersteller etwas anders):

- **Durchgehend aktives VPN: an.** So bleibt der Tunnel auch nach einem Neustart und im
  Hintergrund.
- **Verbindungen ohne VPN blockieren: aus.** Sonst hat das Handy zu Hause und überall, wo der
  Tunnel nicht steht, kein Netz.

Der Tunnel trägt nur die Adresse des Servers; alles andere geht wie sonst ins Netz. Deshalb
bleibt „Verbindungen ohne VPN blockieren“ aus. Base zu Hause erreicht das Handy im Heim-WLAN,
nicht durch den Tunnel.

Anders als beim iPhone gibt es kein „Bei Bedarf aktivieren“ nach WLAN; mit Durchgehend aktiv
läuft der Tunnel auch zu Hause. Mit dem Router hier geht das (erprobt am 2026-12-18); erlaubt ein
anderer Router den Weg von innen nicht, schaltet man den Tunnel zu Hause von Hand aus.

## Entwickeln

```sh
cargo test --workspace                       # mit Valhalla (über die Desktop-App eingeschaltet)
cargo test --workspace --exclude zerogrid-base --exclude region-builder   # auf dem Mac: ohne Valhalla und ohne den Regionsbau (nur Linux)
cargo test -p core-routing -p core-app       # dieselben Crates ohne Valhalla
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all --check
(cd apps/base/ui && pnpm typecheck)
node --test apps/sky/ui/tests/*.test.js      # Anzeige-Logik von Sky, ohne Browser
scripts/measure-performance.sh               # Messprotokoll neu aufnehmen (Release-Build, ~3 min)
```

**Gestaltung:** Farben, Radien, Abstände und Schriftgrößen aller drei Apps stehen einmal in
`design/tokens.json`, die gemeinsamen Bausteine für Base und Sky (Gruppen, Zeilen, Karten,
Zustand, Knöpfe, Kacheln) in `design/components.css`. `python3 scripts/make-tokens.py` erzeugt
daraus die eingecheckten Dateien `apps/base/ui/src/design/`, `apps/sky/ui/design/` und
`apps/trail/ZeroGridTrail/Design/Tokens.swift`; `--check` (auch in der CI) meldet, wenn sie
nicht zum Stand passen. Die erzeugten Dateien nicht von Hand ändern. Mehr in `design/README.md`.

Die Kern-Crates müssen für Mobilgeräte kompilierbar bleiben; das prüft die CI
(`.github/workflows/ci.yml`). Lokal ohne Android-NDK/Xcode geht das für die Crates ohne
SQLite:

```sh
rustup target add aarch64-apple-ios aarch64-linux-android
cargo check -p core-track -p core-gpx -p core-location -p core-routing --target aarch64-linux-android   # core-maps, core-storage: brauchen das NDK
```

Echte GPX-Aufzeichnungen in `fixtures/gpx/real/` werden von den Tests automatisch
eingelesen. Stehen in `reference.json` Vergleichswerte einer anderen App, wird die
Abweichung geprüft.

## Aufbau

| Pfad | Inhalt |
|---|---|
| `crates/core-track` | Track-Modell, GPS-Filter, Statistik, Aufzeichnungs-Zustandsautomat |
| `crates/core-gpx` | GPX 1.1 lesen und schreiben |
| `crates/core-storage` | SQLite: Schema, Migrationen, Tracks, Einstellungen |
| `crates/core-location` | Positionsquellen: GPX-Simulation, gpsd |
| `crates/core-maps` | Offline-Regionen: Katalog, Download, PMTiles lesen und schreiben, Kachelzugriff, Höhen aus dem Geländemodell |
| `crates/core-routing` | Routenprofile, Router-Schnittstelle, Valhalla (Feature `valhalla`), manuelle Route, DIN-Gehzeit |
| `crates/core-app` | Anwendungsdienste; einzige Schnittstelle für Oberflächen |
| `apps/base/src-tauri` | Tauri-Hülle: Commands und Events, keine Fachlogik |
| `apps/base/ui` | Frontend (TypeScript, MapLibre GL JS), nur Darstellung |
| `crates/core-ffi` | UniFFI-Hülle um `core-app` für die mobilen Apps |
| `apps/trail` | iOS-App (SwiftUI, MapLibre Native, valhalla-mobile): Karte, Regionsverwaltung und Übernahme vom Desktop, Position, Routenplanung; keine Fachlogik |
| `crates/region-builder` | nur Desktop: Regionen in der App bauen – Beschreibung, Wahl der Geofabrik-Auszüge, Lauf des Bauskripts mit Fortschritt und Abbruch |
| `tools/track-cli` | Kommandozeile für Statistik und Tests |
| `tools/slope-tiles` | Hangneigungskacheln aus Höhenkacheln |
| `tools/contour-tiles` | Höhenlinien als Vektorkacheln aus Höhenkacheln |
| `regions/` | Beschreibungen der baubaren Regionen |
| `scripts/` | `build-region.sh` (Regionspaket bauen), `build-valhalla-tiles.sh` (Routingdaten), `make-style.py` (Kartenstile), `measure-performance.sh`, Planetiler-Profil |
| `docs/` | Algorithmen, Datenquellen, Messprotokoll |
| `styles/`, `assets/map/` | Kartenstile und Schriften, von allen Plattformen genutzt |
| `fixtures/` | Testdaten (GPX-Tracks, Mini-Region, Routingkacheln Tegernsee) |
