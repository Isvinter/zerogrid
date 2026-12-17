# Trail: Verbesserungen aus der Praxis

Stand: 2026-12-16 · vom Nutzer freigegeben

## Worum es geht

Der Nutzer war mit Trail mehrfach draußen unterwegs und hat gesammelt, was dort gestört hat. Am
meisten: Er setzt dauernd versehentlich Wegpunkte, weil jeder Tipp auf die Karte einen setzt. Dazu
kommen Zeilen, die im Weg stehen, und Handgriffe, die fehlen oder versteckt sind. Seine Frau nutzt
Trail auch, fürs Rad in der Stadt und zum Wandern.

Reihenfolge (Wunsch des Nutzers): erst Gerätetest und Merge des Weckrufs (PR von
`feature/messages-wakeup`), dann diese Runde, dann Trail für Android. Gebaut wird schon
vorher, auf einem Branch, der auf dem des Weckrufs aufsetzt; gemergt wird in dieser Reihenfolge.

## Ziele

1. Ein Tipp auf die Karte ändert die Route nur, wenn man das Setzen eingeschaltet hat.
2. Ganz hochgezogen gehört das Blatt den Reitern, und beim Führen stehen dort die Führungsdaten.
3. Fotos lassen sich einzeln und als Auswahl aus gespeicherten Touren löschen.
4. Was man unterwegs braucht (Relief, Hangneigung, Tourname), ist ohne Umweg erreichbar.
5. Die Wegewahl je Sportart hat eigene Voreinstellungen.

## Nicht-Ziele

- Videos. Sie betreffen Kern, Abgleich, Base und Trail und werden ein eigenes Vorhaben (vom Nutzer
  ausdrücklich freigestellt).
- Voreinstellungen über das Konto abgleichen. Sie gelten je iPhone.
- Base und Sky. Nur gemeinsame Teile des Kerns dürfen sich ändern.
- Querformat, Relief in der hellen Karte, neue Regler für die Wegewahl.

## Was auf keinen Fall passieren darf

- Ein Tipp auf die Karte setzt bei ausgeschaltetem Schalter einen Wegpunkt.
- Eine geänderte Voreinstellung verändert eine gespeicherte oder gerade geplante Route.
- Eine geladene Route ohne eigene Werte zeigt oder bekommt die Voreinstellung statt der
  Standardwerte, mit denen sie berechnet wurde.
- Fotos verschwinden ohne Rückfrage, oder ihre Originale in der Mediathek werden gelöscht.
- Während einer Aufnahme ist „Stopp“ einer laufenden Sprachnotiz nicht erreichbar.

## Was gebaut wird

### 1. Wegpunkte setzen: Schalter statt Umschaltleiste

Die Leiste „Wegpunkte | Abschnitte“ unter dem Suchfeld entfällt. Das bisherige „Abschnitte“ ist der
Normalzustand: Ein Tipp auf eine Linie wählt ein Teilstück der Route oder einen Abschnitt eines
Tracks, ein Tipp auf einen Menschen mit Live-Standort öffnet seine Karte. Ein Tipp daneben hebt eine
Auswahl auf und tut sonst nichts.

Im Normalzustand ist damit auch das Bearbeiten in der Tour immer möglich: Sportart eines
Abschnitts, Notizen, „Bild einfügen“ und Löschen brauchen keinen Modus mehr.

Das Setzen schaltet ein runder Knopf am rechten Kartenrand ein, in der Spalte von Nachrichten,
Kamera und Standort, mit dem Zeichen `mappin.and.ellipse`. An ist er in der Akzentfarbe gefüllt.

- Aus nach jedem Start der App; an bleibt er, bis man ihn ausschaltet.
- Er ist dort sichtbar, wo heute die Umschaltleiste sichtbar ist.
- An setzt jeder Tipp einen Wegpunkt, wie heute „Wegpunkte“, auch auf einer Linie.
- Wählt man einen Abschnitt in der Liste einer Tour, schaltet er sich aus, wie heute der Modus.
- Wegpunkte verschieben geht nur, wenn er an ist. Das Menü eines Wegpunkts (Etappenende, „Ab hier
  führen“, Entfernen) öffnet ein Tipp auf ihn immer.
- Der Hinweis im Blatt ohne Route heißt aus „Halte den Finger auf die Karte oder schalte
  „Wegpunkte setzen“ ein.“ und an „Tippen auf die Karte setzt einen Wegpunkt.“

### 2. „Hier starten“

Die Karte eines Ortes (erster gesetzter Punkt, langes Drücken, Suchtreffer, Mensch) bietet bei
bekanntem Standort heute nur „Route hierher“ und „Hierher führen“. Dazu kommt „Hier starten“: Die
Route beginnt an diesem Ort.

- Beim ersten gesetzten Punkt steht der Wegpunkt schon; „Hier starten“ schließt nur die Karte, und
  man tippt weiter.
- Bei langem Drücken, Suchtreffer und Mensch beginnt eine neue Route dort, und „Wegpunkte setzen“
  geht an. Gibt es schon eine Route, heißt der Knopf „Neue Route ab hier“, wie heute ohne Standort.
  Er ersetzt die geplante Route ohne Rückfrage, wie „Route hierher“.
- Solange geführt wird, fehlt „Neue Route ab hier“: Ein Tipp würde die Führung beenden.
- Ohne Standort heißt das heutige „Route planen“ ebenfalls „Hier starten“ und tut dasselbe.

### 3. Ganz hochgezogenes Blatt

Auf der obersten Stufe entfallen die Zeile mit Werten oder Hinweis und die Zeile mit Sportart,
„Führen“, Rückgängig, Leeren und „Aufzeichnen“. Das gilt auch während einer Aufnahme und über einer
geöffneten Tour. Unten und halb bleibt alles wie heute.

Solange geführt wird, steht stattdessen oben im Blatt eine Führungsleiste: der nächste
Abbiegehinweis, Reststrecke und Restzeit bis Etappenende und Ziel, die restlichen Höhenmeter im
Aufstieg und die Hinweise abseits der Route, dazu das Beenden. Es sind dieselben Angaben wie auf
der Karte. „Position folgen“ entfällt dort, weil die Karte verdeckt ist.

Die restlichen Höhenmeter gibt es noch nicht. Der Kern rechnet sie aus dem Höhenprofil der Route ab
dem Fortschritt, nach denselben Regeln wie den Aufstieg der Planung, und gibt sie mit den
Führungsdaten heraus. Sie stehen dann auch in der Leiste auf der Karte: „Ziel: 7,30 km · ↑ 412 m ·
1:42 h“. Ohne Höhendaten fehlt die Angabe. Abseits der Route zählt der letzte Fortschritt.

Live-Leiste, Hinweis auf neue Nachrichten und die Zeile einer laufenden Sprachnotiz bleiben.

### 4. Halbes Blatt, Seite „Route“

- **Relief und Hangneigung:** Die Regler stehen oben auf der Seite, auch ohne Route. „Relief“ nur
  bei „Dunkel“, „Hangneigung“ nur bei „Winter“, wie heute in den Optionen. In den Optionen bleiben
  sie zusätzlich; beide Stellen zeigen denselben Wert. Damit man auch bei einer Aufnahme ohne Route
  an sie kommt, gibt es die Seite „Route“ neben „Unterwegs“ künftig immer. Über einer geöffneten
  Tour bleibt es bei den Reglern in den Optionen.
- **Wegewahl:** Die Regler für Belag, Steigungen, Straßen und Wanderschwierigkeit stehen in einer
  Zeile „Wegewahl“, die beim Öffnen des Blatts zugeklappt ist. Aufgeklappt wirken sie wie heute: auf
  das gewählte Teilstück, sonst auf das letzte und die nächsten. Weicht ein Wert von der
  Voreinstellung ab, steht „angepasst“ in der Zeile. Ohne Regler (Manuell) fehlt die Zeile.

### 5. Optionen

- „Kartendarstellung“ heißt „Darstellung“, in der Übersicht und als Titel der Seite.
- Neue Seite „Wegewahl“ unter „Diese App“: je Sportart mit Reglern ein Abschnitt mit denselben
  Reglern und „Zurücksetzen“ auf die Standardwerte des Kerns. Der Wert in der Übersicht ist
  „Standard“ oder „Angepasst: MTB, Wandern“.

Die Voreinstellung gilt, wenn die Planung eine Sportart neu annimmt: beim Wechsel der Sportart, bei
einer neuen Route und bei „Route hierher“. Dann schreibt Trail die abweichenden Werte in das
Teilstück, wie von Hand gestellte. Die Route trägt ihre Werte damit selbst und rechnet auf jedem
Gerät gleich. Alles, was es schon gibt, bleibt unverändert; eine gerade offene Planung nimmt
eine geänderte Voreinstellung erst beim nächsten Wechsel der Sportart oder mit einer neuen Route an.

### 6. Fotos löschen

In der geöffneten Tour steht bei den Fotos „Auswählen“, sobald die Tour mindestens ein Foto hat.
Dann wählt ein Tipp Fotos an und ab, über alle Abschnitte der Tour hinweg, mit Haken auf dem Bild.
Unten stehen „Fertig“ und „3 löschen“. Eine Rückfrage nennt die Zahl und sagt bei einer Tour mit
Konto: „Mit Konto werden sie auf allen Geräten gelöscht.“ Dazu steht dort: „Bilder in deiner
Mediathek werden nicht gelöscht.“ Ob es dort eine Kopie gibt, weiß Trail nicht und behauptet es auch
nicht.

- Auch Fotos, deren Datei nicht auf diesem iPhone ist, lassen sich anwählen.
- Ein einzelnes Foto löscht man außerdem in der Vollansicht, jetzt immer.
- Scheitert das Löschen bei einem Teil, sind die übrigen weg, und eine Meldung nennt die Zahl der
  nicht gelöschten.
- Die Auswahl endet mit „Fertig“, nach dem Löschen und beim Schließen der Tour.

### 7. Tourdaten zusammengefasst

Die Werte einer geöffneten Tour stehen so:

```
Aktivität                          Wandern
Start                    12.12.2026, 09:14
Distanz                            14,2 km
Gesamt / in Bewegung       5:10 h / 3:55 h
Aufstieg / Abstieg           812 m / 790 m
Ø / Höchsttempo        3,6 km/h / 7,9 km/h
Höchster Punkt                     1.734 m
```

Ø ist Distanz durch Zeit in Bewegung. Beide Tempi rechnet der Kern schon; sie kommen in die
Schnittstelle zu Trail. Fehlt ein Wert eines Paares, steht dort „–“; fehlen beide, entfällt die Zeile.

### 8. Name beim Speichern

Nach dem Beenden zeigt „Track speichern?“ ein Textfeld, gefüllt mit dem heutigen Vorschlag
(„2026-12-12 09:14 Wandern“). „Speichern“ übernimmt den Namen ohne Leerzeichen am Rand. Ein leeres
Feld nimmt den Vorschlag. Gespeichert ist der Track schon vorher, wie heute. Scheitert das
Umbenennen, bleibt die Karte offen und sagt es. Die Tastatur darf Feld und Knöpfe nicht verdecken.

### 9. Packen

Der Reiter „Packen“ hat drei Zeilen mit Zahl: „Packlisten“, „Ausrüstung“ und „Module“.
„Packlisten“ öffnet eine Seite mit den Listen und ihrem Stand, wie sie heute im Reiter stehen. Eine
Liste öffnet sich von dort, und zurück geht es wieder zu den Packlisten. Der Hinweis für den Anfang
ohne Module bleibt im Reiter. „Packliste“ an einer Route öffnet die Liste weiter direkt.

## Wege, die zur Wahl standen

**Wegewahl im Blatt.** A: Voreinstellungen in den Optionen und eine zugeklappte Zeile im Blatt. B:
Regler nur noch in den Optionen; leerer, aber eine einzelne Route ließe sich in Trail nicht mehr
abweichend einstellen. Der Nutzer hat A gewählt.

**Wo die Voreinstellungen liegen** (meine Entscheidung). In den Einstellungen der App auf dem
iPhone, neben der zuletzt gewählten Sportart. Ein Abgleich über das Konto bräuchte eine neue Art von
Einträgen in Kern und Abgleich und lohnt erst, wenn jemand ihn vermisst.

**Aufteilung** (meine Entscheidung). Eine Runde mit einem Branch, einer Übergabe an den Mac und
einem Gerätetest. Jeder Punkt für sich bräuchte sonst einen eigenen Mac-Bau. Alles auf einmal mit
Videos würde die Runde dagegen um ein Vielfaches vergrößern.

## Rahmen

- Branch auf dem Stand des Weckrufs; nach dessen Merge `main` hereinholen, dann PR wie üblich.
- Swift lässt sich auf dem Linux-Rechner nur auf Syntax prüfen. Gebaut und getestet wird auf dem
  Mac; die Übergabe nennt `apps/trail/scripts/build-core.sh` zuerst, weil sich der Kern ändert.
- Datenbank, Abgleich und Server ändern sich nicht. Der Server muss nicht neu ausgerollt werden.
- Viele UI-Tests setzen Wegpunkte durch Tippen oder nutzen `mode-waypoints` und `mode-sections`. Sie
  müssen den neuen Schalter bedienen.
- Beim Start ist der Normalzustand gleich voll wirksam: Abschnittsgrenzen sichtbar, Linien wählbar.
  Heute entsteht das erst durch den Wechsel des Modus.

## Entscheidungen von mir, bitte beim Lesen prüfen

- Der Schalter ist ein runder Knopf am Kartenrand und nach jedem Start aus.
- Wegpunkte lassen sich nur bei eingeschaltetem Schalter verschieben.
- „Hier starten“ gibt es auch bei langem Drücken und Suchtreffern, und es schaltet das Setzen ein.
- Während einer Aufnahme ohne Führung zeigt das ganz hochgezogene Blatt keine Aufnahmewerte.
- „Neue Route ab hier“ fragt nicht nach und fehlt beim Führen.
- Die Seite „Route“ gibt es auf dem halben Blatt auch bei einer Aufnahme ohne Route.
- Die restlichen Höhenmeter beim Führen sind neu und stehen auch auf der Karte.

## Dem Bauenden überlassen

Reihenfolge der Aufgaben, Zuschnitt der Ansichten, Namen im Code, Abstände und Zeichen innerhalb der
vorhandenen Gestaltung.

## Fertig, wenn

- Rust-Tests des Kerns grün, mit neuen für restliche Höhenmeter und Tempi.
- Unit- und UI-Tests von Trail auf dem Mac grün.
- Der Nutzer die Prüfliste auf dem iPhone durchgegangen ist, darunter: zehnmal auf die Karte tippen
  setzt keinen Wegpunkt; drei Fotos löschen und auf dem zweiten Gerät nachsehen; mit Führung das
  Blatt ganz hochziehen.
