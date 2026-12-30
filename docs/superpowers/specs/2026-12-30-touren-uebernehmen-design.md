# Alte Touren übernehmen und ihre Fotos zeigen

Stand: 2026-12-30 · wartet auf die Freigabe des Nutzers

## Worum es geht

Der Nutzer hat über 400 aufgezeichnete Touren aus den Jahren vor ZeroGrid als GPX-Dateien, darunter alle
Radreisen. Sie sollen nach Base, und zu jeder Tour sollen die Fotos zu sehen sein, die währenddessen entstanden
sind. Die Fotos liegen in den Fotoordnern, die Base schon kennt. Das ist zugleich die Grundlage für den
Jahresrückblick, der einen eigenen Entwurf bekommt.

## Ziele

- Hunderte GPX-Dateien lassen sich auf einmal importieren, mit Fortschritt und ohne dass Base stehen bleibt.
- Dieselbe Aufzeichnung kommt nicht zweimal, auch wenn man die Dateien noch einmal importiert.
- Eine Tour zeigt im Reiter „Fotos“, im Filmstreifen, auf der Karte und groß auch die Fotos der Fotoordner, die
  auf ihr entstanden sind.
- Diese Fotos werden nur gezeigt. Nichts wird kopiert, abgeglichen oder in den Ordnern geändert.

## Nicht-Ziele

- Ein eigener Import für Komoot. Die Dateien werden einmal außerhalb von Base vorbereitet (siehe unten).
- Neue Sportarten. Rennrad ist „Fahrrad“.
- Fotos der Ordner in Fotobüchern aus Touren; das gehört zum Entwurf des Jahresrückblicks.
- Ein Foto von Hand aus einer Tour nehmen oder einer zuordnen.
- Touren ohne Track aus Fotos erkennen; ebenfalls Jahresrückblick.

## Was auf keinen Fall passieren darf

- Der Import überschreibt oder ändert eine Tour, die schon da ist.
- „Löschen“ in der großen Ansicht trifft ein Foto eines Fotoordners.
- Familienfotos von zu Hause stehen in einer Tour, nur weil sie zur selben Zeit entstanden sind, obwohl ihr Ort
  bekannt und ein anderer ist.
- Ein Log nennt Namen, Orte, Zeiten oder Pfade.

## Wege, die zur Wahl standen

**Fotos zur Tour** (vom Nutzer gewählt: zeigen)
- *Nur zeigen:* Base rechnet beim Öffnen der Tour aus, welche dazugehören. Nichts liegt doppelt. Ist die Platte
  mit dem Ordner nicht angeschlossen, fehlen die Bilder.
- *In die Tour kopieren:* wie „Foto hinzufügen“. Tausende Fotos gingen mit dem Abgleich auf Server und iPhone.

**Dieselbe Aufzeichnung erkennen** (Festlegung von Claude)
- *An ihren Punkten:* Die Kennung der Tour entsteht aus Zeit und Ort aller Punkte. Gilt für jede GPX-Datei, gleich
  woher, und braucht kein neues Feld in der Datenbank.
- *An der Nummer von Komoot:* nur für eine Quelle, und ein neues Feld in allen Apps.

**Sportart und Namen** (Festlegung von Claude)
- *Dateien einmal vorbereiten:* ein kleines Skript, das danach niemand mehr braucht.
- *In Base:* Base müsste die Liste eines fremden Werkzeugs lesen können.

## Import

- Eine Aufzeichnung mit Zeiten bekommt ihre Kennung aus den Punkten. Name und Sportart zählen nicht mit: Wer eine
  Tour in Base umbenennt und die Datei noch einmal importiert, behält seine Tour, wie sie ist.
- Schon da: nichts geschieht, sie wird am Ende gezählt („429 Touren importiert · 3 waren schon da“).
- In Base gelöscht: Base fragt am Ende **einmal** für alle („5 dieser Touren wurden in Base gelöscht. Wieder anlegen?“).
- Mit einem Konto gehört auch das Konto zur Kennung. Zwei Konten können so dieselbe Datei importieren, auch auf einem
  Rechner, und jedes hat seine eigene Tour.
- Kennt der Abgleich dieselbe Tour von einem anderen Gerät, gilt deren Stand: Name, Sportart und auch, dass sie gelöscht
  wurde. Als Zeit der Änderung zählt beim Import deshalb das Ende der Tour, nicht der Augenblick des Imports.
- GPX-Dateien ohne Zeiten verhalten sich wie bisher.
- Touren, die anders nach Base kamen (etwa in Trail aufgezeichnet, gleich ob als Paket oder über den Abgleich) oder vor
  dieser Version aus GPX importiert wurden, erkennt Base nicht wieder. Ihre GPX-Datei wird eine zweite Tour.
- Ab 10 Dateien steht der Fortschritt in der Meldungszeile („Importiert 120 von 429 …“). Eine Datei mit Fehler hält
  die anderen nicht auf, wie bisher.

## Welche Fotos zu einer Tour gehören

Es zählen die Fotos der Fotoordner mit Datum und Uhrzeit. Ein Foto, von dem nur der Tag bekannt ist (WhatsApp),
gehört nie dazu. Die Uhrzeit eines Fotos ist die der Kamera; die der Tour rechnet Base in die Zeitzone dieses
Rechners um.

- **Ort bekannt:** höchstens 1 km neben der Strecke und höchstens 90 Minuten vor dem Beginn oder nach dem Ende. Die
  90 Minuten decken auch Länder ab, in denen die Uhr eine Stunde anders geht.
- **Ort unbekannt:** höchstens 15 Minuten vor dem Beginn oder nach dem Ende. Auf der Karte steht es dort, wo die
  Tour zu dieser Zeit war.
- Ein Foto, das schon zu einer Tour gehört (gleicher Inhalt), erscheint nicht noch einmal.
- Passt ein Foto zu zwei Touren, zeigen es beide.
- Das gilt auch für Flüge mit Aufzeichnung. Ein Foto, das an einem Flug hängt, erscheint nicht noch einmal bei der
  Wanderung davor.
- Ruht eine Aufzeichnung länger als 24 Stunden, gehören die Fotos aus dieser Zeit nicht dazu.

Ein fremdes Foto ohne Ort kann so in eine Tour geraten. Das ist hingenommen; bei Handyfotos ist der Ort meist da.

## In Base

- Die Fotos stehen nach der Zeit zwischen denen der Tour. Ein kleines Ordner-Zeichen auf der Kachel und der Satz
  „Aus einem Fotoordner“ in der großen Ansicht sagen, woher sie sind.
- „Fotos (n)“ zählt sie mit.
- Groß: „Löschen“ und „Senden“ gibt es für sie nicht. Namen und Gesichter erscheinen wie bei anderen Fotos.
- Die Suche im Reiter findet auch sie, soweit sie eingeordnet sind.
- Ist die Datei nicht erreichbar, steht in der großen Ansicht „Datei fehlt“. Die Kachel zeigt weiter das kleine Bild,
  das Base sich gemerkt hat, wie unter „Fotos“; ohne ein solches steht „Datei fehlt“ auch dort.
- Wer ein Foto aus der Tour löscht, das auch in einem Fotoordner liegt, sieht danach das aus dem Ordner.
- Sie kommen, sobald sie gefunden sind; die Tour selbst wartet nicht darauf. Wird ein Fotoordner neu gelesen, zieht
  die offene Tour nach.
- Nur die offene Tour zeigt sie auf der Karte, angehakte nicht.

## Die einmalige Vorbereitung

Ein Skript außerhalb des Repos schreibt aus den geladenen Dateien neue; die geladenen bleiben, wie sie sind.

- Sportart als `<type>`: Rennrad und Fahrrad → `bike`, Mountainbike → `mtb`, Wandern und Bergsteigen → `hike`,
  Skitour → `skitour`, Skaten → `longboard`, Laufen und Skifahren → `other`.
- Der Zusatz „(Completed)“ fällt weg.
- Eine Lücke von mindestens 12 Stunden trennt eine Aufzeichnung in zwei Touren; der zweite Name endet auf „(2)“.
  Einzelne wurden pausiert und Tage später fortgesetzt.
- Teile unter 1 km an einer solchen Lücke fallen weg, ebenso Aufzeichnungen mit weniger als 30 Punkten.

## Prüfen

- Tests im Kern für Kennung, Regeln der Zuordnung und ihre Grenzen; Selbsttest im Fenster mit echten Mausklicks.
- Probe mit den vorbereiteten Dateien in einem leeren Base und mit einem Testserver: Dauer, Zahl, Summen je Jahr,
  zweiter Import ohne neue Touren, Größe des Abgleichs.
- Vor dem echten Import sichert der Nutzer seinen Datenordner.
