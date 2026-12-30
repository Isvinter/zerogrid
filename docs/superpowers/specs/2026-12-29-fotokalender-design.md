# Fotokalender in Base

Stand: 2026-12-29 · vom Nutzer freigegeben; Stil „Farbige Leiste“, Zuschnitte und Zeitraum vom Nutzer gewählt

Was der Nutzer entschieden hat, steht ohne Zusatz da. Was ich festgelegt habe, trägt *(Vorschlag)*.

## Worum es geht

Der Nutzer möchte aus seinen Fotos einen Wandkalender machen, für die Familie zu Hause und als Geschenk für die
Großeltern. Die Fotos kommen aus Touren und aus den Fotoordnern, also aus Zehntausenden, die niemand von Hand
durchsehen will. Base soll einen Kalender vorschlagen, der schon gut ist, und der Nutzer tauscht aus, was ihm
nicht gefällt. Großeltern wollen Menschen sehen, allen voran die Kinder; Landschaft ergänzt.

Es ist nicht eilig: Der Kalender muss nicht für 2027 fertig sein.

## Ziele

- Ein Wandkalender in A4 quer: Deckblatt und zwölf Monatsblätter mit je 1, 2 oder 3 Fotos, auf ein oder zwei
  Blättern auch 4.
- Base wählt aus: passend zum Monat, Menschen zuerst, abwechslungsreich.
- Alles lässt sich tauschen und zurücknehmen, mit denselben Handgriffen wie im Fotobuch.
- Feiertage des Bundeslands und einmal eingetragene Geburtstage stehen im Kalender.
- Aus einem fertigen Kalender wird schnell eine zweite Fassung für die Großeltern.
- Ein PDF, das eine Druckerei annimmt und das sich auch zu Hause drucken lässt.

## Nicht-Ziele

- Andere Formate (Hochformat, A3, Tischkalender, Jahresübersicht), Wochennummern, Ferien, Mondphasen.
- Platz zum Hineinschreiben. Die Tage stehen in einer schmalen Leiste, damit die Fotos groß sind.
- Weitere Stile. „Randlos“ und „Weißer Rand“ standen zur Wahl; später denkbar, jetzt nicht gebaut.
- Bildunterschriften und andere Texte vom Modell.
- Freies Verschieben von Fotos auf dem Blatt.
- Feiertage anderer Länder, Kalender-Abgleich (iCal), Bestellen bei einer Druckerei.
- Abgleich mit anderen Geräten, Kalender in Trail oder Sky, Fotos von Flügen.

## Was auf keinen Fall passieren darf

- Ein Wochentag, ein Feiertag oder ein Geburtstag steht falsch im gedruckten Kalender.
- Ein Gesicht ist angeschnitten, obwohl es anders gegangen wäre.
- Ein Foto, ein Name oder ein Geburtstag verlässt den Rechner oder steht im Log.
- Base ändert etwas an den Fotos, Touren oder Personen.
- Änderungen des Nutzers gehen verloren, etwa durch „Andere Aufteilung“, einen Absturz oder eine abgezogene SSD.
- Ein Geburtstag passt nicht mehr in die Leiste und fehlt, ohne dass Base es sagt.

## Wege, die zur Wahl standen

**Stil** (Probe vom 29.12.2026: neun Blätter mit echten Fotos in drei Stilen)
- *Randlos:* Fotos bis an den Rand, weiße Leiste.
- *Weißer Rand:* Fotos mit Rand und Abstand, Buchschrift. Beim Drucken zu Hause am einfachsten.
- *Farbige Leiste (gewählt):* Fotos bis an den Rand, darunter eine dunkle Leiste in einer Farbe aus dem Foto.

**Woher die Fotos eines Blatts sind**
- *Das letzte Jahr:* ein Rückblick, jeder Kalender ist anders. Monate mit wenig Fotos werden dünn.
- *Alle Jahre:* große Auswahl, aber die Kinder sind auf jedem Blatt verschieden alt.
- *Gewählt:* voreingestellt das letzte Jahr, der Zeitraum ist einstellbar, etwa die letzten drei Jahre.

**Wie es gebaut wird** *(Vorschlag)*
- *A – ein eigener Kalender neben dem Buch (gewählt):* eigene Daten und eigene Seiten, aber dieselben Bausteine
  für Bilder, Ausschnitt, Bewertung, Satz und PDF. Etwas mehr Arbeit, dafür bleibt das Fotobuch, wie es ist.
- *B – der Kalender als weiterer Stil des Fotobuchs:* klingt sparsam, aber ein Buch besteht aus Tagen, Touren,
  Texten und Doppelseiten. Fast jede Stelle bräuchte eine Ausnahme, und fertige Bücher wären in Gefahr.
- *C – die Seiten im Browserfenster setzen und drucken:* schnell zu bauen, aber ohne Beschnitt, mit unsicherer
  Auflösung und einem zweiten Weg für alles, was das Fotobuch schon kann.

## Ein Kalender entsteht

In **„Kreativ“** steht neben „Neues Buch“ der Knopf **„Neuer Kalender“**. Das Formular ist kurz, und alles hat
eine Vorgabe:

```text
Neuer Kalender

Beginnt      [ Januar ▾ ] [ 2028 ▾ ]
Fotos aus    (•) den letzten 12 Monaten  ( ) den letzten 3 Jahren
             ( ) allen Jahren            ( ) von [2024] bis [2026]
Quelle       [x] Touren  [x] Familienfotos
Wer soll vorkommen?   (Emma) (Oma) (Opa) (Paul)        alle, wenn nichts gewählt ist
Bundesland   [ Bayern ▾ ]
Geburtstage  6 eingetragen · Bearbeiten …
Titel        [ 2028          ]  darunter [ Unser Jahr       ]

1.240 Fotos, 860 davon mit Menschen. Für März gibt es nur 2.
                                              [ Kalender erstellen ]
```

- **Beginn:** Vorgabe ist der nächste Januar; jeder Monat geht. Der Kalender hat immer zwölf Monate.
- **„Die letzten 12 Monate“** zählen ab heute, nicht nach Kalenderjahr *(Vorschlag)*: Wer im November einen Kalender
  macht, bekommt für Dezember die Bilder des letzten Dezembers. Auf ein Blatt kommen Fotos *dieses Monats* aus dem
  gewählten Zeitraum.
- **Wer soll vorkommen?** zeigt die Personen mit Namen. Ohne Auswahl zählen alle Personen gleich. Ohne Personen
  oder ohne Gesichtserkennung fehlt die Zeile, alles andere geht.
- **Quelle:** Touren und jeder Fotoordner einzeln; Vorgabe alles. Ist ein Ordner nicht angeschlossen, sagt Base das
  hier, denn seine Fotos kann es dann nicht nehmen.
- Das Bundesland merkt sich Base als Vorgabe für den nächsten Kalender; die Geburtstage sind eine Liste für alle.
- Die Zeile unten sagt vorher, wie viel da ist und wo es dünn wird. Sind viele Fotos noch nicht eingeordnet, steht
  dort, dass die Auswahl danach besser wird; sperren tut Base deshalb nichts.
- Der Kalender entsteht im Hintergrund, mit Fortschritt, „Abbrechen“ und „Fortsetzen“ wie ein Buch. Es entsteht
  immer nur eines zur gleichen Zeit, Buch oder Kalender; das Einordnen wartet so lange.

## Auswahl der Fotos

Die Reihenfolge der Schritte steht fest; die Gewichte sind Startwerte und werden mit echten Fotos geprüft.

1. **Vorrat je Monat** aus Zeitraum und Quelle, ohne ein Modell und ohne die Fotodateien zu lesen. Gleiche Inhalte
   zählen einmal, ebenso ein Original und seine kleinere Kopie aus einem Messenger, auch bis zu 30 Tage später; das
   sieht Base erst beim Messen (Schritt 3), und das Original bleibt. Eine Kopie ist es nur, wenn die Bilder selbst
   gleich aussehen (verkleinert verglichen); im Zweifel sind es zwei Fotos. Von Serien (wenige Minuten, fast gleiches
   Bild) bleibt später nur das beste Foto.
2. **Vorauswahl**, höchstens etwa 25 Fotos je Monat: zuerst mit gewählten Personen, dann mit anderen Personen, dann
   mit Menschen laut Einordnung, dann der Rest. Verteilt über die Tage, damit nicht ein Ausflug alles füllt.
3. **Messen und bewerten:** Nur die Vorauswahl liest Base in voller Größe (Schärfe, Belichtung, Auflösung), und nur
   die besten davon bewertet das Modell, mit derselben Frage wie beim Fotobuch. Das sind höchstens etwa 150 Fotos,
   also wenige Minuten. Ohne Ollama zählt, was gemessen ist.
4. **Verteilen über das Jahr:**
   - Menschen gehen vor Landschaft. Jede gewählte Person kommt auf mehrere Blätter, über das Jahr verteilt, soweit
     es Fotos gibt. Zwei bis drei Blätter dürfen auch reine Landschaft sein, wenn die Bilder besonders gut sind.
   - Kein Foto steht zweimal im Kalender, auch nicht auf dem Deckblatt.
   - Auf einem Blatt stehen möglichst Fotos aus demselben Jahr. *(Vorschlag)*
   - Fotos unter 150 dpi an ihrem Platz meidet Base, wenn es andere gibt.
5. **Zu wenig Fotos in einem Monat:** erst weniger Fotos auf dem Blatt. Gibt es gar keines, nimmt Base eines aus den
   Nachbarmonaten, also aus derselben Jahreszeit. Am Blatt steht dann links in Base „Aus Juni 2026“, im Druck nicht.
   Findet sich auch dort keines, bleibt ein leeres Feld mit „Foto wählen“, und Base nennt den Monat.
6. **Deckblatt:** ein Foto mit möglichst vielen der gewählten Personen.

**Fotos ohne Datum** kommen nie von selbst in den Kalender. Über die Suche beim Tauschen sind sie erreichbar.
Fotos, von denen nur der Tag bekannt ist (WhatsApp), zählen normal.

## Die Blätter

A4 quer, 297 × 210 mm. Oben die Fotos bis an den Rand, zwischen ihnen 1,2 mm in der Farbe der Leiste, unten die
Leiste. In der Probe, die der Nutzer gewählt hat, waren die Fotos 168 mm hoch und die Leiste 42 mm. Die Probe enthält
private Fotos und liegt deshalb nicht im Repo; ihre Maße stehen hier.

```text
1 Foto            2 Fotos
┌──────────────┐  ┌──────┬───────┐  ┌─────────┬────┐  ┌────┬─────────┐
│              │  │      │       │  │         │    │  │    │         │
└──────────────┘  └──────┴───────┘  └─────────┴────┘  └────┴─────────┘
                    gleich breit       60 : 40           40 : 60
3 Fotos
┌─────────┬────┐  ┌────┬─────────┐  ┌────┬────┬────┐
│         ├────┤  ├────┤         │  │    │    │    │
└─────────┴────┘  └────┴─────────┘  └────┴────┴────┘
   62 : 38           38 : 62           drei Hochformate
4 Fotos
┌─────────┬────┐  ┌────┬─────────┐  ┌──────┬───────┐
│         ├────┤  ├────┤         │  ├──────┼───────┤
│         ├────┤  ├────┤         │  │      │       │
└─────────┴────┘  └────┴─────────┘  └──────┴───────┘
   67 : 33           33 : 67           vier gleiche
```

- **Die Dreierleiste der Viererblätter ist ein Drittel breit.** Der Nutzer wollte sie breiter als im ersten
  Vorschlag; die Bilder darin werden auf das Querformat des Felds zugeschnitten.
- **Die Fotos bestimmen den Zuschnitt:** Base nimmt den, bei dem am wenigsten verloren geht und alle Gesichter ganz
  bleiben. Das wichtigste Foto bekommt das größte Feld.
- **Abwechslung:** Zwei Blätter hintereinander haben nie denselben Zuschnitt, auch nicht gespiegelt. Übers Jahr
  mischen sich 1, 2 und 3 Fotos ungefähr gleich; 4 gibt es höchstens zweimal und nur, wo viele gute Fotos sind.
- **Gesichter:** Base kennt ihre Orte. Der Ausschnitt lässt sie ganz, mit Luft über dem Kopf. Selfies aus der Nähe
  kommen in breite oder große Felder. In den oberen 10 mm liegt möglichst kein Gesicht, dort sitzt oft die Spirale
  oder Lochung. *(Vorschlag)*

### Die Leiste

```text
┌──────────────────────────────────────────────────────────────────────────┐
│ August 2028                          15. Mariä Himmelfahrt · 21. Opa wird 70 │
│ Di Mi Do Fr Sa So Mo Di Mi Do Fr Sa So Mo Di …                             │
│  1  2  3  4  5  6  7  8  9 10 11 12 13 14 15 …                             │
└──────────────────────────────────────────────────────────────────────────┘
```

- Alle Tage in einer Zeile, darüber der Wochentag. Samstage fett, Sonn- und Feiertage in einem warmen Ton, ein Punkt
  unter Geburtstagen und eigenen Tagen. Die Zahlen haben 6,0 mm Schriftgröße, etwas
  weniger, als 31 in einer Zeile zuließen (Wunsch des Nutzers nach der Probe).
- Rechts oben die Feiertage und Geburtstage des Monats. Wird es zu viel, geht Base auf zwei Zeilen und wird kleiner.
  Reicht auch das nicht, sagt Base beim Blatt, was nicht hineinpasst; still fallen lässt es nichts.
- Maße der Probe: 10 mm Rand links und rechts, Monat fett und Jahr blasser mit 9,5 mm Schriftgröße, Wochentage 3,7 mm,
  Eintragungen 4,6 mm; Schrift weiß, Sonn- und Feiertage `#ffc27a`.
- **Farbe:** dunkel und gedeckt (Helligkeit um 24 %, Sättigung höchstens 42 %), aus dem größten Foto des Blatts. Zwei Blätter hintereinander sollen sich
  unterscheiden: In der Probe waren zu viele Leisten blau, dann nimmt Base die nächste kräftige Farbe aus den Fotos
  des Blatts. Schrift und Leiste haben immer einen Kontrast von mindestens 4,5 : 1.
- **Schrift:** Lato (freie Lizenz OFL), Base beigelegt.

**Deckblatt:** links das Foto über die ganze Höhe, bei Hochformat 157,5 mm breit, bei Querformat 205 mm. Rechts auf der
Farbfläche der Titel groß (26 mm Schriftgröße, bei Platzmangel kleiner) und eine Zeile darunter, beides mittig.
Vorgabe sind das Jahr und „Unser Jahr“; läuft der Kalender über den Jahreswechsel, „2027/28“.

## Feiertage und Geburtstage

- **Feiertage** kennt Base ohne Netz, für alle 16 Bundesländer: die gesetzlichen nach ihren Regeln, dazu eine kleine
  Tabelle für einmalige wie den 17. Juni 2028 in Berlin. Neue einmalige kommen mit einer neuen Version von Base oder
  als eigener Tag.
- **Ostersonntag und Pfingstsonntag** stehen überall mit Namen da, obwohl sie nur in Brandenburg gesetzlich sind:
  Auf einem Wandkalender erwartet man sie. Heiligabend und Silvester stehen nicht da. *(Vorschlag)*
- **Was nur in Teilen eines Landes gilt**, ist im Formular ein Haken, der nur dort erscheint: Mariä Himmelfahrt in
  Bayern (Vorgabe an), Augsburger Friedensfest in Bayern, Fronleichnam in Sachsen und Thüringen (Vorgabe aus).
  „Ohne Feiertage“ ist wählbar. *(Vorschlag)*
- **Bundesland und Haken gehören zum einzelnen Kalender** und lassen sich an ihm ändern. Die Fassung für Großeltern in
  einem anderen Land ändert also nichts am Kalender der Familie.
- **Geburtstage und eigene Tage** sind eine Liste, die für alle Kalender gilt: Name oder Text, Tag und Monat, bei
  Geburtstagen auf Wunsch das Geburtsjahr. Mit Jahr steht „Emma wird 3“ da, ohne „Geburtstag Emma“. Ein eigener Tag
  gilt jedes Jahr oder „nur 2028“. Namen bekannter Personen schlägt Base vor. *(Vorschlag)*
- Zu erreichen ist die Liste im Formular, am offenen Kalender und unter **Einstellungen → Kreativ**. Am Kalender
  lassen sich einzelne Einträge ausblenden, nur für diesen; so passt die Leiste auch in einem vollen Monat.
- Ein Geburtstag am 29. Februar steht in anderen Jahren am 28.
- **Ein fertiger Kalender übernimmt spätere Änderungen an der Liste nicht von selbst.** Base zeigt an ihm
  „Geburtstage haben sich geändert“ mit dem Knopf „Übernehmen“; Ausgeblendetes bleibt ausgeblendet. *(Vorschlag)*
- Die Liste gehört zum Konto, bleibt auf diesem Rechner und verschwindet mit dem Konto wie die Personen.

## Einen Kalender ändern

Der offene Kalender liegt an Stelle der Karte, ein Blatt groß, geblättert wird wie im Buch. Klickt der Nutzer etwas
an, steht links, was damit geht:

- **Ein Foto:** „Anderes Foto“ zeigt zuerst die übrigen aus der Vorauswahl des Monats, dann alle Fotos dieses Monats
  im Zeitraum. Die Suche darüber findet alles, was „Alle Fotos“ findet, auch andere Monate, Namen („emma schnee“)
  und Fotos ohne Datum. Sie lässt sich wie dort auf Jahre und einen Monat eingrenzen. Steht das gewählte schon im Kalender, tauschen die beiden die Plätze.
  „Ausschnitt schieben“ geht wie im Buch. „Weglassen“ setzt das Blatt mit einem Foto weniger neu.
- **Das Blatt** (nichts angeklickt): „Andere Aufteilung“ zeigt den nächsten Zuschnitt für dieselbe Zahl von Fotos;
  „1 2 3 4“ ändert die Zahl, neue Plätze füllt Base aus der Vorauswahl. „Andere Farbe“ geht durch die Farben des
  Blatts und ein neutrales Anthrazit.
- **Deckblatt:** Foto, Titel, Zeile darunter.
- Alles wird sofort gespeichert. **„Rückgängig“** nimmt die Änderungen eine nach der anderen zurück, die letzte
  zuerst, auch nach einem Neustart; die letzten 50 merkt sich Base. *(Vorschlag, anders als im Fotobuch)*
- **„Blatt wie vorgeschlagen“** setzt ein ganzes Blatt auf den ersten Vorschlag. Steht eines seiner Fotos inzwischen
  woanders, tauschen die beiden zurück. Auch das lässt sich mit „Rückgängig“ zurücknehmen. Im Fotobuch hat jede Stelle
  ihren eigenen Vorschlag; das geht hier nicht, weil sich die Zahl der Fotos ändern kann.
- Ein selbst gewählter Ausschnitt gehört zum Foto und bleibt beim Wechsel der Aufteilung erhalten, so gut das neue
  Feld es zulässt. Vier Fotos auf mehr als zwei Blättern sind dem Nutzer erlaubt, die Grenze gilt nur für den Vorschlag.
- Beginn, Zeitraum und Personen lassen sich nachträglich nicht ändern; dafür gibt es „⋯ → Neu erstellen …“, das mit
  denselben Vorgaben ein neues Formular öffnet und den alten Kalender stehen lässt. Titel, „Zeile darunter“, Bundesland
  und Haken kommen so mit, wie der Kalender sie jetzt hat.
- **„⋯ → Kopieren“** macht eine eigenständige zweite Fassung mit allen Änderungen und fragt nach einem Titel. So
  entsteht der Kalender für die Großeltern. Bundesland und ausgeblendete Einträge kann die Kopie für sich ändern.

## PDF

Wie beim Fotobuch „Als PDF speichern …“ mit zwei Arten, 13 einzelne Seiten ohne Rückseiten:

- **Zum Ansehen und für zu Hause:** A4 ohne Beschnitt. Der Text dazu sagt, dass viele Drucker am Rand einen weißen
  Streifen lassen.
- **Für die Druckerei:** bis zu 300 dpi, 3 mm Beschnitt. Danach nennt Base die Blätter mit Fotos unter 150 dpi.

In der Leiste steht nichts näher als 8 mm am Rand, damit beim Schneiden nichts fehlt.

## Aufbau und Daten

- Neuer Teil `calendar` in `core-book`. Er nutzt die vorhandenen Bausteine für Kopien, Messen, Ausschnitt, Bewertung,
  Satz mit Typst und PDF. Format und Verhalten der Fotobücher ändern sich nicht.
- Feiertage und Blattaufteilung sind reine Rechnungen ohne Dateien und Uhr, damit sich jede Regel prüfen lässt.
- Welche Fotos es gibt, wer darauf ist und wo die Gesichter sind, reicht Base hinein; `core-book` kennt weder die
  Datenbanken noch Namen. Das Modell bekommt nur das Bild.
- Jeder Kalender liegt in `calendars/<id>/`, neben `books/`, mit eigener Formatversion. Eine ältere Base sieht ihn
  dadurch nicht und kann ihn nicht beschädigen. Eine unlesbare Datei wird nie überschrieben.
- **Die Fotos des Kalenders sind Kopien** wie beim Buch, dazu je Monat bis zu acht weitere aus der Vorauswahl; der Rest
  wird nach dem Erstellen gelöscht (sonst über 1 GB je Kalender). „Kopieren“ belegt keinen Platz für Fotos doppelt.
  Ein fertiger Kalender lässt sich deshalb auch ohne die SSD ansehen, ändern und drucken; nur die Suche nach weiteren
  Fotos braucht die Originale.
- Im Kalender stehen Ort und Größe der Gesichter für den Ausschnitt, aber keine Namen und keine Gesichtsabdrücke.
  Welche Personen gewählt waren, steht nur als Kennung darin.
- Die Kalender und die Liste der Geburtstage gehören zum Konto, werden bei der Anmeldung übernommen, in den
  Rückfragen zum Konto mitgezählt und mit ihm entfernt. Sie werden nicht abgeglichen.
- `outdoor.sqlite` und `photos.sqlite` behalten ihr Schema.
- Doku: Abschnitt in `docs/BASE.md`, Backup um `calendars/` und die Geburtstage ergänzt, Lato in
  `docs/DATENQUELLEN.md` und „Über ZeroGrid“.

## Reihenfolge

1. **Kern mit Probe:** Feiertage, Aufteilung, Auswahl, Blätter, PDF. Geprüft auf der Kommandozeile mit den Kopien der
   Tourenfotos aus der Personenprobe. Das Werkzeug sucht darauf selbst nach Gesichtern und legt ähnliche zu
   nummerierten Gruppen zusammen; die Datenbanken des Nutzers braucht und liest es nicht. **Kurzer Halt: Der Nutzer
   sieht sich das PDF an**, bevor in Base etwas darum herum entsteht.
2. **In Base:** Formular, Geburtstage, Entstehen im Hintergrund, Ansehen, PDF, Konto. **Halt: Der Nutzer prüft.**
3. **Ändern und Kopieren**, Selbsttest, Doku. **Halt: Der Nutzer prüft.**

## Woran wir merken, dass es gut ist

- Der Nutzer macht aus seinen echten Fotos einen Kalender und tauscht höchstens ein Viertel der Bilder.
- Wochentage und Feiertage stimmen für alle Bundesländer in den Jahren 2026 bis 2035 mit einer amtlichen oder
  vergleichbar verlässlichen Liste überein.
- In der Probe mit echten Fotos ist kein Gesicht angeschnitten, das mit einem anderen Zuschnitt ganz gewesen wäre.
- Von „Kalender erstellen“ bis zum ersten Blick vergehen mit Modell höchstens 10 Minuten, auch bei Zehntausenden Fotos.
- Ein Probedruck auf A4 lässt sich aus zwei Metern lesen.
- Die Großeltern hängen ihn auf.

## Dem Bauenden überlassen

- Die Gewichte der Auswahl und die genaue Zahl der Vorauswahl, in den genannten Grenzen.
- Maße innerhalb der Leiste, der genaue Weg zur Farbe, solange der Kontrast stimmt.
- Wo die Liste der Geburtstage und das Bundesland gespeichert werden, solange beide Datenbanken ihr Schema behalten.
- Wie viel der Ansicht das Fotobuch und der Kalender sich im Programm teilen.
