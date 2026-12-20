# Ergebnis des Gerätetests: 3D-Replay (Sky)

Stand: 2026-12-20 · Branch `feature/flug-replay-3d-sky`, geprüft ab `8bf18fe` · Prüfliste
`docs/sky/replay-geraetetest.md`

Getestet auf dem Mac (Xcode 27.2, cargo 1.99.1) und dem iPhone 13 Pro Max.

**Zusammenfassung:** Tests, Selbsttest des Replays und iOS-Build bestanden auf Anhieb. Am iPhone
waren alle Punkte grün außer 9 bis 11: Bei „Verfolgen“ gingen während des Abspielens Zoomen und
Drehen mit zwei Fingern nicht, Kippen nur nach einigem Herumwischen. Ursache und Korrektur unten
(Fund 1); danach waren auch 9 bis 11 grün.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `node --test apps/sky/ui/tests/*.test.js` | 66 von 66 bestanden (vor und nach der Korrektur). |
| `node --test apps/base/ui/tests/*.test.mjs` | 141 von 141 bestanden; nach der Korrektur 142 von 142. |
| `cargo test -p vario-app` | 147 von 147 bestanden. |
| `cargo test -p flight-core -p vario-engine -p sensor-sim` | alle bestanden, 0 gescheitert. |
| Selbsttest mit `VARIO_SMOKE_REPLAY` (Region `mini`, `sylvenstein.igc`) | `Ende: 0`, `script errors: []`; vor und nach der Korrektur `replay: open ok \| play ok \| pause ok \| still ok \| drag ok \| follow ok \| dark ok \| live ok \| close ok \| start ok \| errors ok`. Damit erstmals mit WebKit auf macOS geprüft. |
| Selbsttest 150 s | `Ende: 0`, `script errors: []`. |
| iOS-Build (`cargo tauri ios build --debug --target aarch64 --ci`) | Bestanden (vor und nach der Korrektur). |
| Installation als Update (`devicectl`) | Bestanden. |
| `(cd apps/base/ui && pnpm build)`, Base' Selbsttest | Nicht am Mac (kein `pnpm`, Base nur auf Linux). Nach der Korrektur am Kern auf Linux nachgeholt (Stand `95bd861`): `pnpm typecheck` und `pnpm build` bestanden, Base' Selbsttest `OUTDOOR_SELFTEST_FLIGHTMAP=fixtures` mit `ok: true` (alle 13 `replay_*` wahr), dazu Skys Selbsttest mit `VARIO_SMOKE_REPLAY` unter WebKitGTK ohne Fehler. |

## Prüfliste am iPhone

| Punkt | Ergebnis |
|---|---|
| 1 bis 6 | Grün. Flüssig, auch bei hohem Tempo. |
| 7, 8 | Grün. |
| 9 bis 11 | Zuerst rot (Fund 1), nach der Korrektur grün; 7 und 8 danach weiter grün. |
| 12 bis 21 | Grün. |
| 22 | Akku 53 % → 49 % in etwa 10 min 30 s (grob 23 % pro Stunde), spürbar warm, nicht heiß. |

## Funde

1. **Zwei-Finger-Gesten bei „Verfolgen“ während des Abspielens wirkungslos.** In MapLibre 5.24
   ruft `jumpTo` `stop()` auf, und das setzt alle Gesten-Handler zurück (`handlers.stop`). Das
   Replay setzte bei „Verfolgen“ in jedem Bild die Kamera per `jumpTo` auf den Schirm, solange
   `isMoving()` falsch war. Eine Geste mit zwei Fingern macht die Karte aber erst nach ihrer
   Schwelle zu einer bewegten; bis dahin wurde sie in jedem Bild gelöscht. Ein Finger kommt
   sofort über die Schwelle (deshalb ging Punkt 7), Kippen nur zufällig zwischen zwei Bildern.
   Im Stand trat es nicht auf. **Korrektur** in `ui-shared/replay/replay-view.js` (Kopie in Sky):
   Der Kern zählt die Finger über `touchstart`/`touchend`/`touchcancel` der Karte und springt
   nicht, solange einer aufliegt; sobald die Geste läuft, hält der Kamera-Hook den Schirm in der
   Mitte. „Verfolgen“ per Knopf springt weiter sofort. Neuer Test in
   `apps/base/ui/tests/replay-view.test.mjs`, zwei Tests zählen jetzt 5 statt 2 Listener.
   Folge: Liegt ein Finger still auf der Karte, wandert der Schirm kurz aus der Mitte; beim
   Loslassen springt die Kamera zurück.
