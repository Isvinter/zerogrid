# Übergabe Thermikpunkte (Sky) an den Mac

Stand: 2026-12-18 · Branch `feature/sky-thermikpunkte` (von `main`) · Plan
`docs/superpowers/plans/2026-12-18-thermikpunkte.md` · Entwurf
`docs/superpowers/specs/2026-12-18-thermikpunkte-design.md` · Rechenweg
`docs/ALGORITHMEN.md`, Abschnitt 13 · Quelle und Regeln von kk7 `docs/DATENQUELLEN.md`

Die Thermikpunkte sind erst fertig, wenn Sky auf dem Mac gebaut ist, die Prüfliste am iPhone
durch ist und sie in einem echten Flug probiert wurden. Gemerged wird erst nach dem Mac und dem
iPhone; der Flug kann danach kommen.

**Wichtig vorab: Bisher ging keine einzige echte Anfrage an kk7.** Alle Tests und der
Selbsttest benutzen einen falschen Abruf mit drei erfundenen Punkten. Die ersten echten
Anfragen gehen erst bei der Prüfliste am iPhone (unten), von deinem Telefon. kk7 bekommt dabei
ein Rechteck von 30 km um den Ort, an dem du „Thermikpunkte“ einschaltest (und die Karte, die
du ansiehst). Wer das am Wohnort nicht will, macht den ersten Versuch woanders.

## Vorbereitung

- **Nur Sky ändert sich** (Rust der App, `flight-core`, `vario-engine`, Oberfläche). Server, Base und Trail bleiben, wie sie auf `main` sind. Am Swift-Teil von Sky
  ändert sich nichts.
- **Keine Migration.** Zwei neue Einstellungen (`hotspots_enabled`, Vorgabe aus, und
  `hotspot_reserve_m`, Vorgabe 150) kommen mit ihren Vorgaben dazu, wenn sie in der Datei
  fehlen; alle anderen Werte, Kopplung, Konto, Regionen und Flüge bleiben. Der Bestand der
  Punkte liegt neu in `thermals/hotspots` im Datenordner und entsteht erst beim ersten Abruf.
  Ein Zurück auf `main` geht jederzeit (`main` überliest die zwei Zeilen und den Ordner).
- **Der Branch muss auf GitHub sein**, sonst findet ihn der Mac nicht. Wann er hochgeladen wird,
  entscheidest du. Auf dem **Linux-Rechner** im Terminal:

  ```sh
  cd ~/Coding/zerogrid-sky-thermikpunkte
  git push -u origin feature/sky-thermikpunkte
  ```

- Das Repository ist öffentlich: in Fehlerberichten und Bildschirmfotos keine echten Namen,
  Adressen oder Schlüssel, keine Karte mit dem Wohnort.

## Was unter Linux geprüft wurde und was nicht

**Geprüft (Linux):**

- `cargo fmt`, `cargo clippy` und `cargo test` für den Workspace ohne `vario-app` und
  `tauri-plugin-vario-sensors`; dazu `cargo test -p vario-app` und
  `node --test apps/sky/ui/tests/*.test.js`.
- **Unit-Tests** mit falschem Abruf und erfundenem Gelände: Gleitzahl je Richtung (mit Wind,
  ohne Wind mit Kegel, Kappe 9), Ankunftshöhe und Gleitbahn, Wahl des nächsten erreichbaren
  Punkts mit Abhaken (300 m, 10 min), Wechselregel (20 % / 10 s), Herausfallen (30 s),
  gemerkte Gleitleistung, Bestand und alle Abrufregeln (Sperre, Takt 2 s, Pausen 30 s und
  10 min, Rechtecke, Frische 30 Tage, Pol und 180°-Meridian), Zeile, Tippen reihum und Karte.
  Seit der letzten Runde auch: Raster von 0,05° für Kartenausschnitte (Zittern fragt nicht neu),
  Punkte, die erst nach dem Start an die Rechnung kommen, Gleitzahl nie besser als der Schulschirm, die
  Vorprüfung (gleiche Wahl wie ohne, weniger Geländelesen) und die 5-s-Regel bei einem
  hängenden Thread.
- **Desktop-Selbsttest** nur auf Linux (WebKitGTK), in Wegwerf-Ordnern, mit 150 s, 300 s,
  300 s dunkel und 450 s, jeweils ohne Skriptfehler. Er schaltet „Thermikpunkte“ über den
  echten Knopf ein, holt drei Testpunkte (`reachable` 0,5, `weak` 0,10, `own thermal` 0,65)
  von einem falschen Abruf, tippt mit echten Zeigerereignissen durch die Zeile und schaltet
  die Punkte wieder aus. Dafür hat er ein **erfundenes Gelände** (Hang vom Startplatz bis zu
  einem flachen Tal): Ohne Gelände gibt es nach der Regel „lieber kein Punkt als ein falscher“
  keinen Punkt. Folgen für die alten Zeilen: Der Start wird jetzt nach der Höhe erkannt, es
  gibt einen Landepunkt (`glide/wind/landing: …|1` statt `…|0`), die Landung würde nach 30 s
  erkannt. Eine installierte Region gewinnt im Selbsttest dort, wo sie das Gelände kennt.
- Das Aussehen nur im Selbsttest unter WebKitGTK.

**Nicht geprüft, nur am Mac, auf dem iPhone oder im Flug möglich:**

- **Der iOS-Build** und alles in WebKit am iPhone.
- **Marker und Ring im echten Kartenstil mit Schrift** (Marker klein, weiß mit dunklem Rand,
  Ring 9 px, hell und dunkel): Niemand hat sie bisher in der echten Karte gesehen.
- **Die Namensnennung von kk7, wenn nur der Ring zu sehen ist** (Marker aus, Punkt gewählt):
  Sie hängt an der Quelle der Punkte und müsste dann trotzdem stehen.
- **Das Ereignis nach einem Abruf** (`hotspots-changed`): Die Zeile unter der Einstellung und
  die Marker müssen sich nach dem ersten echten Abruf von selbst füllen.
- **Die Zeit einer Wahl auf dem iPhone mit vollem Bestand** (bis 250 Punkte je Rechteck, mehrere
  Rechtecke): Jede Wahl liest das Gelände entlang mehrerer Gleitbahnen, einmal je Sekunde auf
  einem eigenen Thread. Punkte, die schon an ihrem eigenen Ort zu tief liegen, wirft eine
  Vorprüfung vorher hinaus (das Gelände am Punkt wird je Punkt nur einmal gelesen); teuer
  bleibt es, wenn viele Punkte knapp erreichbar sind. Auf dem Linux-Rechner war das
  unauffällig; am Telefon auf eine träge Seite oder ein warmes Telefon achten.
- **Verhalten mit installierter Region und ohne.** Ohne Region gibt es kein Gelände und deshalb
  nie einen Punkt in der Zeile (Marker und Ring der Karte gibt es trotzdem, soweit Punkte im
  Bestand sind); im Selbsttest ersetzt das erfundene Gelände die Region.
- **Alles im echten Flug** (Liste unten).

## Was neu ist

- **Einstellungen → „Thermikassistent“:** Knopf „Thermikpunkte“ (Vorgabe **aus**), „Reserve am
  Thermikpunkt“ 100/150/200/300 m (Vorgabe 150 m) und darunter eine Zeile mit dem Bestand,
  z. B. „412 Punkte · Umgebung zuletzt heute 9:40“ oder „Noch keine Punkte. Braucht Netz am
  Boden, bei laufendem Vario.“. „Standardwerte“ stellt auch diese beiden wieder her. Die Punkte gibt es nur bei
  **eingeschaltetem Thermikassistenten**.
- **Abruf am Boden:** Sky holt die Punkte nur, wenn „Thermikpunkte“ an ist, das Vario läuft
  („Start“ gedrückt, sonst hat Sky keinen Standort), Netz da ist und Sky **10 s lang ruhig
  steht** (seit 10 s kein GPS-Fix mit 2 m/s oder mehr und kein Steigen oder Sinken ab 0,7 m/s, Phase
  „bereit“ oder „gelandet“; GPS ist
  dafür nicht nötig, es geht also auch im Haus). Nie im Flug. Bringt der Layer am Standort
  keine Punkte im Umkreis von 15 km, folgen bis zu zwei Anfragen für weiter gefasste Layer
  (ganzer Tag der Jahreszeit, dann ganzes Jahr). Ein Rechteck von
  30 km in jede Richtung, die 250 stärksten Punkte. Die Seite fragt Rust, sobald es einen
  GPS-Fix gibt, dann alle 10 s und einmal beim Einschalten; Rust fragt kk7 nur, wenn Sky ruhig
  am Boden steht. Die gespeicherten Punkte gehen dabei auch im Flug an die Rechnung (und
  gleich bei „Start“), das ist keine Anfrage.
- **Karte:** Mit dem Knopf „Thermik“ an zeigt die Karte kleine weiße Punkte (je stärker, desto
  deutlicher) und holt beim Verschieben ab Zoom 9 den angesehenen Ausschnitt, **ebenfalls nur,
  solange das Vario läuft und Sky ruhig am Boden steht**. Der Ausschnitt wird dafür nach außen
  auf ein Raster von 0,05° erweitert, damit eine Karte, die dem Standort folgt, nicht bei jedem
  GPS-Zittern neu fragt. Der gewählte Punkt hat einen Ring,
  auch ohne den Knopf. Die Namensnennung „Thermik © thermal.kk7.ch (CC BY-NC-SA 4.0)“ steht
  unten in der Karte, solange Punkte oder der Ring zu sehen sind.
- **Assistenzzeile:** In der Luft zeigt sie nach „Bart“ den Punkt „Thermik 1,8 km“ mit Pfeil
  relativ zum Kurs: den nächsten Punkt von mindestens 0,15 Wahrscheinlichkeit zwischen 300 m und
  15 km, den der Schirm mit der Reserve erreicht (Gleitbahn überall mindestens 50 m über dem
  Gelände). Gibt es mehrere Zeilen (Bart, Thermik, Landepunkt), steht ein „⇄“ in der Zeile, und
  ein Tipp wechselt reihum. Beim Kreisen hat die Zentrierhilfe Vorrang. Die Zeile bleibt
  56 px hoch.
- **Ruhe:** Ein anderer Punkt ersetzt den gezeigten erst, wenn er mindestens 20 % näher ist und
  10 s vergangen sind. Ein Punkt, an dem du vorbeifliegst oder kreist (näher als 300 m), ist für
  10 min abgehakt. Ein Punkt näher als 500 m an einem Bart dieses Flugs entfällt.
- **Layer:** Er gilt für den ganzen Flug (der erste mit Punkten im Umkreis von 15 km um den
  Startplatz). Hat beim Start noch keiner Punkte dort, bleibt die Wahl offen, bis einer welche
  hat; Punkte können also auch erst einige Zeit nach dem Start erscheinen.
- **Gleitleistung:** Sky merkt sich Fluggeschwindigkeit und Sinken aus dem Gleiten mit
  Windschätzung 30 min lang; davor rechnet es mit einem Schulschirm (EN-A: 36 km/h, 1,2 m/s
  Sinken), und ohne Windschätzung nur mit der gerade gemessenen Gleitzahl ± 30° um den Kurs.
  Das gemerkte Sinken zählt nie günstiger als 1,2 m/s, und mit Wind ist die Gleitzahl in jeder
  Richtung nie besser als die des Schulschirms im selben Wind: Ein schnelles Gleiten oder eines
  durch steigende Luft verspricht so keine Reichweite, die es nicht gibt.
- **Kein stehengebliebener Punkt:** Antwortet der Thread der Wahl länger als 5 s nicht, ist der
  Punkt aus der Zeile weg.

## Schritte am Mac

Alles im **Terminal des Macs**, im Ordner des Repositorys.

1. **Branch holen:**

   ```sh
   cd ~/Coding/zerogrid
   git fetch
   git checkout feature/sky-thermikpunkte
   ```

   Kennt Git den Branch nicht, fehlt er noch auf GitHub (siehe Vorbereitung).

2. **Tests:**

   ```sh
   cargo test -p vario-app
   cargo test -p flight-core -p vario-engine -p sensor-sim
   node --test apps/sky/ui/tests/*.test.js
   ```

   Alle müssen mit `ok` bzw. `fail 0` enden.

3. **Desktop-Selbsttest.** Während er läuft, das Fenster nicht anklicken. Die Läufe dauern gut
   3 min, gut 5 min, gut 5 min (dunkel) und gut 8 min. Jeder Lauf schreibt seinen Bericht in
   eine Datei und zeigt danach die wichtigen Zeilen:

   ```sh
   cargo build -p vario-app
   HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=150 target/debug/vario-app > ~/sky-150.txt 2>&1; echo "Ende: $?"
   grep -E 'smoke test|hotspots|^thermal:|script errors' ~/sky-150.txt
   HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=300 target/debug/vario-app > ~/sky-300.txt 2>&1; echo "Ende: $?"
   grep -E 'smoke test|hotspots|^thermal:|script errors' ~/sky-300.txt
   HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=300 VARIO_SMOKE_DARK=1 target/debug/vario-app > ~/sky-300-dunkel.txt 2>&1; echo "Ende: $?"
   grep -E 'smoke test|hotspots|^thermal:|script errors' ~/sky-300-dunkel.txt
   HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 VARIO_SMOKE_RUN_S=450 target/debug/vario-app > ~/sky-450.txt 2>&1; echo "Ende: $?"
   grep -E 'smoke test|hotspots|^thermal:|script errors|takeoff detected|glide/wind/landing' ~/sky-450.txt
   ```

   Jeder Lauf muss mit `Ende: 0` aufhören. Steht dort `Ende: 1`, nennt eine Zeile
   `smoke test: the thermal points lacked: …` (oder `smoke test: the thermal assistant did not
   show: …`), was fehlte; das `grep` zeigt sie mit. Der ganze Bericht steht in der Datei
   (`~/sky-150.txt` usw.); ansehen mit `less ~/sky-150.txt` (verlassen mit `q`).

   **Von Hand starten** (nur zum Ansehen, ohne Selbsttest) nur mit Wegwerf-Ordnern, damit kein
   simulierter Flug im echten Flugbuch landet:

   ```sh
   HOME=$(mktemp -d) TMPDIR=$(mktemp -d) target/debug/vario-app
   ```

   Dabei „Thermikpunkte“ **nicht** einschalten: Ohne `VARIO_SMOKE_TEST` hat die App den echten
   Abruf, und er ginge von deinem Mac an kk7, für den **simulierten Ort** des Desktop-Flugs
   (Brauneck), nicht für deinen. Marker und Ring der Karte gäbe es auch ohne Gelände; nur der
   Punkt in der Zeile fehlt dort, weil das erfundene Gelände des Selbsttests fehlt.

4. **iOS bauen und installieren** (iPhone per Kabel, entsperrt; Einzelheiten:
   `docs/sky/ios-test.md`, Abschnitt 3). Als Update über die installierte App, die Daten bleiben:

   ```sh
   (cd apps/sky/src-tauri && cargo tauri ios build --debug --target aarch64 --ci)
   xcrun devicectl list devices
   xcrun devicectl device install app --device <UDID aus der Liste> "apps/sky/src-tauri/gen/apple/build/arm64/ZeroGrid Sky.ipa"
   ```

### Erwartet im Selbsttest

Unter Linux mit leerem HOME gesehen (die Zahlen können am Mac etwas abweichen; entscheidend sind
`Ende: 0` und `script errors: []`):

Die Zeilen unten sind die Läufe unter Linux nach der letzten Runde von Korrekturen (19.12.2026:
Raster der Kartenausschnitte, Übergabe der Punkte ohne Boden, Gleitzahl nie besser als der Schulschirm,
Vorprüfung, 5-s-Regel); die Zeilen `hotspots:`, `hotspots off:` und `thermal:` sind dieselben
wie vorher.

- `VARIO_SMOKE_RUN_S=150`:
  `hotspots: stock 3 | requests 1 | next ja | cycle ja | picked landing nein | map markers 3 | chosen ring nein | off clears ja`
  dazu `hotspots shown: none`, `hotspots shown before a thermal: own thermal` und
  `hotspots off: at the end at page 167 s | present before not all | …`. Bei 150 s kreist der
  Schirm noch im ersten Bart: Landepunkt und Ring gibt es noch nicht, geprüft wird nur, dass nach
  dem Ausschalten (am Ende) nichts bleibt.
- `VARIO_SMOKE_RUN_S=300` (hell und dunkel):
  `hotspots: stock 3 | requests 1 | next ja | cycle ja | picked landing ja | map markers 3 | chosen ring ja | off clears ja`
  dazu `hotspots shown: reachable` (nur dieser Testpunkt, `weak` und `own thermal` dürfen nach
  dem ersten Bart nie gewählt werden), `hotspots taps: back -> next -> landing -> back | …` und
  `hotspots off: in the glide at page 281 s | present before all | setting false | markers 3 -> 0 | ring true -> false | next ja -> nein | requests 1 -> 1 -> 1 (3 s later) | on again true`.
  Der Selbsttest schaltet „Thermikpunkte“ im Gleitflug bei etwa 281 s aus, wenn Bart, Thermik
  und Landepunkt zugleich in der Zeile stehen, und wieder ein; `off clears ja` heißt: Marker
  (mindestens 1), Ring und die Zeile „Thermik“ waren vorher alle da und danach alle weg, und es
  kam keine Anfrage mehr.
  Die Zeile `thermal:` wie beim Thermikassistenten (`… hold ja | back ja | tiles hidden ja |
  tiles back ja | map points 1 | circle svg dots 28`).
- `VARIO_SMOKE_RUN_S=450`: dieselben Zeilen `hotspots:` und `hotspots off:` wie bei 300 s,
  dazu `takeoff detected: yes`,
  `flight phase: airborne · 456 s` und `glide/wind/landing: 8,9|14 km/h ★★★|1` (Gleitzahl und
  Sekunden schwanken von Lauf zu Lauf etwas; ein früherer Lauf zeigte 8,5 und 454 s). Der Landepunkt
  ist jetzt **1** statt 0 (erfundenes Gelände), das ist gewollt.
- In jedem Lauf (gilt auch für 450 s) `requests` zwischen 1 und 3 (Aufrufe des falschen Abrufs, nie das Netz),
  `banner with circle: clear ja`, `assist thermal as expected: ja`, überall
  `script errors: []`.

## Ergebnis eintragen

Die Datei gibt es noch nicht: Sie entsteht in der Sitzung am Mac gemeinsam mit Claude, wie beim
Thermikassistenten, aus den Ergebnissen dieser Schritte und der Prüfliste. Erst danach wird sie
mit dem Branch auf GitHub hochgeladen. Die Datei heißt
`docs/superpowers/plans/2026-12-18-ergebnis-thermikpunkte-mac.md`. Sie enthält die Tabelle
unten (ausgefüllt), die Zeilen `hotspots:` und `hotspots off:` der vier Läufe und die Funde.
Wenn sie da ist, auf dem Mac:

```sh
cd ~/Coding/zerogrid
git add docs/superpowers/plans/2026-12-18-ergebnis-thermikpunkte-mac.md
git commit -m "Record the Mac and iPhone check of the thermal points"
git push
```

| Prüfung | Ergebnis |
|---|---|
| `cargo test -p vario-app` | |
| `cargo test -p flight-core -p vario-engine -p sensor-sim` | |
| `node --test apps/sky/ui/tests/*.test.js` | |
| Selbsttest 150 s | |
| Selbsttest 300 s | |
| Selbsttest 300 s dunkel | |
| Selbsttest 450 s | |
| iOS-Build | |
| Installation als Update | |
| iPhone 1 bis 8 (unten, je Zeile) | |

## Nachprüfung nach dem Gerätetest (19.12.2026)

Der erste Gerätetest steht in `docs/superpowers/plans/2026-12-18-ergebnis-thermikpunkte-mac.md`.
Danach wurden Fund 1 (kein Abruf im Haus) und Fund 3 (leere Antwort im Winter) behoben. Am Mac
wie unter „Schritte am Mac“ neu bauen und installieren, dann am iPhone nur diese Punkte:

A. **Abruf im Haus.** Vorher „Thermik-Speicher leeren“ (Einstellungen), damit der Bestand leer
   ist. Im Haus mit WLAN: „Start“, Thermikassistent an, „Thermikpunkte“ an, Karte öffnen, Knopf
   „Thermik“ an, auf Zoom 9 oder näher in ein Fluggebiet schieben (z. B. Brauneck) und 20 s
   warten. Erwartet: Punkte erscheinen auf der Karte, auch wenn das iPhone noch keinen Standort
   hat. Die Zeile in den Einstellungen zeigt danach eine Zahl („… Punkte“).
B. **Abruf am Standort mit leerem Layer.** Draußen oder am Fenster, sobald Sky einen Standort
   hat, etwa 40 s ruhig liegen lassen. Erwartet: Die Zeile zeigt „… Punkte · Umgebung zuletzt
   heute …“. Bringt der Layer der Tageszeit am Wohnort nichts, kommen nach etwa 10 und 20 s die
   weiter gefassten Layer nach; die Karte zeigt am Wohnort dann deren Punkte. Bleibt es bei
   „Noch keine Punkte“, hat kk7 dort für keinen Layer Punkte im Umkreis von 30 km.
C. **Nichts anderes hat sich geändert:** Aus und wieder an, „Thermik-Speicher leeren“ kurz
   gegenprüfen.

Fund 2 (falscher Start auf der Terrasse) ist auf diesem Branch **nicht** behoben; er kommt als
eigener Branch danach. Meldet Sky „in der Luft“, gibt es weiter keinen Abruf.

## Prüfliste am iPhone

Am Boden, mit WLAN oder Mobilfunk (seit der Nachprüfung oben geht es auch im Haus). Hier gehen die **ersten echten Anfragen an
kk7**. Bildschirmfotos ohne Wohnort und Namen (öffentliches Repository). Ergebnisse in die Datei
oben.

1. **Update über `main`: alles ist noch da.** Alle Werte der Einstellungen, Kopplung, Konto,
   Regionen, Lufträume, Flüge. „Thermikpunkte“ steht auf **aus**, die Reserve auf 150 m.
2. **Einstellungen → „Thermikassistent“.** „Thermikpunkte“ und „Reserve am Thermikpunkt“ sind da,
   die Zeile darunter sagt „Noch keine Punkte. Braucht Netz am Boden, bei laufendem Vario.“. Reserve ändern und die
   App neu starten: Der Wert bleibt. „Standardwerte“ stellt aus und 150 m wieder her.
   Aussehen hell und dunkel.
3. **Einschalten mit Netz am Boden.** „Start“ drücken (Standort erlauben, falls gefragt),
   Thermikassistenten an, „Thermikpunkte“ einschalten und **etwa 20 s ruhig liegen lassen**
   (Phase „bereit“, nicht gehen). Dann die Einstellungsseite offen halten oder wieder öffnen:
   - Die Zeile füllt sich von selbst, z. B. „250 Punkte · Umgebung zuletzt heute 9:40“. Wie viele
     Punkte, und wie lange hat es gedauert? Fehlt sie, nach 30 s die Seite verlassen und neu
     öffnen und aufschreiben, ob sie sich doch füllt (dann fehlt nur das Ereignis).
   - Ohne Netz (Flugmodus) und dann mit Netz: Es gibt keine Meldung; ohne Netz kommt nichts,
     mit Netz nach der Pause von 30 s.
4. **Karte mit „Thermik“.** Karte öffnen, Knopf „Thermik“ an (Sky steht ruhig, Vario läuft),
   auf Zoom 9 oder näher in die Nähe zoomen:
   - Kleine weiße Punkte mit dunklem Rand erscheinen, die stärkeren deutlicher. Sind sie
     lesbar, nicht zu groß, nicht zu viele? Liegen sie unter dem Track und dem Landekreuz?
   - Unten in der Karte steht „Thermik © thermal.kk7.ch (CC BY-NC-SA 4.0)“. Knopf „Thermik“
     aus: Die Punkte und die Namensnennung verschwinden.
   - Ein Stück weiter zu einem Ort schieben, der nicht im Bestand liegt: Nach kurzer Ruhe der
     Karte kommen Punkte nach. Ist das spürbar träge?
   - **Weit herausgezoomt mit „Folgen“, ruhig stehend** (Zoom 9 bis 9,4; die Karte zeigt die
     Zahl nicht: so weit herauszoomen, dass die Breite des Bildschirms etwa 60 bis 80 km zeigt,
     aber Punkte noch nachkommen), „Folgen“ an, Telefon 2 min ruhig liegen lassen. Früher fragte
     Sky hier bei jedem GPS-Zittern alle 2 bis 4 s neu an. Zu sehen ist das nur indirekt: Die
     Marker dürfen nicht flackern oder neu aufgebaut werden, und die Zahl in der Zeile „… Punkte“
     (Einstellungen → „Thermikassistent“, vorher und nachher ansehen) bleibt gleich. Beides
     bliebe allerdings auch bei wiederholten Anfragen für denselben Ort gleich, weil sie keine
     neuen Punkte bringen. Wer es genauer will: nur über Mobilfunk (WLAN aus), unter
     iOS-Einstellungen → „Mobilfunk“ den Verbrauch von „ZeroGrid Sky“ vor und nach den 2 min
     notieren; er darf höchstens um einige zehn kB wachsen (eine Antwort), nicht um Hunderte.
     Bewiesen ist die Regel in den Unit-Tests (`hotspot_store.rs`: Zittern um Zentimeter fragt
     einmal, Zittern über eine Rasterlinie höchstens einmal mehr); auf dem Telefon gibt es keinen
     Zähler der Anfragen.
   - Hell und dunkel ansehen (Einstellungen → „Karten und Darstellung“), mit und ohne
     installierte Region.
5. **Der Ring.** Am Boden gibt es keinen gewählten Punkt, der Ring zeigt sich erst im Flug
   (Liste unten, Punkt 9). Hier nichts zu tun.
6. **Tippen auf die Zeile mit Handschuh.** Am Boden gibt es höchstens eine Zeile und damit kein
   „⇄“. Ansehen: Die Zeile ist 56 px hoch; trifft man sie mit dem Handschuh sicher, ohne
   etwas anderes zu treffen? Das Wechseln selbst folgt im Flug.
7. **Aus und wieder an.** „Thermikpunkte“ ausschalten: Die Punkte der Karte verschwinden, und es
   gehen keine Anfragen mehr hinaus (die Zeile unter dem Knopf bleibt, der Bestand bleibt).
   „Thermikassistent“ aus: Auch dann gibt es keine Punkte und keine Anfrage.
8. **„Thermik-Speicher leeren“** (Einstellungen → „Thermikkarte“): Die Zeile sagt wieder „Noch
   keine Punkte.“, die Marker sind weg.

## Prüfliste für den ersten Flug

Mit „Thermikassistent“ und „Thermikpunkte“ an, Netz und **Start am Boden vor dem Abflug**,
mindestens 20 s ruhig stehen, damit der Bestand da ist und der Layer beim Start festgelegt wird.
(Ohne diese 20 s bekommt die Rechnung den gespeicherten Bestand trotzdem, gleich bei „Start“;
neu geholt wird dann nichts.)
Eine Region mit Gelände sollte installiert sein (ohne sie gibt es keinen Punkt in der Zeile).

1. **Einleuchtend?** Zeigt die Zeile einen Punkt, der dir einleuchtet (ein Hang, ein Grat, ein
   Platz, an dem Thermik zu erwarten ist), und ist er wirklich erreichbar?
2. **Springt sie?** Wechselt der Punkt hin und her, verschwindet er und kommt zurück, springt
   der Pfeil? Soll es ruhiger sein (Wechsel erst bei 20 % näher und nach 10 s)?
3. **Reserve:** Ist die Reserve von **150 m** richtig, oder lieber 200 m? Kommst du dort
   wirklich mit der angezeigten Höhe über Grund an (Vergleich mit Höhe und Gelände vor Ort)?
4. **Vor dem ersten Bart (ohne Wind):** Zeigt Sky dann einen Punkt? Ohne Windschätzung gilt nur
   die gemessene Gleitzahl ± 30° um den Kurs; stimmt das mit dem, was du fliegst?
5. **Wechsel reihum im Flug:** Wechselt ein Tipp mit Handschuh zwischen Bart, Thermik und
   Landepunkt? Stört das „⇄“? Ist der Landepunkt immer einen Tipp entfernt? Bleibt deine Wahl
   stehen, bis ein neuer Bart kommt, und fällt dann zurück?
6. **Nach dem Verlassen eines Barts:** Zeigt die Zeile danach „Bart …“ und dann „Thermik …“?
   Ist der Punkt ein anderer als der Bart, aus dem du kommst (er soll nicht näher als 500 m am
   Bart liegen)? Und kommt ein Punkt, an dem du vorbeigeflogen bist oder gekreist hast (300 m),
   nicht zurück?
7. **Die Werte:** Wahrscheinlichkeit ab **0,15** (zu viele oder zu wenige Punkte?),
   Reichweite **15 km**, **300 m** zum Abhaken, Wechselregel **20 % / 10 s**, Gleitleistung des
   **Schulschirms** (36 km/h, 1,2 m/s) vor der ersten gemessenen Gleitstrecke. Welcher Schirm
   fliegt wirklich? Stimmt die Reichweite eher zu optimistisch oder zu vorsichtig?
   **Nie besser als der Schulschirm:** Mit Wind rechnet Sky mit mindestens 1,2 m/s Sinken und
   in jeder Richtung höchstens mit der Gleitzahl des Schulschirms im selben Wind, auch nach
   einem schnellen Gleiten oder einem durch steigende Luft; kommt der Schulschirm gegen den
   Wind nicht voran, zeigt Sky dort nichts. Fliegt dein Schirm deutlich besser, wirkt die Reichweite vorsichtig; das ist
   gewollt. Erscheint dir ein Punkt trotzdem zu weit, notieren (Zeit, Wind, Höhe).
8. **Der Pfeil zum Punkt:** Ist der Pfeil bei Wind brauchbar, oder zeigt er eher in die falsche
   Richtung? Hilft die Entfernung allein mehr?
9. **Der Ring und die Namensnennung auf der Karte** im Flug: Liegt der Ring auf dem Punkt der
   Zeile? Steht die Namensnennung von kk7, auch wenn nur der Ring zu sehen ist (Knopf „Thermik“
   aus)?
10. **Gerät:** Wird die Seite träge oder das Telefon warm, wenn der Bestand voll ist, besonders
    mitten im Tal mit vielen Punkten auf den Graten ringsum (dort wirft die Vorprüfung die
    meisten hinaus)? Bleibt das Vario (Ton) unberührt? Verschwindet der Punkt der Zeile ohne
    Grund für einige Sekunden, kann das die 5-s-Regel sein (Thread der Wahl zu langsam):
    Zeit notieren.
11. **Punkte erst nach dem Start:** Wurde das Vario erst kurz vor dem Abflug oder in der Luft
    gestartet, oder „Thermikpunkte“ erst im Flug eingeschaltet: Erscheint der Punkt in der Zeile
    nach einiger Zeit trotzdem (der gespeicherte Bestand reicht, Netz braucht es nicht)? Wie
    lange hat es gedauert?
12. **Keine Anfragen im Flug:** In der Luft darf nichts nachgeladen werden; die Karte zeigt nur,
    was am Boden geholt wurde (Netz in der Luft ist egal).
13. Den Flug in Base aufheben (Sky → Base wie immer); ein Sensorlog des Flugs hilft beim
    Nachstellen, falls ein Punkt oder die Reichweite nicht stimmt.
