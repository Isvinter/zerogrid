# 3D-Replay von Flügen in ZeroGrid Base und Sky

Stand: 19.12.2026. Code, Kommentare und Commits auf Englisch, sichtbare Texte auf Deutsch.

## Absicht

Der Nutzer will einen aufgezeichneten Flug noch einmal ansehen: als Bewegung im Raum über
dem Gelände, mit einer Kamera, die er selbst führt. Zuerst aus Interesse; darüber hinaus,
um anschaulich zu sehen, was in einer Situation passiert ist (sein Beispiel: eine
ungeplante Außenlandung im Lee bei 20 km/h Wind, die leider nicht aufgezeichnet wurde).
Wenn sich aus dem Bild etwas lernen lässt, umso besser.

Gedacht ist das Replay für Momente ohne Energiemangel (am Rechner, abends am Campingplatz
mit Strom). Es darf im Betrieb Akku kosten, soll aber schlank gebaut sein und im Stand
nichts verbrauchen.

Ein Wegwerf-Versuch in Base (Branch `spike/flug-replay-3d`, Datei
`apps/base/ui/src/replay-spike.ts`) hat gezeigt: Das 3D-Gelände von MapLibre aus dem
vorhandenen `dem.pmtiles` reicht dem Nutzer im Detailgrad, die Topo-Karte als Oberfläche
ebenfalls, und es läuft auf dem Rechner mit rund 60 Bildern je Sekunde. Der Versuch ist
Anschauung, kein Ausgangscode: Die fertige Funktion wird neu und mit Tests gebaut.

## Ziele

1. **Abspielen:** Ein Flug mit Aufzeichnung läuft in 3D über dem Gelände ab: Start/Pause,
   Tempo, Zeitschieber.
2. **Kamera „Verfolgen“:** Der Pilot bleibt in der Bildmitte; der Nutzer dreht, kippt und
   zoomt um ihn herum, auch während es läuft.
3. **Kamera „Frei“:** Verschieben, Drehen, Kippen und Zoomen wie auf der Karte; der Schirm
   fliegt durchs Bild.
4. **Linie:** Der geflogene Teil ist kräftig und nach Steigen/Sinken gefärbt, der kommende
   Teil blass. Ein Lot verbindet den Schirm mit dem Boden.
5. **Werte:** Uhrzeit, Höhe, Höhe über Grund, Steigen/Sinken, Geschwindigkeit über Grund
   zur gezeigten Stelle.
6. **Beide Apps:** Base zuerst, dann Sky. Der Kern ist derselbe Code.
7. **Sparsam:** Solange nichts läuft und der Nutzer nichts bewegt, wird nichts gezeichnet.
   Nach dem Schließen ist die Karte wieder wie vorher (kein Gelände, alte Neigung).

## Nicht-Ziele

- Luftbilder. Offline gibt es keine; die Oberfläche ist die jeweilige Karte.
- Mehrere Flüge gleichzeitig.
- Wind im Bild (weder Windfeld noch Pfeil). Eigenes Thema, siehe „Später“.
- Ein eigenes 3D-Modell des Schirms. Ein gut sichtbares Zeichen genügt.
- Video-Export.
- Touren (Rad, Wandern) in 3D. Der Kern soll das nicht verbauen, gebaut wird es nicht.

## Anti-Ziele

- Eine zweite Render-Engine oder ein eigener Gelände-Renderer neben MapLibre.
- Zwei getrennte Fassungen des Kerns für Base und Sky, die auseinanderlaufen.
- Ein Replay, das die Karte verändert zurücklässt oder im Hintergrund weiterzeichnet.
- Eine Kamera, die dem Nutzer beim Verfolgen die Gesten wegnimmt (im Versuch hakte
  vermutlich das Zoomen, weil die Kamera in jedem Bild hart gesetzt wurde).

## Rahmen

- Base: Tauri, Oberfläche in TypeScript mit Vite, MapLibre GL JS 6.18 (ES-Module).
- Sky: Tauri auf dem iPhone, Oberfläche in schlichtem JavaScript ohne Build-Schritt,
  MapLibre GL JS 5.24 als eine Datei in `apps/sky/ui/vendor/`. Sky wird auf dem Mac gebaut;
  Arbeit dort läuft wie bisher über ein Übergabe-Dokument.
- Zielgerät von Sky: iPhone 13 Pro Max.
- Höhenmodell: Quelle `dem` der Kartenstile (Terrarium, bis Zoom 13), nur in installierten,
  nicht ausgeblendeten Regionen mit Höhendaten.
- Die Flugdaten in Base liegen schon vollständig vor: `FlightDetail.profile` enthält jeden
  Punkt der Aufzeichnung mit Zeit, Ort und Höhe (`ele` kann fehlen).
- In Sky liefert `flight_track` heute nur Ort und Höhe, keine Zeit.

## Ansätze

1. **Fertige 3D-Engine (Godot, CesiumJS).** Bringt eine zweite Engine und eine eigene
   Aufbereitung des Geländes mit, obwohl die Karte beides schon kann. Viel Ballast für die
   Aufgabe.
2. **Eigener Renderer in Rust mit wgpu.** Potenziell am schlanksten, aber Kachel-Nachladen,
   Detailstufen und Kartentextur wären neu zu bauen: Monate, und in zwei Tauri-Apps
   zusätzlich einzubetten.
3. **MapLibre-Gelände plus eigene kleine WebGL-Ebene (gewählt).** MapLibre baut aus `dem`
   das Gelände mit der Karte als Textur. Neu sind nur die Linie in der Luft, das Zeichen
   des Schirms und die Abspiel-Steuerung. Derselbe Code läuft in beiden Apps. Grenzen: kein
   Luftbild, das Geländenetz ist gröber als die Höhendaten.

Der Nutzer hat sich für 3 entschieden und den Detailgrad am Versuch bestätigt.

## Entwurf

### Aufteilung

- **Kern (gemeinsam):** eine JavaScript-Datei als ES-Modul ohne Abhängigkeiten außer dem,
  was ihr übergeben wird (die Karte und `MercatorCoordinate` von MapLibre). Sie enthält
  - die Rechnung: Punkte aufbereiten, Stelle zu einer Zeit, Steigen, Geschwindigkeit,
    Farben, Dreiecke der Linie (ohne Karte prüfbar);
  - die WebGL-Ebene (MapLibre-`CustomLayerInterface`, `renderingMode: "3d"`);
  - die Steuerung: Gelände an/aus, Abspielen, Kamera-Arten, Aufräumen. Sie meldet den
    Zustand (Zeit, Werte, läuft/steht) über einen Rückruf und hat selbst keine Knöpfe.
- **Je App:** Knöpfe, Leiste, Einbau in die Flugansicht, Daten holen.

Es gibt genau eine Quelle des Kerns. Base bindet sie über Vite ein. Sky hat keinen
Build-Schritt und braucht die Datei unter `apps/sky/ui/`; wie sie dorthin kommt, entscheidet
der Bauende, aber ein Test muss fehlschlagen, wenn Sky eine andere Fassung hat als die
Quelle (so wie Sky heute eine Kopie des Topo-Stils führt).

Der Kern nutzt nur, was MapLibre 5.24 und 6.18 beide haben. Für 6.18 ist das am Versuch
gezeigt (`setTerrain`, `setSky`, `setCenterClampedToGround`, `elevation` in `jumpTo`,
`defaultProjectionData.mainMatrix` in `render`). Für 5.24 ist es anzunehmen, aber nicht
geprüft: Das ist der erste Schritt der Sky-Etappe. Fehlt dort etwas, wird Sky auf eine
neuere Fassung gehoben oder der Kern weicht aus; den Kern zu verzweigen ist der letzte Ausweg.

### Daten

Der Kern bekommt je Punkt: Zeit, Länge, Breite, Höhe und die Höhe des Bodens darunter
(kann fehlen).

- **Zeitraum:** Das Replay umfasst genau die Punkte, die das Höhenprofil des Flugs zeigt
  (in Base `FlightDetail.profile`). So entsprechen sich Zeitschieber, Marke im Profil und
  Klick ins Profil eins zu eins, und Start und Landung sind dabei.
- Fehlt bei einem Punkt die Höhe, gilt die letzte bekannte. Ein Flug ganz ohne Höhen hat
  kein Replay.
- Die Bodenhöhe kommt aus dem Höhenmodell der App (in Base `core-maps`, in Sky dieselbe
  Quelle, die `Terrain` für die Lufträume speist), einmal je Flug gerechnet, nicht je Bild.
- **Höhenabgleich:** GPS- und vor allem Druckhöhe können gegenüber dem Höhenmodell um
  Dutzende Meter versetzt sein. Dann schwebt oder schleift die ganze Linie, und „Höhe über
  Grund“ wäre gerade bei Start, Landung und tiefen Passagen falsch. Deshalb wird die Linie
  für das Bild an den Boden angeglichen: Steht der Flug am ersten und am letzten Punkt am
  Boden (erkannter Start bzw. Landung, Bodenhöhe bekannt), ist der Versatz dort die
  Differenz zum Boden; dazwischen wird er linear über die Zeit gemischt. Ist nur ein Ende
  am Boden, gilt dessen Versatz für den ganzen Flug; ist keines am Boden oder wäre der
  Versatz größer als 150 m, wird nichts angeglichen. „Höhe“ in der Anzeige bleibt der
  aufgezeichnete Wert wie im Flugbuch; „Höhe über Grund“ und das Bild nutzen den
  angeglichenen. Die Anzeige sagt, wenn angeglichen wurde („Höhe über Grund ca.“).
- Läge ein Punkt danach noch unter dem Boden, wird er auf knapp über den Boden gehoben,
  damit die Linie nicht im Berg verschwindet. „Höhe über Grund“ zeigt dann 0 m.
- **Teilweise ohne Höhendaten:** Das Replay ist möglich, sobald unter mindestens einem
  Punkt des Flugs Bodenhöhe bekannt ist. Wo sie fehlt (Region ausgeblendet, ohne
  Höhenmodell, außerhalb), ist die Karte dort flach, „Höhe über Grund“ zeigt „–“, und das
  Lot reicht bis zur Kartenebene.
- **Lücken:** Liegen zwischen zwei Punkten mehr als 30 s, wird das Stück als dünne, blasse
  gerade Linie ohne Steigfarbe gezeichnet; das Abspielen läuft linear hindurch.
- Steigen: Höhenänderung über ein Fenster von einigen Sekunden (Vorschlag 4 s). Farbe der
  Linie: Sinken blau, um null hell/neutral, Steigen rot, begrenzt bei etwa ±3 m/s. Die
  genauen Farben wählt der Bauende; sie müssen auf Flugkarte und Topo-Karte lesbar sein.
- Sky braucht einen neuen Befehl (oder ein erweitertes `flight_track`), der die Punkte mit
  Zeit und Bodenhöhe liefert.

### Bild

- Gelände: eigene `raster-dem`-Quelle mit denselben Kacheln wie `dem` (MapLibre rät, für
  Gelände und Schummerung getrennte Quellen zu nehmen), Überhöhung 1. Dazu ein schlichter
  Himmel mit Dunst am Horizont.
- Linie: Band fester Breite in Bildpunkten, Positionen relativ zum ersten Punkt (sonst
  zittert sie wegen der 32-Bit-Zahlen um Meter). Der kommende Teil blass und einfarbig.
- Schirm: rundes, gut sichtbares Zeichen; Lot bis zum Boden.
- Das Gelände verdeckt Linie, Zeichen und Lot, wo es davor liegt.
- Die flache Linie des Flugs auf der Karte bleibt und wirkt als Schatten am Boden.
- Wechselt der Kartenstil, während das Replay offen ist, bleibt es offen (Gelände und
  Ebene werden neu eingehängt).

### Abspielen

- Tempo: 1×, 5×, 10×, 30×, 60×, 120×; Vorgabe 10×. Am Ende hält es an; erneutes Starten
  beginnt vorn.
- Der Zeitschieber springt an jede Stelle, auch während es läuft.
- Zwischen zwei Punkten wird linear gemischt.

### Kamera

- Beim Öffnen: „Verfolgen“, deutlich gekippt (etwa 70°), nah genug, dass Schirm und
  Gelände zu sehen sind. Höchste Neigung im Replay 85°.
- **Verfolgen:** Die Bildmitte ist der Schirm in seiner Höhe. Drehen, Kippen und Zoomen
  des Nutzers wirken um diesen Punkt und laufen weich weiter, auch beim Abspielen. Wie das
  ohne Abbrechen der Gesten geht, klärt der Bauende (Kandidat: `transformCameraUpdate` von
  MapLibre); es wird mit echten Eingaben geprüft. Verschieben schaltet auf „Frei“.
- **Frei:** Die Kamera gehört ganz dem Nutzer.
- Der Wechsel zurück auf „Verfolgen“ holt den Schirm in die Mitte und behält Richtung,
  Neigung und Zoom.

### Base

- Knopf „3D-Replay“ im Bereich unter der Karte, bei einem Flug mit Höhen, unter dem
  wenigstens an einem Punkt Bodenhöhe bekannt ist (siehe „Daten“). Sonst ist der Knopf grau
  und nennt den Grund.
- Die Abspielleiste liegt über der Karte am unteren Rand: Start/Pause, Tempo, Zeitschieber,
  Kamera-Art, Werte, Schließen.
- Das Höhenprofil unter der Karte zeigt die aktuelle Stelle als Marke; ein Klick ins Profil
  springt dorthin.
- Das Replay endet beim Schließen, bei einem anderen Flug und beim Verlassen von „Touren“.
- Bedienung mit Tastatur: Leertaste Start/Pause, Pfeiltasten springen, `Escape` schließt.

### Sky

- In der Ansicht eines gespeicherten Flugs auf der Karte (Leiste `saved-flight`) ein Knopf
  „3D“.
- Abspielleiste für den Daumen im Hochformat: Start/Pause, Tempo, Zeitschieber, Kamera-Art,
  die Werte in einer Zeile, Schließen.
- Gesten: ein Finger verschiebt (schaltet auf „Frei“), zwei Finger drehen, kippen, zoomen.
- Das Replay ist nur für gespeicherte Flüge da, nie während einer laufenden Aufzeichnung
  über der Live-Karte. Ob es bei laufender Aufzeichnung gesperrt wird oder gar nicht
  erreichbar ist, entscheidet der Bauende nach dem, was Sky heute mit `saved-flight` tut.
- Geht Sky in den Hintergrund, hält das Replay an.

### Sparsamkeit und Tempo

- Gezeichnet wird nur, wenn sich etwas ändert: beim Abspielen einmal je Bild des
  Bildschirms, im Stand gar nicht.
- Die Linie liegt einmal in einem Puffer; je Bild ändern sich nur ein paar Werte.
- Ziel in Sky: flüssig auf dem iPhone 13 Pro Max (Richtwert 30 Bilder je Sekunde oder mehr
  bei einem Flug von zwei Stunden). Gemessen wird beim Gerätetest; reicht es nicht, sind
  eine geringere Auflösung des Bilds oder ein gröberes Gelände die ersten Stellschrauben.

## Prüfen

- Die Rechnung des Kerns mit Node-Tests (wie `apps/base/ui/tests/*.test.mjs`): Stelle zu
  einer Zeit, fehlende Höhen, Höhenabgleich (beide Enden, ein Ende, keines, zu großer
  Versatz), Punkte unter dem Boden, fehlende Bodenhöhe, Lücken, Steigen, Farben, Zahl der
  Dreiecke.
- Base: ein Selbsttest mit echten Mauseingaben (Regel des Projekts) über der Testregion
  `fixtures/regions/mini` mit `fixtures/flights-map/sylvenstein.igc`: öffnen, abspielen,
  beim Verfolgen drehen und mit dem Rad zoomen (Zoom ändert sich, Schirm bleibt in der
  Mitte), verschieben schaltet auf „Frei“, Zeitschieber, Profil-Klick, Schließen stellt die
  Karte wieder her. Dazu ein Bildmodus von `OUTDOOR_SNAPSHOT` für das Replay.
- Sky: Gerätetest durch den Nutzer mit einem echten Flug, mit einer Liste, was anzusehen
  ist (Gesten, Bildrate, Rückkehr zur Karte).

## Etappen

1. **Base:** Kern, Einbau in Base, Tests. Am Ende sieht der Nutzer es mit echten Flügen an.
2. **Sky:** Prüfung von MapLibre 5.24, Daten mit Zeit, Einbau, Gerätetest.

Jede Etappe ist ein eigener Plan und ein eigener Pull Request. Der Text zur Bedienung
kommt in `docs/BASE.md` und `docs/SKY.md`, nicht ins README.

## Dem Bauenden überlassen

- Wo der Kern im Repository liegt und wie Sky an seine Fassung kommt (mit dem Test oben).
- Woher Base die Bodenhöhen bekommt (im vorhandenen Flug-Detail oder als eigener Befehl).
- Farben, Breiten, Zeichen des Schirms, genaue Startkamera.
- Wie „Verfolgen“ technisch gelöst wird.

## Später

- **Wind:** Ein Windfeld über Gelände wäre eine Strömungsrechnung und ist nicht geplant.
  Machbar wäre ein Pfeil am Schirm mit dem Wind, den der Flug selbst verrät (Versatz beim
  Kreisen; Sky schätzt das im Flug schon). Eigener Entwurf, wenn gewünscht.
- Kamera „hinter dem Piloten“ in Flugrichtung.
- Touren in 3D.
