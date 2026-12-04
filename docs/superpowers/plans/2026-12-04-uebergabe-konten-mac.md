# Übergabe Konten in Trail an den Mac (Task 11, Ende Meilenstein 1)

Stand: 2026-12-04 · Branch `feature/accounts` (von `main`) · Plan
`docs/superpowers/plans/2026-12-04-konten-meilenstein-1.md` · Entwurf
`docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md`

Meilenstein 1 ist erst fertig, wenn ein echtes iPhone sich am echten Server angemeldet hat und die
Prüfliste unten durch ist. Gemerged wird erst danach.

## Vor der ersten Anmeldung lesen

- **Erst mit Wegwerf-Daten testen.** Den Gerätetest mit einer Kopie des Datenordners von Base
  machen und gegen einen Testserver, dessen Ordner `data` danach weggeworfen wird. Erst danach mit
  den echten Daten anmelden, und zwar gegen den Ordner `data` des Servers, der bleibt. Grund: Die
  Konten in Base hängen an den Nutzern in diesem Ordner. Geht er verloren oder startet der Server
  unter derselben Adresse mit einem neuen `data`, verliert Base den Zugang; eine neue Anmeldung legt
  einen neuen Nutzer mit anderer Kennung an, und was unter dem alten Konto übernommen wurde, lässt
  sich in der App nicht mehr öffnen (README, Abschnitt „Konten“).
- **Das erste Konto bekommt alles auf dem Rechner.** Die erste Anmeldung in Base übernimmt alle
  Touren, Routen und Flüge ohne Besitzer, auch die, die eigentlich dem anderen Nutzer (`kim`)
  gehören, und auch die Handys, die vorher mit Base gekoppelt wurden. Nichts in diesem Meilenstein
  kann sie danach einem anderen Konto geben.
- **Kein Zurück zu einer älteren Base.** Nach dem ersten Start dieses Branches hat die Datenbank
  Migration 9 (Besitzer); ein älterer Build von Base lehnt sie danach ab. Vorher den Datenordner
  sichern.

## Was unter Linux nicht geprüft werden konnte

- **Swift wurde nie für iOS kompiliert.** Unter Linux gab es nur Ersatzprüfungen (Swift 6.4.2 für
  Linux, ohne SwiftUI, UIKit und Combine):
  - Die Bindings wurden mit `uniffi-bindgen` aus dem Linux-Build von `core-ffi` erzeugt (gleiche
    uniffi-Version wie am Mac); die Namen in der Tabelle unten stammen daraus.
  - `AccountController.swift` wurde gegen diese Bindings mit `swiftc -typecheck` geprüft (mit einem
    Ersatz für `ObservableObject`/`@Published`, auch mit `-strict-concurrency=complete`): ohne Fehler
    und Warnungen. `RegionsController.swift` ebenso, mit Ersatz für `CoreHost`, `MapController`,
    `PlanController`, `ValhallaMobileEngine`: ohne Fehler, keine Warnungen in den geänderten Zeilen.
  - `AccountView.swift`, `ScanSheet.swift`, `RegionsScreen.swift` und `ZeroGridTrailApp.swift`
    brauchen SwiftUI/UIKit und wurden nur mit `swiftc -parse` auf Syntax geprüft.

  **Ein Compilerfehler in den neuen Dateien ist trotzdem wahrscheinlich, zuerst in
  `Account/AccountView.swift`** (SwiftUI: `.alert(_:isPresented:presenting:)` mit `Text` als Titel,
  `.onChange(of:)` mit `String?`, `LabeledContent`, `switch` in `List`), danach in
  `Regions/ScanSheet.swift` (neuer Parameter `forAccounts`).
- **`cargo check` für die iOS-Ziele lief hier nicht** (kein C-Cross-Compiler für `ring`). Der
  Build am Mac (`scripts/build-core.sh`) ist der erste Beweis, dass `core-sync`, `argon2` und
  `rusqlite` für iOS bauen.
- **Die erste Anmeldung auf dem iPhone übernimmt die vorhandenen Touren und Routen in das Konto;
  das lässt sich nicht zurücknehmen.** Den Test auf einem Gerät oder Simulator beginnen, dessen
  Daten sich ändern dürfen (oder vorher die App-Daten sichern). Ohne Konto bleibt alles wie bisher.

## Was neu ist

### Swift (neu und geändert)

- **Neu `Account/AccountController.swift`:** Zustand des Kontos (`accountStatus`), Anmelden mit
  Anmeldename und Passwort, Einladung einlösen, Code scannen (Einladung oder „Gerät hinzufügen“),
  Abmelden. Alle Aufrufe, die den Server fragen, laufen außerhalb des Hauptthreads (wie in
  `TransferController`); solange einer läuft, zeigt die Seite „Einen Moment …“ und nimmt keinen
  zweiten an. `AccountTexts`: die deutschen Fehlertexte wie in Base, „iPhone“ statt „Rechner“;
  die Frage zur Übernahme. Passwörter stehen nur in `SecureField`, werden nach jedem Versuch
  geleert und nie protokolliert; nach der Frage zur Übernahme hält der Controller sie nur, bis sie
  beantwortet ist.
- **Neu `Account/AccountView.swift`:** der Eintrag „Konto“ (`AccountEntry`) und die Seite „Konto“.
- **`Regions/RegionsScreen.swift`:** unter der Zeile „Server“ (und ihrem Hinweis) der Eintrag
  „Konto“; beim Öffnen von „Regionen“ wird der Zustand des Kontos neu gelesen.
- **`Regions/RegionsController.swift`:** hält den `AccountController`. **Das Speichern der
  Serveradresse läuft jetzt außerhalb des Hauptthreads** (`saveServerSource`): Gehört das Konto
  zu einer anderen Adresse, meldet der Kern das iPhone dort vorher ab, und das wartet auf den
  Server. Danach wird der Zustand des Kontos neu gelesen. Der Selbsttest-Status hat zusätzlich
  `account=no_account|signed_in|disconnected`.
- **`Regions/ScanSheet.swift`:** neuer Parameter `forAccounts`. Alle anderen Scanner (Karten-Code
  des Desktops, Koppeln mit Base) lehnen Codes `zerogrid://invite?…` und `zerogrid://login?…` mit
  „Das ist ein Code für ein Konto. Bitte unter ‚Konto‘ scannen.“ ab.
- **`ZeroGridTrailApp.swift`:** legt den `AccountController` mit `UIDevice.current.name` an.

### Kern (Rust, unter Linux getestet)

- Aus Task 10: `crates/core-ffi/src/account.rs`.
- **Neu in diesem Task: `account_check`.** Die Seite „Konto“ fragt beim Öffnen den Server, ob der
  Zugang noch gilt (über die Geräteliste). Ohne diesen Aufruf hätte Trail nie erfahren, dass Base
  das iPhone abgemeldet hat (Prüfliste, Schritt 5): `account_status` liest nur das iPhone. Ist der
  Server nicht erreichbar, bleibt der Zustand, wie er ist. Zwei neue Tests in `account.rs`.

### Namen in den Bindings

Nach `scripts/build-core.sh` muss `apps/trail/Generated/outdoor_core.swift` enthalten (so aus dem
Linux-Build erzeugt):

| Rust | Swift |
|---|---|
| `account_status()` | `accountStatus() throws -> AccountStatus` |
| `account_check()` | `accountCheck() throws -> AccountStatus` |
| `account_sign_in(login, password, device_name, claim)` | `accountSignIn(login:password:deviceName:claim:) throws -> AccountStatus` |
| `account_redeem_invite(code, password, device_name, claim)` | `accountRedeemInvite(code:password:deviceName:claim:) throws -> AccountStatus` |
| `account_redeem_device_code(code, device_name, claim)` | `accountRedeemDeviceCode(code:deviceName:claim:) throws -> AccountStatus` |
| `account_sign_out()` | `accountSignOut() throws` |
| `account_scan(text)` | `accountScan(text:) -> ScannedCode` |
| `AccountStatus` | `state`, `login`, `display`, `server: String`, `unownedTours`, `unownedRoutes: UInt64` |
| `ScannedCode` | `.invite(code: String, server: String?)`, `.login(code: String, server: String)`, `.other` |
| `CoreError::ClaimNeeded` | `CoreError.ClaimNeeded(tours:routes:flights:message:)` |
| `CoreError::TooManyAttempts` | `CoreError.TooManyAttempts(retryAfterS:message:)` |

Kein vorhandener Swift-Code prüft `CoreError` vollständig mit `switch`; alle Stellen fragen nur
`.Failed` ab und bleiben gültig.

## Schritte auf dem Mac

1. **Branch holen, Kern bauen, Bindings neu erzeugen.** `git fetch`, `git checkout
   feature/accounts`. Zur Sicherheit `cargo test -p core-sync -p core-app -p core-ffi`. Dann in
   `apps/trail`: `scripts/build-core.sh && xcodegen generate` (nimmt die neuen Dateien unter
   `Account/` ins Projekt). Scheitert `build-core.sh` an `core-sync`, `argon2`, `ring` oder
   `rusqlite`: die Meldung wörtlich notieren.
2. **Bauen.** Swift-Fehler in den oben genannten Dateien beheben, jede Korrektur im Commit nennen.
3. **Tests.** `scripts/test.sh` ganz (Unit- und UI-Tests). Neue Swift-Tests gibt es nicht; die
   vorhandenen müssen weiter bestehen (die Serveradresse wird jetzt asynchron gespeichert).
4. **Testserver im Heimnetz starten und zwei Nutzer anlegen.** `zerogrid-server` wie im README,
   Abschnitt „ZeroGrid Server“, mit Wegwerf-Ordnern für `library` und `data`, `listen` auf der
   Heimnetz-Adresse des Macs (etwa `192.168.1.20:8770`), `public_url = "http://192.168.1.20:8770"`.
   Dann:

   ```bash
   zerogrid-server --config server.toml user add alex --display Alex
   zerogrid-server --config server.toml user add kim --display Kim
   ```

   Jeder Befehl gibt Code und Link aus. Für Schritt 6 der Prüfliste den Link als QR-Code zeigen,
   etwa mit `qrencode -t ansiutf8 '<Link>'` (Homebrew). Base mit derselben Serveradresse unter
   Karten → Server.

## Prüfliste auf dem iPhone

Nach jedem Schritt das Ergebnis eintragen (bestanden / nicht bestanden und was zu sehen war).

1. Ohne Konto arbeitet Trail wie bisher (aufzeichnen, an Base senden, Karte laden).
   - Auch: Regionen → „Konto“ ist ohne Serveradresse ausgegraut, darunter „Zuerst die Adresse des
     Servers eintragen“.
   - Ergebnis:
2. Einladungscode eintippen, Passwort setzen → Frage zur Übernahme nennt die richtige Zahl → angemeldet.
   - Mit dem Code von `alex`: Konto → „Einladungscode eingeben“, Code, Passwort zweimal,
     „Einlösen“. Die Frage lautet „Die … Touren und … Routen auf diesem iPhone gehören künftig zum
     Konto dieser Einladung.“; Zahlen mit der Liste vergleichen. Einmal „Abbrechen“ (der Code muss
     danach noch gelten), dann „Übernehmen“. Danach „Angemeldet als Alex“ und die Adresse.
   - Ergebnis:
3. In Base erscheint das iPhone unter „Konto → Geräte“.
   - Es steht dort als „iPhone“, nicht mit seinem eigenen Namen: Seit iOS 16 liefert
     `UIDevice.current.name` ohne besondere Berechtigung nur diesen allgemeinen Namen. Zwei iPhones
     sehen in der Liste gleich aus und unterscheiden sich nur durch „seit“ und „zuletzt“.
   - Ergebnis:
4. „Gerät hinzufügen“ in Base, in Trail (nach „Abmelden“) scannen → angemeldet ohne Passwort.
   - „Abmelden“ fragt „Abmelden? Deine Touren bleiben auf diesem iPhone.“ Danach zeigt die Seite
     „Nicht mehr mit dem Server verbunden“, darunter „Auf diesem iPhone liegen Touren des Kontos
     ‚Alex‘. Hier lässt sich nur dieses Konto wieder anmelden.“ und alle drei Wege: „Neu anmelden“
     (Anmeldename vorbelegt), „Code scannen“, „Einladungscode eingeben“. „Code scannen“ mit dem Code
     aus Base → angemeldet ohne Passwort, ohne Frage zur Übernahme. Nennt der Code einen anderen
     Server als eingetragen, fragt Trail vorher „Server … verwenden?“.
   - Ergebnis:
5. In Base das iPhone abmelden → Trail zeigt beim nächsten Öffnen von „Konto“ „Nicht mehr mit dem Server verbunden“; Touren sind noch da.
   - Das prüft der neue Aufruf `account_check` beim Öffnen der Seite. Danach „Neu anmelden“ mit
     dem Passwort: wieder angemeldet.
   - Ergebnis:
6. Die drei Scanner lehnen die jeweils falschen Codes mit dem richtigen Text ab.
   - Regionen → „QR-Code scannen“ (Desktop) und „Mit Base koppeln“ mit einem Einladungs- oder
     Geräte-Code: „Das ist ein Code für ein Konto. Bitte unter ‚Konto‘ scannen.“ Konto → „Code
     scannen“ mit dem Karten-Code oder dem Kopplungscode von Base: „Das ist kein Code für ein
     Konto.“
   - Ergebnis:
7. Passwort mit Umlaut am iPhone gesetzt, in Base damit angemeldet.
   - Etwa beim Einlösen der Einladung von `kim` auf einem zweiten Gerät oder nach `user invite
     alex` (neuer Code setzt ein neues Passwort).
   - Ergebnis:
8. Tour der Frau: ihr iPhone mit Base koppeln, während sie angemeldet ist; abmelden, der Nutzer meldet sich an; sie sendet eine Tour direkt an Base → erscheint nicht beim Nutzer, nach dem Wechsel bei ihr.
   - In den Beispielnamen: ihr iPhone gehört `kim`, der Nutzer ist `alex`. Koppeln in Base, während
     `kim` in Base angemeldet ist; dann in Base abmelden, `alex` meldet sich an.
   - Ergebnis:
9. **Fehler als Liste zurück nach Linux**, mit Schritt, erwartetem und tatsächlichem Verhalten,
   und jede Korrektur am Swift-Code.

## Offene Punkte, die nur das Gerät beantwortet

- **Zweites Konto auf einem iPhone:** Mit Passwort lehnt der Kern ein anderes Konto vor jeder
  Anfrage ab. Mit Einladung oder Gerätecode erst nach der Antwort des Servers; Trail sagt dann
  „Auf diesem iPhone liegen Touren des Kontos ‚…‘. Ein anderes Konto lässt sich erst mit einer
  späteren Version anmelden.“ Bei „Nicht mehr mit dem Server verbunden“ gehen alle drei Wege, für
  dasselbe Konto auch eine neue Einladung („Passwort vergessen“).
- **Bekannte Grenzen:**
  - Der Gerätename ist immer „iPhone“ (siehe Schritt 3); mehrere iPhones eines Kontos lassen sich
    in „Konto → Geräte“ nur an „seit“ und „zuletzt“ unterscheiden.
  - Eine Einladung (oder ein Gerätecode) eines anderen Kontos, auf einem iPhone versucht, das schon
    ein Konto hat, wird abgelehnt und ist danach verbraucht. Bei einer Einladung setzt der Versuch
    außerdem das Passwort dieses anderen Kontos auf das eingetippte.
- **Serveradresse ändern:** Eine andere Adresse unter „Server“ meldet das iPhone beim alten Server
  ab; „Konto“ zeigt danach „Nicht mehr mit dem Server verbunden“. Leeren meldet nicht ab, „Konto“
  bleibt mit Konto erreichbar.
- **Eine Frage nach dem Scannen:** Trail fragt erst, wenn der Scanner geschlossen ist. Ob die
  Frage „Server … verwenden?“ und die Frage zur Übernahme nach dem Scannen zuverlässig erscheinen,
  zeigt erst das Gerät.
