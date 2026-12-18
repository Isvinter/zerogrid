# Ergebnis des Gerätetests: Thermikassistent (Sky)

Stand: 2026-12-18 · Branch `feature/sky-thermikassistent`, geprüft ab `e6b53d5` · Übergabe
`docs/superpowers/plans/2026-12-18-uebergabe-thermikassistent-mac.md`

Getestet auf dem Mac (Xcode 27.2, cargo 1.99.1) und dem iPhone 13 Pro Max.

**Zusammenfassung:** Tests, Desktop-Selbsttest und iOS-Build bestanden ohne Korrektur am Code. Die
Prüfliste am iPhone ist grün, soweit sie am Boden prüfbar ist. Offen bleibt nur, was erst im
Flug zu sehen ist (Prüfliste für den ersten Thermikflug in der Übergabe). Nach der Übergabe darf
der Branch damit gemerged werden.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `cargo test -p vario-app` | 93 von 93 bestanden. |
| `cargo test -p flight-core -p vario-engine -p sensor-sim` | 302 bestanden, 0 gescheitert. |
| `node --test apps/sky/ui/tests/*.test.js` | 44 von 44 bestanden. |
| Selbsttest 150 s | `Ende: 0`. `thermal: view ja \| shift ja \| hold nein \| back nein \| tiles hidden ja \| tiles back nein \| map points 1 \| circle svg dots 20` |
| Selbsttest 300 s | `Ende: 0`. `thermal: view ja \| shift ja \| hold ja \| back ja \| tiles hidden ja \| tiles back ja \| map points 1 \| circle svg dots 28` |
| Selbsttest 450 s | `Ende: 0`. Wie 300 s, dazu `takeoff detected: yes`, `flight phase: airborne · 455 s`, `glide/wind/landing: 8,8\|14 km/h ★★★\|0`. |
| iOS-Build (`cargo tauri ios build --debug --target aarch64 --ci`) | Bestanden. |
| Installation auf dem iPhone (`devicectl`) | Bestanden als Update. Der erste Versuch brach mit „Connection reset by peer“ ab, der zweite ging durch. |

In allen drei Läufen gleich und wie erwartet:

- `assist thermal as expected: ja`, mit `Verlagern` (Pfeil `rotate(333deg)`), `Zentriert · Ø +1,4`
  und `Bart +1,8 · 240 m` (Pfeil `rotate(270deg)`).
- `banner with circle: clear ja | picture shown true | covers nothing | banner 668-760 | circle 238-551, altitude 561-650, wind 561-650, vario 12-141 | window 430×828`
- `assistant: off false (Thermikassistent: aus) -> on true (Thermikassistent: an) | changed hold 60 s back 10 min -> reset hold 20 s back 5 min enabled true shown 20/5`
- `settings rows:` mit zehn Titeln, darunter „Thermikassistent“; `subpages:` zehnmal `true`.
- überall `script errors: []`.

## Prüfliste am iPhone

| Schritt | Ergebnis |
|---|---|
| 1. Update über `main` | Grün. Einstellungen, Kopplung, Konto, Regionen, Lufträume und Flüge sind noch da. |
| 2. Unterseite „Thermikassistent“ | Grün. |
| 3. Kreisbild im simulierten Flug (Mac) | Grün. Alle drei Selbsttest-Läufe sehen gut aus, auch auf einem OLED-Monitor (am nächsten am iPhone). |
| 4. „Instrumente“ und Einstellungen am iPhone | Grün (am Boden gibt es wenig zu sehen). |
| 5. Ablesbarkeit | Sehr gut, unter den Bedingungen am Schreibtisch. Sonne, Cockpit und Oberschenkel stehen noch aus. |
| 6. Luftraumwarnung über dem Kreisbild | Am Mac `banner with circle: clear ja`. Am iPhone am Boden nicht prüfbar; im ersten Flug ansehen. |
| 7. „Stopp“ beim Kreisen | In Ordnung: „Stopp“ darf beim Kreisen erst nach Scrollen erreichbar sein, das Bild bleibt so groß. |
| 8. Bärte auf der Karte | Grün, soweit am Mac im simulierten Flug prüfbar. Am iPhone im ersten Flug. |
| 9. Hinweis am Kartenrand zum Landepunkt (▲) | In den Simulatorläufen in Ordnung. Bleibt vorerst beim ▲. |

## Offen für den ersten Thermikflug

Die Prüfliste „für den ersten Thermikflug“ der Übergabe, besonders: Richtung des Pfeils bei der
eigenen Dämpfung, Verzug von Barometer und GPS im iPhone, die Zeiten 20 s und 5 min, das
Kreisbild am iPhone selbst, die Luftraumwarnung über dem Kreisbild (Schritt 6 oben) und die Bärte
auf der Karte am iPhone (Schritt 8).
