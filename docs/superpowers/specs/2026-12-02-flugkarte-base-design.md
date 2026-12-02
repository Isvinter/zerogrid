# Flugkarte und Lufträume in Base

Stand 2026-12-02, im Brainstorming mit dem Nutzer entworfen. Vorhaben 3 aus
`2026-11-30-touren-trail-nach-base-design.md` („Einordnung“). Baut auf dem Flugbuch
(`2026-12-01-fluege-sky-nach-base-design.md`) und den Lufträumen von Sky (Phase 7 in
`apps/sky/CLAUDE.md`) auf.

„(Nutzer)“ kennzeichnet Wünsche und Entscheidungen des Nutzers, „(zugestimmt)“ Vorschläge von
Claude, denen er im Gespräch zugestimmt hat. Alles andere sind Entscheidungen von Claude, die
der Nutzer mit diesem Dokument zum ersten Mal sieht.

## Absicht

Der Nutzer ist Gleitschirm-Anfänger (Brauneck, Wallberg, später Alpspitze und andere
offizielle Gebiete). Sein Ziel sind XC und Hike & Fly bis zu Transalps. Er beschäftigt sich
mit Fluggebieten und Routen gern schon in der Theorie, bevor sie für ihn praktisch wichtig
werden (Nutzer).

Base dient ihm am Rechner für zwei Dinge (Nutzer):
- **Rückblick:** nach einem Flug sehen, wo er war.
- **Vorbereitung:** Fluggebiete, Startplätze und mögliche Routen ansehen.

Lufträume spielen am Anfang kaum eine Rolle. Sie werden mit XC und Hike & Fly wichtig. Weil der
Nutzer sich schon vorher einarbeitet, sollen sie **verständlich** sein und nicht nur sichtbar.
Base erklärt sie deshalb kurz (zugestimmt).

## Ziele

1. **Kartenstil „Flug“** in Base neben Topo Sommer, Topo Winter und Online (zugestimmt). Es ist
   derselbe Stil wie in Sky: Topo ohne viele Wegdetails, dazu Stromleitungen, Seilbahnen,
   Flugplätze, Hindernisse sowie Start- und Landeplätze aus dem Layer `flying`.
2. **Lufträume zum Zuschalten** im Kartenmenü, bei jedem Kartenstil (Nutzer, zugestimmt).
3. **Automatischer Stilwechsel bei Flügen**, auf Wunsch (Nutzer). Die genauen Regeln stehen
   unter „Verhalten“.
4. **Infos beim Antippen eines Luftraums:** Name, Art mit kurzer Erklärung, Unter- und
   Obergrenze (zugestimmt).
5. **Lufträume laden** von openAIP, ausgelöst vom Nutzer, mit Länderwahl (zugestimmt).
6. **Legende** mit Luftraumfarben und Flugsymbolen (zugestimmt).

## Nicht-Ziele (jetzt)

Diese Punkte kommen später als eigene Vorhaben, nach mehr Flugerfahrung (Nutzer, zugestimmt):
- Planung von XC- und Hike-&-Fly-Strecken und deren Prüfung gegen die Lufträume.
- Thermikkarte (kk7) und Thermik-Hotspots in Base.
- Lufträume vom Flugtag, also eine Versionierung. Base zeigt immer die **aktuellen**
  Lufträume (Nutzer).
- Prüfen eines Flugs auf Luftraumverletzungen und Warnungen in Base.
- Weitergabe der Lufträume von Base an Sky (Weg B, siehe „Ansätze“).
- Dunkelmodus der Karte in Base. Base hat heute keinen.

## Anti-Ziele

- Lufträume dürfen die Karte nicht zudecken: Nur Kontrollzonen, Flugbeschränkungs-,
  Gefahren- und Sperrgebiete werden leicht gefüllt, alle anderen bekommen nur ein Band innen
  am Rand. So ist es in Sky.
- Kein Laden ohne Zutun des Nutzers. Fehlt das Netz, verschwinden keine Lufträume.
- Keine Erklärung, die rechtlich verbindlich klingt. Die kurzen Texte sind eine Lernhilfe.
  Base weist darauf hin, dass für das Fliegen die amtlichen Unterlagen gelten.

## Rahmenbedingungen

- openAIP-Exporte stehen unter **CC BY-NC 4.0**. Private Nutzung ist erlaubt, openAIP muss
  als Quelle genannt werden, und zwar in der Karte (Attribution) und beim Laden. Die Dateien
  kommen nicht ins Repository.
- `flight-core` bleibt ohne Netz- und Plattformabhängigkeiten (Regel in `apps/sky/CLAUDE.md`).
- Die Oberfläche von Sky ist reines JavaScript ohne Bundler, Base ist TypeScript mit Vite.
  Oberflächencode lässt sich deshalb nicht direkt teilen.
- Das Repository ist öffentlich: keine Wohnort-Koordinaten in Tests oder Testdaten.

## Ansätze

**A – Base lädt die Lufträume selbst von openAIP (gewählt, Nutzer).** Der Lade- und Lesecode
von Sky wandert in eine gemeinsame Rust-Bibliothek, die Base und Sky beide nutzen. Base wählt
seine Länder unabhängig von Sky, etwa mehr Länder am Rechner für die Planung einer Transalp.
Vorteil: Base funktioniert für sich, Sky bleibt im Verhalten unverändert.

**B – Base lädt und verteilt an Sky über das Heimnetz.** Die Lufträume würden nur an einer
Stelle gepflegt. Dafür müsste Sky geändert werden, und für frische Lufträume bräuchte Sky den
Rechner, auch unterwegs. Das passt schlecht zu Hike & Fly. Abgelehnt. Mit dem gemeinsamen Code
aus A bleibt B später leicht nachrüstbar.

**C – Nur OpenAir-Dateien einlesen, die der Nutzer selbst besorgt.** Abgelehnt: Der Nutzer
müsste die Dateien selbst beschaffen und aktuell halten.

## Bestand (Stand main, cce0c27)

- Base: `BaseStyle = "topo" | "winter" | "online"` in `apps/base/ui/src/map.ts:26`. Die
  Offline-Stile kommen aus dem Ordner `styles/` an der Wurzel des Repositorys, gebündelt als
  `map/styles/*` (`apps/base/ui/vite.config.ts`), und werden in `offlineStyle()` gefüllt
  (`__TILES__`, `__FONTS__`, `__CONTOURS__`). Das Kartenmenü ist `<details id="map-menu">` in
  `apps/base/ui/index.html` mit `#map-style`, den Hangneigungs-Reglern und der Legende. Die
  Auswahl steckt in `main.ts` (`applyStyle`, `STYLE_KEY` in `localStorage`, `useOnlineMap`
  für die Gebietswahl). Die Legende ist `legend.ts`.
- Sky: Der Flugstil liegt in `apps/sky/src-tauri/map-styles/flying.json` und nutzt dieselben
  Platzhalter wie `styles/topo-summer.json`. Die Kopie `map-styles/topo-summer.json` ist
  gleich der im Ordner `styles/`.
- Sky, Lufträume:
  - `apps/sky/src-tauri/src/airspace.rs`: Liest den Ordner `airspace` (OpenAir und openAIP
    GeoJSON) und baut daraus GeoJSON. Die Ringe laufen gegen den Uhrzeigersinn, damit das
    Band innen liegt. Die Höhen werden als `FL95 (2900 m)` beschriftet. `containing()`
    liefert die Lufträume an einem Punkt, den untersten zuerst. Ausgeblendete Kategorien
    stehen in `airspace-hidden.txt`, standardmäßig ist `other` ausgeblendet.
  - `apps/sky/src-tauri/src/airspace_update.rs`: openAIP-Export je Land, ETag-Abgleich, die
    neue Datei wird erst geprüft und ersetzt dann die alte, Länder de/at/ch/it.
  - `apps/sky/ui/map.js`: Farben je Kategorie, die Layer `airspace-fill`/`-band`/`-line`/
    `-line-dashed`/`-label` und die Attribution.
- `crates/flight-core`: `airspace.rs` (Modell, OpenAir, `Category`, `Limit`) und `openaip.rs`
  (GeoJSON-Export lesen).
- Base nutzt schon `ureq` (`apps/base/src-tauri/Cargo.toml`) und hat seinen Datenordner in
  `data_dir()` (`apps/base/src-tauri/src/main.rs`, überschreibbar mit `OUTDOOR_DATA_DIR`).
- Ein Flug ist in Base eine Tour mit `activity === "flight"` (`api.ts`).

## Entwurf

### 1. Gemeinsamer Lufträume-Code (Rust)

Neue Bibliothek im Workspace, Arbeitsname `crates/airspace-store` (Name frei wählbar), ohne
Tauri. Sie übernimmt aus Sky:
- Lesen eines Ordners mit Luftraumdateien zu Liste, GeoJSON und Dateiübersicht
  (`load_dir`, `feature`, `ring`, `limit_label` usw.).
- `containing()`: Lufträume an einem Punkt, den untersten zuerst.
- Den openAIP-Abruf mit ETag, Prüfen vor dem Ersetzen und der Größengrenze. Der Ordner und die
  Dateien für Länderwahl und ETags werden als Pfade übergeben, nicht über `AppHandle`.
- Die Länderliste. Sie wächst um **Frankreich (fr) und Slowenien (si)** (zugestimmt, für
  Transalps). Ob es die Exporte `fr_asp.geojson` und `si_asp.geojson` wirklich gibt, prüft
  der Builder einmal von Hand. Fehlt einer, fällt das Land weg.

Sky behält nur den Tauri-Klebstoff: `Loaded`-State, Commands, die Datei der ausgeblendeten
Kategorien und die Warnungen. Sky verhält sich danach genau wie vorher. Die neuen Länder
erscheinen auch in Sky, das ist gewollt. Die Tests aus Sky ziehen mit um.

### 2. Lufträume in Base (Rust)

- Ordner `airspace` im Datenordner von Base mit den Dateien `<land>_asp.geojson` wie in Sky.
  Länderwahl und ETags (`airspace-countries.txt`, `airspace-etags.txt`, in Sky im
  Konfigurationsordner) legt Base daneben in den Datenordner. Base liest nur diesen
  Ordner und bietet keinen Import eigener OpenAir-Dateien an. Liegt doch eine dort, wird sie
  mitgelesen, weil der gemeinsame Code das ohnehin tut.
- Standardländer in Base: Deutschland und Österreich, wie in Sky.
- Commands, nach dem Muster von Sky:
  - `airspaces`: GeoJSON und Stand.
  - `airspace_countries`: Länder mit Auswahl.
  - `update_airspaces(countries)`: Laden, blockierend in `spawn_blocking`, danach neu lesen.
  - `airspaces_at(lat, lon)`: Infos für das Antippen.
- Die gelesene Liste wird im Speicher gehalten, damit `airspaces_at` nicht jedes Mal die
  Dateien liest.
- Zeitpunkt des letzten erfolgreichen Ladens: Base merkt ihn sich, zum Beispiel aus dem
  Änderungsdatum der Dateien. Auch „aktuell (304)“ zählt als erfolgreich geladen.

### 3. Kartenstil „Flug“

- `flying.json` zieht nach `styles/flying.json`. Sky bindet ihn von dort ein
  (`include_str!`), Base bündelt ihn über `vite.config.ts`. Der Pfad in
  `crates/core-maps/tests/dark.rs:12` muss mitziehen, sonst bricht der Test. Nebenwirkung: Trail
  (iOS) bündelt den ganzen Ordner `styles/` mit (`apps/trail/project.yml:34`), nutzt ihn aber
  nicht (`MapStyle.swift` kennt nur die Topo-Stile). Das ist harmlos und bleibt so.
- **Symbole:** Der Flugstil nutzt Bilder, die Sky selbst zeichnet (`drawSymbol` in
  `apps/sky/ui/map.js`: `fly-takeoff`, `fly-training`, `fly-landing`, `fly-toplanding`,
  `fly-site`, `fly-obstacle`, `aerodrome`). Base kennt in `drawIcon` (`map.ts`) bisher nur
  Gipfel, Sattel, Hütte und Ähnliches. Diese Symbole werden nach Base übertragen, sonst fehlen
  Start- und Landeplätze und Hindernisse.
- `BaseStyle` bekommt `"flying"`. Der Eintrag im Auswahlfeld heißt **„Flugkarte (offline)“**.
- Ohne installierte Region verhält sich der Stil wie Topo: Es bleibt nur der Hintergrund.
- `useOnlineMap` (Gebietswahl) und der Hinweis `maps.no_region` gelten unverändert auch für
  „Flug“.

### 4. Kartenmenü und Verhalten

```
Kartenansicht ▾
  Kartenstil   [ Flugkarte (offline) ▾ ]
  ☑ Lufträume
  ☑ Bei Flügen Flugkarte zeigen
  (Hangneigung, nur bei Winter)
  ▸ Legende
```

- **Lufträume** (Schalter, Standard aus, gemerkt in `localStorage`): zeigt die Lufträume über
  jedem Kartenstil, auch über Online. Die Layer kommen in `addOverlays()` dazu, damit sie
  einen Stilwechsel überleben. Sie liegen über der Karte und unter Touren, Route, Fotos und
  Notizen. Sind keine Lufträume geladen, steht neben dem Schalter ein Hinweis mit einem Link
  zum Abschnitt „Lufträume“ in der Seitenleiste.
- **Bei Flügen Flugkarte zeigen** (Schalter, Standard **an**, zugestimmt, gemerkt):
  - Auslöser ist „ein Flug ist auf der Karte zu sehen“: Ein Flug (`activity === "flight"`)
    ist ausgewählt **und** der Bereich „Touren“ ist offen (nur dann zeichnet Base die Touren,
    `setTrackVisible`). Dann wechselt die Karte auf „Flug“, wenn der eingestellte Stil ein
    anderer ist. Der Stil davor wird gemerkt. Verlässt der Nutzer „Touren“, kommt der
    gemerkte Stil zurück; kehrt er mit demselben Flug zurück, wechselt es wieder. (Claude:
    der Stil folgt dem, was man sieht.)
  - Nur wenn die Flugkarte den Flug zeigen kann: Der Flug liegt zumindest teilweise in den
    installierten Regionen (`overview.installed_bounds`). Sonst bleibt der Stil, und es kommt
    keine Meldung `maps.no_region`. Ein automatischer Wechsel zeigt diese Meldung nie.
    (Claude: sonst wäre die Karte bei Flügen außerhalb der Regionen leer.)
  - Wird danach eine Tour ohne Flug oder gar nichts ausgewählt, kommt der gemerkte Stil
    zurück. Wechselt die Auswahl von Flug zu Flug, bleibt „Flug“.
  - Stellt der Nutzer bei ausgewähltem Flug den Stil von Hand um, gilt seine Wahl. Der
    gemerkte Stil verfällt, und bis zur nächsten Änderung der Auswahl wechselt nichts mehr
    automatisch (zugestimmt).
  - Gespeichert (`STYLE_KEY`) wird nur die Wahl des Nutzers, nie ein automatischer Wechsel.
    Nach einem Neustart steht also wieder der Stil, den der Nutzer zuletzt selbst gewählt hat.
  - Läuft gerade die Gebietswahl (`useOnlineMap`), hat sie Vorrang. Der automatische Wechsel
    wartet, bis sie beendet ist.
  - Wird der Schalter ausgeschaltet, während ein automatischer Wechsel aktiv ist, kommt der
    gemerkte Stil sofort zurück.
- Die Lufträume werden **nicht** automatisch mit eingeschaltet (zugestimmt: „Lufträume schaltest
  du immer selbst“).

### 5. Darstellung der Lufträume (Base, TypeScript)

Neues Modul `apps/base/ui/src/airspace.ts`. Es übernimmt Farben, Layer, Filter und Beschriftung
aus `apps/sky/ui/map.js`, nur die helle Fassung. Ein Kommentar verweist auf Sky als Vorlage,
damit beide gleich bleiben. Warnungen (`airspace-warning`) entfallen.

- Kategorie `other` bleibt ausgeblendet, wie standardmäßig in Sky. Eine Auswahl der
  Kategorien in Base gibt es jetzt nicht.
- Attribution der Quelle: „Lufträume © openAIP (CC BY-NC 4.0)“, wie in Sky.

### 6. Antippen eines Luftraums

- Ein Klick auf die Karte, der kein Foto, keine Notiz, keine Tour und keinen Routenpunkt trifft
  und keiner Gebietswahl gehört, fragt bei eingeschalteten Lufträumen `airspaces_at` ab.
  Liegen dort Lufträume, öffnet sich ein kleines Fenster an der Klickstelle. Ein weiterer
  Klick daneben oder Escape schließt es.
- Was Base heute selbst mit einem Klick auf die leere Karte macht, also Routenpunkte setzen
  während der Routenplanung (Handler über `MapView.onClick`, `map.ts:989`), hat Vorrang. Während der Routenplanung öffnet ein
  Klick kein Luftraumfenster.
- Inhalt je Luftraum, den untersten zuerst:
  - **Name**, darunter die Art als kurzer Begriff, etwa „Kontrollzone (CTR)“ oder „Luftraum
    Klasse D“, mit Farbklecks in der Kartenfarbe.
  - **Höhen:** „von <Untergrenze> bis <Obergrenze>“, so wie `limit_label` sie liefert, also
    in der Originaleinheit mit Metern in Klammern.
  - **Erklärung:** ein Satz je Kategorie, siehe unten. Bei Klasse A–D ergänzt um die Klasse
    aus `class`.
  - Funkfrequenz und Station, falls vorhanden.
- Unten im Fenster steht einmal: „Kurz erklärt zum Lernen – für den Flug gelten die
  amtlichen Luftfahrtkarten und NOTAMs.“ Daneben steht „Stand der Lufträume: heute, nicht vom
  Flugtag“, wenn gerade ein Flug ausgewählt ist.
- Ausgeblendete Kategorien (`other`) erscheinen auch im Fenster nicht.

Entwurf der Erklärungen (deutsch, Builder darf glätten, Inhalt nicht verschärfen):

| Kategorie | Erklärung |
|---|---|
| ctr | Kontrollzone um einen Flughafen. Einflug nur mit Freigabe der Flugsicherung – für Gleitschirme praktisch tabu. |
| controlled | Kontrollierter Luftraum (Klasse A bis D, z. B. um Flughäfen). Einflug nur mit Freigabe – für Gleitschirme tabu. |
| classE | Luftraum Klasse E. Gleitschirme dürfen ohne Freigabe einfliegen, aber nur mit guter Sicht und Abstand zu Wolken. |
| restricted | Flugbeschränkungsgebiet. Einflug nur mit Erlaubnis, oft nur zu bestimmten Zeiten aktiv. |
| danger | Gefahrengebiet (z. B. Schießübungen). Einflug nicht verboten, aber gefährlich, wenn es aktiv ist. |
| prohibited | Sperrgebiet. Einflug verboten. |
| tmz | Transponder-Pflicht. Ohne Transponder kein Einflug – für Gleitschirme praktisch tabu. |
| rmz | Funk-Pflicht. Einflug nur mit Funkkontakt zur genannten Stelle. |
| gliderSector | Segelflugsektor. Für Segelflieger zu bestimmten Zeiten geöffnet. |
| reserved | Zeitweise reservierter Luftraum (TRA/TSA), z. B. in Österreich für Drachen und Gleitschirme in sonst kontrolliertem Luftraum. Gilt nur, wenn er aktiviert ist. |

### 7. Lufträume laden (Seitenleiste)

Neuer Abschnitt **„Lufträume“** in der Seitenleiste, direkt unter „Regionen“ (`maps.regions`):
- Länder als Häkchen: Deutschland, Österreich, Schweiz, Italien, Frankreich, Slowenien.
- Knopf **„Lufträume laden“**. Während des Ladens ist er gesperrt und zeigt „Lädt …“.
  Danach steht je Land das Ergebnis: neu, aktuell oder Fehler mit Grund.
- Zeile „Zuletzt geladen: <Datum>“ oder „Noch keine Lufträume geladen“.
- Hinweis: „Base zeigt immer die aktuellen Lufträume, auch bei älteren Flügen.“ (Nutzer)
- Quelle: „Daten: openAIP (openaip.net), Lizenz CC BY-NC 4.0“.
- Abgewählte Länder: Base löscht ihre Datei (und ihren ETag) beim nächsten Laden, damit die
  Karte nur zeigt, was gewählt ist. Das ist neu: Sky lässt solche Dateien heute liegen, der
  Nutzer löscht sie dort in der Dateiliste. Sky bleibt dabei; das Löschen passiert nur in
  Base (oder als Option im gemeinsamen Code, die nur Base nutzt).

### 8. Legende

`renderLegend` bekommt für „Flug“ eigene Einträge (Stromleitung, Seilbahn, Startplatz,
Landeplatz, Hindernis, Flugplatz; Farben aus `flying.json`). Bei eingeschalteten Lufträumen
kommt ein Block „Lufträume“ mit den sichtbaren Kategorien dazu: Farbe, gefüllt, Band oder
gestrichelt wie auf der Karte.

## Tests und Prüfung

- Rust: Die bisherigen Tests von Sky (`containing`, Dateinamen, Ringrichtung, Labels) ziehen in
  die gemeinsame Bibliothek um. Dazu kommen Tests für das Laden mit einem lokalen Testserver
  oder einer austauschbaren Abruffunktion: neu, 304, kaputte Datei behält die alte, abgewähltes
  Land wird entfernt. Die Prüfbefehle aus `apps/sky/CLAUDE.md` laufen sauber, auch
  `cargo test -p vario-app`.
- Sky: Der Selbsttest `VARIO_SMOKE_OPENAIP=1` läuft weiter durch, mit leerem HOME.
- Base: Unit-Tests für die Regeln des automatischen Wechsels als reine Funktion (Auswahl
  wechselt, Bereich „Touren“ zu und auf, Flug außerhalb der Regionen, Handwahl, Schalter aus,
  Gebietswahl). Der Selbsttest von Base wird erweitert:
  echte Mausklicks auf den Schalter „Lufträume“ und auf einen Luftraum (Testdatei
  `testdata/sky/airspace/brauneck-test.txt`, über `OUTDOOR_DATA_DIR` in einen leeren
  Datenordner kopiert), Auswahl eines Flugs schaltet auf „Flug“ und zurück.
- Ein echter openAIP-Abruf aus Base nur einmal von Hand, mit leerem Datenordner.
- Der Nutzer prüft die Bedienung von Hand (Kartenmenü, Antippen, Laden).

## Dem Builder überlassen

- Name und genaue Schnittstelle der gemeinsamen Bibliothek. Ob der Abruf hinter einem Feature
  steckt, damit Nutzer ohne Netz `ureq` nicht brauchen.
- Wie Base den Zeitpunkt des letzten Ladens speichert.
- Aussehen des Infofensters im Stil der vorhandenen schwebenden Fenster (`.floating`).
- Reihenfolge der Layer im Detail.
- Wortlaut der Texte (Inhalt wie oben).
