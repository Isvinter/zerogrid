# Übergabe Thermikassistent (Sky) an den Mac

Stand: 2026-12-18 · Branch `feature/sky-thermikassistent` (von `main`) · Plan
`docs/superpowers/plans/2026-12-18-thermikassistent.md` · Entwurf
`docs/superpowers/specs/2026-12-18-thermikassistent-design.md` · Rechenweg
`docs/ALGORITHMEN.md`, Abschnitt 12

Der Thermikassistent ist erst fertig, wenn Sky auf dem Mac gebaut ist, die Prüfliste am iPhone durch
ist und er in einem echten Thermikflug probiert wurde. Gemerged wird erst nach dem Mac und dem
iPhone; der Flug kann danach kommen.

## Vorbereitung

- **Nur Sky ändert sich** (Rust der App, `flight-core`, `vario-engine`, `sensor-sim`, Oberfläche).
  Server, Base und Trail bleiben, wie sie auf `main` sind; nichts davon muss neu gebaut werden. Am
  Swift-Teil von Sky ändert sich nichts.
- **Keine Migration.** Drei neue Einstellungen (`assistant_enabled`, `circle_view_hold_s`,
  `thermal_return_min`) kommen mit ihren Vorgaben dazu, wenn sie in der Datei fehlen; alle anderen
  Werte, Kopplung, Konto, Regionen und Flüge bleiben. Die Bärte eines Flugs werden nicht
  gespeichert. Ein Zurück auf `main` geht jederzeit (`main` überliest die drei Zeilen).
- **Der Branch muss auf GitHub sein**, sonst findet ihn der Mac nicht. Wann er hochgeladen wird,
  entscheidest du. Auf dem **Linux-Rechner** im Terminal:

  ```sh
  cd ~/Coding/zerogrid-sky-thermik
  git push -u origin feature/sky-thermikassistent
  ```

- Das Repository ist öffentlich: in Fehlerberichten und Bildschirmfotos keine echten Namen,
  Adressen oder Schlüssel, keine Karte mit dem Wohnort.

## Was unter Linux geprüft wurde und was nicht

**Geprüft (Linux):**

- `cargo fmt`, `cargo clippy` und `cargo test` für den Workspace ohne `vario-app` und
  `tauri-plugin-vario-sensors`; dazu `cargo test -p vario-app` und
  `node --test apps/sky/ui/tests/*.test.js` (Assistenzzeile, Kreisbild, Kartenpunkte).
- **Unit-Tests gegen synthetische Flüge mit einem Bart** (`sensor-sim`, `Thermal`: ein Steigfeld,
  das mit dem Wind zieht): Kreisen mit Pausen und Richtungswechsel, Pfeil zum Kern bei Wind und
  ohne, mit 0 s bis 5 s Dämpfung (bei 10 s „Zentriert“ oder ein Pfeil nach Osten), „Zentriert“,
  GPS-Lücken, Haltezeit, Bärte merken und versetzen, „Zurück zum Bart“.
- **Nach der Schlussprüfung dazu:** S-Kurven nach einem Kreis halten das Bild nicht mehr fest
  (ein Wiedereindrehen in der Haltezeit ist bis 270° nur vorläufig); ohne Windschätzung nimmt
  der Assistent die Drift aus seinem eigenen letzten Kreis (Pfeil in 4 und 6 m/s Wind höchstens
  2,2° neben dem Kern, auch in der Engine, solange die Kachel Wind noch leer ist); bei GPS-Ausfall
  oder 2D-Fix verschwindet der Pfeil (bei Ausfall nach 3 s, bei 2D-Fix sofort) und das Bild
  nach der Haltezeit, danach beginnt
  der Assistent von vorn. Regeln: `docs/ALGORITHMEN.md`, Abschnitt 12.
- **Desktop-Selbsttest** nur auf Linux (WebKitGTK), in Wegwerf-Ordnern, mit 150 s, 300 s,
  150 s dunkel und 450 s, jeweils ohne Skriptfehler. Der erste Bart des simulierten Flugs ist
  jetzt ein Steigfeld (Kern 20 m östlich der Kreismitte, 2 m/s). Neu im Bericht:
  `thermal: view … | shift … | hold … | back … | tiles hidden … | map points <n> | circle svg dots <n>`
  (was im Flug zu sehen war), `assist thermal: …` und `assist thermal as expected: ja` (die drei
  Zeilen mit gesetztem Zustand), `assistant: off … -> on … | … -> reset hold 20 s back 5 min …`
  (die Unterseite), `banner with circle: clear ja | …` (Luftraumwarnung und Kreisbild zugleich,
  mit gesetztem Zustand: Der Balken verdeckt weder Kreis noch Höhe, Wind oder Steigwert). Ab
  150 s endet der Lauf mit einem Fehler, wenn Kreisbild, „Verlagern“ oder die versteckten Kacheln
  fehlen; ab 300 s auch Haltezeit, die danach zurückgekehrten Kacheln (`tiles back`), „Zurück zum
  Bart“ oder ein Kartenpunkt; in jedem Lauf bei `banner with circle: clear nein`.
- Das Aussehen des Kreisbilds nur als Bild aus Chromium mit Platzhalterdaten (375 × 667 px, hell
  und dunkel) und im Selbsttest unter WebKitGTK.

**Nicht geprüft, nur am Mac, auf dem iPhone oder im Flug möglich:**

- **Der iOS-Build** und alles in WebKit am iPhone: ob das Kreisbild dort so groß wie möglich
  steht und Höhe und Wind darunter sichtbar bleiben, hell und dunkel.
- **„Stopp“ beim Kreisen:** Das Bild nimmt den Platz der Kacheln. „Stopp“, die Zeile der
  Aufzeichnung und die Infozeile liegen dann unter dem sichtbaren Teil von „Instrumente“ und
  brauchen ein Scrollen. Ob das im Flug stört oder das Bild kleiner werden soll, ist offen.
- **Die Bärte auf der Karte** (schwarzer Punkt mit weißem Rand, die Zahl ist breiter als der
  Punkt, liegen unter Track und Landekreuz): Niemand hat sie bisher angesehen, weder hell noch
  dunkel. Die Zahl erscheint nur mit einem Kartenstil mit Schrift (Glyphen); der Ersatzstil zeigt
  Punkte ohne Zahl.
- **Der Hinweis am Kartenrand zum Landepunkt** (`#landing-hint-arrow`) benutzt noch das Zeichen ▲.
  In der Assistenzzeile wurde es durch einen gezeichneten Pfeil mit Schaft ersetzt, weil ▲ schräg
  gedreht wie eine andere Richtung aussah. Am Kartenrand wurde nichts geändert: prüfen, ob es dort
  schräg falsch gelesen wird.
- **Alles im echten Flug:** Unbekannt sind der eigene Verzug des Barometers im iPhone und wie spät
  das iPhone seine GPS-Punkte liefert. Beides verschiebt die Punkte im Bild und kann den Pfeil
  drehen. Ebenso offen: ob 20 s „Kreisansicht bleibt“ und 5 min „Zurück zum Bart“ passen.

## Was neu ist

- **Kreisbild:** Beim Kreisen (ab 270° in eine Richtung, nur in der Luft) ersetzt auf
  „Instrumente“ ein Bild des letzten Kreises die Kacheln Tempo, Kurs und Gleitzahl; der große
  Steigwert, die Assistenzzeile, Höhe und Wind bleiben. Ein Punkt je GPS-Punkt: groß bei starkem
  Steigen, klein bei schwachem, hohl bei Sinken. Die Flugrichtung zeigt nach oben, das Dreieck ist
  der eigene Ort, der Pfeil zeigt von der Kreismitte dorthin, wohin der Kreis verlagert werden
  sollte. Nur Schwarz auf Weiß (dunkel: Weiß auf Schwarz).
- **Aufrichten beendet das Kreisen nicht:** Pausen im Drehen bis 8 s zählen weiter als Kreisen.
  Nach dem Kreisen bleibt das Bild die eingestellte Zeit eingefroren stehen (Vorgabe 20 s), dann
  kommen die Kacheln zurück.
- **Assistenzzeile:** beim Kreisen „Verlagern“ mit Pfeil (ohne Meterzahl) oder
  „Zentriert · Ø +1,4“; nach dem Kreisen „Bart +1,8 · 240 m“ mit Pfeil zum zuletzt gekreisten Bart
  (ab 50 m, bis 5 min nach dem letzten Kreis darin). Der Pfeil der Zeile hat jetzt einen Schaft.
- **Karte:** Jeder Bart des Flugs ist ein Punkt mit seinem mittleren Steigen als Zahl. Er zieht
  mit dem geschätzten Wind, verblasst mit dem Alter und verschwindet nach 30 min. Unabhängig vom
  Knopf „Thermik“.
- **Einstellungen → „Thermikassistent“** (neue Zeile in der Gruppe Fliegen): Ein/Aus (Vorgabe
  Ein), „Kreisansicht bleibt“ 10/20/30/60 s (Vorgabe 20 s), „Zurück zum Bart“ Aus/2/5/10 min
  (Vorgabe 5 min), „Standardwerte“. Aus schaltet Bild, Zeile und Kartenpunkte ab und vergisst die
  Bärte des Flugs.
- **Dämpfung:** Mit hoher Dämpfung unter „Vario und Ton“ werden die Unterschiede im Steigen rund
  um den Kreis flach, und die Zeile sagt nur noch „Zentriert“. Im Simulator ließ ein Bart mit
  3 m/s im Kern bei 10 s Dämpfung nur 0,30 m/s Unterschied übrig; für einen Pfeil braucht es
  0,5 m/s. **Mit einer hohen Dämpfung gibt die Zentrierhilfe keine Empfehlung.**

## Schritte am Mac

Alles im **Terminal des Macs**, im Ordner des Repositorys.

1. **Branch holen:**

   ```sh
   cd ~/Coding/zerogrid
   git fetch
   git checkout feature/sky-thermikassistent
   ```

   Kennt Git den Branch nicht, fehlt er noch auf GitHub (siehe Vorbereitung).

2. **Tests:**

   ```sh
   cargo test -p vario-app
   cargo test -p flight-core -p vario-engine -p sensor-sim
   node --test apps/sky/ui/tests/*.test.js
   ```

   Alle müssen mit `ok` bzw. `fail 0` enden.

3. **Desktop-Selbsttest.** Während er läuft, das Fenster nicht anklicken. Der erste Lauf dauert
   gut 3 min, der zweite gut 5 min, der dritte gut 8 min:

   ```sh
   cargo build -p vario-app
   HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=150 target/debug/vario-app; echo "Ende: $?"
   HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=300 target/debug/vario-app; echo "Ende: $?"
   HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=450 target/debug/vario-app; echo "Ende: $?"
   ```

   Jeder Lauf muss mit `Ende: 0` aufhören. Steht dort `Ende: 1`, nennt die Zeile
   `smoke test: the thermal assistant did not show: …` davor, was fehlte, oder
   `smoke test: the warning banner and the circle picture overlap …`.

4. **iOS bauen und installieren** (iPhone per Kabel, entsperrt; Einzelheiten:
   `docs/sky/ios-test.md`, Abschnitt 3). Als Update über die installierte App, die Daten bleiben:

   ```sh
   (cd apps/sky/src-tauri && cargo tauri ios build --debug --target aarch64 --ci)
   xcrun devicectl list devices
   xcrun devicectl device install app --device <UDID aus der Liste> "apps/sky/src-tauri/gen/apple/build/arm64/ZeroGrid Sky.ipa"
   ```

### Erwartet im Selbsttest

Unter Linux mit leerem HOME gesehen (die Zahlen der Punkte können am Mac etwas abweichen):

- `VARIO_SMOKE_RUN_S=150`: `thermal: view ja | shift ja | hold nein | back nein | tiles hidden ja | tiles back nein | map points 1 | circle svg dots 20`
  (bei 150 s wird noch gekreist: keine Haltezeit, kein „Zurück zum Bart“, keine zurückgekehrten
  Kacheln).
- `VARIO_SMOKE_RUN_S=300`: `thermal: view ja | shift ja | hold ja | back ja | tiles hidden ja | tiles back ja | map points 1 | circle svg dots 28`
  (die Kacheln sind zwischen dem Ende der Haltezeit und dem zweiten Bart, etwa 280 s bis 295 s,
  wieder da).
- `VARIO_SMOKE_RUN_S=450`: dieselbe Zeile wie bei 300, dazu wie bisher `takeoff detected: yes`,
  `flight phase: airborne · 454 s` und `glide/wind/landing: 8,8|14 km/h ★★★|0` (vor dem Bart im
  Simulator 8,6; Landepunkt 0: ohne Region gibt es keinen). Gelandet wird erst nach gut 19 min.
- In jedem Lauf: `banner with circle: clear ja | picture shown true | covers nothing | banner 701-792 | circle 238-585, altitude 595-682, wind 595-682, vario 12-141 | window 430×860`
  (unter Linux; am Mac sind Fenster und Lagen anders, entscheidend ist `clear ja`),
  `assist thermal as expected: ja`, `assist thermal: thermal | Verlagern | height 56 … ||
  thermal | Zentriert · Ø +1,4 | height 56 … || back | Bart +1,8 · 240 m | height 56 | arrow rotate(270deg)`,
  `assistant: off false (Thermikassistent: aus) -> on true (Thermikassistent: an) | changed hold 60 s back 10 min -> reset hold 20 s back 5 min enabled true shown 20/5`,
  `assist with a landing point: landing | Landepunkt 2,0 km | height 56 | arrow rotate(270deg) …`,
  `settings rows:` mit zehn Titeln (neu „Thermikassistent“), `subpages:` zehnmal `…:true:…`,
  überall `script errors: []`.
- `assist:` im Schlussbericht zeigt keinen Bart: Der Selbsttest schaltet den Assistenten vorher
  unter „Thermikassistent“ aus und ein, und Ausschalten vergisst die Bärte. Die Zeile `thermal:`
  behält, was vorher zu sehen war.

## Prüfliste am iPhone

Ergebnisse nach `docs/superpowers/plans/2026-12-18-ergebnis-thermikassistent-mac.md`.

1. **Update über `main`: alles ist noch da.** Alle Werte der Einstellungen, Kopplung, Konto,
   Regionen, Lufträume, Flüge.
2. **Unterseite „Thermikassistent“.** Die Zeile der Übersicht zeigt „Ein“. Aus und wieder an,
   „Kreisansicht bleibt“ und „Zurück zum Bart“ ändern: Die Werte bleiben nach einem Neustart der
   App; „Standardwerte“ stellt Ein, 20 s und 5 min wieder her und lässt „Vario und Ton“ und „Start
   und Landung“ in Ruhe.
3. **Kreisbild im simulierten Flug.** Am iPhone gibt es keinen simulierten Flug; dafür dient der
   Desktop-Selbsttest am Mac (Schritt 3 oben) mit einem Bildschirmfoto. Am Mac ohne Selbsttest
   die App mit Wegwerf-Ordnern starten, damit kein simulierter Flug im echten Flugbuch landet
   (und beim „Stopp“ nicht an Base geschickt wird):

   ```sh
   cargo build -p vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) target/debug/vario-app
   ```

   „Start“ drücken und nach gut 1 min (der Flug kreist von 50 s bis 250 s) ansehen, hell und
   dunkel (Einstellungen → „Karten und Darstellung“):
   - Der Kreis ist so groß wie möglich, ohne verschenkten Platz oben, unten und an den Seiten.
   - Höhe und Wind stehen sichtbar darunter, Tempo, Kurs und Gleitzahl sind weg.
   - Punkte, Pfeil und Dreieck sind deutlich, der Pfeil zeigt in die Richtung, in der die großen
     Punkte liegen.
   - Nach dem Kreisen (gut 4 min) bleibt das Bild 20 s stehen, dann kommen die Kacheln zurück, und
     die Zeile zeigt „Bart … · … m“.
4. **Dasselbe am iPhone ansehen**, soweit am Boden möglich: Die Seite „Instrumente“ ohne Kreisen
   sieht aus wie vorher; „Thermikassistent“ in den Einstellungen.
5. **Ablesbarkeit:** Kreisbild und Zeile (Bildschirmfoto vom Mac auf dem iPhone ansehen, oder im
   ersten Flug) im Cockpit vor dir und am Klettstreifen auf dem Oberschenkel, in der Sonne.
6. **Luftraumwarnung über dem Kreisbild:** Am Mac im Selbsttest die Zeile
   `banner with circle: clear ja` (sie nennt auch die Lagen von Balken, Kreis, Höhe, Wind und
   Steigwert in Pixeln). Am iPhone lässt sich das am Boden nicht zeigen (kein Kreisen); im ersten
   Flug mit einer Warnung ansehen (Prüfliste unten). Die Linux-Messung galt für ein Fenster von
   430 × 860 px und einen Balken mit einer Titelzeile (91 px hoch, 19 px Luft zu den Kacheln).
   Nach der Schlussprüfung (gelesen, nicht gemessen) kann ein Titel über zwei Zeilen am
   schmalen iPhone die Kacheln berühren, mit und ohne Kreisbild.
7. **„Stopp“ beim Kreisen:** Ist es in Ordnung, dass „Stopp“ während des Kreisens nur nach
   Scrollen erreichbar ist, oder soll das Bild kleiner werden?
8. **Karte:** Die Bärte als Punkte mit Zahl, hell und dunkel (am Mac nach dem simulierten Bart;
   am iPhone im ersten Flug): Ist die Zahl lesbar, obwohl sie breiter als der Punkt ist? Liegen
   die Punkte richtig unter Track und Landekreuz? Verblassen sie?
9. **Hinweis am Kartenrand zum Landepunkt** (mit einer Region, Landepunkt außerhalb des
   Ausschnitts): Liest sich das ▲ schräg gedreht richtig, oder soll es den Pfeil mit Schaft wie
   die Assistenzzeile bekommen?

## Prüfliste für den ersten Thermikflug

Mit der Dämpfung, mit der du sonst fliegst (unter „Vario und Ton“ notieren, welche).

1. **Richtung:** Zeigt der Pfeil dorthin, wo das Steigen stärker ist? Wird der Kreis besser,
   wenn du ihm folgst? Kommt bei deiner Dämpfung überhaupt „Verlagern“, oder fast nur
   „Zentriert“?
2. **Springt etwas?** Wechselt die Ansicht kurz hintereinander zwischen Kacheln und Kreisbild,
   springt der Pfeil von Fix zu Fix, pumpt der Maßstab?
3. **Zeiten:** Sind 20 s „Kreisansicht bleibt“ und 5 min „Zurück zum Bart“ passend? Lieber
   länger oder kürzer?
4. **Wechsel der Kacheln:** Stört es, dass Tempo, Kurs und Gleitzahl beim Kreisen verschwinden?
5. **Ablesbarkeit** im Cockpit und auf dem Oberschenkel, in der Sonne, mit Handschuh.
6. **Zurück zum Bart und Karte:** Stimmt Richtung und Entfernung von „Bart … · … m“ ungefähr, wenn
   du zurückfliegst? Liegen die Punkte auf der Karte dort, wo du gekreist hast (etwas mit dem
   Wind versetzt)?
7. **Das Kreisbild am iPhone selbst:** Ist der Kreis groß, stehen Höhe und Wind sichtbar
   darunter, ist nichts abgeschnitten (oben, unten, an den Seiten)?
8. **Die ersten Kreise, bevor die Kachel Wind einen Wind zeigt:** Ergibt der Pfeil Sinn? Ohne
   Windschätzung nimmt der Assistent die Drift aus seinem eigenen letzten Kreis; ein unruhiger
   erster Kreis (Aufrichten darin) kann den Pfeil dann verdrehen, bis ein ganzer Kreis danach
   geflogen ist.
9. **S-Kurven oder Soaren nach einem Kreis:** Verschwindet das Bild nach der Haltezeit und bleibt
   es weg (die Kacheln Tempo, Kurs, Gleitzahl kommen zurück)?
10. **Kreisbild mit Luftraumwarnung:** Falls eine Warnung kommt, während das Bild steht: Ist der
    Balken ganz lesbar, und verdeckt er nichts von Kreis, Höhe, Wind oder Steigwert?
11. **Nach der Landung:** Zwischen dem Aufsetzen und der erkannten Landung (bis etwa 1 min)
    darf kein Kreisbild erscheinen, auch nicht beim Herumgehen mit dem Schirm.
12. **GPS-Ausfall:** Falls das GPS beim Kreisen kurz aussetzt, verschwindet der Pfeil nach 3 s
    (das Bild bleibt eingefroren) und das Bild nach der Haltezeit.
13. Den Flug in Base aufheben (Sky → Base wie immer); ein Sensorlog des Flugs hilft beim
    Nachstellen, falls der Pfeil falsch zeigt.
