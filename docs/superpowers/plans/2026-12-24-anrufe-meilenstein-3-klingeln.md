# Anrufe, Meilenstein 3: Klingeln bei geschlossener App – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Das iPhone klingelt bei einem Anruf auch gesperrt, mit Trail im Hintergrund oder weggewischt, und das Gespräch lässt sich vom Sperrbildschirm annehmen.

**Architecture:** Der Server weckt schon (seit Meilenstein 1), der Kern kennt `call_woken` und `on_nothing_rings`. Neu ist nur Trail: Der `AppDelegate` nimmt den Weckruf von PushKit an und meldet **sofort** einen Anruf „ZeroGrid“ bei CallKit. Erst danach öffnet er den Kern, ohne Oberfläche. Der `CallController` verbindet den gemeldeten Anruf mit dem, was der Kern erzählt. Kommt die Oberfläche später, übernimmt sie denselben Kern und denselben `CallController`.

**Tech Stack:** Swift 5.9 (iOS 16.4), PushKit, CallKit, XCTest. Rust, Server und Schema bleiben unverändert.

**Spec:** `docs/superpowers/specs/2026-12-21-anrufe-design.md` („Anruf-Weckruf über Apple“, „Angerufen werden“, „Abmelden / Kontowechsel“, „Beim Planen von Meilenstein 1 geändert“ Punkt 1 und 2). Schnittstelle: `crates/core-ffi/src/calls.rs`. Erprobter Wegwerf-Code: `git show origin/spike/anrufe:spikes/anrufe/App/Telefon.swift`.

## Global Constraints

- Branch `feature/anrufe-klingeln`. Nicht pushen ohne Nachfrage. Halt nach Aufgabe 4: Dann braucht es Mac und iPhone.
- Nicht Teil: Server, Kern, Android, Base. Zeigt sich dort ein Fehler, anhalten und berichten.
- **Apples Regel:** `reportNewIncomingCall` läuft in `didReceiveIncomingPushWith` selbst, vor der Rückkehr, ohne `Task`, `await` oder Kern davor. Für **jeden** Weckruf, auch ohne Konto.
- Ein `CoreHost`, ein `CallController`, ein `CallKitSystem` je Prozess.
- `call_push_register`, `call_push_unregister` und das Öffnen des Kerns nie auf dem Hauptthread.
- Weder Log noch Fehlertext nennt Namen, Konto oder Kennzeichen. Erlaubt sind Zeiten und Zustände.
- Ein Fehler hier darf Start, Karte, Aufzeichnung und Nachrichten nicht stören.
- Code und Kommentare Englisch, Doku Deutsch. Keine echten Adressen, Namen, Schlüssel ins Repo. `zerogrid-server` (Wurzel) und `spikes/` nie anfassen; Dateien beim `git add` einzeln nennen. Commits enden mit der `Co-Authored-By`-Zeile des schreibenden Modells.
- Unter Linux wird nichts für iOS gebaut. Berichte trennen: gelaufen, typgeprüft, nur geparst.

## Review Focus

1. Annehmen, solange noch „ZeroGrid“ dasteht → wird gemerkt und angenommen, sobald der Kern den Anruf nennt (Aufgabe 2, `testAnsweringBeforeTheCallIsKnown`).
2. Ablehnen, solange noch „ZeroGrid“ dasteht → der Anruf wird abgelehnt, es klingelt nicht erneut (Aufgabe 2, `testDecliningBeforeTheCallIsKnown`).
3. Der Weckruf kommt, während derselbe Anruf über die offene Verbindung schon klingelt → eine Anzeige (Aufgabe 2, `testAPushForTheCallThatRingsIsTheSameCall`).
4. iPhone neu gestartet und nie entsperrt → der gemeldete Anruf endet, und nach dem Entsperren startet Trail normal (Aufgabe 1, `testAFailedOpeningIsTriedAgain`; Aufgabe 3, `testACoreThatDoesNotOpenEndsTheCall`).
5. Abgemeldet ohne Netz, der Server weckt weiter → der Anruf endet sofort, ohne Namen (Aufgabe 2, `testNothingRingsEndsTheCall`; Aufgabe 3, `testAccessEndedTurnsPushKitOff`).

## Dateien

| Datei (unter `apps/trail/`) | Aufgabe |
|---|---|
| neu `ZeroGridTrail/Core/OpenedOnce.swift`; `ZeroGridTrail/Core/CoreHost.swift`, `ZeroGridTrail/AppStart.swift`, `ZeroGridTrail/ZeroGridTrailApp.swift`, `ZeroGridTrail/Calls/CallSetup.swift` | Start (1) |
| `ZeroGridTrail/Calls/{CallSystem,CallKitSystem,AppCallSystem,CallController,CallCalls,CallFakes,CallTexts}.swift` | Ablauf (2) |
| neu `ZeroGridTrail/Calls/{CallPush,CallWaker,CallWake}.swift`; `ZeroGridTrail/Wake/AppDelegate.swift`, `ZeroGridTrail/ZeroGridTrailApp.swift` | PushKit (3) |
| Übergabe, `docs/TRAIL-IOS.md`, `docs/SERVER.md`, `PLAN.md`, Spec | Abschluss (4) |

---

### Task 1: Ein Kern für Weckruf und Oberfläche

Heute entsteht der Kern erst in `RootView.start()`. Weckt iOS die App im Hintergrund, gibt es keine Oberfläche, also auch keinen Kern.

**Interfaces – Produces:**

```swift
/// Opens something once per process, for whoever comes first. Blocking, from any thread;
/// a failure is not kept, so the next one tries again.
final class OpenedOnce<Value>: @unchecked Sendable {
    init(_ open: @escaping () throws -> Value)
    func get() throws -> Value
}
extension CoreHost { static let shared: OpenedOnce<CoreHost> }
```

**Regeln:**
- `AppStart.run` holt den Kern über `CoreHost.shared.get()`, bei `-resetData` erst nach dem Löschen. Routing, Importe und Kacheln bleiben in `run`: Ein Weckruf braucht sie nicht.
- `CallController.init(host:)` wird zu `init(host: CoreHost, system: CallSystem)`. `onRuns` (`AudioUse.shared.callRuns`) wird dort gesetzt, nicht mehr in `RootView`: Auch ein Anruf ohne Oberfläche hat Vorrang beim Ton.

- [ ] **Step 1: Tests schreiben** (`SharedHostTests`): `testOpensOnceForTwoThreads` (zwei Threads zugleich, `open` läuft einmal, beide bekommen dieselbe Instanz), `testAFailedOpeningIsTriedAgain` (erster Aufruf wirft, zweiter liefert).
- [ ] **Step 2: Rot sehen, umsetzen, grün sehen** (Linux, `run.sh --filter SharedHostTests`).
- [ ] **Step 3: Commit** „Open Trail's core once for whoever comes first“.

### Task 2: Ein Anruf, von dem erst der Weckruf weiß

**Interfaces:**
- Consumes: `CallNews.nothingRings`.
- Produces:

```swift
protocol CallSystem {
    // `ring` as before, plus:
    /// Shows a call before it returns, as Apple wants after a push; `done` hears whether iOS shows it.
    func ringNow(_ id: UUID, name: String, done: @escaping @MainActor (Bool) -> Void)
    func rename(_ id: UUID, name: String)
}
extension CallController {
    /// Apple woke Trail: a call is shown before this returns.
    func woken()
    /// Apple woke Trail before there was a controller: the system was asked to show `id` already.
    /// `shows` as `ringNow` told it, nil if it has not yet; then `wokenShows` follows. What the user
    /// did meanwhile follows as `systemAnswered` or `systemEnded`.
    func woken(shown id: UUID, shows: Bool?)
    func wokenShows(_ id: UUID, _ shows: Bool)
}
struct CallCalls { var woken: () -> Void }          // `core.callWoken()`
enum CallTexts { static let unknown = "ZeroGrid" }
```

`CallController` hält höchstens einen geweckten Anruf ohne Kern-Kennung: `id`, `shows: Bool?`, `answered: Bool`, `declined: Bool`.

**Regeln:**

| Lage beim Weckruf | Anzeige | danach |
|---|---|---|
| nichts läuft | `ringNow(neu, "ZeroGrid")` | `calls.woken()` |
| ein Anruf klingelt hier schon, oder ein geweckter wartet | `ringNow(dieselbe id, ihr Name)`; dass iOS die Doppelung abweist, ändert nichts am Anruf. *Nachtrag:* eine neue `id`, wenn die alte beendet oder von iOS abgewiesen ist (stiller Anruf, oder der Nutzer hat abgelehnt) | `calls.woken()` |
| ein eigener oder angenommener Anruf besteht | `ringNow(neu, "ZeroGrid")`, in `done(true)` sofort `ended(.failed)` | `calls.woken()` nicht |

- Nennt der Kern danach einen klingelnden Anruf, wird daraus **der** Anruf unter der gezeigten `id`: `rename`, kein zweites `ring`. War `answered`: gleich annehmen. War `declined`: `calls.decline`, nichts anzeigen.
- `nothingRings`: `ended(id, .remote)`. Dasselbe, wenn der Kern sich 10 s nicht meldet (eigene Grenze von Trail; der Kern hat 8 s).
- Sagt iOS nein („Nicht stören“): wie bisher `silent`, nicht ablehnen.
- Annehmen ohne bekannten Anruf meldet sofort `onRuns(true)` (Stimme und Notizen geben den Ton frei, bevor CallKit ihn holt) und beim Ende `onRuns(false)`, öffnet aber noch keine Seite. Ist der Anruf inzwischen vorbei, endet die Anzeige, ohne Zeile.
- Zeit im Hintergrund ab dem Weckruf gehalten, wie bei `ring`.
- `reset()` beendet auch einen wartenden geweckten Anruf (`.failed`).
- `CallKitSystem.ring` und `ringNow` teilen sich denselben Weg; `ringNow` ruft `reportNewIncomingCall` vor der Rückkehr auf. Weist CallKit eine `id` ab, die es schon zeigt, bleibt sie in `calls`, und `done` bekommt `true`. *Nachtrag:* Ob es sie zeigt, weiß `CallKitSystem` selbst (`taken`, `asked`), nicht der Fehler; jede andere Abweisung gibt `false` und eine Zeile im Log.

- [ ] **Step 1: Tests schreiben** (`CallControllerTests`): die aus Review Focus 1, 2, 3 und 5, dazu `testAPushShowsACallBeforeItReturns` (nach `woken()` steht `system ringNow ZeroGrid` ohne Warten im Log, vor `core woken`), `testTheNameFollows`, `testNoAnswerOfTheCoreEndsTheCall`, `testAPushDuringATalkShowsAndEndsAtOnce` (das Gespräch bleibt), `testNotDisturbedAfterAPushDeclinesNothing`, `testResetEndsAWokenCall`, `testAnsweringAnUnknownCallTakesTheAudio`; in `standins/tests/CallKitCheck.swift` des Linux-Gerüsts: eine zweite Meldung derselben `id` lässt den Anruf bestehen.
- [ ] **Step 2: Rot sehen, umsetzen.** Der Controller bleibt frei von CallKit, PushKit und UIKit.
- [ ] **Step 3: Prüfen:** Klasse dreimal grün, alle vorhandenen Tests des Controllers unverändert grün; jeder Test aus Review Focus scheitert, wenn seine Regel ausgebaut wird; `CallKitSystem.swift` typgeprüft.
- [ ] **Step 4: Commit** „Show a call from a push before Trail knows who calls“.

### Task 3: PushKit und Anmeldung am Server

**Interfaces – Produces:**

```swift
/// Has the server wake this iPhone for calls. Main actor; without PushKit, for the tests.
@MainActor final class CallPush {
    init(register: @escaping (String, Bool, String) throws -> Void, unregister: @escaping () throws -> Void,
         system: CallPushSystem, topic: String, sandbox: Bool)
    func supportChanged(_ on: Bool);  func tokenArrived(_ token: Data);  func tokenGone()
    func accountChanged();  func accessEnded();  func becameActive()
}
/// PushKit: whether Trail wants pushes for calls, kept over a start (`UserDefaults`, `call.push`).
@MainActor protocol CallPushSystem: AnyObject { var on: Bool { get set } }
/// From a push to the controller, also before there is one. Without PushKit, for the tests.
@MainActor final class CallWaker: CallSystemDelegate {
    /// `open` runs off the main thread, `make` on it, once.
    init(system: CallSystem, background: BackgroundTime, open: @escaping @Sendable () throws -> Host,
         make: @escaping @MainActor (Host, CallSystem) -> CallController)   // `Host` generic
    func pushed()                                    // shows a call before it returns
    func controller(host: Host) -> CallController    // the same one for everybody
}
/// PushKit around it. Lives in the `AppDelegate`, from the launch on.
@MainActor final class CallWake: NSObject, PKPushRegistryDelegate, CallPushSystem {
    func launched()                                  // only on an iPhone, not in tests or with fakes
    func controller(host: CoreHost) -> CallController
    func attach(_ push: CallPush)                    // hands on a token that came before
}
```

**Regeln:**
- `launched()` läuft in `didFinishLaunchingWithOptions`: `CallKitSystem` anlegen, und wenn `call.push` gesetzt ist, sofort `PKPushRegistry` mit `.voIP`. Sonst käme der Weckruf, der die App gestartet hat, nicht an.
- **Weckruf** (`CallWaker.pushed`): Gibt es den Controller schon, `controller.woken()`. Sonst `system.ringNow` mit neuer `id` und Zeit im Hintergrund holen, danach den Kern öffnen, Controller anlegen, `woken(shown: id, shows:)`. Bis dahin ist `CallWaker` der `delegate` des Systems, merkt sich Annehmen, Ende und die Antwort von iOS und gibt sie danach in dieser Reihenfolge weiter. Ein zweiter Weckruf in dieser Zeit meldet dieselbe `id` noch einmal. Legt inzwischen die Oberfläche den Controller an (`controller(host:)`), gilt dasselbe. Öffnet der Kern nicht: `ended(.failed)`, Zeit zurückgeben, nichts behalten; der nächste Weckruf versucht es neu.
- `CallWake` ruft `completion()` nach `pushed()` auf.
- Log (`Logger`, Kategorie `call`): `push arrived`, `reported after … ms`, `core open after … ms`, `caller known after … ms`.
- **Anmelden,** wenn der Server Anrufe kann und ein Zugang da ist: `on = true`, dann mit dem Kennzeichen `register`, einmal je Kennzeichen und App-Start. Ohne Netz: beim nächsten Vorkommen wieder. `wrong_topic`: bis zum nächsten Start nicht mehr. Unabhängig von der Erlaubnis für Mitteilungen und vom Schalter „Mitteilungen bei neuen Nachrichten“.
- **Kontowechsel und Ende des Zugangs:** `on = false` sofort und ohne Netz, dann `unregister`. Offline abgemeldet holt `finishSignOuts` nach (vorhanden: Der Server vergisst das Kennzeichen mit dem Gerät). Ein neues Konto meldet sich neu an. Antworten für das vorige Konto zählen nicht mehr.
- Ein Server ohne Anrufe (`supportChanged(false)`, vom Server gesagt, nicht nur nicht erreicht): `on = false`.
- `RootView` nimmt den Controller aus `CallWake`; Simulator und Attrappen wie bisher.

- [ ] **Step 1: Tests schreiben.** `CallWakerTests`: `testAPushShowsACallBeforeTheCoreOpens`, `testACoreThatDoesNotOpenEndsTheCall` (und der nächste Weckruf geht), `testAnsweredWhileTheCoreOpens`, `testDeclinedWhileTheCoreOpens`, `testTheAppOpensWhileTheCoreOpens` (ein Controller), `testASecondPushWhileTheCoreOpens`. `CallPushTests`: `testRegistersOnceTheServerConnectsCalls`, `testATokenBeforeTheServerWaits`, `testTheSameTokenIsNotToldTwice`, `testWithoutNetworkItTriesAgainInFront`, `testAccessEndedTurnsPushKitOff`, `testALateAnswerForTheLastAccountDoesNotCount`, `testAnUnreachableServerChangesNothing`, `testAWrongTopicIsNotTriedAgain`.
- [ ] **Step 2: Umsetzen.** Hex und `sandbox` aus `WakeController` mitbenutzen, nicht abschreiben.
- [ ] **Step 3: Prüfen:** Tests unter Linux; `CallWake.swift` und `AppDelegate.swift` gegen handgeschriebene Signaturen von PushKit typgeprüft; `swiftc -parse` über alle Swift-Dateien; alle Swift-Tests.
- [ ] **Step 4: Commit** „Ring when Trail is closed“.

### Task 4: Übergabe, Doku, Gesamtprüfung

- [ ] **Step 1: Übergabe schreiben** (`docs/superpowers/plans/2026-12-24-uebergabe-anrufe-klingeln-mac.md`), Aufbau wie bei Meilenstein 2, vollständige Befehle, je Schritt der Rechner, Platzhalter statt echter Angaben. Prüfliste:
  - gesperrt, im Hintergrund, weggewischt, nach einer Stunde Sperre; je im WLAN und im Mobilfunk; Zeiten aus dem Log;
  - annehmen vom Sperrbildschirm, sofort (noch „ZeroGrid“) und nach dem Namen; ablehnen ebenso;
  - Anrufer legt vor dem Annehmen auf: Klingeln endet; niemand nimmt an: wie lange klingelt es gesperrt?
  - Trail vorn: eine Anzeige, kein zweites Klingeln;
  - danach Trail öffnen: Gesprächsseite, Karte und Nachrichten stehen; Weckruf, während eine Aufzeichnung läuft: Track lückenlos;
  - iPhone neu starten, nicht entsperren, anrufen; danach entsperren und Trail öffnen;
  - Flugmodus; „Nicht stören“; Mitteilungen in iOS aus: klingelt trotzdem;
  - abmelden, mit und ohne Netz: klingelt nicht mehr; wieder anmelden: klingelt;
  - drei Weckrufe hintereinander ohne Annehmen, danach klingelt der vierte; Anrufliste von iOS leer.
- [ ] **Step 2: Doku:** `docs/TRAIL-IOS.md` (Abschnitt „Es klingelt nur, solange Trail vorn ist“ ersetzen), `docs/SERVER.md` (falls dort „später“ steht), `PLAN.md`, Spec-Abschnitt „Beim Bauen von Meilenstein 3 ergänzt“.
- [ ] **Step 3: Gesamtprüfung:** alle Swift-Tests unter Linux, `swiftc -parse` über alle Dateien, `git diff main --stat` zeigt keine Änderung unter `crates/` und `apps/server/`, keine echten Angaben im Diff.
- [ ] **Step 4: Commit** „Document ringing with Trail closed and hand it over“. Danach anhalten und dem Nutzer zeigen.

## Festlegungen von Claude zum Gegenlesen

1. Kein eigener Schalter für Anrufe: Wer angemeldet ist, bei dem klingelt es. Ruhe schafft „Nicht stören“ oder ein Fokus von iOS.
2. Anrufe klingeln auch, wenn die Mitteilungen für Nachrichten aus sind.
3. Für den ersten Moment, meist unter einer Sekunde, steht „ZeroGrid“ statt des Namens.
4. Gibt iOS dem gesperrten iPhone weniger als 45 s, hört es dort früher auf zu klingeln (vermutlich nach etwa 30 s). Der Anrufer hört das Freizeichen dann noch bis zum Ende der 45 s.
5. Nach einem Neustart des iPhones klingelt es erst nach dem ersten Entsperren richtig; vorher blitzt der Anruf nur kurz auf.
6. Wurde das Mikrofon noch nie erlaubt und nimmt man gesperrt an, hört der andere nichts, bis Trail vorn ist und iOS fragen darf.
