# Übergabe UI-Runde, Meilenstein 1 (Grundlage) an den Mac

Stand: 2026-12-07 · Branch `feature/ui-grundlage` (von `main`) · Plan
`docs/superpowers/plans/2026-12-07-ui-runde-meilenstein-1-grundlage.md` · Entwurf
`docs/superpowers/specs/2026-12-07-ui-runde-design.md` (Abschnitt „Beim Planen von Meilenstein 1
ergänzt“)

Meilenstein 1 ist erst fertig, wenn Trail und Sky auf dem Mac gebaut sind, ihre Tests laufen und
die Prüfliste unten am Gerät durch ist. Gemerged wird erst danach.

**Wichtig: Der Swift-Code von Trail wurde unter Linux geschrieben und nie gebaut.** Kein
Swift-Test lief. Der erste Schritt auf dem Mac ist deshalb `apps/trail/scripts/test.sh`.
Übersetzungsfehler dort sind zu erwarten: beheben und jede Korrektur notieren.

## Vorbereitung (auf dem Linux-Rechner mit Server und Base)

- **Der Server bleibt, wie er ist.** Er muss weder neu gebaut noch neu gestartet werden.
- **Keine Migration.** Das Schema von Base ändert sich nicht; ein älteres Base startet danach
  weiter auf denselben Daten. Eine Sicherung ist für diesen Meilenstein nicht nötig.
- **Base aus diesem Branch als Release bauen.** `git fetch`, `git checkout feature/ui-grundlage`,
  dann `(cd apps/base/ui && pnpm install && pnpm build)` und `cargo build --release -p
  zerogrid-base`. Die laufende Base vorher beenden. Starten wie gewohnt.
- **Was bleibt:** Kopplungen, Adressen, die Serveradresse und das Konto bleiben in allen drei
  Apps, wo sie sind. Es ändert sich nur, wo man sie findet.
- Das Repository ist öffentlich: in Fehlerberichten keine echten Namen, Adressen oder Schlüssel;
  als Beispielnamen `alex` und `kim`.

## Was unter Linux geprüft wurde und was nicht

**Geprüft (Linux):**

- `cargo fmt`, `cargo clippy` und `cargo test` für den ganzen Workspace; der Erzeuger der
  Gestaltungswerte (`python3 scripts/make-tokens.py --check`, eigene Tests).
- **Kern:** Ein Kopplungscode setzt die Adresse der Karten, ersetzt eine andere, und ein
  abgelaufener Code ändert nichts (`crates/core-share/tests/send.rs`, drei neue Tests gegen eine
  echte Freigabe).
- **Base:** die Selbsttests in Wegwerf-Ordnern: neu `OUTDOOR_SELFTEST_CONNECTIONS` (Aufbau der
  Einstellungen, „Gerät verbinden“ bei ausgeschalteter Freigabe), dazu Leiste, Koppeln und
  Empfangen, Veröffentlichen, Konten und Abgleich gegen Wegwerf-Server.
- **Sky (Desktop):** der Selbsttest ohne alles, mit Koppeln gegen `share-serve --pair` (der Code
  ersetzt eine andere Adresse, „Verbindung aufheben“ lässt sie stehen, ein Flug wird gesendet)
  und mit Konto gegen einen Wegwerf-Server.

**Nicht geprüft, nur am Mac und auf dem iPhone möglich:**

- **Trail: alles in Swift.** Neu sind `Settings/SettingsScreen.swift`,
  `Settings/ConnectionsView.swift`, `Settings/BaseCode.swift`, `Design/Components.swift`,
  `Design/Tokens.swift` (erzeugt) und die Tests `BaseCodeTests`, `ConnectionStateTests`,
  `testSettingsStartWithAccountAndConnections`, `testUnpairKeepsAddress`. Geändert sind der
  Schirm „Regionen“, „Konto“, das „…“-Menü der Karte und der Scanner. Gelöscht ist
  `Transfer/PairingSection.swift`.
  Stellen, die am ehesten haken: das Einblenden der Einstellungen als Blatt über „Regionen“ und
  über der Karte (`SettingsPresenter`), und die UI-Tests, die Elemente über ihre Kennung suchen.
- **Sky für iOS wurde nicht gebaut.** Am Swift-Teil von Sky ändert sich nichts; der Scanner ließ
  schon alle drei Arten von Codes durch.
- **Das Aussehen der neuen Seiten** auf dem iPhone, hell und dunkel. Unter Linux gibt es nur ein
  Bild der Seite „Verbindungen“ von Base.
- **Sky:** Regionen laden über die neuen Karten (`VARIO_SMOKE_SHARE`, `VARIO_SMOKE_SERVER`) lief
  hier nicht, weil dafür ein Regionspaket nötig ist. Die Felder und Knöpfe dahinter sind
  unverändert, nur verschoben.

## Was neu ist

- **Alle drei Apps:** Die Einstellungen beginnen mit **Konto** und **Verbindungen**.
  „Verbindungen“ hat zwei Karten mit je einem Satz, wofür sie da ist, und einem Zustand
  („● verbunden“, „◐ nur Karten – zum Senden den QR-Code in Base scannen“, „○ nicht verbunden“).
- **Ein QR-Code:** Base zeigt nur noch den Code von **Gerät verbinden** (vorher „Gerät koppeln“).
  Er koppelt und trägt am Gerät die Adresse von Base für die Karten ein. Den QR-Code mit der
  bloßen Adresse gibt es nicht mehr; die Adresse steht weiter als Text da.
- **Ein Scan-Knopf** in Trail und Sky: **QR-Code in Base scannen**. Er nimmt jeden Code von
  ZeroGrid und reicht ihn an die richtige Seite weiter (Kopplung, Konto, reine Adresse).
- **„Verbindung aufheben“** (vorher „Kopplung aufheben“) beendet nur das Senden. Die Adresse
  bleibt, Karten laden weiter.
- **Base:** Einstellungen → **Verbindungen** mit den Karten „Server“ und „Geräte im Heimnetz“.
  Unter „Karten“ steht davon nur noch, was der Server von jeder Region hat.
- **Sky:** Einstellungen → **Konto** und → **Verbindungen** als Unterseiten, „‹ Einstellungen“
  führt zurück. Alles darunter ist unverändert.
- **Trail:** **Einstellungen** als erster Eintrag im „…“-Menü der Karte und als Zahnrad in
  „Regionen“. „Regionen“ zeigt nur noch die Regionen und „Verbindungen öffnen“.
- Gemeinsame Farben und Maße kommen aus `design/tokens.json` (README, Abschnitt „Entwickeln“).
  Am Aussehen der übrigen Ansichten ändert dieser Meilenstein nichts.

## Schritte auf dem Mac

1. **Branch holen.** `git fetch`, `git checkout feature/ui-grundlage`.
2. **Trail bauen und testen:** `apps/trail/scripts/test.sh`. Übersetzungsfehler beheben und jede
   Korrektur notieren (Datei, Zeile, was geändert wurde). Danach müssen die Unit-Tests und die
   UI-Tests im Simulator grün sein, auch die vier neuen.
3. **Sky prüfen und bauen:** `cargo test -p vario-app`, der Desktop-Selbsttest (`cargo build -p
   vario-app && HOME=$(mktemp -d) TMPDIR=$(mktemp -d) VARIO_SMOKE_TEST=1 target/debug/vario-app`;
   der Bericht beginnt mit `settings rows: Konto, Verbindungen (first: true)`), dann für das
   iPhone bauen und installieren wie in `docs/sky/ios-test.md`, Abschnitt 3.
4. **Trail und Sky auf das iPhone installieren, als Update** über die vorhandenen Apps (nicht
   vorher löschen: Prüfung 1 braucht die alten Daten).

## Prüfliste am Gerät

Nach jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden / nicht geprüft und was zu
sehen war).

1. **Update über den Stand von `main`: alles ist noch da.** Vor dem Update haben Trail und Sky
   eine Kopplung mit Base, eine Serveradresse und ein Konto. Nach dem Update, in beiden Apps:
   „Verbindungen“ zeigt Base „● verbunden“ mit der Adresse und den Server „● verbunden“; „Konto“
   zeigt „Angemeldet als …“; Senden an Base und der Abgleich gehen ohne neues Einrichten.
   - Ergebnis:
2. **Adresse ohne Kopplung zeigt „nur Karten“.** In einer App „Verbindung aufheben“ (oder eine
   frisch installierte App nehmen) und die Adresse von Base über „Adresse eingeben“ tippen. Die
   Karte zeigt „◐ nur Karten – zum Senden den QR-Code in Base scannen“; unter „Regionen“ (Trail)
   bzw. in der Regionsliste (Sky) lässt sich eine Region laden.
   - Ergebnis:
3. **„Gerät verbinden“ in Base, Scan in Trail und in Sky.** In Base: Einstellungen →
   Verbindungen → „Gerät verbinden“. Am Gerät: Einstellungen → Verbindungen → „QR-Code in Base
   scannen“. Danach: „● verbunden“ mit der Adresse von Base (auch wenn vorher eine andere
   eingetragen war), Base nennt das Gerät unter „Gekoppelte Geräte“, Karten und (in Trail)
   Routen von Base sind sichtbar, und eine Tour bzw. ein Flug lässt sich senden.
   - Ergebnis Trail:
   - Ergebnis Sky:
4. **Codes werden weitergereicht.** (a) Den Code aus „Gerät verbinden“ unter **Konto** → „Code
   scannen“ lesen: Die App wechselt zu „Verbindungen“ und koppelt. (b) Den Code aus „Gerät
   hinzufügen“ (Base, Seite „Konto“) unter **Verbindungen** → „QR-Code in Base scannen“ lesen:
   Die App wechselt zu „Konto“ und meldet an (oder fragt wie gewohnt nach). Einen fremden Code
   (WLAN, Ticket) lehnt der Scanner mit einem Satz ab.
   - Ergebnis Trail:
   - Ergebnis Sky:
5. **Abgelaufener Code.** In Base „Gerät verbinden“ öffnen, den Dialog schließen (der Code gilt
   dann nicht mehr) und ein vorher gemachtes Foto des Codes scannen, oder 10 Minuten warten. Am
   Gerät steht eine Meldung; Kopplung und Adresse sind unverändert.
   - Ergebnis:
6. **„Verbindung aufheben“ lässt die Karten.** Aufheben (Trail: Rückfrage; Sky: zweimal tippen).
   Danach „◐ nur Karten …“, dieselbe Adresse, Regionen lassen sich weiter laden; „An Base senden“
   führt zu „Verbindungen“. In Sky sind „QR-Code in Base scannen“ und „Verbindung aufheben“
   gesperrt, solange „Start“ läuft.
   - Ergebnis Trail:
   - Ergebnis Sky:
7. **Base.** (a) Unter Verbindungen → Server einen falschen Schlüssel eintragen und „Verbindung
   prüfen“: „Schlüssel falsch“ in der Karte, und die Zeile „Verbindungen“ in der Übersicht zeigt
   den Server nicht als verbunden. Den richtigen Schlüssel eintragen: „● verbunden · … frei“.
   (b) Die Freigabe ausschalten, dann „Gerät verbinden“: Die Freigabe geht an, und der Code
   erscheint. (c) Ohne Konto führt die Zeile „Konto“ zu „Verbindungen“, mit Konto zur Seite
   „Konto“.
   - Ergebnis:
8. **Hell und dunkel.** In Trail und Sky die neuen Seiten in beiden Darstellungen ansehen: alles
   lesbar, dunkel ist reines Schwarz mit dünnem Rand, kein grüner Grund. Die übrigen Ansichten
   sehen aus wie vorher.
   - Ergebnis Trail:
   - Ergebnis Sky:

## Danach

Funde und Korrekturen in eine Datei `docs/superpowers/plans/2026-12-07-ergebnis-ui-grundlage-mac.md`
schreiben (Muster: `2026-12-04-ergebnis-server-mac.md`), committen und pushen. Gemerged wird auf
dem Linux-Rechner, nachdem die Prüfliste durch ist.
