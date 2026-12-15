# Nachrichten, Meilenstein 5: Weckruf über Apple – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eine neue Nachricht erscheint auf dem iPhone als Mitteilung mit Name und Text, auch wenn Trail zu ist; Apple erfährt nur, dass und wann eine kam.

**Architecture:** Der Server schickt nach dem Speichern nebenher einen Weckruf mit fester Beschriftung und Zufallszahl an Apple (neues Modul `wake`). Eine Mitteilungs-Erweiterung in Trail tauscht die Zahl mit einem eigenen schwachen Schlüssel durchs VPN gegen Name und Text. Trail selbst meldet das Gerät über den Kern an und ab und regelt Antippen, Banner und Aufräumen; Datenbank und Abgleich ändern sich nicht.

**Tech Stack:** Rust (axum, rusqlite, reqwest mit HTTP/2 und rustls, ring, UniFFI), Swift 5.9 / SwiftUI (iOS 16.4), UserNotifications, XCTest, xcodegen.

**Spec:** `docs/superpowers/specs/2026-12-15-nachrichten-weckruf-design.md`. Erprobter Code der Erweiterung: Branch `spike/apple-weckruf`, `spikes/apple-weckruf/` (nur ansehen, nie mergen).

## Global Constraints

- Branch `feature/messages-wakeup` (von `main`). Nicht pushen ohne Nachfrage. Halt am Ende (Aufgabe 7); gemerged wird erst nach dem Gerätetest.
- Nicht Teil: Abgleich in der Erweiterung, Zahl am App-Symbol, Bilder in Mitteilungen, Antworten aus der Mitteilung, Stummschalten je Gespräch, Base, Sky, Android.
- Zu Apple geht genau: Titel „ZeroGrid“, Text „Neue Nachricht“, `mutable-content: 1`, `sound: default`, `wake` (32 Hex-Zeichen, zufällig). Kein `thread-id`, kein `apns-collapse-id`. Priorität 10, Art `alert`, Haltbarkeit 7 Tage.
- Feste Werte: Vorschau höchstens 500 Zeichen (Unicode-Skalare); Zufallszahl 16 Byte, gilt 7 Tage; Vorschau-Schlüssel 32 Byte als 64 Hex-Zeichen; Erweiterung höchstens 3 s je Versuch und 15 s insgesamt, 0,5 s Pause; Wiederholungen des Servers nach 5 s, 30 s und 4 min.
- Apple-Schlüssel, Vorschau-Schlüssel und Geräte-Kennzeichen nie im Log, in `Debug`, in Fehlertexten oder im Repo. Der Vorschau-Schlüssel reist nur im Kopf `Authorization: Bearer`, nie in der Adresse.
- Zustellen wartet nie auf Apple und scheitert nie daran.
- Server-Schema steigt von 4 auf 5. App-Schema 16, `SYNC_LEVEL` 6 und `MESSAGE_FORMAT` 2 bleiben.
- Der Server bleibt statisch (musl) ohne OpenSSL; als Krypto-Anbieter von rustls bleibt `ring` (schon im Baum), kein `aws-lc-rs`, kein `openssl-sys`.
- App-Kennung `de.zeibig.zerogrid.trail`, Erweiterung `de.zeibig.zerogrid.trail.wake`, gemeinsamer Schlüsselbund `$(AppIdentifierPrefix)de.zeibig.zerogrid.trail.shared`.
- Oberfläche Deutsch, Namen als reiner Text (`Text(verbatim:)`); Code und Kommentare Englisch; jedes bedienbare Element hat eine `accessibilityIdentifier`. FFI-Funktionen nicht auf dem Hauptthread rufen.
- Kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` grün.
- Unter Linux wird nichts für iOS gebaut. Berichte trennen: gelaufen, typgeprüft, nur geparst.
- Die unversionierte Datei `zerogrid-server` im Wurzelverzeichnis nie anfassen; Dateien beim `git add` einzeln nennen. Keine Tests gegen Apple und keine mit dem echten Schlüssel des Nutzers.
- Commit-Nachrichten Englisch, am Ende die `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Apple antwortet nicht oder die Leitung hängt → Senden einer Nachricht bleibt gleich schnell, andere Weckrufe gehen trotzdem hinaus (Aufgabe 2, `a_hanging_apple_delays_nobody`).
2. Die Nachricht ist gelöscht, bevor die Erweiterung fragt → „Neue Nachricht“ ohne langes Warten, nie der gelöschte Text (Aufgabe 2, `a_deleted_message_has_no_preview`; Aufgabe 4, `testNotFoundStopsAtOnce`).
3. Abmelden ohne Netz, danach schreibt jemand → keine Mitteilung des alten Kontos (Aufgabe 5, `testSigningOutOfflineSilencesTheDevice`).
4. Die Mitteilung ist da, der Abgleich aber noch nicht: das Gespräch gilt als gelesen → sie darf nicht vorzeitig verschwinden (Aufgabe 6, `testNoticeNewerThanTheRoundStays`).
5. Antippen, während ein Foto oder eine Notiz in Arbeit ist → nichts geht verloren, das Gespräch kommt danach (Aufgabe 6, `testInputPageHoldsTheChatBack`).

## Dateien

| Datei | Aufgabe |
|---|---|
| neu `apps/server/src/wake/{mod,apns}.rs`, `config.rs`, `lib.rs`, `Cargo.toml` | Apple ansprechen (1) |
| `apps/server/src/{db,items,http,http_sync,lib}.rs`, `wake/mod.rs`, neu `wake/store.rs`, neu `http_wake.rs`, neu `apps/server/tests/wake.rs` | Wecken und Vorschau (2) |
| `crates/core-sync/src/{wire,sync_client,error}.rs` | Typen, Aufrufe (2) |
| neu `crates/core-app/src/wake.rs`, `lib.rs`, neu `crates/core-app/tests/wake.rs`, neu `crates/core-ffi/src/wake.rs`, `lib.rs` | Anmelden im Kern (3) |
| neu `apps/trail/Shared/{WakeStore,WakePreview,AttachmentWords}.swift`, neu `apps/trail/ZeroGridTrailWake/NotificationService.swift`, `project.yml`, `Messages/AttachmentTexts.swift` | Erweiterung (4) |
| neu `Wake/WakeController.swift`, neu `Wake/AppDelegate.swift`, `Account/AccountView.swift`, `Messages/MessagesPages.swift`, `ZeroGridTrailApp.swift` | Anmelden und Schalter (5) |
| neu `Wake/WakeNotices.swift`, neu `Wake/OpenPages.swift`, `Map/MapScreen.swift`, `Sheet/TrailSheet.swift` und die Seiten mit `.sheet`/`.fullScreenCover` | Antippen, Banner, Aufräumen (6) |
| neu `2026-12-15-uebergabe-weckruf.md`, `README.md`, `PLAN.md`, Spec | Doku, Übergabe (7) |

Swift-Pfade ohne Vorsatz liegen unter `apps/trail/ZeroGridTrail/`, Tests unter `apps/trail/ZeroGridTrailTests/`.

---

### Task 1: Server – Einrichtung und der Weg zu Apple

**Files:**
- Create: `apps/server/src/wake/mod.rs`, `apps/server/src/wake/apns.rs`
- Modify: `apps/server/src/{config,lib}.rs`, `apps/server/Cargo.toml`, `Cargo.toml`; jede Stelle, die `Config { … }` hinschreibt (`grep -rl "public_url:" crates apps --include=*.rs`), bekommt `apple: None`

**Interfaces – Produces:**
- `config.rs`: `Config.apple: Option<Apple>`; `Apple { key_file: PathBuf, key_id: String, team_id: String, topic: String, hosts: ApnsHosts }`; `ApnsHosts { production: String, sandbox: String }` mit `Default` = `https://api.push.apple.com` und `https://api.sandbox.push.apple.com`, nicht aus der Datei lesbar (nur für Tests). Abschnitt `[apple]` mit den vier Feldern aus der Spec, alle Pflicht (`ConfigError::Missing("apple.key_id")` usw.), leere Werte ungültig.
- `apns.rs`:
  - `Signer::load(&Apple) -> io::Result<Signer>`; der Fehler nennt den Pfad, nie den Inhalt. `Signer::token(&self, now_s: i64) -> String` (JWT ES256, `kid`, `iss`, `iat`; erneuert nach 50 min).
  - `Apns::new(&Apple, Signer) -> io::Result<Apns>`; `async Apns::send(&self, device: &Target, wake: &str, now_s: i64) -> Sent`.
  - `Target { token: String, sandbox: bool }` mit geschwärztem `Debug`; `enum Sent { Done, Gone, Refused(String), Later }`.
- Zuordnung: 200 → `Done`; 410, 400 `BadDeviceToken` und 400 `DeviceTokenNotForTopic` → `Gone`; 429, 5xx und jeder Verbindungsfehler oder mehr als 20 s → `Later`; alles andere → `Refused(reason)`.

Der Schlüssel wird beim Start des Dienstes geladen (`serve`, vor dem Annehmen von Verbindungen), nicht in `Config::load`: `user invite` muss auch ohne Leserecht auf den Schlüssel gehen. Signatur mit `ring` (`ECDSA_P256_SHA256_FIXED_SIGNING`, PKCS#8 aus dem PEM). HTTP mit `reqwest` ohne Standardfunktionen, HTTP/2, rustls mit `ring` und eingebauten Wurzelzertifikaten; gegen `http://`-Adressen (nur Tests) HTTP/2 ohne Aushandeln.

- [ ] **Step 1: Tests schreiben.** In `config.rs`: `apple_is_read`, `apple_must_be_complete` (je fehlendes Feld ein `Missing`), `debug_hides_nothing_secret_but_names_the_key_file`. In `apns.rs` mit einem zur Laufzeit erzeugten P-256-Schlüssel und einem nachgebauten HTTP/2-Server auf `127.0.0.1`:
  - `the_request_is_exactly_this`: Pfad `/3/device/<token>`; Köpfe `apns-topic`, `apns-push-type: alert`, `apns-priority: 10`, `apns-expiration` = jetzt + 604800; der Körper als JSON gleich `{"aps":{"alert":{"title":"ZeroGrid","body":"Neue Nachricht"},"sound":"default","mutable-content":1},"wake":"<hex>"}`, ohne weiteres Feld und ohne `apns-collapse-id`.
  - `the_token_is_signed_and_renewed`: Signatur mit dem öffentlichen Schlüssel gültig; nach 49 min derselbe, nach 51 min ein neuer.
  - `sandbox_and_production_go_to_their_hosts`, `answers_are_told_apart` (die Zuordnung oben), `a_key_that_is_none_names_only_its_path`.
- [ ] **Step 2:** `cargo test -p zerogrid-server wake:: config::` → schlägt fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** Tests, clippy, fmt grün. Dazu `cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl` und `file …/zerogrid-server` → „static-pie linked“; `cargo tree -p zerogrid-server -i aws-lc-rs` und `-i openssl-sys` → nicht im Baum.
- [ ] **Step 5: Commit** „Let the server speak to Apple's push service“.

### Task 2: Server – Geräte, Wecken, Vorschau

**Files:**
- Create: `apps/server/src/wake/store.rs`, `apps/server/src/http_wake.rs`, `apps/server/tests/wake.rs`
- Modify: `apps/server/src/{db,items,http,http_sync,lib}.rs`, `apps/server/src/wake/mod.rs`, `crates/core-sync/src/{wire,sync_client,error}.rs`

**Interfaces:**
- Consumes: Aufgabe 1.
- Produces, Draht (`wire.rs`):
  - `PushDevice { token: String, sandbox: bool, topic: String, preview_key: String }` mit geschwärztem `token` und `preview_key`; `WakePreview { from: Uuid, name: String, chat: Uuid, text: String, attachment: Option<String> }` (`Debug` ohne Name und Text); `attachment` mit den Wörtern von `ChatInfo.last_attachment` (`image`, `point`, `route`, `tour`, `live`, `live_end`, `unknown`).
  - `Status`: `#[serde(default)] wake: bool`, `#[serde(default)] wake_topic: Option<String>` (die App-Kennung, damit Trail vor jeder Frage weiß, ob sie passt). Code `WRONG_TOPIC = "wrong_topic"`, `SyncError::WrongTopic`.
  - `PUT /api/v1/push` (204) und `DELETE /api/v1/push` (204, auch ohne Meldung), beide hinter `require_device`; `GET /api/v1/push/preview/{wake}` offen, mit dem Vorschau-Schlüssel als Bearer.
  - `SyncClient::{push_register(&PushDevice), push_unregister()}`.
- Produces, Server: `Pushed.messages: Vec<(Uuid, Uuid)>` (Empfänger, Nachricht), nur neue Nachrichten im Konto eines anderen; `Wakes::notify(&self, new: Vec<(Uuid, Uuid)>)` kehrt sofort zurück; `testing::RunningServer` nimmt `Config.apple` mit eigenen `hosts`, `testing::set_wake_retries(&RunningServer, [Duration; 3])`.

Schema 5:

```sql
CREATE TABLE push_devices (
    device_id BLOB PRIMARY KEY REFERENCES devices(id) ON DELETE CASCADE,
    apns_token TEXT NOT NULL,
    sandbox INTEGER NOT NULL,
    preview_hash BLOB NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    UNIQUE (apns_token, sandbox)
) STRICT;
CREATE TABLE wakes (
    id BLOB PRIMARY KEY,
    user_id BLOB NOT NULL REFERENCES users(id),
    item_id BLOB NOT NULL,
    created_at INTEGER NOT NULL
) STRICT;
CREATE INDEX wakes_by_age ON wakes(created_at);
```

Regeln:
- `PUT`: ohne `[apple]` 404 `not_found`; Gerät nicht `trail` → 403; `topic` anders → 409 `wrong_topic`; Kennzeichen nicht 32 bis 200 Hex-Zeichen oder Schlüssel nicht 64 Hex-Zeichen → 400. Dasselbe Kennzeichen bei einem anderen Gerät wird dort gelöscht, die eigene Zeile ersetzt.
- `notify` reicht in eine begrenzte Warteschlange (1000; ist sie voll, entfällt der Weckruf mit einer Logzeile). Eine Aufgabe legt je Nachricht und Empfänger eine Zeile in `wakes` an, wenn er gemeldete Geräte hat und nicht gesperrt ist, und sendet an jedes; bis zu 8 zugleich, damit ein hängender die anderen nicht aufhält. `Later` wird wiederholt, `Gone` löscht die Meldung nur, wenn sie noch dasselbe Kennzeichen hat, `Refused` schreibt den Grund höchstens einmal je Stunde ins Log.
- Vorschau: Schlüssel-Hash → Gerät → Konto, nicht gesperrt; Zeile in `wakes` mit diesem Konto, jünger als 7 Tage; Eintrag nicht gelöscht. Sonst immer 404 `not_found`, auch ohne Kopf.
- Das stündliche Aufräumen löscht alte Zeilen aus `wakes`.

- [ ] **Step 1: Tests schreiben.** In `db.rs` die vorhandenen Migrationstests auf 5 heben, beide Tabellen in `NEW_TABLES`. In `tests/wake.rs` (nachgebauter Apple-Dienst aus Aufgabe 1 in `tests/common`, drei Konten):
  - `a_new_message_wakes_the_other_member` (nur dessen Trail-Geräte, nicht der Absender und nicht sein zweites Gerät); `live_begin_and_end_wake`.
  - `nothing_else_wakes`: gleiche Nachricht noch einmal, Lesestand, Löschung, Tourfoto, fertige Datei → kein Aufruf.
  - `disabled_and_removed_devices_are_not_woken`; `the_wake_is_not_the_message` (Zahl ≠ Kennung; zwei Nachrichten, zwei Zahlen; weder Name noch Text noch eine Kennung im Körper).
  - `a_hanging_apple_delays_nobody`: der Dienst antwortet einem Gerät nie; `push` kehrt in unter 1 s zurück, ein anderes Gerät wird geweckt.
  - `later_is_tried_again_and_then_dropped` (4 Aufrufe), `a_gone_device_is_forgotten`, `a_new_token_survives_the_answer_to_the_old`.
  - `the_preview_tells_name_text_and_kind`; `a_long_text_is_cut_at_500` (Emoji am Schnitt bleibt gültig); `a_tour_shows_no_name_or_place`.
  - `foreign_key_old_and_unknown_wakes_look_the_same` (Status und Körper gleich, auch bei gesperrtem Konto); `a_deleted_message_has_no_preview`; `the_preview_key_opens_nothing_else` (`/api/v1/me`, `/sync/changes` → 401).
  - `one_token_belongs_to_one_device`, `a_wrong_topic_is_refused`, `only_trail_registers`, `without_apple_nothing_changes` (`wake: false`, `PUT` 404, Nachricht kommt an).
  - `no_secret_in_the_log`: weder Kennzeichen noch Vorschau-Schlüssel in `log_lines()`.
- [ ] **Step 2:** `cargo test -p zerogrid-server -p core-sync` → die neuen schlagen fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** Dieselben Tests, clippy, fmt grün.
- [ ] **Step 5: Commit** „Wake the recipient's iPhone and let it fetch a preview“.

### Task 3: Kern und Schnittstelle für Trail

**Files:**
- Create: `crates/core-app/src/wake.rs`, `crates/core-app/tests/wake.rs`, `crates/core-ffi/src/wake.rs`
- Modify: `crates/core-app/src/lib.rs`, `crates/core-ffi/src/lib.rs`

**Interfaces:**
- Consumes: Aufgabe 2; `access_of`.
- Produces (core-app und gleichnamig in core-ffi):
  - `push_server(&self, topic: String) -> Result<Option<String>, CoreError>`: die Serveradresse des Kontos, wenn der Server `wake` meldet und `wake_topic` gleich `topic` ist; sonst `None`. Ohne Zugang `not_signed_in`.
  - `push_register(&self, token: String, sandbox: bool, topic: String, preview_key: String) -> Result<(), CoreError>`; `WrongTopic` wird Code `wrong_topic`.
  - `push_unregister(&self) -> Result<(), CoreError>`; ohne Zugang `Ok`.
  - `push_wanted(&self) -> Result<bool, CoreError>`, `push_set_wanted(&self, on: bool)`: Einstellung `chat.wake`, voreingestellt an, je Gerät wie `full_pictures`.
- Jede Anfrage dauert höchstens 20 s und hält `Shared::inner` nicht.

- [ ] **Step 1: Tests schreiben:** `the_switch_is_on_until_turned_off` (überlebt das Neuöffnen), `the_server_is_named_only_if_it_wakes_this_app` (passend, andere Kennung, ohne `[apple]`), `register_and_unregister_reach_the_server`, `without_access_nothing_is_asked`; in core-ffi `wake_codes_reach_swift`.
- [ ] **Step 2:** `cargo test -p core-app --test wake -p core-ffi` → schlägt fehl. **Step 3: Umsetzen. Step 4:** grün, dazu clippy, fmt.
- [ ] **Step 5: Commit** „Register a phone for wake-ups through the core“.

### Task 4: Trail – die Erweiterung

**Files:**
- Create: `apps/trail/Shared/WakeStore.swift`, `Shared/WakePreview.swift`, `Shared/AttachmentWords.swift`, `apps/trail/ZeroGridTrailWake/NotificationService.swift`, Test `WakePreviewTests.swift`
- Modify: `apps/trail/project.yml`, `Messages/AttachmentTexts.swift`

**Interfaces – Produces:**
- `struct WakeAccess: Codable, Equatable { let server: String; let previewKey: String }`
- `protocol WakeStoring { func load() -> WakeAccess?; func save(_ access: WakeAccess) -> Bool; func clear() }`, `struct WakeStore: WakeStoring` (Schlüsselbund wie im Versuch, `kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly`, ohne Angabe der Gruppe, da sie die einzige ist).
- `struct WakePreview: Decodable { let from, name, chat, text: String; let attachment: String? }`.
- `enum WakeAnswer { case preview(WakePreview), notFound, failed }`; `struct WakeFetch { var ask: (URLRequest) async -> WakeAnswer; var sleep: (TimeInterval) async -> Void; var now: () -> Date; func run(_ access: WakeAccess, wake: String) async -> WakePreview? }`, Werte aus den Global Constraints.
- `enum WakeText { static let peerKey = "peer"; static let wakeKey = "wake"; static func title(_:), static func body(_:) }`: Titel ist der Name, leer → „Unbekannt“; Text der Nachricht, leer → Wort des Anhangs. Steht in `WakePreview.swift`.
- `enum AttachmentWords { static func word(_ kind: String) -> String }`: der bisherige Inhalt von `AttachmentTexts.word`, das nun darauf verweist; die Wörter bleiben gleich.

`project.yml`: Ziel `ZeroGridTrailWake` (`app-extension`, `com.apple.usernotifications.service`, `NSAllowsLocalNetworking`), `Shared` in beiden Zielen, Abhängigkeit in der App; Berechtigungen: App `aps-environment: development` und die Schlüsselbund-Gruppe, Erweiterung nur die Gruppe. Versionen wie die App. Vorlage ist die `project.yml` des Versuchs. Die Erweiterung bindet weder Rust-Kern noch MapLibre ein.

Die Erweiterung setzt Titel, Text, `threadIdentifier` = Gespräch und `userInfo["peer"]` = Absender. Ohne Antwort, ohne Zugang oder bei Ablauf der Zeit übergibt sie die Mitteilung unverändert, und zwar genau einmal.

- [ ] **Step 1: Tests schreiben** (`WakePreviewTests`): `testSecondTryAnswers`, `testNotFoundStopsAtOnce` (eine Anfrage), `testGivesUpAfterFifteenSeconds` (mit gestellter Uhr), `testKeyTravelsInTheHeaderOnly` (`Authorization`, nicht in der Adresse), `testTitleAndBody` („Anna“/„Bin am Parkplatz“; leerer Text mit `image` → „Bild“; leerer Name → „Unbekannt“), `testUnknownKindReadsAsAttachment`.
- [ ] **Step 2: Umsetzen. Step 3: Prüfen unter Linux:** `swiftc -parse` über alle Swift-Dateien; `WakePreview.swift` und `AttachmentWords.swift` mit den Tests unter Linux-XCTest laufen lassen (wie in Meilenstein 2); `project.yml` als YAML gelesen.
- [ ] **Step 4: Commit** „Add the extension that puts name and text into a notification“.

### Task 5: Trail – Anmelden, Erlaubnis, Schalter

**Files:**
- Create: `Wake/WakeController.swift`, `Wake/AppDelegate.swift`, Test `WakeControllerTests.swift`
- Modify: `ZeroGridTrailApp.swift`, `Account/AccountView.swift`, `Messages/MessagesPages.swift`

**Interfaces:**
- Consumes: Aufgaben 3 und 4.
- Produces: `@MainActor final class WakeController: ObservableObject`
  - `init(calls: WakeCalls, store: WakeStoring, system: WakeSystem, topic: String, sandbox: Bool)`; `WakeCalls` mit Closures je Kern-Funktion (wie `MessageCalls`); `protocol WakeSystem { permission() async -> WakePermission; askPermission() async -> Bool; register(); unregister(); removeNotices() }`, `enum WakePermission { case unknown, granted, denied }`.
  - `@Published private(set) var row: WakeRow` mit `enum WakeRow { case hidden, on, off, denied }`.
  - `started()`, `messagesOpened()`, `tokenArrived(_ token: Data)`, `accountChanged()`, `accessEnded()`, `setWanted(_ on: Bool)`, `becameActive()` (liest die Erlaubnis neu).
  - `static func isSandbox(profile: Data?) -> Bool`: `aps-environment` im `embedded.mobileprovision`; ohne Datei `false`. Im Simulator immer `true`.

Regeln:
- `started()`: angemeldet, gewünscht, Erlaubnis da und `push_server` nennt eine Adresse → `register()`. Fragt nie. Ohne Konto: `store.clear()`.
- `messagesOpened()`: fragt nur bei `unknown`, angemeldetem Konto und passendem Server; danach wie `started()`.
- `tokenArrived`: vorhandenen Vorschau-Schlüssel für denselben Server weiterverwenden, sonst einen neuen würfeln (`SecRandomCopyBytes`); erst im Schlüsselbund ablegen, dann `push_register`. Scheitert das an der Verbindung, beim nächsten Start oder Vordergrund noch einmal. Kommt die Antwort nach einem Kontowechsel, zählt sie nicht.
- `accountChanged`, `accessEnded` und Aus: `store.clear()`, `unregister()` bei Apple, `removeNotices()`, dann nach Möglichkeit `push_unregister`; bei einem neuen Konto danach `started()`.
- `AppDelegate` (über `UIApplicationDelegateAdaptor`) nimmt das Kennzeichen an und hält es, bis der Controller da ist. In Unit-Tests und mit `-messageFakes` fragt und meldet nichts.

Zeile auf „Konto“ unter „Bilder in voller Auflösung senden“: Schalter „Mitteilungen bei neuen Nachrichten“ (`wake-switch`), darunter „Apple erfährt nur, dass und wann eine Nachricht kam.“; bei `denied` stattdessen „In den iPhone-Einstellungen ausgeschaltet“ und Knopf „Einstellungen öffnen“ (`wake-settings`); bei `hidden` nichts.

- [ ] **Step 1: Tests schreiben:** `testStartNeverAsks`, `testFirstOpeningAsksOnce`, `testGrantedByNavigationNeedsNoQuestion`, `testServerWithoutWakeHidesTheRow`, `testOtherTopicHidesTheRowAndNeverAsks`, `testKeyIsStoredBeforeRegistering`, `testKeyIsKeptAcrossStarts`, `testFailedRegistrationIsTriedAgain`, `testSwitchOffSilencesAndOnRegistersAgain`, `testSigningOutOfflineSilencesTheDevice` (`push_unregister` scheitert; Speicher leer, `unregister` und `removeNotices` gerufen), `testLateAnswerOfTheOldAccountIsDropped`, `testSandboxIsReadFromTheProfile`.
- [ ] **Step 2: Umsetzen. Step 3:** wie Aufgabe 4 prüfen; der Controller hinter seinen Protokollen läuft unter Linux-XCTest, soweit er ohne UIKit auskommt.
- [ ] **Step 4: Commit** „Register Trail for wake-ups, with a switch on the account page“.

### Task 6: Trail – Antippen, Banner, Aufräumen

**Files:**
- Create: `Wake/WakeNotices.swift`, `Wake/OpenPages.swift`, Tests `WakeNoticesTests.swift`, `OpenPagesTests.swift`
- Modify: `Wake/AppDelegate.swift`, `ZeroGridTrailApp.swift`, `Map/MapScreen.swift`, `Sheet/TrailSheet.swift`, alle Seiten mit `.sheet(` oder `.fullScreenCover(`

**Interfaces:**
- Consumes: `MessagesController.open(peer:)`, `SheetModel.messagesShown`, `SyncController.status.lastOkMs`, `WakeText`.
- Produces:
  - `@MainActor final class OpenPages: ObservableObject`: `enum Kind { case look, input }`, `opened(_ kind: Kind, close: @escaping () -> Void) -> UUID`, `closed(_ id: UUID)`, `var blocked: () -> Bool` (laufende Sprachnotiz), `recheck()`, `var coversHint: Bool`, `whenFree(_ work: @escaping () -> Void)` (schließt `look`-Seiten, wartet auf `input`; nur der letzte Auftrag zählt). `View.openPage(_ kind: OpenPages.Kind)` meldet eine Seite beim Erscheinen an und beim Verschwinden ab.
  - `enum WakeTap { case chat(String), list }`.
  - `WakeNotices`: `static func tap(_ userInfo: [AnyHashable: Any]) -> WakeTap?` (nur mit `wake`), `static func presents(peer: String?, openPeer: String?, hintVisible: Bool) -> Bool`, `static func outdated(_ notices: [Notice], unread: [String: UInt32], lastOkMs: Int64?) -> [String]` mit `struct Notice { id: String; peer: String?; dateMs: Int64 }`.

Regeln:
- Seiten: Statistik, Fotoansicht, Packliste, Routen von Base und die Kartenseite einer Nachricht sind `look`. Kamera, Notiz, Bildauswahl, „Senden an …“, Bearbeiten und Hinzufügen beim Packen, Scannen, Teilen-Blatt und „Live-Standort senden“ sind `input`, ebenso ein Gespräch mit noch nicht gesendeten Bildern. Was hier nicht steht, ist `input`. Die Nachrichtenseiten selbst zählen für `coversHint`, halten ein Antippen aber nicht auf: Dort wird mit `open(peer:)` gewechselt.
- Antippen: `.chat(peer)` → `whenFree { openChat(peer) }`, `.list` → `whenFree` und Liste. Vor dem fertigen Start hält `AppDelegate` das letzte Antippen fest. War das Konto inzwischen abgemeldet, geschieht nichts.
- Vorn: offen sichtbares Gespräch oder sichtbarer Hinweis → nichts, sonst `[.banner, .list]` ohne Ton. Mitteilungen ohne `wake` (Navigation) verhalten sich wie heute: vorn keine.
- Aufräumen nach jeder erfolgreichen Runde und beim Öffnen eines Gesprächs: weg ist, was einen `peer` mit 0 ungelesenen hat **und** älter als `lastOkMs` ist. Mitteilungen ohne `peer` gehen, sobald Trail vorn ist. Die der Navigation bleiben.

- [ ] **Step 1: Tests schreiben:** `testTapNamesTheChat`, `testTapWithoutPreviewOpensTheList`, `testGuidanceNoticesAreNotOurs`, `testOpenChatAndVisibleHintShowNothing`, `testCoveredHintShowsABanner`, `testReadChatClearsItsNotices`, `testNoticeNewerThanTheRoundStays`, `testLookPagesCloseAtOnce`, `testInputPageHoldsTheChatBack`, `testVoiceNoteHoldsTheChatBack`, `testOnlyTheLastTapCounts`.
- [ ] **Step 2: Umsetzen. Step 3:** wie Aufgabe 4 prüfen; `grep -rn "\.sheet(\|fullScreenCover(" apps/trail/ZeroGridTrail` durchgehen, jede Stelle mit `openPage` oder mit Begründung im Bericht.
- [ ] **Step 4: Commit** „Open the conversation from a notification and tidy up after it“.

### Task 7: Doku, Übergabe, Gesamtprüfung

**Files:**
- Create: `docs/superpowers/plans/2026-12-15-uebergabe-weckruf.md`
- Modify: `README.md`, `PLAN.md`, die Spec (Abschnitt „Beim Bauen ergänzt“), `apps/server/deploy/` falls dort eine Vorlage für `server.toml` liegt

- [ ] **Step 1: Übergabe schreiben**, Aufbau wie bei Meilenstein 4, vollständige Befehle, je Schritt der Rechner, keine echten Namen, Adressen, Kennungen oder Schlüssel.
  1. Server auf dem Surface: Dienst stoppen, `data` sichern, altes Programm aufheben; `.p8` nach `/etc/zerogrid/` (Eigentümer `root`, Gruppe des Dienstes, Rechte 0640); `[apple]` ergänzen; neues Programm; `/api/v1/status` meldet `"wake":true`. Dazu: Nach Schema 5 startet das alte Programm nicht mehr.
  2. Schlüsselprobe von dort: ein Aufruf je Umgebung mit erfundenem Kennzeichen und `apns-topic` von Trail. `BadDeviceToken` heißt, der Schlüssel gilt; `InvalidProviderToken`, `BadEnvironmentKeyInToken` oder `TopicDisallowed` heißt, er gilt dort nicht.
  3. Trail am Mac: `build-core.sh`, `xcodegen generate`, in Xcode prüfen, dass beide Ziele signiert werden, `test.sh`, dann iPhone und Simulator.
  4. Prüfliste (iPhone `alex`, Simulator `kim`): Frage beim ersten Öffnen; Mobilfunk gesperrt; App weggewischt; Heim-WLAN; Tunnel aus → „Neue Nachricht“ nach höchstens 15 s; nach einem Neustart vor dem ersten Entsperren; Anhang ohne Text; Beginn und Ende des Live-Standorts; Antippen bei offener, ruhender und geschlossener App, bei offener Statistik, Kamera und laufender Sprachnotiz; Trail vorn auf Karte, Gespräch, Statistik; in Base gelesen → Mitteilung verschwindet; Schalter aus und an; Abmelden im Flugmodus am **Simulator**, danach schreiben; gesperrtes Konto; Führung meldet Abweichungen wie bisher; Senden bei abgeklemmtem Internet des Servers bleibt schnell.
- [ ] **Step 2: README** (`[apple]`, Schlüssel anlegen, was Apple erfährt, TestFlight und fremde Entwicklerkonten), **PLAN.md, Spec** nachziehen (`wake_topic` im Status).
- [ ] **Step 3: Gesamtprüfung**, Ergebnisse wie ausgegeben in den Bericht: `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; musl-Bau; `node --test apps/base/ui/tests/*.test.mjs`; Selbsttests `OUTDOOR_SELFTEST_MESSAGES`, `…_SYNC`, `…_ACCOUNTS` je mit `=1`; `swiftc -parse` über alle Swift-Dateien; die Linux-Läufe der Swift-Tests.
- [ ] **Step 4: Commit** „Document the wake-up and hand it over“. Danach anhalten und dem Nutzer zeigen.

## Festlegungen von Claude zum Gegenlesen

Über die Spec hinaus:

1. Der Server nennt in seinem Status auch die App-Kennung, für die er weckt. So fragt ein fremd gebautes Trail gar nicht erst nach der Erlaubnis. Geheim ist sie nicht.
2. Ist der Apple-Schlüssel beim Start nicht lesbar, startet der Server nicht. Die Befehle für Konten gehen trotzdem.
3. Kommen sehr viele Weckrufe auf einmal (über 1000 wartend), entfallen weitere; die Nachrichten selbst nie.
4. Packliste und Statistik schließen sich beim Antippen einer Mitteilung von selbst; jede Seite, bei der es unklar ist, bleibt offen, und das Gespräch kommt danach.
5. Eine Mitteilung verschwindet erst, wenn Trail nach ihrem Eintreffen einmal erfolgreich abgeglichen hat.
6. Der Server zu Hause bekommt Schema 5; danach geht das alte Programm nur mit der Sicherung.
