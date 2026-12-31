# Jahresrückblick in Base

Stand: 2026-12-30 · Entwurf nach einer Probe mit echten Fotos, die der Nutzer gut fand

Was der Nutzer entschieden hat, steht ohne Zusatz da. Was ich festgelegt habe, trägt *(Vorschlag)*.

## Worum es geht

Aus den Touren, Flügen und Fotos eines Jahres macht Base ein Buch. Der Nutzer sieht es sich teils allein an: Radreisen
und Alpinismus gehen nicht mit der Familie. Teils ist es für die Familie. Deshalb gibt es drei Arten.

Bei Weitem nicht jede Tour ist aufgezeichnet; von den Skitouren gibt es etwa dreimal so viele wie Tracks. Das Buch muss
diese Tage aus den Fotos finden und darf die gezählten Kilometer nicht als das ganze Jahr ausgeben.

## Ziele

- Ein Buch in A4 quer mit Deckblatt, Zahlen, Karte, Kapiteln und Bestwerten. Es darf umfassend sein; die Probe hatte
  37 Seiten mit 77 Fotos, und die Länge passte.
- Drei Arten: **Outdoor**, **Familie**, **Gemischt**.
- Vor dem Buch steht eine **Liste**, was darin vorkommt. Der Nutzer hakt ab, benennt um, wirft raus. Erst dann entsteht
  das Buch (Weg A, vom Nutzer gewählt).
- Auswahl und Zuschnitt so gut wie beim Kalender; alles lässt sich danach ändern.
- Falsche Sportarten und Autofahrten in den Touren fallen auf, bevor sie im Buch stehen.

## Nicht-Ziele

- Aufzeichnungen kürzen (die Heimfahrt am Ende einer Tour abschneiden). Base sagt nur, dass sie darin steckt.
- Sportarten ohne Nachfrage ändern.
- Kartendaten oder Ortsnamen aus dem Netz holen; andere Formate; ein Rückblick in Trail oder Sky; Abgleich.
- Mehrere Jahre in einem Buch. Der Zeitraum ist frei wählbar, aber höchstens zwölf Monate lang. *(Vorschlag)*

## Was auf keinen Fall passieren darf

- Eine Zahl im Buch ist falsch, oder eine Autofahrt steht dort als weiteste Radtour.
- Der Text behauptet etwas, das nicht stattgefunden hat.
- Im Buch „Outdoor“ steht ein Familienfoto, das nicht bei so einer Unternehmung entstand.
- Ein Foto, ein Name, ein Ort oder der Wohnort verlässt den Rechner oder steht im Log.
- Base ändert ein Foto, oder eine Tour ohne einen Klick des Nutzers.
- Ein Gesicht ist angeschnitten, obwohl es anders gegangen wäre.

## Wege, die zur Wahl standen

- *A – ein eigener Rückblick neben Buch und Kalender, mit einer Liste davor (gewählt):* am meisten Arbeit, aber nur so
  stimmen auch Tage ohne Aufzeichnung.
- *B – das Fotobuch erweitern:* schneller, aber Tage ohne Track passen nicht hinein, und für „Familie“ taugt es kaum.
- *C – alles automatisch, ohne Liste:* am bequemsten, Fehler fallen aber erst im fertigen Buch auf.

## Etappe 1: Touren aufräumen

Das nützt auch ohne Rückblick und kommt zuerst.

- **Mehrere auf einmal:** Sind in „Touren“ mehrere Touren angehakt, bietet Base „Sportart ändern …“ für alle zusammen
  an. Pausen bleiben Pausen. Abgleich und Statistik ziehen nach wie bei einer einzelnen Tour.
- **„Touren prüfen …“** im Menü der Liste sucht nach Aufzeichnungen, deren Tempo nicht zur Sportart passt, und zeigt
  sie in Gruppen, je mit einem Satz warum:

```text
Touren prüfen                                              16 fallen auf

Vielleicht Longboard (10)   seit [ 15.03.2025 ] [ Alle zu Longboard … ]
  [x] 4. Mai      9,0 km   Wandern   flach, meist 13 km/h
  [x] 7. Mai     12,0 km   Wandern   flach, meist 15 km/h
Vielleicht Rad (3)                              [ Alle zu Radfahren … ]
Vielleicht Auto (1)                             [ Ansehen ]  [ Löschen … ]
  [x] 9. April   100 km    Radfahren  davon 80 km schneller als 60 km/h
Ein Stück mit dem Auto? (2)                     [ Ansehen ]
```

- Jede Zeile hat „Stimmt so“; danach fällt die Tour nicht mehr auf. Nichts ändert sich ohne Klick, und Löschen fragt wie
  sonst auch.
- **Woran es auffällt:** Tempo über Abschnitte von rund 30 Sekunden, ohne Pausen, dazu die Steigung. Startwerte aus
  den Aufzeichnungen des Nutzers: Longboard ist flach (unter 3 Höhenmeter je Kilometer), meist 11,5 bis 16,5 km/h
  und selten über 18,6. Zu Fuß geht niemand meist über 12 km/h. Auto ist minutenlanges Tempo über 60 km/h,
  ohne dass es deutlich bergab geht. Abfahrten und schnelle Strecken mit dem Rennrad zählen also nicht.
- **Longboard und gemütliches Radfahren** sehen gleich aus. Longboard sucht Base bei Wandern, Radfahren und „Keine Angabe“;
  die Radtouren stehen in der Gruppe ohne Haken, der Nutzer setzt ihn selbst. „Vielleicht Rad“ ist, was als Wandern
  meist über 12 km/h schnell ist und nicht nach Longboard aussieht. *(Vorschlag)*
- Einzelne Ausreißer im GPS fallen nicht auf; ein Verdacht braucht mindestens einen Kilometer und zwei Minuten.
- **„Longboard seit [ 15.03.2025 ]“** steht über der Gruppe: Davor sucht Base nicht danach. Ohne Angabe schlägt Base Longboard gar nicht vor. *(Vorschlag für das Feld)*

## Der Rückblick entsteht

In **„Kreativ“** steht neben Buch und Kalender **„Neuer Rückblick“**:

```text
Neuer Rückblick

Jahr         [ 2026 ▾ ]         oder von [      ] bis [      ]
Art          (•) Outdoor   ( ) Familie   ( ) Gemischt
Quelle       [x] Touren  [x] Flüge  [x] Familienfotos   [ ] immer Outdoor
Wer soll vorkommen?   (Emma) (Oma) (Paul)
Umfang       ( ) knapp   (•) normal   ( ) ausführlich
Titel        [ 2026 ]  darunter [ Unterwegs ]
                                                    [ Zusammenstellen ]
```

„Immer Outdoor“ gibt es je Fotoordner: Alle seine Fotos zählen dann als Outdoor. Base merkt sich den Haken.
„Wer soll vorkommen?“ zieht Fotos mit diesen Personen vor. „Umfang“ heißt rund 20, 40 oder 60 Seiten, soweit das Jahr
es hergibt. *(Vorschlag)*

### Die drei Arten

| | Was hineinkommt | Kapitel | Zahlen und Bestwerte |
|---|---|---|---|
| **Outdoor** | Fotos, die auf einer Tour oder einem Flug entstanden, draußen ohne Aufzeichnung oder in einem Ordner „immer Outdoor“. Familie gern, aber nur dort | Reisen, Gruppen, Dazwischen | ja |
| **Familie** | Fotos mit Menschen aus allen Quellen, bekannte Personen zuerst; von Touren nur Fotos mit bekannten Personen | Reisen, dazwischen die Monate | nein, aber die Karte mit den Reisen |
| **Gemischt** | beides; keine Seite nimmt mehr als zwei Drittel der Fotos ein | wie Outdoor, dazwischen die Monate mit den Familienfotos | ja |

### Tage ohne Aufzeichnung

Gesucht wird in den Fotos, die zu keiner Tour und keinem Flug gehören. Liegen an einem Tag mindestens drei, deren
Einordnung nach draußen klingt (Berg, Schnee, Ski, Fels, Zelt, Fahrrad …), ist das ein Tag draußen ohne Aufzeichnung. *(Vorschlag)*

- **Er muss von zu Hause weg sein**, weiter als 15 km, soweit die Fotos ihren Ort kennen. Rodeln hinterm Haus ist kein Tag
  draußen. Kennt keines seinen Ort, zählen die Wörter allein.
- **Dazu gehören nur die Fotos vom ersten bis zum letzten dieser Bilder**, 90 Minuten davor und danach, im Umkreis von 25 km.
  Die Feier am Abend gehört also nicht dazu.
- **Ein Tag kann beides haben:** eine kurze Runde mit Aufzeichnung und einen Skitag ohne. Eine Aufzeichnung verdeckt nur die
  Fotos, die auf ihr entstanden. Eine Autofahrt verdeckt nichts.
- Fotos aus einem Ordner „immer Outdoor“ zählen ohne weitere Bedingung. Eine Stadtreise ist kein Tag draußen, für „Familie“ und
  „Gemischt“ aber eine Reise.
- Die Art rät Base aus den Wörtern: Ski, Berge, Klettern und Hochtour, Rad, sonst „Draußen“. **Ob es eine Skitour war
  oder ein Tag auf der Piste, weiß Base nicht** und schreibt deshalb „Skitag“; der Nutzer ändert es in der Liste.
- **Zuhause** ist, wo die meisten Touren beginnen und die meisten Fotos
  entstanden. Base rechnet das jedes Mal neu, speichert und zeigt es nicht. *(Vorschlag)*
- Sind Fotos noch nicht eingeordnet, findet Base solche Tage nicht. Das steht oben in der Liste, mit dem Weg dorthin.

### Die Liste

```text
Rückblick 2026 · Outdoor                      6 Kapitel · etwa 38 Seiten

▾ [x] Mit dem Rad ans Meer           3. – 8. August       300 km   60 Fotos
       Stichworte [ Gegenwind am zweiten Tag, Eis am Hafen           ]
       [x] 3. Aug.    Radtour          40 km   5 Fotos
       [x] 4. Aug.    Radtour          60 km  12 Fotos
▾ [x] Auf Ski im Januar              10. – 24. Januar              50 Fotos
       [x] 10. Jan.   Skitag  ▾        ohne Aufzeichnung  20 Fotos
▸ [x] Dazwischen                     30 kurze Runden     500 km

! 2 Touren fallen auf: vielleicht Autofahrten.          [ Prüfen … ]
                                                    [ Buch erstellen ]
```

- Der Nutzer kann Kapitel und Tage abhaken, umbenennen, ihre Art ändern, einen Tag in ein anderes Kapitel ziehen, zwei
  Kapitel verbinden und eines teilen. Was er ändert, bleibt gespeichert, auch über einen Neustart.
- **Stichworte** sind freiwillig: ein paar Worte, was war. Sie sind die beste Quelle für den Text.
- **Der Haken** entscheidet, ob etwas eigene Seiten bekommt. In den Zahlen, auf der Karte und bei den Bestwerten zählt es
  trotzdem mit, denn es war ja so. **„⋯ → Ganz weglassen“** nimmt es überall heraus. *(Vorschlag)*
- **Auffällige Touren** (Etappe 1) nennt die Liste immer. Ganze Autofahrten und falsche Sportarten zählen nicht mit, bis der
  Nutzer sie geklärt hat. Steckt nur ein Stück Autofahrt darin, bleibt die Tour mit ihren Fotos im Buch, aber **ohne
  Werte**: Sie zählt in keiner Summe und bei keinem Bestwert. „Stimmt so“ hebt das auf.
- **Die Art ändern:** Bei einem Tag ohne Aufzeichnung gilt das nur für das Buch, mit eigenen Arten wie Skitag oder Klettern. Bei
  einer Tour heißt der Punkt „Sportart der Tour ändern …“, fragt nach und ändert die Tour selbst.
- Ändert der Nutzer später Touren oder Fotos, bietet die Liste „Neu zusammenstellen“ an; seine Änderungen bleiben,
  soweit es die Tage noch gibt.
- **Liste und Buch gehören zusammen:** Ein Rückblick ist eine Liste und das Buch daraus. Ohne Buch steht er in „Kreativ“ als
  „Entwurf“. „Liste ändern …“ an einem fertigen Rückblick legt einen neuen mit einer Kopie der Liste an; der alte bleibt.
  „Kopieren“ und „Löschen“ nehmen immer beides. *(Vorschlag)*

### Kapitel

1. **Reise:** mehrere Tage hintereinander unterwegs, höchstens ein Tag Lücke, mindestens zwei Tage. Bei Radreisen
   beginnt jeder Tag höchstens 8 km vom Ende des letzten, dann darf die Lücke zwei Tage sein.
2. **Gruppe:** übrige Tage derselben Art mit brauchbaren Fotos, die höchstens fünf Wochen auseinanderliegen. Ein Kapitel wird daraus
   ab drei solchen Tagen oder zehn guten Fotos.
3. **Dazwischen:** alle übrigen Aufzeichnungen, vor allem die ohne Fotos, als Balken je Monat ohne eigene Seiten. Die Runden nach
   Feierabend landen also hier und nicht in einem Kapitel ohne Bilder.
4. **Monate** (nur Familie und Gemischt): Fotos mit Menschen, die in keinem anderen Kapitel stehen, ab vier guten Fotos im Monat.
   Ein Monat beginnt ohne Kapitelanfang und Text, sein Name steht in der Leiste der ersten Seite. Ausflüge von einem Tag stehen in ihrem Monat.

Ergeben sich mehr als zehn Kapitel ohne die Monate, verbindet Base die kleinsten benachbarten derselben Art. *(Vorschlag)*

**Titel:** Gipfel, Pässe und Hütten mit Namen und Höhe kennt Base aus den installierten Karten. Es nimmt, was am höchsten Punkt der
Tour oder nahe den Fotos liegt; passt nichts klar, steht dort nur Art und Zeit („Auf Ski im Februar“). Namen von
Gebirgsgruppen kennt Base nicht. Die Gipfel stehen nur in den Kacheln der Karte (Ebene `mountain_peak`), nicht in der Suche. Wo keine Karte installiert ist, gibt es keine Namen. Ein Name aus der Karte ist ein
Vorschlag in der Liste und gilt erst mit „Buch erstellen“.

## Auswahl der Fotos

Wie beim Kalender: messen, höchstens 25 je Kapitel und Wunschseite vormerken, das Modell bewertet, höchstens rund 400 im
ganzen Buch. Ohne Ollama zählt, was gemessen ist. Aus der Probe kommt dazu:

- **Jeder Tag eines Kapitels kommt vor**, bevor ein Tag ein drittes Foto bekommt.
- **Auf einer Seite stehen nur Fotos eines Orts** oder eines Tages, soweit es geht.
- Fotos von Karten, Buchseiten, Schildern und Bildschirmen kommen nicht von selbst ins Buch.
- Kein Foto steht zweimal im Buch. Menschen und Landschaft wechseln sich ab.
- Fotos der Touren und der Fotoordner zählen gleich; gleiche Inhalte und verkleinerte Kopien nur einmal.

## Die Seiten

A4 quer, einzelne Seiten, wie in der Probe. Sie enthält private Fotos und liegt nicht im Repo; ihre Maße stehen hier, Schriftgrößen in mm.

- **Deckblatt:** Foto über die ganze Höhe, 205 mm breit (Hochformat 157,5). Daneben auf der Farbfläche mittig der Titel (34) und
  die Zeile darunter (8).
- **Das Jahr in Zahlen:** links ein Foto, 118 mm breit. Rechts ab 134 mm die Überschrift (9, fett), vier große Zahlen in zwei
  Spalten (15, fett, `#1f3557`, darunter klein, was sie zählen): Touren, Kilometer, Höhenmeter, Tage, alle „aufgezeichnet“.
  Darunter die Tabelle je Sportart und der Satz „Dazu kommen 20 Tage draußen ohne Aufzeichnung.“
- **Das Jahr auf der Karte:** Relief über die ganze Seite in hellem Graugrün aus dem Höhenmodell der installierten Karten,
  darauf die Tracks je Sportart in einer Farbe (0,7 mm), ein Punkt mit 3 mm für jeden Tag ohne Aufzeichnung und bis zu zehn Namen (3,6). Der
  Ausschnitt fasst das Gebiet mit den meisten Tagen. Was weit weg ist, bekommt ein eigenes Fenster (etwa 74 × 70 mm, höchstens
  zwei) in einer Ecke, in der nichts liegt; ebenso die Legende. Ohne Höhenmodell stehen dort nur die Linien.
- **Kapitelanfang:** Foto über die ganze Höhe, 197 mm breit (Hochformat 150). Daneben auf der Farbe des Kapitels Titel (9, fett), Zeit
  (4,8), Text (4,2, Zeilenabstand 1,5), die Zahlen des Kapitels (fett) und bei Reisen mit dem Rad der Weg als weiße Linie ohne Karte.
- **Fotoseiten:** 1 bis 4 Fotos in den Zuschnitten des Kalenders, 186 mm hoch, 1,6 mm Abstand. Darunter die Leiste, 24 mm: links
  Datum (5,6, fett) und Ort (4,4), rechts die aufgezeichneten Werte dieser Tage. Zwei Seiten hintereinander haben möglichst
  verschiedene Zuschnitte.
- **Farbe:** eine je Kapitel, dunkel, aus dem großen Foto, nach den Regeln des Kalenders. Schrift Lato, weiß.
- **Zum Schluss** auf hellem Grund (`#f6f4ef`): links „Dazwischen“ als Balken je Monat, rechts „Das Meiste auf einer Tour“ aus den
  gezählten Aufzeichnungen: weiteste Tour und meiste Höhenmeter je Sportart, höchster Punkt, bei Flügen der längste.

**Zuhause:** Ein Buch wird auch verschenkt. Die Jahreskarte ist nie feiner als 1 : 500.000, Linien sind auf 500 m gerundet, und
der Weg einer Reise steht ohne Karte da. Orte im Umkreis von 15 km um zu Hause nennt die Leiste nicht. *(Vorschlag)*

## Texte

Jeder Kapitelanfang bekommt zwei bis vier Sätze. In der Probe schrieb muse lebendig, erfand aber Kleinigkeiten; gemma blieb bei
den Fakten, klang aber steif. Deshalb in Schritten:

1. **Fakten** aus Base: Tage, Orte, Werte, was auf den Fotos vorkommt, dazu Notizen der Touren und die Stichworte.
2. **Das Schreibmodell** (Vorgabe gemma4:31b, nach Versuchen mit echten Jahren; muse bleibt wählbar) schreibt daraus.
3. **Feste Regeln** im Programm prüfen Zahlen, Namen und Länge, wie schon beim Fotobuch.
4. **Das Bewertungsmodell** (Vorgabe gemma) prüft jeden Satz: Steht das in den Fakten? Ein Satz, der durchfällt, geht mit dem Grund
   zurück, höchstens zweimal.
5. Bleibt er falsch, fällt der Satz weg. Bleibt nichts übrig, steht dort ein schlichter Satz aus dem Programm.

Ob Schritt 4 genug findet, zeigt die Probe in Etappe 2; der Nutzer liest sie, bevor es weitergeht. Jeden Text kann
der Nutzer ändern oder mit einem Wunsch neu schreiben lassen, wie im Fotobuch. Ohne Ollama steht der schlichte Satz da.

## Das Buch ändern

Dieselben Handgriffe wie beim Kalender: anderes Foto (Vorauswahl, dann Kapitel, dann Suche mit Zeitraum), Ausschnitt schieben,
weglassen, 1 bis 4 Fotos, andere Aufteilung, andere Farbe (gilt für das Kapitel), Texte und Ortszeile, „Seite wie
vorgeschlagen“, „Rückgängig“ für die letzten 50 Änderungen. Dazu: eine Seite entfernen, eine Fotoseite nach dieser einfügen,
die Seiten für Zahlen, Karte und Bestwerte ausblenden. Kapitel und Tage ändert man in der Liste.

**PDF** wie beim Kalender: zum Ansehen ohne Beschnitt, für die Druckerei mit 3 mm Beschnitt und bis zu 300 dpi. Für die
Druckerei ist die Zahl der Seiten durch vier teilbar; fehlende füllt Base am Ende mit leeren in der Farbe des Deckblatts
und sagt es. *(Vorschlag)*

## Aufbau und Daten

- Neuer Teil `review` in `core-book`, neben `calendar`. Buch und Kalender behalten Format und Verhalten.
- Auffällige Touren, Kapitel, Tage ohne Aufzeichnung und Seitenaufteilung sind reine Rechnungen ohne Dateien und Uhr.
- Touren, Flüge, Fotos, Personen und Namen aus der Karte reicht Base hinein. Die Modelle bekommen nur ein Bild oder die Fakten
  eines Kapitels.
- Jeder Rückblick liegt in `reviews/<id>/` im Datenordner, mit Kopien seiner Fotos und eigener Formatversion. Er lässt
  sich ohne die Fotoordner ansehen, ändern und drucken.
- Er gehört zum Konto, wird bei der Anmeldung übernommen und mit dem Konto entfernt, wie Bücher und Kalender. Kein Abgleich.
- `outdoor.sqlite` und `photos.sqlite` behalten ihr Schema. „Stimmt so“ und „immer Outdoor“ stehen in den vorhandenen Einstellungen, je Konto.
- Buch, Kalender und Rückblick entstehen nacheinander, nie zugleich.

## Reihenfolge

1. **Touren aufräumen:** mehrere Sportarten auf einmal, „Touren prüfen“. **Halt: Der Nutzer räumt seine Touren auf.**
2. **Kern mit Probe:** Kapitel, Tage ohne Aufzeichnung, Auswahl, Seiten, Karte, Texte, PDF, auf der Kommandozeile mit einer Kopie der
   Daten. **Halt: Der Nutzer sieht sich drei PDFs an, eines je Art.**
3. **In Base:** Formular, Liste, Entstehen im Hintergrund, Ansehen, PDF, Konto. **Halt: Der Nutzer prüft.**
4. **Ändern und Kopieren**, Selbsttest, Doku. **Halt: Der Nutzer prüft.**

## Woran wir merken, dass es gut ist

- Beim Aufräumen findet Base mindestens neun von zehn Longboard-Fahrten des Nutzers, und höchstens jeder zehnte schon
  angehakte Vorschlag ist falsch.
- Der Nutzer ändert in der Liste höchstens jeden fünften Tag und tauscht im Buch höchstens ein Viertel der Fotos.
- In den Texten der drei Proben findet er keinen erfundenen Satz.
- Jede Zahl im Buch stimmt mit der Statistik in Base für dieselben Touren überein; gezählt werden immer ganze Touren.
- Mit Modell vergehen bis zum fertigen Buch höchstens 20 Minuten.

## Dem Bauenden überlassen

- Gewichte der Auswahl und Schwellen, in den genannten Grenzen und geprüft an echten Aufzeichnungen.
- Die Wörterliste für „draußen“ und die Farben der Sportarten auf der Karte.
- Wie viel Kalender und Rückblick sich beim Ansehen und Ändern im Programm teilen.
