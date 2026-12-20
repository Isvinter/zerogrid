# ZeroGrid Sky

Teil von [ZeroGrid](../README.md).

Sky ist ein Flugcomputer für Gleitschirme auf dem iPhone: Vario mit Ton, Aufzeichnung, Flugkarte
und Hilfen für Thermik und Landung. **Sky ist kein zertifiziertes Instrument** und ersetzt weder
Luftfahrtkarten noch NOTAMs noch den eigenen Blick. Vieles ist bisher nur am Boden, in Tests und
im Simulator geprüft und kaum im Flug; die Werte sind als Hilfe gedacht, nicht als Entscheidung.

Die App hat vier Seiten: **Instrumente**, **Karte**, **Flüge** und **Einstellungen**. „Start“ auf
„Instrumente“ schaltet das Vario ein, „Stopp“ beendet die Sitzung. Vario, Ton und Aufzeichnung
laufen bei gesperrtem Bildschirm weiter; dafür braucht Sky die Standortberechtigung „Immer“
(fehlt etwas, sagt es die Assistenzzeile).

- **Vario und Ton:** Der Steigwert kommt aus Luftdruck und Beschleunigung. Steigton ab +0,2 m/s,
  Sinkton ab −2,5 m/s, dazwischen Stille; Schwellen, Lautstärke und Dämpfung sind einstellbar.
  Der Ton spielt trotz Stummschalter und mischt sich mit anderen Apps. Mit „Ton erst ab Start“
  (Vorgabe an) bleibt er am Boden stumm.
- **Instrumente:** Steigwert, Höhe, Tempo, Kurs, Gleitzahl über Grund und Wind. Den Wind schätzt
  Sky aus geflogenen Kreisen, die Sterne daneben sagen, wie sicher die Schätzung ist. Zwischen
  Vario und Kacheln steht die **Assistenzzeile** mit dem gerade Wichtigsten (siehe unten).
- **Start und Landung** erkennt Sky selbst: Start ab 20 m über dem Gelände einer installierten
  Region, gezählt ab der Höhe, die im Stand gemessen wurde; ohne Gelände ab 15 km/h. Landung nach
  30 s Ruhe am Boden (ohne Gelände 60 s). Eine Sitzung kann mehrere Flüge enthalten. Sky zeigt dazu
  „Bereit“, „In der Luft“ oder „Gelandet“. Bekannte Grenzen: In der
  Seilbahn entsteht ein Scheinflug, und wo GPS-Höhe und Geländemodell 20 m und mehr
  auseinanderliegen, wird die Landung nicht erkannt; der Flug endet dann mit „Stopp“.
- **Aufzeichnung:** Jeder Flug wird eine IGC-Datei (1 Punkt je Sekunde, alle 10 s gesichert) im
  Ordner `flights`, sichtbar in der App „Dateien“. Die Dateien sind nicht signiert, also nichts
  für Wettbewerbe oder Rekorde. „Flüge“ listet sie, „Statistik“ dort zählt sie zusammen (siehe
  [Statistik](BASE.md#statistik)).
- **Karte:** die Flugkarte aus installierten Regionen, ohne Netz, hell oder dunkel (echtes Schwarz
  für OLED), mit Stromleitungen, Seilbahnen, Start- und Landeplätzen, dem eigenen Weg und dem
  Landepunkt. Regionen lädt Sky von Base im WLAN oder vom eigenen Server (siehe
  [Offline-Karten](BASE.md#offline-karten)). Ohne Region zeigt Sky eine Online-Karte, aber kein
  Gelände: Dann fehlen Landepunkt und Thermikpunkte, und Start und Landung gehen nach der
  Geschwindigkeit.
- **Landepunkt:** Mit der aktuellen Gleitzahl rechnet Sky, wo der Schirm in Flugrichtung das
  Gelände erreicht, zeigt ein Kreuz auf der Karte und Richtung und Entfernung in der
  Assistenzzeile.
- **Lufträume:** „Lufträume aktualisieren“ lädt die gewählten Länder von openAIP (CC BY-NC 4.0,
  nur auf Knopfdruck). Die Karte zeigt sie, ein Tipp listet die Lufträume an der Stelle. Im Flug
  warnt Sky in zwei Stufen (Vorwarnung, Alarm) mit Ton und Banner; Abstände und Vorwarnzeit sind
  einstellbar. Die Daten sind zum Lernen gedacht, maßgeblich bleiben die amtlichen Karten.
- **Thermikkarte:** Der Knopf „Thermik“ auf der Karte legt die Thermikkarte von
  [thermal.kk7.ch](https://thermal.kk7.ch) halb durchsichtig darüber (Vorgabe aus). Den Layer
  wählt Sky nach Jahreszeit und Tageszeit oder man legt ihn fest. Kacheln, die einmal zu sehen
  waren, bleiben auf dem Gerät und sind danach ohne Netz da.

## Thermikassistent

Unter „Einstellungen → Thermikassistent“ ein- und ausschaltbar.

- **Beim Kreisen** ersetzt ein Kreisbild die Kacheln Tempo, Kurs und Gleitzahl: ein Punkt je
  GPS-Messung des letzten Kreises, groß bei starkem Steigen, hohl bei Sinken, die Flugrichtung oben,
  ein Pfeil zum Schwerpunkt des Steigens. Die Assistenzzeile sagt „Verlagern“ mit Pfeil oder
  „Zentriert · Ø +1,4“. Wie lange das Bild nach dem Kreisen bleibt, ist einstellbar (10 bis 60 s).
- **Nach dem Kreisen** zeigt die Zeile den Weg zurück, etwa „Bart +1,8 · 240 m“ mit Pfeil, für
  die eingestellte Zeit (2, 5 oder 10 Minuten, oder aus). Die Bärte des Flugs stehen als Punkte
  mit ihrem mittleren Steigen auf der Karte.
- **Thermikpunkte** (eigener Schalter, Vorgabe aus): Orte, an denen laut kk7 oft Thermik steht.
  Die Zeile zeigt den nächsten Punkt, den der Schirm mit Reserve erreicht, etwa „Thermik 1,8 km“
  mit Pfeil; auf der Karte hat er einen Ring. Gerechnet wird mit der gemessenen Gleitzahl je
  Richtung und dem Wind, nie besser als ein Schulschirm, mit der eingestellten Reserve über dem
  Punkt (Vorgabe 150 m) und einer Gleitbahn mindestens 50 m über dem Gelände. Was Sky nicht sicher
  rechnen kann, zeigt es nicht.
- **Umschalten:** Gibt es mehrere Zeilen (Bart, Thermik, Landepunkt), steht „⇄“ in der Zeile,
  und ein Tipp wechselt reihum. Der Landepunkt ist so immer einen Tipp entfernt.

**Wann Sky die Thermikpunkte holt:** nur am Boden und nie im Flug. Mit laufendem Vario holt Sky
einmal die Umgebung des Standorts (30 km in jede Richtung) und dazu die Ausschnitte, die man sich
mit „Thermik“ auf der Karte ansieht. Die Punkte bleiben 30 Tage auf dem Gerät. Wer in einem
Fluggebiet ohne Netz startet, sieht sich die Gegend also vorher zu Hause auf der Karte an oder
startet das Vario einmal dort, wo es Netz gibt. „Thermik-Speicher leeren“ löscht Kacheln und
Punkte. Die Daten von kk7 stehen unter CC BY-NC-SA 4.0 (nur nicht-kommerziell); Quelle und
Regeln: [docs/DATENQUELLEN.md](DATENQUELLEN.md).

## 3D-Replay

Ein gespeicherter Flug läuft noch einmal in 3D über dem Gelände ab, wie in Base (siehe
[3D-Replay in Base](BASE.md#3d-replay)).

- **Knopf:** „Flüge“ → Flug antippen → „Ansehen“ zeigt ihn auf der Karte; im Kasten mit dem Flug
  steht „3D“. Geht es nicht, steht der Grund kurz an der Stelle des Titels: „Während der Aufzeichnung
  nicht möglich“ (das Vario läuft), „Dieser Flug hat keine Höhen“ oder „Hier sind keine Höhendaten
  installiert“ (unter dem Flug liegt keine installierte, eingeblendete Region).
- **Leiste** unten über der Karte: „Abspielen“/„Anhalten“, Tempo (Tippen wechselt 1×, 5×, 10×,
  30×, 60×, 120×; Vorgabe 10×), der Schieber für die Stelle im Flug, „Verfolgen“/„Frei“ und × zum
  Schließen. Darunter die Werte der Stelle: Uhrzeit, Höhe, Höhe über Grund, Steigen/Sinken,
  Geschwindigkeit über Grund. Am Ende hält es an; „Abspielen“ beginnt dann wieder vorn.
- **Gesten:** Ein Finger verschiebt die Karte und schaltet auf „Frei“; der Schirm fliegt dann durchs
  Bild. Zwei Finger zoomen, drehen und kippen; bei „Verfolgen“ bleibt der Schirm dabei in der Mitte.
  „Verfolgen“ holt ihn zurück in die Mitte, mit dem Zoom, den du zuletzt hattest.
- **Linie:** Die Linie in der Luft ist der geflogene Weg, nach Steigen gefärbt (blau Sinken, hell um
  null, rot Steigen); der kommende Teil ist blass, ein weißes Lot führt vom Schirm zum Boden. Die
  Linie des Flugs auf dem Boden bleibt in ihrer Farbe, ist während des Replays aber dünn und halb
  durchsichtig.
- **„ca. … ü. G.“:** die Höhe über Grund als Schätzwert. GPS- und Druckhöhe liegen oft Dutzende
  Meter neben dem Höhenmodell; Sky gleicht die Linie an Start und Landung an das Gelände an, wie
  Base (Einzelheiten unter [3D-Replay in Base](BASE.md#3d-replay)). Ohne Höhendaten steht „– ü. G.“.
- **Während des Replays** fehlen der eigene Standort, der Kasten mit Steigen und Höhe oben
  links, „Folgen“, „Thermik“ (auch die Thermikkarte ist dann verborgen, damit nichts aus dem Netz
  geladen wird), Windbox und Landepunkt-Hinweis; ein Tipp auf die Karte listet keine Lufträume. Geht Sky in den Hintergrund
  (Bildschirm gesperrt, andere App), hält das Replay an.
- **Schließen:** mit ×, mit einem anderen Reiter (das Replay gehört zur Seite „Karte“; wer zu
  „Instrumente“ wechselt, um „Start“ zu drücken, hat es damit schon geschlossen) oder mit einem
  anderen Flug. Danach ist die Karte wie vorher: flach, nach Norden, mit dem Ausschnitt des
  Flugs; eigener Standort und „Folgen“ wie vor dem Öffnen.
- **Mit laufendem Vario** gibt es kein Replay: „3D“ sagt dann „Während der Aufzeichnung nicht
  möglich“.
- **Akku:** Das Abspielen zeichnet die Karte in 3D und kostet spürbar Akku und Wärme. Steht das
  Replay still, zeichnet Sky nichts neu.

## Netz, Daten und Bau

- **Ohne Netz** gehen Vario, Aufzeichnung, Karte aus Regionen, Lufträume, Warnungen und alle
  Rechnungen. **Netz brauchen** nur das Laden von Regionen, Lufträumen, Thermikkacheln und
  Thermikpunkten, das Senden an Base und der Abgleich mit dem Server.
- **Flüge weitergeben:** direkt an Base im WLAN (siehe
  [Touren von Trail empfangen](BASE.md#touren-von-trail-empfangen), „Flüge von Sky“) oder über ein Konto
  am eigenen Server (siehe [Abgleich](SERVER.md#abgleich)). Beides nur, während das Vario gestoppt ist.
- **Wie gerechnet wird:** [docs/ALGORITHMEN.md](ALGORITHMEN.md), Abschnitte 8 (Gleitzahl,
  Landepunkt, Wind), 9 (Start und Landung), 10 (Thermikkarte), 12 (Thermikassistent) und 13
  (Thermikpunkte).
- **Bauen und testen:** Sky ist eine Tauri-App (Rust, Oberfläche in HTML und JavaScript). Der Bau
  für das iPhone geschieht auf einem Mac, siehe [docs/sky/ios-test.md](sky/ios-test.md). Auf
  dem Desktop läuft Sky nur als Entwicklungswerkzeug mit einem simulierten Flug; Aufbau, Befehle
  und Selbsttests stehen in [apps/sky/CLAUDE.md](../apps/sky/CLAUDE.md).
