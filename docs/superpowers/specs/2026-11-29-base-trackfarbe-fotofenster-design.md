# Base: gut sichtbarer Track und anpassbares Fotofenster

Stand 2026-11-29, im Brainstorming mit dem Nutzer entworfen. Kleine Änderung am Bereich
„Touren“ (`2026-11-28-base-ui-touren-design.md`). Sie ersetzt dort die Regel, dass jede
sichtbare Tour ihre eigene Farbe hat, und die feste Breite der großen Fotoansicht.

Ohne Kennzeichnung sind Einzelheiten Vorschläge von Claude, „(Nutzer)“ kennzeichnet Wünsche und
Entscheidungen des Nutzers.

## Absicht

- **Track:** Die neueste Tour ist immer pinkrot (`#d6336c`). Auf der Offline-Topokarte im
  Sommerstil ist sie deshalb schwer zu sehen, wenn sie auf einem roten Wanderweg verläuft
  (Nutzer). Auch andere Tourfarben liegen nah an Farben der Karte.
- **Fotofenster:** Es ist fest 46 % der Karte breit und fast so hoch wie sie. Auf einem
  32-Zoll-Bildschirm und mit maximiertem Base ist oft mehr Karte und weniger Bild besser
  (Nutzer).

## Ziele

**Track**
- Die ausgewählte Tour ist immer violett, andere angehakte Touren haben andere Farben
  (Nutzer). Trail zeichnet Tracks auch violett.
- Alle Touren haben einen weißen Rand (Nutzer), die angehakten einen schmaleren als die
  ausgewählte. Die ausgewählte Tour liegt über den anderen.
- Eine Tour bekommt beim Anhaken die erste freie Farbe und behält sie, bis das Häkchen
  entfernt oder die Tour gelöscht wird. Sind alle vergeben, kommt die am seltensten benutzte
  (bei Gleichstand die erste). Solange die Tour ausgewählt ist, ist sie violett, danach hat sie
  wieder ihre Farbe. Violett gehört nicht zu diesen Farben. Wie bisher gelten Häkchen und damit
  auch die Farben nur bis zum Beenden von Base.
- Das Häkchen in der Liste hat die Farbe der Tour.
- Die Legende zeigt dasselbe Violett wie die Karte; Karte und Legende nehmen es aus derselben
  Konstante.

**Fotofenster**
- Es bleibt oben rechts. Breite und Höhe ändert man mit Griffen am linken und am unteren Rand,
  beides zugleich an der Ecke unten links (Nutzer: Griffe, frei einstellbar).
- Base merkt sich die Größe in Pixeln (Nutzer), auch nach einem Neustart. Ein Doppelklick auf
  die Ecke stellt die Standardgröße von heute wieder her und vergisst die eigene.
- **Grenzen:** mindestens 280 × 240 px, unten endet es über dem Filmstreifen, links bleiben
  mindestens 200 px Karte frei. Ist das Base-Fenster dafür zu klein, darf das Fotofenster
  kleiner als das Mindestmaß werden, aber nicht über die Karte hinausragen.
- In einem kleineren Base-Fenster wird es nur vorübergehend kleiner. Die gemerkte Größe bleibt
  und gilt wieder, sobald Platz ist.
- Das Foto passt sich beim Ziehen mit an und bleibt ganz zu sehen. Die Karte bewegt sich dabei
  nicht. Gespeichert wird beim Loslassen.
- Beim Öffnen und Blättern kommt der Ort des Fotos in die Mitte der größeren freien Fläche:
  links neben dem Fenster oder unter ihm, jeweils über dem Filmstreifen. In der Standardgröße
  ist das wie heute die linke.

## Nicht-Ziele

- Mehrere Fotos gleichzeitig: eigenes Vorhaben mit eigener Planung (dem Nutzer weniger wichtig).
- Das Fotofenster verschieben oder die Griffe mit der Tastatur bedienen.
- Das Vorschaufenster an den Pins ändern.
- Farben der geplanten Route und der laufenden Aufzeichnung, feste oder wählbare Farben je Tour,
  Änderungen an den Kartenstilen, an Trail oder an Sky.

## Was nicht passieren darf

- Eine Tour ist auf einem Weg wieder schwer zu sehen.
- Das Fenster wird so klein oder so groß, dass man seine Griffe nicht mehr erreicht.
- Ziehen am Griff verschiebt die Karte oder löst einen Klick auf einen Pin aus.
- Notiz- und Foto-Pins sind schlechter zu sehen oder anzuklicken als vorher.

## Rahmen

- Nur Oberfläche: `tours.ts`, `map.ts`, `legend.ts`, `photos.ts`, `index.html`, `style.css` und
  bei Bedarf `i18n/de.ts`, dazu Selbsttests (`diagnostics.ts`) und README. Kein Rust, keine
  Datenbankänderung, keine neue Abhängigkeit.
- Die Größe steht wie der zuletzt gewählte Bereich in `localStorage`, Schlüssel
  `zerogrid.base.photo-size`. Ungültige Werte zählen als Standardgröße.
- Der Rand liegt unter den Farblinien aller Touren, damit kein Rand die Farbe einer anderen Tour
  verdeckt. Er gehört zum Bereich „Touren“, wird mit ihm aus- und eingeblendet und ist nach
  einem Wechsel des Kartenstils wieder da. Pins, hervorgehobener Abschnitt, geplante Route und
  Aufzeichnung bleiben darüber.

## Ansätze

**Track**
- **Gewählt (Nutzer): Violett mit weißem Rand.** Der Rand trennt Track und Weg auch bei
  ähnlichen Farben, verdeckt aber etwas mehr Karte.
- Nur andere Farben: verdeckt weniger, aber auf der Topo- und der Winterkarte sind fast alle
  Farbbereiche belegt. Das Problem käme an anderer Stelle wieder.

**Bedeutung der Farben**
- **Gewählt (Nutzer): die ausgewählte Tour ist immer violett.** Man erkennt sie sofort. Beim
  Wechsel der Auswahl ändern sich dafür Farben.
- Jede Tour behält immer ihre Farbe: hilft beim Vergleichen, aber die Auswahl fällt nicht durch
  ihre Farbe auf, und Farben wiederholen sich.

**Fotofenster**
- **Gewählt (Nutzer): eigene Griffe und eine gemerkte Größe in Pixeln.** Frei einstellbar; das
  Fenster wächst auf einem größeren Bildschirm nicht mit.
- Knopf für klein, mittel und groß: einfacher, aber nur drei feste Größen.
- Ausgeschieden: das eingebaute `resize` aus CSS. Sein Griff sitzt unten rechts, das Fenster
  hängt aber oben rechts fest.

## Prüfung

- Selbsttests, die vor der Änderung fehlschlagen. Für den Track: Farben beim Auswählen, An- und
  Abhaken, Violett nur für die Auswahl, Reihenfolge der Linien und Ränder, Ausblenden,
  Stilwechsel, Legende.
  Für das Fenster: Ziehen an allen drei Griffen mit echten Mausereignissen (die Karte bleibt
  stehen), Grenzen, gemerkte Größe nach dem Neuladen, ungültiger Wert, kleineres Base-Fenster
  und zurück, Doppelklick, Ort des Fotos bei schmalem und bei breitem, niedrigem Fenster.
- Alle Tests laufen mit eigenem `OUTDOOR_DATA_DIR`, nie mit den echten Daten.
- **Farben:** Auf einer echten Offline-Karte im Topo- und Winterstil Bilder von Tracks machen,
  die auf Wanderwegen und anderen farbigen Linien verlaufen. Der Nutzer sieht sie vor dem Merge.
  Die Karte wird dafür nur gelesen.
- Der Nutzer prüft das Fotofenster selbst auf dem 32-Zoll-Bildschirm.

## Bleibt dem Bauenden

- Der genaue Violettton, die übrigen Farben (mindestens fünf, untereinander gut zu
  unterscheiden) und die Breiten von Linien und Rändern, ausgewählt nach den Bildern.
- Aussehen und Breite der Griffe; sie müssen leicht zu treffen sein und beim Überfahren den
  passenden Mauszeiger zeigen.
- Aufbau des Codes.
