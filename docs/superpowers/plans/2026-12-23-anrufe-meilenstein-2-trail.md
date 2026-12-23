# Anrufe, Meilenstein 2: Trail bei offener App – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Solange Trail offen ist, kann man aus einer Unterhaltung anrufen und angerufen werden, mit Ton über das Relay, CallKit, Gesprächsseite, Leiste, Netzwechsel und Zeilen in der Unterhaltung.

**Architecture:** Der Kern entscheidet weiter alles über den Ablauf. In Trail verbindet ein `CallController` drei austauschbare Teile hinter Protokollen: die Aufrufe des Kerns (`CallCalls`), das Anrufsystem (`CallSystem`: CallKit auf dem iPhone, eigene Knöpfe im Simulator) und den Ton (`CallSound`: WebRTC). Nur die dünnen Adapter kennen CallKit und WebRTC, deshalb laufen Regeln und Reihenfolgen als Tests unter Linux.

**Tech Stack:** Swift 5.9 / SwiftUI (iOS 16.4), CallKit, AVFAudio, Network, WebRTC 159.0.0 (`stasel/WebRTC`, vorgebaut), Rust/UniFFI nur für den Anhang `call`, XCTest.

**Spec:** `docs/superpowers/specs/2026-12-21-anrufe-design.md` (Abschnitte „Trail (iPhone)“, „Spuren in der Unterhaltung“, „Was der Versuch gezeigt hat“). Schnittstelle des Kerns: `crates/core-ffi/src/calls.rs`, die Kommentare dort gelten. Erprobter Wegwerf-Code: `git show spike/anrufe:spikes/anrufe/App/{Telefon,Model}.swift`. Aussehen: `design/mockups/trail-calls.html`.

## Global Constraints

- Branch `feature/anrufe-trail`. Nicht pushen ohne Nachfrage. Halt nach Aufgabe 6: Dann braucht es Mac und iPhone.
- Nicht Teil: PushKit und Klingeln bei geschlossener App (Meilenstein 3), Android, Base, Halten, Video. Server und Automat im Kern ändern sich nicht; zeigt sich dort ein Fehler, anhalten und berichten.
- WebRTC mit `exactVersion: 159.0.0`. `iceTransportPolicy = .relay`, `sdpSemantics = .unifiedPlan`, `continualGatheringPolicy = .gatherContinually`.
- CallKit: `includesCallsInRecents = false`, `supportsVideo = false`, je 1 Gruppe und 1 Anruf, nur `.generic`; kein Halten, Gruppieren, DTMF.
- Weder Log noch Fehlertext nennt Namen, Konto, SDP, Kandidaten oder Relay-Zugang. Erlaubt sind Kennung des Anrufs, Zustände, Zeiten, Paketzahlen.
- Der `CallListener` kehrt sofort zurück: Er reicht nur an die Hauptwarteschlange weiter, in der Reihenfolge des Kerns. `call_start`, `calls_available`, `calls_known` nie auf dem Hauptthread.
- Ein Fehler bei Anrufen darf Karte, Aufzeichnung, Führung und Nachrichten nicht stören.
- Neue Knöpfe mindestens 44 pt, Farben und Radien aus `ZG`, mit VoiceOver-Namen; hell und dunkel wie im Mockup.
- Code und Kommentare Englisch, Oberfläche und Doku Deutsch. Keine echten Adressen, Namen, Schlüssel ins Repo. `zerogrid-server` (Wurzel) und `spikes/` nie anfassen; Dateien beim `git add` einzeln nennen. Commits enden mit der `Co-Authored-By`-Zeile des schreibenden Modells.
- Unter Linux wird nichts für iOS gebaut. Berichte trennen: gelaufen, typgeprüft, nur geparst. Vorgehen wie in `2026-12-13-uebergabe-nachrichten-anhaenge-trail-mac.md`, Abschnitt „Was unter Linux geprüft wurde und was nicht“; Attrappen in Wegwerf-Ordnern außerhalb des Repos.

## Review Focus

1. Beide rufen sich im selben Moment an → ein Gespräch, eine CallKit-Anzeige; die Kennung des Kerns wechselt darunter (Aufgabe 3, `testBothCallingEachOtherIsOneCall`).
2. Auflegen, bevor der Kern die Kennung geliefert hat (langsamer Server) → der Anruf endet trotzdem, beim anderen klingelt es nicht weiter (Aufgabe 3, `testHangingUpBeforeTheCallHasAnId`).
3. Ansage der Führung, Sprachnotiz oder Abspielen während eines Gesprächs → der Ton des Gesprächs bleibt (Aufgabe 4, `testNothingTakesTheAudioDuringACall`).
4. Es klingelt, das iPhone wird gesperrt, und iOS hält Trail an → das Klingeln hört auf, es klingelt nicht endlos weiter (Aufgabe 3, `testRingingEndsWhenTheTimeInTheBackgroundIsOver`).
5. Angenommen, aber das Mikrofon ist verweigert → das Gespräch steht, und die Seite sagt, dass der andere nichts hört (Aufgabe 3, `testAnsweringWithoutTheMicrophoneSaysSo`).

## Dateien

| Datei (Trail: unter `apps/trail/`) | Aufgabe |
|---|---|
| `crates/core-ffi/src/attachments.rs`; `Shared/AttachmentWords.swift`; `ZeroGridTrail/Messages/{AttachmentTexts,MessageTexts,MessageFakes,ChatPage}.swift`; neu `ZeroGridTrail/Calls/CallTexts.swift` | Zeilen (1) |
| `project.yml`; neu `ZeroGridTrail/Calls/{CallSound,RTCSound}.swift` | Ton (2) |
| neu `ZeroGridTrail/Calls/{CallCalls,CallSystem,CallNetwork,CallController}.swift`; `Core/CoreHost.swift` | Ablauf (3) |
| neu `ZeroGridTrail/Calls/{CallKitSystem,AppCallSystem,AudioUse,Ringback}.swift`; `Guide/TurnAnnouncer.swift`, `Media/{VoiceRecorder,MediaList,MediaController}.swift`, `project.yml` | Anrufsystem und Tonvorrang (4) |
| neu `ZeroGridTrail/Calls/{CallViews,CallWindow,CallFakes,CallRemote}.swift`; `Messages/ChatPage.swift`, `Live/LiveViews.swift`, `AppStart.swift`, `ZeroGridTrailApp.swift`; neu `ZeroGridTrailUITests/CallUITests.swift` | Oberfläche (5) |
| Übergabe, Doku, Spec | Abschluss (6) |

---

### Task 1: Zeilen in der Unterhaltung

**Interfaces – Produces:**
- `core-ffi`: `AttachmentInfo::Call { outcome: String, duration_s: Option<u32> }` statt `Unknown` für `AttachmentView::Call`; `outcome` ist `answered`, `no_answer`, `declined`, `busy`, `cancelled` oder `failed`.
- `CallTexts` (enum, nur Foundation): `static func note(_ message: MessageInfo, calendar: Calendar) -> String?` (nil für andere Anhänge), `static func clock(_ seconds: Int) -> String` (`4:32`, ab einer Stunde `1:04:32`).
- `AttachmentWords`: `call` → `📞 Anruf`, `call_missed` → `📞 Verpasster Anruf`. `MessageTexts.preview`: Bei einem eigenen `call_missed` steht `Du: 📞 Anruf`.

**Regeln:** Wortlaut wie in Base (`callLine` in `apps/base/ui/src/messages-logic.ts`), Uhrzeit dahinter:

| outcome | eigener Anruf | Anruf des anderen |
|---|---|---|
| answered | `Anruf · 4:32 min · 14:30` | ebenso |
| answered ohne Dauer | `Anruf · 14:30` | ebenso |
| answered ab 1 h | `Anruf · 1:04:32 h · 14:30` | ebenso |
| no_answer, cancelled, busy | `Anruf · nicht angenommen · 14:30` | `Verpasster Anruf · 14:30` |
| declined | `Anruf · abgelehnt · 14:30` | `Anruf abgelehnt · 14:30` |
| failed | `Anruf · fehlgeschlagen · 14:30` | ebenso |
| ein unbekanntes Wort | `Anruf · 14:30` | ebenso |

`ChatThread` zeigt sie mit `ChatNote`; `ChatNote` bekommt den Anfang seiner Kennung übergeben: `message-live-N` bleibt, Anrufe heißen `message-call-N`. In allen `switch` über `AttachmentInfo` gilt `.call` als etwas ohne Datei, Karte und Angaben.

- [ ] **Step 1: Tests schreiben.** Rust: Der vorhandene Test, der `Unknown` für einen Anruf erwartet, erwartet `Call` mit Ergebnis und Dauer (`calls_cross_the_boundary`, alle sechs Wörter). Swift: neu `CallTextsTests` mit jeder Zeile der Tabelle, `clock(0) == "0:00"`, `clock(59) == "0:59"`, `clock(3600) == "1:00:00"`; `MessageTextsTests.testAMissedCallOfMineIsPlain`, `testAMissedCallHints` (`Kim: 📞 Verpasster Anruf`); `WakePreviewTests`: beide Wörter.
- [ ] **Step 2: Rot sehen:** `cargo test -p core-ffi calls_cross_the_boundary`.
- [ ] **Step 3: Umsetzen.** `-messageFakes`: Die Unterhaltung mit `kim` bekommt vor `m3` einen Anruf von 272 s und einen verpassten von ihr.
- [ ] **Step 4: Prüfen:** `cargo test -p core-ffi`, `cargo fmt --all --check`, clippy wie in der CI; Swift-Anbindung unter Linux erzeugen, die Text-Tests laufen lassen, `swiftc -parse` über alle Swift-Dateien.
- [ ] **Step 5: Commit** „Show the lines of calls in Trail's conversations“.

### Task 2: Ton über WebRTC

**Interfaces – Produces:**

```swift
/// What the core orders, done one after the other; its answers go to `onEvent`. Main actor.
protocol CallSound: AnyObject {
    var onEvent: ((_ call: String, _ event: CallMediaEvent) -> Void)? { get set }
    func perform(_ order: CallMediaOrder, call: String)
    func setMuted(_ on: Bool)          // holds also for a connection opened later
    func close()                       // at once, drops waiting orders
}
/// One WebRTC connection; the real one is `RTCPeer`, tests use a fake.
protocol CallPeer: AnyObject {
    var onCandidate: ((_ sdp: String, _ mid: String?, _ index: Int32) -> Void)? { get set }
    var onState: ((CallPeerState) -> Void)? { get set }   // .connected, .disconnected, .failed
    func offer(restart: Bool) async throws -> String      // creates and sets it as local
    func answer(to sdp: String) async throws -> String    // sets remote, creates, sets local
    func accept(answer sdp: String) async throws
    func add(sdp: String, mid: String?, index: Int32) async throws
    func use(_ access: CallAccess)
    func setMuted(_ on: Bool)
    func close()
}
```
- `OrderedSound: CallSound` (`CallSound.swift`, ohne `import WebRTC`), `init(open: @escaping (CallAccess) -> CallPeer?)`.
- `RTCPeer: CallPeer` und `static func RTCPeer.open(_ access: CallAccess) -> CallPeer?` (`RTCSound.swift`).

**Regeln:**
- Ein Auftrag beginnt erst, wenn der vorige fertig ist. `Open` mit `offer` und `Restart` ergeben genau ein `Offer`, `SetOffer` genau ein `Answer`. Scheitert einer, geht kein Ereignis hinaus, und der nächste Auftrag läuft.
- Eigene Kandidaten, die während `offer`/`answer` entstehen, warten, bis deren SDP gemeldet ist; danach gehen sie in ihrer Reihenfolge hinaus.
- Nach `Close` und nach einem `Open` für einen anderen Anruf kommt vom alten nichts mehr, auch keine Antwort, die noch unterwegs war.
- `Restart`: erst `use(access)`, dann `offer(restart: true)`. `Renew`: nur `use(access)`.
- `RTCPeer` meldet den Zustand aus `RTCPeerConnectionState` (`didChangeConnectionState`), nicht aus dem ICE-Zustand, damit „verbunden“ auch die Verschlüsselung einschließt. Rückrufe von WebRTC gehen auf die Hauptwarteschlange. Audiospur mit den Voreinstellungen von WebRTC (Echo-Unterdrückung an), kein Bild.
- Messen: `RTCPeer` schreibt ins Log (`Logger`, Kategorie `call`, Stufe `notice`) Millisekunden seit `Open` für `verbunden` und das erste empfangene Tonpaket (Statistik alle 200 ms, bis es da ist, höchstens 10 s), danach alle 10 s RTT, Jitter, verlorene und empfangene Pakete, bei jedem Neustart die Dauer bis wieder verbunden.

- [ ] **Step 1: Tests schreiben** (`CallSoundTests`, mit nachgebautem `CallPeer`, dessen Antworten der Test freigibt): `testOrdersRunOneAfterTheOther`, `testCandidatesWaitForTheirOffer`, `testCandidatesWaitForTheirAnswer`, `testAFailedOfferSaysNothingAndGoesOn`, `testRestartUsesTheNewAccessFirst`, `testRenewMakesNoOffer`, `testNothingComesAfterClose`, `testMutedBeforeItOpens`.
- [ ] **Step 2: Umsetzen.** Paket `WebRTC` in `project.yml`, nur am Ziel `ZeroGridTrail`.
- [ ] **Step 3: Prüfen:** Tests unter Linux; `RTCSound.swift` gegen von Hand geschriebene Signaturen typgeprüft, die aus den Headern des Pakets 159.0.0 stammen (Zip aus `Package.swift` des Tags, Prüfsumme vergleichen).
- [ ] **Step 4: Commit** „Carry the sound of a call over WebRTC in Trail“.

### Task 3: Ablauf in Trail

**Interfaces:**
- Consumes: `CallSound` (2), `CallTexts` (1), `BackgroundTime`, `PermissionAsking`.
- Produces:

```swift
/// The core's calls as closures (as `LiveCalls`); `init(core: CoreApp)`.
struct CallCalls {
    var available: () throws -> Bool;  var known: () throws -> Bool
    var start: (_ peer: String) throws -> String
    var answer, decline, hangup: (String) -> Void
    var listen: (Bool) -> Void;        var networkChanged: () -> Void
    var media: (String, CallMediaEvent) -> Void
}
/// CallKit or, in the simulator, the app itself. `id` is made by Trail and stays for the whole
/// call, also when the core's id changes.
@MainActor protocol CallSystem: AnyObject {
    var delegate: CallSystemDelegate? { get set }
    var showsIncoming: Bool { get }                     // false: the app shows its own page
    func start(_ id: UUID, name: String)
    func ring(_ id: UUID, name: String) async -> Bool   // false: iOS does not let it ring
    func answer(_ id: UUID);  func end(_ id: UUID);  func setMuted(_ id: UUID, _ on: Bool)
    func connecting(_ id: UUID);  func connected(_ id: UUID)
    func ended(_ id: UUID, _ why: CallSystemEnd)        // .remote, .unanswered, .elsewhere, .failed
}
@MainActor protocol CallSystemDelegate: AnyObject {
    func systemStarted(_ id: UUID);  func systemAnswered(_ id: UUID);  func systemEnded(_ id: UUID)
    func systemMuted(_ id: UUID, _ on: Bool);  func systemAudio(active: Bool);  func systemReset()
}
struct CallShown: Equatable { let id: UUID; let peer, name: String; let outgoing: Bool
                              var phase: CallPhaseInfo; var talkingSince: Date? }
@MainActor final class CallController: ObservableObject, CallSystemDelegate {
    @Published private(set) var shown: CallShown?   // stays 2 s after the end, for the reason
    @Published private(set) var supported: Bool;  @Published private(set) var muted: Bool
    @Published var pageOpen: Bool;  @Published var message: String?;  @Published var microphoneMissing: Bool
    func refreshSupport();  func setInFront(_ on: Bool);  func reset()
    func call(peer: String, name: String);  func answer();  func decline();  func hangup();  func toggleMute()
    func told(_ call: CallInfo);  func ordered(_ call: String, _ order: CallMediaOrder)
}
```
- `CoreHost.callNews: AnyPublisher<CallNews, Never>` mit `enum CallNews { case call(CallInfo), media(String, CallMediaOrder), nothingRings }`: ein eigener Listener, gleich nach `open` mit `setCallListener` gesetzt, **ein** Strom, damit die Reihenfolge bleibt.
- `CallNetwork` (Protokoll `CallNetworkWatching { var connected: Bool { get }; var onChange: (() -> Void)? { get set } }`) über `NWPathMonitor`; Abdruck `NetworkPrint(connected: Bool, interfaces: [String], gateways: [String])`. Gemeldet wird 300 ms nach der letzten Änderung, nur bei anderem Abdruck und nur mit Netz.

**Regeln:**
- `setInFront(true)` bei `.active`, `false` nur bei `.background`: ruft `listen`; beim Vorkommen auch `refreshSupport` (erst `known`, dann `available`; ein Fehler lässt den letzten Stand).
- **Anrufen:** ohne Netz `Kein Netz – Anruf nicht möglich`, sonst nichts. Mikrofon beim ersten Mal fragen; verweigert: kein Anruf, `microphoneMissing`. Klingelt gerade ein Anruf genau dieses Kontakts, nimmt der Knopf ihn an. Läuft ein anderer: `Du bist schon in einem Anruf`. Sonst `system.start`, und erst in `systemStarted` `calls.start` abseits des Hauptthreads.
- **Zuordnung:** Die erste Nachricht mit `outgoing` für diesen Kontakt oder die Rückgabe von `start` liefert die Kennung des Kerns. Kommt für den laufenden Kontakt eine andere Kennung, solange kein `Over` kam, ersetzt sie die alte unter derselben `UUID` (gleichzeitiges Anrufen). Wird vorher aufgelegt, wird der Wunsch gemerkt und die Kennung bei ihrem Eintreffen aufgelegt.
- **Angerufen:** `Incoming` meldet `system.ring` genau einmal je Kennung. Sagt iOS nein („Nicht stören“), bleibt es hier still, und der Kern wird **nicht** abgelehnt, denn das beendete den Anruf für alle Geräte.
- **Mikrofon beim Annehmen:** Ist es noch nicht gefragt, fragt Trail nach dem Annehmen, sobald es vorn ist. Ist es verweigert, läuft das Gespräch, und `microphoneMissing` ist wahr.
- **Ende:** Selbst beendet: `system.end`, der Kern folgt in `systemEnded` (`decline`, solange es hier klingelt, sonst `hangup`); kein `ended` hinterher. Vom Kern beendet: `system.ended`, `no_answer` → `.unanswered`, `elsewhere` → `.elsewhere`, `failed`, `unavailable`, `no_server`, `signed_out` → `.failed`, sonst `.remote`. Danach immer `sound.close()`.
- **Grund auf der Seite,** 2 s, beim eigenen Auflegen sofort zu: `busy` `Besetzt`, `declined` `Abgelehnt`, `no_answer` `Nicht angenommen`, `unavailable` `Nicht erreichbar`, `no_server` `Server nicht erreichbar`, `failed` `Verbindung abgebrochen`, `hangup` `Beendet`. Bei einem Anruf, der hier nur klingelte, erscheint nichts.
- Fehler von `start`: `calls_unsupported` `Dieser Server kann keine Anrufe`, `call_running` `Du bist schon in einem Anruf`, `no_such_contact` und `not_signed_in` wie `MessageTexts.error`, sonst `Server nicht erreichbar`; dazu `system.ended(.failed)`.
- **Zeit im Hintergrund:** vom Beginn des Klingelns oder Anrufens bis `systemAudio(active: true)` oder zum Ende gehalten. Läuft sie beim Klingeln ab: `system.ended(.unanswered)`, der Kern bleibt unberührt (der Server schreibt den verpassten Anruf). Läuft sie beim eigenen Anrufen ab: auflegen.
- `reset()` (Kontowechsel): beendet die Anzeige, schließt den Ton, vergisst Kennungen, liest `supported` neu. `systemReset()`: auflegen und schließen.

- [ ] **Step 1: Tests schreiben** (`CallControllerTests`, `CallNetworkTests`): die vier aus Review Focus 1, 2, 4 und 5, dazu `testStartWaitsForTheSystem`, `testTheNewsMayComeBeforeTheId`, `testNoNetworkStartsNothing`, `testNoMicrophoneStartsNothing`, `testTheButtonAnswersWhoRingsAlready`, `testAnIncomingCallRingsOnce`, `testNotDisturbedDeclinesNothing`, `testDecliningWhileItRings`, `testHangingUpWhileTalking`, `testAnsweredElsewhereStopsTheRinging`, `testOwnHangupReportsNoEnd`, `testEveryReasonHasItsWords`, `testMuteFromBothSides` (Knopf und CallKit, ohne Schleife), `testResetEndsEverything`, `testMinutesGoOnFromTheCore`, `testOrdersGoToTheSoundInOrder`; Netz: `testTheSameNetworkSaysNothing`, `testATunnelIsAnotherNetwork`, `testLosingTheNetworkWaitsForTheNext`, `testABurstIsOneChange`.
- [ ] **Step 2: Umsetzen.** `CallController` bleibt frei von CallKit, WebRTC, UIKit und AVFoundation.
- [ ] **Step 3: Prüfen:** beide Testklassen unter Linux dreimal hintereinander grün; jeder Test aus Review Focus scheitert, wenn seine Regel ausgebaut wird.
- [ ] **Step 4: Commit** „Run calls in Trail between the core, the system and the sound“.

### Task 4: CallKit, Simulator und Vorrang beim Ton

**Interfaces:**
- Consumes: `CallSystem`, `CallSystemDelegate` (3).
- Produces: `CallKitSystem: CallSystem` (`showsIncoming = true`); `AppCallSystem: CallSystem` (`false`; bestätigt alles sofort und schaltet die Audio-Sitzung selbst, für Simulator und `-callFakes`); `Ringback { func start(); func stop() }`; `CallRoute: ObservableObject { @Published private(set) var speaker: Bool; @Published private(set) var earpiece: Bool; func toggleSpeaker() }`; `@MainActor final class AudioUse: ObservableObject { static let shared; @Published var callRuns: Bool }`.

**Regeln:**
- Audio-Sitzung: `playAndRecord`, `voiceChat`, `.allowBluetooth` als WebRTC-Voreinstellung; `useManualAudio = true`, `isAudioEnabled` nur zwischen `didActivate` und `didDeactivate`. Auf dem iPhone ruft Trail für Anrufe nie selbst `setActive`; eingestellt wird vor dem `fulfill` von Start und Annehmen. Wird das Mikrofon erst im Gespräch erlaubt, `isAudioEnabled` einmal aus und an.
- `CXStartCallAction`, `CXAnswerCallAction`, `CXEndCallAction` werden sofort erfüllt. Scheitert eine Anfrage an CallKit, meldet das System beim Starten und Beenden `systemEnded`, beim Annehmen nichts.
- Freizeichen (425 Hz, 1 s an, 4 s aus, leise, im Speicher erzeugt) vom Zustand `Ringing` bis zum Annehmen oder Ende. Es hält nebenbei Trail wach, wenn man beim Anrufen sperrt.
- `AudioUse.callRuns` ist wahr vom eigenen Anrufen oder vom Annehmen bis zum Ende. Solange es wahr ist: `SystemSpeaker` schweigt (Vibration und Mitteilung der Führung bleiben), `VoicePlayer` hält an und startet nicht, eine laufende Sprachnotiz endet vorher und bleibt gespeichert, eine neue zeigt `Während eines Anrufs geht keine Sprachnotiz`. Keiner der drei ruft in dieser Zeit `setCategory` oder `setActive`, auch nicht `setActive(false)` beim Aufräumen.
- `project.yml`: `voip` in `UIBackgroundModes` (ohne das meldet CallKit keinen Anruf); Mikrofontext: `Nimmt Sprachnotizen zu deiner Tour auf und überträgt deine Stimme bei Anrufen.`

- [ ] **Step 1: Tests schreiben:** `AudioUseTests.testNothingTakesTheAudioDuringACall` (alle drei gegen eine nachgebaute Audio-Sitzung hinter `protocol AudioSessionUsing { func use(...) throws; func release() }`, auch das Aufräumen einer Ansage, die beim Beginn noch lief), `testAVoiceNoteIsKeptWhenACallBegins`, `testSpeechComesBackAfterTheCall`; `RingbackTests.testOneSecondOnFourOff` (Samples).
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen:** Tests unter Linux, soweit ohne AVFoundation; `CallKitSystem.swift` gegen handgeschriebene Signaturen typgeprüft; `project.yml` als YAML gelesen; vorhandene Tests von Führung und Medien weiter grün.
- [ ] **Step 4: Commit** „Ring with CallKit and keep the audio of a call to itself“.

### Task 5: Oberfläche

Vor dem Beginn muss die Wahl des Nutzers zwischen A und B im Mockup feststehen; sie wird unten unter „Am Mockup entschieden“ eingetragen. Beschrieben ist A.

**Interfaces – Produces (Kennungen fest):**
- `CallButton` (`call-start`, VoiceOver `Kim anrufen`) in der Titelleiste links neben „⋯“; nur wenn `calls.supported` und `messages.canWrite(to: peer)`. `message` und `microphoneMissing` erscheinen in der Unterhaltung wie die Hinweise zu „+“ (`call-message`, `PermissionNotice(.microphone)`).
- `CallPage` (`call-page`): Name, Zustand (`call-state`: `Ruft an …`, `Klingelt …`, `Verbindet …`, Dauer, oder der Grund am Ende), `Verbindung wird wiederhergestellt …` (`call-reconnecting`), `Kein Zugriff auf das Mikrofon: Kim hört dich nicht.` mit `Einstellungen` (`call-no-microphone`), `Stumm` (`call-mute`), `Lautsprecher` (`call-speaker`), `Auflegen` (`call-hangup`), Pfeil (`call-minimize`). Klingelt es und `showsIncoming` ist falsch: `Annehmen` (`call-answer`) und `Ablehnen` (`call-decline`). Im Querformat stehen Name und Knöpfe nebeneinander; bei großer Schrift scrollt der obere Teil, die Knöpfe bleiben.
- `CallBar` (`call-bar`, `call-bar-hangup`): solange ein Anruf besteht und die Seite weggelegt ist. Sie steht in `LiveStrip` und `LivePageStrip` über der Leiste des Live-Standorts, damit jede Seite sie ohne eigenen Aufruf hat; Umgebung `callSight` neben `liveSight`. Beide Streifen nehmen weiter keinen Platz, wenn nichts läuft.
- `CallWindow`: eigenes `UIWindow` über allem (Ebene `.normal + 1`), damit die Seite nicht von offenen Blättern abhängt und kein Blatt schließt. Beim Öffnen geht die Tastatur zu. Während die Seite offen ist, steht sie in `OpenPages` als `.look`: Eine angetippte Mitteilung legt sie weg. Der Abstandssensor läuft nur, während die Seite sichtbar ist und der Ton am Hörer liegt.
- Seite öffnet sich beim eigenen Anrufen und nach dem Annehmen; ein auf dem Sperrbildschirm angenommener Anruf zeigt sie beim nächsten Vorkommen.
- `-callFakes` (schließt `-messageFakes` ein; `kim` klingelt nach 0,5 s, nimmt nach 1 s an) und `-callFakeIncoming` (`kim` ruft 1 s nach dem Start an): `AppCallSystem`, Ton-Attrappe, Mikrofon erlaubt.
- `CallRemote`, nur `#if DEBUG && targetEnvironment(simulator)`: Darwin-Benachrichtigungen `de.zeibig.zerogrid.trail.call.{start,answer,decline,hangup,mute}`; `start` ruft den Kontakt der obersten Unterhaltung an.
- `ZeroGridTrailApp`: `CallKitSystem` auf dem iPhone, `AppCallSystem` im Simulator; `scenePhase` → `setInFront`, auch am Ende von `start()`; `account.onChanged` → `reset()`; Ende des Zugangs (`signed_out`) → `reset()`.

- [ ] **Step 1: UI-Tests schreiben** (`CallUITests`): `testCallsAndHangsUp` (Knopf → Seite → `0:0…` → Auflegen → weg), `testMinimizedCallShowsTheBar` (Pfeil → Leiste in der Unterhaltung, über der Karte und in der Statistik → Tipp → Seite), `testAnswersAnIncomingCall`, `testDeclinesAnIncomingCall`, `testNoButtonWithoutCalls` (`-messageFakes` allein).
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen:** `swiftc -parse` über alle Swift-Dateien; jede Kennung der UI-Tests und dieses Plans kommt im Code vor; reine Teile typgeprüft; alle Linux-Tests aus 1 bis 4 noch einmal.
- [ ] **Step 4: Commit** „Add the call page, its bar and the button to Trail“.

### Task 6: Übergabe, Doku, Gesamtprüfung

- [ ] **Step 1: Übergabe schreiben:** `docs/superpowers/plans/2026-12-23-uebergabe-anrufe-trail-mac.md`, Aufbau wie bei 3b: vollständige Befehle, je Schritt der Rechner, Platzhalter statt echter Adressen und Namen. Zuerst `scripts/build-core.sh`, `xcodegen generate`, Unit-Tests (`CallSoundTests` und `CallControllerTests` zuerst), UI-Tests, dann das iPhone. Dazu die Fernbedienung des Simulators ohne Fenster und wie man das Log der Kategorie `call` liest. Ergebnis nach `2026-12-23-ergebnis-anrufe-trail-mac.md`. Prüfliste (iPhone `alex`, Simulator `kim`):
  - Anruf in beide Richtungen im Heim-WLAN **und im Mobilfunk durch das VPN** (das Relay durch das VPN mit den neuen Firewall-Regeln ist noch unbewiesen); Zeit bis zum ersten Ton je fünfmal aus dem Log;
  - ablehnen, nicht annehmen (45 s), besetzt (`call-cli` als drittes Gerät), beide zugleich, auflegen während es klingelt, auf jeder Seite;
  - Klingeln und dabei sperren: klingelt es die vollen 45 s? Danach annehmen vom Sperrbildschirm; eigenes Anrufen und dabei sperren;
  - WLAN verlassen und zurück während des Gesprächs, Sekunden ohne Ton; 25 s Flugmodus: endet mit Grund; Server neu starten: Gespräch läuft weiter;
  - 20 min Gespräch gesperrt, dabei Aufzeichnung und Führung mit Ansage: Track lückenlos, Gespräch ungestört, Ansage danach wieder da;
  - Bluetooth, Lautsprecher, Stumm auf der Seite und in iOS; Bildschirm am Ohr dunkel; Telefonanruf dazwischen; „Nicht stören“;
  - Mikrofon verweigert, dann im Gespräch erlaubt; abmelden im Gespräch; Zeilen in Trail und Base; Anrufliste von iOS leer; VoiceOver auf der Seite.
- [ ] **Step 2: Doku:** Anrufe in der Trail-Doku unter `docs/` (nur bei offener App), `PLAN.md`, Spec-Abschnitt „Beim Bauen von Meilenstein 2 ergänzt“ mit den Festlegungen unten.
- [ ] **Step 3: Gesamtprüfung,** Ausgaben in den Bericht: `cargo fmt --all --check`; clippy wie in der CI; `cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors`; `swiftc -parse` über alle Swift-Dateien; alle Linux-Läufe der Swift-Tests; keine echten Adressen oder Namen im Diff.
- [ ] **Step 4: Commit** „Document calls in Trail and hand them over“. Danach anhalten und dem Nutzer zeigen.

## Am Mockup entschieden

(Offen: Bild 3 · A, ganze Seite, oder Bild 5 · B, Karte über der Landkarte. Vorschlag: A.)

## Festlegungen von Claude zum Gegenlesen

1. Während eines Gesprächs spricht die Führung keine Abbiegehinweise; Vibration und Mitteilung bleiben.
2. Sprachnotizen gehen im Gespräch nicht. Eine laufende endet beim Anrufen oder Annehmen und bleibt gespeichert.
3. Der Anrufer hört ein leises Freizeichen.
4. Bei „Nicht stören“ bleibt Trail still und lehnt nicht ab; danach steht „Verpasster Anruf“ in der Unterhaltung.
5. Wer auf den Telefon-Knopf tippt, während genau dieser Kontakt anruft, nimmt damit an.
6. Hält iOS ein gesperrtes iPhone beim Klingeln an, bevor 45 s um sind, hört es dort früher auf. Ob das vorkommt, zeigt der Gerätetest; Meilenstein 3 weckt dann über Apple.
7. Nach diesem Meilenstein klingelt es nur, solange Trail vorn ist. Sonst sieht der Anrufer „Nicht angenommen“.
8. Messwerte zu Verbindung und Ton stehen im Systemlog des iPhones, ohne Namen; eine Anzeige in Trail gibt es nicht.
