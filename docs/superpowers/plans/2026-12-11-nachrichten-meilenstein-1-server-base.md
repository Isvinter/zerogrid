# Nachrichten, Meilenstein 1: Server und Text in Base – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Zwei Konten am selben Server können sich in Base Textnachrichten schreiben: Der Server verteilt eine Nachricht an die Mitglieder der Unterhaltung, Base zeigt den neuen Bereich „Nachrichten“ mit Kontakten, Gesprächen, Ungelesen-Zähler und Zustellung nach etwa einer Sekunde.

**Architecture:** Zwei neue Arten im vorhandenen Abgleich: `message` (der Server sieht erstmals in `data` hinein, prüft, stempelt `server_at_ms` und legt jedem anderen Mitglied eine Kopie in dessen Einträge) und `chat_state` (gewöhnlicher Eintrag, Lesestand). Der Server bekommt `chats`/`chat_members`, `GET /api/v1/users` und `wait` an `GET /api/v1/sync/changes`. `core-storage` hält Kontakte, Nachrichten und Lesestände je Besitzer, `core-app` die Fassade, das Senden/Annehmen im Abgleich und einen Wächter-Thread, der mit `wait` auf Neues wartet und eine Runde anstößt. Base bekommt Tauri-Befehle und den Bereich.

**Tech Stack:** Rust (axum, tokio, rusqlite, serde, uuid v5, ureq), Tauri 2, TypeScript; Tests mit dem Testserver (`zerogrid_server::testing`, `crates/core-app/tests/common/sync.rs`).

**Spec:** `docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` (Abschnitte „Kontakte“, „Unterhaltungen“, „Neue Eintragsarten“, „Was der Server mit diesen Arten tut“, „In den Apps“, „Was auf keinen Fall passieren darf“). Die Regeln des Abgleichs: `docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md`. Vorbild im Code für neue Arten: `crates/core-storage/src/pack_sync.rs`, `crates/core-app/src/sync/pack.rs`, `crates/core-app/tests/sync_pack.rs`; für einen Bereich in Base: `apps/base/ui/src/gear-view.ts`, `apps/base/src-tauri/src/pack.rs`, `gear-selftest.ts`.

## Global Constraints

- Branch `feature/messages` (besteht, trägt die Spec). Nach diesem Meilenstein anhalten und dem Nutzer zeigen; nicht pushen ohne Nachfrage. Ein weiterer Halt liegt in Aufgabe 8 (Mockup).
- Nicht Teil dieses Meilensteins: Anhänge und Dateien an Nachrichten, `message_part`, Übernehmen, „Senden an …“, Live-Standort, Weckruf, Oberfläche in Trail, Gruppen. `attachment` ist immer `null`; der Server lehnt eine `message` mit Dateien oder mit `attachment != null` als `invalid` ab (Meilenstein 3 hebt das auf).
- Lints des Workspace: kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` grün.
- Code und Kommentare Englisch; UI-Texte Deutsch, nur in `apps/base/ui/src/i18n/de.ts`. In der Oberfläche heißt es „Nachrichten“, nie „Teilen“ oder „Chat“.
- Feste Werte: `KIND_MESSAGE = "message"`, `KIND_CHAT_STATE = "chat_state"`, `MESSAGE_FORMAT = 1`, `CHAT_STATE_FORMAT = 1`, Text 1 bis 4000 Zeichen (Unicode-Skalare, nach `trim`), `CHAT_NAMESPACE = de07b091-9dac-4055-b781-a20c47ef598a`, `wait` höchstens 30 s, `SYNC_LEVEL` wird 5, Schema `core-storage` wird 15, Schema des Servers wird 3.
- Für alle anderen Arten verhält sich der Server exakt wie heute; die bestehenden Server- und Abgleich-Tests bleiben unverändert grün.
- Nachrichten sind unveränderlich: nach der Annahme nimmt der Server je Konto nur noch die Löschung der eigenen Kopie. Löschen wird nie verteilt.
- `server_at_ms` setzt nur der Server. Reihenfolge und „ungelesen“ richten sich nur danach, nie nach Geräteuhren; angezeigt wird `sent_at_ms`.
- Je Konto: alles über `Scope`; ohne Konto gibt es keine Nachrichten. Zwei Konten im selben Base halten **dieselbe Nachrichtenkennung** je einmal: Die Tabelle der Nachrichten hat den Schlüssel `(owner, id)`. Keine Tabelle, die nur nach Eintragskennung schlüsselt (`sync_problems`, `sync_files`), wird für Nachrichten benutzt.
- Ein Gerät sendet Nachrichten nur an einen Server, der `messages: true` in `/api/v1/status` meldet (ein alter Server würde sie annehmen und nie verteilen).
- Ältere App-Versionen und Sky überspringen die beiden Arten (unbekannte Art → `Took::Skipped`); das darf sich nicht ändern. `AppStore::kind_of` kennt die Arten nur in Base und Trail, nicht in Sky.
- UniFFI (`crates/core-ffi`, Swift) ändert sich nicht: neue Methoden von `Listener` haben eine leere Vorgabe, neue Felder werden nicht weitergereicht; `cargo check -p core-ffi` bleibt grün. Trail gleicht die Arten ab dem nächsten Bau stumm mit ab.
- Der echte Server auf dem Surface wird von diesem Plan nicht angefasst; das Ausrollen ist der letzte Schritt und Sache des Nutzers (Aufgabe 9). Der unversionierte Ordner `zerogrid-server` im Wurzelverzeichnis: nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen.
- Temporäre Worktrees brauchen ein eigenes `CARGO_TARGET_DIR`.
- Commit-Nachrichten Englisch, am Ende die `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Nachricht ohne Netz geschrieben, Empfänger hat das Gespräch inzwischen gelesen → beim Eintreffen steht sie unten und ist ungelesen (Tests in Aufgabe 2 und 5).
2. Antwort des Servers auf das Senden geht verloren, das Gerät sendet dieselbe Nachricht erneut (ohne `server_at_ms`) → genau eine Nachricht bei jedem Mitglied, `server_at_ms` unverändert, kein „überholt“-Pingpong (Aufgabe 2 und 5).
3. Zwei Leute schreiben sich ohne Netz gleichzeitig zum ersten Mal → eine Unterhaltung, beide Nachrichten bei beiden (Aufgabe 2 und 5).
4. Zwei Konten im selben Base schreiben sich → jede Nachricht liegt je Konto einmal, keines sieht den Lesestand oder die Löschung des anderen; Kontowechsel bei offenem Bereich zeigt die Gespräche des neuen Kontos (Aufgabe 4, 5, 9).
5. Empfänger gesperrt, unbekannt oder man selbst; `from` ist nicht der Aufrufer; Kennung existiert beim Empfänger schon → abgelehnt, nichts verteilt, die App zeigt „nicht gesendet“ und kommt mit „Erneut versuchen“/„Löschen“ wieder heraus (Aufgabe 2, 5, 8).
6. Server kennt `wait` nicht oder ist nicht erreichbar → der Wächter dreht nicht durch (keine Anfragen in Schleife) und Nachrichten kommen weiter mit der Runde alle 60 s (Aufgabe 6).
7. Base wird geschlossen oder das Konto gewechselt, während der Wächter in einer offenen Anfrage hängt → Schließen dauert nicht länger als heute, keine Runde für das alte Konto (Aufgabe 6).
8. Text mit 4000 Zeichen, mit Emoji und Zeilenumbrüchen, nur Leerzeichen, 4001 Zeichen; HTML im Text wird als Text gezeigt, nie als Markup (Aufgabe 5, 7, 8).

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-sync/src/items.rs`, `content.rs`, `wire.rs`, neu `chat.rs` | Arten, Datenformen, Kennungen, `Contact`, `Status.messages` |
| `crates/core-sync/src/sync_client.rs` | `contacts`, `wait_changes` |
| `apps/server/src/db.rs`, neu `chats.rs`, `items.rs`, `http_sync.rs`, `http_accounts.rs`, `http.rs`, `accounts.rs`, neu `waiters.rs`, `lib.rs` | Schema 3, Regeln für `message`, Verteilen, `GET /users`, `wait`, Status |
| `crates/core-storage/src/migrations.rs`, neu `messages.rs`, neu `message_sync.rs`, `sync.rs`, `scope.rs`, `lib.rs` | Schema 15, Lesen/Schreiben, Abgleich-Seite |
| `crates/core-app/src/` neu `messages.rs`, `sync/` neu `message.rs`, neu `watch.rs`, `sync/mod.rs`, `store.rs`, `entry.rs`, `runner.rs`, `app.rs`, `lib.rs` | Fassade, Senden/Annehmen, Wächter, `Listener` |
| `apps/base/src-tauri/src/` neu `messages.rs`, `main.rs`, `events.rs`, `sync.rs`, `error.rs`, `commands.rs`, `selftest.rs` | Befehle, Ereignis, Selbsttest-Schalter |
| `apps/base/ui/src/` neu `messages-logic.ts`, `messages-view.ts`, `messages-selftest.ts`, `shell.ts`, `main.ts`, `api.ts`, `icons.ts`, `design/icons.ts`, `design/components.css`, `i18n/de.ts`, `index.html`, `diagnostics.ts` | Bereich „Nachrichten“ |

---

### Task 1: Datenformen und Kennungen in `core-sync`

**Files:**
- Modify: `crates/core-sync/src/items.rs`, `content.rs`, `wire.rs`, `lib.rs`, `Cargo.toml` (Feature `v5` von `uuid`, falls nicht an)
- Create: `crates/core-sync/src/chat.rs`

**Interfaces – Produces:**
- `items::{KIND_MESSAGE, KIND_CHAT_STATE}`; `items::reason::NO_RECIPIENT = "no_recipient"`.
- `content::{MESSAGE_FORMAT, CHAT_STATE_FORMAT, MESSAGE_TEXT_MAX: usize = 4000}` und
  - `MessageData { chat: Uuid, from: Uuid, #[serde(default)] peer: Option<Uuid>, sent_at_ms: i64, #[serde(default, skip_serializing_if = "Option::is_none")] server_at_ms: Option<i64>, text: String, #[serde(default)] attachment: Option<serde_json::Value> }`
  - `ChatStateData { chat: Uuid, read_until_ms: i64 }`
- `chat::CHAT_NAMESPACE: Uuid`; `chat::chat_id(a: Uuid, b: Uuid) -> Uuid` = UUIDv5 über die 32 Bytes kleinere ‖ größere Kennung (Vergleich der Bytes); `chat::chat_state_id(user: Uuid, chat: Uuid) -> Uuid` = UUIDv5 über `b"state"` ‖ user ‖ chat; `chat::text_ok(text: &str) -> bool` (nach `trim` 1..=4000 Skalare); `chat::same_message(a: &Item, b: &Item) -> bool`: wie `items::same_content`, aber `data.server_at_ms` zählt auf keiner Seite.
- `wire::Contact { id: Uuid, display: String }`; `wire::Status` bekommt `#[serde(default)] pub messages: bool`.

- [ ] **Step 1: Tests** (Unit-Tests in `chat.rs` und `content.rs`):
  - `chat_id_is_the_same_from_both_sides`: `chat_id(a, b) == chat_id(b, a)`, `!= chat_id(a, c)`; fester Wert für zwei feste Kennungen (einmal ausrechnen, als Konstante im Test festschreiben, damit sich die Ableitung nie still ändert).
  - `state_ids_differ_per_user`: `chat_state_id(a, chat) != chat_state_id(b, chat)`, beide `!= chat`.
  - `text_limits`: `""`, `"  \n"` → false; 4000 × `"ä"` → true; 4001 → false; `"  hi  "` → true.
  - `message_data_round_trips_without_server_time`: ohne `server_at_ms` fehlt das Feld im JSON; mit unbekanntem Zusatzfeld liest es.
  - `same_message_ignores_the_server_time`: gleich bis auf `server_at_ms` → true; anderer Text → false.
  - `an_old_status_has_no_messages`: `{"api":1,"server":"x","free_bytes":0}` liest mit `messages == false`.
- [ ] **Step 2:** `cargo test -p core-sync` → schlägt fehl (Typen fehlen).
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-sync`, `cargo check --workspace --all-targets`, clippy, fmt grün.
- [ ] **Step 5: Commit** „Add the wire forms of messages and chat states“.

### Task 2: Server – Unterhaltungen, Prüfen, Verteilen, Kontakte

**Files:**
- Modify: `apps/server/src/db.rs` (Migration 3), `items.rs`, `accounts.rs`, `http_accounts.rs`, `http.rs` (Status), `lib.rs`
- Create: `apps/server/src/chats.rs`
- Test: `apps/server/tests/messages.rs` (neu), `apps/server/tests/http_accounts.rs`

**Interfaces:**
- Consumes: Aufgabe 1; `items::{push_one, stored, store, next_seq, kept}`, `Caller`, `Db`.
- Produces:
  - Migration 3: `chats (id BLOB PRIMARY KEY, created_at INTEGER NOT NULL, last_at INTEGER NOT NULL) STRICT`, `chat_members (chat_id BLOB NOT NULL REFERENCES chats(id), user_id BLOB NOT NULL REFERENCES users(id), PRIMARY KEY (chat_id, user_id)) STRICT` mit Index auf `user_id`.
  - `chats.rs`: `pub(crate) fn push_message(conn: &Connection, user: Uuid, item: &Item, now_ms: i64) -> rusqlite::Result<(PushOutcome, Vec<Uuid>)>` – das Ergebnis und die Konten, die dadurch einen neuen Eintrag bekamen (für Aufgabe 3). `items::push_one` ruft es für `kind == KIND_MESSAGE` und gibt die Konten nach oben; `Items::push` liefert sie zusätzlich: `pub fn push(&self, …) -> Result<Pushed, ItemsError>` mit `pub struct Pushed { pub outcomes: Vec<PushOutcome>, pub touched: BTreeSet<Uuid> }` (`touched` enthält auch den Aufrufer, wenn etwas angenommen wurde).
  - Regeln von `push_message`, in dieser Reihenfolge:
    1. Umschlag wie heute (`well_formed`, andere Art unter der Kennung, `clock_ahead`). `parent` muss `None` sein, `files` leer, `format == 1` → sonst `invalid`.
    2. **Kennung beim Aufrufer schon gespeichert:** ist `item.deleted` → gewöhnliche Regel „spätere Änderung gewinnt“ auf der eigenen Kopie (`store`, neue Nummer, nichts verteilt; die gespeicherte Löschung hat `data = null`). Ist der gespeicherte Stand gelöscht → `Stale` mit dem Stand. Sonst, wenn `chat::same_message(item, gespeichert)` → `Accepted { seq: gespeichert.seq }`; sonst `Stale { current }`.
    3. **Neu und `deleted`:** `Accepted` nach der gewöhnlichen Regel, nichts verteilt (eine nie gesendete, gelöschte Nachricht).
    4. **Neu:** `data` liest als `MessageData`, sonst `invalid`. `from == user`, `attachment` ist `None`, `chat::text_ok(text)`, `sent_at_ms == item.updated_at_ms` → sonst `invalid`. Unterhaltung unbekannt: `peer` gesetzt, `peer != user`, `chat == chat_id(user, peer)` → sonst `invalid`; `peer` ist ein nicht gesperrtes Konto → sonst `no_recipient`; dann `chats` und beide `chat_members` anlegen. Unterhaltung bekannt: der Aufrufer ist Mitglied → sonst `invalid`.
    5. Hat ein anderes nicht gesperrtes Mitglied unter `item.id` schon einen Eintrag → `invalid`, nichts geschrieben.
    6. `server_at_ms = max(now_ms, chats.last_at + 1)`, `chats.last_at` nachziehen. Der Eintrag wird mit `data.server_at_ms` gespeichert: beim Aufrufer mit dessen nächster Nummer, bei jedem anderen nicht gesperrten Mitglied mit *dessen* nächster Nummer, sonst identisch. Antwort `Accepted { seq: Nummer des Aufrufers, files: [] }`.
  - `Accounts::contacts(&self, caller: &Caller) -> Result<Vec<Contact>>`: alle nicht gesperrten Konten außer dem Aufrufer, nach `display`, dann `login`. `GET /api/v1/users` hinter `require_device` → JSON-Liste.
  - `/api/v1/status` meldet `"messages": true`, wenn der Server einen Datenordner hat.

- [ ] **Step 1: Tests schreiben** (`tests/messages.rs`; Konten und Aufrufer wie in `tests/items.rs`, direkt auf `Items`/`Accounts`, feste `now_ms`):
  - `a_message_reaches_the_other_member`: A sendet an B → `changes` von B enthält denselben Eintrag (Kennung, Text, `from == A`), `server_at_ms == now`; As eigener Stand trägt denselben `server_at_ms`; `Pushed.touched == {A, B}`; ein drittes Konto C sieht nichts.
  - `a_repeated_send_distributes_once`: derselbe Eintrag noch einmal (ohne `server_at_ms`) → `Accepted` mit der alten Nummer, B hat genau einen Eintrag, `server_at_ms` unverändert, `touched` leer.
  - `both_start_the_conversation`: A→B und B→A als erste Nachrichten → eine Zeile in `chats`, zwei Mitglieder, beide Nachrichten bei beiden.
  - `server_time_never_runs_backwards`: zweite Nachricht mit kleinerem `now_ms` → `server_at_ms` = erste + 1.
  - `a_late_message_gets_the_time_of_arrival`: `sent_at_ms` eine Stunde vor `now_ms` → `server_at_ms == now_ms`, `sent_at_ms` unverändert.
  - `what_is_refused`: `from` ≠ Aufrufer; `chat` ≠ `chat_id`; `peer` fehlt bei unbekannter Unterhaltung; `peer` = man selbst; Nichtmitglied schreibt in bekannte Unterhaltung; leerer Text; 4001 Zeichen; `attachment` gesetzt; Datei am Eintrag; `parent` gesetzt; `sent_at_ms != updated_at_ms` → je `invalid`. Gesperrter oder unbekannter `peer` → `no_recipient`. In jedem Fall: keine Zeile in `items`, `chats`, `chat_members`.
  - `an_id_taken_at_the_recipient_is_refused`: B hat unter der Kennung schon eine Route → `invalid`, nichts bei A gespeichert.
  - `deleting_is_only_mine`: B löscht seine Kopie (spätere Zeit) → `Accepted`, Bs Stand gelöscht mit `data == null`; As Stand unverändert und As Nummer unverändert. A löscht seine → B behält. Ein zweites Senden der gelöschten Nachricht durch A → `Stale`.
  - `a_message_cannot_be_edited`: A sendet dieselbe Kennung mit anderem Text und späterer Zeit → `Stale { current }` mit dem alten Text; B unverändert.
  - `a_disabled_member_gets_nothing`: B nach der ersten Nachricht gesperrt, A sendet die zweite → `Accepted`, bei B kein neuer Eintrag.
  - `other_kinds_are_untouched`: ein `track` und ein `chat_state` gehen den alten Weg (kein Eintrag bei anderen Konten).
  - In `tests/http_accounts.rs`: `contacts_lists_the_others` (ohne sich selbst, ohne Gesperrte, ohne Token `401`), `status_reports_messages`.
- [ ] **Step 2:** `cargo test -p zerogrid-server` → neue Tests schlagen fehl.
- [ ] **Step 3: Umsetzen.** `Items::push` bleibt eine Transaktion (`Immediate`) für den ganzen Stapel; Verteilen geschieht darin.
- [ ] **Step 4:** `cargo test -p zerogrid-server` grün, auch alle alten; `cargo check --workspace --all-targets` (Aufrufer von `Items::push` in anderen Crates/Tests an `Pushed` anpassen); clippy, fmt.
- [ ] **Step 5: Commit** „Distribute messages to the members of a conversation“.

### Task 3: Server – `wait` an `GET /sync/changes`

**Files:**
- Create: `apps/server/src/waiters.rs`
- Modify: `apps/server/src/http_sync.rs`, `http.rs` (`App`, `Stores`), `files.rs` (Aufwecken nach `commit`, wenn es Einträge neu nummeriert), `lib.rs`
- Test: `apps/server/tests/http_sync.rs`

**Interfaces:**
- Consumes: `Pushed.touched` aus Aufgabe 2.
- Produces:
  - `waiters::Waiters` (in `App`, `Clone`, `Send + Sync`): `fn wake(&self, users: impl IntoIterator<Item = Uuid>)` und `async fn changed(&self, user: Uuid)` – kehrt zurück, sobald `wake` nach Beginn des Wartens für `user` gerufen wurde. Kein Aufwecken darf zwischen „nachsehen“ und „warten“ verloren gehen: der Handler meldet sich zum Warten an, **bevor** er `changes` liest.
  - `GET /api/v1/sync/changes?since=<n>&wait=<s>`: `wait` fehlt oder 0 → wie heute. Sonst (über 30 → 30): ist die Antwort leer (`items` leer), wartet der Handler bis zu `wait` Sekunden auf `changed(user)` und liest dann einmal neu; die Antwort hat dieselbe Form wie immer. Ein gesperrtes oder abgemeldetes Gerät bekommt wie heute sofort seine Ablehnung.
  - Geweckt wird nach jeder festgeschriebenen Transaktion von `POST /sync/items` für `touched` und nach `POST /files/<sha>/commit` für den Aufrufer.
  - `Timeouts::write_idle` und die übrigen Zeitgrenzen des Servers beenden eine wartende Anfrage nicht vor Ablauf von `wait`.

- [ ] **Step 1: Tests** (echter Testserver über HTTP wie die vorhandenen in `tests/http_sync.rs`):
  - `wait_answers_at_once_when_there_is_something`: Eintrag vorhanden, `wait=20` → Antwort in unter 1 s.
  - `wait_returns_when_a_message_arrives`: B fragt mit `wait=20` in einem Thread; nach 300 ms sendet A eine Nachricht → Bs Antwort kommt in unter 2 s und enthält sie.
  - `wait_ends_empty_after_the_time`: `wait=1`, nichts passiert → leere Antwort nach 1 bis 3 s, `next == since`.
  - `wait_is_not_woken_by_others`: C sendet an A, während B wartet (`wait=1`) → B leer.
  - `wait_is_clamped`: `wait=100000` wird angenommen (kein `400`); mit einer Nachricht nach 300 ms kommt die Antwort.
  - `own_push_wakes_own_other_device`: zweites Gerät von A wartet, A sendet → es bekommt den eigenen Eintrag.
- [ ] **Step 2:** Tests laufen lassen → schlagen fehl.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p zerogrid-server` grün (dreimal hintereinander, die Tests hängen an Zeiten); clippy, fmt.
- [ ] **Step 5: Commit** „Hold a request for changes open until something arrives“.

### Task 4: Speichern in `core-storage` (Schema 15)

**Files:**
- Modify: `crates/core-storage/src/migrations.rs`, `sync.rs` (`SyncKind`, `sync_changed`, `raise_sync_level`, Zähler), `scope.rs`, `lib.rs`; Stellen, die das Entfernen eines Kontos vom Gerät umsetzen (dort, wo `gear` je Besitzer gelöscht wird)
- Create: `crates/core-storage/src/messages.rs`, `crates/core-storage/src/message_sync.rs`
- Test: `crates/core-storage/tests/messages.rs`, Migrationstest in `migrations.rs` nach dem Muster der vorhandenen

**Interfaces – Produces:**
- Migration 15:
  - `contacts (owner BLOB NOT NULL, user_id BLOB NOT NULL, display TEXT NOT NULL, listed INTEGER NOT NULL, PRIMARY KEY (owner, user_id))`
  - `messages (owner BLOB NOT NULL, id BLOB NOT NULL, chat BLOB NOT NULL, sender BLOB NOT NULL, peer BLOB, sent_at INTEGER NOT NULL, server_at INTEGER, text TEXT NOT NULL, attachment_json TEXT, updated_at INTEGER NOT NULL, deleted_at INTEGER, rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0, problem TEXT, problem_rev INTEGER, PRIMARY KEY (owner, id))`, Index `(owner, chat, server_at)`
  - `chat_states (id BLOB PRIMARY KEY NOT NULL, owner BLOB NOT NULL, chat BLOB NOT NULL, read_until INTEGER NOT NULL, updated_at INTEGER NOT NULL, rev INTEGER NOT NULL DEFAULT 1, server_rev INTEGER NOT NULL DEFAULT 0, UNIQUE (owner, chat))`
  - alle `STRICT`. Nichts Vorhandenes ändert sich.
- `SyncKind::{Message, ChatState}`. Für beide gelten `sync_mark`, `set_synced`, `touch_synced`; bei `Message` immer mit dem Besitzer des Scopes im Schlüssel.
- `messages.rs` (alle unter `Scope`; ohne Konto `StorageError::NoOwner` beim Schreiben, leer beim Lesen):
  - `pub struct ContactRow { pub id: Uuid, pub display: String, pub listed: bool }`
  - `Storage::set_contacts(&mut self, listed: &[(Uuid, String)]) -> Result<bool, StorageError>`: schreibt die Liste des Servers; wer fehlt, bleibt mit `listed = false` und seinem Namen stehen. `true`, wenn sich etwas geändert hat.
  - `Storage::contacts(&self) -> Result<Vec<ContactRow>, StorageError>` nach `display`.
  - `pub struct MessageRow { pub id: Uuid, pub chat: Uuid, pub sender: Uuid, pub peer: Option<Uuid>, pub sent_at_ms: i64, pub server_at_ms: Option<i64>, pub text: String, pub problem: Option<String> }` (`problem` nur, wenn `problem_rev == rev`)
  - `Storage::add_message(&mut self, row: &NewMessage) -> Result<(), StorageError>` mit `pub struct NewMessage { pub id, pub chat, pub peer: Uuid, pub sent_at_ms: i64, pub text: String }` – Absender ist der Besitzer des Scopes, `rev = 1, server_rev = 0`.
  - `Storage::chat_messages(&self, chat: Uuid) -> Result<Vec<MessageRow>, StorageError>`: lebende, sortiert nach `server_at` (ohne: ans Ende), dann `sent_at`, dann `id`.
  - `pub struct ChatRow { pub chat: Uuid, pub peer: Uuid, pub last: MessageRow, pub unread: u32 }`; `Storage::chats(&self) -> Result<Vec<ChatRow>, StorageError>`: je Unterhaltung mit mindestens einer lebenden Nachricht; `peer` ist das andere Mitglied (aus `sender`/`peer` der Nachrichten); neueste zuerst; `unread` = lebende Nachrichten anderer mit `server_at > read_until` (ohne Lesestand: alle).
  - `Storage::unread_messages(&self) -> Result<u32, StorageError>` (Summe).
  - `Storage::mark_chat_read(&mut self, chat: Uuid, state_id: Uuid, now_ms: i64) -> Result<bool, StorageError>`: setzt `read_until` auf das größte `server_at` lebender Nachrichten der Unterhaltung, nur herauf; legt die Zeile bei Bedarf mit `id = state_id` an (`core-app` reicht `chat::chat_state_id(owner, chat)` herein; `core-storage` hängt nicht an `core-sync`); `rev + 1`, `updated_at = now_ms` nur bei Änderung; `true` bei Änderung.
  - `Storage::delete_message(&mut self, id: Uuid, now_ms: i64) -> Result<(), StorageError>`: `deleted_at`, `updated_at = now_ms`, `text = ''`, `rev + 1`. `Storage::clear_chat(&mut self, chat: Uuid, now_ms: i64) -> Result<u32, StorageError>`: dasselbe für alle lebenden.
  - `Storage::retry_message(&mut self, id: Uuid) -> Result<(), StorageError>`: `rev + 1` (damit verfällt `problem`).
- `message_sync.rs`:
  - `pub struct SyncMessage { pub id, pub chat, pub sender, pub peer: Option<Uuid>, pub sent_at_ms, pub server_at_ms: Option<i64>, pub text: String, pub attachment_json: Option<String>, pub updated_at_ms: i64, pub deleted: bool }`; `pub struct SyncChatState { pub id, pub chat, pub read_until_ms, pub updated_at_ms }`
  - `Storage::sync_message(id)`, `Storage::sync_chat_state(id)`; `Storage::put_server_message(&mut self, m: &SyncMessage, seen: Option<i64>) -> Result<PutSynced, StorageError>` und `put_server_chat_state(...)` mit den Regeln von `put_server_gear` (neu nur bei `seen == None`; vorhanden nur bei `rev == seen`; sonst `PutSynced::Changed`). Besonderheiten: `put_server_message` schreibt unter `(Besitzer des Scopes, id)` und prüft **keinen** fremden Besitzer (dieselbe Kennung bei einem anderen Konto ist der Normalfall); ein lokal gelöschter Eintrag wird durch einen lebenden Stand des Servers nicht wiederbelebt (`Done`, nichts geschrieben außer `server_rev`). `put_server_chat_state` senkt `read_until` nie.
  - `Storage::set_message_problem(&mut self, id: Uuid, rev: i64, reason: &str)`.
  - `sync_changed` hängt an: `messages` mit `rev > server_rev` und ohne Problem am aktuellen `rev` (gelöschte nur mit `server_rev > 0`; eine gelöschte, nie gesendete gilt sofort als abgeglichen), nach `sent_at, id`; dann `chat_states`. `SyncBacklog`/`Unsynced` zählen wartende lebende Nachrichten in einem neuen Feld `messages: u64`.
  - Entfernen eines Kontos vom Gerät löscht dessen `contacts`, `messages`, `chat_states`.
  - `raise_sync_level` auf 5: nichts aufzuräumen, nur die Stufe (der Zeiger wird wie bei jeder Stufe zurückgesetzt).

- [ ] **Step 1: Tests** (`tests/messages.rs`, echte SQLite-Datei, zwei Scopes A und B in **einer** Datenbank):
  - `the_same_message_lives_once_per_account`: `add_message` unter A, `put_server_message` derselben Kennung unter B → beide Zeilen da; `chat_messages` je Scope eine; A löscht → B unverändert.
  - `order_follows_the_server_time`: drei Nachrichten mit `server_at` 30, 10, ohne → Reihenfolge 10, 30, ohne; `sent_at` spielt nur bei Gleichstand mit.
  - `unread_counts_others_after_the_mark`: zwei fremde (`server_at` 10, 20), eine eigene → `unread == 2`; `mark_chat_read` → 0, `read_until == 20`, `true`; noch einmal → `false`, `rev` unverändert; fremde mit `server_at` 15 kommt danach an (`sent_at` früh) → `unread == 0` – und mit `server_at` 25 → 1.
  - `a_server_state_never_lowers_the_mark`: `put_server_chat_state` mit kleinerem `read_until` → Wert bleibt.
  - `server_time_arrives_for_an_own_message`: `add_message`, `set_synced`, dann `put_server_message` mit `server_at` bei `seen == rev` → gesetzt, kein neues „geändert“.
  - `deleted_stays_deleted`: lokal gelöscht, Server bringt lebenden Stand → bleibt gelöscht, nicht in `sync_changed` in Schleife.
  - `changed_lists_messages_and_states`: neue Nachricht und neuer Lesestand → beide in `sync_changed`, Nachricht zuerst; mit `set_message_problem(id, rev, …)` nicht mehr, nach `retry_message` wieder; `Unsynced.messages` zählt mit.
  - `a_deleted_unsent_message_is_never_sent`.
  - `contacts_keep_those_who_left`: Liste [B, C], dann [B] → C bleibt mit `listed == false`.
  - `without_an_account_there_is_nothing`: `Unowned` → Lesen leer, `add_message` `NoOwner`.
  - `removing_an_account_removes_its_messages_only`.
  - Migration: `migration_15_adds_the_three_tables`, vorhandene Daten unverändert.
- [ ] **Step 2:** `cargo test -p core-storage` → schlägt fehl.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-storage` grün; `cargo check --workspace --all-targets` (erschöpfende `match` über `SyncKind` in `core-app` und `sky-sync` mit dem kleinsten Mittel bedienen: die Arten werden dort noch nicht gesendet oder angenommen); clippy, fmt.
- [ ] **Step 5: Commit** „Store contacts, messages and read marks per account“.

### Task 5: Fassade und Abgleich in `core-app`, Stufe 5

**Files:**
- Create: `crates/core-app/src/messages.rs`, `crates/core-app/src/sync/message.rs`
- Modify: `crates/core-app/src/sync/mod.rs` (`SYNC_LEVEL = 5`, Kommentar „5 also messages“), `sync/store.rs`, `sync/entry.rs`, `sync/runner.rs`, `app.rs` (`Listener`), `lib.rs`, `error.rs`; `crates/core-sync/src/sync_client.rs`
- Test: `crates/core-app/tests/sync_messages.rs` (neu), `tests/common/sync.rs` (falls ein zweites **Konto** am Testserver fehlt: `World::second_account()` o. ä. ergänzen)

**Interfaces:**
- Consumes: Aufgaben 1, 2, 4.
- Produces:
  - `SyncClient::contacts(&self) -> Result<Vec<Contact>, SyncError>`.
  - `sync/message.rs`: `draft_message`, `draft_chat_state` (`Item.updated_at_ms` einer lebenden Nachricht ist `sent_at_ms`; `data` ohne `server_at_ms`; gelöscht: `data` ist `Null`), `take_message`, `take_chat_state` (Signaturen wie in `sync/pack.rs`). Annehmen prüft: Format ≤ bekannt, `data` liest, `chat_state`: `id == chat_state_id(user, chat)`; sonst `not_taken`.
  - `AppStore::kind_of` kennt die Arten in Base und Trail. `Store::rejected` für `message` schreibt `set_message_problem` statt `sync_problems`. `Store::changed` lässt Nachrichten aus, solange der Server der Runde nicht `messages: true` gemeldet hat (einmal je Programmlauf und Konto über `SyncClient::status` erfragen; bei `false` bei jeder Runde neu).
  - Kontakte: Eine Runde holt `contacts` vor dem Abgleich, wenn die letzte erfolgreiche Abfrage dieses Kontos über 10 Minuten her ist, das Konto noch keine hat, oder die vorige Runde eine Nachricht eines unbekannten Absenders übernahm. Ein Fehler dabei bricht die Runde nicht ab.
  - `Listener::on_sync_messages(&self, _chats: &[Uuid]) {}`: einmal nach einer Runde, die Nachrichten oder Lesestände übernommen oder Kontakte geändert hat (bei nur geänderten Kontakten leere Liste), ohne gehaltene Sperre, wie `on_sync_routes`.
  - Fassade (`messages.rs`, `impl App`; Typen `Serialize` für Tauri):
    - `pub struct Contact { pub id: Uuid, pub name: String, pub listed: bool }`; `App::contacts(&self) -> Result<Vec<Contact>, AppError>`
    - `pub struct ChatSummary { pub peer: Uuid, pub name: String, pub last_text: String, pub last_at_ms: i64, pub last_from_me: bool, pub unread: u32 }`; `App::chats(&self) -> Result<Vec<ChatSummary>, AppError>` – `name` aus den Kontakten, unbekannt → leerer Text (die Seite zeigt dann „Unbekannt“)
    - `pub enum MessageState { Sent, Pending, Failed { reason: String } }` (`Sent`: `server_at_ms` da oder fremd; `Failed`: Problem am aktuellen Stand); `pub struct MessageView { pub id: Uuid, pub from_me: bool, pub text: String, pub sent_at_ms: i64, pub state: MessageState }`; `App::chat_messages(&self, peer: Uuid) -> Result<Vec<MessageView>, AppError>`
    - `App::send_message(&self, peer: Uuid, text: &str) -> Result<Uuid, AppError>`: `text.trim()`, `chat::text_ok`, `peer` ist ein Kontakt mit `listed` → sonst neue Fehler `AppError::MessageText` / `AppError::NoSuchContact`; danach `changed_locally()`.
    - `App::mark_chat_read(&self, peer: Uuid)`, `App::delete_message(&self, id: Uuid)`, `App::clear_chat(&self, peer: Uuid)`, `App::retry_message(&self, id: Uuid)` (je `Result<(), AppError>`, je `changed_locally()` bei Änderung), `App::unread_messages(&self) -> Result<u32, AppError>`.
  - Die Rückfrage-Zahlen beim Entfernen eines Kontos (`Unsynced`) tragen `messages`.

- [ ] **Step 1: Tests schreiben** (`tests/sync_messages.rs`; zwei Konten A und B am selben Testserver, je ein Gerät, dazu ein zweites Gerät von B; Runden von Hand wie in `sync_pack.rs`):
  - `a_message_arrives`: Kontakte nach der ersten Runde auf beiden (je der andere); A `send_message` → Zustand `Pending`; Runde A, Runde B → B sieht sie (`from_me == false`, `unread == 1`); nach einer weiteren Runde A ist sie bei A `Sent`.
  - `read_marks_travel_between_own_devices`: B liest auf Gerät 1 → nach Runden zeigt Gerät 2 `unread == 0`; A erfährt davon nichts (kein `chat_state` bei A).
  - `written_offline_arrives_unread_at_the_end`: A schreibt M1 (keine Runde). B und A tauschen M2/M3 und B liest alles. Dann Runde A, Runde B → M1 steht bei B als letzte und `unread == 1`.
  - `a_lost_answer_does_not_double`: A sendet; der Test legt den Eintrag vorher von Hand über `world.client().push` auf den Server (wie eine angenommene Sendung, deren Antwort verloren ging) → nach den Runden hat B genau eine Nachricht, A `Sent`, `sync_backlog().problems == 0`, eine weitere Runde sendet nichts.
  - `both_write_first`: A und B senden ohne Runde → nach je zwei Runden beide Nachrichten bei beiden, in derselben Reihenfolge, ein Gespräch.
  - `delete_is_local_to_the_account`: B löscht eine empfangene, A `clear_chat` → je nur beim Handelnden weg, auch nach weiteren Runden; Bs zweites Gerät folgt B.
  - `a_refused_message_can_be_retried_or_deleted`: Server sperrt B (`set_disabled`), A sendet → nach der Runde `Failed { reason: "no_recipient" }`, keine Schleife (zweite Runde sendet nichts); B entsperrt, `retry_message` → kommt an. Zweiter Fall: `delete_message` einer `Failed` → verschwindet, nichts wird gesendet.
  - `sending_checks_text_and_contact`: leer/4001 → `MessageText`; unbekannter oder nicht mehr gelisteter `peer` → `NoSuchContact`; nichts gespeichert.
  - `nothing_is_sent_to_a_server_without_messages`: wenn sich der Testserver nicht ohne `messages` starten lässt, den Zweig als Unit-Test an der Stelle prüfen, die `Status` auswertet → Nachricht bleibt `Pending`, kein `POST` mit ihr.
  - `two_accounts_on_one_device`: A und B im selben Datenordner (wie `accounts_stay_apart` in `sync_pack.rs`) schreiben sich → jede Seite sieht beide Nachrichten und nur ihren eigenen Lesestand.
  - `the_listener_hears_of_messages`: `on_sync_messages` mit der Unterhaltung nach einer Runde mit Übernahme, nicht nach einer ohne.
  - `sky_skips_messages`: ein Lager wie Sky es baut (ohne die Arten in `kind_of`) überspringt beide Arten, Zeiger rückt vor.
  - `what_existed_before_level_five`: Gerät auf Stufe 4 mit Touren → erste Runde auf Stufe 5 holt Nachrichten, die schon am Server liegen.
- [ ] **Step 2:** `cargo test -p core-app --test sync_messages` → schlägt fehl.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-sync -p core-app -p sky-sync` grün (bestehende Abgleich-Tests unverändert); `cargo check -p core-ffi`; clippy, fmt.
- [ ] **Step 5: Commit** „Send, receive and read messages through the synchronisation“.

### Task 6: Der Wächter – Neues nach etwa einer Sekunde

**Files:**
- Create: `crates/core-app/src/sync/watch.rs`
- Modify: `crates/core-app/src/sync/runner.rs`, `sync/mod.rs`; `crates/core-sync/src/sync_client.rs`
- Test: `crates/core-app/tests/sync_watch.rs` (neu), Unit-Tests in `watch.rs`

**Interfaces:**
- Consumes: Aufgabe 3 (`wait`), `Runner::{ask_now, resume, pause, scope_changed, close}`, `SyncTiming`.
- Produces:
  - `SyncClient::wait_changes(&self, since: i64, wait_secs: u32) -> Result<bool, SyncError>`: `GET /sync/changes?since=&wait=&limit=1`, Zeitgrenze der Anfrage `wait_secs + 10` s; `true`, wenn die Antwort Einträge hat.
  - `SyncTiming` bekommt `pub watch_wait: Duration` (Vorgabe 25 s; 0 schaltet den Wächter ab). Die Testhelfer in `crates/core-app/tests/common` und jede andere Stelle in Tests, die eine `App` mit Konto baut, setzen `watch_wait` auf 0; nur `tests/sync_watch.rs` schaltet ihn ein.
  - Ein Wächter-Thread je `App`, der nur ein `Weak<Shared>` hält. Er wartet nur, wenn ein Konto mit Server offen ist, die App im Vordergrund ist (Base: immer) und nicht geschlossen wird. Ablauf: Zeiger des Kontos lesen → `wait_changes` → bei `true`: `ask_now()` und warten, bis diese Runde zu Ende ist (oder 10 s), dann von vorn; bei `false`: von vorn.
  - Schutz gegen Durchdrehen: Kommt eine leere Antwort nach weniger als einem Fünftel von `watch_wait` zurück (Server kennt `wait` nicht), wartet der Wächter für dieses Konto nicht mehr, bis das Konto neu geöffnet oder die App neu gestartet wird. Nach einem Fehler: Pause 5 s, 10 s, 20 s … höchstens 5 min; ein Erfolg setzt zurück.
  - Kontowechsel, Abmelden, `pause`, `close`: das Ergebnis einer noch offenen Anfrage wird verworfen (Vergleich mit dem Konto und einem Zähler beim Zurückkommen). `close` wartet nicht auf den Wächter.

- [ ] **Step 1: Tests:**
  - `a_message_arrives_within_seconds` (`tests/sync_watch.rs`): A und B mit laufendem Runner und `watch_wait = 5 s`, regelmäßige Runde auf 10 min gestellt; A sendet → B hat die Nachricht in unter 5 s (Abfrage in Schleife), ohne `sync_now`.
  - `the_watcher_gives_up_on_a_server_without_wait` (Unit, mit einem Schein-Client oder kleinem HTTP-Schein-Server, der sofort leer antwortet): nach der ersten Antwort keine weitere Anfrage innerhalb von 2 s.
  - `errors_back_off`: Server nicht erreichbar → höchstens 2 Anfragen in den ersten 8 s.
  - `closing_does_not_wait_for_the_watcher`: `sync_shutdown` kehrt in unter 6 s zurück, während eine Anfrage mit `wait` offen ist.
  - `a_switched_account_is_not_synced_by_an_old_wait`: Konto wechseln während offener Anfrage, dann Nachricht für das alte Konto → keine Runde für das alte Konto (Protokoll der Anfragen des Testservers, `requests_since`).
  - `paused_means_no_requests`: nach `sync_pause` und Ablauf der offenen Anfrage keine neue.
- [ ] **Step 2:** Tests laufen lassen → schlagen fehl.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-app` grün (dreimal, wegen der Zeiten; `sync_runner` darf nicht flackern); clippy, fmt.
- [ ] **Step 5: Commit** „Watch the server for changes so that messages arrive at once“.

### Task 7: Tauri-Befehle, Ereignis und reine UI-Logik

**Files:**
- Create: `apps/base/src-tauri/src/messages.rs`, `apps/base/ui/src/messages-logic.ts`, `apps/base/ui/tests/messages-logic.test.mjs`
- Modify: `apps/base/src-tauri/src/main.rs` (Befehle anmelden), `events.rs`, `sync.rs` (Ereignis `sync-messages` mit `{ chats: string[] }`), `error.rs` (Codes `message_text`, `no_such_contact`), `apps/base/ui/src/api.ts`

**Interfaces:**
- Consumes: Fassade aus Aufgabe 5.
- Produces:
  - Befehle (Muster `pack.rs`, `blocking`/`blocking_job`): `message_contacts`, `message_chats`, `message_list(peer)`, `message_send(peer, text) -> Uuid`, `message_mark_read(peer)`, `message_delete(id)`, `message_clear(peer)`, `message_retry(id)`, `message_unread() -> u32`; in `api.ts` typisiert (`Contact`, `ChatSummary`, `MessageView`, `MessageState`).
  - `messages-logic.ts` (ohne DOM):
    - `dayLabel(ms: number, now: number): string` → „Heute“, „Gestern“, sonst Datum im Format der vorhandenen `format.ts`.
    - `groupByDay(messages: MessageView[], now: number): { label: string; messages: MessageView[] }[]` (Reihenfolge der Eingabe bleibt).
    - `preview(chat: ChatSummary): string` → erste Zeile von `last_text`, auf 60 Zeichen gekürzt mit „…“, mit „Du: “ davor, wenn `last_from_me`.
    - `badge(unread: number): string` → `""` bei 0, die Zahl bis 99, darüber „99+“.
    - `canSend(text: string): boolean` (dieselbe Regel wie `chat::text_ok`, nach Unicode-Skalaren gezählt).
    - `pickable(contacts: Contact[], chats: ChatSummary[]): Contact[]` → gelistete Kontakte ohne bestehendes Gespräch, nach Name.

- [ ] **Step 1: Tests** (`messages-logic.test.mjs`, `node --test`): `dayLabel` über Mitternacht und Jahreswechsel; `groupByDay` mit drei Tagen; `preview` mit mehrzeiligem Text, genau 60 und 61 Zeichen, Emoji an der Schnittstelle (kein halbes Zeichen); `badge` 0, 1, 99, 100; `canSend` leer, nur Leerzeichen, 4000 × „😀“, 4001; `pickable` lässt Nicht-Gelistete und bestehende Gespräche aus.
- [ ] **Step 2:** `node --test apps/base/ui/tests/messages-logic.test.mjs` → schlägt fehl.
- [ ] **Step 3: Umsetzen** (Befehle, Ereignis, Logik).
- [ ] **Step 4:** Tests grün; `cargo check -p zerogrid-base` (Name des Pakets aus `apps/base/src-tauri/Cargo.toml`); `pnpm typecheck` in `apps/base/ui`.
- [ ] **Step 5: Commit** „Add Base's commands and page logic for messages“.

### Task 8: Bereich „Nachrichten“ in Base

**Files:**
- Create: `apps/base/ui/src/messages-view.ts`
- Modify: `apps/base/ui/src/shell.ts` (`ViewName`, `VIEWS`, `PARENTS`: `"messages"` nach `"gear"`), `icons.ts` und `design/icons.ts` (Symbol `messages`: Sprechblase im Strich der vorhandenen), `index.html` (Knopf `rail-messages`, `<div class="view" id="view-messages" hidden>`), `main.ts`, `i18n/de.ts`, `design/components.css`

**Interfaces:**
- Consumes: Aufgabe 7; `Shell` (Punkt/Zähler am Knopf, wie für die laufende Aufzeichnung), das Ereignis `sync-messages`, das Muster von `GearView` (`setActive`, Neu-Lesen nach Kontowechsel).
- Produces: `class MessagesView` mit `setActive(active: boolean)` und `refresh()`; Elemente mit festen Kennungen für den Selbsttest: `#rail-messages`, `#messages-empty`, `#messages-new`, `#messages-contacts` (Liste zur Auswahl, je `[data-contact="<id>"]`), `#messages-chats` (je `[data-chat="<peer>"]` mit `.badge`), `#messages-thread` (je `[data-message="<id>"]`, Klasse `mine`/`theirs`, Zustand in `data-state="sent|pending|failed"`), `#messages-input` (`textarea`), `#messages-send`, `#messages-clear`, am Eintrag `[data-action="delete"]`, `[data-action="retry"]`; Zähler am Knopf `#rail-messages .badge`.

**Verhalten:**
- Liste der Gespräche links (Name, `preview`, Zeit, `badge`), Gespräch rechts; ohne Auswahl rechts ein Hinweis. „Neue Nachricht“ zeigt `pickable`-Kontakte; die Wahl öffnet ein leeres Gespräch (es erscheint in der Liste erst mit der ersten Nachricht).
- Senden: Knopf oder Enter; Umschalt+Enter ist ein Zeilenumbruch. Der Knopf ist gesperrt, solange `canSend` falsch ist. Nach dem Senden ist das Feld leer und das Gespräch am Ende.
- Text wird nur über `textContent` gesetzt; Zeilenumbrüche bleiben (`white-space: pre-wrap`), lange Wörter umbrechen.
- Ein offenes, sichtbares Gespräch (Bereich aktiv **und** Fenster im Vordergrund) gilt als gelesen: `message_mark_read` beim Öffnen und bei jedem `sync-messages`, das es betrifft. Am Ende stehend bleibt die Ansicht am Ende; hat der Nutzer hochgescrollt, bleibt die Stelle.
- `sync-messages` liest Liste, offenes Gespräch und Zähler neu; getippter Text bleibt. Der Zähler am Knopf zeigt `message_unread`, auch wenn ein anderer Bereich offen ist.
- `pending`: dezente Uhr; `failed`: „Nicht gesendet“ mit „Erneut versuchen“ und „Löschen“; Grund `no_recipient` → Zusatz „Empfänger nicht erreichbar“.
- „Bei mir löschen“ am Eintrag und „Unterhaltung leeren“ fragen nach (vorhandener Dialog), der Text sagt, dass es nur hier gelöscht wird.
- Abgemeldet oder ohne Server: `#messages-empty` mit dem passenden Text, kein Fehler. Kontowechsel bei offenem Bereich: Auswahl und Entwurf werden verworfen, Liste des neuen Kontos.
- Ein Kontakt mit `listed == false`: Gespräch bleibt lesbar, Eingabe gesperrt mit Hinweis.
- Systembenachrichtigung, wenn eine fremde Nachricht ankommt und das Fenster nicht im Vordergrund ist: Titel = Name, Text = `preview`; über das Benachrichtigungs-Plugin von Tauri, falls es schon eingebunden ist, sonst einbinden (`tauri-plugin-notification`, Berechtigung in `capabilities`). Lehnt das System ab, passiert nichts.

**Texte** (`de.ts`): `nav.messages`/`title.messages` „Nachrichten“; `messages.new` „Neue Nachricht“; `messages.empty` „Noch keine Nachrichten. Wähle „Neue Nachricht“, um jemandem an deinem Server zu schreiben.“; `messages.noContacts` „An deinem Server ist noch kein weiteres Konto.“; `messages.signedOut` „Melde dich an einem Server an, um Nachrichten zu schreiben.“; `messages.pick` „Wähle links ein Gespräch.“; `messages.placeholder` „Nachricht …“; `messages.send` „Senden“; `messages.you` „Du: “; `messages.unknown` „Unbekannt“; `messages.failed` „Nicht gesendet“; `messages.failed.noRecipient` „Empfänger nicht erreichbar“; `messages.retry` „Erneut versuchen“; `messages.delete` „Bei mir löschen“; `messages.delete.confirm` „Diese Nachricht bei dir löschen? Beim anderen bleibt sie.“; `messages.clear` „Unterhaltung leeren“; `messages.clear.confirm` „Alle Nachrichten dieser Unterhaltung bei dir löschen? Beim anderen bleiben sie.“; `messages.gone` „Dieses Konto gibt es am Server nicht mehr.“; `messages.today` „Heute“; `messages.yesterday` „Gestern“. Weitere nach Bedarf im selben Namensraum.

- [ ] **Step 1: Mockup und Halt.** Eine statische Seite `design/mockups/messages.html` mit den Bausteinen und Farben des vorhandenen Designs (`apps/base/ui/src/design`): Liste mit zwei Gesprächen (eines ungelesen), ein Gespräch mit eigenen und fremden Nachrichten über zwei Tage, eine wartende und eine nicht gesendete, das Eingabefeld; hell und dunkel. Screenshot erzeugen. **Anhalten und dem Nutzer zeigen**; erst nach seinem Okay weiter. Änderungswünsche zuerst im Mockup.
- [ ] **Step 2:** `shell.ts`, Symbol, `index.html`, Texte – der Bereich öffnet sich leer; `pnpm typecheck` grün.
- [ ] **Step 3:** `MessagesView` umsetzen wie oben; `main.ts` verdrahtet Ereignis, Zähler, Kontowechsel.
- [ ] **Step 4:** `pnpm typecheck`, `pnpm build`, `node --test apps/base/ui/tests/*.test.mjs` grün.
- [ ] **Step 5: Commit** „Add the messages area to Base“.

### Task 9: Selbsttest, Dokumentation, Gesamtprüfung, Übergabe

**Files:**
- Create: `apps/base/ui/src/messages-selftest.ts`, `docs/superpowers/plans/2026-12-11-uebergabe-nachrichten-server.md`
- Modify: `apps/base/src-tauri/src/commands.rs` (`SELFTEST_MESSAGES_ENV = "OUTDOOR_SELFTEST_MESSAGES"`), `selftest.rs`, `main.rs`, `apps/base/ui/src/diagnostics.ts`, `README.md`, `PLAN.md`, `docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` (Abschnitt „Beim Bauen von Meilenstein 1 ergänzt“, nur wenn etwas anders entschieden wurde)

**Interfaces:**
- Consumes: alles Vorige; das Muster von `OUTDOOR_SELFTEST_SYNC` (lokaler Testserver, zweites Gerät `peer` aus Rust) und `OUTDOOR_SELFTEST_ACCOUNTS` (zwei Konten in einem Base).
- Produces: `OUTDOOR_SELFTEST_MESSAGES=1` startet Base mit frischem Datenordner gegen einen lokalen Testserver mit den Konten A (in Base) und B (`peer`), fährt die Schritte mit echten Maus- und Tastaturereignissen, schreibt den Bericht, beendet Base.

**Schritte des Selbsttests:**
1. `#rail-messages` öffnen → `#messages-empty`; „Neue Nachricht“ zeigt B.
2. B wählen, „Hallo“ tippen, Enter → Eintrag `mine`, erst `pending`, dann `sent`; `peer` hat die Nachricht.
3. Anderen Bereich öffnen; `peer` antwortet → Zähler „1“ am Knopf innerhalb von 5 s (Wächter); Bereich öffnen → Gespräch zeigt die Antwort, Zähler weg; `peer` (zweites Gerät von A, falls im Muster vorhanden) sieht den Lesestand – sonst im Bericht vermerken, dass Aufgabe 5 das abdeckt.
4. Umschalt+Enter ergibt einen Zeilenumbruch und sendet nicht; `<b>x</b>` erscheint als Text.
5. Leeres Feld → `#messages-send` gesperrt.
6. `peer` sendet bei offenem, hochgescrolltem Gespräch → Stelle bleibt.
7. Eigene Nachricht „Bei mir löschen“ → weg in Base, bei `peer` noch da.
8. Testserver sperrt B; senden → `failed` mit „Empfänger nicht erreichbar“; entsperren, „Erneut versuchen“ → `sent`.
9. „Unterhaltung leeren“ → Liste leer, bei `peer` alles noch da.
10. Zum Konto B in Base wechseln (zweites Konto im selben Base anmelden) → Bs Gespräche mit eigenen Zählern; zurück zu A → As Stand (Review Focus 4).

- [ ] **Step 1:** Selbsttest schreiben, laufen lassen, rot sehen, wo die Oberfläche noch nicht stimmt; Fehler in Aufgabe 8 beheben, nicht im Test umgehen.
- [ ] **Step 2: README** (Abschnitt Server: `GET /api/v1/users`, `wait`, `messages` im Status, Schema 3 mit Hinweis auf die Sicherung vor dem Ausrollen; Abschnitt Abgleich: Nachrichten und ihre Regeln in drei Sätzen; Zeile des Selbsttests) und **PLAN.md** (Stand Nachrichten: Meilenstein 1).
- [ ] **Step 3: Übergabe schreiben** (`…-uebergabe-nachrichten-server.md`) für den Nutzer: (a) Probieren ohne den echten Server – lokaler Testserver wie im README, zwei Konten anlegen, beide im selben Base anmelden, sich schreiben; (b) Ausrollen auf dem Surface nach `apps/server/deploy/` und README „Dauerbetrieb zu Hause mit VPN“: musl-Build, Dienst stoppen, `data` sichern (Schema wechselt auf 3), Binärdatei ersetzen, starten, `curl …/api/v1/status` zeigt `"messages": true`; (c) zweites Konto am echten Server anlegen (Befehlszeile), Checkliste zum Abhaken (Text hin und zurück, Zähler, Zustellung in Sekunden, Löschen nur bei sich, Base schließen und öffnen). Keine echten Adressen, Namen oder Schlüssel in die Datei.
- [ ] **Step 4: Gesamtprüfung**, Ergebnisse wie ausgegeben in den Bericht: `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `cargo check -p core-ffi`; `node --test apps/base/ui/tests/*.test.mjs`; `pnpm typecheck`, `pnpm build`; Selbsttests `OUTDOOR_SELFTEST_MESSAGES`, `OUTDOOR_SELFTEST_SYNC`, `OUTDOOR_SELFTEST_ACCOUNTS`, `OUTDOOR_SELFTEST_SHELL=1`.
- [ ] **Step 5: Commit** „Self-test and document messages in Base“. Danach anhalten und dem Nutzer zeigen.

## Festlegungen von Claude zum Gegenlesen

Über die Spec hinaus beim Planen entschieden:

1. Meilenstein 1 kennt nur Text: Der Server lehnt Nachrichten mit Anhang oder Datei noch ab; Meilenstein 3 hebt das auf (Server wird dann noch einmal ausgerollt).
2. Der Lesestand hat eine eigene Kennung je Konto und Unterhaltung (abgeleitet), nicht die Kennung der Unterhaltung – sonst stießen zwei Konten im selben Base zusammen.
3. „Unterhaltung leeren“ und „Bei mir löschen“ sind schon in Meilenstein 1 in Base.
4. Ein Kontakt, den es am Server nicht mehr gibt, bleibt mit Namen stehen; das Gespräch bleibt lesbar, schreiben geht nicht mehr.
5. Base sendet Nachrichten nur an einen Server, der sie laut Status versteht; bis der echte Server ausgerollt ist, bleiben sie „wartend“.
6. Der Wächter (offene Anfrage mit `wait`, 25 s) läuft in Base immer, in Trail später nur im Vordergrund; kennt ein Server `wait` nicht, bleibt es bei der Runde alle 60 s.
7. Enter sendet, Umschalt+Enter macht einen Zeilenumbruch.
8. Es gibt in Meilenstein 1 kein Nachladen in Seiten: ein Gespräch zeigt alle seine Nachrichten.
9. Die Kontaktliste wird höchstens alle 10 Minuten neu geholt (und sofort, wenn jemand Unbekanntes schreibt).
