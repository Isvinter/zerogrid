# Anrufe, Meilenstein 1: Server, Kern und Relay – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Zwei Geräte können über den ZeroGrid-Server einen Anruf vollständig abwickeln (klingeln, annehmen, ablehnen, auflegen, besetzt, wiederverbinden), der Server weckt iPhones dafür und schreibt die Zeile in die Unterhaltung; coturn läuft dauerhaft auf dem Surface. Ton und Oberfläche in Trail folgen in Meilenstein 2.

**Architecture:** Der Server hält Anrufe nur im Speicher, als Zustandsautomat ohne Ein-/Ausgabe (`calls.rs`), dessen Wirkungen die HTTP-Schicht ausführt. Geräte sprechen mit ihm über einen WebSocket mit JSON-Botschaften aus `core_sync::call`. Im Kern gibt es das Gegenstück: ein reiner Automat und ein Thread, der den WebSocket hält; WebRTC bleibt in der App und wird über Ereignisse und Aufträge angebunden.

**Tech Stack:** Rust (axum `ws`, tungstenite 0.29 ohne TLS im Kern, ring, rusqlite, UniFFI), TypeScript in Base, coturn 4.6.

**Spec:** `docs/superpowers/specs/2026-12-21-anrufe-design.md`, samt Abschnitt „Beim Planen von Meilenstein 1 geändert“.

## Global Constraints

- Branch `feature/anrufe`. Nicht pushen ohne Nachfrage. Halt nach Aufgabe 7, vor dem Ausrollen.
- Feste Werte: Klingeln 45 s; Ende nach 30 s ohne Botschaft eines Beteiligten im Gespräch, nach 10 s ohne den Anrufer beim Klingeln; Wiederverbinden in der App 20 s; Warten nach einem Weckruf 8 s; Relay-Zugang 2 Stunden; Ping alle 10 s, während eines Anrufs (auch beim Klingeln) alle 3 s, sonst löste die 10-s-Regel für den Anrufer bei gesunder Verbindung aus; in dieser Zeit gilt die Verbindung der App nach 7 s Stille als gerissen, nach `Start` oder `Accept` schon nach 3 s ohne Antwort.
- Zu Apple geht nur: Art `voip`, Priorität 10, Haltbarkeit 0, Thema `<topic>.voip`, Inhalt `{"aps":{}}`. Kein Name, kein Konto, keine Kennung.
- Der Server liest SDP und Kandidaten nicht. Weder Log noch Fehlertexte nennen, wer wen anruft, SDP, Relay-Passwort, Geheimnis oder Geräte-Kennzeichen. Eigenes `Debug`, wo ein Typ so etwas trägt.
- Ohne `[calls]` verhält sich der Server wie heute. Ein Fehler bei Anrufen darf Nachrichten, Abgleich und Touren nicht stören.
- Fristen messen `Instant`, nie eine Uhrzeit. Kein Lock über eine Anfrage, keiner beim Ruf eines Listeners; Schließen der App wartet nicht auf das Netz.
- Server-Schema steigt von 5 auf 6. App-Schema, `SYNC_LEVEL` und `MESSAGE_FORMAT` (2) bleiben.
- Nichts, was Swift oder Kotlin zu Änderungen zwingt: `CoreListener` und `AttachmentInfo` bleiben unverändert. Dieser Meilenstein braucht keinen Mac.
- Kein `unwrap`, `expect`, `panic` außerhalb von Tests. Nach jeder Aufgabe grün: `cargo fmt --all --check` und `cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings`.
- Code und Kommentare Englisch, Oberfläche und Doku Deutsch. Keine echten Adressen, Schlüssel oder Geheimnisse ins Repo.
- `zerogrid-server` im Wurzelverzeichnis und `spikes/` nie anfassen oder hinzufügen; Dateien beim `git add` einzeln nennen. Commit-Nachrichten enden mit der `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Das iPhone schläft seit Sekunden, sein WebSocket sieht am Server noch offen aus → es wird trotzdem geweckt (Aufgabe 4, `a_silent_socket_is_woken_too`).
2. Der Anrufer schließt die App oder verliert das Netz, während es klingelt → das andere Gerät hört nach 10 s auf und zeigt „Verpasster Anruf“ (Aufgabe 2, `a_lost_caller_stops_the_ringing`).
3. Nach einem Verbindungsabriss wird dieselbe Botschaft noch einmal gesendet → kein zweiter Anruf, keine zweite Zeile (Aufgabe 2, `the_same_start_twice_is_one_call`; Aufgabe 1, `a_call_has_one_line`).
4. Der Server startet mitten im Gespräch neu → das Gespräch läuft weiter, Auflegen geht hier sofort (Aufgabe 5, `a_forgotten_call_goes_on`).
5. Ein Konto wird auf der Kommandozeile gesperrt, während es telefoniert → der Anruf endet binnen 10 s (Aufgabe 3, `disabling_an_account_ends_its_call`).

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-sync/src/content.rs`, `chat.rs`; `apps/server/src/chats.rs`, `items.rs`, `wake/store.rs`; `crates/core-storage/src/messages.rs`; `crates/core-app/src/attachments.rs`; `crates/core-ffi/src/attachments.rs`; `apps/base/ui/src/` | Zeile in der Unterhaltung (1) |
| neu `crates/core-sync/src/call.rs`, neu `apps/server/src/calls.rs` | Botschaften, Regeln am Server (2) |
| neu `apps/server/src/turn.rs`, neu `http_calls.rs`, `config.rs`, `http.rs`, `http_accounts.rs`, `accounts.rs`, `lib.rs`; neu `apps/server/tests/calls.rs` | Einrichten, Relay-Zugang, WebSocket (3) |
| `apps/server/src/db.rs`, neu `wake/calls.rs`, `wake/apns.rs`, `wake/store.rs`, `http_calls.rs` | Anruf-Weckruf (4) |
| neu `crates/core-app/src/calls/machine.rs` | Automat im Kern (5) |
| neu `crates/core-sync/src/call_socket.rs`, `sync_client.rs`; neu `crates/core-app/src/calls/mod.rs`, `app.rs`, `accounts.rs`, `error.rs`, `lib.rs`; neu `crates/core-ffi/src/calls.rs`; neu `crates/core-app/tests/calls.rs` | Verbindung und Schnittstelle (6) |
| neu `tools/call-cli/`; `apps/server/deploy/`, `server.example.toml`, `docs/SERVER.md`, `docs/KOMMANDOZEILE.md`; neu Übergabe | Werkzeug, Relay, Doku (7) |

---

### Task 1: Die Zeile in der Unterhaltung

**Interfaces – Produces:**
- `content.rs`: `Attachment::Call { call: Uuid, outcome: CallOutcome, duration_s: Option<u32> }`, `kind() == "call"`, `role() == None`, immer `valid()`; `enum CallOutcome { Answered, NoAnswer, Declined, Busy, Cancelled, Failed }` (snake_case, `Copy`) mit `fn missed(self) -> bool` (wahr für `NoAnswer`, `Cancelled`, `Busy`).
- `chat.rs`: `call_line_id(call: Uuid) -> Uuid`: UUIDv5 in `CHAT_NAMESPACE` über `b"call"` und die 16 Bytes.
- Server: `chats::store_call_line(conn: &Connection, line: &CallLine, now_ms: i64) -> rusqlite::Result<Option<Vec<Uuid>>>` mit `CallLine { call, caller, callee: Uuid, outcome: CallOutcome, duration_s: Option<u32>, began_at_ms: i64 }`; `Items::add_call_line(&self, &CallLine, now_ms) -> Result<Option<Vec<Uuid>>, ItemsError>` in einer Transaktion. `Some`: die berührten Konten. `None`: es gab die Zeile schon, oder ein Beteiligter ist gesperrt oder gelöscht.
- `core-app`: `AttachmentView::Call { outcome: CallOutcome, duration_s: Option<u32> }`; `preview_of` ergibt `call_missed`, wenn `outcome.missed()`, sonst `call`.

**Regeln:**
- Die Zeile ist eine Nachricht im Format 2 vom Anrufer, ohne Text, Kennung `call_line_id`, `sent_at_ms = updated_at_ms = began_at_ms`. Sie geht durch denselben Weg wie `push_message` (Unterhaltung anlegen, `server_at_ms`, verteilen); den gemeinsamen Teil herauslösen, nicht kopieren.
- `push_message` lehnt einen von einem Gerät gesendeten Anhang `call` mit `reason::INVALID` ab: Nur der Server schreibt solche Zeilen.
- `core_storage::messages::unread`: Eine Nachricht mit Anhang `call` zählt nur bei `no_answer`, `cancelled`, `busy` (`json_extract` auf `attachment_json`). Alles andere zählt wie bisher.
- `core-ffi`: `AttachmentView::Call` wird bis Meilenstein 2 zu `AttachmentInfo::Unknown`; Trail zeigt „Anhang“.
- Base zeigt eine leise Zeile in der Mitte wie beim Live-Standort, mit der Uhrzeit dahinter („ · 14:30“):

| outcome | eigener Anruf | Anruf des anderen |
|---|---|---|
| answered | `Anruf · 4:32 min` | `Anruf · 4:32 min` |
| no_answer, cancelled, busy | `Anruf · nicht angenommen` | `Verpasster Anruf` |
| declined | `Anruf · abgelehnt` | `Anruf abgelehnt` |
| failed | `Anruf · fehlgeschlagen` | `Anruf · fehlgeschlagen` |

  Dauer: `m:ss min`, ab einer Stunde `h:mm:ss h`. In der Liste der Unterhaltungen: `📞 Anruf`, bei `call_missed` vom anderen `📞 Verpasster Anruf`, von mir `Du: 📞 Anruf`.

- [ ] **Step 1: Tests schreiben.**
  - `core-sync`: `Call` in `attachments()` aufnehmen; `call_line_ids_are_stable` (feste UUID eintragen, verschieden von der Anrufkennung).
  - `apps/server/tests/messages.rs`: `a_call_has_one_line` (zweimal `add_call_line`: einmal `Some([Anrufer, Angerufener])`, dann `None`; beide Konten haben denselben Eintrag mit `server_at_ms`), `a_first_call_opens_the_chat`, `a_disabled_callee_gets_no_line`, `a_device_cannot_write_a_call_line` (Ergebnis abgelehnt, `invalid`).
  - `core-storage/tests/messages.rs`: `only_missed_calls_are_unread` (sechs Zeilen des anderen, je Ergebnis eine → `unread_messages() == 3`), `own_call_lines_are_read`.
  - `core-app`: `a_call_line_is_shown` (View und beide Vorschauen).
  - `apps/base/ui/tests/messages-logic.test.mjs`: `callLine(view, fromMe)` für alle Felder der Tabelle, Dauer 272 → `4:32 min`, 3725 → `1:02:05 h`, 0 → `0:00 min`; `preview` für die drei Fälle.
- [ ] **Step 2:** `cargo test -p core-sync -p zerogrid-server -p core-storage -p core-app` und `node --test apps/base/ui/tests/*.test.mjs` → die neuen schlagen fehl.
- [ ] **Step 3: Umsetzen**; `callLine` in `messages-logic.ts`, Texte in `i18n/de.ts`.
- [ ] **Step 4:** Dieselben Tests, dazu `cargo test -p core-ffi` und `pnpm build` in `apps/base/ui`, grün.
- [ ] **Step 5: Commit** „Add the line a call leaves in a conversation“.

### Task 2: Botschaften und die Regeln am Server

**Interfaces – Produces** (`core_sync::call`, alle serde, `tag = "type"`, snake_case):

```rust
pub const RING: Duration;          // 45 s
pub const SILENT: Duration;        // 30 s
pub const CALLER_LOST: Duration;   // 10 s
pub const PING_EVERY: Duration;    // 10 s, without a call
pub const PING_IN_CALL: Duration;  // 3 s, from Start or Incoming to the end
pub const WAKE_AFTER: Duration;    // 1500 ms
pub const MAX_MESSAGE: usize = 64 << 10;

pub enum ToServer {
    Start { call: Uuid, to: Uuid },
    Ringing { call: Uuid },            // this device rings now
    Accept { call: Uuid },
    Decline { call: Uuid },
    Connected { call: Uuid },          // sound flows for the first time
    Hangup { call: Uuid },
    Resume { call: Uuid },             // after a new connection
    Signal { call: Uuid, payload: serde_json::Value },
    Ping,
}
pub enum ToDevice {
    Welcome { ringing: Option<Incoming> },   // always the first message
    Incoming(Incoming),
    Ringing { call: Uuid },
    Accepted { call: Uuid, replaces: Option<Uuid> },
    Resumed { call: Uuid },
    Signal { call: Uuid, payload: serde_json::Value },
    Ended { call: Uuid, reason: EndReason },
    Pong,
}
pub struct Incoming { pub call: Uuid, pub from: Uuid, pub name: String }
pub enum EndReason { Hangup, Declined, NoAnswer, Busy, Cancelled, Elsewhere, Unavailable, Failed, Unknown }
pub enum CallSignal {                  // the payload, only devices read it
    Offer { sdp: String, round: u32 },
    Answer { sdp: String, round: u32 },
    Candidate { sdp: String, mid: Option<String>, index: i32 },
    AskRestart,
}
```

`apps/server/src/calls.rs`, ohne Ein-/Ausgabe und ohne Uhr:

```rust
pub(crate) struct Member { pub user: Uuid, pub name: String, pub device: Uuid }
pub(crate) enum Effect {
    Send { device: Uuid, message: ToDevice },
    /// Ring the devices of `user` through Apple, except those in `not`.
    Wake { call: Uuid, user: Uuid, not: Vec<Uuid> },
    Line(CallLine),
}
impl CallState {
    pub fn connected(&mut self, who: &Member, now: Instant) -> Vec<Effect>;
    pub fn disconnected(&mut self, device: Uuid, now: Instant) -> Vec<Effect>;
    pub fn handle(&mut self, who: &Member, message: ToServer, now: Instant, now_ms: i64) -> Vec<Effect>;
    /// What is due by `now`.
    pub fn tick(&mut self, now: Instant) -> Vec<Effect>;
    pub fn next_due(&self) -> Option<Instant>;
    pub fn device_gone(&mut self, device: Uuid, now: Instant) -> Vec<Effect>;
    pub fn is_ringing(&self, call: Uuid) -> bool;
}
```

**Regeln** (über die der Spec hinaus):
- Je Konto höchstens ein Anruf. Dieselbe `Start`-Kennung vom selben Gerät noch einmal: kein neuer Anruf, der Anrufer bekommt `Ringing`, falls es schon klingelt. Eine Kennung, die ein anderer Anruf trägt: `Ended { Failed }`.
- Ruft A B an, während B bei A klingelt: As Gerät nimmt Bs Anruf an. Beide bekommen `Accepted { call: Bs Kennung }`, As Gerät mit `replaces: Some(eigene Kennung)`.
- Besetzt: Der Anrufer bekommt `Ended { Busy }`, der laufende Anruf merkt nichts, es entsteht eine Zeile `busy`.
- `Start` schickt `Incoming` an jedes verbundene Gerät des Angerufenen und sofort `Wake` mit den verbundenen Geräten in `not`. 1,5 s später folgt ein zweites `Wake`, wenn ein verbundenes Gerät noch kein `Ringing` geschickt hat; `not` nennt dann die Geräte, die eines geschickt haben. Schon geweckte Geräte weckt Aufgabe 4 je Anruf nicht noch einmal.
- Das erste `Accept` gewinnt; andere Geräte des Kontos bekommen `Ended { Elsewhere }`, auch bei `Decline`. Ein spätes `Accept` bekommt `Ended` mit dem wahren Grund, solange der Anruf bekannt ist, sonst `Unknown`. Beendete Anrufe bleiben dafür 60 s bekannt.
- `Signal` geht nur zwischen dem Gerät des Anrufers und dem annehmenden Gerät, nur im Zustand `active`; ist das Ziel nicht verbunden, wird es verworfen.
- Eine getrennte Verbindung beendet nichts sofort. Es zählt die letzte Botschaft (auch `Ping`) des Geräts, nach einer neuen Verbindung erst ab der ersten, die den Anruf nennt (eine neu gestartete App kennt ihn nicht mehr): 10 s beim Anrufer während des Klingelns → `cancelled`; 30 s im Gespräch → Ende, der andere bekommt `Ended { Failed }`.
- Ergebnis nach dem Annehmen: Hat ein Gerät `Connected` gemeldet, `answered`, Dauer ab dem Annehmen (bei einem Verlust bis zur letzten Botschaft des Verlorenen), sonst `failed` ohne Dauer.
- `device_gone` wirkt wie `Hangup` bzw. `Decline` dieses Geräts; ein nur mitklingelndes Gerät fällt still heraus.
- Jeder Anruf, der `ringing` erreicht hat, und jedes `busy` ergibt genau ein `Line`. `Unavailable` ergibt keines.

- [ ] **Step 1: Tests schreiben** (in `calls.rs`, `now + Duration`): `it_rings_and_is_answered`, `everyone_rings_the_first_wins`, `declining_ends_it_everywhere`, `it_stops_after_45_seconds` (bei 44 s klingelt es noch), `a_busy_account_is_not_disturbed`, `calling_each_other_connects`, `the_same_start_twice_is_one_call`, `a_lost_caller_stops_the_ringing` (Zeile `cancelled`), `a_short_loss_is_survived` (29 s, dann `Resume` → `Resumed`), `a_long_loss_ends_it` (Dauer bis zur letzten Botschaft), `without_sound_it_failed`, `signals_reach_only_the_other_one` (ein drittes Gerät und ein fremdes Konto erreichen nichts), `a_device_that_connects_late_hears_it_ring` (`Welcome` mit `ringing`), `silent_devices_are_woken_after_a_moment`, `a_late_accept_learns_why`, `each_call_has_one_line` (über alle Enden). In `core-sync`: `messages_round_trip`, `debug_shows_no_sdp`.
- [ ] **Step 2:** `cargo test -p zerogrid-server calls` → schlägt fehl. **Step 3: Umsetzen.** **Step 4:** grün.
- [ ] **Step 5: Commit** „Decide at the server who rings and when a call ends“.

### Task 3: Einrichten, Relay-Zugang, WebSocket

**Interfaces – Produces:**
- `config.rs`: `Config.calls: Option<Calls>`, `Calls { turn_url: String, turn_secret_file: PathBuf }`. Fehlende oder leere Einträge wie bei `[apple]` (`missing entry "calls.turn_url"`). `turn_url` muss mit `turn:` beginnen. Vorhandene `Config`-Literale in Tests bekommen `calls: None`.
- `turn.rs`: `Turn::load(&Calls) -> io::Result<Turn>` (Datei gekürzt um Leerraum, mindestens 32 Zeichen; der Fehler nennt die Datei, nie den Inhalt), `Turn::access(&self, now_s: i64) -> TurnAccess`.
- `core_sync::call`: `TurnAccess { urls: Vec<String>, username: String, credential: String, ttl_s: u32 }`, `Debug` ohne `credential`. Benutzername `<Ablauf in s>:<16 Hex-Zeichen Zufall>`, Passwort Base64 von HMAC-SHA1 (`ring::hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY`), `ttl_s = 7200`.
- `POST /api/v1/calls/turn` → `TurnAccess`; `GET /api/v1/calls/socket` → WebSocket; beide hinter `require_device`, ohne `[calls]` `404 not_found`. `wire::Status` und `/status` bekommen `calls: bool`.
- `accounts.rs`: `Accounts::devices_alive(&self, devices: &[Uuid]) -> Result<Vec<Uuid>>` (vorhanden, Konto nicht gesperrt).
- `testing::RunningServer::call_sockets(&self) -> usize`.

**Regeln:**
- axum mit Feature `ws`; `run` bedient Verbindungen mit `.with_upgrades()`, sonst kommt kein WebSocket zustande. Ein WebSocket hält keinen der 64 Plätze; eigene Grenze: 200, darüber `503`. Je Gerät eine Verbindung, eine neue ersetzt die alte, deren Schließen zählt dann nicht mehr als Trennung.
- Höchstens 64 KiB je Botschaft; Unlesbares schließt die Verbindung. 30 s ohne Botschaft schließt sie. Je Verbindung höchstens 256 wartende Botschaften, sonst wird sie geschlossen. **Keine WebSocket-Pings vom Server**: Der Kern liest und schreibt in getrennten Threads (Aufgabe 6); lebendig hält `Ping`/`Pong`.
- `Start` prüft vorher `active_among(&[to])` und `to != eigenes Konto`, sonst `Ended { Unavailable }`.
- Ein Task ruft `tick` zu `next_due` und prüft alle 10 s `devices_alive` für alle verbundenen Geräte. `remove_device` ruft `device_gone` wie bei `live`.
- `Line` wird auf einem Blocking-Thread geschrieben, danach `waiters.wake` für die berührten Konten und nur bei `missed()` `wakes.notify` für den Angerufenen. Ein Fehler kommt ins Log, ohne Konten.
- Beim Stoppen des Servers schließen alle WebSockets sofort.

- [ ] **Step 1: Tests schreiben.** `config.rs`: `calls_is_read`, `calls_must_be_complete`. `turn.rs`: `the_password_is_what_coturn_expects` (Geheimnis `testsecret` direkt gesetzt, Name `1797895880:versuch` → `yqwkG4MFSQXHpHFt0b0/cyhSUwo=`), `a_missing_secret_stops_the_start`. `tests/calls.rs` (tungstenite als Dev-Abhängigkeit): `two_devices_talk_through_the_server` (Start bis Auflegen, Signale unverändert, beide Konten haben die Zeile, ein wartendes `changes` antwortet), `a_missed_call_wakes_like_a_message`, `an_answered_call_wakes_nobody` (Attrappe von Apple), `without_calls_nothing_changes` (`status.calls` falsch, beide Adressen 404), `without_a_token_nothing` (401), `a_new_socket_replaces_the_old_one`, `removing_the_device_ends_its_call`, `disabling_an_account_ends_its_call`, `garbage_closes_the_socket` und `too_long_closes_the_socket` (ein Anruf anderer läuft weiter), `many_sockets_leave_room_for_requests` (70 offen, `/status` antwortet), `stopping_does_not_wait_for_sockets` (unter 2 s), `the_log_names_nobody`.
- [ ] **Step 2:** `cargo test -p zerogrid-server` → schlägt fehl. **Step 3: Umsetzen.** **Step 4:** dreimal grün.
- [ ] **Step 5: Commit** „Carry call signals over a WebSocket and hand out relay access“.

### Task 4: Anruf-Weckruf über Apple

**Interfaces:**
- Consumes: `Effect::Wake`, `CallState::is_ringing`.
- Produces: `PUT /api/v1/calls/push` mit `wire::CallPushDevice { token: String, sandbox: bool, topic: String }`, `DELETE /api/v1/calls/push` (204, auch ohne Meldung). Prüfungen, Reihenfolge und Fehler wie bei `/api/v1/push`, ohne Vorschau-Schlüssel; ohne `[apple]` oder `[calls]` ist `PUT` 404. `topic` ist die App-Kennung **ohne** `.voip`.
- Migration 6: `voip_devices (device_id BLOB PRIMARY KEY REFERENCES devices(id) ON DELETE CASCADE, apns_token TEXT NOT NULL, sandbox INTEGER NOT NULL, created_at INTEGER NOT NULL, UNIQUE (apns_token, sandbox)) STRICT`.
- `apns.rs`: `Apns::send(&self, device: &Target, push: Push<'_>, now_s: i64) -> Sent` mit `enum Push<'a> { Message { wake: &'a str }, Call }`.

**Regeln:** Eigene Aufgabe und eigene 8 Plätze, nicht die Warteschlange der Nachrichten: Hängende Nachrichten-Weckrufe dürfen kein Klingeln aufhalten. Vor jedem Versuch zählt `is_ringing`; bei `Sent::Later` neue Versuche nach 1, 3 und 8 s. `Sent::Gone` vergisst die Meldung. Je Anruf und Gerät höchstens ein angenommener Weckruf. Gesperrte Konten werden nicht geweckt.

- [ ] **Step 1: Tests schreiben.** `apns.rs`: `a_call_push_tells_nothing` (Kopfzeilen `voip`, `10`, `0`, `<topic>.voip`; Inhalt genau `{"aps":{}}`). `db.rs`: Migration von 5 behält alle Zeilen (Muster der vorhandenen Tests). `tests/calls.rs`: `a_closed_app_is_woken`, `an_open_app_is_not_woken` (schickt `Ringing`), `a_silent_socket_is_woken_too` (verbunden, schweigt → nach 1,5 s genau ein Weckruf), `all_phones_of_the_account_are_woken`, `nobody_is_woken_after_the_end` (Apple antwortet 503, Anrufer legt auf → kein weiterer Versuch), `slow_message_wakes_do_not_delay_a_call` (8 hängende Nachrichten-Weckrufe, Anruf-Weckruf binnen 1 s da), `signing_out_forgets_the_call_token`, `an_unknown_token_is_forgotten`, `the_caller_does_not_wait_for_apple`.
- [ ] **Step 2:** schlagen fehl. **Step 3: Umsetzen.** **Step 4:** `cargo test -p zerogrid-server` dreimal grün.
- [ ] **Step 5: Commit** „Wake iPhones for a call through Apple“.

### Task 5: Der Anruf-Automat im Kern

**Interfaces – Produces** (`core-app/src/calls/machine.rs`, ohne Netz, Threads und Uhr):

```rust
pub enum CallPhase { Calling, Ringing, Incoming, Connecting, Talking, Reconnecting, Over(CallEnd) }
pub enum CallEnd { Hangup, Declined, NoAnswer, Busy, Cancelled, Elsewhere, Unavailable, NoServer, Failed, SignedOut }
pub struct CallView { pub call: Uuid, pub peer: Uuid, pub name: String, pub outgoing: bool,
                      pub phase: CallPhase, /// since the call was accepted
                      pub talking_for: Option<Duration> }
/// From the app's WebRTC.
pub enum MediaEvent { Offer { sdp: String }, Answer { sdp: String },
                      Candidate { sdp: String, mid: Option<String>, index: i32 },
                      Connected, Disconnected, Failed }
/// To the app's WebRTC.
pub enum MediaOrder { Open { access: TurnAccess, offer: bool }, SetOffer { sdp: String }, SetAnswer { sdp: String },
                      AddCandidate { sdp: String, mid: Option<String>, index: i32 },
                      Restart { access: TurnAccess }, Close }
pub(crate) enum Event { Start { call: Uuid, peer: Uuid, name: String }, Answer(Uuid), Decline(Uuid), Hangup(Uuid),
                        Woken, NetworkChanged, SocketUp, SocketDown, Server(ToDevice),
                        Access(Result<TurnAccess, SyncError>), Media(MediaEvent), SignedOut }
pub(crate) enum Order { Send(ToServer), FetchAccess, Media(MediaOrder), Show(CallView), NothingRings, Reconnect }
impl Machine {
    pub fn handle(&mut self, event: Event, now: Instant) -> Vec<Order>;
    pub fn tick(&mut self, now: Instant) -> Vec<Order>;
    pub fn next_due(&self) -> Option<Instant>;
    /// A call runs, or a wake-up still waits for one.
    pub fn needs_socket(&self) -> bool;
}
```

**Regeln:**
- Auf `Incoming` (auch in `Welcome`) antwortet der Automat sofort mit `Ringing`; darauf stützt sich die 1,5-s-Regel des Servers.
- Höchstens ein Anruf. `Start` während eines Anrufs ändert nichts. `Answer`, `Decline`, `Hangup` mit fremder Kennung ändern nichts. Ein `Incoming` während eines Anrufs bleibt unbeantwortet; besetzt entscheidet der Server.
- Der Relay-Zugang wird bei `Start` und bei `Incoming` geholt, damit er beim Annehmen da ist; vor einem ICE-Neustart neu, wenn er älter als eine Stunde ist. Das Angebot macht immer der Anrufer (nach `Accepted.replaces` also der andere). Fehlt der Zugang beim Annehmen, `Open` erst danach.
- `round` beginnt bei 0 und steigt mit jedem Neustart; Antworten einer früheren Runde werden verworfen. Kandidaten vor der Gegenbeschreibung reicht der Kern erst danach weiter.
- `Disconnected`: nach 3 s Neustart. `Failed` und `NetworkChanged`: sofort; `NetworkChanged` zusätzlich `Reconnect`. Der Angerufene bittet mit `AskRestart`. Nach `Resumed` wird neu gestartet, wenn der Ton nicht läuft. Signale ohne Verbindung werden verworfen, nicht aufgehoben.
- Fristen: `Calling` ohne Antwort des Servers 10 s → `NoServer`; Klingeln 50 s → `NoAnswer` (der Server beendet nach 45 s); `Connecting` und `Reconnecting` 20 s → `Failed`; `Woken` ohne klingelnden Anruf in `Welcome` sofort, ohne Verbindung nach 8 s → `NothingRings`.
- `Ended { Unknown }` im Gespräch: weiter ohne Server, keine Neustarts mehr; reißt der Ton ab, endet es nach 20 s. Außerhalb eines Gesprächs: `Over(Cancelled)`.
- Jedes Ende gibt genau einmal `Media(Close)` (wenn `Open` ging) und `Show` mit `Over`. Auflegen wirkt hier sofort, auch ohne Netz.

- [ ] **Step 1: Tests schreiben** (Hilfstyp `Pair`: zwei Automaten am echten `CallState`-Ablauf nachgestellt durch feste Botschaften): `calling_and_talking`, `being_called_and_answering`, `answering_before_the_access_is_there`, `candidates_wait_for_the_description`, `a_network_change_restarts_the_sound`, `the_callee_asks_for_the_restart`, `an_old_answer_is_dropped`, `twenty_seconds_without_sound_end_it` (bei 19 s noch `Reconnecting`), `old_access_is_renewed` (59 min nein, 61 min ja), `elsewhere_stops_the_ringing`, `calling_each_other_swaps_the_roles`, `woken_for_nothing`, `woken_without_a_server` (8 s), `a_forgotten_call_goes_on`, `hanging_up_offline_ends_it_here`, `signing_out_ends_it`, `close_comes_once` (über alle Enden).
- [ ] **Step 2:** `cargo test -p core-app calls` → schlägt fehl. **Step 3: Umsetzen.** **Step 4:** grün.
- [ ] **Step 5: Commit** „Run a call as a state machine in the core“.

### Task 6: Verbindung, App-Schnittstelle, FFI

**Interfaces – Produces:**
- `core_sync::call_socket`: `connect(address: &str, token: &str, limit: Duration) -> Result<(CallReader, CallWriter), SyncError>`, `CallReader::read(&mut self) -> Result<ToDevice, SyncError>`, `CallWriter::send(&mut self, &ToServer) -> Result<(), SyncError>`, `CallWriter::close(&self)` (schließt den `TcpStream`, weckt den Leser). `SyncClient::turn_access(&self) -> Result<TurnAccess, SyncError>`.
- `App`: `calls_available(&self) -> Result<bool, AppError>` (fragt `/status`), `calls_known(&self) -> Result<bool, AppError>` (letzte Antwort für diesen Server, Einstellung `call.server`), `call_start(&self, to: Uuid) -> Result<Uuid, AppError>` (`NotSignedIn`, `NoSuchContact`, `CallsUnsupported`, `CallRunning`), `call_answer/call_decline/call_hangup(&self, call: Uuid)`, `call_listen(&self, on: bool)` (App vorn), `call_woken(&self)`, `call_network_changed(&self)`, `call_media(&self, call: Uuid, event: MediaEvent)`, `call_status(&self) -> Option<CallView>`, `call_push_register(&self, token: String, sandbox: bool, topic: String)`, `call_push_unregister(&self)`.
- `trait CallObserver: Send + Sync { fn on_call(&self, view: CallView); fn on_call_media(&self, call: Uuid, order: MediaOrder); fn on_nothing_rings(&self); }`, gesetzt mit `App::set_call_observer(&self, Arc<dyn CallObserver>)`.
- `core-ffi/src/calls.rs`: dasselbe für Swift und Kotlin mit Records und Enums (`CallInfo`, `CallPhaseInfo`, `CallMediaEvent`, `CallMediaOrder`), eigenes `#[uniffi::export(with_foreign)] trait CallListener`, `CoreApp::set_call_listener`. Kennungen als Text, Gründe als Wort in snake_case. `testing::set_call_timing`.

**Regeln:**
- tungstenite nur mit Feature `handshake`. Lesen und Schreiben über zwei `WebSocket`-Hüllen auf `try_clone` desselben `TcpStream`: Eine liest nur, eine schreibt nur. Das geht, weil der Server keine WebSocket-Pings schickt. `https`-Adressen: `SyncError::Unsupported`, Anrufe gelten dort als nicht verfügbar. `TCP_NODELAY` an, Lesefrist 25 s.
- `Ping` alle `PING_EVERY`, während eines Anrufs alle `PING_IN_CALL`. Solange der Automat eine Verbindung braucht: 7 s ohne Botschaft des Servers, oder 3 s ohne Antwort auf `Start` oder `Accept`, und die App trennt und verbindet sofort neu. Nur einmal, bis der Server wieder etwas beantwortet hat; sonst verließe sie einen langsamen Server immer wieder.
- Ein Thread `calls` führt den Automaten und schreibt, ein zweiter liest; Aufbau und Sperren wie im Modulkopf von `live/mod.rs`. Relay-Zugang holt ein eigener kurzer Thread, damit er kein Klingeln aufhält.
- Verbunden ist der Kern nur, wenn angemeldet, der Server Anrufe kann und (`call_listen(true)` oder `needs_socket()`). Pausen: in einem Anruf 1 s, sonst 1, 2, 5, 15, 60 s; `call_listen(true)`, `call_woken` und `call_network_changed` versuchen es sofort.
- `sign_out_device`, `remove_account_from_device`, Sperren und Kontowechsel: Anruf endet mit `SignedOut`, `Hangup` wird noch versucht (höchstens 1 s), die Meldung beim Server geht wie beim Nachrichten-Weckruf zurück.
- Ein Anruf legt keine Nachricht an; die Zeile kommt mit dem Abgleich.

- [ ] **Step 1: Tests schreiben** (`tests/calls.rs`, zwei Kerne am Testserver, Ton als Attrappe, die auf `Open`/`SetOffer`/`SetAnswer` mit festen Texten antwortet und `Connected` meldet; Leitung über `common/proxy.rs`): `a_call_from_start_to_line` (beide `Talking`, nach dem Auflegen haben beide nach einer Runde die Zeile, `unread` 0), `nobody_answers` (kurze Fristen; beim Angerufenen `unread` 1), `declining`, `busy`, `two_devices_ring_one_answers`, `the_line_is_cut_for_a_moment` (Proxy trennt, danach wieder `Talking`), `a_server_restart_keeps_the_talk` (gleicher Port), `a_woken_app_hears_who_calls`, `signing_out_while_talking`, `an_old_server_has_no_calls`, `closing_does_not_wait` (unter 1 s), `hidden_apps_hold_no_connection` (`call_sockets() == 0`), `messages_go_on_during_a_call`. `core-ffi`: `a_call_crosses_the_boundary`, `call_words_are_fixed`.
- [ ] **Step 2:** schlagen fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-sync -p core-app -p core-ffi` dreimal grün; `cargo check -p core-ffi --target aarch64-linux-android` und `--target aarch64-apple-ios` (scheitert eines nur an fehlenden Werkzeugen dieses Rechners, im Bericht so sagen).
- [ ] **Step 5: Commit** „Hold calls in the core for Trail, Android and Base“.

### Task 7: Werkzeug, Relay, Doku, Übergabe

**Files:** Create: `tools/call-cli/{Cargo.toml,src/main.rs}`, `apps/server/deploy/turnserver.conf.example`, `apps/server/deploy/coturn-zerogrid.conf` (Drop-in), `docs/superpowers/plans/2026-12-22-uebergabe-anrufe-server.md`. Modify: `apps/server/deploy/nftables.conf.example`, `apps/server/server.example.toml`, `docs/SERVER.md`, `docs/KOMMANDOZEILE.md`.

**Interfaces – Produces:**
- `call-cli --data <Ordner> login <Adresse> <Login>` (Passwort von der Eingabe, nie als Argument; Gerätename `call-cli`), `call <Anzeigename> [--seconds N]`, `wait [--accept|--decline|--ignore] [--seconds N]`, `logout`. Baut auf `core_app::App` mit derselben Ton-Attrappe wie die Tests; gibt je Änderung eine Zeile mit Uhrzeit und Phase aus. Hört man nichts, ist das richtig.
- `turnserver.conf.example`: wie im Versuch bestanden (`listening-ip`, `relay-ip`, 3478, 49160–49200, `use-auth-secret`, `static-auth-secret`, `realm=zerogrid`, `fingerprint`, `no-tcp-relay`, `no-tls`, `no-dtls`, `no-cli`, `no-multicast-peers`, `denied-peer-ip=0.0.0.0-255.255.255.255`, `allowed-peer-ip=<eigene Adresse>`, `syslog`, `no-stdout-log`), dazu `no-tcp`, `user-quota=8`, `total-quota=40`; nur Platzhalter.
- Drop-in: `After=network-online.target`, `Wants=network-online.target`, `Restart=always`, `RestartSec=5`; sonst findet coturn nach einem Neustart die LAN-Adresse womöglich noch nicht.
- nftables: UDP 3478 und 49160–49200 aus `$LAN` und von `wg0`, nichts aus dem Internet.
- `docs/SERVER.md`: Abschnitt „Anrufe“ (Einrichten, Adressen, Antworten, Prüfen), Schema 6 im Absatz „Vor dem Ausrollen“, Zeile `[calls]` in der Tabelle.

**Übergabe** (Befehle für den Server mit der Überschrift „auf dem Server“, ohne `ssh`-Zeile, mit echten Werten nur im Chat): Sicherung von `data`; neues Geheimnis nach `/etc/zerogrid/turn-secret` (nur für den Dienst lesbar) und in `/etc/turnserver.conf`, das des Versuchs verwerfen; `[calls]` in `server.toml`; Firewall in `/etc/nftables.conf` dauerhaft statt der Regeln von Hand; Port 8771 und `~/anrufe-versuch` weg; musl-Programm einspielen; Neustart. Danach prüfen:

| Nr | Prüfung | Erwartet |
|---|---|---|
| 1 | `/api/v1/status` | `"calls":true`, `"wake":true` |
| 2 | `turnutils_uclient` mit einem Zugang aus `/calls/turn` | kein Verlust |
| 3 | dasselbe mit falschem Passwort | abgewiesen |
| 4 | Zugang mit Ablauf in 60 s, Verbindung über 12 min gehalten | läuft weiter; sonst muss der Kern vor Ablauf erneuern |
| 5 | 3478/udp von außen ohne VPN (Handy ohne Tunnel) | keine Antwort |
| 6 | `call-cli call` vom Linux-Rechner, `call-cli wait --accept` mit dem Testkonto | Gespräch, danach Zeile in Base mit Dauer |
| 7 | `wait --ignore` | „Verpasster Anruf“ in Base, ungelesen; Mitteilung am iPhone (Text dort noch „Anhang“) |
| 8 | Neustart des Surface | Server, coturn und Firewall sind von selbst wieder da |
| 9 | Nachrichten, Abgleich, Live-Standort in Trail und Base | wie vorher |

- [ ] **Step 1: Tests schreiben** in `tools/call-cli`: `two_tools_call_each_other` gegen den Testserver, `a_password_is_never_an_argument`; in `config.rs`: `example_file_names_calls` (der auskommentierte Abschnitt der Beispieldatei ist einkommentiert gültig).
- [ ] **Step 2:** schlagen fehl. **Step 3: Umsetzen, Doku und Übergabe schreiben.**
- [ ] **Step 4:** Alles aus der CI für Rust und Base lokal grün: `cargo fmt --all --check`, clippy wie oben, `cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors`, `node --test apps/base/ui/tests/*.test.mjs`; `cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl`.
- [ ] **Step 5: Commit** „Add the call tool, the relay setup and the handover“.
- [ ] **Halt:** Ergebnis zeigen. Ausrollen auf dem Surface nur mit dem Nutzer (sudo). Danach Ergebnisse festhalten, nach dem Push fragen, PR, `--no-ff`-Merge nach seinem Okay.

## Festlegungen von Claude zum Gegenlesen

1. Der Name des Anrufers kommt gleich mit der ersten Botschaft der Verbindung; die Anfrage `GET /api/v1/calls/<zahl>` aus dem Entwurf entfällt, und zu Apple geht nicht einmal eine Zufallszahl.
2. Ein iPhone mit offener App wird nur geweckt, wenn es sich nach 1,5 s nicht als klingelnd meldet. Sonst klingelte es doppelt.
3. Verschwindet der Anrufer beim Klingeln, hört es nach 10 s auf, nicht erst nach 30.
4. „Fehlgeschlagen“ steht nur da, wenn nie Ton floss. Reißt ein Gespräch nach 20 Minuten ab, steht die Dauer da.
5. Base zeigt die Zeilen schon jetzt richtig. Trail zeigt bis Meilenstein 2 „Anhang“; dort entstehen dann auch die deutschen Texte (der Entwurf sah sie im Kern vor, beim Live-Standort liegen sie aber in den Apps).
6. Anrufe gehen nur mit `http`-Adressen des Servers, wie bei euch im VPN.
7. Eine Sperre auf der Kommandozeile beendet ein Gespräch nach höchstens 10 s, nicht sofort.
