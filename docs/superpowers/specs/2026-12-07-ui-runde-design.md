# Entwurf: UI-Runde für Base, Trail und Sky

Stand: 2026-12-07 · Status: freigegeben (Nutzer, 2026-12-07)

Baut auf allen bisherigen Entwürfen auf; berührt vor allem
`2026-11-23-oled-dark-mode-design.md`, `2026-11-28-base-ui-touren-design.md`,
`2026-11-30-touren-trail-nach-base-design.md`, `2026-12-01-fluege-sky-nach-base-design.md`,
`2026-12-03-server-kartenbibliothek-design.md` und
`2026-12-04-konten-touren-abgleich-design.md`.

„(Nutzer)“ kennzeichnet Wünsche und Entscheidungen des Nutzers. Alles ohne Kennzeichnung
ist ein Vorschlag von Claude, den der Nutzer im Gespräch an Entwürfen gesehen und
bestätigt hat, soweit nicht als „Festlegung (Claude)“ markiert. Die Festlegungen stehen am
Ende noch einmal in einer Liste.

Die Bildentwürfe aus dem Gespräch liegen in `.superpowers/brainstorm/107911-1796645785/content/`
(`designrichtung.html`, `verbindungen.html`, `listen-aktionen.html`, `sky.html`, `base.html`,
`trail.html`, `trail-v2.html`). Sie zeigen Anmutung und Aufteilung, keine Pixelmaße. Wo
`trail.html` und `trail-v2.html` sich widersprechen, gilt `trail-v2.html`.

## Absicht

Die Funktionen der drei Apps stehen. Sie sind Stück für Stück gewachsen; jetzt sollen sie
klarer gegliedert sein und eine gemeinsame Designsprache bekommen, an der man erkennt, dass
sie zusammengehören (Nutzer). Auch Leute mit Sinn für Design und Nutzerführung sollen sich
abgeholt fühlen (Nutzer).

Maßstab ist die Frau des Nutzers: Sie nutzt Trail in der Stadt als Fahrrad-Navi und in den
Bergen beim Wandern, und Base, um ihre Touren anzusehen, Fotos hinzuzufügen und zu löschen.
Die Einrichtung (Server, Base koppeln, Konto) macht der Nutzer für sie (Nutzer). Daraus
folgt: Die Alltagsansichten müssen ohne Erklärung bedienbar sein; die Einrichtung braucht
keinen Assistenten, nur einen aufgeräumten, überall gleichen Ort.

## Ziele

1. Eine Designsprache für alle drei Apps: „Alpin“ (Nutzer), in Skys Flugansicht mit den
   großen Zahlen der Richtung „Instrument“ (Nutzer).
2. „Einstellungen“ ist überall der letzte Reiter und beginnt überall mit „Konto“ und
   „Verbindungen“ (Nutzer: Konto an derselben Stelle in allen Apps).
3. Verbindungen sind verständlich: zwei Verbindungen (Server, Base), je ein Satz, was sie
   tut, je eine Statuszeile; zwei QR-Codes statt drei (Nutzer hat bestätigt).
4. Weniger Knöpfe: erst auswählen, dann handeln (Nutzer).
5. Sky: Einstellungen als Übersicht mit Unterseiten zum Antippen (Nutzer: tippen statt
   wischen); die Flugansicht hat einen festen Platz für den Thermikassistenten.
6. Base: Karten und Einstellungen getrennt, Seitenleiste in der Breite verstellbar (Nutzer),
   Start mit „Touren“ (Nutzer), sichtbares „Foto hinzufügen“, Verbindungszustand sichtbar.
7. Trail: freie Karte, Blatt in drei Stufen mit Unterwegs-Daten in der halben Stufe, auch
   beim Navigieren ohne Aufzeichnung (Nutzer), anpassbare Kacheln, Blickrichtung am
   Standortpunkt (Nutzer), Sprachnotiz immer direkt auf der Oberfläche (Nutzer, wichtig).

## Nicht Teil dieses Vorhabens

- Der Thermikassistent selbst; nur sein Platz.
- KI-Funktionen in Base (Fotobücher, Tourberichte, Rückblicke, Personen-Tagging mit lokalen
  Modellen); nur ein freier Platz in der Leiste (Nutzer: erst, wenn alles Bisherige stabil
  läuft).
- Eine neue Kartenbibliothek für viele 1-GB-Pakete (Kacheln auf einer Karte statt Liste).
  Die Liste wird nur aufgeräumt.
- Longboard als Sportart, Teilen zwischen Nutzern, Android.
- Neue Funktionen im Abgleich oder im Server. Die Protokolle bleiben, wie sie sind.

## Was nicht passieren darf

- Die Flugansicht in Sky wird schlechter ablesbar als heute (Nutzer: soll klar ablesbar
  bleiben). Kontrast 7:1 für alles, was im Flug gelesen wird, bleibt.
- Das dunkle Aussehen auf dem iPhone kostet mehr Strom als heute: Flächen bleiben dort
  reines Schwarz (Entscheidung aus dem OLED-Entwurf).
- Eine Funktion ist nach dem Umbau nicht mehr erreichbar. Jede heutige Einstellung und jeder
  heutige Knopf hat im Entwurf einen neuen Ort oder ist hier ausdrücklich gestrichen.
- Foto, Sprachnotiz und Text sind während einer Aufzeichnung mehr als einen Tipp entfernt.
- Gekoppelte Geräte, Konten, Serveradressen und gespeicherte Einstellungen gehen beim Update
  verloren. Alle gespeicherten Werte behalten ihre Schlüssel.

## Wege, es zu bauen

**A · Grundlage zuerst, dann App für App (gewählt).** Erst die gemeinsamen Werte und das
Schema für Konto/Verbindungen in allen drei Apps, dann Sky, Base, Trail je als eigener
Meilenstein mit eigenem Plan und eigenem PR. Jede App wird einmal angefasst und ist danach
fertig; die Grundlage kann nicht auseinanderlaufen. Nachteil: Der erste Meilenstein ändert
alle drei Apps und zeigt noch wenig.

**B · App für App, jede bringt ihren Teil der Grundlage mit.** Schneller ein fertiges
Ergebnis in einer App, aber die Designwerte entstehen dreimal und driften; der gemeinsame
QR-Code braucht ohnehin beide Seiten zugleich.

**C · Erst überall die Struktur, dann überall das Aussehen.** Die Struktur wäre früh in
allen Apps da, aber jede Ansicht wird zweimal umgebaut und zweimal getestet.

Der Nutzer hat das Wie Claude überlassen; gewählt ist A.

## Meilensteine

Nach jedem Meilenstein wird angehalten und gezeigt. Jeder bekommt einen eigenen Plan, einen
Feature-Branch und einen PR.

1. **Grundlage:** Designwerte, gemeinsame Bausteine, „Einstellungen → Konto / Verbindungen“
   in allen drei Apps, ein QR-Code für Base.
2. **Sky:** Flugansicht, Einstellungen als Übersicht mit Unterseiten, Listen.
3. **Base:** Leiste, Seitenleiste, Karten/Einstellungen getrennt, Tour-Ansicht, Listen.
4. **Trail:** Karte, Blatt in drei Stufen, Unterwegs-Daten, Blickrichtung, Kamera.

Festlegung (Claude): Reihenfolge Sky vor Base vor Trail. Sky ist am kleinsten und beweist
die geteilten Web-Werte; Trail kommt zuletzt, damit sein Stand frisch ist, wenn Android
folgt.

## 1 · Grundlage

### 1.1 Designwerte

Eine Quelle für Farben, Schriftgrößen, Abstände, Radien: `design/tokens.json` im Repo. Ein
kleines Skript (`scripts/`) erzeugt daraus `tokens.css` für Base und Sky und `Tokens.swift`
für Trail; die erzeugten Dateien sind eingecheckt, ein Test prüft, dass sie zur Quelle
passen. Android bekommt später eine dritte Ausgabe. Festlegung (Claude).

Ausgangspunkt der Werte ist das heutige Base (`apps/base/ui/src/style.css`, `:root`):

| Rolle | Dunkel (Base) | Dunkel (iPhone, OLED) | Hell |
|---|---|---|---|
| Grund | `#22302f` | `#000000` | `#f2f4f1` |
| Fläche (Blatt, Seitenleiste) | `#141d20` | `#000000` mit Rand | `#ffffff` |
| Kachel | `#1b2629` | `#000000` mit Rand `#2c3a38` | `#eef1ee` |
| Text | `#e8ecea` | `#ffffff` | `#1c2420` |
| Nebentext | `#93a39d` | `#c8c8c8` | `#647069` |
| Linie | `#2c3a38` | `#3a3a3a` | `#dfe4e0` |
| Akzent | `#7fd1a6` | `#7fd1a6` | `#1f7a52` |
| Auswahl | `#21423a` | Rand in Akzent | `#dff1e8` |
| Gefahr | `#ff8a80` | `#ff7a70` | `#b3261e` |
| Aufzeichnung | `#ff8a80` | wie heute `TrackOverlay.recordingColor` | wie heute |

Die hellen Werte und die OLED-Spalte sind Vorschläge; der Bauende prüft Kontraste (Text
mindestens 4,5:1, Flugansicht 7:1) und passt an.

Festlegung (Claude): Auf dem iPhone bleibt das dunkle Aussehen reines Schwarz mit dünnem
Rand, wie im OLED-Entwurf entschieden; das Tannengrün als Fläche gibt es nur in Base. Die
Familie erkennt man am Akzent, an den Formen und am Aufbau.

Formen: Radius 12 für Kacheln und Knöpfe, 14 für Gruppen, 20 für das Blatt oben; runde
Knöpfe über der Karte. Zahlen stehen überall in Tabellenziffern. Schrift ist die
Systemschrift. Symbole: in Trail SF Symbols, in Base und Sky ein gemeinsamer kleiner Satz
eigener SVGs (Base hat `icons.ts`); gleiche Bedeutung, gleiche Form in allen Apps für Konto,
Verbindungen, Server, Base, Karte, Tour, Route, Flug, Foto, Sprachnotiz, Text.

Base ist heute nur dunkel und bleibt es. Sky und Trail behalten hell und dunkel.

### 1.2 Bausteine

In allen drei Apps gleich aussehend und gleich benannt:

- **Einstellungszeile:** Symbol, Titel, darunter in Nebentext der aktuelle Wert oder
  Zustand, rechts „›“. Zeilen stehen in Gruppen mit kleiner Überschrift.
- **Verbindungskarte:** Titel, ein Satz Erklärung, Statuszeile (● verbunden / ○ nicht
  verbunden / Fehlertext), ein oder zwei Knöpfe.
- **Kachel:** kleine Beschriftung, große Zahl, Einheit klein dahinter.
- **Listenzeile mit Aktionen:** siehe 1.5.
- **Knöpfe:** eine Hauptaktion je Ansicht in Akzent gefüllt, alle anderen neutral, Löschen
  in Gefahrfarbe und nie als Hauptaktion.

Base und Sky teilen dafür eine CSS-Datei neben `tokens.css` (Ort: `design/`, von beiden
eingebunden; wie, entscheidet der Bauende – Base baut mit Vite, Sky lädt Dateien direkt).
Trail baut dieselben Bausteine als SwiftUI-Views.

### 1.3 Einstellungen, Konto, Verbindungen

In jeder App heißt der letzte Reiter „Einstellungen“ (Base: unten in der Leiste; Sky:
vierter Reiter; Trail: vierter Reiter im ganz hochgezogenen Blatt). Die Seite ist eine
Übersicht aus Einstellungszeilen; Antippen öffnet eine Unterseite mit „‹ Einstellungen“
zurück. Die erste Gruppe ist überall:

- **Konto** – Wert: „Angemeldet als …“ und der Stand des Abgleichs, oder „Nicht angemeldet“.
  Die Unterseite enthält, was die App heute zum Konto hat: Anmelden, Code scannen,
  Einladung einlösen, Abgleich („Jetzt abgleichen“, mobile Daten), Abmelden; in Base
  zusätzlich Geräte, „Gerät hinzufügen“ (der Konto-QR-Code), Passwort ändern, Konto
  entfernen, Sperren.
- **Verbindungen** – Wert: „● Server  ○ Base“ mit dem jeweiligen Zustand. Die Unterseite
  hat genau zwei Verbindungskarten.

**Trail und Sky, Verbindungskarten:**

- *Server* – „Für unterwegs: gleicht Touren (Sky: Flüge) mit deinem Konto ab und bietet
  Karten zum Laden an.“ Status, Adresse, „Adresse ändern“. Ohne Adresse: „Adresse eingeben“.
- *Base zu Hause* – „Im selben WLAN: lädt Karten und Routen direkt vom Rechner und schickt
  Touren (Flüge) hin – ohne Server.“ Status; „QR-Code in Base scannen“; verbunden:
  „Verbindung aufheben“ (mit der heutigen Rückfrage) und „Adresse eingeben“ als Nebenweg.
  In Sky entfällt „Routen“.

**Base, Verbindungskarten:**

- *Server* – Adresse, Schlüssel, „Verbindung prüfen“; der Status steht dauerhaft da
  („● verbunden · … frei“, „Server nicht erreichbar“, „Schlüssel falsch“) und wird beim
  Öffnen der Seite und nach jedem Abgleich aufgefrischt. Damit ist der Wunsch nach
  „verbunden / nicht verbunden“ neben dem Server erfüllt.
- *Geräte im Heimnetz* – Schalter „Im Heimnetz freigeben“, „Beim Start einschalten“, Port,
  Adresse zum Kopieren, Firewall-Hinweis (wie heute, aufklappbar), „Gerät verbinden“ (zeigt
  den QR-Code), Liste der gekoppelten Geräte mit „Entfernen“.

### 1.4 Ein QR-Code für Base

Heute zeigt Base zwei Codes: die Freigabe-Adresse (`http://…`, für Karten und Routen) und
den Kopplungscode (`zerogrid://pair?v=1&a=<Adresse>&…`, für das Senden). Der Kopplungscode
enthält die Adresse schon.

Neu: Base zeigt nur noch den Kopplungscode unter „Gerät verbinden“. Trail und Sky tragen
beim Scannen eines `zerogrid://pair?`-Codes zusätzlich `a` als Adresse für Karten (Trail:
und Routen) ein und koppeln wie heute. Das Format des Codes ändert sich nicht. Ein Scan
einer reinen `http(s)://`-Adresse wird weiter angenommen (alte Base, Eingabe von Hand),
setzt aber nur die Adresse. „Verbindung aufheben“ hebt die Kopplung auf und lässt die
Adresse stehen, damit Karten weiter laden; die Adresse ändert man über „Adresse eingeben“.
Festlegung (Claude).

Bestehende Kopplungen und Adressen bleiben gültig. Der Konto-Code (`zerogrid://login?`,
`zerogrid://invite?`) bleibt getrennt unter „Konto“ (Nutzer hat bestätigt). Alle drei
Scan-Stellen einer App nehmen weiter jeden der Codes an und leiten richtig weiter, wie
Sky es heute in `send.rs` tut.

Alle Texte, die auf den alten Ort zeigen („Karten → Im Heimnetz freigeben“), werden auf
„Einstellungen → Verbindungen“ umgestellt.

### 1.5 Listen: erst auswählen, dann handeln

Gilt für Karten, Routen, Touren und Flüge.

- **Zeile:** Name, eine Zeile Fakten, höchstens eine Zustandsmarke („auf dem Server“,
  „Server hat ältere Version“, „nur hier“, „ausgeblendet“, „neuere Version verfügbar“).
  Keine Knöpfe in der Zeile.
- **Base:** Klick wählt die Zeile aus; unten in der Seitenleiste erscheint eine
  Aktionsleiste mit dem Namen der Auswahl, der Hauptaktion in Akzent, ein bis zwei weiteren
  Aktionen und „⋯“ für Seltenes und Löschen. Ohne Auswahl ist die Leiste weg.
- **Trail und Sky:** Antippen klappt die Zeile auf und zeigt ihre zwei bis drei Aktionen;
  ein weiterer Tipp oder eine andere Zeile klappt zu (Nutzer: Aufklappen passt). Wischen
  zum Löschen bleibt in Trail, wo es das heute gibt.
- **Ausnahmen:** Touren und Flüge in Base – Klick öffnet weiter die Tour; ihre Aktionen
  stehen in der Tour-Ansicht (3.3). Der Schalter „Aktiv“ je Region in Trail wird zur Aktion
  „Ausblenden“ / „Einblenden“ mit Marke „ausgeblendet“, wie in Base.
- Laufende Vorgänge (Laden, Hochladen, Bauen) zeigen ihren Fortschritt in der Zeile, mit
  „Abbrechen“ in der Zeile; das ist die eine erlaubte Ausnahme von „keine Knöpfe“.

## 2 · Sky

Die vier Reiter Instrumente / Karte / Flüge / Einstellungen bleiben (Nutzer).

### 2.1 Instrumente

Von oben nach unten: Vario (Balken und die größte Zahl des Schirms), **Assistenzzeile**,
Kacheln (Höhe, km/h, Kurs, Gleitzahl, Wind), Start/Stopp. Kacheln mit Rand statt Fläche,
Zahlen fett und groß, Beschriftung klein in Großbuchstaben. Hell und dunkel bleiben; dunkel
ist Schwarz.

Die Assistenzzeile ist eine feste Zeile in fester Höhe zwischen Vario und Kacheln: der Platz
für den Thermikassistenten. Bis es ihn gibt, zeigt sie das jeweils Wichtigste, in dieser
Rangfolge: unterbrochene Aufzeichnung / fehlende Berechtigung (kurz, mit Knopf; die heutigen
Kästen `#interrupted` und `#permissions` gehen darin auf, wenn der Platz reicht, sonst
bleiben sie darunter), sonst Richtung und Entfernung zum Landepunkt, sonst nichts (leer,
Höhe bleibt). Der Wind bleibt in seiner Kachel. Die Luftraumwarnung bleibt, wo sie ist: über
allem. Festlegung (Claude): Rangfolge und Inhalt der Zeile.

Der Schirm ist im Flug noch nicht benutzt worden (Nutzer: das Handy war beim einzigen Flug
in der Tasche). Größen und Rangfolge gelten als Vorschlag bis zum nächsten Flug.

### 2.2 Karte, Flüge

Karte: Überlagerungen (Ablesung, Folgen, Thermik, Wind, Landepunkt, Luftraum-Info) im neuen
Aussehen, Orte unverändert. Der Standortpunkt bekommt die Richtung wie in Trail (4.5), aus
dem Kurs über Grund. Festlegung (Claude).

Flüge: Liste nach 1.5 (aufklappen: Ansehen, Senden an Base, Löschen – was es heute je Flug
gibt). Der Kasten „Mit Base koppeln“ zieht nach „Verbindungen“; in „Flüge“ bleibt eine
Statuszeile mit „Neue an Base senden“ bzw. dem Stand des Abgleichs und, wenn weder Base noch
Konto eingerichtet sind, ein Verweis auf die Einstellungen.

### 2.3 Einstellungen

Übersicht (jede Zeile mit aktuellem Wert), Unterseiten mit den heutigen Reglern:

| Gruppe | Zeile | Inhalt der Unterseite (heutige Elemente) |
|---|---|---|
| – | Konto | Block „Konto“ |
| – | Verbindungen | Adresse Base + koppeln, Adresse Server |
| Fliegen | Vario und Ton | Steigen, Sinken, Lautstärke, Dämpfung, Testtöne, Standardwerte |
| Fliegen | Luftraumwarnung | an/aus, horizontal, vertikal, Vorausschau, Lautstärke, Tests, Standardwerte |
| Fliegen | Start und Landung | Ton erst ab Start, Startgeschwindigkeit, Fenster der Gleitzahl |
| Karte | Karten und Darstellung | Flugkarte/Topo, Hell/Dunkel, Relief, Regionen (Liste nach 1.5), Online-Kartenstil |
| Karte | Thermikkarte | Jahreszeit, Tageszeit, Deckkraft, Speicher leeren |
| Karte | Luftraumdaten | Stand, „Lufträume aktualisieren“ |
| – | Sensoren und Protokoll | Sensoren, Protokoll |

„Standardwerte“ gilt je Unterseite für deren Werte. Regler zeigen ihren Wert rechts neben
dem Titel, wo nötig einen Satz Erklärung darunter. Die Unterseiten sind Ansichten innerhalb
des Reiters; der Reiter merkt sich die offene Unterseite nicht über einen Neustart.

## 3 · Base

### 3.1 Leiste und Seitenleiste

Leiste: Planen, Touren, Karten; unten Einstellungen und darunter das Konto (Name der
angemeldeten Person; Klick öffnet „Einstellungen → Konto“, dort auch „Sperren“). Jeder
Eintrag hat ein Symbol mit Beschriftung. Das heutige Kontomenü im Kopf der Seitenleiste
entfällt. Zwischen Karten und Einstellungen bleibt Platz für spätere Bereiche; ein
sichtbarer Platzhalter wird nicht gebaut.

Base startet mit „Touren“ (Nutzer).

Die Seitenleiste lässt sich am rechten Rand ziehen (Nutzer), zwischen 280 px und der halben
Fensterbreite; Doppelklick auf den Rand stellt die Standardbreite her; die Breite wird
gespeichert. Die Karte passt sich an. Festlegung (Claude): Grenzen und Doppelklick.

### 3.2 Karten und Einstellungen

„Karten“ enthält nur noch: **Meine Karten** (Liste nach 1.5; Hauptaktion „Anzeigen“, dann
„Veröffentlichen“ / „Auf Server aktualisieren“, „Neu bauen“, unter „⋯“: Ausblenden, Vom
Server entfernen, Löschen; darunter „Nur auf dem Server“), **Neue Karte bauen** (der heutige
Bau-Block und die Vorlagenwahl) und **Lufträume**. Ob das drei Unterseiten oder drei
Abschnitte einer Seite sind, entscheidet der Bauende nach Platz; der Entwurf zeigt
Unterseiten.

„Einstellungen“ enthält: Konto, Verbindungen (1.3), Spracherkennung (heutiger Block
`#speech`), **Erweitert** (heutige „Werkzeuge“: Aufzeichnung am Rechner, GPS-Wiedergabe,
gpsd) und Über. Festlegung (Claude): „Erweitert“ für die Werkzeuge, weil sie nur der Nutzer
braucht.

### 3.3 Tour-Ansicht

Kopf: „‹“ zurück, Name, „⋯“. Darunter Art · Datum · Person. Vier Kacheln mit den wichtigsten
Zahlen (Strecke, Aufstieg, Dauer, Tempo; bei Flügen die passenden vier). Reiter: **Fotos**
(neu als eigener Reiter, mit Anzahl; Raster, letzte Kachel „+ Foto hinzufügen“, das den
heutigen Import für diese Tour öffnet), Notizen, Abschnitte; bei Flügen steht „Logbuch“
davor und ist wie heute der erste. Fuß: Exportieren, Farbe; Löschen unter „⋯“ mit Rückfrage.

Das Fotofenster über der Karte und die Flugleiste unten bleiben; „Fotos hinzufügen“ dort
bleibt ebenfalls. Wo die Fotos heute in der Tour-Ansicht stehen und wie der neue Reiter sich
zu Fotofenster und Notizen verhält, klärt der Bauende am Code; kein Foto darf an zwei
Stellen verschieden aussehen.

## 4 · Trail

### 4.1 Karte

Über der Karte bleiben: Suche oben; direkt darunter nebeneinander **Wegpunkte** und
**Abschnitte** (Nutzer: nicht oben links untereinander; unter der Suche war seine zweite
Wahl, über dem Blatt sitzen die Notiz-Knöpfe); rechts Standort; Hinweise der Führung
(`TurnBanner`) wie heute.

Es entfallen von der Karte: die Leiste Sommer/Winter, Hell/Dunkel mit den Reglern
Hangneigung und Relief (Nutzer) und das „…“-Menü; beides zieht in die Einstellungen (4.4).
Der Aufzeichnen-Knopf zieht ins Blatt (4.2).

Bei laufender Aufzeichnung liegt direkt über dem Blatt eine Reihe aus drei großen Knöpfen:
**Foto · Sprachnotiz · Text**, Sprachnotiz in der Mitte und in Akzent. Sie ist in der
unteren und in der halben Stufe sichtbar, bewegt sich mit dem Blatt und bleibt
handschuhtauglich groß (mindestens die heutige Größe). Die Bedienung der Sprachnotiz bleibt
(halten oder tippen/tippen). Ohne Aufzeichnung steht an derselben Stelle rechts nur der
runde Kamera-Knopf.

Ist das Blatt ganz hochgezogen oder die Suche offen, verschwinden beide Reihen (Nutzer).

### 4.2 Das Blatt

Drei Stufen wie heute (`PlanSheet.detents`).

**Unten:** eine Zeile. Mit Aufzeichnung: Art · Dauer, darunter Strecke · Aufstieg · Tempo.
Sonst die Summen der Route oder der heutige Hinweistext. Daneben die Bedienung von heute
(Profil, Führen, Rückgängig, Leeren) und, wenn nichts aufgezeichnet wird, „Aufzeichnen“.
Wird es zu eng, wandern Rückgängig/Leeren in die halbe Stufe; der Bauende entscheidet am
Gerät.

**Halb:**

- Läuft eine Aufzeichnung oder eine Führung: **Unterwegs** – sechs Kacheln in drei Spalten,
  darunter Pause/Weiter und Beenden (bei Aufzeichnung), der Rast-Hinweis wie heute.
- Gibt es zugleich eine Route: ein Umschalter „Unterwegs | Route“; „Route“ zeigt das
  Heutige (Profil-Optionen, Höhenprofil, Legende, Zahlen, Etappen, Speichern).
- Weder Aufzeichnung noch Führung: nur „Route“, ohne Umschalter.
- Ein gewählter Track oder Abschnitt zeigt wie heute seine Details.

**Ganz oben:** vier Reiter – **Routen**, **Touren**, **Karten**, **Einstellungen**. Routen
und Touren sind die heutigen Listen nach 1.5 (aufklappen: Laden/Ansehen, Teilen bzw. An Base
senden, Löschen); „Route von Base oder Server holen“ am Ende der Routen. Karten ist der
heutige Regionen-Schirm ohne Verbindungen: „Auf dem iPhone“ (Liste nach 1.5: Aktualisieren,
Ausblenden, Löschen) und „Karte laden“ mit dem Angebot von Base und Server. Fehlt die
Verbindung, steht dort ein Satz mit Verweis auf „Einstellungen → Verbindungen“. Das eigene
Regionen-Blatt entfällt. Der Reiter heißt „Touren“ statt „Tracks“, wie in Base.
Festlegung (Claude).

Die Aktivitätswahl und „Drosseln bei Rast“ aus der heutigen Aufzeichnungsleiste: Aktivität
beim Start wählen wie heute und in der halben Stufe über den Kacheln antippbar; Drosseln
zieht in die Einstellungen (Aufzeichnung). Die Start- und Ende-Karten der Aufzeichnung
(Starten/Abbrechen, Speichern/Verwerfen) bleiben, im neuen Aussehen.

### 4.3 Unterwegs-Daten

Zur Wahl: Tempo, Ø Tempo, Höhe, Aufstieg, Abstieg, Strecke, Zeit, Zeit in Bewegung, Noch bis
Ziel, Ankunft etwa, Uhrzeit. Voreinstellung: Tempo, Höhe, Aufstieg, Ø Tempo, Strecke, Noch
bis Ziel.

- Mit Aufzeichnung zählen Strecke, Zeiten, Auf- und Abstieg und Ø Tempo seit ihrem Beginn.
- Führung ohne Aufzeichnung (Nutzer): dieselben Kacheln; die Zähler laufen seit Beginn der
  Führung und werden nicht gespeichert.
- „Noch bis Ziel“ und „Ankunft etwa“ gibt es nur mit Führung; ohne zeigen sie „–“.
- Ein Wert, den es gerade nicht gibt, zeigt „–“, die Kachel bleibt an ihrem Platz.

Anpassen (Nutzer: wäre das i-Tüpfelchen): „Einstellungen → Unterwegs-Daten“ und ein kleiner
Verweis „Anpassen“ unter den Kacheln öffnen eine Liste – bis zu sechs anhaken, ziehen zum
Sortieren. Eine Auswahl für alle Aktivitäten. Festlegung (Claude): eine Auswahl, sechs
Plätze.

Wo ein Wert heute im Kern fehlt (etwa Zeit in Bewegung oder Abstieg während der
Aufzeichnung), wird er im gemeinsamen Rust-Kern ergänzt, nicht in Swift, damit Android ihn
erbt.

### 4.4 Einstellungen

Übersicht nach 1.3:

| Gruppe | Zeile | Inhalt |
|---|---|---|
| – | Konto | heutige `AccountView` |
| – | Verbindungen | 1.3; heutige Adress- und Kopplungsteile aus `RegionsScreen`, `PairingSection` |
| Diese App | Kartendarstellung | Sommer/Winter, Hell/Dunkel, Hangneigung (bei Winter), Relief (bei Dunkel) |
| Diese App | Navigation | Signalton bei Abweichung, Abbiegehinweise als Mitteilung, ansagen |
| Diese App | Aufzeichnung | Rast nach, Rastumkreis, Drosseln bei Rast, Fotos auch in der Mediathek sichern |
| Diese App | Unterwegs-Daten | 4.3 |
| – | Über ZeroGrid | Version, Lizenzen/Kartendaten (was es heute gibt) |

Hell/Dunkel bleibt eine Wahl von Hand wie heute.

### 4.5 Blickrichtung

Am Standortpunkt zeigt ein Kegel, wohin das iPhone zeigt (Kompass), wie in Apple- oder
Google-Karten (Nutzer). Ohne verlässlichen Kompasswert kein Kegel. Der Kompass läuft nur,
solange die Karte sichtbar ist. In der Führung bleibt die heutige Kartenausrichtung.
Sky bekommt denselben Kegel aus dem Kurs über Grund (2.2).

### 4.6 Kamera

Die Kamera bleibt nach einem Foto offen, bis man sie schließt; jedes Foto wird sofort
übernommen (früherer Wunsch des Nutzers). Dafür wird die Systemkamera mit „Use Photo /
Retake“ durch eine eigene Aufnahmeansicht ersetzt; damit entfallen die englischen Texte.
Festlegung (Claude): beides in diesem Meilenstein.

## Prüfen

- Jede App: die vorhandenen Tests laufen weiter; UI-Tests und Selbsttests werden auf die
  neuen Orte umgestellt (Kennungen der Bedienelemente bleiben, wo das Element bleibt).
  Selbsttests in Base treiben echte Mausereignisse.
- Grundlage: Test, dass die erzeugten Wertedateien zur Quelle passen; Test für den Scan
  eines Kopplungscodes (setzt Adresse und koppelt) und einer reinen Adresse (setzt nur die
  Adresse) in Trail und Sky; Update von einem Stand mit bestehender Kopplung verliert
  nichts.
- Je Meilenstein eine Liste „heute → neu“ aller Bedienelemente der App im Plan, abgehakt.
- Der Nutzer prüft jede App am Gerät (Mac/iPhone), Sky nach Möglichkeit im Flug.

## Dem Bauenden überlassen

- Genaue Werte (Größen, Abstände, helle Farben) innerhalb der Rollen aus 1.1.
- Wie Base und Sky die gemeinsame CSS-Datei einbinden.
- Unterseiten oder Abschnitte in Base „Karten“.
- Wie die Unterseiten in Sky umgesetzt sind (eine HTML-Seite mit ein- und ausgeblendeten
  Abschnitten genügt).
- Aufteilung der unteren Blattstufe in Trail, wenn es eng wird.
- Animationen: sparsam, nichts in der Flugansicht.

## Beim Planen von Meilenstein 1 ergänzt

Beim Planen und Bauen der Grundlage entschieden (Claude), zum Gegenlesen:

1. **Der Code setzt die Adresse erst nach bestätigter Kopplung.** Ein abgelaufener oder
   abgelehnter Code ändert nichts. Kann die Adresse danach nicht gespeichert werden, bleibt die
   Kopplung trotzdem bestehen.
2. **Eine gescannte reine Adresse zählt nur mit `http://` oder `https://`.** Getippt genügt
   weiter `192.0.2.20:8765`.
3. **Base, Zeile „Konto“ ohne Anmeldung** führt zu „Verbindungen“, weil dort die Anmeldung am
   Server steht. Der Zustand am Server heißt „● verbunden · … frei“ (vorher „✓ …“) und ohne
   Adresse „○ nicht verbunden“. „Gerät verbinden“ ist auch bei ausgeschalteter Freigabe da und
   schaltet sie ein.
4. **Sky:** „QR-Code in Base scannen“ bleibt auch gekoppelt sichtbar (ein neuer Scan koppelt neu)
   und ist wie „Verbindung aufheben“ gesperrt, solange Sky läuft oder sendet. „Konto“ zeigt die
   Anmeldung auch für eine gescannte Einladung, wenn noch kein Server eingetragen ist; antwortet
   der Server nicht, steht dort „Server nicht erreichbar.“.
5. **Trail:** Die Einstellungen sind ein eigener Schirm über „…“ → „Einstellungen“ und über das
   Zahnrad in „Regionen“. „Regionen“ zeigt keine Adressen mehr, nur „Verbindungen öffnen“.
   Antwortet Base gerade nicht (unterwegs der Normalfall), steht in der Karte „○ gerade nicht
   erreichbar“ in gedämpfter Farbe, nicht in Rot. „An Base senden“ ohne Kopplung öffnet
   „Verbindungen“ statt direkt die Kamera.
6. **Selbsttests von Base** geben auf Port 38765 frei, damit eine daneben laufende Base nicht
   stört.

## Beim Planen von Meilenstein 2 ergänzt

Beim Planen und Bauen von Sky entschieden (Claude), zum Gegenlesen:

1. **Assistenzzeile:** 56 px hoch, eine Zeile. Rangfolge: fehlende Berechtigung („Einstellungen“)
   → unterbrochene Aufzeichnung („OK“) → Hinweis „Standort nur beim Verwenden“ → Landepunkt
   („Landepunkt ▲ 1,2 km“, Pfeil relativ zum Kurs) → leer. Die ausführlichen Kästen stehen nur
   noch bei gestopptem Vario unter den Kacheln; „Start“ nimmt den Hinweis auf die unterbrochene
   Aufzeichnung weg, wie bisher.
2. **Farben:** „Instrumente“ und die Karte behalten Skys kontraststarke Farben (7:1). Die
   gemeinsamen Farben gelten für „Start“, die Reiter, „Flüge“ und „Einstellungen“.
3. **„Standardwerte“ je Unterseite:** „Vario und Ton“ setzt Steigen, Sinken, Lautstärke und
   Dämpfung zurück; „Start und Landung“ hat einen eigenen Knopf für Ton erst ab Start,
   Startgeschwindigkeit und Gleitzahl-Zeitraum.
4. **Lufträume:** „Luftraumdaten“ enthält Dateien, Länder, „Lufträume aktualisieren“ und welche
   Arten die Karte zeigt; „Luftraumwarnung“ enthält, welche Arten warnen, und die Abstände. Die
   Zeile „Luftraumdaten“ zeigt „2 Dateien · 412 Lufträume“ (ein Datum kennt Sky nicht).
5. **Listen:** Ein Flug zeigt eine Marke: gekoppelt den Stand bei Base, sonst das Zeichen des
   Abgleichs; das andere steht in der aufgeklappten Zeile, ebenso der Grund für „– nicht
   abgeglichen“ (kein Tipp auf die Marke mehr). Eine installierte, aktuelle Region zeigt keine
   Marke. „Auf Karte“ heißt „Ansehen“.
6. **Seite „Flüge“:** gekoppelt „Neue an Base senden (n)“, mit Konto „Server: <Stand>“, ohne
   beides ein Satz mit „Verbindungen öffnen“. Den Knopf „Mit Base koppeln“ gibt es nicht mehr.
7. **Standortpunkt:** runder Punkt mit Kegel (60°) statt des Pfeils; ohne Kurs kein Kegel.
8. **Meldungen** stehen auf der Unterseite ihres Reglers (`#maps-message`, `#takeoff-message`).
9. **Tests:** rechenbare Teile in `ui/logic.js` mit `node --test` (in der CI), alles andere im
   Desktop-Selbsttest.
10. **Verschoben:** Symbole in den Einstellungszeilen von Sky kommen mit dem gemeinsamen
    Symbolsatz in Meilenstein 3.

## Beim Planen von Meilenstein 3 ergänzt

Beim Planen und Bauen von Base entschieden (Claude), zum Gegenlesen:

1. **Base startet immer mit „Touren“** und merkt sich den zuletzt offenen Bereich nicht mehr.
2. **„Karten“ und „Einstellungen“ sind Übersichten mit Unterseiten.** Der Katalog (Adresse oder
   Ordner, aus dem Regionen geladen werden) steht eingeklappt am Ende von „Meine Karten“.
3. **Tour-Ansicht ersetzt die Liste** in der Seitenleiste; „‹“ führt zurück. Die acht Werte von
   bisher stehen eingeklappt unter „Alle Werte“. Das Häkchen „Auf der Karte zeigen“ bleibt in der
   Liste. Liste und offene Tour liegen direkt auf der Seitenleiste (ohne eigene Kachel), damit
   Zeilen, Kacheln und Reiter sich abheben.
4. **Kein Knopf „Farbe“.** Es gibt keine Farbwahl je Tour (Entscheidung vom 29.11.: die gewählte
   Tour violett, angehakte feste andere Farben); eine Farbwahl wäre eine neue Funktion.
5. **Fotos:** Der Reiter „Fotos (n)“ ist ein Raster derselben Kacheln wie im Filmstreifen, je
   mindestens 86 px breit (drei Spalten bei 340 px, mehr bei breiterer Seitenleiste); die letzte
   Kachel ist „+ Foto hinzufügen“. Ein Klick öffnet dasselbe Fotofenster über der Karte. Der
   Filmstreifen über der Karte bleibt vorerst zusätzlich; ob er weg kann, entscheidet der Nutzer
   am fertigen Stand.
6. **Die zwei Codes:** Die Knöpfe heißen weiter „Gerät verbinden“ und „Gerät hinzufügen“, mit je
   einem halben Satz darunter („im Heimnetz, ohne Server“ / „am Konto, über den Server“); jeder
   Dialog sagt im ersten Satz, wofür der Code ist, und nennt am Ende den anderen.
7. **Listen:** Regionen und Routen nach „erst auswählen, dann handeln“; eine Route lädt nicht mehr
   beim ersten Klick, sondern über „Laden“ oder Doppelklick. „Löschen“ einer Region fragt nach;
   „Löschen“ einer Route fragt nur mit Konto nach (dort gilt es für alle Geräte). „⋯“ steht oben
   rechts in der Aktionsleiste neben dem Namen, damit es bei zwei langen Aktionen nicht in eine
   zweite Zeile rutscht.
8. **„Person“ in der Tour-Ansicht** ist bei Flügen der Pilot, sonst der Name des angemeldeten
   Kontos; ohne Konto entfällt sie.
9. **Kacheln eines Flugs:** Flugzeit, Höchster Punkt, Höhenunterschied, Strecke.
10. **Symbole:** ein gemeinsamer Satz in `design/icons.json` für Base und Sky; aufs iPhone kommen
    sie mit dem nächsten Sky-Build am Mac.
11. **Rückfragen** zu empfangenen Touren und zu Flügen stehen über der Liste und über einer
    offenen Tour, damit sie sichtbar bleiben, solange eine Tour offen ist.
12. **Der Griff der Seitenleiste** liegt ganz auf der Seite der Karte neben der Kante (nicht halb
    darüber), damit er die Bildlaufleiste der Seitenleiste nicht verdeckt.
13. **Eine Hauptaktion je Ansicht:** In „Planen“ hat den Akzent, was oben in dieser Reihe offen
    ist: die Auswahl bei „Route hierher“, dann „Route“ der offenen Trefferkarte, dann „Laden“ der
    gewählten Route in der Leiste, sonst „Wegpunkte setzen“; alles darunter ist so lange ein
    normaler Knopf, und nichts wird dafür geschlossen oder abgewählt. Ebenso gibt
    „Importieren …“ ihn an „Speichern“ ab, solange das Formular „+ Flug“ offen ist. Eine offene
    Tour und das Flugbuch haben keine Hauptaktion.
14. **Leiste:** Bei 64 px Breite passt „Einstellungen“ nicht unter das Symbol; dort steht „Einstell.“.
15. **Lufträume:** Die Zeile in „Karten“ zeigt „Stand {Datum}“ ohne Uhrzeit.
16. **Tests:** rechenbare Teile in `apps/base/ui/src/ui-logic.ts` mit `node --test` (in der CI),
    alles andere in den Selbsttests mit echten Mausereignissen. Base wird auf Linux gebaut und
    vom Nutzer hier geprüft (Prüfliste `docs/superpowers/plans/2026-12-08-pruefliste-ui-base.md`).

## Festlegungen (Claude)

1. Reihenfolge Grundlage → Sky → Base → Trail.
2. Eine Wertequelle `design/tokens.json` mit erzeugten Dateien.
3. iPhone dunkel bleibt reines Schwarz; Tannengrün als Fläche nur in Base. Base bleibt nur
   dunkel.
4. Ein Kopplungscode setzt auch die Adresse; „Verbindung aufheben“ lässt die Adresse stehen.
5. Assistenzzeile in Sky: Rangfolge und Inhalt bis zum Thermikassistenten.
6. Richtungskegel auch in Sky, aus dem Kurs über Grund.
7. Seitenleiste Base: 280 px bis halbe Fensterbreite, Doppelklick stellt zurück.
8. „Erweitert“ für die Werkzeuge in Base.
9. Trail: Reiter „Touren“ statt „Tracks“; „Aktiv“ wird „Ausblenden“.
10. Unterwegs-Daten: sechs Plätze, eine Auswahl für alle Aktivitäten; Zähler bei Führung
    ohne Aufzeichnung laufen seit Beginn der Führung.
11. Kamera bleibt offen, eigene Aufnahmeansicht statt Textkorrektur.
