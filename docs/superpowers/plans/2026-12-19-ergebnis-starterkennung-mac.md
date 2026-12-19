# Ergebnis des Gerätetests: Start zählt ab dem Stand (Sky)

Stand: 2026-12-19 · Branch `fix/sky-takeoff-needs-motion`, geprüft ab `91552bc` · Anlass: Fund 2
in `docs/superpowers/plans/2026-12-18-ergebnis-thermikpunkte-mac.md` (falscher Start auf der
Terrasse) · Regel: `docs/ALGORITHMEN.md`, Start- und Landeerkennung

Getestet auf dem Mac (Xcode 27.2, cargo 1.99.1) und dem iPhone 13 Pro Max.

**Zusammenfassung:** Tests, Desktop-Selbsttest und iOS-Build sind bestanden, am Code wurde nichts
geändert. Auf der Terrasse blieb Sky „bereit“, und es entstand kein Flug. Die GPS-Höhe war dabei
aber normal: Die Abweichung von 25 bis 30 m, gegen die der Fix gebaut ist, trat an diesem
Nachmittag nicht auf. Am Gerät ist der Fix damit noch nicht unter dieser Bedingung bewiesen, nur
in den Unit-Tests. Ein Lauf des Selbsttests mit 450 s schlug einmal fehl, wohl aus einem Zeitgrund
im Selbsttest (unten), die Wiederholung war grün.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `cargo test -p vario-app` | 146 von 146 bestanden. |
| `cargo test -p flight-core -p vario-engine -p sensor-sim` | 378 bestanden, 0 gescheitert (`flight-core` 248, vorher 241). |
| `node --test apps/sky/ui/tests/*.test.js` | 58 von 58 bestanden. |
| Selbsttest 150 s | `Ende: 0`. `hotspots: stock 3 \| requests 1 \| next ja \| cycle ja \| picked landing nein \| map markers 3 \| chosen ring nein \| off clears ja`, `takeoff detected: yes`. |
| Selbsttest 450 s, erster Lauf | `Ende: 1`. `hotspots: stock 0 \| requests 0 \| …`, `smoke test: the thermal points lacked: stock, requests, off clears, next, cycle, picked landing, map markers, chosen ring`. Start, Flug, Landepunkt und Thermikassistent normal (`takeoff detected: yes`, `flight phase: airborne · 461 s`, `glide/wind/landing: 8,6\|14 km/h ★★★\|1`). |
| Selbsttest 450 s, Wiederholung | `Ende: 0`. `hotspots: stock 3 \| requests 1 \| next ja \| cycle ja \| picked landing ja \| map markers 3 \| chosen ring ja \| off clears ja`, `takeoff detected: yes`, `flight phase: airborne · 456 s`, `glide/wind/landing: 8,9\|14 km/h ★★★\|1`, alle `script errors: []`. Die Meldung `connections report did not arrive` (Fund 4 des Thermikpunkte-Tests) kam nicht mehr. |
| iOS-Build und Installation als Update | Bestanden. |

## Am iPhone

| Prüfung | Ergebnis |
|---|---|
| Terrasse (dieselbe Ecke wie bei Fund 2), Telefon still liegend | Grün: Sky blieb „bereit“. In den drei Sitzungen nach der Installation entstand kein Flug. |
| GPS-Höhe dabei | Median 529 bis 534 m, also normal (im Haus 530 m, an der freien Stelle 527 m). Bei den falschen Starts lag sie bei 550 bis 556 m. Der Fall mit der großen Abweichung kam diesmal nicht vor. |

## Funde und Offenes

1. **Fehlender Abruf im 450-s-Lauf, wohl ein Zeitproblem des Selbsttests.** Der simulierte Flug
   (`long_flight` in `sim.rs`) steht nur 20 s am Startplatz. Die Sperre „ruhig am Boden“ öffnet
   nach 10 s, und die Seite ruft `hotspots_tick` nur beim Einschalten (etwa 7 s) und danach alle
   10 s auf. Für den Abruf bleibt also ein Fenster von etwa 10 s. Ist der Mac kurz langsam,
   verpasst ein Aufruf das Fenster. Die Starterkennung verschiebt das Fenster nicht, weil sich der
   simulierte Schirm erst ab 20 s bewegt. Der 150-s-Lauf und die Wiederholung mit 450 s waren
   grün. Vorschlag für Linux: den Stand am Startplatz im Simulator auf etwa 30 s verlängern.
2. **Am Gerät noch nicht unter der Bedingung geprüft.** Bewiesen ist die Regel mit Abweichung
   bisher nur in den Unit-Tests (Abweichung +25, +45 und −30 m bleibt „bereit“; ein Start ab dem
   Stand wird erkannt und auf den letzten ruhigen Fix zurückdatiert). Wenn Sky auf der Terrasse
   einmal wieder eine GPS-Höhe von 550 m und mehr zeigt und dabei „bereit“ bleibt, ist der Fix
   auch am Gerät bewiesen; das Sensorlog dieser Sitzung zeigt es.
3. **Nicht gelöst (laut `docs/ALGORITHMEN.md`):** Eine Landung an einem Ort mit so einer
   Abweichung wird weiterhin nicht erkannt; der Flug endet dort erst mit „Stopp“.

## Nachtrag von Linux (19.12.2026)

Zu Fund 1: Die Ursache war nicht die Geschwindigkeit des Macs. Im simulierten Flug gilt „ruhig
am Boden“ erst ab etwa 14 s (10 s, nachdem sich das Vario eingeschwungen hat) und endet mit den
ersten Schritten bei 20 s; das Fenster ist also nur 6 s lang, und die Seite fragt alle 10 s an.
Ob eine Anfrage hineinfiel, hing vom Zeitpunkt des Einschaltens ab. Der Selbsttest wartet jetzt
mit dem Einschalten der Thermikpunkte, bis das Vario „ruhig am Boden“ meldet; die Seite fragt
beim Einschalten sofort an. Der simulierte Flug blieb unverändert. Geprüft mit einem Lauf über
300 s (`Ende: 0`, `hotspots switched on: … at page 17 s, calm on the ground ja`, `requests 1`).
In der App selbst ändert das nichts: Dort steht man länger als 6 s am Startplatz.
