# ZeroGrid Base

Base ist die Desktop-App von [ZeroGrid](../README.md): planen am großen Bildschirm, Touren und
Flüge sammeln und auswerten, Offline-Karten bauen und an Trail und Sky verteilen. Bauen und
Starten steht in [ENTWICKELN.md](ENTWICKELN.md), Konten und Abgleich mit dem Server in
[SERVER.md](SERVER.md#konten-in-base), die Werkzeuge ohne Fenster in
[KOMMANDOZEILE.md](KOMMANDOZEILE.md).

## Überblick

In der App wählt die Leiste links einen Bereich (Planen, Touren, Statistik,
Kreativ, Fotos, Ausrüstung, Karten, Einstellungen), jeder mit Symbol und Namen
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
  [Auf den Server veröffentlichen](SERVER.md#auf-den-server-veröffentlichen)).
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
- **Einstellungen → Kreativ** – die Adresse von Ollama, die Modelle für Fotobücher, Fotokalender und Rückblicke (siehe
  [Kreativ](#kreativ)), „Alle Fotos einordnen“ (siehe
  [Fotos einordnen und finden](#fotos-einordnen-und-finden)) und die Liste der Geburtstage (siehe
  [Fotokalender](#fotokalender)).
- **Einstellungen → Fotoordner** – Ordner mit Fotos, die Base kennen soll (siehe
  [Fotoordner](#fotoordner)).
- **Einstellungen → Personen** – alles löschen, was Base über Personen weiß (siehe [Personen](#personen)).
- **Einstellungen → Über ZeroGrid** – Attribution der installierten Regionen und der
  Software.

## Daten und Backup

Die Daten liegen unter `~/.local/share/de.zeibig.zerogrid.base/`: Datenbank `outdoor.sqlite`,
Kartenregionen in `regions/`, Beschreibungen der in der App gebauten Regionen in
`region-defs/`, das Protokoll des letzten Baus je Region in `region-build/<id>/build.log`,
Fotos und Sprachnotizen in `media/`, die originalen IGC-Dateien der Flüge in `flights/`, das
Sprachmodell und das Gesichtsmodell in `models/`, die Fotobücher in `books/`, die
[Fotokalender](#fotokalender) und die Liste der Geburtstage in `calendars/`, die
[Jahresrückblicke](#jahresrückblick) in `reviews/`, alles über die
[Fotoordner](#fotoordner) und die [Personen](#personen) in `photos.sqlite`, die kleinen Vorschauen der Fotos in
`photo-previews/`, die kleinen Bilder der Gesichter in `photo-faces/`.

**Backup:** Base beenden und den **ganzen** Datenordner kopieren. Datenbank, `media/` und
`flights/` gehören zusammen, auch beim Zurückspielen. Beim Öffnen entfernt Base von den
Originalen nur die, deren Flug in der Datenbank als gelöscht steht, außerdem eigene unfertige
Zwischendateien in `flights/`. Originale, die die Datenbank nicht kennt, bleiben;
importiert man eine solche Datei noch einmal, kommt ihre Aufzeichnung als neuer Flug zurück,
ohne die früheren Einträge, Fotos und Notizen (überschneidet er sich mit einem anderen Flug, fragt Base
vorher, ob es derselbe ist). Eine Ausnahme: Wird nur eine
ältere Datenbank zurückgespielt, in der ein Flug noch als gelöscht steht, den man später durch
einen neuen Import wieder angelegt hat, entfernt Base beim Öffnen sein Original. Ab Schema 8 kann
eine ältere Version von Base die Datenbank nicht mehr öffnen. Mit der Energie (Körperdaten und
Zusatzgewicht) geht die Datenbank auf Schema 17; auch danach öffnet eine ältere Base sie nicht
mehr. Mit dem Einordnen der Fotos geht sie auf Schema 18, und wieder gilt: Nach dem ersten Start
dieser Version kann eine ältere Base den Datenordner nicht mehr öffnen, also vorher sichern.
Vorsicht nach dem Empfang von
Flügen aus Sky: Das Schema bleibt dasselbe, aber eine ältere Version von Base kann gespeicherte
Übertragungen von Flügen womöglich nicht lesen. Solange Flüge von Sky noch übertragen werden oder
in Base auf eine Antwort warten, also nicht zu einer älteren Version von Base zurückkehren.

**Fotobücher gibt es nur in `books/` auf diesem Rechner.** Der Abgleich nimmt sie nicht mit, auch
nicht mit einem Konto. Geht der Ordner verloren, sind sie weg; die Touren mit ihren Fotos und Notizen
bleiben. Jedes Buch hat dort einen eigenen Ordner mit verkleinerten Kopien seiner Fotos. Wer ein Buch
sicher behalten will, sichert den Datenordner und speichert es zusätzlich als PDF.

**Dasselbe gilt für Fotokalender und Geburtstage in `calendars/`:** Es gibt sie nur auf diesem Rechner. Jeder
Kalender hat dort einen eigenen Ordner mit Kopien seiner Fotos. Auch hier hilft: den Datenordner sichern und den
Kalender als PDF speichern.

**Ebenso gibt es Jahresrückblicke nur in `reviews/` auf diesem Rechner:** je Rückblick ein Ordner mit der Liste, dem Buch
und den Kopien seiner Fotos. Auch ein Entwurf ist Arbeit: Titel, Stichworte und alles, was in der Liste oder am
fertigen Buch geändert wurde, stehen nur dort.

**Was die Fotos zeigen, steht nur in der Datenbank auf diesem Rechner.** Der Abgleich nimmt auch das nicht
mit. Geht es verloren, lässt du die Fotos noch einmal einordnen.

**Die Fotos in deinen Fotoordnern gehören nicht zu diesem Backup.** Base kopiert sie nicht; sichere diese
Ordner selbst. Im Datenordner liegt nur, was Base über sie weiß, in `photos.sqlite`. Sichere sie mit,
**bei geschlossenem Base und immer zusammen mit `photos.sqlite-wal`**, falls diese Datei daneben liegt: Oft steht
das Neueste nur dort. Wer den ganzen Datenordner kopiert, hat beides. Ohne sie müssen alle Fotos der Ordner neu eingeordnet werden, bei Zehntausenden dauert das viele Stunden.
Nur `photo-previews/` darf fehlen: Die kleinen Vorschauen brauchen bei 30.000 Fotos etwa 1 GB, und Base
macht sie beim nächsten Einlesen neu.

**Die Namen der Personen sind deine Arbeit und stehen nur hier:** in `photos.sqlite`, die Bilder der Gesichter
dazu in `photo-faces/`. Fehlt so ein Bild, macht Base es bei der Suche neu, aber nur, wenn es das Foto noch
erreicht; bei „Person hinzufügen“ etwa bleibt es weg. Sichere also `photos.sqlite`, eine danebenliegende
`photos.sqlite-wal` und `photo-faces/` immer zusammen, und spiele sie auch zusammen zurück, **bevor du Base das
erste Mal startest**. Spiele auch `outdoor.sqlite` vom selben Tag zurück: Steht in einer älteren eine Tour noch als
gelöscht, die du später wieder importiert hast, vergisst Base die Namen auf ihren Fotos.

**Vor dem ersten Start der Version mit den Personen sichern:** Sie stellt `photos.sqlite` um. Eine ältere Base
öffnet die Datei danach nicht mehr.

## Touren

- **Import:** „Importieren …“ oder Dateien auf das Fenster ziehen. Ein Tourpaket aus Trail (ZIP)
  legt die Tour mit Abschnitten, Fotos und Notizen an. Nach dem ersten Import gilt, was in Base
  steht: Ein zweiter Import bringt nur neue Fotos und Notizen dazu. Base fragt, bevor es einen
  geänderten Track ersetzt oder eine gelöschte Tour neu anlegt. GPX-Dateien werden eigene Touren.
  Fotos kommen in die Tour, die mit ihnen importiert wird, sonst in die gerade gezeigte. Eine
  Datei mit Fehler hält die anderen nicht auf; am Ende steht da, welche fehlen.
- **Viele GPX-Dateien auf einmal:** Wähle sie zusammen aus, auch mehrere hundert. Ab 10 Dateien steht der
  Fortschritt in der Meldungszeile („Importiert 120 von 429 …“).
  - **Schon da:** Haben alle Punkte eine Zeit, erkennt Base die Aufzeichnung an Zeit und Ort der Punkte wieder,
    auch in einer Datei mit anderem Namen. Sie kommt nicht zweimal, und die Tour bleibt, wie sie ist, auch mit
    deinem Namen und deiner Sportart. Am Ende steht, wie viele schon da waren. Fehlen Zeiten, wird die
    Datei jedes Mal eine neue Tour.
  - **Nicht wiedererkannt:** Touren, die anders nach Base kamen (etwa aus Trail) oder vor Ende Dezember 2026 aus GPX
    importiert wurden, erkennt Base nicht. Ihre GPX-Datei wird eine zweite Tour.
  - **In Base gelöscht:** Base fragt am Ende einmal für alle, ob es diese Touren wieder anlegen soll.
  - **Mit Konten:** Zwei Konten können dieselbe Datei importieren, jedes hat dann seine eigene Tour. Wechselt das
    Konto während des Imports, hört Base auf und sagt, wie viele Dateien nicht mehr drankamen. Hast du dieselbe Tour
    auf einem anderen Gerät schon geändert oder gelöscht, gilt nach dem Abgleich der Stand von dort.
- **Löschen:** „⋯ → Löschen“ in der offenen Tour fragt vorher und nennt, wie viele Fotos und
  Notizen die Tour enthält.
- **Sportart:** In der offenen Tour steht die Sportart als Auswahl vor dem Datum; sie stellt
  alle Abschnitte außer den Pausen auf einmal um. Haben die Abschnitte verschiedene Sportarten,
  zeigt sie „Gemischt“. Im Reiter „Abschnitte“ hat jeder Abschnitt außer den Pausen seine eigene
  Auswahl. Base rechnet die Werte der Tour neu, der Abgleich bringt die Änderung auf die anderen
  Geräte, die Statistik zieht nach. Ein Name oder eine Notiz, die gerade getippt wird, wird
  vorher gespeichert. Sind die Punkte einer abgeglichenen Tour noch nicht auf diesem Rechner,
  sind beide Auswahlen gesperrt, bis der Abgleich sie geholt hat. Flüge haben keine Auswahl.
- **Sportart mehrerer Touren:** Hake die Touren in der Liste an und wähle „⋯ → Sportart ändern …“ neben
  „Importieren …“. Danach wählst du die Sportart und klickst auf „Ändern“. Bis dahin kannst du noch Haken setzen und
  wegnehmen, die Zahl über der Auswahl zählt mit. Angehakte Touren, die der Filter gerade ausblendet, bleiben, wie sie
  sind, Flüge auch. Die Meldungszeile sagt, wie viele Touren geändert sind und ob welche nicht gingen. Der Abgleich
  bringt die neue Sportart nach Trail wie bei einer einzelnen Tour.
- **Touren prüfen:** „⋯ → Touren prüfen …“ neben „Importieren …“ sucht Touren, deren Tempo nicht zu ihrer Sportart
  passt. **Ohne deinen Klick ändert Base nichts.** Ein Klick auf eine Zeile öffnet die Tour, „‹“ führt zurück.
  - **Vielleicht Longboard:** flach und gleichmäßig gerollt. Dafür braucht Base unter „Longboard seit“ den Tag, seit
    dem du Longboard fährst; Touren davor schlägt es nicht vor. Fährst du Longboard, trag das Datum zuerst ein: Ohne
    Datum stehen Longboard-Touren, die als Wandern gespeichert sind, angehakt unter „Vielleicht Rad“.
  - **Vielleicht Rad:** als Wandern gespeichert, aber zu schnell dafür.
  - **Vielleicht Auto:** mindestens die Hälfte der Strecke schneller als 60 km/h, ohne dass es richtig bergab ging. Gehört
    die Fahrt nicht in deine Touren, öffne sie und lösche sie mit „⋯ → Löschen“.
  - **Ein Stück mit dem Auto?** Nur ein kleinerer Teil war so schnell, etwa die Heimfahrt. Base schneidet Touren nicht:
    Das Stück bleibt in der Tour und zählt mit.
  - **Ändern:** Der Knopf über einer Gruppe, etwa „22 zu Longboard ändern“, ändert alle angehakten Touren darunter. Nimm
    vorher den Haken weg, wo der Vorschlag nicht stimmt. Longboard-Touren, die als Rad gespeichert sind, haben am Anfang
    keinen Haken. Der Abgleich bringt die Änderungen nach Trail.
  - **Stimmt so:** Die Tour bleibt, wie sie ist, und Base zeigt sie hier nie wieder. Das merkt sich Base nur auf diesem
    Rechner.
  - Sind die Punkte einer Tour noch nicht auf diesem Rechner, prüft Base sie nicht und sagt unten, wie viele es sind.
- **Fotos:** Die Fotos der offenen Tour stehen im Reiter „Fotos (n)“ als Raster und im
  Filmstreifen über der Karte, die aller angezeigten Touren als Pins auf der Karte. Ein Klick auf
  ein Foto im Raster oder im Filmstreifen öffnet dieselbe große Fotoansicht; das offene Foto ist
  in beiden gleich markiert. „+ Foto hinzufügen“ (letzte Kachel im Raster) und ＋ im Filmstreifen
  fügen der offenen Tour Fotos hinzu; ihr Ort kommt aus dem Foto oder aus der Aufnahmezeit und dem Track.
  Die große Fotoansicht lässt sich am linken und unteren Rand oder an der Ecke dazwischen ziehen;
  Base merkt sich die Größe, ein Doppelklick auf die Ecke setzt sie zurück.
  Vorschaubilder und HEIC-Fotos brauchen `ffmpeg` mit `ffprobe` (für HEIC aus Kacheln, wie vom
  iPhone, getestet mit Version 8). Wie du Fotos nach dem findest, was darauf ist, steht unter
  [Fotos einordnen und finden](#fotos-einordnen-und-finden).
- **Fotos aus deinen Fotoordnern:** Eine Tour zeigt auch die Fotos der [Fotoordner](#fotoordner), die auf ihr
  entstanden sind: nach der Zeit zwischen ihren eigenen, im Raster, im Filmstreifen, auf der Karte und groß. Die Kachel
  hat ein kleines Ordner-Zeichen, in der großen Ansicht steht „Aus einem Fotoordner“. **Base zeigt sie nur:** Es kopiert
  nichts, der Abgleich nimmt sie nicht mit, und „Löschen“ und „Senden“ gibt es für sie nicht.
  - **Das Foto sagt, wo es entstand:** Es gehört dazu, wenn das höchstens 1 km neben der Strecke war und höchstens
    90 Minuten vor dem Beginn oder nach dem Ende.
  - **Es sagt das nicht:** Dann gelten höchstens 15 Minuten vor dem Beginn oder nach dem Ende. Auf der Karte steht es dort,
    wo die Tour zu dieser Zeit war. So kann auch einmal ein fremdes Foto dabei sein.
  - **Nur der Tag ist bekannt** (etwa bei WhatsApp): Es gehört nie dazu.
  - Ruht die Aufzeichnung länger als 24 Stunden, gelten diese Zeiten vor und nach der Pause für sich: Die Fotos
    dazwischen gehören nicht dazu.
  - Es zählt die Uhrzeit, die die Kamera zeigte, in der Zeitzone dieses Rechners. Passt ein Foto zu zwei Touren,
    zeigen es beide. Für Flüge mit Aufzeichnung gilt dasselbe. Angehakte Touren zeigen auf der Karte nur ihre eigenen
    Fotos.
  - Hat eine Tour oder ein Flug dasselbe Foto schon selbst, siehst du es nur einmal, als deren eigenes. Löschst du es dort,
    steht danach das aus dem Fotoordner da.
  - Ist der Ordner gerade nicht angeschlossen, bleiben die kleinen Vorschauen; groß steht „Datei fehlt“.
- **Notizen:** Der Reiter „Notizen“ zeigt Sprach- und Textnotizen nach Zeit. Ein Klick öffnet
  eine Notiz im Textfeld; gespeichert wird nach einer kurzen Tipppause, beim Verlassen des
  Felds, beim Wechsel zu einer anderen Notiz oder Tour und beim Schließen des Fensters. „＋ Neue Notiz“ gehört zum Abschnitt, der im Reiter „Abschnitte“
  gewählt ist, sonst zur ganzen Tour. Mikrofon und Stift in der Liste zeigen, ob es eine Aufnahme und
  einen Text gibt. Notizen mit Ort stehen als Pins über ihrer Stelle auf der Karte mit
  denselben Symbolen; ein Klick darauf öffnet die Notiz.
- **Transkription:** „Transkribieren“ wandelt eine Sprachnotiz auf diesem Rechner in Text um.
  „Audio löschen“ entfernt danach nach Rückfrage die Aufnahme, der Text bleibt. Nötig sind
  `ffmpeg`, whisper.cpp und das Sprachmodell.
- **Energie:** Unter „Alle Werte“ steht bei Wandern, Skitour, Rad und MTB die Zeile „Energie“,
  geschätzt aus den Körperdaten, z. B. „ca. 410 kcal · 1.720 kJ“. Die Zahl ist der Verbrauch
  zusätzlich zum Grundumsatz, darunter steht „gesamt ca. 540 kcal“ mit dem Grundumsatz. kcal
  sind auf 10 gerundet (ab 1000 auf 50), kJ auf 10 (ab 5000 auf 100). Haben Abschnitte keinen
  Wert, sagt die Zeile „ohne Abschnitte ohne Angabe“. Fehlen die Körperdaten, steht dort
  „Körperdaten fehlen“; ein Klick führt zu ihnen. Solange die Tour noch nachgerechnet wird, steht
  „wird berechnet“. Lässt sich die Zahl aus der Tour gar nicht rechnen (etwa eine Radtour aus
  einer GPX-Datei ohne Zeiten), steht „nicht berechenbar“. Liegt sie unter 5 kcal, steht „unter
  10 kcal“. Andere Sportarten und Flüge haben keine Zeile, ebenso übernommene Touren, die
  nicht in der eigenen Statistik zählen. Im Reiter „Abschnitte“ hat jeder Abschnitt außer den
  Pausen seinen eigenen Wert. Die Zahl wird nirgends gespeichert und geht in keinen Export.
- **Zusatzgewicht:** Darunter steht das Feld „Zusatzgewicht“ in kg (Rucksack, Taschen, Einkauf).
  Gespeichert wird mit Enter und beim Verlassen des Felds, die Energie zieht sofort nach; leer
  heißt kein Zusatzgewicht. Erlaubt sind 0 bis 100 kg, sonst bleibt die Eingabe mit einem Hinweis
  stehen. Das Zusatzgewicht geht mit dem Abgleich auf die anderen Geräte des Kontos.
- **Körperdaten:** Geschlecht, Geburtsjahr, Größe, Gewicht und Radgewicht (vorbelegt mit 14 kg),
  nur für die Energie. Mit Konto stehen sie unter **Einstellungen → Konto**, ohne Konto unter
  **Einstellungen → Körperdaten**. „Speichern“ (oder Enter) übernimmt sie; ein Wert außerhalb
  der Grenzen (Geburtsjahr ab 1900, Größe 80–250 cm, Gewicht 20–300 kg, Radgewicht 0–50 kg) bleibt
  mit einem Hinweis stehen. Ein neues Gewicht gilt ab heute: ältere Touren behalten ihre Zahl. Die
  Zeile darunter sagt, wo die Daten liegen: „Nur auf diesem Gerät“ (ohne Konto) oder
  „Verschlüsselt auf dem Server · auf diesem Gerät lesbar“. Steht dort „Passwort nötig, um mit
  dem Server abzugleichen“, öffnet „Passwort eingeben“ ein Feld für das Passwort des Kontos;
  bis dahin rechnet Base mit den Daten auf diesem Rechner weiter. Der Server sieht die
  Körperdaten nur verschlüsselt (siehe [SERVER.md](SERVER.md#körperdaten)).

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

### Fotos einordnen und finden

Ein Modell in Ollama sieht sich jedes Foto einmal an und merkt sich, was darauf ist: die Art, wie viele
Menschen deutlich zu sehen sind, ein paar Stichwörter und einen kurzen Satz. Danach findest du Fotos
sofort, auch ohne Ollama. **Dabei verlässt nichts den Rechner:** Die Fotos gehen nur an Ollama auf diesem
Rechner. An den Fotos und Touren ändert sich nichts. Welches Modell das macht und wie du es holst, steht
unter [Kreativ](#kreativ); es ist das, das für Bücher die Fotos bewertet. Kann es nicht schreiben, ordnet das
Modell für die Texte die Fotos ein. Zum Einordnen braucht Base außerdem `ffmpeg`, auch für JPEG-Fotos.

**Einordnen:**

- **Eine Tour:** im Reiter „Fotos“ auf „Fotos einordnen“ klicken. Später heißt der Knopf „Einordnen“ und
  holt nach, was noch fehlt.
- **Alle Touren:** **Einstellungen → Kreativ → „Alle Fotos einordnen“**.
- **Nach einem Buch:** Ist ein Buch mit Modell fertig, ordnet Base die Fotos seiner Touren von selbst ein.

Das läuft im Hintergrund, und du siehst, wie weit es ist. Entsteht gerade ein Buch oder ein neuer Text,
wartet es so lange. Nach einem neuen Text geht es erst nach etwa zwei Minuten von selbst weiter, damit das
Modell für den nächsten Text bereit bleibt. Mit „Anhalten“, beim Beenden von Base und beim Wechsel des
Kontos hört es auf. Was fertig ist, bleibt; „Einordnen“ macht dort weiter. Gibt das Modell zu einem Foto
keine brauchbare Antwort, bleibt es offen, und der nächste Lauf versucht es noch einmal, nach den anderen.

**Suchen:** Sobald ein Foto eingeordnet ist, steht über den Fotos ein Suchfeld, darunter die Arten
Landschaft, Menschen, Unterkunft, Bauwerk und Detail. Beides geht auch zusammen.

- Groß oder klein ist egal. „berg“ findet auch „Bergbahn“ und „Eisberg“, „Hütten“ auch „Berghütte“. Bei
  mehreren Wörtern müssen alle passen.
- „Menschen“ findet jedes Foto, auf dem jemand deutlich zu sehen ist, als Art und als Suchwort.
- Was in keine dieser Arten passt, ist „Sonstiges“. Dafür gibt es keinen Knopf, diese Fotos stehen nur unter
  „Alle“.
- Gesucht wird nach Wörtern, nicht nach dem Sinn: Findest du nichts, nimm ein anderes Wort.
- Die Suche gilt für das Raster. Der Filmstreifen, die Pins und die Pfeile der großen Ansicht gehen
  weiter durch alle Fotos der Tour.
- **„alle Touren“** sucht überall und zeigt zu jedem Foto Tour und Tag, zuerst 60 Fotos, dann „Mehr zeigen“.
  Ein Klick öffnet die Tour mit dem Foto. „alle Touren“ ist danach aus, das Suchwort bleibt: Einmal
  anhaken, und du bist wieder bei den Treffern. Fotos aus Fotoordnern findet das nicht, dafür ist der Bereich
  [Fotos](#fotos-alle-auf-einmal) da. In der offenen Tour findet die Suche auch sie, sobald sie im Bereich **Fotos** eingeordnet sind.

Satz und Stichwörter stehen auch in der großen Fotoansicht. Ändern kannst du sie nicht.

Fotos von Flügen ordnet Base nicht ein. In Trail siehst du nichts davon, und der Abgleich bringt es auch
nicht auf einen anderen Rechner: Dort ordnest du die Fotos noch einmal ein.

### Fotos: alle auf einmal

Der Bereich **Fotos** in der Leiste zeigt alle Fotos deiner Touren und deiner
[Fotoordner](#fotoordner) zusammen, nach Monaten geordnet, die neuesten oben. Fotos ohne Datum stehen am
Ende. Liegt dasselbe Foto mehrfach da, etwa in einer Tour und in einem Ordner, siehst du es einmal, als
Foto der Tour.

- **Suchen:** mit einem Wort, einer Art oder beidem, wie [in einer Tour](#fotos-einordnen-und-finden).
  Finden lässt sich nur, was schon eingeordnet ist.
- **Quelle:** alle, nur Touren oder ein bestimmter Fotoordner.
- **Zeitraum:** „Jahr von“ und „Jahr bis“, dazu ein Monat. Ohne Jahr gilt der Monat für alle Jahre: „Juli“
  zeigt die Fotos aus jedem Juli.
- **Einordnen:** Der Knopf nimmt sich immer alle offenen Fotos vor, auch wenn du gerade nur einen Teil
  siehst: die der Touren und die aller Fotoordner, die angeschlossen sind. Zuerst kommen die Touren dran, dann die neuesten Fotos der Ordner. **Das dauert etwa
  2 Sekunden je Foto**: 1.000 Fotos gut eine halbe Stunde, 30.000 Fotos rund 17 Stunden. Base zeigt
  vorher, wie lange es ungefähr dauert. Du kannst jederzeit anhalten oder Base schließen; was fertig ist,
  bleibt, und „Einordnen“ macht dort weiter. Jedes Foto kommt nur einmal dran. Geht dabei eine Platte weg,
  sagt Base das. Schließ sie wieder an, klicke bei ihrem Ordner auf „Neu einlesen“ und danach wieder auf
  „Einordnen“.
- **Große Ansicht:** Ein Klick oder `Enter` öffnet ein Foto, die Pfeile oder die Pfeiltasten blättern,
  `Escape` schließt. Dort stehen Datum, Satz und Stichwörter, dazu der Name der Tour mit „Zur Tour“ oder
  der Ort der Datei mit „Im Ordner zeigen“; das öffnet die Dateiverwaltung deines Rechners.

### Fotoordner

Unter **Einstellungen → Fotoordner** nennst du Base Ordner mit Fotos, auf diesem Rechner oder auf einer
angeschlossenen Platte. **In diesen Ordnern ändert Base nichts:** Es liest nur. Es verschiebt, benennt und
löscht dort keine Datei, auch nicht mit „Entfernen“ oder „Aufräumen“.

**Hinzufügen:** „Ordner hinzufügen“ klicken und den Ordner wählen. Alle Unterordner gehören dazu, versteckte
nicht. Base liest die Fotos gleich im Hintergrund ein; „Anhalten“ geht jederzeit. Nach neuen Fotos sieht
es bei jedem Start und wenn du auf „Neu einlesen“ klickst.

**Was Base liest:** JPEG, HEIC, PNG und WebP. Videos, RAW-Dateien und Verknüpfungen lässt es aus und sagt,
wie viele es waren. Für die kleinen Vorschauen, für HEIC in groß (auch für AVIF-Bilder, die auf `.heic`
enden) und zum Einordnen muss `ffmpeg` installiert sein. Dateien mit der Endung `.avif` liest Base nicht.

**In den Touren:** Die Fotos, die auf einer Tour oder einem Flug entstanden sind, siehst du auch dort. Welche das
sind, steht unter [Touren](#touren).

**Doppelte Fotos:** Liegt dasselbe Foto mehrmals in deinen Ordnern, zeigt und zählt Base es nur einmal.

**Datum:** Es kommt aus den Aufnahmedaten im Foto, sonst aus dem Dateinamen (etwa
`IMG-20240512-WA0003.jpg`). Fehlt beides, steht das Foto unter „Ohne Datum“.

**„… nicht lesbar“:** Ein Klick zeigt, welche Dateien es sind, etwa beschädigte oder solche, die Base nicht
öffnen darf. Die anderen Fotos hält das nicht auf. Dateien, die sich nicht öffnen ließen,
versucht Base bei jedem Einlesen wieder. Beschädigte oder halb kopierte versucht es erst wieder, wenn sie sich
geändert haben oder du auf „Neu einlesen“ klickst.

**„Nicht angeschlossen“** heißt: Base findet den Ordner gerade nicht, oder er ist leer, zum Beispiel weil die
Platte nicht eingesteckt ist. Auch ein Ordner, aus dem du alle Fotos herausgenommen hast, heißt so; seine
Fotos zählt Base nie als fehlend. Nichts geht verloren. Du findest die Fotos weiter und siehst die kleinen
Vorschauen. Steck die Platte wieder an und klicke auf „Neu einlesen“.

**Umbenannt, verschoben, umgezogen:** Base erkennt ein Foto an seinem Inhalt. Benennst du eine Datei um oder
verschiebst sie innerhalb des Ordners, bleibt sie nach dem nächsten Einlesen eingeordnet. Bearbeitest du ein
Foto, ist es für Base ein neues.

- **Fotos von einem Fotoordner in einen anderen verschoben:** Lies zuerst **alle** Ordner neu ein. Erst danach
  „Aufräumen“ oder „Entfernen“, sonst weiß Base noch nicht, wo die Fotos jetzt liegen, und vergisst, wie sie
  eingeordnet sind.
- **Der ganze Ordner ist umgezogen:** „Ort ändern“ wählen, nicht „Entfernen“.
- **Du willst auch den Ordner darüber:** Kennt Base nur einen Ordner darin, wähle bei ihm „Ort ändern“ und dann
  den Ordner darüber; alles bleibt eingeordnet. Liegen zwei bekannte Ordner darin, geht das nicht: Ein
  Fotoordner darf keinen anderen enthalten.

**„… Fotos fehlen“:** Diese Dateien sind nicht mehr im Ordner. Die Fotos erscheinen nicht mehr unter „Fotos“,
aber Base merkt sich noch, was darauf war, falls sie wiederkommen. Kann Base eine Datei oder einen
Unterordner nicht öffnen, zählt es keine weiteren fehlenden Fotos: Sie könnten ja dort liegen. Das ändert sich, sobald
sich beim Einlesen wieder alles öffnen lässt.

**Was beim Aufräumen und Entfernen geschieht:**

| | Fotos auf der Platte | Was Base über sie weiß (Einordnung, Vorschau) |
|---|---|---|
| **Aufräumen** | bleiben | vergisst Base für die fehlenden Fotos in allen angeschlossenen Ordnern |
| **Entfernen** | bleiben | vergisst Base für alle Fotos dieses Ordners |

Beides fragt vorher und wartet, bis kein anderer Ordner mehr eingelesen wird; so lange ist der Knopf gesperrt.
Liegt ein Foto noch in einem anderen Fotoordner oder in einer Tour, bleibt es dort
eingeordnet. Fügst du einen entfernten Ordner wieder hinzu, müssen seine Fotos neu eingeordnet werden; bei
vielen Fotos dauert das Stunden. Fertige [Fotokalender](#fotokalender) und [Jahresrückblicke](#jahresrückblick) bleiben,
wie sie sind: Sie haben eigene Kopien ihrer Fotos.

Fotoordner gelten nur auf diesem Rechner: Der Abgleich nimmt sie nicht mit. Mit Konten sieht jedes Konto nur
seine eigenen Ordner (siehe [Konten in Base](SERVER.md#konten-in-base)).

### Personen

Im Bereich **Fotos** gibt es neben „Alle Fotos“ den Reiter **Personen**. Base findet Gesichter auf den Fotos
deiner Touren und Fotoordner, legt ähnliche zusammen und fragt dich, wer das ist. Ein Name genügt, dann findest du
„emma schnee“. Fotos von Flügen durchsucht Base nicht.

**Alles bleibt auf diesem Rechner:** Kein Foto, kein Gesicht und kein Name wird übertragen, auch nicht beim
Abgleich. An den Fotos ändert sich nichts.

**So fängst du an:**

1. **Fotos → Personen → „Gesichtsmodell laden (261 MB)“** anklicken. Das ist nur einmal nötig und das Einzige,
   wofür Base hier ins Internet geht. Dazu muss `ffmpeg` installiert sein.
2. Base sucht dann von selbst nach Gesichtern, später auch auf neuen Fotos. Auf einem Prozessor mit 32 Threads
   schafft es etwa 12 Fotos je Sekunde, 30.000 Fotos also in rund 45 Minuten; auf einem kleineren dauert es mehrere
   Stunden. Du kannst dabei weiterarbeiten. „Anhalten“ gilt bis zum nächsten Start von Base, „Weiter suchen“ macht
   dort weiter, wo es war.
3. Sobald Base drei ähnliche Gesichter gefunden hat, fragt es unter „Wer ist das?“.

Der Haken **„Nach Gesichtern suchen“** schaltet die Suche ganz aus. Die Namen, die es schon gibt, bleiben und sind
weiter zu sehen.

Die Suche nutzt ein Viertel der Threads des Prozessors, höchstens 8. Ordnet Base zugleich neu zu, wer wer ist, braucht es
für kurze Zeit doppelt so viel, bei 32 Threads also 16. Bei Zehntausenden Gesichtern kann dieses Zuordnen einige
Sekunden bis etwa eine Minute dauern; so lange stehen noch die alten Namen da. Nach dem Start von Base sind es
zuerst nur die Namen, die du bestätigt hast, und die Zahlen bei den Personen sind so lange kleiner.

**„Wer ist das?“** zeigt bis zu zwölf Beispiele einer Person, „Alle zeigen“ den Rest. Gehört ein Gesicht nicht dazu,
klicke es an, dann ist es abgewählt. Tippe den Namen ein und drücke `Enter`; bekannte Namen schlägt Base vor.
Bestätigt sind damit nur die Gesichter, die du gesehen hast. Die übrigen ordnet Base selbst zu. Dieselbe Person
kann in mehreren Gruppen stehen: Gib ihr einfach wieder denselben Namen. „Nicht wichtig“ blendet Fremde aus, auch
sehr ähnliche Gesichter, die später dazukommen; „Wieder zeigen“ holt nach einer Rückfrage alle zurück.

**„Ist das Emma?“** fragt Base, wenn es nicht sicher ist: „Ja“, „Nein“ oder „Jemand anders“. Ein Klick auf das
Gesicht zeigt das ganze Foto. Unten steht nach jeder Antwort „Rückgängig“; es nimmt die letzte zurück.

**Am Foto:** In der großen Ansicht, auch in „Touren“, stehen die Namen der Personen beim Foto. „Gesichter zeigen“
legt Rahmen um die Gesichter. Ein Klick auf einen Rahmen öffnet das Feld, in dem du einen Namen gibst oder einen
falschen berichtigst („Das ist nicht Emma“). So benennst du auch jemanden, der nur auf einem oder zwei Fotos ist.
Was du selbst sagst, gilt dauerhaft; Base rechnet danach neu, wer auf den anderen Fotos ist.

**„Person hinzufügen“** hilft bei Personen, die selten auf Fotos sind: Name eintippen, ein Foto oder mehrere wählen
und, wenn mehrere Leute darauf sind, das richtige Gesicht anklicken. Die Fotos müssen in keinem Fotoordner liegen
und bleiben, wo sie sind; Base behält davon nur das Gesicht. War es das falsche: „⋯“ bei der Person →
**„Hinzugefügte Fotos …“ → „Entfernen“**. Dort stehen alle bestätigten Gesichter, deren Foto Base nicht zeigt, auch
die, deren Foto in keinem Fotoordner mehr liegt.

**Umbenennen, zusammenführen, löschen:** unter „⋯“ bei der Person. Gibst du ihr den Namen einer anderen, werden beide
nach einer Rückfrage eine Person; das lässt sich nicht zurücknehmen. „Person löschen“ vergisst den Namen und auf
welchen Fotos sie ist. Die Fotos bleiben.

**Suchen:** Ein Klick auf eine Person zeigt alle ihre Fotos. In der Suche geht der Name wie ein Wort, auch zusammen mit
anderen: „emma schnee“, „oma opa“. Das gilt unter „Alle Fotos“, in „Touren“ und beim Tauschen eines Fotos im
[Fotobuch](#kreativ) oder [Fotokalender](#fotokalender). Der Anfang des Namens genügt. Nur nach dem Namen suchen geht auch, bevor die Fotos
[eingeordnet](#fotos-einordnen-und-finden) sind. Gefunden wird nur, wo Base sicher ist; was es noch fragt, fehlt.

**Alles vergessen:** **Einstellungen → Personen → „Alle Personendaten löschen“** entfernt nach einer Rückfrage alle
Namen, Gesichter und Antworten deines Kontos und schaltet die Suche aus. Die Fotos und das Gesichtsmodell bleiben,
ebenso fertige [Fotokalender](#fotokalender) und [Jahresrückblicke](#jahresrückblick) mit ihren Kopien der Fotos; wer
darauf ist, steht dort nicht, außer jemand hat es selbst in einen Titel oder in Stichworte geschrieben. Zurücknehmen
lässt sich das nicht.

**Gut zu wissen:**

- Gesichter unter 40 Pixeln findet Base nicht, und Gesichter von der Seite übersieht es manchmal.
- Ein „Nein“ gilt für dieses eine Foto. Liegt dasselbe Bild noch einmal verkleinert da, etwa aus WhatsApp, fragt
  Base dort womöglich noch einmal.
- Löschst du ein Foto einer Tour oder die ganze Tour, sind auch die Namen darauf weg, ebenso wenn der Abgleich die
  Löschung von einem anderen Gerät bringt. Liegt dasselbe Foto noch in einem Fotoordner, bleiben sie.
- Beim „Aufräumen“ und „Entfernen“ eines Fotoordners behält Base die Gesichter, zu denen du etwas gesagt hast. Kommt
  der Ordner wieder dazu, gelten deine Antworten weiter.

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

### 3D-Replay

Ein Flug mit Track läuft noch einmal in 3D über dem Gelände ab.

- **Knopf:** „3D-Replay“ steht im Bereich unter der Karte neben „Flugdaten“. Grau ist er, wenn
  der Flug keine Höhen hat oder unter keinem seiner Punkte eine installierte, nicht
  ausgeblendete Region mit Höhendaten liegt; der Grund steht im Tooltip („Kein 3D-Replay: …“).
  Kommt eine passende Region dazu oder wird sie wieder eingeblendet, geht er wieder.
- **Leiste** über dem unteren Kartenrand: „Abspielen“/„Pause“, Tempo (1× bis 120×, Vorgabe 10×),
  der Schieber für die Stelle im Flug, die Kamera-Art, darunter die Werte der Stelle (Uhrzeit,
  Höhe, Höhe über Grund, Steigen/Sinken, Geschwindigkeit über Grund) und × zum Schließen. Am Ende
  hält es an; „Abspielen“ beginnt dann wieder vorn. Ein Klick ins Höhenprofil springt an diese
  Stelle; die Marke im Profil zeigt, wo das Replay gerade ist.
- **Kamera „Verfolgen“** (beim Öffnen): Der Schirm bleibt in der Bildmitte. Das Mausrad zoomt,
  Ziehen mit der rechten Maustaste dreht und kippt um ihn, auch während es läuft.
  Ziehen mit der linken Maustaste verschiebt das Bild und schaltet auf „Frei“.
- **Kamera „Frei“:** Die Karte bewegt sich wie sonst; der Schirm fliegt durchs Bild. „Verfolgen“
  holt ihn sofort zurück in die Mitte, mit Richtung und Neigung von jetzt und dem Zoom von vorher;
  was in „Frei“ mit dem Mausrad gezoomt wurde, kommt dazu.
- **Tasten:** Leertaste startet und hält an, ← und → springen 10 s, mit Umschalt 60 s, `Escape`
  schließt.
- **Linie:** Der geflogene Teil ist nach Steigen gefärbt: blau Sinken, hell um null, rot Steigen
  (voll ab 3 m/s), mit dunklem Rand. Der kommende Teil ist blass. Blasse, dünne gerade Stücke
  sind Lücken der Aufzeichnung (mehr als 30 s ohne Punkt). Ein weißes Lot führt vom Schirm zum
  Boden. Die Linie des Flugs auf dem Boden ist während des Replays dünn und halb durchsichtig.
- **„ca. … über Grund“:** GPS- und Druckhöhe liegen oft Dutzende Meter neben dem Höhenmodell.
  Steht der Flug an Start oder Landung am Boden, gleicht Base die Linie dort an das Gelände an
  (höchstens 150 m, dazwischen über die Zeit gemischt). Die Höhe über Grund ist dann ein
  Schätzwert, kein Messwert, und steht mit „ca.“. „Höhe“ bleibt der aufgezeichnete Wert wie im
  Flugbuch. Wo keine Höhendaten sind, steht „– über Grund“ und die Karte ist dort flach.
- **Schließen:** mit ×, dem Knopf „3D-Replay“, `Escape`, einer anderen Tour oder einem anderen
  Bereich. Die Karte ist danach wie vorher: flach, mit Ausschnitt, Zoom, Richtung und Neigung von
  vor dem Öffnen (bei einer anderen Tour zeigt sie dann diese). Ändern sich die Zeiten des Flugs
  („Zeiten ändern“), schließt das Replay ebenfalls. Steht das Replay still, zeichnet Base nichts neu.

Die Sicherung der Flüge steht unter [Daten und Backup](#daten-und-backup). Mit einem Konto gleicht Base die Flüge mit dem
Server und mit Sky ab (siehe [Flüge im Abgleich](SERVER.md#flüge-im-abgleich)); das ersetzt keine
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
- **Touren:** Kacheln Distanz, Aufstieg (mit Abstieg), In Bewegung (mit Pausen), Touren und
  Energie; „Aktivität“ als Balken, umschaltbar zwischen Zeit, Distanz, Aufstieg und Energie; „Sportarten“ mit
  den Summen je Sportart, nach der gewählten Messgröße geordnet. Eine Tour mit mehreren
  Sportarten zählt je Abschnitt bei dessen Sportart; Rasten zählen nur zu den Pausen.
  Höhenmeter kommen aus dem Gelände, wenn eine installierte Region mit Höhendaten die ganze Tour
  abdeckt, sonst vom GPS.
- **Energie bei den Touren:** Die fünfte Kachel „Energie“ zeigt die Summe der Energie der Touren
  im Zeitraum, mit „ca.“ und auf 10 kcal, ab 1.000 kcal auf 50 gerundet, wie die Zeile „Energie“ einer Tour (siehe
  [Touren](#touren)). Sie ist netto, also „zusätzlich zum Grundumsatz“. Ohne vollständige
  Körperdaten steht dort „–“ und „Körperdaten fehlen“. „ohne 1 Tour“ bzw. „ohne N Touren“ heißt:
  so viele Touren des Zeitraums haben für mindestens einen Abschnitt keine Energie (Longboard,
  eine Tour ohne Zeiten, ein Abschnitt einer Sportart ohne Formel); ihre übrigen Abschnitte
  zählen mit. Die Messgröße „Energie“ zeigt die Balken nach Energie und ordnet die Sportarten
  danach; jede Sportart mit einem Wert hat „· ca. … kcal“ am Ende ihrer Zeile. Übernommene
  Touren zählen nur, wenn sie „zählt“ haben, dann mit den eigenen Körperdaten. Energie zählt
  nicht in Rekorden und Meilensteinen, und keine Summe wird gespeichert oder abgeglichen.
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
  Statistik den Datenordner sichern** (siehe [Daten und Backup](#daten-und-backup)).

Wie die Zahlen entstehen, steht in [docs/ALGORITHMEN.md](ALGORITHMEN.md), Abschnitt 11.

**Statistik in Sky:** Auch Sky zeigt eine Statistik der Flüge („Flüge“ → „Statistik“, gleiche Zeiträume,
Kacheln, Rekorde und Meilensteine wie hier). Sie unterscheidet sich von der in Base: Sie gilt für das
Gerät und rechnet nur die dort aufgezeichneten Flüge (alle IGC-Dateien im Flugordner, gleich von
welchem Konto), und zwar nur solche mit erkanntem Start; überlappen sich zwei Aufzeichnungen,
zählt die längere. Es gibt keinen Startwert, keine von Hand eingetragenen Flüge und keine Startplätze;
das vollständige Flugbuch steht in Base. Start und Landung erkennt Sky je Datei ohne Gelände, die
Flugzeit kann daher leicht von der in Base abweichen. Die Werte je Datei merkt Sky nur im Speicher:
Das erste Öffnen nach dem Start der App liest alle Dateien einmal.

## Kreativ

„Kreativ“ in der Leiste macht aus Touren ein **Fotobuch** im Format A4 quer. Base wählt die Fotos aus,
verteilt sie auf die Seiten und setzt Notizen, Strecke und Höhenprofil dazu. In einem Buch aus mehreren
Touren stehen die ohne Fotos und Notizen zusammen in einer Tabelle am Ende, mit ihren Wegen als kleine
Linien daneben. Ältere Bücher ohne diese Tabelle bleiben, wie sie sind; „⋯ → Neu erstellen …“ macht aus
denselben Touren ein weiteres Buch mit ihr. Flüge kommen nicht hinein.
Deine Fotos und Touren werden dabei nur gelesen.

Auch **Fotokalender** entstehen hier, aus den Fotos der Touren und der Fotoordner (siehe
[Fotokalender](#fotokalender)), und **Jahresrückblicke** aus den Touren, Flügen und Fotos eines Jahres (siehe
[Jahresrückblick](#jahresrückblick)).

**Ein Buch machen:**

1. „Neues Buch“ klicken. Oder in „Touren“ bei einer offenen Tour „⋯ → Buch erstellen“: Dann sind sie
   und die auf der Karte angehakten Touren schon ausgewählt.
2. Die Touren anhaken. Darunter steht, wie viele Fotos und Notizen sie haben. Gibt es Fotos von Tagen,
   an denen die Tour nicht war, fragt Base, ob sie mitkommen.
3. Wenn du willst: den Umfang wählen (je Tag höchstens 4, 8 oder 15 Fotos) und einen Titel eintippen.
   Beides kann bleiben, wie es ist.
4. „Buch erstellen“ klicken. Das Buch entsteht im Hintergrund, du kannst weiterarbeiten; ein Punkt am
   Symbol zeigt, dass es noch läuft. Es entsteht immer nur ein Buch, ein
   Kalender oder ein Rückblick zur gleichen Zeit.

Das fertige Buch liegt an Stelle der Karte. Blättern: mit den Pfeilen links und rechts, den
Pfeiltasten, `Pos1` und `Ende`. „Nicht alles ist im Buch“ sagt, was fehlt und warum. Das gilt für das
Buch, wie es erstellt wurde; was du danach selbst änderst oder weglässt, steht dort nicht.

**Ein Buch ändern:** Du kannst es lassen, wie es ist, oder auf der Seite anklicken, was dir nicht gefällt.
Links steht dann, was damit geht. `Escape` oder ein Klick daneben nimmt die Auswahl zurück. Alles wird
sofort gespeichert und ist beim nächsten Start noch da; deine Fotos, Notizen und Touren ändern sich nie.

- **Ein Foto:** „Anderes Foto“ zeigt die übrigen Fotos dieses Tages, zuerst die, die noch nicht im Buch
  sind. Ist das neue schon im Buch, tauschen die beiden ihre Plätze; geht das mit den Formaten nicht, sagt
  Base es. „Weglassen“ verteilt die anderen neu, aber nur auf dieser Doppelseite. „Ausschnitt schieben“
  geht, wenn vom Foto etwas abgeschnitten ist: mit der Maus ziehen oder die Pfeiltasten nehmen, dann
  „Fertig“. Für das Titelfoto auf dem Einband stehen alle Fotos des Buchs zur Wahl. Über den Fotos kannst
  du nach dem suchen, was darauf ist, wie bei
  [einer Tour](#fotos-einordnen-und-finden). „Einordnen“ nimmt sich dort alle Fotos der Touren des Buchs vor,
  nicht nur die gezeigten.
- **Einen Text:** im Feld ändern. Gespeichert wird, sobald du das Feld verlässt, bei Titel und
  Unterschriften auch mit `Enter`. Unter dem Feld steht, wie lang er sein darf. „Leeren“ nimmt ihn aus dem
  Buch. Emojis werden nicht gedruckt: Im Text bleiben sie stehen, auf der Seite und im PDF fehlen sie.
- **Einen Text neu schreiben lassen:** „Neu schreiben lassen“ fragt das Modell noch einmal. Wenn du magst, sag
  ihm vorher unter „Was soll anders werden?“, was du willst, etwa „Wetter weglassen, dafür die Hütte
  beschreiben“; `Enter` schickt es ab. Dein Wunsch bleibt stehen, bis du einen anderen Text wählst. Namen und
  Zahlen daraus darf das Modell benutzen, nur in einem Zitat nicht: Dort steht nur, was in deiner Notiz
  steht. Einen fertigen Satz schreibst du besser gleich selbst in das Textfeld. Das Neuschreiben kann ein paar
  Minuten dauern, du kannst so lange weitermachen. Der neue Text ist erst ein Vorschlag: „Übernehmen“ setzt
  ihn ein, mit „Behalten“ bleibt deiner. Es geht immer nur ein Text zur gleichen Zeit und nicht, solange ein
  Buch entsteht. Lies auch diese Texte, bevor du druckst.
- **Die ganze Doppelseite** (nichts angeklickt): „Andere Aufteilung“ zeigt die nächste, die zu den Fotos
  passt. „Doppelseite weglassen“ nimmt sie aus dem Buch: Beim Blättern bleibt sie blass stehen, im PDF und in
  den Seitenzahlen fehlt sie, und „Zurückholen“ bringt sie wieder. Das geht auch mit der Karte einer Tour
  und mit der Tabelle.

Was du geändert hast, steht links unter „Geändert“. **„Vorschlag zurückholen“** nimmt genau diese eine
Änderung zurück, auch Tage später. Hat ein Zitat neben den Fotos keinen Platz, sagt Base das; oft hilft es,
ein Foto wegzulassen.

**Neue Fotos und Notizen** kommen nicht von selbst in ein fertiges Buch. Hast du einer Tour später welche
hinzugefügt, nimm „⋯ → Neu erstellen …“: Das macht aus denselben Touren ein weiteres Buch, ohne deine
Änderungen; das alte bleibt. Auch wenn eine Tour später gelöscht wird, bleibt das Buch, wie es ist. Nur
andere Fotos aus dieser Tour gibt es dann nicht mehr zur Auswahl.

**Was das Modell macht:** Ein Modell in [Ollama](https://ollama.com) bewertet die Fotos, damit die
besseren ins Buch kommen, und schreibt Unterschriften, Tagestexte, Zitate aus deinen Notizen und bei
mehreren Touren einen Titel. Sprachnotizen ohne Text wandelt Base vorher um, wenn die Spracherkennung
eingerichtet ist (siehe [Touren](#touren)); der Text steht danach auch an der Notiz. **Nichts davon
verlässt den Rechner:** Fotos und Notizen gehen nur an Ollama auf diesem Rechner, eine Adresse woanders
lehnt Base ab. **Lies die Texte, bevor du das Buch drucken lässt:** Ein Modell kann etwas erfinden (was
geprüft wird, steht unter [Fotobuch in KOMMANDOZEILE.md](KOMMANDOZEILE.md#mit-einem-modell)).

**Was draußen bleibt:** Fotos, die das Modell für ungeeignet hält (Bildschirmfotos, Buchseiten, Intimes) oder
nicht beurteilen kann, kommen nicht ins Buch, ebenso solche, deren Stichworte von Privatem sprechen. „Anderes
Foto“ bietet sie nicht an; nur die Suche dort findet sie noch. Ohne Modell bleiben allein die Stichworte.
Base sagt dann, wie viele Fotos niemand geprüft hat: Sieh sie selbst durch. Für [Kalender](#fotokalender) und
[Rückblicke](#jahresrückblick) gilt dasselbe.

**Welche Modelle:** Base nimmt von selbst `gemma4:31b` zum Bewerten und `muse-glimmer-1.5` zum
Schreiben, sonst ein anderes passendes, das in Ollama da ist. Holen kann man sie im Terminal, einmalig
und aus dem Netz:

```sh
ollama pull gemma4:31b
ollama pull muse-glimmer-1.5
```

Die Texte eines [Rückblicks](#jahresrückblick) schreibt auch `gemma4:31b`, solange in den Einstellungen kein anderes
gewählt ist: Es bleibt dort näher bei den Tatsachen.

Andere wählt man unter **Einstellungen → Kreativ**; „Prüfen“ sagt, ob Ollama antwortet. Ohne Ollama
heißt der Knopf „Ohne Texte erstellen“: Das Buch entsteht trotzdem, mit den Fotos nach Schärfe und
Belichtung und mit schlichten Texten.

**Angehalten:** „Abbrechen“ hält das Buch an, ebenso das Beenden von Base, ein Wechsel des Kontos oder
ein Modell, das nicht mehr antwortet. Was fertig ist, bleibt, und „Fortsetzen“ macht dort weiter.
Antwortet das Modell nicht mehr, gibt es auch „Ohne Modell fertigstellen“.

**Karten:** Zu jeder Strecke mit eigener Seite zeichnet Base eine Karte, wenn eine installierte und
eingeblendete Region die ganze Strecke enthält. Sonst steht nur die Linie da, und sie bleibt in diesem
Buch auch dann, wenn die Region später dazukommt; dafür das Buch neu erstellen. Karten aus dem Netz
benutzt Base dafür nie.

**PDF:** „Als PDF speichern …“ bietet zwei Arten an:

- **Zum Ansehen:** kleinere Datei für den Bildschirm.
- **Zum Drucken:** Fotos mit bis zu 300 dpi und rundum 3 mm Beschnitt für die Druckerei. Danach nennt
  Base je Tag die Fotos, die für einen guten Druck zu grob sind (unter 150 dpi). Im Buch sind sie
  trotzdem; sie sehen gedruckt nur unscharf aus.

In den Datenordner von Base lässt sich kein PDF speichern.

**Konto und Löschen:** Ein Buch gehört zu dem Konto, in dem es gemacht wurde; Bücher von vorher
übernimmt das erste Konto. „⋯ → Buch löschen …“ löscht nach einer Rückfrage nur das Buch. Wer unter
**Konto** sein Konto von diesem Rechner entfernt, löscht seine Bücher mit; der Dialog sagt, wie viele es
sind. Es gibt sie sonst nirgends (siehe [Daten und Backup](#daten-und-backup)).

### Fotokalender

Ein Fotokalender ist ein Wandkalender in A4 quer: ein Deckblatt und zwölf Monatsblätter mit einem bis vier Fotos und
einem Streifen mit den Tagen. Base wählt die Fotos aus. Danach lässt sich jedes Blatt ändern. Die Fotos selbst werden nur
gelesen und bleiben, wo sie sind.

**Einen Kalender machen:** In **Kreativ** auf „Neuer Kalender“ klicken.

- **Beginnt:** der erste Monat. Es muss kein Januar sein, es sind immer zwölf Monate.
- **Fotos aus:** den letzten 12 Monaten, den letzten 3 Jahren, allen Jahren oder bestimmten Jahren.
- **Quelle:** die Touren und die [Fotoordner](#fotoordner), jeder einzeln. Fotos ohne Datum kommen nicht hinein.
- **Wer soll vorkommen?** Zur Wahl stehen die benannten [Personen](#personen). Ist niemand gewählt, gelten alle gleich.
- **Titel** und **Zeile darunter** stehen auf dem Deckblatt.
- **Bundesland:** für die Feiertage. „Ohne Feiertage“ geht auch.
- **Geburtstage:** „Bearbeiten …“ öffnet die Liste.

Unten steht, wie viele Fotos es dafür gibt und für welche Monate es wenige sind. „Kalender erstellen“ beginnt. Der
Kalender entsteht im Hintergrund und öffnet sich danach. Solange ein Kalender, ein Buch oder ein Rückblick entsteht, kann
kein weiteres Werk beginnen. „Abbrechen“ hält an, ebenso das Beenden von Base oder ein Wechsel des Kontos. „Fortsetzen“
macht dort weiter. Antwortet das Modell nicht mehr, gibt es auch „Ohne Modell fertigstellen“.

**Wie Base auswählt:** Auf ein Blatt kommen Fotos aus demselben Monat, gleich aus welchem Jahr. Gibt es für einen Monat
gar keine, nimmt Base welche aus den Monaten daneben, notfalls aus denen zwei Monate entfernt. Das steht dann neben dem
Blatt („Aus September 2026“, „2 Fotos aus September 2026“), aber nicht im gedruckten Kalender. Fotos mit Menschen gehen
meist vor, zuerst die mit den gewählten Personen. Von fast gleichen Fotos eines Augenblicks bleibt das beste. Kein Foto
steht zweimal im Kalender. Liegt dasselbe Bild auch verkleinert da, etwa aus einem Messenger bis zu 30 Tage später,
nimmt Base möglichst nur das Original. Kennt Base die Gesichter auf den Fotos (siehe [Personen](#personen)), schneidet
es sie möglichst nicht an.

Ein Modell in Ollama bewertet dafür höchstens 150 Fotos, **nur auf diesem Rechner**. Ohne Ollama entsteht der Kalender
auch, dann zählen Schärfe und Belichtung. Texte schreibt das Modell für einen Kalender nicht. Besser wird die Auswahl,
wenn die Fotos vorher [eingeordnet](#fotos-einordnen-und-finden) sind.

**Feiertage und Geburtstage:** Base kennt die gesetzlichen Feiertage aller Bundesländer, ohne Internet. Gilt einer nur in
Teilen des Landes, gibt es dafür einen Haken, etwa Mariä Himmelfahrt in Bayern. In der Liste der Geburtstage stehen
Geburtstage und eigene Tage, jedes Jahr oder nur in einem. Mit Geburtsjahr steht im Kalender „Emma wird 3“, ohne
„Geburtstag Opa“. Ein Tag am 29. Februar steht in anderen Jahren am 28.

Die Liste gilt für alle Kalender. Ein fertiger Kalender ändert sich aber nicht von selbst: Neben ihm steht dann
„Geburtstage haben sich geändert“, und erst „Übernehmen“ trägt es ein. Soll ein Geburtstag in einem Kalender nicht
stehen, nimmt man neben dem Blatt den Haken weg. Das Bundesland lässt sich dort auch später ändern.

Sagt Base „Die Geburtstagsliste lässt sich nicht lesen“, hilft nur, Base zu beenden und die Datei `preset.json` (mit Konto
`preset-<Nummer des Kontos>.json`) aus dem Ordner `calendars/` im [Datenordner](#daten-und-backup) wegzuschieben: Danach
beginnt die Liste leer, oder man legt dort die Datei aus einer Sicherung hin.

**Blättern:** mit den Pfeilen neben dem Blatt, den Pfeiltasten, `Pos1` und `Ende`. Die Tasten gehen, solange nichts
ausgewählt ist.

**Ändern:** Alles wird sofort gespeichert.

- **Das ganze Blatt** (nichts angeklickt): „Andere Aufteilung“, die Zahl der Fotos von 1 bis 4 und „Andere Farbe“.
  „Blatt wie vorgeschlagen“ holt Fotos, Ausschnitte, Aufteilung und Farbe dieses Blatts wieder so her, wie Base sie
  gewählt hatte. Steht eines der Fotos inzwischen auf einem anderen Blatt, tauschen die beiden ihre Plätze, und auch
  das andere Blatt ändert sich.
- **Ein Foto:** auf dem Blatt anklicken. „Anderes Foto“ zeigt zuerst die Vorauswahl, dann alle Fotos aus diesem Monat.
  Die Suche darüber findet auch Fotos aus anderen Monaten, nach Inhalt oder Namen. Mit „Jahr von“, „Jahr bis“ und
  „Monat“ grenzt du sie ein; ohne Suchwort zeigt Base alle Fotos aus dem Zeitraum. Steht das neue Foto schon im
  Kalender, tauschen die beiden ihre Plätze. „Weglassen“ nimmt ein Foto vom Blatt. Beim letzten bleibt ein leeres Feld,
  ein Klick darauf zeigt wieder Fotos zur Wahl.
- **Der Ausschnitt:** „Ausschnitt schieben“ gibt es nur, wenn vom Foto etwas abgeschnitten ist: das Foto ziehen oder mit
  den Pfeiltasten schieben, dann „Fertig“. „Zurücksetzen“ nimmt das Schieben zurück, solange man noch dabei ist;
  „Automatisch“ (nur bei geändertem Ausschnitt) stellt den von Base wieder her.
- **Das Deckblatt:** Foto, Titel oder „Zeile darunter“ anklicken. „Andere Farbe“ gibt es auch hier.
- **„Rückgängig“** oder `Strg+Z` nimmt die letzte Änderung zurück, auch mehrmals und auch nach einem Neustart, bis zu 50
  Schritte. War sie auf einem anderen Blatt, zeigt Base dieses.

`Escape` oder ein Klick daneben nimmt die Auswahl zurück.

**Kopieren und neu erstellen:** „⋯ → Kopieren …“ macht einen zweiten Kalender mit allen Änderungen, zum Beispiel mit
anderem Titel für Oma und Opa. Beide sind danach unabhängig. „⋯ → Neu erstellen …“ öffnet das Formular mit den Angaben
von damals; Titel, „Zeile darunter“, Bundesland und die Haken der Feiertage sind die, die der Kalender jetzt hat. Daraus
entsteht ein weiterer Kalender, für den Base die Fotos neu auswählt: Was an den Blättern geändert wurde, kommt nicht mit.
Der alte bleibt.

**„Hinweise vom Erstellen“** sagt, was beim Erstellen nicht ging, etwa welcher Monat ohne Foto blieb. Das gilt für den
Kalender, wie er erstellt wurde; was danach geändert wird, steht dort nicht.

**PDF:** „Als PDF speichern …“ speichert zuerst, was noch im Textfeld steht. Geht das nicht oder scheitert eine andere
Änderung, entsteht kein PDF, und Base sagt, warum. Es gibt zwei Arten:

- **Zum Ansehen und für zu Hause:** A4 ohne Beschnitt. Viele Drucker lassen am Rand einen weißen Streifen.
- **Für die Druckerei:** Fotos mit bis zu 300 dpi und rundum 3 mm Beschnitt, die Seiten sind also 303 × 216 mm groß. Zu
  bestellen ist A4 quer. Oben am Blatt sitzt meist die Spirale: In den oberen 10 mm hat Base möglichst kein Gesicht.

Nach dem PDF für die Druckerei nennt Base die Blätter mit Fotos, die für einen guten Druck zu grob sind (unter
150 dpi). Vor dem Druck lohnt ein Blick auf jedes Blatt: Daneben steht, was dort fehlt, zu grob ist oder keinen Platz
hat.

**Was nicht geht:** andere Formate als A4 quer, weniger oder mehr als zwölf Monate, Feiertage anderer Staaten, einzelne
Feiertage ausblenden und Bestellen aus Base heraus. Zeichen, die die Schrift nicht hat, etwa Emojis, werden nicht
gedruckt. Ein Geburtstag mit solchen Zeichen fehlt ganz; das steht dann neben dem Blatt.

**Konto und Löschen:** Kalender und Geburtstage gehören zu dem Konto, in dem sie gemacht wurden. Bei der ersten Anmeldung
fragt Base, ob die von vorher mitkommen. Der Abgleich nimmt sie nicht mit, sie gibt es nur auf diesem Rechner (siehe
[Daten und Backup](#daten-und-backup)). „⋯ → Kalender löschen …“ löscht nach einer Rückfrage nur diesen Kalender. Wer
sein Konto von diesem Rechner entfernt, löscht seine Kalender und Geburtstage mit. Der Dialog sagt, wie viele es sind.

### Jahresrückblick

Ein Jahresrückblick ist ein Buch über ein Jahr, in A4 quer: Deckblatt, das Jahr in Zahlen, das Jahr auf der Karte,
Kapitel mit Fotos und einem kurzen Text, am Ende die Höhepunkte. Er entsteht aus den Touren, den Flügen und den
[Fotoordnern](#fotoordner). Base liest sie nur; an Fotos und Flügen ändert sich nie etwas, an Touren nur mit „Sportart
der Tour ändern …“ und nach einer Rückfrage.

Vor dem Buch steht eine **Liste**: Sie zeigt, was hineinkommt, und dort lässt sich alles ändern. Erst „Buch erstellen“
macht daraus das Buch. Auch das fertige Buch lässt sich noch ändern.

**Die drei Arten:**

- **Outdoor:** Fotos von Touren und Flügen und von Tagen draußen ohne Aufzeichnung, mit Zahlen und Höhepunkten.
- **Familie:** Fotos mit Menschen, zuerst die mit benannten [Personen](#personen). Kapitel sind Reisen und Monate.
  Zahlen und Höhepunkte gibt es hier nicht; auf der Karte stehen nur die Tage der Reisen.
- **Gemischt:** beides in einem Buch. Weder Draußen noch Familie bekommt dabei mehr als etwa zwei Drittel der
  Fotoseiten.

**So geht es:** In **Kreativ** auf „Neuer Rückblick“ klicken.

- **Zeitraum:** „Ein Jahr“ oder „Von Tag zu Tag“, höchstens zwölf Monate. Im Januar und Februar ist das vergangene Jahr
  vorgewählt, sonst das laufende.
- **Quelle:** Touren, Flüge und die Fotoordner, jeder einzeln. „immer Outdoor“ neben einem Ordner heißt: Alle seine
  Fotos zählen als draußen. Das merkt sich Base für die nächsten Rückblicke.
- **Wer soll vorkommen?** Fotos mit den gewählten Personen gehen vor. Ist niemand gewählt, gelten alle gleich.
- **Umfang:** „Knapp“ sind etwa 20 Seiten, „Normal“ 40, „Ausführlich“ 60, soweit das Jahr genug hergibt.
- **Titel** und **Zeile darunter** stehen auf dem Deckblatt.

„Zusammenstellen“ dauert je nach Zahl der Fotos ein paar Sekunden, fragt kein Modell und öffnet die Liste. Der Rückblick
steht ab jetzt in „Kreativ“ als „Entwurf“.

**Was in der Liste steht:**

- **Kapitel** mit ihren Tagen: mehrere Tage hintereinander unterwegs sind eine Reise; einzelne Tage derselben Art, die
  nicht weit auseinanderliegen, stehen zusammen. Bei Familie und Gemischt kommen Monate dazu.
- **Tage ohne Aufzeichnung** errät Base aus den Fotos: Klingen mindestens drei davon nach draußen und sind sie nicht
  rund um das Zuhause entstanden, steht dort etwa „Skitag“ oder „Tag in den Bergen“. Dafür müssen die Fotos
  [eingeordnet](#fotos-einordnen-und-finden) sein; fehlt das, sagt es ein Hinweis über der Liste.
- **„Dazwischen“** sind Aufzeichnungen ohne eigene Seiten, etwa kurze Runden nach Feierabend. Am Ende des Buchs stehen
  sie als Balken je Monat.
- **„Weitere Tage“** sind in keinem Kapitel und haben keine Seiten.

**Die Liste ändern:** Alles wird sofort gespeichert und ist beim nächsten Start noch da.

- **Der Haken** vor einem Kapitel oder einem Tag entscheidet, ob es dafür Seiten gibt. Ohne Haken zählt es in den Zahlen
  und auf der Karte trotzdem mit. Der Haken bei „Dazwischen“ entscheidet, ob die Balken ins Buch kommen.
- **Der Titel** eines Kapitels: anklicken, tippen, `Enter`. `Escape` lässt ihn, wie er war. Ein leeres Feld holt den
  Vorschlag von Base zurück.
- **Stichworte:** ein paar Worte, was war, etwa „Gegenwind am zweiten Tag, Eis mit Oma“. Mit ihnen wird der Text am
  besten. Ein Monat hat keinen Text und deshalb auch kein Feld dafür.
- **Einen Tag in ein anderes Kapitel bringen:** am Griff ziehen; am oberen und unteren Rand läuft die Liste mit,
  `Escape` bricht ab. Ohne Maus: „⋯ → In ein anderes Kapitel …“. Dort gibt es auch „Eigenes Kapitel“. So kommt auch eine
  Aufzeichnung aus „Dazwischen“ oder ein Tag aus „Weitere Tage“ zu eigenen Seiten.
- **Die Fotos eines Tages ansehen:** Ein Klick auf „12 Fotos“ klappt sie unter dem Tag als kleine Bilder auf, ein Klick
  auf ein Bild zeigt es groß. Die Pfeiltasten blättern durch den Tag, `Escape` führt zurück.
- **Ein einzelnes Foto nicht ins Buch nehmen:** mit dem Knopf „Nicht ins Buch“ oben rechts am kleinen Bild oder unter
  dem großen, oder mit `Entf`. Das kleine Bild wird blass und bleibt an seinem Platz, und in der Zeile steht „11 von 12
  Fotos“. Derselbe Knopf („Wieder aufnehmen“) und dieselbe Taste holen es zurück. Der Tag bleibt mit seiner Tour und
  ihren Werten im Buch, auch wenn kein Foto übrig ist. Das gilt nur für diesen Rückblick: Das Foto selbst bleibt, wo es
  ist. Was draußen ist, bleibt es auch, wenn der Tag woanders hinkommt, und beim neuen Zusammenstellen.
- **Verbinden und teilen:** „⋯ → Mit dem nächsten verbinden“ beim Kapitel, „⋯ → Kapitel ab hier teilen“ beim Tag. Mit
  Monaten geht das nicht.
- **„⋯ → Art ändern …“** berichtigt einen Tag ohne Aufzeichnung, nur für diesen Rückblick.
- **„⋯ → Sportart der Tour ändern …“** fragt nach und ändert die Tour selbst, auch in „Touren“ und in der Statistik.
- **„⋯ → Ganz weglassen“** nimmt etwas überall heraus, auch aus den Zahlen und von der Karte. Es steht dann ganz unten
  unter „Weggelassen“ und kommt mit „Wieder aufnehmen“ zurück.

**Touren, die auffallen:** Passt das Tempo einer Tour nicht zu ihrer Sportart, sagt es die Liste. Ganze Autofahrten und
falsche Sportarten fehlen im Rückblick, bis das geklärt ist: „Prüfen …“ öffnet [Touren prüfen](#touren), „‹“ führt
zurück zur Liste. Steckt nur ein Stück Autofahrt in einer Tour, bleibt sie mit ihren Fotos im Buch, aber ohne Werte.

**Touren oder Fotos haben sich geändert:** Das steht dann über den Kapiteln, und „Neu zusammenstellen“ holt den neuen
Stand. Eigene Titel, Stichworte und verschobene Tage bleiben, soweit es die Tage noch gibt. Ist ein Fotoordner nur
gerade nicht angeschlossen, behalten seine Tage in einer geänderten Liste ihren Platz, auch unter „Weggelassen“; ein
Buch, das so lange entsteht, hat seine Fotos nicht. Ebenso ist es mit Touren, deren Werte Base nach einer neuen Version
erst wieder berechnet: In der Liste steht bei ihnen „zurzeit ohne Werte“. Beim Zusammenstellen nimmt die Liste ein paar
Sekunden nichts an. Gibt es ein Kapitel danach nicht mehr, für das gerade noch etwas getippt wurde, zeigt Base diese
Worte zum Kopieren.

**Das Buch erstellen:** „Buch erstellen“ beginnt, und Base arbeitet im Hintergrund weiter. Es entsteht immer nur ein
Werk zur gleichen Zeit; Listen lassen sich so lange trotzdem ändern. „Abbrechen“, das Beenden von Base oder ein Wechsel
des Kontos hält an, „Fortsetzen“ macht dort weiter. Solange es kein Buch gibt, bleibt auch die Liste eines angehaltenen
Rückblicks änderbar. Auf dem Rechner, auf dem Base entwickelt wird, dauert ein Buch mit 40 Seiten und den vorgeschlagenen
Modellen etwa acht Minuten; anderswo kann es deutlich länger sein.

**Was die Modelle machen:** Ein Modell in Ollama bewertet höchstens rund 400 Fotos. Ein Modell schreibt zu jedem Kapitel
zwei bis vier Sätze aus den Werten, dem, was auf den Fotos ist, den Notizen der Touren und den Stichworten, und das
Modell für die Fotos prüft jeden Satz dagegen. Was die Prüfung nicht besteht, fällt weg; bleibt nichts übrig, steht ein
schlichter Satz da, etwa „Vier Tage auf Ski im Februar.“ **Alles bleibt auf diesem Rechner.** Trotzdem gilt: die Texte
vor dem Druck lesen.

**Ohne Ollama** entsteht das Buch auch. Dann entscheiden Schärfe und Belichtung, und alle Texte bleiben schlicht. Das
steht schon vor dem Erstellen unter „Buch erstellen“. Antwortet das Modell mittendrin nicht mehr, gibt es „Ohne Modell
fertigstellen“.

**Das fertige Buch** liegt an Stelle der Karte. Blättern: mit den Pfeilen links und rechts, den Pfeiltasten, `Pos1` und
`Ende`. Die Tasten gehen, solange nichts ausgewählt ist. „Hinweise vom Erstellen“ sagt, was nicht ging und wie viele
Fotos draußen blieben; was danach geändert wird, steht dort nicht.

**Das fertige Buch ändern:** Neben der Seite steht, was auf ihr geht. Alles wird sofort gespeichert. Die Fotos selbst,
die Touren und die Liste bleiben, wie sie sind.

- **Ein Foto:** auf der Seite anklicken. „Anderes Foto …“ zeigt zuerst die Vorauswahl für das Kapitel, dann die übrigen
  Fotos seiner Tage; für das Deckblatt und „Das Jahr in Zahlen“ sind es die Fotos aus dem Rückblick. Die Suche darüber
  findet auch alle anderen, selbst ungeeignete und solche, die in der Liste herausgenommen sind. Steht das neue Foto
  schon im Buch, tauschen die beiden ihre Plätze. „Weglassen“ gibt es nur auf Fotoseiten. Fehlt auf dem Deckblatt, bei
  den Zahlen oder am Anfang eines Kapitels ein Foto, bringt „Foto wählen …“ eines dorthin.
- **Der Ausschnitt:** „Ausschnitt verschieben“ geht wie beim [Fotokalender](#fotokalender), wenn vom Foto etwas
  abgeschnitten ist.
- **Eine ganze Fotoseite** (nichts angeklickt): die Zahl der Fotos von 1 bis 4, „Andere Aufteilung“ und „Andere Farbe“.
  Die Farbe gilt für das ganze Kapitel. Das Deckblatt hat seine eigene.
- **Seiten dazu und weg:** „Fotoseite einfügen“ legt hinter die Seite eine neue mit bis zu zwei freien Fotos aus der
  Vorauswahl. „Seite entfernen“ nimmt eine Fotoseite heraus. Die einzige Fotoseite eines Monats bleibt, weil sonst das
  ganze Kapitel weg wäre; ohne Fotos kommt sie nicht ins PDF. „Das Jahr in Zahlen“, „Das Jahr auf der Karte“ und die
  Schlussseite haben dafür „Seite ausblenden“. Zurück kommen sie mit den Haken unter „Seiten im Buch“ neben dem
  Deckblatt.
- **Die Texte:** Titel und „Zeile darunter“ auf dem Deckblatt, Titel und Text am Anfang eines Kapitels, der Ort auf
  einer Fotoseite. Ein Monat hat keinen Text, und sein Titel steht auf der ersten Seite mit Fotos. Ein leerer Titel holt
  den Vorschlag von Base zurück, die anderen Felder dürfen leer bleiben.
- **„Wie vorgeschlagen“** neben einem Text holt den zurück, der beim Erstellen des Buchs dort stand, nicht einen später
  übernommenen Vorschlag; neben dem Ort den, der zu den Fotos der Seite gehört. Neben „Rückgängig“ meint es die Seite:
  Fotos, Ausschnitte und Aufteilung, auf dem Deckblatt und am Anfang eines Kapitels auch die Farbe, aber keine Texte.
- **„Rückgängig“** oder `Strg+Z` nimmt die letzte Änderung zurück, auch mehrmals und auch nach einem Neustart, bis zu 50
  Schritte. War sie auf einer anderen Seite, zeigt Base diese.

`Escape` oder ein Klick daneben nimmt die Auswahl zurück. Ist ein Feld leer, ein Text zu lang oder ein Foto zu grob für
den Druck, steht es neben der Seite. Eine Fotoseite ohne Foto bleibt beim Blättern stehen, kommt aber nicht ins PDF.

**Einen Text neu schreiben lassen:** „Neu schreiben lassen …“ steht am Anfang eines Kapitels unter dem Text. Im Feld
„Was soll anders werden? (freiwillig)“ kann ein Wunsch stehen, dann „Schreiben lassen“ oder `Enter`. Das dauert meist
keine halbe Minute, beim ersten Mal auch länger; weiterarbeiten geht, solange dieser Rückblick offen ist, und
„Abbrechen“ hält das Modell an. Der neue Text ist erst ein Vorschlag, den man lesen sollte, denn auch ein geprüfter Satz
kann ungenau sein: Ins Buch kommt er mit „Übernehmen“, mit „Nicht übernehmen“ bleibt der alte. Wer einen anderen
fertigen Rückblick öffnet, diesen kopiert oder Base beendet, bricht das Schreiben ab und verliert einen Vorschlag, der
noch wartet.

Was der Wunsch von damals erzählt, gilt als wahr und soll in den Text, etwa „Emma war am zweiten Tag dabei“. Alles
andere ist eine Anweisung, etwa „kürzer“ oder „mehr vom Essen“; erfinden darf das Modell dafür nichts. Als wahr gilt
auch der alte Text, wenn er von Hand geschrieben oder schon einmal übernommen ist. Geprüft wird wie beim ersten Mal. Ist
kein neuer Text gut genug, sagt Base das. Ohne Modell geht es nicht, und auch nicht, solange ein Buch, ein Kalender oder
ein Rückblick entsteht.

**Datum, Ort und Werte unter den Fotos** gehören zu den Fotos, die auf der Seite stehen. Ändern sich die, rechnet Base
neu. Von Hand ändern lässt sich nur der Ort; ein getippter Ort bleibt stehen, auch wenn später andere Fotos kommen.

- Jede Tour und jeder Flug zählt nur auf einer Seite. Nach einer Änderung können die Werte deshalb auf einer anderen
  Seite stehen oder fehlen.
- Steht auf einer Seite auch ein Foto von einem Tag außerhalb des Kapitels und reicht ihr Datum dadurch weiter, stehen
  dort keine Werte. Sonst sähe es aus, als gehörten sie zu der ganzen Zeit.

**Bücher aus einer früheren Version von Base** lassen sich auch ändern. Ändern sich dort zum ersten Mal Fotos oder
Seiten, liest Base die Touren und Fotos neu, das dauert ein paar Sekunden. Ist eine Tour inzwischen gelöscht, fehlen
ihre Werte danach auf allen Seiten des geänderten Kapitels. Ist ein Fotoordner nicht angeschlossen oder sonst etwas
gerade nicht da, können Ort oder Werte fehlen, bis sich später wieder Fotos ändern. Sagt Base „Die Werte der Touren
werden gerade noch berechnet“, geht es gleich darauf.

**Die Zahlen** zählen nur, was aufgezeichnet wurde, und heißen deshalb „aufgezeichnet“. Wer erst im Lauf der Jahre mit
dem Aufzeichnen begonnen hat, findet für ältere Jahre weniger, als wirklich war. Tage ohne Aufzeichnung stehen als
eigener Satz darunter, ohne Kilometer.

**PDF:** „Als PDF speichern …“ speichert zuerst, was noch im Textfeld steht. Geht das nicht, entsteht kein PDF, und Base
sagt, warum. Es gibt zwei Arten:

- **Zum Ansehen und für zu Hause:** A4 ohne Beschnitt.
- **Für die Druckerei:** Fotos mit bis zu 300 dpi und rundum 3 mm Beschnitt, die Seiten sind also 303 × 216 mm groß. Die
  Zahl der Seiten ist durch vier teilbar; fehlende kommen leer in der Farbe des Deckblatts ans Ende, und Base sagt, wie
  viele. Danach nennt es die Fotos, die für einen guten Druck zu grob sind (unter 150 dpi).

**„⋯ → Kopieren …“** macht ein zweites Buch mit allen Änderungen, zum Beispiel mit anderem Titel für Oma und Opa. Beide
sind danach unabhängig. „Rückgängig“ beginnt in der Kopie von vorn, „Wie vorgeschlagen“ geht auch dort.

**„⋯ → Liste ändern …“** legt zu einem fertigen Buch einen neuen Entwurf mit einer Kopie seiner Liste an. Das alte Buch
bleibt, wie es ist, und was an ihm geändert wurde, auch Titel und Texte, kommt nicht mit. Kopien und Bewertungen der
Fotos nimmt der Entwurf mit, das neue Buch ist deshalb viel schneller fertig.

**Was noch nicht geht:**

- Im fertigen Buch lassen sich Kapitel nicht herausnehmen, umstellen oder teilen. Das geht über die Liste und ein neues
  Buch. Zahlen, Karte und Höhepunkte stehen fest.
- Bei Familie und Gemischt bekommt ein Monat mit weniger als vier brauchbaren Fotos kein Kapitel.
- Mehr als zwölf Monate in einem Buch, andere Formate als A4 quer und ein Rückblick in Trail oder Sky gibt es nicht.
- Namen von Gipfeln, Pässen, Hütten und Orten und das Relief der Karte kommen nur aus installierten
  [Kartenregionen](#offline-karten), nie aus dem Netz. Ohne sie stehen auf der Karte nur Linien und Punkte.

**Das Zuhause:** Ein Buch wird auch verschenkt. Deshalb zeigt keine Karte darin genau, wo jemand wohnt:

- Die Karte ist nie feiner als 1 : 500.000, und Linien und Punkte sind auf 500 m gerundet. Der Weg einer Reise steht nur
  als Form ohne Karte da.
- Dörfer und Städte im Umkreis von 15 km um das Zuhause nennt der Rückblick nicht, außer sie stehen in den Stichworten.
  Schreibt das Modell einen Text mit einem Wunsch neu, nennt es sie nie, auch wenn sie im Wunsch, in den Stichworten
  oder im alten Text stehen. So ein Ort kommt dann nur von Hand in den Text. Kennt Base die Namen dort nicht, etwa ohne
  Karte, steht beim Vorschlag, dass das nicht geprüft ist. Namen aus Titeln und Notizen kann ein Text aber übernehmen,
  etwa den einer Hütte in der Nähe.
- Wo das Zuhause ist, rechnet Base jedes Mal neu aus den Anfängen der Touren und den Orten der Fotos. Es speichert und
  zeigt das nicht. Ist es nicht eindeutig, steht über der Liste: „Das Zuhause ließ sich nicht sicher erkennen; Orte in
  seiner Nähe können im Buch stehen.“ Dann lohnt vor dem Weitergeben ein genauer Blick.

**Private Fotos:** Was das Modell für ungeeignet hält (Bildschirmfotos, Buchseiten, Intimes) oder nicht beurteilen kann,
kommt nicht ins Buch, ebenso Fotos, die beim [Einordnen](#fotos-einordnen-und-finden) als privat auffielen. Was kurz
davor oder danach fast dasselbe zeigt, bleibt auch draußen, selbst wenn das ungeeignete Foto von Hand herausgenommen
ist. Ohne Modell zählt allein das Einordnen. Fotos, die weder eingeordnet noch von einem Modell bewertet sind, hat
niemand geprüft: Base nennt nach dem Erstellen ihre Zahl. **Dann das Buch vor dem Druck oder dem Weitergeben selbst
durchsehen.**

**Wer was sieht:** Ein Rückblick gehört zu dem Konto, in dem er gemacht wurde, und nur dort steht er in „Kreativ“. Er
enthält nur Touren, Flüge, Fotoordner und Personen dieses Kontos. Bei der ersten Anmeldung fragt Base, ob die von vorher
mitkommen. Der Abgleich nimmt Rückblicke nicht mit, es gibt sie nur auf diesem Rechner (siehe
[Daten und Backup](#daten-und-backup)). Die Konten in Base trennen nur, was Base zeigt: Wer am selben Benutzerkonto des
Rechners sitzt, kann die Dateien im Datenordner öffnen.

**Löschen:** „⋯ → Rückblick löschen …“ löscht nach einer Rückfrage Liste und Buch, die Touren und Fotos bleiben. Wer
sein Konto von diesem Rechner entfernt, löscht seine Rückblicke mit, auch die Entwürfe. Der Dialog sagt, wie viele es
sind.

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
  wandern Gegenstände und Module über den [Abgleich](SERVER.md#abgleich) zu den anderen Geräten des Kontos;
  die Seite liest nach einer Runde von selbst neu, ein offenes Formular bleibt mit dem Getippten.
  Wurde sein Gegenstand oder Modul auf einem anderen Gerät gelöscht, schließt es sich; das
  Getippte geht verloren, und es erscheint „Dieser Gegenstand wurde auf einem anderen Gerät
  gelöscht.“ bzw. „Dieses Modul wurde auf einem anderen Gerät gelöscht.“
- **Trail:** Ausrüstung und Module stehen dort im Reiter „Packen“, mit denselben Regeln (siehe
  [iOS](TRAIL-IOS.md)).

**Vor dem ersten Start dieser Version den Datenordner sichern** (siehe [Daten und Backup](#daten-und-backup)): Die Datenbank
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

Mit Konto wird die Packliste mit abgeglichen (siehe [Abgleich](SERVER.md#abgleich)): Haken und Angaben
eines anderen Geräts erscheinen nach der Runde ohne Neuladen; was hier gerade offen ist (etwa
„Gegenstand hinzufügen“), bleibt offen, und ein dort gelöschter Gegenstand verschwindet ohne
Meldung aus dem Angebot. Trail zeigt und bearbeitet Packlisten im Reiter „Packen“ (siehe
[iOS](TRAIL-IOS.md)).

## Offline-Karten

Die App zeigt Karten aus **Regionspaketen**, die einmal heruntergeladen werden und danach ohne
Netz funktionieren. Ein Paket besteht aus Basiskarte, Outdoor-Overlay (Wege mit
Schwierigkeit, markierte Wander-/Rad-/MTB-Routen, Pisten, Gipfel, Hütten), Höhendaten,
Hangneigung, Höhenlinien (für die Handy-Apps) und Routingdaten.
Einen öffentlichen Server mit fertigen Paketen gibt es noch nicht (Phase 3) – Pakete werden
lokal gebaut und aus einem Ordner (oder von einem eigenen Webserver) geladen. Für das private
Netz gibt es ein eigenes Programm, den [ZeroGrid Server](SERVER.md); Base veröffentlicht
Regionen dorthin (siehe [Auf den Server veröffentlichen](SERVER.md#auf-den-server-veröffentlichen)).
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
Das iPhone holt sich von dort Regionen und Routen, siehe [Trail für iOS](TRAIL-IOS.md).

### Touren von Trail empfangen

Base nimmt Touren von gekoppelten Geräten an: von Trail auf dem iPhone (siehe [iOS](TRAIL-IOS.md)) und
vom Testprogramm `tour-send` (siehe [Kommandozeile](KOMMANDOZEILE.md)). Von Sky nimmt es Flüge an, siehe **Flüge von Sky**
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
[Kommandozeile](KOMMANDOZEILE.md)); der Desktop-Selbsttest von Sky koppelt und sendet gegen
`share-serve --pair` (siehe [apps/sky/CLAUDE.md](../apps/sky/CLAUDE.md)).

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
in [PLAN.md](../PLAN.md), Abschnitt 3.3.
