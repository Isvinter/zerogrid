# Ergebnis des Gerätetests: Nachrichten, Meilenstein 2 (Trail)

Stand: 2026-12-12 · Branch `feature/messages-trail`, geprüft ab `a8c9e34` · Übergabe
`docs/superpowers/plans/2026-12-12-uebergabe-nachrichten-trail-mac.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2) und dem iPhone 13 Pro Max.
Trail als Build dieses Branchs über die installierte App gespielt (Daten bleiben). Server, Base
und Sky unverändert (`main`). Der Server meldet `"messages":true`.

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

## Prüfliste am Gerät

Noch offen.
