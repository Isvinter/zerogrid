# Base: neues Gerüst, neuer Look und der Bereich „Touren“

Stand: 28.11.2026. Code, Kommentare und Commits auf Englisch, sichtbare Texte auf Deutsch.

## Absicht

Die Seitenleiste von Base ist Stück für Stück gewachsen und ist heute eine einzige 340 px
breite Spalte mit acht Bereichen untereinander (Suche, Aufzeichnung, Standort, Karten mit Stil,
Hangneigung, Legende, Bauen, Katalog, Regionen und Teilen, Route, Tracks, Über). Der Nutzer
findet sie „ziemlich unübersichtlich und überladen“. Er will sie **übersichtlicher und
intuitiver** und **etwas stylischer**.

Zugleich fehlt Base, was Trail seit PR #14–#16 kann: Touren mit Abschnitten, Fotos und
Notizen. Base soll Tourpakete aus Trail aufnehmen und dort **Sprachnotizen in Text umwandeln
(Audio danach optional löschen), Textnotizen hinzufügen, Fotos löschen und neue hinzufügen**.

Langfristig soll Base ein **Verwaltungszentrum für Reisen und Outdoor-Aktivitäten** werden
(z. B. Packlisten je Aktivität, KI-Funktionen mit lokal laufenden Open-Weight-LLMs). Das ist
**nicht** Teil dieses Vorhabens, das Gerüst muss aber Platz dafür lassen.

Der Nutzer sagt von sich, er sei „nicht wirklich kreativ“; Gestaltung kam als Vorschlag von
Claude und wurde vom Nutzer an Entwürfen ausgewählt.

## Ziele

1. Ein Gerüst mit **Bereichen**, links eine schmale Symbolleiste (wie die Tabs in Sky).
2. Ein neuer Look: **dunkle Bedienung, helle Karte** (Stil B, siehe unten).
3. Ein Bereich **Touren**: Import von Tourpaketen und einzelnen Dateien, Karte mit Track(s) und
   Fotos, Filmstreifen, großes Foto, Notizenliste mit Editor, Transkription.

## Nicht-Ziele (diesmal)

- Neue Funktionen außer den oben genannten Medienfunktionen (Nutzer).
- Upload direkt von Trail übers Heimnetz: später, eigener Schritt (Nutzer).
- Umschalter hell/dunkel: später (Nutzer).
- Map-Builder-UI (Vorlagenwahl, Ebenen): eigenes Brainstorming, gehört dann in den Bereich
  „Karten“.
- Packlisten, KI-Assistent, Tourberichte, Fotobücher, Bildklassifizierung, Tourenbuch.
- Fotos automatisch einer Tour zuordnen (wie komoot); hinzufügen geht nur von Hand.
- Änderungen an Trail oder Sky.

## Anti-Ziele

- Eine vorhandene Funktion von Base geht beim Umzug kaputt oder ist nicht mehr auffindbar
  (Routing, Suche, Bauen, Teilen, GPX-Import/-Export, Aufzeichnung, Replay/gpsd).
- Die Karte wird beim Ansehen von Fotos ganz verdeckt.
- Fotos auf der Karte muss man pixelgenau treffen.
- Etwas verlässt den Rechner. Die Transkription läuft lokal; Internet nur einmal zum Laden des
  Sprachmodells, bewusst angestoßen, wie beim Kartenbauen.
- Ein Import verdoppelt eine Tour, die schon da ist.

## Rahmen

- Base: Tauri 2, Oberfläche reines TypeScript mit Vite, MapLibre (`apps/base/ui`), Rust-Seite
  in `apps/base/src-tauri`, Logik in `core-app` (dieselbe `App` wie in Trail; Speicher, Medien
  und Paketformat stehen schon in `core-app`/`core-storage`).
- Paketformat aus `docs/superpowers/specs/2026-11-26-tour-fotos-notizen-export-design.md`,
  Abschnitt „Schritt 3“: `track.gpx`, `fotos/<id>.<ext>`, `notizen/<id>.m4a`, `tour.json`,
  `notizen.md`, feste UUIDs. Export gibt es in `core-app` (`export_tour`), **einen Import noch
  nicht**.
- Selbsttests in `apps/base/ui/src/diagnostics.ts` steuern die Oberfläche mit echten
  Maus-Ereignissen; sie müssen nach dem Umzug weiterlaufen (angepasst an die neuen Orte).
  Selbsttests fassen keine echten Daten an (`OUTDOOR_DATA_DIR` **und** `OUTDOOR_DATA` setzen).
- Rechner: Linux, Ryzen 7950X3D, RTX 5090; `ffmpeg` und `ollama` sind installiert, whisper.cpp
  nicht.
- Echte Kartendaten nicht ungefragt löschen.

## Vorgehen (Approaches)

| Weg | Abwägung |
|---|---|
| **1. Reines TypeScript, festes Muster pro Bereich** (gewählt) | Jeder Bereich ein eigenes Modul mit eigenem HTML-Teil; vorhandene Teile wandern fast unverändert hinein. Keine neue Abhängigkeit, Selbsttests bleiben. Bei Packlisten/Chat später mehr Handarbeit. |
| 2. Svelte für Gerüst und Touren, alte Teile eingehängt | Listen, Formulare, Editoren leichter; aber neue Werkzeugkette und dauerhafter Mischbetrieb. |
| 3. Alles neu in einem Framework | Verworfen: hohes Risiko für funktionierende Teile, kein Nutzen jetzt. |

Der Nutzer hat Weg 1 gewählt. Die Framework-Frage wird neu gestellt, wenn Packlisten anstehen.

## Entscheidungen

### Gerüst

```
┌────┬───────────────┬──────────────────────────────┐
│ 🗺 │  Bereich      │                              │
│ 🥾 │  (Panel)      │           Karte              │
│ 📦 │               │                              │
│    │               │                              │
│ ⚙  │               │                              │
└────┴───────────────┴──────────────────────────────┘
```

- Links eine schmale Symbolleiste (~48 px), daneben das Panel des gewählten Bereichs, rechts
  die Karte. **Die Karte ist eine einzige, gemeinsame Instanz** für alle Bereiche.
- Bereiche und was hineinkommt (Vorschlag von Claude, vom Nutzer gutgeheißen):
  - **Planen:** Suche, Route planen, gespeicherte Routen. Kartenstil, Hangneigung und Legende
    (Kartenansicht) – Entscheidung von Claude, siehe „Dem Bauenden überlassen“.
  - **Touren:** Tracks und Trail-Touren mit Fotos, Notizen, Transkription; Import.
  - **Karten:** installierte Regionen, Katalog, Region bauen, Teilen im Heimnetz. Hier kommt
    später der Map-Builder hin.
  - **Einstellungen** (unten in der Leiste): Katalogquelle/Port falls nicht schon bei „Karten“,
    Sprachmodell für Transkription, Über/Lizenzen, und **Werkzeuge**: Aufzeichnung, Standort
    (Replay, gpsd). Der Nutzer zeichnet mit Base vorerst **gar nicht** auf (aufgezeichnet wird
    mit Trail und Sky auf iOS, später Trail auf Android). Die vorhandene Funktion bleibt, weil
    später ein Linux-Gerät dafür in Frage kommen könnte, hat aber keinen sichtbaren Platz
    außerhalb der Werkzeuge verdient.
- Die unterbrochene Aufzeichnung (`#recovery`) meldet sich weiter sichtbar, unabhängig vom
  gewählten Bereich.
- Weitere Bereiche (Packlisten, Assistent) kommen später als weitere Symbole dazu.
- **Was die gemeinsame Karte beim Wechsel zeigt** (Entscheidung von Claude): Die geplante
  Route und eine laufende Aufzeichnung bleiben in allen Bereichen sichtbar. Was zu einem
  Bereich gehört, erscheint nur dort: Suchtreffer in „Planen“, angehakte Touren mit Foto- und
  Notiz-Pins in „Touren“. Klicks auf die Karte gehören dem aktiven Bereich; das Setzen von
  Routenpunkten ist nur in „Planen“ aktiv. Das Gerüst aus Meilenstein 1 sieht dafür Ebenen je
  Bereich vor.

### Look: Stil B „dunkle Bedienung, helle Karte“

Vom Nutzer aus drei Entwürfen gewählt (A hell, B dunkle Bedienung, C ganz dunkel/OLED).

- Symbolleiste und Panels in dunklem Schiefer, Mintgrün als Akzent. Richtwerte aus dem
  Entwurf: Leiste `#0b1113`, Panel `#141d20`, Karten/Listeneinträge `#1b2629`, gewählt
  `#21423a` mit Text `#9fe6bf`, Akzent `#7fd1a6` (Text darauf `#0b1113`), Text `#e8ecea`.
- Gerundete Flächen statt Rahmen, Listeneinträge als Karten, schwebende Elemente über der
  Karte (Filmstreifen, Fotoansicht) mit abgerundeten Ecken und Schatten.
- Die Karte selbst bleibt hell (bestehende Stile).
- Alle Farben als CSS-Variablen, damit der spätere Hell/Dunkel-Umschalter nur die Variablen
  tauscht.

### Bereich „Touren“ (Variante B, vom Nutzer gewählt)

```
┌────┬──────────────────┬──────────────────────────────────────┐
│    │ Touren   ＋Import│        ●           ┌──────────────┐  │
│    │ ☑ Zugspitze 12.10│      ╱  (3)        │ Foto 7·10:12 ✕│  │
│ 🥾 │ ☐ Isarradweg 3.10│    ╱               │              │  │
│    │──────────────────│  ●                 │   [ Foto ]   │  │
│    │ Notizen │Abschn. │                    │ ◀   🗑    ▶  │  │
│    │ 🎙 09:55 „Abzw…“ │                    └──────────────┘  │
│    │ ✎ 10:20 „Brotz…“ │ ┌──────────────────────────────────┐ │
│    │ [ Editor ]       │ │ ▢ ▢ ▣ ▢ ▢ ▢ ＋   (Filmstreifen)  │ │
│    │ ＋ Neue Notiz    │ └──────────────────────────────────┘ │
└────┴──────────────────┴──────────────────────────────────────┘
```

**Tourenliste (oben im Panel)**
- Alle Tracks/Touren, neueste zuerst, mit Name und Datum. Ein Klick wählt eine Tour
  (Filmstreifen, Notizen, Abschnitte gehören zu ihr). **Häkchen** blenden weitere Touren auf der
  Karte ein; jede sichtbare Tour hat ihre eigene Farbe (Entscheidung von Claude).
- „＋ Import“ (siehe unten). Umbenennen, GPX-Export, Löschen wie bisher in der Tour-Ansicht.

**Karte**
- Zeigt die angehakten Tracks samt Fotos als Pins.
- **Zusammenfassen:** Fotos, die in einer Pause/Rast liegen (Abschnitt `rest`), hängen
  gesammelt an einem Pin am Pausenpunkt. Andere Fotos werden **abhängig vom Zoom**
  zusammengefasst, wenn ihre Pins auf dem Bildschirm zu nah beieinander lägen (Nutzer). Ein Pin
  mit mehreren Fotos zeigt die Anzahl.
- **Hover** über einen Pin mit mehreren Fotos: kleines Fenster mit Vorschaubildern und
  Bezeichnung („Foto 7“); ein Klick auf ein Vorschaubild öffnet es groß. Ein Pin mit einem Foto
  öffnet es direkt per Klick.

**Filmstreifen (unten über der Karte)**
- Alle Fotos der gewählten Tour chronologisch mit Vorschaubild; das gewählte ist markiert.
- „＋“ fügt Fotos von der Platte hinzu.
- Ein Klick wählt das Foto, öffnet es groß und zeigt seine Stelle auf der Karte.

**Große Fotoansicht**
- Schwebt rechts über der Karte, oberhalb des Filmstreifens; die Karte bleibt links sichtbar
  (Nutzer: Karte nicht ganz verdecken).
- Kopf: Bezeichnung und Aufnahmezeit, Schließen. Fuß: vorheriges/nächstes, Löschen (fragt nach).
  Details: Originaldateiname, Abschnitt.

**Foto-Bezeichnung** (Vorschlag von Claude, vom Nutzer angenommen)
- Identität bleibt die UUID aus dem Kern (daran erkennt Base eine Tour beim zweiten Import).
- Angezeigt wird „Foto 7 · 10:12“: laufende Nummer innerhalb der Tour in zeitlicher
  Reihenfolge plus Uhrzeit. Der Originalname (z. B. `IMG_4711.HEIC`) nur in den Details.
- Statt Koordinaten zeigt die Liste „Pause“ oder den Abschnitt (Sportart).

**Notizen (Reiter im Panel)**
- Chronologische Liste: Symbol (🎙 Sprache, ✎ Text), Uhrzeit, Textanfang. Auswahl öffnet ein
  Editorfeld darunter; Änderungen werden gespeichert (`set_media_text`).
- Bei Sprachnotizen: Abspielen, **„Transkribieren“**, danach Text bearbeitbar, **„Audio
  löschen“** (fragt nach; der Text bleibt). Transkript wird mit `set_media_transcript`
  gespeichert und als „transkribiert“ markiert.
- „＋ Neue Notiz“: Textnotiz für die ganze Tour oder einen Abschnitt.
- Eine Notiz mit Ort erscheint als eigener, unauffälliger Pin auf der Karte (Entscheidung von
  Claude; die Gestaltung bleibt dem Bauenden).

**Abschnitte (Reiter im Panel)**
- Liste der Abschnitte mit Sportart bzw. Pause, Zeit, Länge; Auswahl hebt den Abschnitt auf der
  Karte hervor. Nur Anzeige, kein Bearbeiten (Teilen von Abschnitten bleibt Trail).

### Import

- Von der Platte (Nutzer): Dateiauswahl und **Drag & Drop** auf das Fenster.
- **Tourpaket (ZIP aus Trail):** legt Tour, Abschnitte, Fotos, Notizen mit ihren UUIDs an.
- **GPX:** wie heute, als neue Tour.
- **Einzelne Fotos** in die gewählte Tour (Entscheidung von Claude): Ort aus EXIF-GPS; ohne
  GPS über die Aufnahmezeit (EXIF) an die passende Stelle des Tracks; ohne beides ohne Pin,
  nur im Filmstreifen, Zeit = Beginn der Tour.
- **Zweiter Import derselben Tour** (gleiche Tour-UUID): keine Verdopplung. Regel siehe
  „Offene Frage“ unten.
- **„Audio löschen“** (Entscheidung von Claude): die Notiz bleibt eine Sprachnotiz
  (`source` bleibt gesprochen) ohne Datei; die Prüfung in `core-app/src/media.rs`, dass eine
  Sprachnotiz eine Datei hat, wird entsprechend gelockert.

### Transkription (Entscheidung von Claude)

- **whisper.cpp** als eigenes Programm, das Base startet (wie die Werkzeuge zum Kartenbauen),
  mit CUDA auf der 5090. Audio vorher per `ffmpeg` in 16 kHz WAV umwandeln.
- Sprache: Deutsch voreingestellt, automatische Erkennung möglich.
- Das Modell lädt Base **einmalig und bewusst** über die Einstellungen herunter; danach offline.
- **whisper.cpp installiert der Nutzer selbst**, Base sucht das Programm nur und erklärt, was
  fehlt, wie beim Kartenbauen (`crates/region-builder/src/prereq.rs`). Der Plan enthält eine
  kurze Bauanleitung mit CUDA (Entscheidung von Claude). Tests laufen mit einem Ersatzprogramm,
  das einen festen Text liefert.
- Ollama bleibt unangetastet für spätere KI-Funktionen.

## Zweiter Import derselben Tour

Entscheidung des Nutzers (aus drei Möglichkeiten): **Base ist nach dem ersten Import
maßgeblich.** Base wird das Archiv, Trail ist der Sammler unterwegs.

- Neue Fotos und Notizen aus dem Paket (UUID in Base unbekannt) kommen dazu.
- Alles, was Base schon kennt, bleibt wie in Base, egal welche `rev` oder Zeit im Paket steht.
- In Base Gelöschtes (Grabstein `deleted_at`) bleibt gelöscht; gelöschtes Audio kommt nicht
  zurück. Eine in Base gelöschte ganze Tour gilt als gelöscht: Base fragt, ob sie neu angelegt
  werden soll (Entscheidung von Claude).
- Hat sich der Track oder haben sich die Abschnitte geändert (z. B. in Trail geteilt), fragt
  Base „Track aus Trail übernehmen?“. Bei Ja werden Track und Abschnitte ersetzt; Fotos und
  Notizen bleiben und werden über ihre Uhrzeit den neuen Abschnitten zugeordnet (ohne Zeit:
  ganze Tour). Bei Nein bleibt alles, neue Medien werden ebenso über die Uhrzeit zugeordnet.
- Was zur ganzen Tour gehört, bleibt auch nach dem Ersetzen des Tracks bei der ganzen Tour
  (Entscheidung des Nutzers).
- Als geänderter Track zählt auch, wenn sich nur eine Sportart oder der Grund eines Abschnitts
  geändert hat (Entscheidung des Nutzers).
- Verworfene Möglichkeiten: „neuere Änderung gewinnt“ (kann Transkripte still überschreiben),
  „immer fragen“ (lästig bei vielen Fotos).

## Meilensteine

1. **Gerüst und Look:** Symbolleiste, Bereiche, Stil B, vorhandene Teile umgezogen, Selbsttests
   angepasst und grün. Base kann danach genau so viel wie vorher. Anhalten und zeigen.
2. **Touren:** Paket-Import (neu im Kern), Fotos und Notizen in Base, Karte mit Pins und
   Zusammenfassen, Filmstreifen, Fotoansicht, Notizen, Transkription. Anhalten und zeigen.

Feature-Branch und GitHub-PR je nach Projektgewohnheit; Push nur nach Meilenstein und
Rückfrage.

## Dem Bauenden überlassen

- Symbole der Leiste (keine Emojis in der App; ein kleines, lizenzfreies Icon-Set oder eigene
  SVGs), genaue Abstände, Schriftgrößen, Animationen.
- Wo genau Kartenstil, Hangneigung und Legende sitzen (Vorschlag: „Planen“ oder ein kleines
  schwebendes Kartenmenü, das in allen Bereichen da ist).
- Die Pixelgrenze fürs Zusammenfassen und wie MapLibre-Clustering genutzt wird.
- Vorschaubilder erzeugen und zwischenspeichern; HEIC-Unterstützung.
- whisper-Modellgröße (Vorschlag: `large-v3-turbo`), Fortschrittsanzeige.
- Aufteilung in Module (`views/plan.ts`, `views/tours.ts`, …) und Tauri-Kommandos.
