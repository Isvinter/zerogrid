# Ergebnis des Gerätetests: UI-Runde, Meilenstein 1 (Grundlage)

Stand: 2026-12-07 · Branch `feature/ui-grundlage`, geprüft ab `a8940a5` · Übergabe
`docs/superpowers/plans/2026-12-07-uebergabe-ui-grundlage-mac.md`

Getestet auf dem Mac (Xcode 27.2) und dem iPhone 13 Pro Max. Trail und Sky als Build dieses Branchs
über die installierten Apps von `main` gespielt (Daten blieben). Server unverändert auf Linux, Base
auf Linux als Release-Build dieses Branchs.

**Zusammenfassung:** Alle acht Prüfungen am Gerät bestanden, in Trail und Sky. Offen ist nur
Prüfung 7 (c) „ohne Konto“ in Base, die im End-Check auf Linux nachzuholen ist. Am Mac wurden
eine Korrektur am Code (Trail: „Fertig“ auf den Unterseiten der Einstellungen) und ein
Neubau des Kerns gebraucht; ein Fund zur Benennung in Base (siehe „Funde am Gerät“).

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| Trail: Build | **Ohne einen Übersetzungsfehler**, der unter Linux geschriebene Swift-Code baute auf Anhieb. |
| Trail: `scripts/test.sh`, erster Lauf | 96 UI-Tests, 3 rot: `testSettingsStartWithAccountAndConnections`, `testTypedAddress` (beide: „settings-done“ nicht gefunden), `testUnpairKeepsAddress` (`source` blieb nach dem Koppeln `-`). Unit-Tests alle grün, auch `BaseCodeTests` und `ConnectionStateTests`. |
| Trail: nach den Korrekturen unten | Bestanden: 180 Unit-Tests, `RegionsUITests` (8) und `TransferUITests` (6), darunter die drei vorher roten. Den vollen Lauf aller UI-Tests nicht wiederholt; die übrigen Klassen waren im ersten Lauf grün. |
| Sky: `cargo test -p vario-app` | Bestanden (75 Tests). |
| Sky: Desktop-Selbsttest (`VARIO_SMOKE_TEST=1`) | Bestanden: der Bericht beginnt mit `settings rows: Konto, Verbindungen (first: true)`, `script errors: []`. |
| Sky: iOS-Build (`cargo tauri ios build --debug --target aarch64 --ci`) | Bestanden. |
| Trail: Build für das Gerät (`xcodebuild … -destination 'generic/platform=iOS'`) | Bestanden; beide Apps mit `devicectl device install app` als Update installiert. |

## Korrekturen

1. **Veralteter Kern in Trail (keine Codeänderung).** `apps/trail/scripts/test.sh` baut
   `build/OutdoorCore.xcframework` nicht neu; die vorhandene stammte vom 6.12. Damit fehlte die
   Änderung in `crates/core-app/src/transfer/send.rs` (der Kopplungscode setzt die Kartenadresse),
   und `testUnpairKeepsAddress` scheiterte. Nach `apps/trail/scripts/build-core.sh` grün. Die
   erzeugten Swift-Bindings blieben unverändert. Merke: nach jeder Änderung am Kern zuerst
   `build-core.sh`.
2. **„Fertig“ fehlte auf den Unterseiten der Einstellungen**
   (`apps/trail/ZeroGridTrail/Settings/SettingsScreen.swift`). Der Knopf hing nur an der Liste der
   Übersicht; eine Seite im `NavigationStack` zeigt diese Leiste nicht. Unter „Verbindungen“ und
   „Konto“ ließen sich die Einstellungen nur durch Herunterziehen schließen. Jetzt trägt jede
   Seite denselben Knopf `settings-done`.
3. **Aufgeräumt:** `scripts/__pycache__/*.pyc` waren mit committet; entfernt und in `.gitignore`.

## Prüfliste am Gerät

| Prüfung | Ergebnis |
|---|---|
| 1 Update über `main`: alles ist noch da | **Bestanden.** In Trail und Sky Kopplung, Serveradresse und Konto erhalten; der Abgleich lief sofort von selbst, manuell ebenfalls, in beiden Apps ohne neues Einrichten. Einschränkung Sky: Die Kopplung mit Base bestand dort vermutlich schon vor dem Update nicht mehr (Sky zeigte „nur Karten“, kein Knopf „Verbindung aufheben“; letzter Eintrag in `transfer.log`: gekoppelt am 2.12.). Konto, Server und Adresse blieben erhalten. |
| 2 Adresse ohne Kopplung zeigt „nur Karten“ | **Bestanden** (Trail und Sky). In beiden Apps die Adresse von Base gelöscht und von Hand wieder eingetragen; „nur Karten“ und Laden gehen. In Base die Kopplung aufheben bringt die App direkt in „nur Karten“. Kein Knopf „Verbindung aufheben“ in Sky war richtig: Sky war schon vor dem Update nicht mehr gekoppelt (nur Karten), siehe den Fund unten. |
| 3 „Gerät verbinden“, Scan in Trail | **Bestanden.** „● verbunden“ mit der Adresse von Base, Base nennt das Gerät, Karten und Routen von Base sichtbar, Tour gesendet. |
| 3 „Gerät verbinden“, Scan in Sky | **Bestanden** mit dem richtigen Code: „● verbunden“ mit der Adresse von Base, Base nennt das Gerät, Karten sichtbar, Flug gesendet. Der erste Versuch nahm den Code von „Gerät hinzufügen“ (siehe Fund 1). |
| 4 Codes werden weitergereicht, Trail |**Bestanden.** (a) Kopplungscode unter „Konto“ führt zu „Verbindungen“ und koppelt, (b) Kontocode unter „Verbindungen“ führt zu „Konto“, ein fremder Code wird mit einem Satz abgelehnt. |
| 4 Codes werden weitergereicht, Sky |**Bestanden.** (a) Kopplungscode unter „Konto“ führt zu „Verbindungen“ und koppelt, (b) Kontocode unter „Verbindungen“ führt zu „Konto“, ein fremder Code wird mit einem Satz abgelehnt. |
| 5 Abgelaufener Code | **Bestanden.** Meldung am Gerät; Kopplung und Adresse unverändert. |
| 6 „Verbindung aufheben“ lässt die Karten, Trail | **Bestanden.** Rückfrage, danach „◐ nur Karten …“ mit derselben Adresse, Regionen laden weiter, „An Base senden“ führt zu „Verbindungen“. |
| 6 „Verbindung aufheben“ lässt die Karten, Sky | **Bestanden.** Zweiter Tipp, danach „◐ nur Karten …“ mit derselben Adresse, Regionen laden weiter, „An Base senden“ führt zu „Verbindungen“; Scan und Aufheben gesperrt, solange „Start“ läuft. |
| 7 Base | (a) **Bestanden:** falscher Schlüssel zeigt „Schlüssel falsch“, die Übersicht den Server nicht als verbunden; mit dem richtigen „● verbunden · … frei“. (b) **Bestanden:** „Gerät verbinden“ schaltet die Freigabe ein, der Code erscheint. (c) **Mit Konto bestanden** (die Zeile „Konto“ öffnet die Seite „Konto“). **Ohne Konto nicht geprüft:** „Abmelden“ sperrt Base (Anmeldeschirm seit dem 4.12., so gewollt) und ist nicht „ohne Konto“; dafür eine Base mit leerem Datenordner nötig. Nachzuholen im End-Check auf Linux: Base mit `HOME=$(mktemp -d)` starten, Einstellungen → „Konto“ muss „Verbindungen“ öffnen. |
| 8 Hell und dunkel, Trail |**Bestanden.** Neue Seiten hell und dunkel lesbar, dunkel reines Schwarz mit dünnem Rand, kein grüner Grund; übrige Ansichten wie vorher. |
| 8 Hell und dunkel, Sky |**Bestanden.** Neue Seiten hell und dunkel lesbar, dunkel reines Schwarz mit dünnem Rand, kein grüner Grund; übrige Ansichten wie vorher. |

## Funde am Gerät

1. **„Gerät hinzufügen“ und „Gerät verbinden“ werden verwechselt.** Für Sky wurde in Base der
   Code von „Gerät hinzufügen“ (Konto) gescannt statt der von „Gerät verbinden“. Sky machte das
   Richtige: Der Scanner unter „Verbindungen“ reichte den Code an „Konto“ weiter, ein
   abgelaufener Code wurde abgelehnt, ein neuer angenommen und nach den vorhandenen 5 Flügen
   gefragt; gekoppelt wurde nicht (in `transfer.log` kein Versuch seit dem 2.12.). Kein Fehler im
   Code, aber die beiden Namen liegen zu nah beieinander. Vorschlag für einen späteren
   Meilenstein: deutlicher benennen oder im Dialog sagen, wofür der Code ist (Konto für unterwegs
   / Senden an Base im Heimnetz).

## Nachtrag auf Linux (End-Check)

1. **Prüfung 7 (c) „ohne Konto“ nachgeholt: bestanden.** Base mit leerem Datenordner: Die Zeile
   „Konto“ zeigt „Nicht angemeldet“ und öffnet „Verbindungen“. Der Selbsttest
   `OUTDOOR_SELFTEST_CONNECTIONS` prüft das jetzt mit.
2. **Fehler in Base gefunden und behoben: doppelte Kennung `account-back`.** Der neue Knopf
   „Zurück“ im Abschnitt „Konto“ trug dieselbe Kennung wie der Link „Zurück“ der Anmeldeseite.
   Folge: Der Knopf im Abschnitt war versteckt, sobald die Anmeldeseite bei den bekannten Konten
   stand, und der Link der Anmeldeseite (von „Anderes Konto“ oder „Einladung“ zurück zu den
   bekannten Konten) erschien nie. Der Knopf im Abschnitt heißt jetzt `account-section-back`; der
   Selbsttest `OUTDOOR_SELFTEST_ACCOUNTS` prüft beide (vorher rot, jetzt grün). Am Gerät fiel
   das nicht auf, weil die Seitenleiste auch ohne „Zurück“ weiterführt.
