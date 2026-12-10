# Nutzerstatistik in Base, Trail und Sky

Stand: 2026-12-10 · vom Nutzer freigegeben

## Worum es geht

Die Frau des Nutzers hat sich eine Statistik gewünscht, der Nutzer will sie auch: Was habe ich
insgesamt gemacht, in welcher Sportart am meisten, was sind meine Rekorde, wie aktiv war ich in
einem Zeitraum. Heute zeigt jede Tour ihre eigenen Werte, und die Tourenliste in Base hat eine
Summenzeile; eine Auswertung über alle Touren und Flüge gibt es nicht.

Beim Öffnen der Seite will der Nutzer als Erstes sehen: Gesamtdistanz, persönliche Rekorde, am
meisten ausgeübte Sportart.

Die Statistik ist je Person (je Konto). Sie ist für einen selbst, kein Nachweis für Dritte.

## Ziele

- Eine Statistikseite in Base (Touren und Flüge), in Trail (Touren) und in Sky (Flüge).
- Ein Zeitraum-Schalter oben gilt für die ganze Seite: „4 Wochen“, ein Jahr (blätterbar),
  „Gesamt“. Dazu der Vergleich mit dem Vorzeitraum.
- Touren: Summen von Distanz, Aufstieg, Abstieg, Zeit in Bewegung, Pausenzeit und Zahl der
  Touren; dasselbe je Sportart, auch wenn eine Tour mehrere Sportarten hat.
- Flüge getrennt von Touren: Zahl, Flugzeit, Startwert aus dem Flugbuch, Rekorde.
- Aktivität über die Zeit als Balkendiagramm, Messgröße wählbar (Zeit, Distanz, Aufstieg; bei
  Flügen Flugzeit, Zahl).
- Eine kleine, feste Liste persönlicher Rekorde. Jeder Rekord öffnet mit einem Klick die Tour
  oder den Flug, aus dem er stammt, damit Ausreißer durch GPS-Sprünge sofort auffallen.
- Meilensteine aus festen Schwellen (erreicht / „noch x bis …“).
- Auf allen Geräten eines Kontos dieselben Tourenzahlen, auch ohne Netz.

## Nicht-Ziele

- Eine Sportart „Auto“. Der Nutzer zeichnet Autofahrten nicht auf; eine neue Sportart ist nicht
  billig (Entscheidung 2026-12-10: bleibt draußen).
- Die Zeitschätzung einer Sportart aus den eigenen Tracks eichen. Idee des Nutzers vom
  2026-12-10; baut später auf den Abschnittswerten dieses Vorhabens auf.
- Vergleiche zwischen Personen. Kommt frühestens mit dem Teilen zwischen Nutzern; hier nur
  vorgemerkt: Rekorde und Summen sind je Konto und könnten später vergleichbar werden.
- Eigene Ziele, Benachrichtigungen bei Meilensteinen, Export der Statistik.
- Die Tourenlisten auf Geländehöhen umstellen (die zeigen weiter die GPS-Werte; der Aufstieg
  der Statistik kann deshalb von der Summenzeile der Liste abweichen, Distanz und Zeit nicht).
- Statistik in Sky je Konto trennen. Sky hat einen Flugordner ohne Besitzer je Datei; seine
  Statistik gilt für das Gerät (Entscheidung von Claude: Sky ist das Gerät eines Piloten).
- Flugbuch (von Hand eingetragene Flüge, Startwert, Startplätze) nach Sky abgleichen.

## Was auf keinen Fall passieren darf

- Die Statistik eines Kontos enthält Touren oder Flüge eines anderen Kontos auf demselben Gerät.
- Das einmalige Nachrechnen ändert Punkte, Abschnitte, Namen oder Sportarten, oder es löst beim
  Abgleich Rückfragen oder Konflikte aus.
- Statistik und Tour widersprechen sich bei Distanz und Zeit.
- Die Flugseite sieht nach amtlichem Flugnachweis aus.
- Eine einzelne beschädigte Tour lässt die ganze Seite leer; sie wird ausgelassen.
- Die Seite wird mit jeder weiteren Tour spürbar langsamer (kein Lesen aller Punkte beim Öffnen).

## Wege, die in Frage kamen

1. **Bei jedem Öffnen alles aus den Punkten neu rechnen.** Kein neues Speichern, immer frisch.
   Aber bei einigen hundert Touren Millionen Punkte: in Base zäh, auf dem Handy zu langsam, und
   Geräte, deren Punkte noch nicht da sind, hätten Lücken.
2. **Abschnittswerte bei der Tour mitspeichern und darüber rechnen** (gewählt vom Nutzer,
   2026-12-10). Wann immer eine Tour berechnet wird, legt der Kern je Abschnitt Sportart, Beginn
   und Werte ab; sie reisen im Abgleich mit. Die Statistik ist eine reine Funktion über diese
   kleinen Einträge, dieselbe in Base und Trail. Kostet einen Schemaschritt und ein einmaliges
   Nachrechnen.
3. **Der Server rechnet.** Scheidet aus: Statistik nur mit Konto und Verbindung, Base ohne
   Server hätte keine.

## Was gezeigt wird

Festgelegt mit dem Nutzer an zwei Entwürfen (`.superpowers/brainstorm/889873-1796913211/content/`,
`statistik-aufbau.html` Variante B und `statistik-fluege-handy.html`; nicht im Repo, nur lokal).

### Zeitraum

- „4 Wochen“: die letzten 28 Tage bis heute; Vorzeitraum die 28 Tage davor; Balken je Tag.
- Jahr: ein Kalenderjahr, mit ‹ › blätterbar, Vorgabe das laufende; Vorzeitraum das Jahr davor;
  Balken je Monat.
- „Gesamt“: alles; kein Vorzeitraum; Balken je Jahr.
- Rekorde und Meilensteine gelten immer für „Gesamt“ und sind so beschriftet.
- Tage und Monate sind die der Ortszeit des Geräts, das die Seite zeigt (wie die Listen heute).
- Ein Abschnitt zählt zu dem Zeitraum, in dem er beginnt. Eine Mehrtagestour verteilt sich so
  über ihre Tage. Die Zahl der Touren zählt eine Tour in dem Zeitraum, in dem sie beginnt.
- Abschnitte ohne Zeit (etwa ein GPX-Import ohne Zeitstempel) zählen nur bei „Gesamt“, in
  Rekorden und Meilensteinen; in keinem Balken und keinem anderen Zeitraum. Das Importdatum ist
  kein Ersatz. Für das Datum eines Meilensteins gelten sie als vor allen anderen gewesen; ist ein
  Meilenstein allein durch sie erreicht, hat er kein Datum. (Entscheidung von Claude.)

### Touren (Base: Reiter „Touren“; Trail: die ganze Seite)

Von oben nach unten:

1. Kacheln: Distanz · Aufstieg (klein darunter Abstieg) · Zeit in Bewegung (klein darunter
   Pausenzeit) · Zahl der Touren. Je Kachel klein der Wert des Vorzeitraums.
2. Aktivität: Balkendiagramm, Schalter Zeit / Distanz / Aufstieg.
3. Sportarten: je Sportart ein Balken nach der gewählten Messgröße, die größte oben, daneben
   Zeit · Distanz · Aufstieg · Abstieg. Sportarten ohne Werte im Zeitraum fehlen.
   „Sonstiges“ hat eine eigene Zeile und zählt in den Summen mit.
4. Persönliche Rekorde, je Zeile Wert, Name der Tour, Klick öffnet die Tour:
   - über alles: längste Tour (Distanz), meiste Höhenmeter (Aufstieg), längste Zeit in
     Bewegung, höchster Punkt;
   - je Sportart, die der Nutzer ausgeübt hat: längste Tour und meiste Höhenmeter; bei
     Longboard statt Höhenmetern die Höchstgeschwindigkeit. „Sonstiges“ hat keine eigenen.
   Ein Rekord je Sportart rechnet nur mit den Abschnitten dieser Sportart in der Tour.
5. Meilensteine: je Leiter der höchste erreichte (mit Datum, an dem er erreicht war) und der
   nächste mit „noch x“. Leitern (Vorschlag, Zahlen darf der Bauende runden/ergänzen):
   - Aufstieg gesamt: 10 000 · 25 000 · 50 000 · 100 000 · 250 000 · 500 000 m
   - Distanz gesamt: 500 · 1 000 · 2 500 · 5 000 · 10 000 · 25 000 km
   - Distanz je Sportart: 100 · 250 · 500 · 1 000 · 2 500 · 5 000 · 10 000 km
   Gezeigt werden nur Leitern, auf denen schon etwas erreicht ist, plus Aufstieg und Distanz
   gesamt immer.

Pausenzeit = Gesamtzeit − Zeit in Bewegung (mit dem Nutzer geklärt). Von Hand pausierte Zeit
zählt wie heute weder zur Gesamtzeit noch zur Pause; sonst wäre bei Mehrtagestouren die Nacht
eine Pause. Rast-Abschnitte zählen nur zur Pausenzeit der Summe, zu keiner Sportart.

Aufstieg und Abstieg kommen aus dem Geländemodell, wo es für den Abschnitt vorliegt, sonst aus
dem GPS (Wunsch des Nutzers: „aus dem Gelände oder aus GPS“). Die Regel ist genau die der
Tour-Ansicht: Geländewerte gibt es nur, wenn das Geländemodell die ganze Tour abdeckt, dann für
alle ihre Abschnitte; sonst für keinen. So zeigt ein Rekord denselben Aufstieg wie die geöffnete
Tour auf einem Gerät mit der Karte.

### Flüge (Base: Reiter „Flüge“; Sky: die ganze Seite)

1. Eine Zeile „Eigene Auswertung, kein amtlicher Flugnachweis“.
2. Kacheln: Flüge · Flugzeit · längster Flug · Startplätze (Zahl verschiedener Startplatz-Namen;
   in Sky entfällt die Kachel). Bei „Gesamt“ zählt der Startwert aus dem Flugbuch zu Flügen und
   Flugzeit und steht klein darunter („davon 12 Startwert“); in anderen Zeiträumen nicht, er hat
   kein Datum. Fehlt bei einem Flug die Dauer, steht vor der Flugzeit „mind.“ wie heute in der
   Liste.
3. Aktivität: Balken, Schalter Flugzeit / Flüge.
4. Rekorde mit Klick zum Flug: längster Flug (Dauer), längste Strecke (geflogener Weg), größte
   Höhe, bestes Steigen, stärkstes Sinken. Nur aus Flügen mit Aufzeichnung.
5. Meilensteine: Flüge 10 · 25 · 50 · 100 · 250 · 500; Flugstunden 5 · 10 · 25 · 50 · 100 · 250.
   Der Startwert zählt mit; ein nur durch ihn erreichter Meilenstein hat kein Datum.

Es zählen nur bestätigte Flüge (`confirmed`). Von Hand eingetragene Flüge zählen mit Zahl und
Dauer am eingetragenen Datum.

### Wo die Seite sitzt (Entscheidungen von Claude)

- **Base:** fünfter Eintrag „Statistik“ in der Leiste (`shell.ts`, `VIEWS`), eigene Ansicht
  `view-stats` mit den Reitern Touren / Flüge. Der Reiter „Flüge“ erscheint nur, wenn das Konto
  Flüge oder einen Startwert hat. Klick auf einen Rekord: wie `incoming.ts` es vormacht
  (`showTours`, `reveal`/`revealFlight`, `select`).
- **Trail:** Knopf „Statistik“ oben im Reiter „Touren“, öffnet die Seite; ein Rekord öffnet die
  Tour über `TracksController.open`. Diagramme mit Swift Charts (wird schon benutzt).
- **Sky:** Knopf „Statistik“ auf der Seite „Flüge“, öffnet eine Unterseite; ein Rekord öffnet
  den Flug wie ein Tipp in der Flugliste.
- Diagramme in Base und Sky von Hand als SVG wie `profile-chart.ts`, keine Bibliothek.
- Alle drei Farbschemata (hell, dunkel, OLED) der jeweiligen App gelten; Farben nur aus den
  vorhandenen Design-Werten.
- Texte: Base in `i18n/de.ts`; Trail und Sky wie dort üblich fest auf Deutsch.

## Abschnittswerte an der Tour

Heute liegt je Tour nur die Summe in `tracks.stats_json` (`TrackStats`, immer GPS-Höhen). Die
Werte je Abschnitt rechnet `compute_section_stats` zwar aus, hebt sie aber nicht auf; die
Geländehöhen (`dem_stats`, `app.rs`) entstehen nur beim Öffnen einer Tour.

Neu:

- Spalte `tracks.sections_json` (Migration 13, nur `ALTER TABLE`), Inhalt
  `{ "v": 1, "sections": [ … ] }`, ein Eintrag je Segment in dessen Reihenfolge:
  Sportart (die wirksame, also die des Segments oder der Tour) · ob Rast · Beginn (`start_ms`,
  erster Fix mit Zeit, sonst leer) · Distanz · Aufstieg/Abstieg GPS · Aufstieg/Abstieg Gelände
  (leer, wenn nicht vorhanden) · Gesamtzeit · Zeit in Bewegung · Höchstgeschwindigkeit · höchster
  Punkt. Die Zahlen sind genau die, die `compute_section_stats` für den Abschnitt liefert
  (einschließlich der Regeln für Rast und die Strecke nach einer Rast). Die Summe der
  Abschnitte und `stats_json` stammen immer aus derselben Rechnung und stimmen überein.
- `v` ist die Version der Rechenregeln. Ändern sich Filter oder Parameter später, wird sie
  erhöht und das Nachrechnen (unten) greift von selbst. (PLAN.md nennt eine solche Version; es
  gibt sie bisher nicht.)
- Geschrieben wird überall dort, wo heute `stats_json` geschrieben wird: Aufnahme beenden,
  Sportart der Tour oder eines Abschnitts ändern, Umstellen (`retag_activity`), GPX-Import,
  Import eines Tourpakets, `replace_segments`. Beide Werte werden zusammen geschrieben.
- Geländewerte: Beim Schreiben rechnet das Gerät sie mit derselben Regel wie `dem_stats`
  (Abdeckung ≥ 99 % über die ganze Tour, doppelte Glättung), wenn seine installierten Karten
  die Tour abdecken; sonst bleiben sie für alle Abschnitte leer.
- Liegen die Punkte einer Tour noch nicht auf dem Gerät, lehnt der Kern das Ändern der Sportart
  (Tour, Abschnitt, Umstellen) mit dem vorhandenen Fehler „noch nicht geholt“ ab, statt wie
  heute Werte aus null Punkten zu schreiben. Trail sperrt das schon in der Oberfläche; Base
  sperrt die Auswahl (unten). (Entscheidung von Claude; behebt nebenbei einen bestehenden
  Fehler.)
- Flüge bekommen keine Abschnittswerte; ihre Zahlen stehen in `flights.data_json`.

### Abgleich

- `TrackData` (`core-sync/src/content.rs`) bekommt ein Feld für die Abschnittswerte, optional
  und mit `#[serde(default)]`; `TRACK_FORMAT` bleibt 1. Ältere Stände ignorieren das Feld, neuere
  lesen alte Daten ohne es. Der Server speichert die Daten ohnehin ungelesen.
- Der Empfänger übernimmt die Abschnittswerte wie gesendet, so wie heute `stats`. Ein Gerät kann
  sie also haben, bevor die Punkte da sind; die Statistik braucht die Punkte nicht.
- Schickt ein alter Stand eine Tour ohne das Feld, gilt sie als „noch nicht berechnet“.
- Abschnittswerte mit einer höheren `v` als der eigenen (von einem neueren Stand) speichert der
  Empfänger so, wie sie kamen, auch wenn er ihre Form nicht lesen kann, und schickt sie
  unverändert weiter (Nachtrag nach der Prüfung des Zweigs, 2026-12-10). Sonst rechneten ein
  älterer und ein neuerer Stand dieselbe Tour abwechselnd nach ihren Regeln und schickten sie
  sich ohne Ende hin und her.

### Nachrechnen

Ein Durchgang im Kern, den jede App nach dem Start im Hintergrund anstößt und nach einem
Abgleich wiederholt (kein Blockieren der Oberfläche):

- Er nimmt Touren des Geräts, deren Abschnittswerte fehlen, eine ältere `v` haben oder nicht zur
  Zahl der Segmente passen, und deren Punkte auf dem Gerät liegen, und rechnet sie neu.
- Beim Nachrechnen einer Tour schreibt er auch `stats_json` nach den heutigen Regeln neu
  (Entscheidung des Nutzers, 2026-12-10). Die Rechenregeln haben sich seit November viermal
  geändert, die gespeicherten Tourwerte alter Touren stammen aus der Regel ihres Tages. Dass
  sich Distanz, Höhenmeter und Zeiten alter Touren dadurch leicht ändern, ist dem Nutzer recht;
  der jetzige Tourensatz enthält noch keine wichtigen Daten. So gilt überall eine Rechnung.
- Werte einer höheren `v` als der eigenen gelten als aktuell: Er rechnet sie nicht nach,
  ergänzt keine Geländewerte und merkt sich die Tour nur als geprüft. Die Statistik zählt sie,
  wenn sie lesbar sind und zur Zahl der Segmente passen, sonst als „wird noch berechnet“. Eine
  echte Änderung am Gerät (Sportart, Abschnitte, Import) schreibt dagegen Werte nach den
  eigenen Regeln.
- Werte mit einer unmöglichen Zahl (nicht endlich oder negativ) schreibt er nie; die Tour gilt
  als geprüft und wartet. Kann er das Geländemodell nicht lesen, behält bzw. bekommt die Tour
  Werte ohne Gelände und wird erst wieder geprüft, wenn sich die Karten ändern; Base schreibt
  den Fehler ins Protokoll.
- Er füllt leere Geländewerte nach, wenn die Punkte da sind und die Karten des Geräts die
  Tour jetzt abdecken. Vorhandene Geländewerte überschreibt er nicht (sonst schieben sich
  zwei Geräte mit verschiedenen Karten die Werte hin und her).
- Er ändert nichts außer `sections_json` und `stats_json`, und er ist wiederholbar: Ein zweiter Lauf ohne neue
  Lage schreibt nichts.
- Das Ergebnis muss die anderen Geräte erreichen (Trail hat oft die Karte nicht, Base schon).
  Der Abgleich von Touren fragt nie nach (der letzte Stand gewinnt); rechnen zwei Geräte
  dieselbe Tour gleichzeitig nach, kommen beide ohne Geländewerte auf dieselben Zahlen. Der
  Bauende stellt sicher, dass ein Stand mit Geländewerten nicht von einem ohne überschrieben
  wird.
- Er darf nicht bei jedem Start alle Touren gegen das Geländemodell prüfen. Der Bauende wählt,
  wie sich das Gerät merkt, was es schon geprüft hat (etwa je Tour den Stand der installierten
  Karten); das ist Gerätewissen und wird nicht abgeglichen.

Vor dem ersten Lauf mit echten Daten sichert der Nutzer die Datenbank, wie bei Longboard.

## Sportart in Base ändern

Nachtrag vom 2026-12-10 (Wunsch des Nutzers während der Umsetzung): Base zeigt die Abschnitte
einer Tour mit ihrer Sportart, kann sie aber nicht ändern; das ging bisher nur in Trail. Eine
Statistik je Sportart braucht die Korrektur auch am Rechner.

- In der Abschnittsliste der Tour-Ansicht ist die Sportart jedes Abschnitts eine Auswahl: Rad,
  Longboard, MTB, Wandern, Skitour, Sonstiges. Rasten haben keine.
- Im Kopf der Tour stellt eine Auswahl alle Abschnitte außer Rasten auf einmal um, wie in Trail
  (`App::set_track_activity`).
- Flüge haben keine Auswahl.
- Sind die Punkte der Tour noch nicht auf dem Gerät, ist die Auswahl gesperrt, mit dem Hinweis,
  dass die Tour erst vollständig abgeglichen sein muss.
- Nach dem Wechsel sind die Werte der Tour neu gerechnet (im Kern), die Änderung geht über den
  Abgleich an die anderen Geräte, das Nachrechnen wird angestoßen (Geländewerte) und die
  Statistik zieht nach.
- Während eine Notiz oder der Name der Tour ungespeichert ist, gelten dieselben Regeln wie für
  andere Änderungen an der Tour in dieser Ansicht.

## Rechnen der Statistik

Neues Crate `core-stats`, rein (keine Datenbank, keine Uhr, keine Zeitzone), abhängig nur von
`core-track` für `Activity`:

- **Touren:** Eingabe eine Liste von Touren (Id, Name, Abschnittswerte) und eine Anfrage
  (Zeitraum, Vorzeitraum, Grenzen der Balken). Ausgabe: Summen, Summen des Vorzeitraums, Zeilen
  je Sportart, Werte je Balken für alle drei Messgrößen, Rekorde mit Tour-Id, Meilensteine.
- **Flüge:** Eingabe eine Liste von Flügen (Id, Beginn oder Datum, Dauer, größte Höhe, Weg,
  Steigen, Sinken, Startplatz; alles außer Id optional), Startwert, dieselbe Anfrage. Ausgabe
  entsprechend.
- Die Grenzen von Zeitraum und Balken liefert die Oberfläche, weil nur sie die Ortszeit kennt;
  der Kern vergleicht nur Zeitpunkte. Wie ein von Hand eingetragener Flug (Datum ohne Uhrzeit)
  eingeordnet wird, entscheidet der Bauende; er muss am eingetragenen Tag landen.
- Die Oberflächen rechnen nichts: keine Summen, keine Rekorde, kein Sortieren der Sportarten.
  Sie formatieren nur (PLAN.md 2.2).

Wer die Eingaben holt:

- `core-app`: `App::tour_statistics` liest die Touren des aktuellen Kontos (über `Scope`, ohne
  Flüge, nachsichtig wie `readable_tracks`: eine unlesbare Tour fällt heraus) und ruft
  `core-stats`. Touren ohne Abschnittswerte zählen nicht; die Ausgabe nennt ihre Zahl, und die
  Seite zeigt dann „x Touren werden noch berechnet“. `App::flight_statistics` baut die Flüge aus
  `FlightEntry`, `flights.data_json` und dem Startplatz.
- Base: zwei Tauri-Befehle. Trail: eine Funktion in `core-ffi`. Sky: baut die Flüge selbst
  (unten) und ruft `core-stats` direkt.

### Startwert je Konto (Entscheidung von Claude)

Der Startwert liegt heute je Gerät in `settings` (`flight_start_value`), für alle Konten
gemeinsam, und wird nicht abgeglichen. In einer Statistik je Person stünde er sonst auch beim
Konto der Frau. Er wird je Konto gespeichert. Der vorhandene Wert geht an das Konto, dem die
Flüge auf dem Gerät gehören; gehören sie mehreren oder gibt es keine Flüge, bleibt er beim
Zustand ohne Konto und der Nutzer trägt ihn neu ein. Die bestehende Summenzeile der Flugliste
benutzt denselben Wert. Abgeglichen wird er weiterhin nicht.

### Sky

Sky kennt nur IGC-Dateien: die eigenen und die über den Abgleich vom Konto gekommenen. Es kennt
keine von Hand eingetragenen Flüge, keinen Startwert und keine Startplatz-Namen.

- Sky rechnet je Datei die Flugdaten mit `flight_core::flight_data` (wie Base) und gibt sie an
  `core-stats`. Das Ergebnis je Datei darf zwischengespeichert werden; die Seite darf nicht bei
  jedem Öffnen alle Dateien neu lesen.
- Überlappen sich zwei Aufzeichnungen zeitlich (derselbe Flug mit zwei Geräten), zählt nur die
  längere.
- Aufzeichnungen ohne erkannten Start (`takeoff_detected` falsch) zählen nicht.
- Unter den Kacheln steht: „Nur aufgezeichnete Flüge. Das vollständige Flugbuch mit Startwert
  steht in Base.“

## Prüfen

- `core-stats`: Tests mit gebauten Eingaben für Zeiträume und Grenzen, gemischte Touren,
  Mehrtagestour über einen Monatswechsel, Rast, Gelände- vor GPS-Wert, Rekorde je Sportart nur
  aus deren Abschnitten, Gleichstand bei Rekorden (die ältere Tour gewinnt), Meilensteine mit
  Datum, Startwert nur bei „Gesamt“, Flug ohne Dauer.
- `core-storage`/`core-app`: Abschnittswerte entstehen an jeder Schreibstelle; ihre Summe
  entspricht `stats_json`; Nachrechnen ist wiederholbar und lässt alles andere unberührt;
  Abgleich hin und zurück, auch mit Daten ohne das neue Feld; Statistik je Konto getrennt;
  beschädigte Tour fällt heraus; Startwert je Konto mit Übernahme.
- Base: Selbsttest mit echten Mausereignissen (Zeitraum und Messgröße umschalten, Reiter,
  Klick auf einen Rekord öffnet die Tour bzw. den Flug). Vergleich von Distanz, Zeit und
  Tourenzahl mit der Summenzeile der Tourenliste an echten Daten durch den Nutzer.
- Trail: Tests der FFI-Funktion; Bedienung prüft der Nutzer am Gerät (Mac-Build nötig).
- Sky: Tests in `ui/tests` und der Rust-Seite (Überlappung, nicht erkannte Starts); Desktop-
  Selbsttest; am Gerät der Nutzer.

## Meilensteine

1. **Kern und Base:** Abschnittswerte, Abgleich, Nachrechnen, `core-stats`, Startwert je Konto,
   Statistikseite in Base mit beiden Reitern.
2. **Trail:** FFI und Seite.
3. **Sky:** Flugdaten je Datei, Seite.

Nach jedem Meilenstein anhalten und zeigen; vor dem Pushen einmal fragen. Arbeit auf einem
Feature-Branch mit Pull Request.

## Dem Bauenden überlassen

- Die genaue Gestalt der Typen und der Anfrage, Namen der Befehle und Schlüssel.
- Aufteilung der Seite in Base bei schmalem Fenster; Abstände, Balkenhöhen.
- Die genauen Schwellen der Meilensteine und ob der höchste Punkt aus GPS- oder Geländehöhe
  kommt (heute gibt es je Abschnitt nur den GPS-Wert).
- Wie sich das Nachrechnen merkt, was geprüft ist.
