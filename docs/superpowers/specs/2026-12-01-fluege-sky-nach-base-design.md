# Flugbuch in Base und Flüge aus Sky senden

Stand 2026-12-01, im Brainstorming mit dem Nutzer entworfen. Vorhaben 2 aus
`2026-11-30-touren-trail-nach-base-design.md`. Baut auf der dort beschriebenen Übertragung,
dem Bereich „Touren“ (`2026-11-28-base-ui-touren-design.md`) und der Start-/Landeerkennung
von Sky (`2026-11-26-start-landeerkennung-design.md`) auf.

„(Nutzer)“ kennzeichnet Wünsche und Entscheidungen des Nutzers, „(zugestimmt)“ Vorschläge von
Claude, denen er zugestimmt oder nicht widersprochen hat. Alles andere sind Vorschläge von
Claude, die er mit diesem Dokument zum ersten Mal sieht.

## Absicht

Base wird in erster Linie das **Flugbuch** des Nutzers. Er fliegt noch nicht lange (6 Alleinflüge)
und kann noch nicht sagen, wie er Flüge auswerten will. Jetzt reichen die typischen Flugdaten
und der Track auf der Karte, weitere Funktionen kommen später (Nutzer). Deshalb bleiben alle
Originaldateien erhalten: Spätere Auswertungen sollen auch ältere Flüge nutzen können.

Danach folgen die Flugkarte mit Lufträumen in Base und dann der Map-Builder (Nutzer).

## Ziele

**Flüge im Bereich „Touren“**
- Flüge und Touren stehen in **einer Liste**. Sie lässt sich nach Tourart und Zeitraum filtern,
  es zählt der Beginn (Nutzer).
- Ein Flug kommt auf drei Wegen nach Base: als **IGC-Datei** (z. B. aus Gaggle oder vom
  Flymaster), **aus Sky** übers Heimnetz oder **von Hand ohne Track** (Nutzer).
- Die originale IGC-Datei wird unverändert aufgehoben (Nutzer) und lässt sich wieder speichern.

**Flugbuch**
- Felder je Flug: Pilot, Datum, Schirm, Startart, Flugdauer, Start- und Landeplatz, dazu
  Notizen (zugestimmt). Alles lässt sich ändern.
- Gesamtzahl und gesamte Flugzeit. Ein **Startwert** für Schulungsflüge (Anzahl, auf Wunsch
  Flugzeit) zählt mit und wird getrennt angezeigt (Nutzer).

**Flugdaten** (zugestimmt): Flugzeit, Start- und Landezeit, Höhe am Start und bei der Landung,
höchster Punkt, Höhenunterschied, geflogene Strecke, Luftlinie vom Start zur Landung,
Durchschnittsgeschwindigkeit, größtes Steigen und Sinken. Dazu kommt ein Höhenprofil.

**Derselbe Flug aus mehreren Geräten** (Nutzer): Er zählt **einmal** und hat mehrere
Aufzeichnungen. Alle Originale bleiben, der Nutzer wählt, welche für Karte und Flugdaten gilt.

**Senden aus Sky** (zugestimmt): per Knopf, einzeln oder alle neuen auf einmal. Die Flüge bleiben
auf dem iPhone.

## Nicht-Ziele

- Auswertung von Thermik, Gleitzahl oder Wind. Auch die Gleitzahl- und Windberechnung in Sky
  bleibt, wie sie ist.
- Lufträume und Flugkarte (nächstes Vorhaben).
- Flüge aus GPX oder KML (zugestimmt): IGC ließ sich beim Nutzer auch mit dem
  Gratis-Account aus Gaggle exportieren. GPX für Touren bleibt.
- Ein fertiger Nachweis zum Drucken (zugestimmt, später) und Hochladen zu DHV-XC oder XContest.
- Ein Exportknopf in Sky (zugestimmt). Die Dateien-App reicht.
- Eine Aufzeichnung in mehrere Flüge teilen. Start- und Landeplätze automatisch benennen.
- Automatisch senden, Änderungen von Base zurück nach Sky, Verschlüsselung und Zugriff aus dem
  Internet. Hier gelten die Entscheidungen aus dem Entwurf für Trail → Base.
- Gleitschirmflüge in Trail. Trail zeigt die Art „Flug“ nicht zur Auswahl an.

## Was nicht passieren darf

- Eine Originaldatei wird verändert oder geht verloren, solange ihr Flug nicht gelöscht ist.
- Ein Flug zählt doppelt, ohne dass Base nachgefragt hat, oder zwei Flüge werden ohne Antwort
  des Nutzers zusammengelegt.
- Sky zeigt „gesendet“, obwohl Base die Datei nicht sicher gespeichert hat.
- Senden stört Vario, Warnungen oder Aufzeichnung, oder eine noch nicht fertige Datei wird gesendet.
- Eigene Eingaben (Felder, korrigierte Zeiten, Notizen) gehen durch erneutes Importieren oder
  Senden oder durch die Wahl einer anderen Aufzeichnung verloren.
- Senden und Import von Touren aus Trail gehen nicht mehr, auch nicht mit der Trail-Version, die
  jetzt auf dem iPhone ist.
- Echte Flüge, Orte oder Namen landen im öffentlichen Repository.

## Was wir wissen

**Pflichtangaben.** Der [DHV](https://www.dhv.de/fliegen/rechtsgrundlagen/) (gelesen am
1.12.2026) nennt für den Nachweis der fliegerischen Übung: Name, Datum, Muster des Geräts,
Startart, Flugdauer, Start- und Landeplatz. Verlangt werden 10 Flüge in 24 Monaten. Das geht
schriftlich oder digital, empfohlen wird eine Form, die sich auch als Ausdruck oder Screenshot
zeigen lässt. Flüge während der Ausbildung zählen dort mit. Die Felder oben decken diese Liste ab.
[§ 120 LuftPersV](https://www.gesetze-im-internet.de/luftpersv/__120.html) nennt für Flugbücher
allgemein außerdem die Art des Fluges, Start- und Landezeit in UTC und die Gesamtflugzeit,
erlaubt für Luftsportgeräte aber Ausnahmen. Ob davon etwas zusätzlich gilt, ist **nicht geklärt**.
Deshalb speichert Base Zeitpunkte in UTC und verspricht nirgends, ein amtlicher Nachweis zu sein.
Der Startwert enthält keine Daten einzelner Flüge. Aus ihm lässt sich also **nicht** ablesen, wie
viele Flüge in die letzten 24 Monate fallen.

**Echte Dateien.** Je eine wurde geprüft, sie liegen außerhalb des Repositorys:
- **Gaggle (iOS):** etwa ein GPS-Punkt pro Sekunde, alle gültig. Die Druckhöhe ist überall 0, die
  GPS-Höhe brauchbar. Pilot und Schirm stehen im Dateikopf. Die Datei dauert 767 s. Skys Erkennung
  setzt den Start (ohne Gelände) auf etwa 107 s. Am Ende stehen rund 25 s Ruhe. Das reicht ihr
  nicht, um eine Landung zu erkennen (30 s mit Gelände, 60 s ohne).
- **Sky, Flug vom 29.11.2026:** ein Punkt pro Sekunde, Druck- und GPS-Höhe, Pilot und Schirm
  leer. Start und Landung passen auf etwa 10 s genau zum Log. Die Druckhöhe liegt im Mittel 76 m
  unter der GPS-Höhe. Beim Steigen weichen die beiden über 10 s höchstens 1,1 m/s voneinander ab,
  über 20 s höchstens 0,4 m/s. Selbst das größte „Steigen“ ist in diesem Flug negativ.
- Der Flug vom 29.11. war nach Angabe des Nutzers wahrscheinlich untypisch (Pulverschnee und
  recht starker Wind am Start, später absichtlich schlechtere Gleitzahl). Er ist **kein Maßstab**
  für Schwellen. Eine Flymaster-Datei und zwei Aufzeichnungen desselben Flugs gibt es noch nicht.

`flight-core` liest beide Dateien und schreibt sie Byte für Byte gleich zurück. Es lehnt aber eine
ganze Datei ab, sobald eine einzige Zeile mit einem GPS-Punkt beschädigt ist.

## Rahmen

- Rechnen und Lesen gehört in den Rust-Kern. `flight-core` bleibt frei von Oberfläche, Dateien
  und Datenbank. `core-app` darf `flight-core` verwenden. Die Oberfläche von Base bleibt einfaches
  TypeScript ohne Framework.
- `core-storage` wird auch von Trail benutzt. Die neue Migration ergänzt nur. Danach kann die alte
  Version von Base die Datenbank nicht mehr öffnen. **Vor dem ersten Start mit echten Daten gibt
  es ein Backup** (zugestimmt), getestet wird nur in eigenen Datenordnern.
- Keine neuen Abhängigkeiten von außen, außer sie sind nötig und mit dem Nutzer abgesprochen. Was
  Trail nutzt, muss weiter für iOS und Android kompilieren (CI), was Sky nutzt, für iOS. Sky ist
  nicht in der CI, seine Prüfungen aus `apps/sky/CLAUDE.md` laufen von Hand.
- Texte auf Deutsch, in Base in `i18n/de.ts`. Code und Kommentare auf Englisch. Schlüssel stehen
  nie in Protokollen oder Fehlermeldungen.
- Tests benutzen nur erfundene Flüge an erfundenen Orten.

## Ansätze

**Senden aus Sky:**
- **Gewählt (Nutzer): Der Verbindungsteil wird eine eigene Crate (`core-transfer`).** Trail, Base
  und Sky nutzen denselben geprüften Code, Sky bekommt eine kleine eigene Ablaufsteuerung. Dafür
  wird Code verschoben, der in Trail schon läuft.
- Sky bindet ganz `core-app` ein: Dafür müsste kein Code umziehen. Sky bekäme aber eine Datenbank,
  und die Flüge lägen doppelt vor, oder der Ablauf müsste trotzdem umgebaut werden.

**Flüge in Base:**
- **Gewählt (Nutzer): Ein Flug ist eine Tour der Art „Flug“ mit Zusatzdaten.** Liste, Karte,
  Fotos, Notizen und Löschen lassen sich weitgehend weiterverwenden. Dafür muss jede Stelle
  geprüft werden, die einen Track erwartet, und Flüge brauchen eine eigene Berechnung.
- Getrennte Flüge: Im Code klarer getrennt. Fotos und Notizen hängen aber an Touren, und die
  gemeinsame Liste bräuchte zwei Quellen.

**Aussehen:** gewählt ist Entwurf **C** (Nutzer): Flugdaten und Höhenprofil unter der Karte. Die
anderen waren A (alles in der Seitenleiste wie bei Touren; sie wird lang) und B (große Summen
oben, Flugdaten als Reiter; man muss viel scrollen).

## Entwurf

### Flug, Aufzeichnung und Datei

- **Flug:** eine Tour mit der neuen Art `flight` („Flug“). Dazu kommen die Flugbuch-Felder,
  korrigierte Zeiten und die gewählte Aufzeichnung. Ein Flug ohne Track hat keine Aufzeichnung
  und keine Punkte. Die Art eines Flugs lässt sich nicht in eine andere Tourart ändern und
  umgekehrt. Die Auswahl für Aufnahme und GPX-Import in Base bietet „Flug“ nicht an.
- **Aufzeichnung:** eine IGC-Datei mit SHA-256, ursprünglichem Dateinamen und den erkannten
  Zeiten. Ihre Kennung wird auf beiden Seiten gleich aus dem SHA-256 gebildet. Dieselbe Datei ist
  damit immer dieselbe Aufzeichnung, egal ob importiert oder gesendet.
- **Datei:** liegt unverändert in einem eigenen Ordner im Datenordner von Base, benannt nach der
  Kennung. Der Dateiname aus dem Import wird nie als Pfad benutzt. Zuerst wird die Datei sicher
  geschrieben, danach kommt alles Weitere gemeinsam in einer Transaktion in die Datenbank. Beim
  Start entfernt Base nur Originale, deren Flug als gelöscht eingetragen ist, und eigene liegen
  gebliebene Zwischendateien. Originale ohne Eintrag bleiben liegen (vom Nutzer am 2026-12-02
  bestätigt), damit ein Zurückspielen einer älteren Datenbank keine Datei kostet.
- **Track:** Die Punkte der gewählten Aufzeichnung zwischen Start und Landung werden als Track
  gespeichert, mit einem Abschnitt. Ändern sich Zeiten oder Auswahl, berechnet Base Track und
  Flugdaten neu und ersetzt sie gemeinsam in einer Transaktion. Felder, Name, Fotos und Notizen
  bleiben, auch wenn der Abschnitt ersetzt wird.
- **Löschen** fragt wie bei Touren nach. Es löscht den Flug mit Fotos, Notizen und **allen**
  Originaldateien, und die Rückfrage sagt das. Die Kennungen bleiben als gelöscht vermerkt.

### IGC-Datei einlesen

„Importieren …“ und das Hineinziehen nehmen auch `.igc` an (Groß- und Kleinschreibung egal), auch
mehrere auf einmal. Scheitert eine Datei, geht es mit den anderen weiter, und Base nennt den Grund.

- **Beschädigte Punktzeilen** überspringt Base und zeigt beim Flug, wie viele es waren. Das strenge
  Lesen in `flight-core`, das Sky nutzt, bleibt. Ohne Datum oder mit weniger als zwei gültigen
  Punkten lehnt Base die Datei ab. Auch die Dateigröße ist begrenzt.
- **Gültige Punkte:** Als Position zählen nur Punkte mit 3D-Fix. Gibt es keinen einzigen, zählen
  alle (wie in `flightlog::summarize`). Flüge über Mitternacht (UTC) werden richtig gelesen.
  Einzelne Rücksprünge in der Zeit werden übersprungen und verlängern den Flug nicht um einen Tag.
- **Sky-Dateien** erkennt Base am Dateikopf (`HFFTYFRTYPE:ZeroGrid,Sky`). Start ist der erste
  Punkt, Landung der letzte (zugestimmt), mit der Regel für Ruhe am Ende (siehe unten).
- **Andere Dateien:** Base nutzt `FlightPhaseDetector` aus `flight-core` mit der
  Standard-Startgeschwindigkeit. Geschwindigkeit und Steigen berechnet sie aus mehreren Sekunden.
  Deckt eine installierte Region den Flug ab, nutzt sie auch deren Gelände. Eine spätere Änderung
  an den Regionen verschiebt die Zeiten vorhandener Flüge nicht.
- **Ruhe am Ende** (zugestimmt): Ist der Flug am Dateiende noch nicht gelandet und war es davor
  mindestens 10 s lang ohne Unterbrechung ruhig, zählt der Beginn dieser Ruhe als Landung. „Ruhig“
  heißt dasselbe wie in der Erkennung, mit Gelände also auch nah am Boden.
- **Kein Start erkannt:** Bei anderen Dateien zählt die ganze Aufzeichnung, mit dem Hinweis
  „Start und Landung bitte prüfen“ (zugestimmt). Markierte Sky-Dateien (`LXZG NO TAKEOFF DETECTED`)
  stehen als „Kein Start erkannt“ in der Liste und **zählen erst nach „Als Flug bestätigen“**
  (zugestimmt). Dann zählt ebenfalls die ganze Aufzeichnung.
- **Mehrere Starts in einer fremden Datei:** Es zählt die Zeit vom ersten Start bis zur letzten
  Landung, mit dem Hinweis, dass Base mehrere Starts erkannt hat.
- **Korrigieren:** Der Nutzer kann Start und Landung innerhalb der Aufzeichnung ändern und auf die
  erkannten Zeiten zurücksetzen (zugestimmt). Die Landung muss nach dem Start liegen. Korrekturen
  gehören zur Aufzeichnung, nicht zum Flug. Beim Wechsel gelten also die Zeiten der jeweiligen
  Aufzeichnung.

### Flugdaten

Alle Werte kommen aus den Originalpunkten der gewählten Aufzeichnung zwischen Start und Landung,
nicht aus der Statistik für Touren. Deren Filter sind fürs Wandern und Radfahren gemacht.

- **Höhe:** GPS-Höhe, wenn die Datei eine hat, sonst Druckhöhe mit dem Zusatz „ungefähr“. Innerhalb
  eines Flugs wechselt Base nie zwischen beiden, sonst entstünden Sprünge. „Hat keine“ heißt: Der
  Wert ist bei allen gültigen Punkten 0. Der Höhenunterschied ist Starthöhe minus Landehöhe.
- **Steigen und Sinken** (zugestimmt): größter und kleinster Mittelwert über **10 s** aus der
  Druckhöhe. Ohne Druckhöhe sind es **20 s** aus der GPS-Höhe, mit dem Zusatz „ungefähr“. Über
  Lücken wird nicht gemittelt. Ist der Flug zu kurz, bleiben die Werte leer. Ist auch der größte
  Mittelwert nicht positiv, steht dort „kein Steigen“.
- **Flugzeit** ist Landung minus Start, die **geflogene Strecke** die Summe zwischen den gültigen
  Punkten. Die **Durchschnittsgeschwindigkeit** ist Strecke durch Flugzeit, also über Grund. Die
  **Luftlinie** reicht vom ersten bis zum letzten gültigen Punkt.
- Das **Höhenprofil** zeigt die Höhe über der **Zeit**, denn beim Kreisen sagt die Strecke wenig
  aus. Beim Überfahren zeigt ein Punkt auf der Karte die Stelle. Das vorhandene Diagramm für Routen
  wird so erweitert, dass es beide Achsen kann. Routen sehen danach aus wie vorher.
- Statistik und Höhen aus dem Geländemodell, wie sie Touren zeigen, gibt es bei Flügen nicht.

### Flugbuch

- **Vorausfüllen** (zugestimmt): Beim Anlegen kommen Pilot und Schirm aus dem Dateikopf. Fehlen
  sie dort, gelten die Angaben aus dem zuletzt bearbeiteten oder angelegten Flug, ebenso bei der
  Startart. Start- und Landeplatz bleiben leer. Vorhandene Flüge ändern sich dadurch nie.
- **Startart:** Hangstart, Windenschlepp oder ein eigener Text.
- **Flug ohne Track:** „+ Flug“ öffnet ein Formular. Pflicht ist nur das Datum. Startzeit und
  Flugdauer sind freiwillig, aus beiden ergibt sich die Landezeit. Ohne Startzeit steht der Flug
  am Anfang seines Tages, aber nirgends wird eine Uhrzeit angezeigt. Bei Flügen mit Track kommen
  Datum und Dauer aus der Aufzeichnung und ändern sich über Start und Landung.
- **Eingaben** gibt der Nutzer in Ortszeit ein. Zeitpunkte werden in UTC gespeichert, ein Datum
  ohne Uhrzeit als Datum. So wechselt es in einer anderen Zeitzone nicht den Tag.
- **Name:** Wie bei Touren lässt er sich ändern. Ohne eigenen Namen zeigt Base den Startplatz,
  sonst „Flug vom 14.11.2026“.
- **Speichern** funktioniert wie beim Namen einer Tour. Beim Wechsel der Tour und beim Schließen
  des Fensters geht keine Eingabe verloren.
- **Summe:** Anzahl und Flugzeit aller bestätigten Flüge im gewählten Zeitraum. Der Startwert
  kommt nur bei „Gesamter Zeitraum“ dazu, mit einer eigenen Zeile wie „davon 10 Flüge · 2:30 h vor
  dem Flugbuch“. Er lässt sich bei der Summe ändern. Fehlt irgendwo die Dauer, steht bei der
  Flugzeit „mindestens“.

### Liste, Filter und Ansicht (Entwurf C)

```
[+ Flug] [Importieren …]         ┌──────────────────────────────┐
[Flüge ▾] [Gesamter Zeitraum ▾]  │                              │
14 Flüge · 3:31 h                │            Karte             │
davon 10 · 2:30 h vor dem Flugb. │                              │
☑ Sonnenkopf                     │                              │
  14.11.2026 · 0:18 h            ├──────────────────────────────┤
  Lindenberg                     │ Höhenprofil                  │
  25.10.2026 · 0:09 h · ohne Tr. │ Flugzeit   Höhen     Steigen │
[Sonnenkopf        ]             │ Strecke    Luftlinie Sinken  │
Flugbuch | Notizen               └──────────────────────────────┘
```

- **Tourart:** Alle, Flüge, Rad, MTB, Wandern, Skitour, Keine Angabe. Eine Tour mit mehreren
  Arten erscheint bei jeder davon, Pausen zählen nicht mit. **Zeitraum:** gesamter Zeitraum, dieses
  Jahr, letztes Jahr oder von–bis (beide Tage eingeschlossen, in Ortszeit). Beim Start von Base
  stehen beide Filter auf „Alle“ und „Gesamter Zeitraum“.
- **Summe:** erscheint nur beim Filter „Flüge“, auch wenn noch kein Flug da ist. So lässt sich der
  Startwert auch vor dem ersten Flug eintragen.
- **Liste:** Alle Einträge werden zweizeilig, Touren zeigen Datum und Gesamtzeit. Flüge ohne Track
  haben kein Kästchen für die Karte. Fehlt die Dauer, entfällt sie.
- **Filter ändern** verliert nichts: Die geöffnete Tour bleibt offen und in der Liste, auch wenn
  sie nicht zum Filter passt. Andere ausgeblendete Touren verschwinden von der Karte, ihr Haken
  bleibt aber gemerkt. „Anzeigen“ und Importe setzen den Filter zurück, wenn der neue Eintrag
  sonst nicht zu sehen wäre.
- **Links beim Flug:** Name und die Reiter **Flugbuch** und **Notizen**. „Abschnitte“ gibt es bei
  Flügen nicht. „IGC speichern …“ speichert das Original der gewählten Aufzeichnung und ersetzt
  den GPX-Export, weil der die Flugdaten nicht vollständig enthält.
- **Mehrere Aufzeichnungen:** Im Reiter Flugbuch stehen sie mit Gerät oder Dateinamen und ihren
  Zeiten. Eine davon ist ausgewählt. Mit **„Vom Flug trennen“** wird eine Aufzeichnung nach
  Rückfrage zu einem eigenen Flug. Fotos, Notizen und Felder bleiben beim bisherigen Flug. Die
  Felder des neuen Flugs werden wie bei einem Import vorausgefüllt. Die letzte Aufzeichnung lässt
  sich nur abtrennen, wenn der Flug von Hand angelegt wurde. Er ist danach wieder ein Flug ohne Track. War es die ausgewählte, gilt danach die älteste übrige.
- **Unter der Karte** stehen Höhenprofil und Flugdaten, bei Flügen ohne Track ist der Bereich
  ausgeblendet. Hat ein Flug Fotos, schalten die Reiter **Flugdaten | Fotos** um. Touren und Flüge
  ohne Track zeigen den Fotostreifen wie heute. Die Karte muss auch in kleineren Fenstern gut
  benutzbar bleiben, notfalls lässt sich der Bereich einklappen.

### Derselbe Flug und gelöschte Flüge

- **Dieselbe Datei noch einmal:** Base legt nichts neu an und ändert nichts. Beim Import meldet
  sie „schon vorhanden“, Sky zeigt „gesendet“.
- **Andere Datei, überschneidende Zeiten:** Überschneiden sich die Flugzeiten um mindestens die
  Hälfte der kürzeren, fragt Base oben in „Touren“, auch nach einem Neustart und nie als Dialog.
  Das gilt auch für einen Flug ohne Track, wenn er Startzeit und Dauer hat. Passen mehrere Flüge,
  nennt Base den mit der größten Überschneidung.
  - **Bis zur Antwort** ist die Datei sicher gespeichert, erscheint aber nicht als eigener Flug und
    zählt nicht. Überschneidet sie sich mit einer anderen wartenden Datei, fragt Base erst nach
    der Antwort auf die ältere Frage. Vor jeder neuen Frage prüft Base die Überschneidung neu.
  - **„Ja, derselbe Flug“** fügt die Aufzeichnung hinzu. Die bisherige Auswahl bleibt. Hatte der
    Flug keinen Track, wird die neue Aufzeichnung ausgewählt, und Datum, Startzeit und Dauer kommen
    aus ihr. Die von Hand eingetragenen Werte bleiben gespeichert und gelten wieder, wenn der Flug
    keine Aufzeichnung mehr hat. Alle anderen Felder bleiben in beiden Fällen, wie sie sind.
  - **„Nein, eigener Flug“** legt einen neuen Flug an. Für dieses Paar fragt Base nicht noch einmal.
  - Wird der vorhandene Flug vor der Antwort gelöscht oder passt seine Zeit nicht mehr, prüft Base
    neu. Gibt es keine Überschneidung mehr, wird die Datei ein eigener Flug.
- **Markierte Sky-Dateien ohne Start** stellen diese Frage erst, wenn der Nutzer sie als Flug
  bestätigt. Trennt der Nutzer eine Aufzeichnung ab, fragt Base für dieses Paar nicht noch einmal.
- **In Base gelöscht** (zugestimmt): Beim gesammelten Senden kommt ein gelöschter Flug nicht
  zurück. Schickt man ihn einzeln, fragt Base oben in „Touren“, ob er neu angelegt werden soll. Bei
  „Nein“ bleibt er gelöscht. Beim Import per Datei fragt Base wie bei Touren direkt nach. „Ja“ legt
  nur diese Aufzeichnung neu an, mit neu vorausgefüllten Feldern. Andere Aufzeichnungen, Felder,
  Fotos und Notizen des gelöschten Flugs kommen nicht zurück.

### `core-transfer` und Empfang in Base

- `wire.rs`, `client.rs` und `TransferError` ziehen nach `core-transfer`. Die neue Crate kennt
  weder Datenbank noch Touren. `core-app` nutzt sie, und die Schnittstelle für Trail (FFI) bleibt
  gleich. Alle vorhandenen Tests bestehen weiter und ziehen höchstens mit um.
- Das Protokoll bleibt bei Version 1, für Touren ändert sich nichts. Neu ist die Upload-Art
  `flight` und ein Abgleich für Flüge. Base antwortet mit neu, vorhanden oder gelöscht.
  Kopplung, Sitzungen, Signaturen, Stücke, Fristen und Grenzen gelten unverändert. Ob es nur ein
  Stück braucht, spielt für den Ablauf keine Rolle.
- Base prüft, ob Größe und SHA-256 stimmen und die Kennung zum Inhalt passt. Dann läuft derselbe
  Import wie bei einer Datei, in der vorhandenen Warteschlange. Fertig ist er, wenn die Aufzeichnung
  sicher gespeichert ist. Eine Frage nach demselben Flug ändert daran nichts, **Sky muss auf diese
  Antwort nicht warten**. Nur bei der Frage nach einem gelöschten Flug zeigt Sky „In Base
  bestätigen“. Diese Datei bleibt bis zur Antwort erhalten.
- Startet Base mitten im Import neu, entsteht kein zweiter Flug. Base meldet „Flug vom … von
  ‚iPhone (Sky)‘ empfangen“ mit **Anzeigen**. Wartet noch eine Frage, führt der Knopf dorthin.
- Kennt die Base die Art `flight` noch nicht, zeigt Sky „Bitte Base aktualisieren“.

### Sky

- **Koppeln** in den Einstellungen bei der Adresse von Base, mit dem vorhandenen QR-Scanner. Beide
  Scan-Knöpfe nehmen nur ihre eigene Art von Code an. Sky meldet sich mit dem Gerätenamen und dem
  Zusatz „(Sky)“. So ist es in der Geräteliste nicht mit Trail auf demselben iPhone zu
  verwechseln. Sky hat höchstens eine gekoppelte Base und kann die Kopplung aufheben.
- **Seite „Flüge“:** oben „Neue an Base senden (2)“, bei jedem Flug „An Base senden“ mit dem Status:
  nicht gesendet, gesendet, In Base bestätigen oder In Base gelöscht. Das Senden lässt sich
  abbrechen. Gezählt werden lesbare, noch nicht gesendete Flüge mit erkanntem Start. Flüge ohne
  erkannten Start lassen sich nur einzeln senden (zugestimmt). Nicht lesbare Dateien lassen sich
  nicht senden. Ohne Kopplung führt der Knopf zum Koppeln.
- **Der Flug geht vor:** Gesendet wird nur, wenn Sky gestoppt ist, sonst ist der Knopf gesperrt und
  sagt, warum. „Start“ bricht ein laufendes Senden sofort ab, ohne selbst darauf zu warten. So
  werden nur fertige Dateien gesendet, und Vario, Ton, Warnungen und Aufzeichnung bleiben
  ungestört. Versteckte Sitzungsdateien werden nie gesendet.
- **Gespeichert** werden Kopplung und Status in eigenen Dateien im App-Ordner, **nicht** im
  Dokumente-Ordner, denn den zeigt die Dateien-App. Schreiben läuft wie bei den Flügen über eine
  temporäre Datei. Der Schlüssel kommt nicht ins Backup. Der Status gilt je Base und Inhalt der
  Datei. Nach dem Koppeln mit derselben Base bleibt er erhalten. Ist die Statusdatei beschädigt,
  verliert Sky nur den Status. Der Abgleich mit Base stellt ihn wieder her, ohne Flüge doppelt
  anzulegen.
- **Ablauf:** Vor jedem Senden gleicht Sky den Flug mit Base ab, immer einer nach dem anderen.
  Scheitert einer an seinem Inhalt, geht es mit dem nächsten weiter. Bei Problemen mit Verbindung,
  Kopplung oder Speicherplatz hört Sky auf. Am Ende steht eine Zusammenfassung. Geht Sky in den
  Hintergrund, hört es sauber auf, der nächste Tipp macht weiter. Warten Flüge auf eine
  Bestätigung in Base, fragt Sky beim Öffnen der Seite nach, aber nur, wenn es gestoppt ist.
- **Adresse und Fehlertexte** funktionieren wie in Trail, auch der Rückgriff auf die Kartenadresse.
  **Pflicht vor dem Server (M4) gilt damit auch für Sky:** Dann darf es Base nur noch unter Adressen
  suchen, die ausdrücklich zu ihr gehören. Der Text für den Zugriff aufs lokale Netz nennt
  künftig auch das Senden.

## Meilensteine

Größeres Projekt mit Feature-Branch und PR. Nach jedem Meilenstein anhalten und zeigen. Gepusht
wird erst danach und nach Rückfrage. Was gemergt wird, entscheidet der Nutzer.

1. **Flugbuch in Base (Linux):** IGC-Import, Flüge von Hand, mehrere Aufzeichnungen, Filter,
   Summe und Entwurf C. Nach dem Test und dem Backup kann der Nutzer seine Gaggle-Flüge importieren
   und den 5. Flug nachtragen. Den Flug vom 29.11. kann er als Datei aus Sky importieren.
2. **Senden aus Sky:**
   - **Linux:** `core-transfer`, Empfang in Base, Ablauf und Oberfläche in Sky. Das vorhandene
     Testprogramm kann auch IGC-Dateien senden, so lässt sich Base ohne iPhone prüfen.
   - **Mac:** iOS-Build, Koppeln und Senden vom echten iPhone. Danach wird zur Kontrolle eine Tour
     aus Trail gesendet, einmal mit der bisherigen App und einmal mit einem neuen Build.
   - Dafür gibt es eine Übergabe für den Mac. Erst nach dem Test vom echten iPhone zur echten
     Base ist das Vorhaben fertig.

## Prüfung

- **Einlesen und Rechnen (Tests zuerst, erfundene Dateien):** wie Gaggle (Druckhöhe 0, Zeit vor
  dem Start, 25 s Ruhe am Ende), wie Sky (Ende beim Aufsetzen, Ende nach einigen Sekunden Ruhe,
  ohne Start). Dazu nur Druckhöhe, Lücken, beschädigte Zeilen, Rücksprünge, Mitternacht, kein
  Datum, keine 3D-Punkte, mehrere Starts, sehr kurze Flüge und ein Flug ohne Steigen. Gelände und
  kein Gelände. Soaring fast ohne Fahrt über Grund darf mit Gelände am Ende nicht als Ruhe gelten.
- **Speichern:** Originale bleiben Byte für Byte gleich, auch nach Korrekturen, Auswahl, Trennen und
  Neustart. Getestet werden auch ein voller Speicher und ein Abbruch zwischen Datei und Datenbank.
  Die Migration läuft mit einer Kopie einer Datenbank der jetzigen Version. Flüge ohne Track
  machen keine Probleme bei Karte, Notizen, Fotos und Löschen. Eingaben bleiben erhalten.
- **Derselbe Flug:** dieselbe Datei auf beiden Wegen, beide Antworten, mehrere wartende Dateien,
  Flug ohne Track, Trennen, Löschen vor der Antwort, Neustart. Dazu gelöschte Flüge beim Import,
  beim gesammelten und beim einzelnen Senden, mit beiden Antworten.
- **Übertragung:** Alle Tests für Touren bestehen. Für Flüge kommen dazu: falsche Kennung,
  beschädigte Datei, Abbruch, Neustart auf beiden Seiten, verlorene Antwort nach dem Speichern und
  eine alte Base. Trail und Sky sind gleichzeitig gekoppelt.
- **Sky:** Tests für Status, beschädigte Statusdatei, gesammeltes Senden, Sperre während des
  Betriebs und „Start“ während des Sendens, mit einem Ersatz für das Netz. Dazu der
  Desktop-Selbsttest.
- **Base:** ein neuer Selbsttest mit eigenem Datenordner für Import, Flug von Hand, Filter, Summe,
  Frage, Auswahl, Trennen, Korrigieren und Höhenprofil, mit echten Mausereignissen. Die vorhandenen
  Selbsttests bleiben grün. Das Layout wird auch in einem kleinen Fenster angesehen.
- **Von Hand (Nutzer):** Gaggle-Dateien und die Sky-Datei vom 29.11. in einem Testordner
  importieren, den 5. Flug nachtragen, Summe und Startwert prüfen, dann Meilenstein 2 am iPhone.
  Läuft beim nächsten Flug **Gaggle mit**, lassen sich derselbe Flug aus zwei Aufzeichnungen und
  das Steigen aus der GPS-Höhe an echten Daten prüfen. Das Vorhaben wartet nicht darauf. Eine
  Flymaster-Datei wird geprüft, sobald es eine gibt.
- README und `apps/sky/CLAUDE.md` beschreiben Import, Flugbuch, Senden, Backup und neue Tests.

## Bleibt dem Bauenden

- Tabellen, Befehle, Endpunkte, Nachrichten und Aufteilung in Module. Auch, wie die Kennung genau
  aus dem SHA-256 entsteht (auf beiden Seiten gleich und getestet) und wie Sky eine Base ohne
  `flight` erkennt.
- Wie viele Sekunden für Geschwindigkeit und Steigen bei der Erkennung in Base gemittelt wird und
  wie groß eine IGC-Datei sein darf. Beides muss getestet sein.
- Genauer Wortlaut, Symbole und Abstände, und wie der Bereich unter der Karte in kleinen Fenstern
  Platz spart.
