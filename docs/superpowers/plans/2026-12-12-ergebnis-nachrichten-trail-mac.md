# Ergebnis des Gerätetests: Nachrichten, Meilenstein 2 (Trail)

Stand: 2026-12-12 · Branch `feature/messages-trail`, geprüft ab `a8c9e34` · Übergabe
`docs/superpowers/plans/2026-12-12-uebergabe-nachrichten-trail-mac.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2) und dem iPhone 13 Pro Max.
Trail als Build dieses Branchs über die installierte App gespielt (Daten bleiben). Server, Base
und Sky unverändert (`main`). Der Server meldet `"messages":true`.

**Abweichend von der Prüfliste:** Statt `alex` lief auf iPhone und in Base das eigene Konto des
Testers; das Testkonto `kim` lief im Simulator wie vorgesehen. Unten steht weiter `alex` für das
eigene Konto. Auf dem Mac ist keine Simulator-App mit Oberfläche installiert; `kim` im Simulator
wurde darum von einem Wegwerf-UI-Test gesteuert (anmelden, Liste lesen, Gespräch beobachten mit
Zeitstempeln jeder neuen Nachricht, schreiben, abmelden, Kontoseite lesen), der nicht Teil des
Branchs ist.

**Zusammenfassung:** Der unter Linux geschriebene Swift-Code baute beim ersten Versuch ohne
einen Übersetzungsfehler, auch die nie typgeprüften Seiten (`MessagesEntry`, `MessagesPages`,
`ChatPage`) und die Verdrahtung (`ZeroGridTrailApp`, `AppStart`, `MapScreen`, `MapChrome`,
`TrailSheet`, `SheetModel`, `CoreHost`, `SyncController`). Keine Stelle aus „Worauf der erste
Build am ehesten stößt“ brauchte eine Änderung. Alle Unit- und UI-Tests bestanden im ersten
Lauf, auch die drei neuen `MessagesUITests`. An App und Tests wurde nichts geändert.

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | Bestanden. In `apps/trail/Generated/outdoor_core.swift` stehen `MessageContact`, `ChatInfo`, `MessageInfo`, die Methoden `message…`, `messageTextOk`, `onMessagesChanged()` in `CoreListener` und `UnsyncedInfo.messages`. |
| `xcodegen generate`, Build | Bestanden, ohne Änderung am Code. Keine Warnung in den Dateien dieses Branchs außer `SheetModel.swift:125` (`collapsed` aus nicht isoliertem Kontext), die es schon auf `main` gab. |
| `MessageTextsTests` | 14 von 14 bestanden, im ersten Lauf. |
| `MessagesControllerTests` | 26 von 26 bestanden, im ersten Lauf. |
| `MessagesUITests` | 3 von 3 bestanden, im ersten Lauf. |
| Unit-Tests (`ZeroGridTrailTests`) | 353 von 353 bestanden. |
| Alle UI-Tests (`ZeroGridTrailUITests`) | 124 von 124 bestanden. |
| Build für das iPhone, `devicectl device install app` | Bestanden, als Update über die vorhandene App installiert. |

## Korrekturen

Keine.

## Aufgefallen, nicht geändert

- **Zeit an einer offline geschriebenen Nachricht** (Schritt 9): Beim Empfänger steht sie nach der
  Uhr des Servers richtig unter einer später geschriebenen fremden Nachricht, zeigt aber die Zeit,
  zu der sie auf dem iPhone geschrieben wurde (16:54 unter einer Nachricht von 16:57). Vermutlich
  gewollt; nur notiert.
- **Tastatur im Gespräch** (iPhone SE im Simulator): Geht die Tastatur auf, rückt das Ende des
  Gesprächs nicht mit; die letzte Nachricht liegt halb hinter dem Feld. Klein.

## Prüfliste am Gerät

1. **Update und Schema.** Bestanden.
2. **Erste Runde.** Bestanden.
3. **Text hin und zurück, bei offener App.** Bestanden. (a) iPhone → `kim`: um 16:41 gesendet, im
   Simulator um 16:41:33 da, praktisch sofort. (b) `kim` → iPhone: sofort. (c) Base → `kim`: im
   Simulator da, auf dem iPhone als eigene. (d) `kim` → Base: sofort. Im Simulator war die eigene
   Nachricht von `kim` eine Sekunde `pending`, dann `sent`.
4. **Zähler.** Bestanden.
5. **Lesestand wandert.** Bestanden.
6. **Hinweis.** Bestanden.
7. **Kein Hinweis für das offene Gespräch.** Bestanden.
8. **App im Hintergrund oder gesperrt.** Bestanden, (a) Home-Bildschirm und (b) gesperrt: Base
   behielt die „1“, nach dem Öffnen von Trail stand die Nachricht im Gespräch und die „1“ in Base
   ging weg.
9. **Ohne Netz.** Bestanden. Die Nachricht wartete mit Uhr, ging nach dem Flugmodus hinaus; im
   Simulator steht sie unter der währenddessen geschriebenen Nachricht von `kim`, ungelesen („1“
   am Knopf und in der Liste). Zur angezeigten Zeit siehe „Aufgefallen“.
10. **Tastatur und lange Nachrichten.** Bestanden.
11. **Hochgescrollt bleibt die Stelle.** Bestanden.
12. **Löschen nur bei sich.** Bestanden; im Simulator hatte `kim` danach noch alle Nachrichten.
13. **Abmelden nennt wartende Nachrichten.** Bestanden.
14. **Systembenachrichtigung von Base.** Bestanden; ein Klick holt Base nach vorn.
15. **Gesperrtes Konto.** Bestanden. (a), (c), (d) am iPhone wie beschrieben. (b) im Simulator:
    nach „Jetzt abgleichen“ „Dieses Konto ist gesperrt.“; eine Nachricht von `kim` blieb `pending`
    und kam am iPhone nicht an. Nach dem Entsperren und „Jetzt abgleichen“ ging sie hinaus und kam
    am iPhone an.
16. **Keine Auswahl mehr.** Bestanden mit Einschränkung: Am Server gibt es ein drittes Konto; die
    Auswahl von `kim` bot nur dieses an, nicht `alex`, mit dem es schon ein Gespräch gibt. Der Text
    „Mit allen Konten … schon ein Gespräch.“ war darum nicht zu sehen.
17. **Kontowechsel im Simulator.** Bestanden, in einem Start der App: Entwurf getippt, bleibt nach
    Schließen und Öffnen der Seiten; abmelden („Behalten“): keine Zahl am Knopf, „Melde dich an
    einem Server an, um Nachrichten zu schreiben.“, keine Gespräche, „Zum Konto“ schließt die
    Seite und öffnet „Konto“; wieder angemeldet: Gespräche zurück, Entwurf weg. Ob „auch nicht
    kurz“ etwas von `kim` zu sehen ist, kann ein UI-Test nicht belegen; die Zahl am Knopf war
    schon vorher leer.
18. **Hell und dunkel.** Bestanden.
19. **Kleines iPhone.** Bestanden, im Simulator (iPhone SE 3. Generation, 375 × 667 pt) mit
    `-messageFakes`: Knopf mit Zahl über Kamera und Standort, „Neue Nachricht“ und „Fertig“ in der
    Leiste, Feld (228 pt) und „Senden“ nebeneinander. Zur Tastatur siehe „Aufgefallen“.
20. **Während einer Aufzeichnung.** Bestanden.
