# Algorithmen

Wie die Zahlen der App entstehen. Alles hier liegt im Rust-Kern (`crates/`), die Oberfläche
zeigt nur an. Herleitung, Alternativen und der Abgleich mit Komoot stehen in
[PLAN.md](../PLAN.md), Abschnitt 6.

## 1. Track-Statistik (`core-track`)

Reine Funktion `compute_stats(Track, StatsParams) → TrackStats`; dieselbe Funktion rechnet
während der Aufzeichnung, beim Import und in `track-cli`. Parameter je Aktivität (Longboard
rechnet mit den Werten von Rad):

| Parameter | Rad | MTB | Wandern | Skitour |
|---|---|---|---|---|
| Bewegungsschwelle `v_move` | 3,0 km/h | 2,0 km/h | 1,0 km/h | 0,8 km/h |
| `stop_delay_s` | 5 s | 5 s | 10 s | 10 s |
| `move_window_s` | 5 s | 5 s | 15 s | 15 s |
| `max_plausible_speed` | 110 km/h | 90 km/h | 25 km/h | 110 km/h |
| `ele_smooth_m` | 60 m | 40 m | 30 m | 30 m |
| `ele_threshold_m` | 3 m | 3 m | 3 m | 3 m |
| Ortungsintervall | 1 s | 1 s | 3 s | 3 s |

Zum Ausprobieren: `track-cli stats tour.gpx --set ele_threshold_m=5`.

### Filter (je Segment, in dieser Reihenfolge)

1. Ungültige Punkte fallen weg: Zeit nicht streng steigend, exakte Duplikate.
2. Punkte mit gemeldeter Genauigkeit schlechter als 50 m fallen weg.
3. **Sprungfilter:** Ein Punkt ist verdächtig, wenn die Geschwindigkeit vom letzten
   akzeptierten Punkt `max_plausible_speed` oder die Beschleunigung 6 m/s² übersteigt. Er
   bleibt trotzdem, wenn nur die Zeit nicht stimmt – die Durchschnittsgeschwindigkeit über
   das Fenster ist plausibel und der Punkt ist kein Zacken (hin und gleich zurück). Nach
   5 Verwerfungen in Folge gilt der nächste Punkt als neuer Anker; über ihn hinweg zählt
   keine Distanz.
4. **Stillstand:** Punkte näher als 3 m am letzten akzeptierten Punkt zählen nicht zur
   Distanz.

### Distanz, Geschwindigkeit, Zeit

- **Distanz:** Summe der Großkreisabstände (Haversine, Erdradius 6 371 008,8 m), ohne Höhe.
- **Geschwindigkeit je Punkt** über ein Zeitfenster. Meldet der Empfänger durchgehend
  Dopplergeschwindigkeit, gilt deren Median. Sonst: Nettoverschiebung über das Fenster für
  die Bewegungserkennung, zeitgewichteter Median der Einzelgeschwindigkeiten für die
  Höchstgeschwindigkeit (Fenster 10 s) – einzelne falsche Zeitstempel heben ihn nicht an.
- **Gesamtzeit:** je Segment letzter minus erster Zeitstempel; eine Pause beginnt ein neues
  Segment und zählt nicht. Bei Abschnitten (unten, 6b) zählt auch die Zeit vom letzten Fix eines
  Abschnitts zum ersten des nächsten, wenn dieser ihn fortsetzt (Sportwechsel, GPS-Lücke, Rast,
  Rastende), nicht nach Pause/Weiter oder Fortsetzen nach Absturz: Die Tour läuft vom ersten
  zum letzten Fix ohne die Pausen.
- **Zeit in Bewegung:** Intervalle mit Geschwindigkeit ≥ `v_move`. Ein Abfall, der kürzer als
  `stop_delay_s` dauert, zählt als Bewegung, ein längerer ganz als Stillstand.
- **Lücken** über 30 s (Tunnel, kein Empfang): Die Strecke zählt; als Bewegungszeit die Zeit,
  die das Durchschnittstempo des übrigen Tracks dafür braucht, höchstens die Lücke selbst.

### Höhenmeter

1. Höhen über die **Wegstrecke** glätten (gleitender Mittelwert, `ele_smooth_m`) – unabhängig
   vom Aufzeichnungsintervall.
2. **Hysterese:** Im Anstieg zählt jeder neue Höchstwert sofort. Ein Richtungswechsel gilt
   erst, wenn die Höhe um `ele_threshold_m` vom letzten Extremwert abweicht. Gipfel und
   Senken gehen ganz ein, Rauschen unter der Schwelle gar nicht.
3. Niedrigster und höchster Punkt stammen aus den geglätteten Werten.

`core_track::elevation_gain` stellt Schritt 1 und 2 auch für beliebige Höhenprofile bereit
(geplante Routen).

## 2. Höhen aus dem Geländemodell (`core-maps`)

- Höhenkacheln sind Terrarium-kodiert: `h = R·256 + G + B/256 − 32768` Meter.
- `RegionStore::elevation(lat, lon)` nimmt die feinste Zoomstufe, die an der Stelle eine
  Kachel hat, und interpoliert **bilinear** zwischen den vier nächsten Pixelmitten.
  Dekodierte Kacheln bleiben in einem kleinen Cache.
- `elevation_profile(Linie, Schritt)` tastet eine Linie höchstens alle `Schritt` Meter ab;
  die Punkte der Linie selbst bleiben erhalten.

### Höhenkorrektur für Tracks (`core-app`, seit M6)

GPS-Höhen rauschen und driften. Öffnet man einen Track, rechnet die App die Statistik ein
zweites Mal mit Höhen aus dem Geländemodell und zeigt sie als „Aufstieg/Abstieg (Gelände)“
neben den Werten des Empfängers. Dieselbe Rechnung liefert die Geländewerte je Abschnitt,
die die Statistik aufhebt (Abschnitt 11).

- Nur wenn das Modell für **mindestens 99 %** der Punkte eine Höhe hat; ein Gemisch beider
  Quellen würde Höhenmeter erfinden.
- Geglättet wird über die **doppelte** Wegstrecke (Rad 120 m statt 60 m), Schwelle wie sonst
  3 m. Modellhöhen rauschen nicht zeitlich, aber räumlich: Auf einer Straße quer zum Hang
  sind ein paar Meter seitlicher Versatz ein paar Meter Höhe.
- Der gespeicherte Track und der GPX-Export behalten die gemessenen Höhen.
- Grenze: Das Modell kennt Brücken, Tunnel und Galerien nicht – dort folgt es dem Gelände
  und erfindet Höhenmeter.

Abgleich an den beiden echten Radtouren (Aufstieg / Abstieg in Metern):

| | Höhen der Datei | Gelände, 1× glätten, 2 m | **Gelände, 2× glätten, 3 m** | Gelände, 3× glätten, 3 m | Komoot |
|---|---|---|---|---|---|
| Sylvensteinsee (Brücken, Straße im Steilhang) | 134 / 144 | 231 / 241 | **180 / 192** | 152 / 166 | 160 / 170 |
| Rottach-Egern → Obergries | 234 / 289 | 221 / 270 | **205 / 254** | 201 / 251 | 250 / 310 |

Die Tour am Sylvensteinsee zeigt die Grenze: Über die Seebrücken und am Steilufer liefert das
Modell deutlich mehr Höhenmeter als gefahren wurden, und das Ergebnis hängt stark von der
Glättung ab. Die zweite Tour ist stabil. Gewählt ist die Einstellung, die bei beiden
innerhalb von 20 % um Komoots Wert liegt; zwei Touren sind keine Eichung, die Werte sind
deshalb als zweite Meinung neben den GPS-Werten gedacht, nicht als deren Ersatz.

## 3. Routen (`core-routing`, `core-app`)

- **Teilstücke:** Eine Route ist eine Folge von Teilstücken zwischen je zwei Wegpunkten, jedes
  mit eigenem Profil. Jedes Teilstück ist eine eigene Anfrage an Valhalla, auf dem Graph der
  Region, die seine beiden Enden enthält. Berechnete Teilstücke (samt Höhenprofil) werden nach
  Region, Enden, Profil und Einstellungen gemerkt; eine Änderung rechnet nur die betroffenen
  neu. Ändert sich eine Region, wird alles vergessen. Ein Teilstück ohne Ergebnis zählt nicht
  mit und wird markiert; die übrigen bleiben.
- **Weg:** Profile und ihre Einstellungen:

  | Profil | Valhalla-Costing | Voreinstellung |
  |---|---|---|
  | Wandern | `pedestrian` | `max_hiking_difficulty` 3 (T1–T6 einstellbar), `use_hills` 0,8 |
  | MTB | `bicycle`, Typ `mountain` | `use_roads` 0,1, `avoid_bad_surfaces` 0, `use_hills` 0,8 |
  | Trekkingrad | `bicycle`, Typ `hybrid` | `use_roads` 0,3, `avoid_bad_surfaces` 0,4 |
  | Rennrad | `bicycle`, Typ `road` | `use_roads` 0,6, `avoid_bad_surfaces` 0,8 |
  | Longboard | `bicycle`, Typ `road`, `cycling_speed` 15 km/h (fest) | `use_hills` 0, `use_roads` 0,2, `avoid_bad_surfaces` 1 |
  | Auto | `auto` | Standard |
  | Skitour (manuell) | kein Router | gerade Linien, alle 50 m unterteilt |

- **Schlechter Belag, alle Radprofile:** `avoid_bad_surfaces` geht höchstens mit 0,99 an
  Valhalla, auch wenn der Regler auf 100 % steht. Bei genau 1 sperrt Valhalla rauen Belag ganz
  und beendet die Route ohne Fehler am letzten glatten Weg, wo nur solche Wege weiterführen
  (Bahnhof Tegernsee – Neureuth: Ende 1,7 km vor der Hütte; Trekkingrad fand gar keine Route).
- **Longboard:** fährt nur, wo Räder fahren dürfen (keine Gehwege, keine Fußgängerzonen), und
  ist eine grobe Orientierung. Der Typ `road` schließt den schlechtesten Belag ganz aus,
  `avoid_bad_surfaces` nimmt für Kieswege Umwege in Kauf (gemessen 0,3–0,4 km auf Routen von
  4–10 km). Der Regler für Steigungen wirkt bei Valhalla nur schwach: Zwischen 0 und 1 ändert
  sich die Route selten und um wenige Höhenmeter. Das Tempo ist fest, weil das der Radtypen
  (16–25 km/h) nicht passt; gemessen ergeben sich 13,5–14,4 km/h. Messung und Gründe:
  `docs/superpowers/specs/2026-12-10-longboard-design.md`.
- **MTB-Schwierigkeit:** Beim Bau des Graphs werden Wege mit `mtb:scale` über der Grenze
  (Standard 2) für Fahrräder gesperrt (`scripts/build-valhalla-tiles.sh --max-mtb-scale`).
  Valhalla speichert keine MTB-Schwierigkeit je Kante, eine Grenze pro Route gibt es deshalb
  nicht.
- **Höhenprofil:** Die Linie der Route wird alle 25 m im Geländemodell abgetastet – nicht mit
  Valhallas Höhen, damit Routen und Tracks dieselbe Quelle haben. Auf- und Abstieg nach dem
  Verfahren aus Abschnitt 1 (50 m glätten, 3 m Schwelle), je Teilstück; Etappe und Route
  sind die Summen. Fehlen Höhen auf einem Teilstück, hat es – und damit Etappe und Route –
  keine Höhenmeter. Ein Teilstück ohne Länge (beide Enden auf derselben Stelle) hat 0 m.
  An die Oberfläche geht das Profil auf etwa 2 000 Punkte ausgedünnt (Ende jedes Teilstücks
  bleibt erhalten); Speichern und GPX nutzen das volle Profil.
- **Zeit:** je Teilstück; Etappe und Route sind Summen. Zu Fuß (Wandern, Skitour) die
  DIN-Zeit, sobald Höhen bekannt sind, sonst Valhallas Zeit. Die DIN-Formel ist nicht
  additiv; je Teilstück gerechnet und summiert ist eine bewusste Näherung. **DIN 33466**:
  Zeit für die Strecke (4 km/h) und Zeit für die Höhe (300 Hm/h auf, 500 Hm/h ab) getrennt
  rechnen; die größere zählt ganz, die kleinere halb. Valhallas Gehzeit ist im Gebirge
  deutlich zu kurz (Lenggries → Brauneck: 2:05 h gegen 3:33 h).

## 4. Hangneigung (`tools/slope-tiles`)

- Je Kachel wird das Höhenraster mit 1 Pixel Rand aus den Nachbarkacheln geladen (keine
  Kanten an Kachelgrenzen).
- Gradient nach **Horn** (3×3). Die Pixelgröße hängt in Web-Mercator von der Breite ab und
  wird je Zeile berechnet: `156543,03 · cos(φ) / 2^z · 256 / Kachelgröße` Meter.
- Neigung `atan(√((dz/dx)² + (dz/dy)²))`, eingeteilt in 30–35° (gelb), 35–40° (orange),
  40–45° (rot), über 45° (violett); darunter durchsichtig.
- Gerechnet wird auf **einer** Zoomstufe (13, etwa 6,5 m je Pixel bei 47° N). Gröbere Stufen
  entstehen durch Mitteln, feinere durch Vergrößern in der Karte. Feiner zu rechnen ergäbe
  ein verrauschtes Bild, gröber verschluckt kurze Steilstufen – Neigung hängt vom Maßstab ab.
- Ausgabe als PNG mit Farbpalette; Kacheln ohne Gelände über 30° werden nicht gespeichert.

Die Hangneigung ist eine Planungshilfe. Sie ersetzt weder den Lawinenlagebericht noch die
Beurteilung im Gelände.

## 5. Aufzeichnung (`core-track`, `core-app`, `core-storage`)

- Zustandsautomat: Aufzeichnung ↔ Pause → Stopp; jede Fortsetzung beginnt ein neues Segment.
- Ein Fix wird übernommen, wenn seit dem letzten mindestens 80 % des Ortungsintervalls der
  Aktivität vergangen sind, und **sofort** in SQLite geschrieben (WAL). Nach einem Absturz
  fehlt höchstens der letzte Punkt; die App bietet „Fortsetzen“ oder „Abschließen“ an. Wer
  stattdessen neu startet, schließt die alte Aufzeichnung als eigenen Track ab.
- Die Oberfläche bekommt höchstens alle 250 ms einen Stand mit den neuen Linienpunkten;
  beginnt oder endet eine Rast, sofort (die App drosselt danach das GPS).
- **Abschnitte:** Jedes Segment ist ein Abschnitt mit eigener Sportart und dem Grund seines
  Beginns (Start, Sportwechsel, Weiter, GPS-Lücke, Rast, Rastende, Fortsetzen). Ein Sportwechsel
  während der Aufnahme beginnt mit dem nächsten Fix einen neuen Abschnitt, der im Intervall der
  neuen Sportart aufzeichnet. Rast, Pause und Lücke behalten die Sportart. `tracks.activity` ist
  die Sportart des ersten Abschnitts.
- **Statistik je Abschnitt:** Jeder Abschnitt wird mit den Parametern seiner Sportart gerechnet
  (`compute_section_stats`), die Tour ist die Summe (Höchstgeschwindigkeit und Höhen: Maximum
  bzw. Minimum). Eine Rast zählt nur zur Gesamtzeit, nicht zu Bewegungszeit, Strecke oder
  Höhenmetern. Der Abschnitt nach einer Rast bekommt zusätzlich die Gerade vom ersten Fix der
  Rast (dem Erkennungsfix am Rastplatz) zu seinem ersten Fix als Strecke: Während der Rast sind
  die Fixe grob oder selten, die letzten schon auf dem Weg, so ginge dieses Stück verloren.
  Mit Geländehöhen gilt dasselbe je Abschnitt.
- **Rasterkennung** (`RestDetector`, im Kern standardmäßig aus, Trail schaltet sie ein):
  Voreinstellung 5 min innerhalb von 50 m. Vor der Rast zählen nur brauchbare Fixe: gemeldete
  Genauigkeit ≤ Radius oder unbekannt. Der erste brauchbare Fix nach einem Zurücksetzen ist der
  Rastpunkt; ein brauchbarer Fix weiter als der Radius davon wird der neue Rastpunkt. Die Rast
  beginnt mit dem ersten brauchbaren Fix im Radius mindestens 5 min nach dem Rastpunkt, in einem
  eigenen Abschnitt; die Fixe davor bleiben, wo sie sind. Während der Rast zählt jeder Fix, mit
  seiner Genauigkeit als Spielraum: „weg“ ist ein Fix weiter als Radius + Genauigkeit (0, wenn
  unbekannt). Zwei Weg-Fixe nacheinander beenden die Rast (Abschnitt Rastende ab dem zweiten);
  ein Fix im Spielraum dazwischen setzt die Zählung zurück, ein einzelner Sprung beendet nichts.
  Pause, Sportwechsel und Weiter setzen die Erkennung zurück. Wird die Erkennung während einer
  Rast geändert oder ausgeschaltet, endet die Rast: Der nächste Fix beginnt einen Abschnitt
  Rastende. Während einer Rast bricht eine
  Funkstille über 120 s keine GPS-Lücke: Das gedrosselte GPS meldet im Stand oft minutenlang
  nichts.

## 6. Regionspakete (`core-maps`)

- Download dateiweise mit Fortsetzen (HTTP-Range), SHA-256-Prüfung jeder Datei, dann
  atomares Umbenennen des Verzeichnisses – eine Region ist ganz da oder gar nicht.
- Kacheln liest ein eigener PMTiles-v3-Leser; die Karte holt sie über das Schema `tiles://`
  direkt aus dem Rust-Kern.

## 6b. Aufzeichnung in Trail (`core-app`, `Inner::record`)

- **Ohne Sportart:** Trail startet jede Aufnahme als `other` („Keine Angabe“); die Sportart kommt
  beim Speichern (`set_track_activity`, setzt alle Abschnitte außer Rasten), danach wird die
  Statistik mit deren Werten neu gerechnet. Einzelne Abschnitte ändert `set_section_activity`.
  `other` speichert einen Punkt je Sekunde wie Rad und MTB, denn es kann alles sein. Die
  Statistik nimmt ab 1 km/h Bewegung an und hält bis 110 km/h für plausibel.
- **GPS-Lücke:** Liegt ein Fix mehr als 120 s hinter dem letzten gespeicherten, beginnt ein neues
  Teilstück (Grund „Lücke“, außer während einer Rast). Die Lücke zählt weder als Strecke noch als
  Bewegungszeit, wohl aber zur Gesamtzeit; ein Tunnel fehlt dadurch
  in der Strecke, dafür zählt keine Autofahrt mit ausgeschaltetem GPS. Importierte Tracks mit
  langen Pausen ohne Punkte werden beim Abspielen genauso geteilt.
- **Fotos und Notizen** (`core-app`, Modul `media`): Ein Medium unterwegs bekommt die Zeit des
  Aufrufs, den Ort des letzten Fixes und den **letzten gespeicherten Abschnitt mit einem Punkt**:
  den laufenden, während einer Rast den Rast-Abschnitt, während einer Pause den vorigen, nach
  einem Sportwechsel bis zum nächsten Fix noch den vorigen, nach dem Fortsetzen einer
  abgebrochenen Aufnahme den letzten gespeicherten; vor dem ersten Punkt die ganze Tour. So
  entsteht nie ein leerer Abschnitt nur für ein Foto. Gespeichert wird die UUID des Segments,
  nicht seine Position; der Index für die Anzeige folgt aus der Reihenfolge der Segmente.
  Nachträglich eingefügte Bilder und Notizen ohne Zeit bekommen den ersten Zeitpunkt ihres
  Abschnitts (bei der ganzen Tour den des Tracks). Eine Aufnahme ohne Punkt, aber mit Medien,
  wird beim Beenden behalten statt verworfen.

## 7. Live-Routing (`core-app`, Modul `guide`)

Der Guide folgt der geplanten Route Fix für Fix: Fortschritt entlang der Linie, Abweichung,
Weg zurück, Rest. Er selbst ändert die Route nie; das tut Trail (siehe „Umplanen“). Alle Werte (`GuideParams`) sind erste Werte, die mit
echten Tracks nachgestellt werden.

- **Fixes:** Genauigkeit über 50 m wird ignoriert. Abweichung: mehr als 40 m von der Linie, bei
  mindestens 3 Fixes in Folge und mindestens 10 s. Zurück auf der Route ist man unter 20 m.
  Angekommen: Fortschritt am Ende und höchstens 30 m von der Linie (Ziel in 30 m).
- **Suchfenster:** Der Fortschritt wird nur in einem Stück der Linie gesucht, damit Schleifen und
  nahe Parallelwege nicht springen: 200 m zurück, mindestens 500 m voraus. Nach einer Pause
  zwischen Fixes wächst es nach vorn um 20 m/s × 3 × Zeit seit dem letzten Fix, abseits der
  Route um dasselbe seit dem Verlassen. Bei Streckenabschnitten ohne Routing (Luftlinie, fehlend)
  reicht es bis hinter deren Ende.
- **Gleichstand:** Liegen zwei Stellen innerhalb von 1 m gleich nah (hin und zurück auf demselben
  Weg), gilt die, die dem bisherigen Fortschritt am nächsten liegt.
- **Gerade und fehlende Abschnitte** gelten nie als Abweichung: dort gibt es keinen Weg, dem man
  folgen könnte.
- **Weg zurück:** Bei einer Abweichung fragt der Kern das Routing nach einem Weg vom Fix zum
  Zielpunkt. Zielpunkt ist der nächste Wegpunkt voraus. Solange man noch nie auf der Route war,
  ist es der Wegpunkt, an dem der Guide platziert wurde: aus der Ferne also der Start; bei „Ab
  hier führen“ (`guide_from_waypoint`) genau dieser Wegpunkt. Das Profil ist das des Abschnitts
  am Fortschritt, sonst das des letzten gerouteten davor, sonst des ersten danach; nie eine
  Luftlinie. Die Fahrtrichtung (Kurs) wird nur ab 1,5 m/s übergeben, darunter ist sie zu
  verrauscht. Schlägt es fehl (`no_way_back`), wird nach 60 s oder 200 m Bewegung neu versucht.
- **Umplanen (Trail, nach dem Test draußen vom Nutzer gewünscht):** Ist ein Weg zurück gefunden,
  ersetzt Trail die Route ohne Rückfrage: von der Position (Anfang des Wegs zurück) zum Zielpunkt
  des Wegs zurück und von dort wie bisher. Der gefahrene Teil und die erreichten Wegpunkte
  verschwinden; wer ihn sehen will, zeichnet auf. Das neue erste Teilstück behält das Profil des
  ersetzten, die übrigen kommen aus dem Zwischenspeicher. Einmal je Abweichung. Die Führung wird
  auf der neuen Route neu angesetzt und läuft weiter. Die Route gilt danach nicht mehr als die
  gespeicherte (`detach_planned_route`): „Speichern“ legt eine neue an, die gespeicherte bleibt.
  Ohne Weg zurück bleibt die Route, und die Leiste sagt „Kein Weg zurück gefunden“.
- **Abseits des Wegenetzes (nach dem Test draußen vom Nutzer gewünscht):** Umgeplant wird nur auf
  dem Wegenetz, still und ohne Hinweis; danach gelten die Abbiegehinweise der neuen Route. Ob der
  Nutzer auf dem Netz ist, zeigt der Weg zurück: Das Routing beginnt ihn auf dem nächsten Weg, der
  für das Profil taugt. Liegt sein Anfang mehr als 25 m (`on_network_m`) vom Fix entfernt (GPS-
  Fehler und Wegbreite) oder gibt es keinen Weg zurück, ist der Nutzer abseits des Netzes, etwa
  weglos im Wald. Dann bleibt die Route, und `off_network_seq` wächst einmal; weitere Wege zurück
  während desselben Ausflugs zählen nicht neu. Kommt der Nutzer dem Weg zurück auf 10 m nahe
  (`back_on_network_m`, kleiner als 25 m, damit GPS-Rauschen nicht hin und her schaltet), ist er
  wieder auf dem Netz, und Trail plant von seiner Position aus um (nicht vom Anfang des Wegs
  zurück, an dem er inzwischen vorbei sein kann). Zurück auf der Route endet der Zustand.
  Solange er gilt, nennt der Kern Luftlinie und Richtung zum nächsten Punkt der Route ab 200 m vor
  dem Fortschritt: „Die Route liegt 120 m bei 150°“, die Richtung auf 10° gerundet (Norden 0°),
  die Distanz wie bei den Abbiegehinweisen.
- **Rest:** Strecke und Zeit bis zum Etappenende und zum Ziel, mit dem Rest des Wegs zurück
  eingerechnet. Die Zeit ist `None`, sobald ein Abschnitt voraus keine Zeit hat.
- **Aufzeichnung:** Führung und Aufzeichnung sind unabhängig (Entscheidung des Nutzers nach dem
  ersten Test): Keine startet oder beendet die andere. Eine neue Route setzt eine laufende
  Führung neu auf, startet aber keine.
- **Meldungen an die App:** Der Listener erfährt die Änderungen der Führung in der Reihenfolge,
  in der sie geschehen; das Ende kommt nie vor einem Status, der davor entstand. Aus
  `on_guidance` heraus darf er die Führung nicht aufrufen, auch nicht nach dem Status fragen (das
  kann sich mit einem anderen Thread verklemmen); der Status kommt mit dem Aufruf. Trail folgt nur
  diesen Meldungen, nicht den Rückgabewerten von Start und Stopp: Die Meldungen hängen auf dem
  Hauptthread hinterher, und ein Status nach dem Stopp sähe sonst wie ein neuer Start aus.
- **Hinweis in Trail:** Nur abseits des Wegenetzes (wenn `off_network_seq` wächst) eine
  Vibration, im Hintergrund dazu eine Mitteilung „Abseits der Route“ mit „Die Route liegt 120 m
  bei 150°.“ und „Weg zurück zu Wegpunkt {n}: {Distanz}.“ bzw. „Weg zurück zum Ziel: {Distanz}.“
  bzw. „Kein Weg zurück gefunden.“. Bei eingeschalteter Sprache sagt Trail „Abseits der Route. Die
  Route liegt 120 m bei 150 Grad.“; die Leiste zeigt Luftlinie und Richtung laufend. Die Distanz ist die
  ganze Länge des Wegs zurück im Moment der Abweichung; die Leiste zeigt sie unverändert, bis die
  Abweichung endet. Den gefahrenen Teil der Route misst Trail wie der Kern (Haversine,
  `EARTH_RADIUS_M`).

## 7b. Abbiegehinweise (`core-routing`, `core-app`, Modul `guide`)

Der Kern entscheidet, welcher Hinweis gilt; Trail zeigt ihn nur, vibriert, schickt eine Mitteilung
oder spricht ihn, sobald `turn_seq` wächst. Die Hinweise verändern die Route nie. Alle Werte sind
erste Werte nach dem Vorbild ähnlicher Apps und werden mit abgespielten echten Tracks nachgestellt.

- **Abzweigungen von Valhalla** (`valhalla_api.rs`, Nummern von `DirectionsLeg_Maneuver_Type`,
  Valhalla 3.x): 9/16 leicht rechts/links, 10/15 rechts/links, 11/14 scharf rechts/links, 12 und 13
  wenden; rechts halten bei Rampe, Ausfahrt, „bleiben“ und Einfädeln nach rechts (18, 20, 23, 37),
  links halten entsprechend (19, 21, 24, 38); 26 Kreisverkehr mit `roundabout_exit_count` als
  Ausfahrt (ohne bekannte Ausfahrt nur „Kreisverkehr“). „Wird zu“, „geradeaus weiter“, Rampe
  geradeaus, „geradeaus bleiben“ und Einfädeln (7, 8, 17, 22, 25) gelten nur als Abzweigung, wenn
  die Linie dort um mindestens 45° abknickt: Valhalla fasst Wege mit gleichem oder ohne Namen
  zusammen und meldet sonst „geradeaus“ über echte Kreuzungen, vor allem auf Wander- und
  MTB-Wegen. Alles andere (Start, Ziel, Verlassen des Kreisverkehrs, Fähre …) wird nicht angesagt.
  Die Lage wird von Valhallas Index in die Linie ohne doppelte Punkte an den Grenzen umgerechnet.
- **Winkel und Reichweite** (`turns.rs`): Die Richtung vor und nach einem Punkt wird zwischen dem
  Punkt und dem Punkt etwa 20 m davor bzw. dahinter auf der Linie gemessen (oder dem Ende der
  Linie, wenn sie kürzer ist); so zählen Knicke einzelner Stützpunkte nicht. Unter 30° geradeaus
  (kein Hinweis), 30–60° leicht, 60–120° normal, 120–160° scharf, ab 160° wenden.
- **Nähte an Wegpunkten** (`line.rs`): Jedes Teilstück wird einzeln geroutet, Valhalla sieht an
  einem inneren Wegpunkt nur Ziel und Start. Zwischen zwei gerouteten Teilstücken bestimmt der
  Kern die Abzweigung deshalb aus dem Winkel der zusammengefügten Linie am Wegpunkt (wie oben,
  20 m, unter 30° kein Hinweis). Liegt schon eine Abzweigung von Valhalla höchstens 20 m vom
  Wegpunkt entfernt, gilt diese, und keine zweite kommt dazu: So weit reicht die Messung des
  Winkels, eine so nahe Abzweigung knickt ihn mit. An einer Naht zu oder von einem
  Teilstück `Manual` oder einem gescheiterten gibt es keinen Hinweis. Am Ende jeder Etappe vor dem
  Ziel kommt „Etappenziel erreicht“; liegt es an einer Abzweigung, steht diese davor. Das Ziel
  selbst meldet die Phase `arrived`. Teilstücke aus der Zeit vor den Abzweigungen (Format 2)
  haben keine; dann ist `has_turns` falsch und die Leiste sagt einmal „Diese Route hat keine
  Abbiegehinweise“.
- **Abstände:** Die Klasse kommt vom Profil des Teilstücks, auf dem der Fortschritt liegt;
  `Manual` hat keine Abbiegehinweise; ein Etappenziel kommt dort mit den Abständen zu Fuß. Vorankündigung und „Jetzt“ kommen beim größeren Wert aus Zeit ×
  Tempo und Untergrenze in Metern. Die Untergrenzen sorgen dafür, dass der Hinweis bei einem Halt
  (Tempo 0) trotzdem kommt; beim Wandern gelten feste Abstände, das Tempo ist dort zu klein und
  zu schwankend.

  | Klasse | Profile | Vorankündigung | Unmittelbar („Jetzt“) | Tempo ohne GPS |
  |---|---|---|---|---|
  | Zu Fuß | `Hike` | 50 m | 12 m | — |
  | Rad | `RoadBike`, `Trekking`, `Mtb`, `Longboard` | 25 s, mindestens 100 m | 6 s, mindestens 30 m | 4,5 m/s |
  | Auto | `Car` | 35 s, mindestens 400 m; ab 22 m/s (80 km/h) mindestens 1500 m | 9 s, mindestens 100 m | 14 m/s |

  Ist die Abzweigung schon näher als der Abstand für „Jetzt“ (nach dem Start oder einer
  Neuplanung), kommt gleich „Jetzt …“ ohne Vorankündigung. Jede Stufe kommt je Abzweigung
  höchstens einmal und fällt nie zurück, auch wenn GPS-Sprünge den Fortschritt vor und zurück
  werfen. Ein Etappenziel kommt nur als „Jetzt“, ohne „Jetzt“ im Text.
- **Tempo:** der Mittelwert der Fixes der letzten 5 s. Je Fix zählt das GPS-Tempo, ohne
  brauchbares (fehlend, negativ) der Fortschritt seit dem Fix davor, aber nur, wenn dieser in den
  5 s liegt: Über eine GPS-Lücke hinweg wird kein Tempo abgeleitet. Ohne jedes Tempo gilt das der
  Tabelle. Fixes mit mehr als 50 m Ungenauigkeit nimmt der Guide gar nicht an (Abschnitt 7).
- **Vorbei:** 10 m hinter einer Abzweigung gilt sie als passiert; bis dahin bleibt das Feld
  stehen, der Abstand zählt bis 0 herunter. Folgt innerhalb dieser 10 m ein Etappenziel, gilt
  die Abzweigung schon an ihrer Stelle als passiert, sobald ihr „Jetzt“ kam, damit das
  Etappenziel rechtzeitig kommt. Ebenso gilt ein Etappenziel an seiner Stelle als passiert,
  sobald es gesagt ist, damit eine Abzweigung kurz dahinter gleich danach kommt.
- **Dicht beieinander:** Liegt die nächste Abzweigung höchstens so weit hinter der ersten, wie der
  Abstand für „Jetzt“ beim aktuellen Tempo beträgt, kommen beide in einen Hinweis („Jetzt rechts,
  dann gleich links“). Die zweite bekommt dann keine eigene Vorankündigung; das Feld zeigt sie nach
  der ersten bis zu ihrem eigenen „Jetzt“. Liegt sie weniger als 10 m hinter der ersten, gilt auch
  ihr „Jetzt“ als gesagt. Ein Etappenziel kommt nicht in den Satz und wird immer für sich gesagt.
- **Nur auf der Route:** Hinweise gibt es nur in der Phase `on_route` und nur, solange der Fix
  höchstens 40 m von der Linie liegt: Von weiter weg (etwa beim Start fern der Route, bevor die
  Abweichung feststeht) ist der Fortschritt nur der nächste Punkt der Linie. Eine neue Führung
  (Start, Umplanen) sagt beim Platzieren mit dem letzten Fix noch nichts; die Apps zählen die
  Hinweise ab ihrem ersten Status neu, der erste Hinweis kommt mit dem nächsten Fix. Abseits der Route, auf dem
  Weg zurück und nach der Ankunft ist `turn` leer; der Weg zurück hat keine eigenen Hinweise. Auf
  dem Wegenetz plant Trail nach einer Abweichung gleich um (Abschnitt 7), dann gelten die Hinweise
  der neuen Route.
  Zurück auf der Route geht es bei der nächsten Abzweigung weiter, ohne schon Gesagtes zu
  wiederholen.
- **An Swift** (`core-ffi`, `TurnInfo`): `kind` ist der Serde-Name der Art (etwa `right`,
  `roundabout`, `stage_end`), `stage` `ahead` oder `now`, dazu Abstand, Abstandstext, Kurztext und
  der Satz für Mitteilung und Sprache. Texte rundet der Kern: unter 100 m auf 10 m (mindestens
  „10 m“), bis 1 km auf 50 m, ab 975 m auf 0,1 km mit Komma („1,2 km“).

## 8. Gleitzahl, Landepunkt, Wind (`flight-core`)

### Gleitzahl

Modul `glide`. Die Gleitzahl über Grund ist Strecke geteilt durch verlorene Höhe im
Gleitflug, gemessen über ein gleitendes Fenster (Einstellung 10, 20, 30 oder 60 s, Standard 20 s).

- **Puffer:** Es bleiben immer die letzten 62 s an Messpunkten, egal welches Fenster gilt;
  ein neues Fenster wirkt so sofort. Eine Lücke über 3 s zwischen zwei Punkten leert den Puffer.
- **Auswertung:** Über die Punkte im Fenster (vom neuesten aus zurück). Das Fenster muss
  mindestens `Fenster - 1 s` abdecken, sonst gibt es nichts.
- **Geradeaus:** Verschiebung `d` (Großkreis erster bis letzter Punkt) geteilt durch den
  gesamten Weg `p` (Summe der Teilstrecken) muss mindestens 0,8 sein. Kreisen liefert viel
  weniger. Es zählen Positionen, nicht der GPS-Kurs; dessen Rauschen stört nicht.
- **Tore:** Mittlere Grundgeschwindigkeit `d / Spanne` mindestens 1,4 m/s (ca. 5 km/h).
  Mittlere Sinkrate (`Höhenverlust / Spanne`) mindestens 0,1 m/s; sonst (Steigen, Nullschieber)
  gibt es nichts.
- **Ergebnis:** `Gleitzahl = d / Höhenverlust`, gedeckelt bei 40. Der Kurs ist die Peilung vom
  ersten zum letzten Punkt über Grund; er zeigt also nach hinten, wenn der Wind rückwärts
  versetzt.
- Lieber nichts anzeigen als etwas Falsches: Steigen, zu langsam, nicht geradeaus oder ein noch
  nicht volles Fenster (auch nach einer GPS-Lücke) ergeben `None`. Die Geradeaus-Prüfung allein
  erkennt Kreisen aber nicht sicher (direkt nach dem Bart, oder beim Kreisen in starkem Wind, wo
  die Spur sich kaum einrollt); das übernimmt die Engine (siehe Anzeige-Sperren).

### Landepunkt

Modul `landing`. Wo die aktuelle Gleitlinie das Gelände trifft, entlang des Kurses über Grund.

- **Schritte:** Alle 50 m (`LANDING_STEP_M`) entlang des Kurses (`geo::destination`), höchstens
  50 km weit (`LANDING_MAX_RANGE_M`). Die Höhe der Gleitlinie ist `Höhe - Strecke / Gleitzahl`;
  Höhe und Gelände sind beide über Meer (GPS-Höhe).
- **Treffer:** Der erste Schritt, an dem die Linie höchstens so hoch wie das Gelände liegt. Die
  genaue Strecke ergibt sich linear zwischen diesem und dem vorigen Schritt (Differenz Linie minus
  Gelände), die Position wird dafür neu berechnet.
- **Nichts statt Falsches:** Liegt der Start schon unter dem Gelände, ist das Gelände am Start oder
  irgendwo auf dem Weg unbekannt (außerhalb der Regionen), oder gibt es keinen Treffer innerhalb
  der Reichweite, so gibt es `None`.

### Wind

Modul `wind`. Beim Kreisen liegen die Geschwindigkeiten über Grund auf einem Kreis, dessen
Mittelpunkt der Windvektor ist (die Fluggeschwindigkeit dreht sich, der Wind bleibt).

- **Punkte:** Je GPS-Punkt `x = v·sin(Kurs)` (Ost), `y = v·cos(Kurs)` (Nord).
- **Vollkreis:** Kursänderung je Punkt (gefaltet auf −180°..180°) durch die Zeit. Ein Kreis läuft,
  solange die Drehrate mindestens 4°/s in gleicher Richtung beträgt; bis zu 2 schwächere Punkte
  in Folge sind erlaubt, der dritte bricht ab, ebenso eine Lücke über 3 s oder eine Dauer über
  60 s. Eine starke Drehung in Gegenrichtung beendet den Kreis und beginnt einen neuen in der
  neuen Richtung (sonst hielte Zickzack-Rauschen einen Kreis ewig offen). Bei 360° Summe ist der
  Kreis fertig, der nächste beginnt an diesem Punkt.
- **Anpassung:** Algebraischer Kleinste-Quadrate-Kreis (Kåsa, 3×3-Normalgleichungen). Gültig nur
  mit mindestens 8 Punkten, höchstens 60 s Dauer, Radius mindestens 3 m/s und RMS-Rest / Radius
  höchstens 0,3. Der Mittelpunkt ist der Wind (wohin); angezeigt wird „woher“.
- **Mittel:** Höchstens 6 Kreise, Gewicht 0,7^k (neuester k = 0) für Mittelpunkt und Restgüte.
  Ein Kreis, der mehr als 120 s nach dem Ende des letzten beginnt (neuer Bart), oder dessen
  Wind mehr als 2,5 m/s vom Mittel abweicht, ersetzt die Liste.
- **Sterne:** Minimum aus Anzahl (1, 2, ab 3 → 3) und Güte (≤ 0,1 → 3, ≤ 0,2 → 2, sonst 1).
  Minus 1 ab 5 min Alter (seit dem Ende des neuesten Kreises), minus 2 ab 15 min, ab 30 min
  nichts. Minus 1, solange ein Kreis in einem neuen Bart schon 180° gedreht hat (alter Wind).
  Unter 1 Stern nichts.
- **Letzte Drehung:** `last_turn_s` ist die Zeit des letzten Punkts einer echten Drehung: eines
  laufenden Kreises ab 60° Kursänderung, des Kreises nach einem fertigen Kreis oder einer starken
  Gegendrehung direkt nach einem Stück, das selbst mindestens 60° gedreht hat. Kurs-Zickzack im
  Geradeausflug kommt nie so weit, auch nicht direkt nach dem Kreisen (kleine Gegendrehungen
  geben die Drehung nicht weiter). Kreist der Schirm in Wind stärker als seine Fahrt, pendelt der
  Kurs nur hin und her (bei 8 m/s Fahrt und 12 m/s Wind um ±42°), zählt so aber durchgehend als
  Drehung.

### Anzeige-Sperren (`vario-engine`)

Die Engine (`Processor`) zeigt Gleitzahl und Landepunkt nur, wenn sie gerade etwas aussagen:

- **Geschwindigkeit:** mindestens 1,4 m/s (ca. 5 km/h) über Grund im Fenster (Modul `glide`).
- **In der Luft:** nur zwischen erkanntem Start und erkannter Landung (Abschnitt 9). Das
  ersetzt die frühere Sperre „mindestens 30 m über Gelände“.
- **3D-Fix:** Mit 2D-Fix gibt es nichts; die Position kann dann hunderte Meter daneben liegen.
- **GPS-Verlust:** Ist der letzte Fix älter als 3 s, verschwinden beide (gemessen an der Zeit der
  übrigen Sensoren, ohne jeden Sensor an der Uhr der Engine). Die Luftraumwarnungen enden erst
  nach 30 s.
- **Nach dem Kreisen:** Keine Gleitzahl, solange seit der letzten Drehung (`last_turn_s` aus
  `wind`) noch kein ganzes Fenster vergangen ist. Sonst enthielte das Fenster noch Steigen oder
  Kreisstücke und zeigte z. B. direkt nach dem Bart Werte um 40 statt 8.
- **Landepunkt:** Die Anfrage nimmt die GPS-Höhe (MSL, wie das Gelände), die Gleitzahl selbst
  die Druckhöhe des Varios (nur Differenzen zählen). Ein eigener Thread sucht den Treffer und
  rechnet nur die neueste Anfrage. Ist keine Gleitzahl sichtbar, wird auch kein Landepunkt
  gezeigt und das alte Ergebnis verworfen.

## 9. Start- und Landeerkennung (`flight-core`, Modul `flight_phase`)

Ein Zustandsautomat (bereit → in der Luft → gelandet → in der Luft …) bekommt je GPS-Fix
Zeit, Position, Geschwindigkeit über Grund, Steigwert des Varios und Höhe über Gelände
(GPS-Höhe minus `dem.pmtiles`, nur mit 3D-Fix). Er meldet Start und Landung, beide auf den
Zeitpunkt zurückdatiert, an dem sie wirklich geschahen. Vorbild ist der Flymaster GPS M; wo
das Gelände bekannt ist, entscheidet Sky über die Höhe statt über die Geschwindigkeit.

- **Start mit Gelände:** mindestens 20 m über Gelände, 5 s lang. Eine Autofahrt bleibt am
  Boden und startet keinen Flug; ein Start im starken Wind mit kaum Fahrt über Grund wird
  trotzdem erkannt.
- **Die Höhe zählt ab dem Ort, an dem der Schirm zuletzt stand.** GPS-Höhe und Geländemodell
  liegen leicht 20 m und mehr auseinander (Gerätetest 19.12.2026: Ein still liegendes Telefon
  auf einer Terrasse war ganze Sitzungen lang „in der Luft“). Steht der Schirm **3 s** still
  (`REST_HOLD_S`: langsamer als 5 km/h oder ohne Geschwindigkeit, Steigwert innerhalb
  ±0,5 m/s), merkt sich Sky die dort gemessene Höhe über Gelände als Abweichung und zieht sie
  ab; sie folgt jedem weiteren Fix im Stand, auch einer langsam driftenden GPS-Höhe. Geglaubt
  wird eine Abweichung bis **50 m** (`MAX_REST_OFFSET_M`); wer weiter über dem Gelände
  „steht“, schwebt im starken Wind, und dann zählt die Höhe ohne Abzug. Nach einem Start ist
  die Abweichung vergessen (der nächste Stand ist der Landeplatz).
- **Schnell mit der Höhe ohne Abzug** zählt ebenfalls als Startbedingung: mindestens die
  Startgeschwindigkeit und mindestens 20 m über Gelände. Das fängt den Fall, dass der „Stand“
  ein Schweben in geringer Höhe war und der Schirm danach in dieser Höhe weiterfliegt.
- **Nicht gelöst** ist die Landung an einem Ort mit so einer Abweichung: Dort liegt die
  gemessene Höhe über 20 m, die Landung wird nicht erkannt, und der Flug endet erst mit
  „Stopp“. In der Luft gibt es keinen Stand, an dem sich die Abweichung messen ließe.
- **Start ohne Gelände** (wie Flymaster „Start Speed“): mindestens die Startgeschwindigkeit
  (Einstellung, Standard 15 km/h), 5 s lang. Kurze Ausreißer der GPS-Geschwindigkeit starten
  nichts.
- **Zurückdatieren des Starts:** auf den letzten Fix „in Ruhe“ vor Beginn der Startbedingung:
  langsamer als 5 km/h (oder ohne Geschwindigkeit), Steigwert innerhalb ±0,5 m/s; die Höhe
  zählt dafür nicht mehr, weil sie am Ort einer Abweichung nie unter 20 m läge. Der
  Steigwert gehört dazu, weil beim Start im starken Wind die Fahrt über Grund so klein ist wie
  am Boden, der Schirm aber schon steigt. Gibt es in den letzten 60 s keinen solchen Fix,
  gilt der älteste gemerkte.
- **Landung** (Flymaster „On Landing“): langsamer als 5 km/h und Steigwert innerhalb
  ±1,5 m/s, mit Gelände zusätzlich unter 20 m darüber, 30 s lang; wo die Höhe über Gelände
  unbekannt ist, 60 s lang. Die Bodennähe ist eine Ergänzung zum Flymaster: Beim Soaren im
  starken Wind (keine Fahrt über Grund, Nullschieber, hoch über dem Hang) würde dessen Regel
  sonst mitten im Flug eine Landung melden. Die Landung wird auf den ersten ruhigen Fix
  zurückdatiert.
- **Fehlende Daten beenden keinen Flug:** Eine unbekannte Geschwindigkeit ist nicht ruhig.
  Ein unbekannter Steigwert (noch kein Barometer) stört weder Ruhe noch Start. Liegen zwei Fixe
  mehr als 3 s auseinander, beginnen alle Zählungen neu, auch eine Lücke allein beendet nichts.
- **Bekannte Grenzen:** In der Seilbahn ist Sky hoch über dem Gelände; wer Sky dort schon
  bereit macht, bekommt einen kurzen Scheinflug bis zur Bergstation. Ohne Gelände startet wie
  beim Flymaster auch eine Autofahrt einen Flug. Die Höhe über Gelände schwankt mit GPS-Höhe
  und Geländemodell (Zoom 13, am Brauneck ca. 13 m je Pixel) um einige Meter.
- **Ton:** Mit „Ton erst ab Start“ (Standard an) bleiben Vario- und Warnton außerhalb eines
  Flugs stumm; Warnbanner und Hervorhebung auf der Karte bleiben. Die Testknöpfe spielen immer.

## 10. Thermikkarte: Layer-Wahl (`vario-app`, Module `thermal_layer`, `thermal_cache`; `flight-core`, Modul `sun`)

Sky zeigt die Thermikkarte von kk7 (Statistik vergangener Streckenflüge, keine Vorhersage).
kk7 bietet 20 Layer `<jahreszeit>_<tageszeit>`; Sky wählt sie nach Datum und Sonnenstand am
aktuellen Ort (GPS, sonst Kartenmitte), sofern der Nutzer nichts fest eingestellt hat.

- **Jahreszeit** aus dem Kalendermonat des Sonnentags (nächste Monatsmitte, wie kk7 rechnet):

  | Monate | Layer |
  |---|---|
  | Dez., Jan., Feb. | `jan` |
  | März, April, Mai | `apr` |
  | Juni, Juli, Aug. | `jul` |
  | Sept., Okt., Nov. | `oct` |

  `all` (ganzes Jahr) gibt es nur als feste Wahl. Eine Sonderregel für die Südhalbkugel
  braucht es nicht, weil kk7 ebenfalls in Kalendermonaten rechnet.
- **Sonnentag:** Datum nach Ortszeit der Sonne (4 Minuten je Längengrad, `sun::solar_date`),
  nicht das UTC-Datum. Sonst fiele z. B. in Cusco um 02:00 UTC (21:00 Ortszeit) der Abend auf
  den falschen Tag.
- **Tageszeit** aus den Stunden seit Sonnenaufgang: unter 5,5 h → `04` (morgens), 5,5 bis
  unter 8,5 h → `07` (mittags), ab 8,5 h → `10` (abends). Das sind die Mitten zwischen den
  überlappenden kk7-Zeiträumen (`04`: bis +7 h, `07`: +5 bis +11 h, `10`: ab +7 h). Vor
  Sonnenaufgang gilt `04`; bei Polartag oder Polarnacht ohne Sonnenaufgang `all`.
- **Sonnenaufgang** (`sun::sunrise`): NOAA-Näherung (Zeitgleichung und Deklination als
  Fourier-Reihen, Zenitwinkel 90,833°), Genauigkeit etwa ±2 Minuten in mittleren Breiten.
  Gerechnet wird mit absoluten Sekunden, damit ein Sonnenaufgang am Nachbartag (UTC) stimmt.
  `flight-core` kennt keine Systemuhr; die Zeit reicht die App hinein.
- **Ersatz-Layer**, wenn die Kachel weder frisch ist noch geholt werden kann und es auch
  keine ältere Kachel desselben Layers gibt, aus dem Speicher in dieser Reihenfolge: andere
  Tageszeiten derselben Jahreszeit (`07`, `04`, `10`, dann `all`), dann `all_all`. Ersatz-
  Antworten tragen `Cache-Control: no-store`, damit der Web-View sie nicht behält und später
  mit Netz die richtige Kachel kommt. Gibt es nichts: 204 (nichts zeichnen).
- **Frische:** Eine Kachel gilt 30 Tage als frisch. Danach fragt Sky mit Netz zuerst
  online nach; scheitert das, nimmt es die alte Kachel, egal wie alt. Gespeicherte Kacheln
  werden nie automatisch gelöscht (nur „Thermik-Speicher leeren“).
- **Drossel und Pausen:** höchstens 10 Anfragen je Sekunde an kk7; gleichzeitige Anfragen
  nach derselben Kachel werden zusammengelegt. Ohne Netz pausiert Sky alle Abrufe 30 s, bei
  einem HTTP- oder sonstigen Fehler (z. B. TLS) pro Kachel 10 min (keine schnelle
  Wiederholung); die 30 s zählen ab dem Eintreffen des Fehlers. Nach dem Warten auf die
  Drossel wird beides noch einmal geprüft, ebenso ob die Thermikkarte noch an ist.
  Timeout beim Abruf: 3 s Verbindung, 8 s insgesamt.
- **Wahl prüfen:** etwa einmal pro Minute; ändert sich der Layer (Tageszeit im Flug),
  bekommt die Karten-Quelle neue Kachel-Adressen.

## 11. Statistik (`core-track`, `core-app`, `core-stats`)

Die Seite „Statistik“ gibt es in Base, Trail (nur Touren) und Sky (nur Flüge). Base und Trail
zählen aus gespeicherten Werten, nicht aus den Punkten: Sie brauchen keine Punkte auf dem Gerät
und lesen keine Tour neu. Sky hat keine gespeicherten Werte und liest seine IGC-Dateien (unten,
„Flüge in Sky“). Entwurf und Entscheidungen: `docs/superpowers/specs/2026-12-10-statistik-design.md`.

### Abschnittswerte einer Tour

- `core_track::tour_values(Track)` rechnet in **einem** Durchlauf von `compute_section_stats`
  die Summe (`stats_json`) und je Segment die Werte (`sections_json`, `TourSections`):
  wirksame Sportart, Rast ja/nein, Beginn (erster Fix mit Zeit), Distanz, Aufstieg/Abstieg des
  Empfängers, Aufstieg/Abstieg aus dem Gelände (leer, bis sie da sind), Gesamtzeit, Zeit in
  Bewegung, Höchstgeschwindigkeit, höchster Punkt (Empfängerhöhe). Es gelten genau die Regeln
  von Abschnitt 1, auch für Rast und die Zeit über Abschnittsgrenzen; die Abschnitte ergeben
  zusammen die Summe.
- `v` ist die Version dieser Rechenregeln (`SECTION_RULES_VERSION`, jetzt 2; Version 2 brachte
  die Energie-Bausteine, Abschnitt 14). Ändern sich Filter oder Parameter, wird sie erhöht;
  das Nachrechnen (unten) nimmt dann alle Touren neu (der Schritt von 1 auf 2 ergänzt nur).
  Werte passen nur, wenn `v` stimmt und es je Segment genau einen Eintrag gibt.
- Geschrieben werden beide Spalten zusammen an jeder Stelle, die die Statistik einer Tour
  schreibt (Aufnahme beenden, Sportart von Tour oder Abschnitt ändern, Umstellen, GPX- und
  Tourpaket-Import, Abgleich). Der Abgleich überträgt die Abschnittswerte mit der Tour; der
  Empfänger übernimmt sie wie gesendet. Flüge haben keine.
- **Gelände vor Empfänger:** Aufstieg und Abstieg eines Abschnitts kommen aus dem Gelände,
  wenn es Werte dafür gibt, sonst vom Empfänger. Geländewerte gibt es nach der Regel von
  Abschnitt 2 (Höhenkorrektur) nur, wenn das Modell **die ganze Tour** zu mindestens 99 %
  abdeckt, und dann für alle ihre Abschnitte (doppelte Glättung); sonst für keinen. Ein Rekord
  zeigt so denselben Aufstieg wie die geöffnete Tour auf einem Gerät mit der Karte.

### Nachrechnen (`App::refresh_tour_values`)

Ein Durchgang im Hintergrund; Base stößt ihn nach dem Start, nach jedem Abgleich, nach einem
Import oder Empfang von Touren und nach einem Kontowechsel an. Läuft schon einer, folgt genau
einer nach. Danach meldet Base `stats:changed`, und die Seite lädt neu.

- Er nimmt die fertigen Touren (keine Flüge) des offenen Kontos, deren Abschnittswerte fehlen,
  deren `v` älter als die jetzige Regelversion ist (auch wenn sie schon geprüft sind) oder die
  unter dem jetzigen **Kartenstand** noch nicht geprüft sind (Spalte `sections_checked`). Der Kartenstand ist ein Hash über die eingeschalteten Regionen mit
  Höhenkacheln (Id, Version, Prüfsumme der Höhendatei); er ändert sich, wenn so eine Region
  dazukommt, ersetzt, entfernt, ein- oder ausgeschaltet wird.
- Werte von Version 1 mit je Segment einem Eintrag **ergänzt** er nur (`TourSections::upgrade`):
  die GPS-Bausteine kommen dazu, `v` wird 2, alle übrigen Werte – auch `stats_json` und die
  Geländewerte – bleiben bitgleich, auch auf Geräten ohne Karte. Zählt als `upgraded`.
- Passen die gespeicherten Werte sonst nicht (fehlen, andere Zahl von Segmenten), rechnet er
  sie neu – auch `stats_json`, so dass überall eine Rechnung gilt.
- Fehlen Geländewerte und deckt das Modell die Tour jetzt ab, füllt er sie nach, mit den
  Gelände-Bausteinen aus demselben Lauf (doppelte Glättung). Vorhandene Geländewerte
  überschreibt er nicht; sonst schöben sich zwei Geräte mit verschiedenen Karten die Werte hin
  und her. Fehlen bei vorhandenen Geländewerten nur die Gelände-Bausteine
  (`lacks_terrain_energy`), ergänzt er nur diese (`add_terrain_energy`). Bleibt dabei alles
  gleich (etwa ein Radabschnitt ohne Zeiten, der nie Bausteine hat), setzt er nur die Marke.
- Ändert sich nichts, setzt er nur die Marke (`rev` bleibt, nichts wird abgeglichen); ein
  zweiter Lauf ohne neue Lage schreibt nichts. Er ändert nichts außer `stats_json`,
  `sections_json` und der Marke.
- Touren, deren Punkte noch nicht da sind, die gerade aufgezeichnet werden oder die sich nicht
  lesen lassen, warten. Er hält die Sperre der App nur zum Lesen und Schreiben je Tour und
  hört auf, wenn ein anderes Konto geöffnet wird.
- Touren ohne passende Abschnittswerte zählen in der Statistik nicht; die Seite zeigt „x Touren
  werden noch berechnet“.

### Zeiträume und Balken (`core-stats`)

`core-stats` ist rein (keine Datenbank, keine Uhr, keine Zeitzone). Die Grenzen von Zeitraum,
Vorzeitraum und Balken setzt die Oberfläche (`stats-periods.ts`), weil nur sie die Ortszeit
kennt: jede Grenze ist eine örtliche Mitternacht, gebaut aus Jahr, Monat und Tag (ein Tag mit
Zeitumstellung hat 23 oder 25 Stunden).

| Wahl | Zeitraum | Vorzeitraum | Balken |
|---|---|---|---|
| 4 Wochen | die letzten 28 Kalendertage mit heute | die 28 Tage davor | je Tag |
| Jahr | 1. Januar bis 1. Januar | das Jahr davor | je Monat |
| Gesamt | alles | keiner | je Jahr vom ersten Jahr mit Daten bis heute |

Das laufende Jahr (als Zeitraum und als Balken von „Gesamt“) endet mit dem heutigen Tag, also
morgen um 00:00 Ortszeit; ein Abschnitt mit einem Datum in der Zukunft zählt dort nicht. Monate,
die noch nicht begonnen haben, behalten ihren Balken, leer (Beginn gleich Ende). Das Vorjahr
bleibt ganz.

- **Touren:** Ein Abschnitt zählt in dem Zeitraum, in dem sein Beginn liegt; eine Tour über
  einen Monatswechsel verteilt sich also auf beide Balken. Die Zahl der Touren richtet sich nach
  dem frühesten Beginn ihrer Abschnitte. Rasten zählen nur mit ihrer ganzen Zeit zur Pause,
  zu keiner Sportart und keinem Balken; Pause = Gesamtzeit − Zeit in Bewegung. Abschnitte mit
  unbrauchbaren Zahlen zählen nirgends, solche ohne Zeit nur bei „Gesamt“, in Rekorden und
  Meilensteinen.
- **Sportarten:** Summen je Sportart aus den Abschnitten dieser Sportart, absteigend nach der
  gewählten Messgröße (Zeit, Distanz, Aufstieg); Gleichstand in der festen Reihenfolge der
  Sportarten.
- **Flüge:** Es zählen nur bestätigte Flüge. Ein Flug mit Startzeit liegt nach dieser Zeit im
  Zeitraum, ein von Hand eingetragener nach seinem Datum (`from_day ≤ Tag < to_day`), einer ohne
  beides nur bei „Gesamt“. Fehlt einem gezählten Flug die Dauer, ist die Flugzeit ein
  Mindestwert („mind.“). Der Startwert aus dem Flugbuch (je Konto) zählt nur bei „Gesamt“ zu
  Flügen und Flugzeit und steht dann als „davon n Startwert“ darunter; er hat kein Datum.
  Startplätze = Zahl verschiedener nicht leerer Startplatz-Namen.

### Flüge in Sky (`apps/sky/src-tauri/src/stats.rs`)

Sky hat kein Flugbuch; seine Statistik gilt für das Gerät: alle lesbaren IGC-Dateien im
Flugordner, gleich von welchem Konto. Kein Startwert, keine von Hand eingetragenen Flüge, keine
Startplätze. Die Zeiträume, Rekorde und Meilensteine rechnet `core-stats` wie oben.

- **Was zählt:** jede Datei, die sich als Flug lesen lässt und nicht Skys Vermerk „ohne
  erkannten Start“ (`NO_TAKEOFF_MARK`) trägt. Start und Landung kommen aus
  `flight_times::detect` ohne Gelände (wie Base beim Import), die Werte (größte Höhe,
  geflogener Weg, bestes Steigen, stärkstes Sinken) aus `flight_data` zwischen Start und
  Landung; Flugzeit = Landung − Start. Mit weniger als zwei Punkten dazwischen zählt die Datei
  nicht. Eine Datei, die nicht Sky geschrieben hat (über das Konto gekommen) und in der kein
  Start erkannt wird, zählt mit ihrer ganzen Länge.
- **Überlappung:** Überlappen sich zwei Aufzeichnungen zeitlich, ist es ein Flug. Die Dateien
  werden nach Flugzeit absteigend sortiert, bei Gleichstand nach dem früheren Start, dann nach
  dem Dateinamen; eine Aufzeichnung bleibt, wenn sie keine schon gewählte überlappt. Berühren
  sich zwei nur (Ende = Beginn), zählen beide. Das Ergebnis hängt so nicht von der Reihenfolge
  im Ordner ab; dieselbe Datei unter zwei Namen zählt einmal.
- **Merken:** Die Fakten je Datei bleiben nur im Speicher, solange Name, Größe und
  Änderungszeit gleich sind; das erste Öffnen nach dem Start der App liest alle Dateien einmal,
  verschwundene Dateien werden vergessen. Eine laufende Aufzeichnung (alle 10 s neu
  geschrieben) zählt mit dem Stand ihrer Datei.

### Rekorde und Meilensteine

Beide gelten immer über alles, unabhängig vom gewählten Zeitraum.

- **Rekorde der Touren:** über alle Abschnitte außer Rasten längste Tour (Distanz), meiste
  Höhenmeter, längste Zeit in Bewegung, höchster Punkt; je Sportart außer „Sonstiges“ längste
  Tour und meiste Höhenmeter (Longboard: Höchstgeschwindigkeit statt Höhenmetern), dabei nur
  aus den Abschnitten dieser Sportart in der Tour. Ein Rekord braucht einen Wert über 0; bei
  Gleichstand gewinnt die früher begonnene Tour, dann die kleinere Id.
- **Rekorde der Flüge:** längster Flug, längste Strecke (geflogener Weg), größte Höhe, bestes
  Steigen, stärkstes Sinken; nur aus Flügen mit Aufzeichnung, Gleichstand wie oben.
- **Meilensteine:** feste Leitern – Aufstieg 10 000 · 25 000 · 50 000 · 100 000 · 250 000 ·
  500 000 m; Distanz 500 · 1 000 · 2 500 · 5 000 · 10 000 · 25 000 km; Distanz je Sportart
  100 · 250 · 500 · 1 000 · 2 500 · 5 000 · 10 000 km (nur Sportarten, die schon eine Stufe
  erreicht haben); Flüge 10 · 25 · 50 · 100 · 250 · 500; Flugstunden 5 · 10 · 25 · 50 · 100 ·
  250. Gezeigt werden je Leiter die höchste erreichte Stufe und die nächste mit „noch x“. Das
  Datum einer erreichten Stufe ist der Beginn des Abschnitts (bzw. Flugs), mit dem die Summe
  sie überschritt, in zeitlicher Reihenfolge; Einträge ohne Zeit und der Startwert zählen als
  vor allen anderen. Reichen sie allein, hat die Stufe kein Datum. Von Hand eingetragene Flüge
  haben nur ein Datum: Sie stehen unter sich nach dem Tag und zwischen den aufgezeichneten
  Flügen bei 00:00 UTC ihres Tages (der Kern kennt keine Zeitzone; neben einem Flug vom selben
  oder vom Nachbartag kann die Reihenfolge darum um die Zeitverschiebung danebenliegen).
  Überschreitet ein solcher Flug eine Stufe, hat sie kein Datum. „noch x“ rechnet der Kern
  (`remaining`).

## 12. Thermikassistent (`flight-core`, Module `thermal`, `thermal_memory`)

Der Assistent hilft, den Kreis im besten Steigen zu halten: Beim Kreisen zeigt Sky ein Bild
des letzten Kreises (ein Punkt je GPS-Fix, Größe nach Steigen) und einen Pfeil, wohin der
Kreis verlagert werden sollte. Nach dem Kreisen merkt er sich den Bart („Zurück zum Bart“,
Punkte auf der Karte). Er arbeitet nur in der Phase „in der Luft“, nur eingeschaltet und nur
mit 3D-Fixen und einem Steigwert des Varios (`vario-engine`, `update_thermal`). Die Zeit kommt
nur aus den Messwerten. Spezifikation: `docs/superpowers/specs/2026-12-18-thermikassistent-design.md`.

### Kreiszustand mit Pausen (`ThermalAssistant::push`)

- **Drehen:** Ein Fix zählt als Drehen, wenn sich der Kurs über Grund seit dem vorigen Fix mit
  mindestens **4°/s** ändert (`MIN_TURN_RATE_DEG_S`); schwächere Fixe sind eine Pause. Ein Kreis
  mit 20 s dreht 18°/s, ein Aufrichten zum Verlagern fast 0°/s.
- **Kreisen** beginnt, wenn ein Turn in eine Richtung zusammen **270°** erreicht
  (`CIRCLING_DEG`): Dreiviertel eines Kreises, damit ein Kurvenwechsel oder eine Umrundung
  eines Hindernisses kein Bild öffnet, ein echtes Einkreisen aber vor dem ersten ganzen Kreis.
- **Netto gezählt:** Zurückdrehen zieht ab (Pendeln um eine Böe ergibt zusammen nichts). Eine
  **Pause** ist die Zeit ohne neues Maximum der Drehung; bis **8 s** (`MAX_PAUSE_S`) bleibt das
  Kreisen erhalten: lang genug zum Aufrichten und Verlagern (genau das empfiehlt der Assistent),
  kurz genug, dass das Verlassen des Barts das Kreisen bald beendet.
- **Richtungswechsel:** Dreht der Schirm **60°** oder mehr gegen die Kreisrichtung zurück
  (`RETURN_DEG`), endet der Turn und die Haltezeit beginnt; das Zurückdrehen ist ein neuer
  Turn in die andere Richtung, der die schon gedrehten Grad mitbringt und darum sofort als
  vorläufiges Kreisen gilt (siehe Haltezeit). Eine Empfehlung kommt erst wieder nach einem
  ganzen Kreis in der neuen Richtung; das Fenster reicht nie vor den Beginn des neuen Turns.
- **GPS-Lücke:** Liegen zwei Fixe mit Kurs mehr als **3 s** auseinander (`MAX_GAP_S`), ist die
  Kursänderung dazwischen unbekannt. Solange eine solche Lücke im letzten Kreis liegt, gibt es
  keine Empfehlung (kein Pfeil, kein „Zentriert“).
- **Haltezeit:** Endet das Kreisen, bleibt das Bild eingefroren für die eingestellte Zeit
  („Kreisansicht bleibt“, 10/20/30/60 s, Vorgabe 20 s): die Punkte des letzten Kreises, kein
  Pfeil; das eigene Dreieck und die Flugrichtung folgen dem Schirm, die eingefrorene Mitte zieht
  mit dem Wind weiter. So springt die Ansicht beim Wiedereinkreisen nicht hin und her. Das
  eingefrorene Bild ist das des letzten Fixes, an dem noch gekreist wurde; da das Kreisen erst
  nach 8 s Pause endet, enthält es bis zu 8 s des Ausflugs (einige Punkte auf einer Geraden
  vom Kreis weg).
- **Vorläufiges Kreisen in der Haltezeit** (`Turn::provisional`): Dreht der Pilot in der
  Haltezeit **60°** (`RESUME_DEG`, in eine der beiden Richtungen; auch das Gegendrehen eines
  Richtungswechsels), gilt das sofort als Kreisen, damit die Assistenzzeile nicht flackert.
  Bis dieser Turn **270°** erreicht, bleibt aber das eingefrorene Bild stehen, ohne Empfehlung
  und ohne mittleres Steigen. Erreicht er 270°, ist es ein gewöhnliches Kreisen mit dem neuen
  Fenster. Endet er vorher (Pause über 8 s oder ein Richtungswechsel), geht die alte Haltezeit
  mit ihrem ursprünglichen Ende und ihrem Bild weiter; ist sie schon um, verschwindet das Bild
  sofort. Ein vorläufiger Turn startet nie eine neue Haltezeit und verlängert die alte nicht;
  solange er läuft, hält er nur das Bild. So halten S-Kurven oder Hangsoaring nach einem Kreis
  das Bild nicht auf: Nach Ende der Haltezeit ist es spätestens mit dem nächsten
  Richtungswechsel oder 8 s Pause weg (Festlegung Claude nach der Schlussprüfung).

### Fenster, Windversatz, Verzug (`ThermalAssistant::compute`)

- **Fenster:** der letzte ganze Kreis, rückwärts vom neuesten Fix bis **360°** Kursänderung,
  höchstens **60 s** (`MAX_CIRCLE_S`; langsamere Kreise ergeben nie einen ganzen) und nie vor
  dem Beginn des Turns. Der Fix, der die 360° voll machen würde, bleibt draußen, damit keine
  Stelle doppelt zählt. Nach jedem neuen Fix neu gerechnet; nach einem Verlagern mischt das
  Fenster alte und neue Punkte, die Empfehlung geht so über einen Kreis ruhig in die neue über.
- **Orte** in Metern um den neuesten Fix (flache Erde, genau genug für einige hundert Meter).
- **Verzug des Varios:** Ein Steigwert, gelesen zur Zeit `t`, wurde zur Zeit `t − Verzug`
  geflogen. Jeder Punkt liegt darum am Ort zur Zeit `t − Verzug` (zwischen zwei Fixen linear
  gelesen) und wird mit dem Wind um `Drift · (jetzt − (t − Verzug))` in das Luftmassen-System
  von jetzt getragen: Der Bart zieht mit dem Wind, die Luft, in der vor 20 s gemessen wurde, ist
  jetzt 20 s · Wind weiter. Jede Windschätzung hilft, auch eine mit einem Stern.
- **Eigene Drift ohne Windschätzung:** Ohne Wind würden die Punkte eines Kreises im Wind um
  bis zu eine Minute Drift verschmieren: Bei 4 m/s schwenkte der Pfeil je Kreis um bis zu 45°
  oder sprang zwischen „Verlagern“ und „Zentriert“, bei 6 m/s zeigte er einige Sekunden je
  Kreis entgegengesetzt. Das passiert im ersten Bart, solange die Windschätzung ihren ersten
  sauberen Kreis noch nicht hat (sie verwirft Kreise mit Pausen oder schlechter Anpassung, der
  Assistent nicht). Darum nimmt der Assistent dann die Drift aus seinem eigenen ganzen
  Fenster: die Strecke über Grund vom Ort vor 360° Kursänderung bis jetzt, geteilt durch die
  Zeit dazwischen. Wer einen ganzen Kreis durch die Luft gedreht hat, ist in der Luftmasse
  wieder am Anfang; was über Grund bleibt, ist die Drift. Der Ort der 360° liegt meist
  zwischen zwei Fixen und wird linear gelesen. Diese Drift gilt für Punkte, Empfehlung und
  Flugrichtung wie eine geschätzte; eine Windschätzung geht immer vor. Ohne ganzes Fenster
  gibt es ohnehin keine Empfehlung, die Punkte bleiben dann unverschoben; mit einer Lücke im
  Fenster auch. Über **25 m/s** (`MAX_OWN_DRIFT_MPS`) ist das Fenster kaputt (Sprung des GPS):
  keine Empfehlung. Gemessen an gleichmäßigen Kreisen (Unit-Test, Kern 20 m neben der
  Kreismitte, längs und quer zum Wind, 4 und 6 m/s): Abweichung des Pfeils höchstens 0,0° bei
  18°/s (der Kreis endet genau auf einem Fix) und 2,2° bei 17 und 15,5°/s, verlangt sind
  ± 20°. Ungleichmäßig gedrehte Kreise (ein Aufrichten im Fenster) verfälschen diese Drift, bis
  das Fenster darüber hinweg ist: Die Strecke des Aufrichtens zählt mit (Festlegung Claude
  nach der Schlussprüfung).
- **Größe des Verzugs** (`climb_lag_s` in `crates/vario-engine/src/processor.rs`): die
  Phasenverschiebung der Dämpfung (ein exponentielles Mittel mit der Zeitkonstante d =
  eingestellte Dämpfung) auf einem typischen Kreis von 20 s (`TYPICAL_CIRCLE_S`): Steigen und
  Sinken wechseln einmal je Kreis, wie eine Welle mit ω = 2π / 20 s, und ein exponentielles
  Mittel verschiebt sie um `atan(ω·d)/ω`. Das ist für kurze Dämpfung etwa d, aber nie mehr als
  ein Viertelkreis (5 s): 0,49 s bei 0,5 s Dämpfung, 1,79 s bei 2 s (im Simulator gemessen:
  0,48 s und 1,76 s), 3,2 s bei 5 s, 4,0 s bei 10 s. Höchstens 10 s werden angenommen
  (`MAX_CLIMB_LAG_S`). Der rohe Steigwert des Vario-Filters hat im Simulator keinen messbaren
  Verzug (0,00 s): Er rückt mit jedem Beschleunigungswert (50 je Sekunde) vor. Kreise von 15
  bis 30 s statt 20 s drehen die Empfehlung bei 2 s Dämpfung um bis zu etwa 3°, bei 10 s um bis
  zu etwa 20°.
- **Kreismitte** = Mittel der Orte; **Radius** = mittlerer Abstand der Punkte von der Mitte.
- **Schwerpunkt:** Jeder Punkt zählt mit seinem Steigen über dem schwächsten Wert des Kreises.
  **Versatz** = Schwerpunkt minus Kreismitte. Er ist nie größer als der Radius und bei
  gleichmäßigem Gefälle etwa der halbe Radius: Er sagt, wohin, nicht verlässlich, wie weit.
  Darum zeigt Sky keine Meterzahl; die Pfeillänge im Bild sagt nur „wenig“ oder „deutlich“.

### Empfehlung

- **Keine:** ohne ganzen Kreis, mit einer Lücke im Kreis, mit weniger als 2 Punkten, mit
  Radius 0 (alle Punkte an einer Stelle), mit einer eigenen Drift über 25 m/s, in der Haltezeit
  und während eines vorläufigen Kreisens.
- **„Zentriert“:** Unterschied zwischen stärkstem und schwächstem Steigen im Kreis unter
  **0,5 m/s** (`MIN_CLIMB_SPREAD_MPS`; darunter ist das Steigen rundum etwa gleich, kleinere
  Unterschiede sind Rauschen und Böen) oder Versatz unter **15 %** des Radius
  (`MIN_SHIFT_RATIO`; so wenig lohnt kein Verlagern). Die Zeile nennt dazu das mittlere Steigen
  des letzten Kreises: „Zentriert · Ø +1,4“.
- **„Verlagern“** mit Pfeil (relativ zur Flugrichtung durch die Luft, wie im Bild), sonst.
- **Starke Dämpfung glättet:** Mit hoher Dämpfung („Vario und Ton“) werden die Unterschiede im
  Steigen rund um den Kreis flach. Bei 10 s Dämpfung lässt der Bart des Simulators (3 m/s im
  Kern) nur 0,30 m/s Unterschied übrig, weniger als die 0,5 m/s, die eine Empfehlung braucht;
  die Zeile sagt dann „Zentriert“. Für den Piloten heißt das: **Mit einer hohen Dämpfung gibt
  die Zentrierhilfe keine Empfehlung.**
- **Flugrichtung („oben“ im Bild):** Bewegung über Grund minus Drift (geschätzter Wind, sonst
  die eigene Drift des Fensters), ohne beides der Kurs über Grund. Im Wind weichen Kurs und
  Flugrichtung beim Kreisen um 30° und mehr voneinander ab. In der Haltezeit gilt ohne
  Windschätzung die Drift, mit der das eingefrorene Bild gerechnet wurde.

### GPS-Ausfall und 2D-Fix (`Processor::thermal_info`)

Der Assistent bekommt nur 3D-Fixe. Ist der letzte Fix älter als **3 s** (`glide::MAX_GAP_S`,
wie bei der Gleitzahl) oder nur 2D, meldet die Engine das Bild als nicht kreisend, ohne
Empfehlung und ohne Verlagerung, und kein „Zurück zum Bart“: lieber kein Pfeil als ein
eingefrorener falscher, während der Pilot weiterdreht. Die Punkte bleiben stehen, damit die
Seite nicht springt; die Bärte auf der Karte bleiben. Ist der letzte vom Assistenten genutzte
Fix älter als die Haltezeit („Kreisansicht bleibt“), verschwindet das Bild, und die Kacheln
kommen zurück. Kommen nach so langer Zeit wieder 3D-Fixe, beginnt der Assistent von vorn (die
Bärte bleiben): Das Bild braucht wieder 270°, die Empfehlung einen ganzen Kreis nach der
Lücke. Nach einer kürzeren Lücke sorgt die Lücke im Fenster dafür, dass erst ein ganzer Kreis
nach ihr wieder eine Empfehlung gibt (Festlegung Claude nach der Schlussprüfung).

### Bärte und ihr Versatz (`ThermalMemory`)

- Jedes Mal, wenn der Turn weitere 360° voll macht, meldet der Assistent einen ganzen Kreis
  (`CircleSummary`): Ort = Steig-Schwerpunkt, Höhe (Druckhöhe des Varios: deren Unterschiede
  sind genau), mittleres Steigen.
- **Ein Bart** entsteht aus einem Kreis mit mindestens **0,5 m/s** mittlerem Steigen
  (`MIN_MEAN_CLIMB_MPS`; schwächere Kreise sind Nullschieber, nicht wert, dorthin
  zurückzufliegen). Kreise bis **120 s** nach dem letzten gezählten gehören zum selben Bart
  (`NEW_THERMAL_S`, dieselbe Regel wie beim Wind); danach beginnt ein neuer. Gemerkt werden der
  Ort des letzten Kreises, seine Höhe und das mittlere Steigen über den ganzen Bart
  (Höhengewinn durch die Zeit vom ersten bis zum letzten Kreis; mit nur einem Kreis dessen
  Mittel).
- **Versatz:** Mit jedem Fix zieht der gemerkte Ort mit dem geschätzten Wind weiter
  (`advance`), weil der Bart mit der Luft wandert.
- **Vergessen:** nach **30 min** (`MAX_AGE_S`: dann hat sich die Luft geändert), höchstens
  **20** Bärte (`MAX_THERMALS`, der älteste fällt heraus). Bei Start, Landung und Ausschalten
  wird alles vergessen; nichts wird gespeichert.
- **„Zurück zum Bart“** (Assistenzzeile, „Bart +1,8 · 240 m“ mit Pfeil relativ zum Kurs über
  Grund): der zuletzt gekreiste Bart, sobald nicht mehr gekreist wird (also schon in der
  Haltezeit), bis die eingestellte Zeit seit seinem letzten Kreis um ist („Zurück zum Bart“
  Aus/2/5/10 min, Vorgabe 5 min), und erst ab **50 m** Entfernung (`MIN_BACK_DISTANCE_M`;
  näher ist man da).
- **Karte:** jeder Bart als schwarzer Punkt mit weißem Rand und dem mittleren Steigen als Zahl,
  am mit dem Wind versetzten Ort; er verblasst mit dem Alter (bis 25 % Deckkraft) und
  verschwindet nach 30 min. Die Zahl erscheint nur, wo der Kartenstil Glyphen hat; der
  Ersatzstil zeigt Punkte ohne Zahl.

### Nur im Simulator geprüft

Alles oben ist mit Unit-Tests gegen synthetische Flüge mit einem Bart als Steigfeld geprüft
(`sensor-sim`, `Thermal`: Glockenkurve um einen Kern im Luftmassen-System) und im
Desktop-Selbsttest mit dem ersten Bart von `long_flight()` (Kern 20 m östlich der Kreismitte,
2 m/s). Unbekannt und erst im echten Flug zu klären: der eigene Verzug des Barometers im
Telefon (der Filter spielt späte Werte nach, aber der Sensor kann intern glätten), wie spät das
Telefon seine GPS-Fixe liefert (ein auf die Messzeit zurückdatierter Fix trifft auf einen
später gelesenen Steigwert, das wirkt gegen den Verzug), ob der Pfeil im echten Bart mit der
Dämpfung des Piloten in die richtige Richtung zeigt, und ob 20 s Haltezeit und 5 min „Zurück
zum Bart“ passen.

## 13. Thermikpunkte von kk7 (`flight-core`, Modul `hotspots`; `vario-engine`; `apps/sky/src-tauri`, `hotspot_store`)

Der Assistent zeigt in der Zeile „Thermik 1,8 km“ den nächsten Punkt von kk7, den der Schirm
mit Reserve erreicht, und einen Ring um ihn auf der Karte. Die Punkte kommen von
`thermal.kk7.ch` (siehe `docs/DATENQUELLEN.md`); jeder hat eine Wahrscheinlichkeit von 0 bis 1,
dort Thermik anzutreffen, aber keine Höhe. Spezifikation:
`docs/superpowers/specs/2026-12-18-thermikpunkte-design.md`. Gerechnet wird nur in der Luft,
nur mit „Thermikassistent“ **und** „Thermikpunkte“ an (Vorgabe: Thermikpunkte aus), nur mit
3D-Fix. Lieber kein Punkt als ein falscher: Fehlt Gelände, Höhe, 3D-Fix oder die Gleitrechnung,
gibt es keinen Punkt.

### Gleitzahl in eine Richtung (`ratio_towards`)

Wie weit der Schirm je Meter Höhe kommt, hängt von der Richtung ab. Zwei Fälle, je nachdem, ob
die Engine eine Windschätzung hat:

- **Mit Wind** (`GlideModel::Wind`): Der Schirm fliegt `airspeed` durch die Luft und sinkt
  `sink`; die Luft zieht mit dem Verzug `drift` (Ost, Nord). Für die Peilung zum Punkt wird der
  Wind in Anteil **längs** (`along`, positiv = Rückenwind) und **quer** (`across`) zerlegt. Der
  Querwind kostet einen Teil der Fluggeschwindigkeit (der Schirm krabbelt gegen ihn an):
  `Geschwindigkeit über Grund = along + Wurzel(airspeed² − across²)`; ist `airspeed² < across²`
  oder das Ergebnis ≤ 0, gibt es keine Gleitzahl (kein Fortkommen gegen den Wind). Die
  Gleitzahl ist `Geschwindigkeit über Grund / sink`.
- **Ohne Wind** (`GlideModel::Measured`): Nur die eben gemessene Gleitzahl der Kachel „GZ“
  (Abschnitt 8) gilt, und nur nahe ihrem Kurs: Weicht die Peilung um mehr als **30°** ab
  (`NO_WIND_CONE_DEG`, 30° selbst zählt noch), gibt es keine Gleitzahl. Die Messung gilt auf
  dem Kurs, auf dem sie gemacht wurde, und sagt nichts über den Rückenwind oder Gegenwind in
  einer anderen Richtung. Ohne gemessene Gleitzahl und ohne Wind gibt es kein Modell, also
  keinen Punkt.
- **Kappe: höchstens 9** (`MAX_REACH_RATIO`). Eine bessere Gleitzahl ist ein Messfehler oder
  ein Rückenwind, auf den man sich nicht verlassen kann; der Schulschirm kommt auf etwa 8.
- Nicht endliche Werte, `sink ≤ 0` oder `airspeed ≤ 0` ergeben keine Gleitzahl.

### Ankunftshöhe und Gleitbahn (`arrival_height_m`)

- Die Gleitbahn ist eine gerade Linie vom Standort zum Punkt, mit der Gleitzahl der Peilung.
  Alle **50 m** (`PATH_STEP_M`, wie die Landeplatzsuche) wird das Gelände gelesen; die Bahn
  darf an keinem dieser Schritte weniger als **50 m** über dem Gelände liegen
  (`PATH_CLEARANCE_M`: Sicherheitsabstand gegen Fehler im Geländemodell). Der Startpunkt
  zählt mit, der Punkt selbst nicht: Dort zählt nur die Reserve.
- Fehlt das Gelände an irgendeinem Schritt, gibt es keine Ankunftshöhe.
- **Ankunftshöhe** = Höhe (GPS) − Strecke / Gleitzahl − Gelände am Punkt. Ein Punkt gilt als
  erreichbar, wenn sie mindestens der **Reserve** entspricht (Einstellung 100/150/200/300 m,
  Vorgabe **150 m**). Die Reserve ist Höhe über dem Gelände am Punkt: Dort will man den Bart
  noch finden und zentrieren können.
- Das Gelände kommt aus den installierten Regionen (`dem.pmtiles`). Ohne Region gibt es kein
  Gelände und damit keine Thermikpunkte.

### Welche Punkte infrage kommen (`HotspotChooser::choose`)

Ein Punkt ist **Kandidat**, wenn alle Bedingungen gelten:

| Bedingung | Wert | Begründung |
|---|---|---|
| Wahrscheinlichkeit | ab **0,15** (`MIN_PROBABILITY`) | Schwächere Punkte sind keinen Umweg wert; die stärksten Punkte bei Interlaken lagen am 18.12.2026 bei 0,28 bis 0,37. |
| Entfernung | **300 m bis 15 km** (`MIN_DISTANCE_M`, `MAX_DISTANCE_M`) | Näher ist man schon dort; weiter liegt jenseits jeder Gleitstrecke, die etwas bedeutet, und die Reichweite wäre geraten. |
| nicht abgehakt | siehe unten | |
| nicht herausgefallen | siehe unten | |
| kein eigener Bart nahe | nicht näher als **500 m** an einem Bart dieses Flugs (`OWN_THERMAL_RADIUS_M`) | Es ist dasselbe Steigen; „Zurück zum Bart“ führt schon hin. Der Ort ist der des Kreises zur Zeit des Kreises, er zieht nicht mit dem Wind weiter. |

Dann wird nach Entfernung sortiert; der **nächste erreichbare** Kandidat gewinnt. Die
teure Geländeprüfung läuft nur, bis ein Punkt erreichbar ist.

**Vorprüfung** (`may_arrive`, spätere Festlegung der Abschlussprüfung): Vor dem Ablaufen der
Gleitbahn rechnet der Wähler die Ankunftshöhe nur mit dem Gelände **am Punkt**: Höhe − Strecke /
Gleitzahl − Gelände am Punkt. Liegt das mehr als **1 m** (`PRECHECK_SLACK_M`) unter der
Reserve, ist der Punkt draußen, ohne einen Schritt der Bahn zu lesen; ebenso ohne Gleitzahl
in seine Richtung oder ohne Gelände am Punkt. Das Gelände am Punkt wird je Punkt nur einmal
gelesen und gemerkt (die Punkte bewegen sich nicht); der Thread vergisst es, wenn sich das
Gelände (Regionen) oder die Liste der Punkte ändert. Das Ergebnis ist dasselbe wie ohne
Vorprüfung, denn die Bahn endet mit demselben Wert am Punkt; der 1 m Spielraum fängt nur
Rundung ab (das Ende der Bahn liegt um Bruchteile eines Millimeters neben dem Punkt). Ein Test
vergleicht beide Wege über viele Fälle. Mitten im Tal mit den Punkten auf den Graten las jede
Wahl sonst jede Bahn in 50-m-Schritten, bis zu 250 Punkte je Sekunde.

### Ruhe: Wechsel und Herausfallen

- **Wechsel:** Ein anderer Punkt ersetzt den gezeigten erst, wenn er höchstens **80 %** von
  dessen Entfernung hat (`SWITCH_CLOSER_FACTOR`, also mindestens 20 % näher) **und** der
  letzte Wechsel mindestens **10 s** her ist (`SWITCH_MIN_S`). So wechseln zwei fast gleich
  weite Punkte nicht hin und her. Ist nichts gezeigt, gilt der nächste sofort.
- **Herausfallen:** Wird der gezeigte Punkt unerreichbar (Reserve nicht mehr erreicht), ist er
  sofort weg und bleibt **30 s** draußen (`DROPPED_OUT_S`), damit er an der Grenze der Reserve
  nicht aufblitzt und verschwindet.
- **Lücken:** Scheitert eine Wahl ganz (kein Windmodell, kein Fix), bleibt der gezeigte Punkt
  bis zu **30 s** gemerkt (`SHOWN_KEPT_S`) und wird bei der nächsten Wahl gegen alle Bedingungen
  neu geprüft; erst danach beginnt die Wahl von vorn und ein Wechsel unterliegt keiner Ruhe-Regel.
  Gezeigt wird in einer Lücke trotzdem nichts.

### Abhaken (`tick_off`)

Ein Punkt ist **abgehakt**, also kein Kandidat, für **10 min** (`TICKED_OFF_S`, 600 s), wenn

- der Schirm **näher als 300 m** an ihm vorbeigeflogen ist (`PASSED_RADIUS_M`), oder
- der Pilot **näher als 300 m** an ihm gekreist hat (`CIRCLED_RADIUS_M`), auch in schwachem
  Steigen: Dann wurde er probiert.

Beide Werte sind absichtlich gleich `MIN_DISTANCE_M`: Ein Punkt, der durch Näherkommen als
Kandidat wegfällt, ist im selben Augenblick abgehakt und kann nicht als nächster Punkt
zurückkehren, wenn er hinter dem Schirm liegt, oder um diese Entfernung flackern. Das Kreisen
merkt die Engine bei jedem Fix, auch ohne Wahl (Auftrag `Circling`), aber nur, solange der Flug
einen Layer hat (ohne Punkte gibt es nichts abzuhaken, und die Notizen sammelten sich sonst den
ganzen Flug an); Kreisorte näher als 50 m beieinander werden bis zur nächsten Wahl zu einem
zusammengefasst (`CIRCLING_MERGE_M`).

### Der Layer wird festgehalten (`update_hotspots`)

Der Layer (Jahres- und Tageszeit, Abschnitt 10) gilt für den ganzen Flug. Bei jedem Fix in
der Luft, solange der Flug noch keinen hat, nimmt die Engine aus der Liste der Layer
(gewählter, dann Ersatz-Layer) den ersten, der einen Punkt höchstens 15 km vom Startplatz hat
(`LAYER_RADIUS_M`), und bleibt dann dabei; Karte und Zeile zeigen so dieselben Punkte
(`status.thermal.hotspotLayer`). Hat noch kein Layer einen solchen Punkt, bleibt die Wahl offen
(spätere Festlegung der Abschlussprüfung): Eine Liste, die erst im Flug kommt, zählt noch,
immer um den Startplatz beurteilt. Ist „Thermikpunkte“ im Flug aus- und wieder eingeschaltet
worden, ist die Wahl wieder offen, und es zählt die Liste, die die Engine dann hat. Alle Bärte
des Flugs werden dem Wähler beim Festlegen nachgereicht, auch wenn die Punkte vorher aus waren.

Woher die Engine die Liste hat (`apps/sky/src-tauri`, `lib.rs`): gleich bei „Start“ des Varios
(`hand_layers_at_start`, gewählt für den Ort, an dem der Bestand zuletzt geholt wurde) und
danach mit jedem Aufruf von `hotspots_tick`, den die Seite alle 10 s macht, solange es einen
GPS-Fix gibt, **am Boden und in der Luft**, sowie nach jeder neuen Anfrage. Übergeben ist keine
Anfrage; angefragt wird weiter nur am Boden. So fliegt auch mit Punkten, wer kurz nach „Start“
abhebt, wessen Seite schläft, oder wer das Vario in der Luft neu startet.

### Wann die Gleitleistung gemerkt wird (`remember_performance`)

Mit einer Windschätzung und einer gezeigten Gleitzahl berechnet die Engine, wie schnell der
Schirm **durch die Luft** fliegt (Geschwindigkeit über Grund längs des Gleitkurses minus Wind)
und wie schnell er sinkt. Gemerkt wird das nur, wenn

- das Sinken mindestens **0,5 m/s** beträgt (`MIN_PERFORMANCE_SINK_MPS`; weniger ist ein Gleiten
  in steigender Luft und verspräche viel zu viel Reichweite) und
- die Fluggeschwindigkeit zwischen **5 und 20 m/s** liegt (`PERFORMANCE_AIRSPEED_MPS`, 18 bis
  72 km/h: vom Minimalsinken bis zum vollen Beschleuniger; außerhalb stimmt die Windschätzung
  nicht).

Die gemerkte Leistung gilt **30 min** (`PERFORMANCE_VALID_S`; dann können sich Luft und
Beschleuniger geändert haben). Ohne gemerkte Leistung rechnet der **Schulschirm (EN-A)**: **10 m/s**
(36 km/h) durch die Luft bei **1,2 m/s** Sinken (`DEFAULT_AIRSPEED_MPS`, `DEFAULT_SINK_MPS`),
also zunächst vorsichtig. Ohne Windschätzung gilt das Modell „ohne Wind“ oben.

**Nie besser als der Schulschirm** (spätere Festlegung der Abschlussprüfung, vom Nutzer
bestätigt), zwei Teile zusammen. Erstens rechnet das Windmodell mit dem größeren von
gemerktem Sinken und **1,2 m/s** (`glide_model_from`). Zweitens gilt mit Wind in jeder
Richtung die **kleinere** von zwei Gleitzahlen: der aus der gemerkten Leistung und der des
Schulschirms (10 m/s, 1,2 m/s) im selben Wind (`ratio_towards`). Der zweite Teil allein
reicht nicht: Ein langsames Gleiten durch steigende Luft (7 m/s, 0,6 m/s Sinken, 5 m/s
Gegenwind) ergäbe 3,3, mehr als der Schirm mit 1,2 m/s schafft (1,7), aber weniger als der
Schulschirm (4,2). Kommt der Schulschirm in einer Richtung nicht voran, ist dort nichts erreichbar,
was auch immer gemessen wurde (11 m/s Gegenwind: auch mit gemerkten 15 m/s nichts gegen den
Wind). Beispiele bei 5 m/s Gegenwind: Ein Gleiten durch steigende Luft (10 m/s, 0,6 m/s
Sinken) ergäbe 8,3, ein schnelles (13 m/s, 1,2 m/s) 6,7; gerechnet wird beide Male mit 4,2. Eine
schlechtere Messung (z. B. 8 m/s, 2,0 m/s) macht die Reichweite weiter kleiner. Weil die Regel
in `ratio_towards` sitzt, gilt sie für die Vorprüfung und das Ablaufen der Gleitbahn gleich
(beide bekommen dasselbe Modell aus `glide_model_from`).
Der Weg ohne Wind (± 30° um den Kurs, Kappe 9) bleibt, wie er ist.

### Takt, Zeitpunkt, Anzeige

- Die Wahl läuft höchstens alle **0,9 s** (`HOTSPOT_INTERVAL_S`; „höchstens einmal je Sekunde“,
  knapp darunter, damit ein GPS mit 1 Hz und etwas Zittern nicht jeden zweiten Fix verliert) auf
  einem eigenen Thread (`hotspot_worker`), nicht auf dem der Engine: Das Gelände entlang jeder
  Gleitbahn zu prüfen ist teuer.
- Gezeigt wird ein Punkt nur mit frischem 3D-Fix (nicht älter als 3 s), nicht beim Kreisen und
  nur in der Luft; sonst wirft die Engine die Antwort des Threads weg und vergisst den
  Punkt, damit er nicht ungeprüft wiederkehrt, wenn das Zeigen wieder erlaubt ist. Während des Kreisens und bei 2D-Fix läuft die Wahl nur
  „leer“ mit: Sie hakt ab und zählt die Lücke (30 s, siehe oben), prüft aber kein Gelände.
- Die Entfernung in der Zeile ist die vom letzten Fix, nicht die zur Zeit der Wahl.
- **5-s-Regel** (spätere Festlegung der Abschlussprüfung): Jede Antwort des Threads trägt die
  Fix-Zeit der Wahl, die sie beantwortet. Gezeigt wird ein Punkt nur, solange diese höchstens
  **5 s** vor dem letzten Fix liegt (`HOTSPOT_RESULT_MAX_AGE_S`). Der Thread antwortet etwa
  jede Sekunde; hängt er oder ist er tot, verschwindet sein letzter Punkt nach 5 s, statt bis
  zur Landung stehen zu bleiben. (Das stößt sich nicht mit den 30 s, die der Wähler einen
  gezeigten Punkt in einer Lücke merkt: In einer Lücke antwortet der Thread mit „kein Punkt“.)
- **Reihenfolge der Zeile:** Berechtigung, Unterbrechung, Hinweis, Zentrierhilfe, dann **Bart,
  Thermik, Landepunkt**. Ein Tipp auf die Zeile wechselt reihum zwischen den vorhandenen dreien
  („⇄“). Die Wahl gilt, bis ein **neuer Bart** erkannt wird (an der Zahl und den Steigwerten
  der gemerkten Bärte erkannt, nicht an ihrem Ort, der mit dem Wind wandert); dann fällt sie
  heraus. Die Zeile bleibt 56 px hoch.
- **Karte:** Mit „Thermik“ an zeigt die Karte kleine weiße Punkte mit dunklem Rand (bis zu 300,
  die stärksten des Ausschnitts), ihre Deckkraft steigt linear von 0,45 bei Wahrscheinlichkeit
  0,15 auf 1 ab 0,4. Der Punkt der Zeile hat immer einen Ring, auch ohne den Knopf. Die
  Namensnennung „Thermik © thermal.kk7.ch (CC BY-NC-SA 4.0)“ steht, solange Punkte oder Ring
  zu sehen sind. Folgt die Karte dem eigenen Standort, bewegt sie sich ständig; die Seite
  wartet dann nicht auf Ruhe, sondern liest die Punkte des Ausschnitts spätestens alle **2 s**
  aus dem Bestand, **auch am Boden**. Im Flug geht dabei nichts ins Netz, weil die Sperre „am
  Boden“ jede Anfrage verhindert. Am Boden kann es keine Anfragen in Folge auslösen: Rust
  erweitert jeden Ausschnitt vor der Prüfung nach außen auf ein Raster von **0,05°**
  (`VIEW_GRID_DEG`); eine Karte, die mit dem GPS um Zentimeter zittert, ergibt dasselbe
  Rechteck, und das gespeicherte deckt es. Liegt ein Rand genau auf einer Rasterlinie, kostet
  das Zittern höchstens eine Anfrage mehr, danach keine.

### Bestand und Anfragen (`hotspot_store`)

- Anfragen gibt es nur mit „Thermikpunkte“ an, **am Boden** (Phase „bereit“ oder „gelandet“
  **und** seit **10 s** kein GPS-Fix mit **2 m/s** oder mehr und kein Steigen oder Sinken des
  Varios von **0,7 m/s** oder mehr, gezählt ab dem ersten Messwert irgendeines Sensors) und mit
  Netz; nie im Flug. Fixe braucht die Sperre nicht: Im Haus
  liefert das Telefon kaum welche und keine Geschwindigkeit, und gerade dort sieht man sich
  das Fluggebiet vorher auf der Karte an (ein Fix ohne Geschwindigkeit zählt deshalb nicht als
  Bewegung). Ein erkannter Flug bleibt auch ohne GPS in der Phase „in der Luft“ und damit gesperrt. Ein
  noch nicht erkannter (Sky in der Luft gestartet, der erste Fix fehlt noch; die
  Starterkennung läuft nur mit Fixen) zeigt sich am Vario: Ein Gleitschirm sinkt etwa 1 m/s,
  ein liegendes Telefon zeigt etwa 0. Bekannte Grenzen: Wer ohne Fix länger als 10 s fast ohne
  Steigen und Sinken fliegt, könnte in dieser Zeit eine Anfrage auslösen; und fällt das GPS
  bei einer Autofahrt länger als 10 s aus, gilt Sky als stehend und fragt für den letzten Ort.
  Diese Sperre prüft Rust bei jeder Anfrage selbst. Die Seite ruft `hotspots_tick` sofort auf, wenn ein Status zum
  ersten Mal einen GPS-Fix hat, danach alle **10 s**, solange es einen gibt (am Boden und in
  der Luft: so erreicht der Bestand die Engine, siehe oben), und einmal, wenn „Thermikpunkte“
  eingeschaltet wird. Im Flug fragt `hotspots_tick` deshalb nie an.
- Zwei Auslöser: (1) **am Standort** ein Rechteck von **± 30 km** (`AROUND_HALF_SIDE_M`) mit
  `limit=250`, also die 250 stärksten Punkte der Umgebung; (2) **angesehene Karte**: ein
  Ausschnitt ab Zoom **9** (`MIN_VIEW_ZOOM`), nur mit dem Knopf „Thermik“ an, nach außen auf das
  Raster von 0,05° erweitert (siehe „Karte“ oben; geprüft, angefragt und gespeichert wird das
  erweiterte Rechteck, je Seite höchstens 0,05° größer).
- **Frisch** heißt jünger als **30 Tage** (`FRESH_FOR_S`). Eine Anfrage am Standort ist nur
  nötig, wenn kein frisches Rechteck um einen Standort höchstens **10 km**
  (`REFETCH_DISTANCE_M`) vom jetzigen entfernt liegt. Ein Kartenausschnitt gilt nur dann als
  gedeckt, wenn er ganz in **einem** frischen Rechteck liegt, nicht erst in zweien zusammen
  (dann wird einmal mehr geholt, und das neue Rechteck deckt ihn ab).
- Höchstens eine Anfrage zugleich und eine alle **2 s**. Pausen nach Fehlern: **30 s** ohne
  Netz, **10 min** bei HTTP-Fehler oder unlesbarer Antwort; sie zählen ab Ankunft der Antwort.
  Eine Antwort ohne Punkte zählt als geholt: Eine leere Antwort für die Umgebung sperrt eine
  neue Anfrage dort für **30 Tage**. Wer sicher ist, dass es dort inzwischen Punkte gibt (oder
  die Antwort falsch leer war), hat als Ausweg „Thermik-Speicher leeren“.
- **Weiter gefasste Layer am Standort:** kk7 hat für manche Layer wenige oder keine Punkte (ein
  Wintermorgen im Flachland). Ist der gewählte Layer am Standort geholt und hat weder er noch
  einer seiner Ersatz-Layer einen gespeicherten Punkt höchstens **15 km** vom Standort (der
  Umkreis, in dem die Engine den Layer eines Flugs sucht), fragt der nächste `hotspots_tick`
  dasselbe Rechteck für den ganzen Tag der Jahreszeit an (`jan_all`), und wenn auch das nichts
  in der Nähe bringt, der übernächste für das ganze Jahr (`all_all`): höchstens zwei Anfragen
  mehr je Ort in 30 Tagen, mit derselben Sperre und denselben Pausen. Für angesehene
  Kartenausschnitte gilt das nicht. Am Boden zeigt die Karte den gewählten Layer und, wo er im
  Ausschnitt keine Punkte hat, den ersten Ersatz-Layer mit Punkten dort
  (`HotspotStore::points_shown`); im Flug nur den Layer des Flugs. Die Wahl fällt je
  Ausschnitt: Beim Verschieben kann die Karte deshalb zwischen den wenigen Punkten des
  gewählten Layers und den vielen eines Ersatz-Layers wechseln. Keine Anfrage näher
  als 1° am Pol (Breite über 89°) und keine über den 180°-Meridian.
- Alte Rechtecke werden beim Speichern aufgeräumt, ihre **Punkte bleiben**; gleiche Punkte aus
  mehreren Rechtecken zählen einmal und behalten die neuere Wahrscheinlichkeit. Der Bestand
  liegt in `thermals/hotspots` im Datenordner, wird nie von selbst gelöscht und mit
  „Thermik-Speicher leeren“ gelöscht.

### Nur im Simulator geprüft

Alles oben ist mit Unit-Tests (falsches `Fetch`, erfundenes Gelände) und im Desktop-Selbsttest
mit drei Testpunkten und erfundenem Gelände geprüft (`apps/sky/CLAUDE.md`). Dass nach dem
Ausschalten keine Anfrage folgt, sieht der Selbsttest nur im Flug, wo die Sperre „am Boden“
ohnehin jede Anfrage verbietet; dass Ausschalten und die Sperre am Boden Anfragen verhindern,
beweisen die Unit-Tests von `hotspot_store` (`no_request_unless_enabled_and_standing`,
`the_gate_opens_only_with_both_settings_on_and_standing_still`). Nie gesehen wurden:
Marker und Ring im echten Kartenstil mit Schrift, die Namensnennung von kk7, wenn nur der Ring
zu sehen ist, die Zeit einer Wahl auf dem iPhone mit vollem Bestand (träge Seite, warmes
Telefon), das Verhalten mit und ohne installierte Region, und alle Werte im echten Flug:
Reserve 150 m, Abhaken bei 300 m, Reichweite 15 km, Wahrscheinlichkeit 0,15, die Wechselregel
20 % / 10 s, und ob der Pfeil zu einem Punkt brauchbar ist. Festlegungen ohne Vorbild liegen bei
Claude und sind in der Spezifikation genannt.

## 14. Energieverbrauch: Bausteine je Abschnitt (`core-track`, Modul `energy`)

Entwurf und Entscheidungen: `docs/superpowers/specs/2026-12-20-energieverbrauch-design.md`.
Zuerst steht, was aus den Punkten entsteht (Bausteine), dann, wie daraus mit den Körperdaten die
Zahl wird (Abschnitt „Von den Bausteinen zur Zahl“ am Ende).

### Bausteine

`core_track::section_blocks(Track, params_of)` gibt je Segment zwei Werte zurück
(`EnergyBlocks`), beide schon Stoffwechselenergie über dem Ruhezustand:

- `per_kg_j`: Joule je kg bewegter Masse (Körper, Rad, Zusatzgewicht),
- `fixed_j`: Joule unabhängig von der Masse (Luftwiderstand beim Rad).

Die fertige Zahl ist `per_kg_j · bewegte Masse + fixed_j` (unten). Die Bausteine hängen nur von
den Punkten ab, nicht von den Körperdaten.

Keine Bausteine (`None`) gibt es für Rasten, für Longboard, „Keine Angabe“ und Flüge, für
Rad, MTB und Skitour ohne Zeitstempel, und wenn die Summe eines Abschnitts nicht stimmig ist.
Stimmig (`EnergyBlocks::is_sound`) heißt: beide Werte endlich, `fixed_j ≥ 0` und
`per_kg_j · 110 + fixed_j ≥ 0`. `per_kg_j` darf negativ sein: Auf einer sanften Abfahrt mit dem
Rad schiebt die Schwerkraft (negativer Anteil je kg), während die Luft kostet; jedes zählende
Wegstück erfüllt die Bedingung nach der Bergab-Regel, also auch ihre Summe. Wandern ohne
Zeitstempel rechnet mit allen Wegstücken.

### Wegstücke

Gerechnet wird je Wegstück zwischen zwei Fixen, mit genau den Bausteinen von Abschnitt 1:

- Filter (`filter_segment`), Weg und Höhenprofil des Segments (`SegmentWay`, derselbe wie für
  Distanz und Höhenmeter; Stillstand unter 3 m zählt nicht), Lücken über `max_gap_s` trennen
  (`gap_chunks`, ebenfalls geteilt).
- **Nur Wegstücke in Bewegung**, nach derselben Entscheidung wie die Zeit in Bewegung
  (`moving_intervals`, die auch `moving_time` nutzt; Fenster `move_window_s`). Ein kurzer
  Abfall unter `v_move` zählt mit, ein langer nicht.
- **Lücken** über 30 s zählen nicht (bei der Zeit in Bewegung werden sie geschätzt, hier nicht).
- **Tempo** für Luft und Beschleunigen: wie die Höchstgeschwindigkeit der zeitgewichtete Median
  der Einzelgeschwindigkeiten über `speed_window_s` (10 s), bzw. der Median der
  Dopplergeschwindigkeit, wenn der Empfänger sie meldet. Einzelne falsche Zeitstempel heben es
  nicht an (die Nettoverschiebung tat das an echten Komoot-Tracks bis über 90 km/h).
- **Steigung:** aus dem Höhenprofil des Abschnitts, geglättet wie für die Höhenmeter
  (`ele_smooth_m`), als Höhenunterschied über ein Fenster von mindestens 30 m Weg um die Mitte
  des Wegstücks (an den Enden des Profils kürzer). Ohne Höhen: Steigung 0.
- **Höhe** für die Luftdichte: das geglättete Profil in der Mitte des Wegstücks, ohne Höhen
  0 m.
- Die gerade Linie, die nach einer Rast zur Distanz kommt (Abschnitt 1), zählt hier nicht.

### Wandern

Gehkosten nach Minetti u. a. 2002 (J Appl Physiol 93: 1039), Steigung `i` begrenzt auf
−0,45 … +0,45:

```
C(i) = 280,5·i⁵ − 58,7·i⁴ − 76,8·i³ + 51,9·i² + 19,6·i + 2,5     [J/(kg·m)]
W(i) = 1,10 · C(i)                          für i ≥ 0
W(i) = 1,10 · max(C(i), 0,65 · C(0))        für i < 0
per_kg_j += W(i) · d          fixed_j = 0
```

- **Boden bergab** `HIKE_DOWNHILL_FLOOR = 0,65`: bergab nie weniger als 65 % der Kosten in der
  Ebene (1,625 J/(kg·m)). Minetti ist eine Laufbandkurve; ihr Minimum (etwa 1,0 J/(kg·m) bei
  −12 %, 40 % der Ebene) liegt weit unter dem, was ein Abstieg auf einem Bergweg kostet. Der Boden
  greift etwa zwischen −6 % und −25 %; steiler steigt die Kurve wieder über ihn und gilt selbst.
- **Geländefaktor** `HIKE_TERRAIN_FACTOR = 1,10` auf alles (echte Wege statt Laufband).
- Beides nur für Wandern (`hiking_cost`); die Skitour rechnet mit `walking_cost`, also der reinen
  Kurve.
- Vom Nutzer nach dem Abschluss-Review entschieden (2026-12-20). Beispiele (Tests in
  `energy.rs`): 5 km eben, 70 kg: rund 230 kcal netto. 5 km mit +12 % und 5 km mit −12 %, 80 kg
  + 8 kg Last: rund 820 kcal (vorher 680), davon der Abstieg rund 190 kcal (vorher 106). Gegen
  Feldwerte nach Pandolf mit Abstiegskorrektur und Geländefaktor 1,2 (rund 940 kcal) und das
  Compendium (rund 850–1100 kcal) liegt die Zahl für Wanderungen damit immer noch eher zu niedrig
  als zu hoch.

Last zählt wie Körpermasse (übliche Näherung bis etwa ein Drittel des Körpergewichts).

### Skitour

Die gröbste der vier Schätzungen, keine eigene Studie dahinter:

- Steigung ≥ −3 %: Gehformel `C(i)` (ohne Boden und Geländefaktor des Wanderns) × 1,3 (Schnee,
  Ski an den Füßen).
- Steigung < −3 % (Abfahrt): nach Zeit, 4,65 J je kg und Sekunde (etwa 4 MET über Ruhe).

Alles in `per_kg_j`; die Ausrüstung gehört ins Zusatzgewicht.

### Rad und MTB

Mechanische Arbeit je Wegstück (Länge `d`, Dauer `dt`, Tempo `v₁`, `v₂` an seinen Enden,
`v` ihr Mittel), Steigung begrenzt auf −0,25 … +0,25:

```
masse_j_je_kg = g·(Crr + i)·d + Δkin                       g = 9,81 m/s²
luft_j        = 0,5 · ρ · CdA · v² · d                     ρ = 1,225 · exp(−Höhe / 8400 m)
```

- **Beschleunigen (`Δkin`)**: die Zunahme von v²/2 auf dem Wegstück, aber mit Hysterese wie
  bei den Höhenmetern: Ein Anstieg zählt erst, wenn das Tempo 3 m/s (10,8 km/h) über dem
  letzten Tiefpunkt liegt, dann ganz (vom Tiefpunkt an); jeder weitere Höchstwert zählt sofort.
  Ein neuer Tiefpunkt gilt erst nach einem Abfall um ebenso viel. Anfahren nach einem Halt
  zählt so voll, das Zittern eines verrauschten Tempos um ein gleichmäßiges nicht. Ohne
  Hysterese machte GPS-Rauschen (σ 2–4 m) auf einer gleichmäßigen Fahrt 26–41 % des
  `per_kg_j` aus; jetzt unter 3 % (Test `gps_noise_on_a_steady_ride_adds_little_kinetic_energy`).
  Zehn Halte aus 18 km/h werden zu 91–104 % gezählt (`stop_and_go_counts_its_accelerations`).
  Kleine Tempowechsel unter 3 m/s zählen nicht (eher zu wenig als zu viel).
- **Bergab-Regel:** Ist `masse_j_je_kg · 110 kg + luft_j ≤ 0`, rollt das Rad von selbst; das
  Wegstück zählt gar nicht. Sonst zählen beide Anteile voll, auch ein negativer Anteil je kg.
  Ab 110 kg bewegter Masse kann ein Wegstück geringfügig negativ beitragen (hingenommen);
  `section_energy` schneidet die Nettozahl eines Abschnitts bei 0 ab.
- Stoffwechsel = mechanisch / (0,97 Antrieb · 0,24 Wirkungsgrad).
- **Tretanteil:** je zählendes Wegstück 1,2 J je kg und Sekunde dazu (Beine bewegen ohne Last,
  etwa 1 MET, wie in der ACSM-Radformel).
- `per_kg_j += masse_j_je_kg / 0,2328 + 1,2 · dt`, `fixed_j += luft_j / 0,2328`.

| | Crr | CdA |
|---|---|---|
| Rad (Trekking) | 0,008 | 0,55 m² |
| MTB | 0,015 | 0,60 m² |

Zum Vergleich (Tests in `energy.rs`): 10 km eben mit 18 km/h, 89 kg bewegt, ergeben rund
210 kcal netto; 5 km eben zu Fuß 13 750 J je kg (70 kg: rund 230 kcal).

### Zwei Sätze, Speichern und Nachrechnen

- Wie bei Auf- und Abstieg gibt es je Abschnitt einen Satz aus den Empfängerhöhen
  (`energy`, `tour_values` füllt ihn) und einen aus den Geländehöhen (`dem_energy`,
  `TourSections::set_terrain`). Gerechnet wird mit dem Geländesatz, wenn es ihn gibt
  (`SectionValues::blocks`).
- Beide Felder sind optional und fehlen im JSON, wenn leer; Werte von Regelversion 1 lesen
  sich ohne sie. `SECTION_RULES_VERSION` ist 2.
- `TourSections::upgrade` bringt Werte von Version 1 auf 2: setzt nur `energy` und `v`, alle
  übrigen Werte (auch die Geländewerte) bleiben. `needs_upgrade` sagt, ob das geht (ältere
  Version, je Segment ein Eintrag). `add_terrain_energy` füllt nur fehlende Geländesätze;
  `lacks_terrain_energy` meldet Abschnitte mit Geländewerten und GPS-Satz, aber ohne
  Geländesatz.

### Vom Baustein zur Zahl

`section_energy` und `tour_energy` machen aus den Bausteinen, den Körperdaten (`BodyProfile`)
und dem Zusatzgewicht die Zahl. Es sind reine Funktionen; die fertige Zahl wird nirgends
gespeichert.

```
netto_j  = max(0, per_kg_j · bewegte_masse_kg + fixed_j)
brutto_j = netto_j + grundumsatz_w · gesamtzeit_s
```

- Bewegte Masse: Körpergewicht + Zusatzgewicht, bei Rad und MTB zusätzlich das Radgewicht
  (Vorgabe 14 kg). Das Körpergewicht ist das am Tag des Abschnittsbeginns gültige (letzter
  Eintrag des Gewichtsverlaufs, dessen Tag nicht nach dem Beginn liegt; davor und ohne Zeit
  der erste).
- Grundumsatz nach Mifflin-St Jeor: `10·kg + 6,25·cm − 5·Alter + s` kcal je Tag mit `s = +5`
  (männlich), `−161` (weiblich), `−78` (keine Angabe), umgerechnet in Watt (1 kcal = 4184 J).
  Alter = Jahr (UTC) des Abschnittsbeginns − Geburtsjahr; ohne Zeit das Jahr des ersten
  Gewichtseintrags. Der Grundumsatz rechnet mit dem Körpergewicht allein und ist nie kleiner
  als 0 (bei den kleinsten und ältesten erlaubten Angaben ergäbe die Formel weniger).
- Rast: netto 0, brutto nur Grundumsatz über die Gesamtzeit.
- Kein Wert (`None`, nicht 0) ohne vollständige Körperdaten (Geburtsjahr, Größe, ein Gewicht),
  bei Aktivitäten ohne Modell (Longboard, „Keine Angabe“) und bei einem Abschnitt ohne
  Bausteine.
- Tour: `total` ist die Summe aller Abschnitte mit Wert, `None`, wenn kein Abschnitt außer
  Rasten einen hat. `partial` heißt: ein solcher Abschnitt hat keinen Wert, ein anderer schon.
- Anzeige: `kcal = J / 4184`; `round_kcal` rundet auf 10, ab 1000 auf 50; `round_kj` auf 10,
  ab 5000 auf 100.
- Körperdaten: Eingaben außerhalb von Geburtsjahr 1900–laufendes Jahr, Größe 80–250 cm,
  Gewicht 20–300 kg, Radgewicht 0–50 kg weist `BodyProfile::apply` ab. `merged` vereinigt zwei
  Stände (je Tag gewinnt das spätere `changed_ms`, die vier Felder vom späteren
  `fields_changed_ms`) und ist kommutativ und idempotent.

### An der Tour

`App::tour_energy` (und `TrackDetail::energy`) rechnet die Zahl einer Tour bei jedem Aufruf aus
den gespeicherten Abschnittswerten, den Körperdaten des Kontos und dem Zusatzgewicht der Tour;
Punkte braucht es nicht. Der Zustand (`EnergyStatus`) sagt, warum es keine Zahl gibt, in dieser
Reihenfolge:

- `not_counted`: aus einer Nachricht übernommen und nicht in der eigenen Statistik.
- `no_model`: kein Abschnitt außer Rasten hat ein Modell (Longboard, „Keine Angabe“, Flug).
  Passen die Werte nicht zu den Abschnitten, entscheidet die Sportart der Tour.
- `no_body`: Körperdaten fehlen, sind unvollständig oder nicht lesbar.
- `waiting`: kein Abschnitt mit Modell hat schon Bausteine, und sie kommen noch: Die Werte
  sind nach älteren Regeln (Version unter `SECTION_RULES_VERSION`) oder passen nicht zu den
  Abschnitten (Punkte noch nicht da).
- `unavailable`: die Werte sind nach den aktuellen Regeln, aber kein Abschnitt mit Modell hat
  Bausteine, und es kommen auch keine (eine Rad-Tour ohne Zeiten).
- `value`: netto und brutto in kcal, netto in kJ, je Abschnitt netto in kcal (Rasten ohne
  eigenen Wert), alles gerundet; `partial` wie bei `tour_energy`.

`asks_load` sagt, ob die Zeile für das Zusatzgewicht erscheint (ein Abschnitt hat ein Modell und
die Tour zählt). `App::set_tour_extra_load` setzt es (0 heißt keins, über 100 kg abgewiesen) als
Änderung der Tour.

### In der Statistik

Die Statistik (`core-app`, `statistics`; Summen in `core-stats`) rechnet mit derselben Funktion wie
die Tour: je Abschnitt `section_energy` mit den Körperdaten des Kontos und dem Zusatzgewicht der
Tour, aus den gespeicherten Bausteinen, ohne Punkte oder Segmente zu lesen. Die Summe über Touren,
Abschnitte und Sportarten läuft über die **ungerundeten** netto-Werte; gerundet (`round_kcal`) wird
erst die fertige Summe. Für eine einzelne Tour ist das dieselbe Zahl wie `App::tour_energy`. Kein
Wert, wenn keine Tour des Zeitraums einen hat (`None`, nicht 0); ohne vollständige Körperdaten
fehlt er überall, und die Kachel sagt „Körperdaten fehlen“. „ohne N Touren“ zählt Touren (nicht
Abschnitte) des Zeitraums mit einem Abschnitt ohne Wert (Longboard, „Keine Angabe“, Rad ohne Zeiten);
Rasten zählen nicht, und Touren, die noch berechnet werden, stehen schon im Hinweis darüber. Aus
einer Nachricht übernommene Touren zählen nur mit „zählt“ und dann mit den eigenen Körperdaten.
Energie steht nicht in Rekorden und Meilensteinen. Die Zahl wird nirgends gespeichert.

### Bekannte Grenzen

- Rollen ohne Treten zählt 0. Wind, Untergrund und Windschatten kennt die Rechnung nicht; sie
  liegt beim Rad deshalb eher unter als über den üblichen Tabellenwerten.
- Der Beschleunigungsanteil ist an synthetischem Rauschen und zwei echten Komoot-Touren
  geprüft (`fixtures/gpx/real`, ohne Doppler, Höhen entfernt): Sylvensteinsee 19 % (vorher
  45 %), Rottach-Egern–Obergries 7 % (vorher 20 %). Wie viel davon echtes Anfahren ist, lässt
  sich an diesen Tracks nicht trennen; Fahrten aus Trail mit Doppler stehen noch aus.
- Lücken über 30 s und die Linie nach einer Rast fehlen in den Bausteinen.
