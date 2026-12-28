# Fotobuch aus Touren in Base

Stand: 2026-12-26 · vom Nutzer freigegeben

## Worum es geht

Der Nutzer sieht sich alte Bilder oft wieder an, hat aber keine Lust, daraus von Hand etwas Schönes
zu gestalten. Base soll das übernehmen: Aus Tracks, Fotos und Notizen entsteht fast von selbst ein
Buch, das man drucken lässt oder digital aufhebt. Zweck ist die private Erinnerung.

Fotos beurteilen und Texte schreiben übernimmt ein Sprachmodell mit offenen Gewichten auf dem
eigenen Rechner (Ollama, schon vorhanden). Der Nutzer erwartet keine Wunder: Das Ergebnis ist so
gut wie Fotos und Notizen. Er will dafür künftig in Trail mehr diktieren.

Das Fotobuch ist der erste von vier Schritten. Danach folgen Fotokalender, Tourenbericht und
Jahresrückblick, jeder mit eigenem kurzen Entwurf. Dieser Entwurf baut den gemeinsamen Unterbau.

## Ziele

- Von den angehakten Touren bis zum fertigen PDF genügen wenige Klicks und keine Gestaltung.
- Ein Buch kann eine oder mehrere Touren enthalten (ein Urlaub, eine Saison).
- Fotos aus einem gewöhnlichen Ordner sind die zweite Quelle, für alte Reisen ohne Track. Selten
  gebraucht, aber vorgesehen.
- Zwei Stile: **Tourenbuch** (Standard) und **Bildband**.
- Drei Umfänge: kurz, normal, viel.
- Das fertige Buch lässt sich durchblättern und an festen Stellen ändern, muss es aber nicht.
- PDF zum Ansehen und PDF zum Drucken.
- Ohne Ollama entsteht auch ein Buch, nur ohne geschriebene Texte.

## Nicht-Ziele

- Freies Verschieben von Bildern und Texten wie in einem Grafikprogramm (Entscheidung des Nutzers).
- Der Stil „Magazin“ (gezeigt, nicht gewählt).
- Bestellen bei einer Druckerei aus Base heraus, gefalzte Umschläge mit Buchrücken, CMYK, PDF/X.
- Bücher zwischen Geräten abgleichen oder in Trail zeigen.
- Flüge als Quelle. Der Unterbau soll sie nicht ausschließen.
- Mehrere Sprachen im Buch: Es ist deutsch.
- Wetter und Orte aus dem Netz.

## Was auf keinen Fall passieren darf

- Ein Foto, eine Notiz oder ein Text daraus verlässt den Rechner, ohne dass der Nutzer es
  ausdrücklich erlaubt hat.
- Das Buch behauptet etwas, das nicht aus Track, Foto oder Notiz hervorgeht: Gefühle, Ortsnamen,
  Namen von Personen, Zahlen.
- Eine Änderung des Nutzers geht verloren, weil etwas neu geschrieben oder neu aufgeteilt wird.
- Originale (Fotos, Notizen, Touren) werden verändert oder gelöscht.
- Ein Fehler des Modells verhindert das Buch.

## Wege, die zur Wahl standen

**Wo es wohnt** (Entscheidung des Nutzers: Base)
- *In Base, Kern als eigener Baustein:* Touren, Fotos, Notizen, Transkription und Karten sind da;
  der Kern läuft auch ohne Fenster und ist so leicht zu prüfen. Dafür wird Base größer.
- *Eigene App:* unabhängige Oberfläche und Builds, aber Karten, Fotoanzeige und Einstellungen
  doppelt und zwei Programme an derselben Datenbank.

**Wie das PDF entsteht** (Vorschlag von Claude, vom Nutzer gesehen)
- *Typst als Rust-Bibliothek:* kein fremdes Programm, überall dasselbe Ergebnis, Vorschau und PDF
  aus einer Quelle. Version 0.15 kann Beschnitt und schreibt dann eine `TrimBox` (im Quelltext
  nachgesehen).
- *Ferngesteuerter Browser* wie im früheren Experiment des Nutzers: schwere Abhängigkeit, war dort
  eine Hauptquelle von Fehlern.

**Was das Modell tut** (ebenso)
- *Nur Fotos beurteilen und schreiben;* Auswahl, Aufteilung und Zahlen macht gewöhnlicher Code.
- *Auch die Seiten planen:* So machte es das Experiment; Antworten waren unvollständig oder
  unlesbar.

## Ablauf in Base

Ein neuer Bereich **Kreativ** in der Leiste links, zwischen „Statistik“ und „Ausrüstung“. Er zeigt
die gespeicherten Bücher (Titelbild, Titel, Zeitraum, Seitenzahl) und den Knopf „Neues Buch“. In
„Touren“ führt „⋯ → Buch erstellen“ mit der offenen und den angehakten Touren an dieselbe Stelle.

1. **Auswählen:** Touren anhaken oder „Ordner mit Fotos …“, Stil, Umfang. Ein Titel wird
   vorgeschlagen und ist änderbar. Beides zugleich (Touren und Ordner) geht nicht.
2. **Warten:** Fortschritt in Worten („Sieht 24 von 77 Fotos an …“) mit „Abbrechen“. Base bleibt
   benutzbar. Es entsteht immer nur ein Buch zur gleichen Zeit. Wird Base beendet, bleibt das schon
   Erledigte erhalten, und das Buch bietet „Fortsetzen“ an.
3. **Ansehen und ändern** (freiwillig): Das Buch erscheint in Doppelseiten an der Stelle der Karte,
   geblättert wird mit Pfeilen und Tasten.
   - *Foto anklicken:* anderes Foto (aus allen Fotos dieses Tages, die ungenutzten zuerst),
     weglassen, Ausschnitt schieben. Für das Titelfoto stehen alle Fotos des Buchs zur Wahl.
   - *Text anklicken:* selbst ändern, leeren, neu schreiben lassen. Der neue Text ist erst ein Vorschlag,
     den der Nutzer übernimmt oder nicht.
   - *Doppelseite:* andere Aufteilung (die nächste passende), weglassen.
   - An jeder geänderten Stelle: „Vorschlag zurückholen“.
   - Wird ein Foto weggelassen, teilt sich nur diese Doppelseite neu auf. Ist das gewählte Ersatzfoto
     schon im Buch, tauschen die beiden ihre Plätze. Geht das mit ihren Formaten in dieser Aufteilung
     nicht, bleibt alles, wie es ist, und Base sagt es (beim Bauen entschieden, 28.12.2026).
   - Hat eine gewählte Aufteilung keinen Platz für einen neuen Text, fällt sie weg: Was der Nutzer
     schreibt, geht vor.
   - Stil und Umfang eines Buchs ändern sich nicht nachträglich, auch neue Fotos kommen nicht von
     selbst dazu. „Neu erstellen …“ macht ein zweites Buch, das erste bleibt.
4. **Als PDF speichern:** „Zum Ansehen“ oder „Zum Drucken“.

Vor Schritt 2 wandelt Base fehlende Sprachnotizen der Touren in Text um, mit der vorhandenen
Transkription, und speichert den Text wie sonst an der Notiz. Fehlt die Spracherkennung, sagt Base
das in einer Zeile und macht ohne diese Notizen weiter.

## Aussehen

Format A4 quer (297 × 210 mm); Querformatfotos im Verhältnis 4:3 füllen eine Seite fast ohne
Beschnitt. Die Musterseiten, die der Nutzer gesehen und gewählt hat, sind hier beschrieben.

**Tourenbuch**
- Einband: kräftiges Blau wie Leinen, ein eingelassenes Foto in der Mitte, darunter Titel und
  Zeitraum, Schrift mit Serifen.
- Je Tag eine Doppelseite, bei vielen Fotos bis zu drei. Links oben Wochentag und Datum in Blau und
  der Tagestext. Auf weißem Grund drei bis sechs Fotos in verschiedenen Größen, eines deutlich
  größer; Hochformate bleiben hoch. Unter jedem Foto Uhrzeit (blau) und kurze Unterschrift.
- Unten über beide Seiten eine Zeitleiste von der vollen Stunde vor dem ersten bis zur vollen Stunde
  nach dem letzten Ereignis des Tages (Track oder Foto); jedes Foto ist ein roter Punkt.
- Jedes Foto steht ganz auf einer Seite, nie über dem Falz (Nutzer, 26.12.2026): In einem geklebten Buch
  verschwindet dort ein Teil. Die Fotos füllen die Seite; Platz für Text bleibt nur, wo einer steht.
  Ein Querformat allein auf einer Seite wird oben und unten beschnitten, bis es sie füllt, möglichst wo
  nur Himmel oder Schnee ist. Hat der Tag dort noch Text übrig, etwa eine zweite geglättete Notiz,
  bleibt es stattdessen ganz, und der Text steht daneben (Schritt 2).
- Ein Zitat aus einer Notiz steht kursiv in Blau an einem freien Platz.
- Je Tour eine Doppelseite „Die Strecke“: links die Karte mit dem Track, rechts Strecke, Aufstieg,
  Dauer, höchster Punkt und das Höhenprofil.
- In einem Buch über mehrere Touren bekommt eine Tour ohne Fotos und Notizen keine eigene Doppelseite,
  sondern eine Zeile in einer Tabelle am Ende des Buchs (Wunsch des Nutzers vom 27.12.2026): links
  Datum, Name, Strecke, Aufstieg und Dauer, rechts die Wege dieser Touren als kleine Linien. Zwölf
  Touren passen auf eine Doppelseite. Ein Buch aus einer einzigen Tour behält „Die Strecke“ immer.

**Bildband**
- Einband: ein Foto randlos, Titel klein und hell darauf (dunkel, wo das Bild dort hell ist).
- Fotos randlos über eine ganze Seite oder einzeln mit viel Weiß; Hoch- und Querformat gemischt.
  Serifenlose, leichte Schrift.
- Text nur Datum, Uhrzeit und kurze Unterschrift auf den Seiten mit Weiß. Kein Tagestext, keine
  Zeitleiste; je Tour am Ende eine Seite mit Karte und Zahlen.

Schriften liegen dem Programm bei und haben eine freie Lizenz.

## Aufbau

Ein neuer Baustein `crates/core-book`, ohne Tauri und ohne Datenbank, mit vier Teilen:

- **Quelle:** eine neutrale Beschreibung: Tage, Fotos (Datei, Zeit, Ort, Maße), Notizen (Zeit, Text),
  Tracks (Punkte, Werte). `core-app` füllt sie aus Touren, ein zweiter Weg aus einem Ordner.
  Kalender, Bericht und Rückblick sollen dieselbe Quelle nutzen.
- **Auswahl und Texte:** wählt Fotos, fragt das Modell über eine Schnittstelle, die Tests durch ein
  gespieltes Modell ersetzen.
- **Buch:** das Ergebnis als Daten: Doppelseiten aus benannten Aufteilungen, jeder Platz mit Foto und
  Ausschnitt oder Text. Vorschlag und Änderung des Nutzers stehen getrennt. Eine Änderung gehört zu
  dem, was sie beschreibt, nicht zum Platz: Unterschrift und Ausschnitt zum Foto, Tagestext und Zitat
  zum Tag, der Titel zum Buch. So übersteht sie jede andere Aufteilung und ist wieder da, wenn ein
  weggelassenes Foto zurückkommt. Passt ein Ausschnitt nicht zur neuen Form des Platzes, bleibt seine
  Mitte.
- **Satz:** macht mit Typst aus dem Buch Seitenbilder und PDF. Vorschau und PDF kommen aus demselben
  Satz. Er liefert auch die Rechtecke der Plätze, damit Base weiß, was angeklickt wurde.

Dazu ein Programm für die Kommandozeile, das aus einem Fotoordner (mit GPX-Dateien und Textnotizen,
falls vorhanden) oder aus einer **Kopie** des Datenordners ein PDF macht.

### Fotos auswählen

1. Ein Foto gehört zum Tag seiner Aufnahme, sonst zum ersten Tag seiner Tour. Bei Touren zählen nur
   Fotos ihrer Tage; liegen Fotos außerhalb, fragt Base in Schritt 1: „12 Fotos sind von anderen
   Tagen. Mitnehmen?“ (Vorgabe: nein). Ein **Tag ohne Track** ist ein vollwertiger Fall, denn jeder
   Fotoordner besteht daraus: Der Tagestext stützt sich auf Unterschriften und Notizen, die schlichte
   Fassung nennt nur die Zeitspanne, „Die Strecke“ entfällt.
   - *Zeit unbekannt:* Base trägt beim Import den Beginn der Tour ein, wenn das Foto keine
     Aufnahmezeit hat. Das Buch liest die Zeit deshalb noch einmal aus der Datei; fehlt sie dort und
     ist das Foto nicht mit Trail aufgenommen, stehen im Buch keine Uhrzeit und kein Punkt.
   - *Zeitzone:* die Abweichung aus der Fotodatei, wo sie steht; für Track und Notizen die eines
     Fotos derselben Tour, sonst die des Rechners. Ein Fotoordner nimmt die Uhrzeit, wie sie in der
     Datei steht. In fremden Zeitzonen kann das ohne solche Fotos falsch sein, wie überall in Base.
2. Fast gleiche Fotos (ähnliches Bild, höchstens zwei Minuten Abstand) bilden eine Gruppe; nur das
   schärfste kommt in Frage, bei gleicher Schärfe das frühere. Es steht für die anderen: Nur dieses
   bewertet das Modell.
3. Das Modell bewertet jedes verbliebene Foto einzeln: Note und Art (Landschaft, Menschen,
   Unterkunft, Detail, Sonstiges). Ganze Noten unterscheiden kaum (Messung vom 27.12.2026: fast alles
   7 oder 8). Deshalb zählt die erwartete Note aus den Wahrscheinlichkeiten der Ziffern, und daraus
   nur der Rang im Buch. Fotos mit Menschen bekommen 0,4 auf den Rang (0 bis 1) dazu: An die Leute
   erinnert man sich, Landschaften gibt es genug (Wunsch des Nutzers vom 27.12.2026; Modelle ziehen
   Panoramen vor). Fotos einer Art, die der Tag schon hat, zählen etwas weniger, damit alles vorkommt. Unterschriften entstehen erst für die gewählten
   Fotos. Ohne Modell zählen Schärfe, Belichtung und
   gleichmäßige Verteilung über den Tag.
4. Je Tag kommen etwa 4 (kurz), 8 (normal) oder 15 (viel) Fotos ins Buch, über den Tag verteilt.
   Hat ein Tag weniger, werden es weniger. Zwei aufeinanderfolgende Tage mit höchstens zwei Fotos
   teilen sich eine Doppelseite, jeder mit eigener Zeitleiste; ein einzelner solcher Tag füllt sie mit
   größeren Fotos. So beginnt alles auf einer linken Seite, und es gibt keine Leerseiten. Eine Tour
   ohne Fotos, aber mit Notizen erscheint mit „Die Strecke“, eine ohne beides in der Tabelle am Ende.
5. Titelbild: die beste Note unter den Querformaten, mit demselben Vorrang für Menschen.

### Texte

- **Unterschrift:** höchstens acht Wörter und 80 Zeichen, wie jemand ein Album beschriftet, der dabei
  war, ohne über das Bild selbst zu reden („im Vordergrund“); keine zweimal am selben Tag.
  Geschieht etwas, nennt sie das; eine
  Landschaft beschreibt sie ruhig im Ganzen, ohne Besonderes zu suchen (Urteil des Nutzers vom 27.12.2026:
  Lieber schlicht als hineingedeutet). Die Leute auf
  den Fotos kennt der Leser, das Modell nicht: „Person“, „Mann“ oder „Wanderer“ werden abgelehnt, dort
  steht, was geschieht („Mittagspause am Brunnen“). Das Modell erfährt die Uhrzeit, um das Licht
  richtig zu deuten. Namen erst, wenn Base Personen erkennt (eigenes Vorhaben).
- **Tagestext:** zwei bis vier Sätze aus fertig berechneten Angaben (Strecke, Aufstieg, steilster
  Abschnitt mit Uhrzeit, Pausen, höchster Punkt), den Unterschriften der gewählten Fotos und den
  Notizen des Tages. „Steil und anstrengend“ ist erlaubt, wenn die Zahlen es hergeben.
- **Zitat:** bis zu zwei je Tag, jedes aus einer einzigen Notiz und für das Buch geglättet (Wunsch des
  Nutzers vom 26.12.2026): Notizen sind oft gesprochen und nicht druckreif. Füllwörter, Versprecher
  und Wiederholungen fallen weg, der Satzbau wird sauber, Lange werden auf höchstens 160 Zeichen
  gekürzt. Ich-Form, Ton und Aussage bleiben, nichts kommt dazu; Code prüft, dass jede Zahl in der
  Notiz vorkommt. Die Notiz selbst ändert sich nie. Das zweite steht nur an einem Tag mit einer
  zweiten Doppelseite, auf der ein Querformat in 4:3 allein auf einer Seite ist. Ohne Modell bleibt es
  bei einer kurzen Notiz im Wortlaut, höchstens einer je Tag.
- **Titel:** Name des Ordners oder der Tour; nur wo es keinen gibt, aus Zeitraum, Tagestexten und Notizen. Er
  greift auf, was die Tour besonders macht, etwa ein erstes Mal.
- **Einzeln neu geschrieben:** Texte des Nutzers sind Stoff und Beleg für andere Texte. Ein übernommener
  Vorschlag des Modells ist nur Stoff: Er kann keine Zahl und kein Gefühl belegen. Ändert der Nutzer ihn,
  gilt er als seiner.
- **Prüfung nach dem Schreiben:** Jede Zahl im Tagestext muss in den Angaben vorkommen; Länge und
  Sprache müssen passen. Fällt ein Text durch, wird er einmal neu geschrieben, danach steht die
  schlichte Fassung aus Zahlen da („5,2 km, 940 m Aufstieg, 07:10 bis 16:40 Uhr“).
- **Was die Prüfung nicht merkt.** Dagegen stehen nur die Anweisung, eine mäßige Zufälligkeit und
  Schritt 3 im Ablauf: Der Nutzer liest die Texte vor dem Druck.
  - *Zahlen:* Verglichen wird nur der Wert, ohne Einheit und Bedeutung: „12 Kühe“ besteht, wenn irgendwo
    „12 km“ steht. Nicht gelesen werden „ein/eine“, Ordnungszahlen („der dritte“, „zu dritt“), Hälften
    („eine halbe Stunde“), „Hunderte“ und Zahlwörter wie „dreieinhalbtausend“. „Ein halbes Dutzend“
    gilt als 12.
  - *Gefühle:* Gesucht werden nur 15: glücklich, stolz, erschöpft, müde, froh, begeistert,
    atemberaubend, unvergesslich, wunderschön, traumhaft, beeindruckend, herrlich, idyllisch,
    majestätisch, malerisch; dazu „steil“ und „anstrengend“. Jedes andere kommt durch.
  - *Orte, Namen, Wetter, Gründe, Begegnungen:* gar nicht.
  - *Unterschriften:* ob das Foto zeigt, was sie sagen; auch nicht ausgeschriebene Zahlen („Drei Kühe“)
    und die Wörter „steil“ und „anstrengend“.
  - *Zitate:* Bis zu 30 % der langen Wörter dürfen neu sein und jedes kurze (unter vier Buchstaben). Fehlt
    eine Verneinung der Notiz, fällt es nur auf, wenn das Zitat gar keine enthält. Eine weggelassene
    Einschränkung („im Winter“) fällt nicht auf.
  - *Tagestexte:* ob eine Verneinung der Notiz erhalten blieb.
  - *Anweisungen in einer Notiz:* Folgt ihnen das Modell, gelten ihre Zahlen und Gefühle als bekannt, denn
    sie stehen in der Notiz. Ohne Beleg dort fallen Zahlen und Gefühle weiter durch.

### Modell

- Über die OpenAI-kompatible Schnittstelle von Ollama; Vorgabe `http://127.0.0.1:11434`.
- Drei Rollen: Fotos bewerten, Unterschriften, Texte. Jede kann ihr eigenes Modell haben. Zum Bewerten gehen auch Entscheidungsmodelle wie `clef-flash`, die nur
  Wahrscheinlichkeiten für vorgegebene Antworten liefern (Schnittstelle `/v1/systemone`, ab Ollama
  0.35). Ein solches Modell ist nur daran zu erkennen, dass Ollama bei ihm die Fähigkeit `decision`
  nennt. Vorgabe sind `gemma4:31b` zum Bewerten und
  `muse-glimmer-1.5` zum Schreiben, siehe „Vergleich“. Fehlt eins, schlägt Base ein
  Modell vor, das alles kann.
- Unter **Einstellungen → Kreativ**: Adresse, Modell (nur solche, die Bilder verstehen), „Prüfen“.
  Base schlägt ein Modell vor, wenn keins gewählt ist.
- Eine Adresse außerhalb dieses Rechners wird abgelehnt, auch mit einer Bestätigung geht sie nicht.
  Modelle, die Ollama selbst nur ins Netz weiterreicht, werden nicht angeboten und abgelehnt. Fotos und
  Notizen gehen nur an den Namen mit `:local` dahinter, der nie ein Modell im Netz meint. Ollama muss das
  kennen (ausprobiert mit 0.40.25); eine Version ohne das wird als zu alt abgelehnt.
- Fotos gehen verkleinert ans Modell. „Nachdenken“ ist abgeschaltet; eine leere oder abgeschnittene
  Antwort gilt als Fehler dieses einen Textes.
- Antwortet Ollama nicht, sagt Base das vor dem Start und bietet „Ohne Texte erstellen“ an. Fällt es
  mittendrin aus, bleibt das Fertige, und das Buch bietet „Fortsetzen“ an.

Versuch am 2026-12-26 auf dem Rechner des Nutzers: `gemma4:31b` und `qwen3.8:27b` brauchen etwa eine
Sekunde je Foto, dazu bis zu einer Minute zum Laden, und halten das Schema ein. Unterschriften
stimmen meist, sind aber schlicht. `muse-glimmer-1.5` lieferte damals keinen Tagestext
(Antwort abgeschnitten); mit den Anweisungen und Einstellungen aus Schritt 2 schreibt es zuverlässig.

**Vergleich vom 27.12.2026** (der Nutzer urteilte, ohne die Modelle zu kennen):

- *Bewerten*, 36 entschiedene Fotopaare: `gemma4:31b`, `qwen4:35b` und `clef-flash` stimmten 22-mal mit
  ihm überein, `qwen3.5:9b` 21-mal, also kein Unterschied. In allen 8 Paaren, in denen nur ein Foto
  Menschen als Motiv hatte, nahm er dieses. Mit dem Vorrang für Menschen werden es 23 bis 26 von 36
  (an denselben Paaren gemessen). `clef-flash` erkennt Menschen seltener (7 statt 12 Fotos).
- *Schreiben*, 13 Stimmen zu 12 Fragen (einmal schrieben zwei Modelle dasselbe): `muse-glimmer-1.5` 6-mal vorn, `qwen4:35b` 3-mal, `gemma4:31b` 2-mal, zweimal
  keins. Wenige Fragen, aber auch der Ton gefiel.
- *Weitere:* `gemma4:e4b` traf beim Bewerten 15-mal (Zufall wäre 18), `inkling-2-mini` brach ab.
- *Mistral 5 Nano* (IQ3_S, über Strata): beim Bewerten 27 von 36, mit eigener Frage und Noten von 0 bis 100.
  Beim Schreiben nicht besser als `muse-glimmer-1.5` (Texte 2 zu 2 zu 2 für muse und zwei Stufen des
  Nachdenkens, Unterschriften öfter falsch). Dafür bräuchte es eine zweite Anbindung; das lohnt vorerst nicht.
- *Unterschriften, die das Besondere suchen sollen*, deuten zu viel hinein: Bei 12 Gletscherfotos wollte der
  Nutzer 6-mal gar keine. Deshalb die ruhige Anweisung und Zufälligkeit 0,2.
- *Vorgabe:* `gemma4:31b` bewertet, `muse-glimmer-1.5` schreibt, Texte mit Zufälligkeit 0,5. Beide sind aus
  westlicher Hand, wie der Nutzer es lieber hat. Zusammen passen sie nicht auf die Karte; gewechselt wird
  nur einmal, weil erst alles bewertet und dann geschrieben wird.

### Karte

Die Karte auf „Die Strecke“ zeichnet Base mit der eigenen Kartendarstellung in Druckauflösung und
übergibt sie als Bild. Liegt der Track in keiner installierten Region, und immer auf der
Kommandozeile, steht dort nur die Linie des Tracks.

### Speichern

- Je Buch ein Ordner `books/<id>/` im Datenordner von Base; keine Änderung an der Datenbank. Damit ist
  es im Backup.
- Das Buch behält eigene Kopien der **verwendeten** Fotos (verkleinert auf das, was eine ganze
  A4-Seite mit 300 dpi braucht), dazu Track, Werte und Notiztexte. Denn mit einer Tour löscht Base
  auch ihre Fotodateien, und das Buch soll als Erinnerung bleiben. Die Fotos zum Tauschen kommen aus
  der Tour oder dem Ordner; gibt es die nicht mehr, sagt Base das und bietet nur die vorhandenen an.
- Eine Tour zu löschen löscht kein Buch. Ein Buch zu löschen löscht keine Tour.
- Ein Buch gehört zum angemeldeten Konto und erscheint nur dort, wie die Touren. Bücher ohne Konto
  gehen bei der ersten Anmeldung mit über. „Dieses Konto von diesem Rechner entfernen“ löscht auch
  seine Bücher; die Rückfrage nennt ihre Zahl und dass es sie sonst nirgends gibt.

### PDF

- **Zum Ansehen:** ohne Beschnitt, Fotos mit etwa 150 dpi.
- **Zum Drucken:** einzelne Seiten mit 3 mm Beschnitt, Fotos bis 300 dpi, sRGB. Texte bleiben
  mindestens 8 mm vom Rand. Reicht ein Foto für seinen Platz nicht (unter 150 dpi), nennt Base es.
- Die Seitenzahl ist gerade; die erste und die letzte Seite sind der Einband.

## Reihenfolge

1. **Kern ohne Modell:** Quelle aus Touren und Ordner, Auswahl, Tourenbuch, PDF über die
   Kommandozeile. Der Nutzer sieht zwei echte PDFs und urteilt über das Aussehen: eine Wanderung
   (Track, 15 Fotos, Sprachnotizen) und mehrere Tage als Fotoordner (77 Fotos, kein Track). Die Tour
   mit 289 Fotos in seinem Base ist ein Test und kein Maßstab.
2. **Modell:** Bewertung, Unterschriften, Tagestexte, Zitate. Vergleich mehrerer Modelle an echten
   Fotos; daraus kommt der Vorschlag für die Vorgabe.
3. **Base:** Bereich „Kreativ“, Erstellen, Blättern, Ändern, PDF.
4. **Bildband und Ordner in Base.**

## Woran wir merken, dass es gut ist

- Von „Neues Buch“ bis zum PDF höchstens fünf Klicks, ohne Eingabe von Text.
- 80 Fotos brauchen auf dem Rechner des Nutzers weniger als fünf Minuten.
- Der Nutzer würde das erste Buch einer echten Tour nach höchstens ein paar Änderungen drucken lassen.
- In den Texten steht nichts Erfundenes.

## Dem Bauenden überlassen

Die genaue Zahl und Form der Aufteilungen, Schriften und Farbtöne nahe an den Mustern, das Verfahren
für fast gleiche Fotos und Schärfe, das Dateiformat in `books/`, die Wortlaute der Anweisungen.
