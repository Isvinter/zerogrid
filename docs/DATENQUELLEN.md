# Datenquellen, Lizenzen und Attribution

Was in einem Regionspaket steckt, woher es kommt und wie es genannt werden muss. Die für
eine Region zutreffenden Zeilen stehen in `regions/<id>.json` (`attribution`), wandern beim
Bau ins Manifest und werden von der App unten rechts in der Karte und unter
**Über / Datenquellen** angezeigt.

## Kartendaten

| Datei im Paket | Inhalt | Quelle | Lizenz | Nennung |
|---|---|---|---|---|
| `basemap.pmtiles` | Basiskarte (Vektor, Zoom 0–14) | OpenStreetMap über Geofabrik-Auszüge, gebaut mit Planetiler im OpenMapTiles-Schema | Daten ODbL 1.0; Schema CC BY 4.0 | „© OpenStreetMap-Mitwirkende“, „© OpenMapTiles“ |
| `outdoor.pmtiles` | Wege mit `sac_scale`, `mtb:scale`, Belag; Wander-/Rad-/MTB-Routen; Pisten, Loipen, Skirouten; Gipfel, Hütten, Quellen | OpenStreetMap, eigenes Planetiler-Profil (`scripts/tiles/OutdoorOverlay.java`) | ODbL 1.0 | wie oben |
| `dem.pmtiles` | Höhenmodell (Terrarium-Kodierung) | Mapterhorn, ausgeschnitten mit `pmtiles extract` | je Quellgebiet, siehe unten | siehe unten |
| `slope.pmtiles` | Hangneigungsklassen | aus `dem.pmtiles` berechnet (`tools/slope-tiles`) | wie Höhenmodell | wie Höhenmodell |
| `routing.tar` | Routinggraph (Valhalla) | OpenStreetMap; Steigungen aus den Höhendaten, die Valhallas Werkzeug `valhalla_build_elevation` lädt (SRTM-HGT-Format, etwa 30 m) | ODbL 1.0 | wie Basiskarte |

Küstenlinien und Übersichtsdaten der Basiskarte: OpenStreetMap-Wasserpolygone
(osmdata.openstreetmap.de, ODbL) und Natural Earth (gemeinfrei).

### Höhenmodell nach Gebiet

Mapterhorn fasst amtliche Geländemodelle zusammen; die Lizenz richtet sich nach der Quelle.
Für Bayern und Tirol:

| Gebiet | Quelle | Auflösung | Lizenz | Nennung |
|---|---|---|---|---|
| Bayern | DGM1 | 1 m | CC BY 4.0 | „Bayerische Vermessungsverwaltung – www.geodaten.bayern.de“ |
| Österreich | DGM Österreich | 10 m | CC BY 4.0 | „Land Kärnten/geoland.at – data.gv.at“ |
| übrige Gebiete | Copernicus GLO-30 | 30 m | Copernicus-Lizenz | „© DLR e.V. 2010–2014 und © Airbus Defence and Space GmbH 2014–2018, bereitgestellt unter COPERNICUS durch die Europäische Union und ESA“ |

Für andere Alpenländer (Schweiz swissALTI3D, Italien TINITALY, Frankreich IGN, Slowenien
ARSO) nennt PLAN.md, Abschnitt 4.2, Lizenz und Text; Mapterhorn führt die vollständige Liste
in seiner `attribution.json`. Wer eine neue Region anlegt, trägt die zutreffenden Zeilen in
`regions/<id>.json` ein.

In der Testregion wird das Höhenmodell bis Zoom 13 ausgeliefert (etwa 6,5 m je Pixel); die
1-m-Daten Bayerns sind darin also gemittelt.

### In der App gebaute Regionen

Die App wählt die OSM-Auszüge anhand der Umrisse im Geofabrik-Index
(`https://download.geofabrik.de/index-v1.json`). Welche Landesämter die Höhendaten eines
beliebigen Gebiets liefern, lässt sich nicht sicher automatisch ableiten; solche Regionen
nennen deshalb Mapterhorn mit Verweis auf dessen Quellenliste
(„Höhendaten: Mapterhorn und dessen Datenquellen – mapterhorn.com/attribution“) statt der
Tabelle oben.

### Online-Karte

Der Stil „OpenFreeMap (online)“ lädt gehostete OpenMapTiles-Kacheln von openfreemap.org
(Daten ODbL). Er ist nur als Vergleich gedacht; alles andere arbeitet ohne Netz.

### Lufträume (ZeroGrid Sky und Base)

| Inhalt | Quelle | Lizenz | Nennung | Verwendung |
|---|---|---|---|---|
| Lufträume (Umrisse, Höhengrenzen, Funkfrequenzen) | openAIP, öffentlicher Export `storage.openaip.net/openaip-system-exports` | CC BY-NC 4.0 (nicht-kommerziell) | „Lufträume © openAIP (CC BY-NC 4.0)“, an der Karte, in Sky in den Einstellungen, in Base unter „Karten → Lufträume“ | Anzeige auf dem Gerät; Laden nur auf Knopfdruck, die Dateien liegen im Datenordner und nicht im Repository, keine Weitergabe |

Base nutzt dieselben Daten wie Sky (Ordner `airspace` im Datenordner). Die erfundenen
Testlufträume in `fixtures/flights-map/` sind keine echten Lufträume.

### Thermikkarte (nur ZeroGrid Sky)

| Inhalt | Quelle | Lizenz | Nennung | Verwendung |
|---|---|---|---|---|
| Thermikkarte (Wahrscheinlichkeit, Thermik anzutreffen; 256-px-PNG-Kacheln, Raster etwa 100 m, aus etwa 3,9 Mio. Streckenflügen) | kk7 Thermal Maps, thermal.kk7.ch (M. von Känel) | CC BY-NC-SA 4.0 (nicht-kommerziell: keine Bezahl-App, keine bezahlten Funktionen, keine Werbung) | „Thermik © thermal.kk7.ch (CC BY-NC-SA 4.0)“, in der Karte, solange die Thermikkarte an ist, und in den Einstellungen | nur Anzeige auf dem Gerät, keine Weitergabe, kein Vorabladen |

Regeln von kk7 für fremde Apps: Kacheln nur für den Ausschnitt und Zoom holen, den der
Nutzer ansieht, nie ganze Regionen, Zoombereiche oder Layer auf Vorrat; Zwischenspeichern auf
dem Gerät ist erlaubt (Lebensdauer 30 Tage); jede Anfrage trägt `?src=ZeroGrid`, der
User-Agent nennt die App, höchstens 10 Anfragen je Sekunde. Base lädt nichts von kk7 und
verteilt nichts davon. Wird Sky je verkauft oder mit Werbung angeboten, braucht es eine
eigene Vereinbarung mit kk7.

### Thermikpunkte (nur ZeroGrid Sky)

| Inhalt | Quelle | Lizenz | Nennung | Verwendung |
|---|---|---|---|---|
| Thermikpunkte (Ort und Wahrscheinlichkeit, 0 bis 1, dort Thermik anzutreffen; GeoJSON, ohne Höhe) | kk7 Thermal Maps, `thermal.kk7.ch/api/hotspots/geojson/…` (M. von Känel), aus denselben Streckenflügen wie die Kacheln | CC BY-NC-SA 4.0 (nicht-kommerziell, wie die Thermikkarte) | „Thermik © thermal.kk7.ch (CC BY-NC-SA 4.0)“, in der Karte, solange Punkte oder der Ring des gewählten Punkts zu sehen sind, und in den Einstellungen | Anzeige und Rechnung auf dem Gerät (nächster erreichbarer Punkt, Ring auf der Karte), keine Weitergabe; Base lädt und verteilt nichts davon |

Anfragen der Punkte (Stand der Umsetzung, Regeln im Code `apps/sky/src-tauri/src/hotspot_store.rs`):

- **Wann:** nur mit „Thermikpunkte“ an (Vorgabe: aus), nur am Boden (Phase „bereit“ oder
  „gelandet“ und seit 10 s kein GPS-Fix mit 2 m/s oder mehr und kein Steigen oder Sinken ab 0,7 m/s), nie im Flug und nie im Selbsttest oder in
  Tests (dort ein falscher Abruf; echt nur mit `VARIO_SMOKE_KK7=1`, das in diesem Vorhaben
  niemand ausführt). Höchstens eine Anfrage alle 2 s, nie zwei zugleich; Pause 30 s ohne Netz
  und 10 min nach einem HTTP-Fehler oder einer unlesbaren Antwort.
- **Wie viele:** (1) eine Anfrage am Standort: ein Rechteck von 30 km in jede Richtung um den
  Standort mit `limit=250`, erneut erst bei einem Bestand über 30 Tage, anderem Layer oder
  einem Standort mehr als 10 km vom Mittelpunkt des letzten Rechtecks entfernt; (2) eine
  Anfrage für den angesehenen Kartenausschnitt, nur ab Zoom 9, nur mit dem Knopf „Thermik“ an
  und nur, wenn er nicht ganz in einem frischen gespeicherten Rechteck liegt. Der Ausschnitt
  wird vorher nach außen auf ein Raster von 0,05° erweitert (je Seite höchstens 0,05° mehr);
  so fragt eine Karte, die am Boden dem eigenen Standort folgt, nicht bei jedem GPS-Zittern
  neu an (sie liest die Punkte dabei alle 2 s aus dem Bestand). Zwischenspeichern auf dem
  Gerät: Bestand je Layer, Lebensdauer 30 Tage, ein alter Bestand wird bis zu einem neuen
  weiter benutzt. Auch eine leere Antwort zählt als geholt: Für die Umgebung gibt es dann 30
  Tage keine neue Anfrage; „Thermik-Speicher leeren“ in den Einstellungen ist der Ausweg.
  Hat am Standort weder der gewählte Layer noch einer seiner Ersatz-Layer einen Punkt im
  Umkreis von 15 km, folgen höchstens zwei weitere Anfragen für dasselbe Rechteck: der ganze
  Tag der Jahreszeit, dann das ganze Jahr.
- **Keine Anfrage durch die Übergabe an die Rechnung:** Die gespeicherten Punkte gehen bei
  „Start“ und alle 10 s (solange es einen GPS-Fix gibt, auch im Flug) an die Engine. Das liest
  nur den Bestand; angefragt wird weiter nur am Boden.
- **Kein `src`:** Die Schnittstelle der Punkte lehnt `?src=` mit 400 ab; die App nennt sich nur
  im User-Agent (`ZeroGrid/<Version> (Sky)`, wie bei den Kacheln).
- **Auslegung dieses Projekts:** Die Regeln von kk7 nennen nur Kacheln für den angesehenen
  Ausschnitt. Die **eine** Anfrage am Standort (30 km um den Startplatz) werten wir als Nutzung
  für den eigenen Flug und nicht als Vorabladen ganzer Regionen; kk7 hat dem nicht ausdrücklich
  zugestimmt. Sollte kk7 widersprechen, **entfällt diese Anfrage am Standort**; die Anfrage für
  den angesehenen Ausschnitt bleibt, und im Flug gäbe es nur Punkte, die der Nutzer zuvor am
  Boden auf der Karte angesehen hat.

## Software

| Komponente | Zweck | Lizenz |
|---|---|---|
| MapLibre GL JS | Kartendarstellung | BSD-3-Clause |
| maplibre-contour | Höhenlinien aus dem Höhenmodell | BSD-3-Clause |
| Valhalla (Crate `valhalla`, Docker-Image für den Kachelbau) | Routing | MIT |
| WebRTC (Google), vorgebaut von [stasel/WebRTC](https://github.com/stasel/WebRTC) | Ton der Anrufe in Trail für iOS | BSD-3-Clause |
| Tauri | Desktop-Hülle | MIT / Apache-2.0 |
| SQLite (über `rusqlite`, mitgeliefert) | Datenbank | gemeinfrei |
| Planetiler, planetiler-openmaptiles | Bau der Vektorkacheln | Apache-2.0, BSD-3-Clause |
| go-pmtiles | Ausschneiden der Höhenkacheln | BSD-3-Clause |
| Noto Sans (`assets/map/fonts`) | Kartenbeschriftung | SIL Open Font License 1.1 |
| Typst (Crates `typst`, `typst-pdf`, `typst-render`) | Satz der Fotobücher, Fotokalender und Rückblicke | Apache-2.0 |
| TeX Gyre Schola (`crates/core-book/fonts`) | Schrift der Fotobücher, im PDF eingebettet | GUST Font License |
| Lato (`crates/core-book/fonts`) | Schrift der Fotokalender und Rückblicke, im PDF eingebettet | SIL Open Font License 1.1 |
| moxcms | Farbprofile der Fotos nach sRGB umrechnen | BSD-3-Clause oder Apache-2.0 |
| tract (Crate `tract-onnx`) | rechnet die beiden Gesichtsmodelle in Base | MIT / Apache-2.0 |
| YuNet (`face_detection_yunet_2023mar.onnx` aus [opencv_zoo](https://github.com/opencv/opencv_zoo)) | findet Gesichter auf Fotos in Base, liegt Base bei | MIT |
| AuraFace v1 ([fal/AuraFace-v1](https://huggingface.co/fal/AuraFace-v1)) | erkennt ähnliche Gesichter in Base; liegt nicht bei, jeder lädt es selbst | Apache-2.0 (laut Modellkarte) |

AuraFace lädt Base erst auf Knopfdruck, 261 MB (260.694.151 Bytes) von Hugging Face, immer genau den Stand
`af6d057c9b0ec4071d4c49c80e3539258798b609`, und prüft danach die Prüfsumme. Die Lizenz von YuNet liegt daneben in
`crates/face-prints/models/LICENSE-yunet`.

Die Rust-Abhängigkeiten stehen in `Cargo.lock`, die des Frontends in
`apps/base/ui/pnpm-lock.yaml`.

## Was das für die Weitergabe heißt

- Regionspakete sind abgeleitete Datenbanken aus OpenStreetMap: Weitergabe unter ODbL mit
  Nennung; die Kartenbilder selbst sind „Produced Works“.
- Die Nennungen müssen sichtbar bleiben – die App zeigt sie in der Karte. Wer Bilder der
  Karte veröffentlicht, nennt OpenStreetMap und die Quelle des Höhenmodells.
- Hangneigung und Höhenprofile sind Rechenergebnisse aus einem Geländemodell, keine amtliche
  Auskunft und keine Lawinenbeurteilung.
