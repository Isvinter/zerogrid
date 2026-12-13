# Nachrichten, Meilenstein 3a: Anhänge – Server, Kern und Base – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Base lassen sich Bilder, Kartenpunkte, Routen und Touren (mit oder ohne Fotos und Notizen) an ein anderes Konto senden; der Empfänger sieht sie als Vorschau, auf der Karte und übernimmt Tour oder Route als eigene Kopie.

**Architecture:** Eine Nachricht mit Anhang ist `message` im Format 2; Fotos und Notizen einer geteilten Tour sind eigene Einträge `message_part` mit der Nachricht als `parent`. Der Server merkt sich in `deliveries`, welche Datei er welchem Empfänger noch schuldet, und stellt sie per hartem Link bereit, sobald der Absender sie vollständig hat. Auf dem Gerät liegen Dateien von Nachrichten als unveränderliche Schnappschüsse in einem eigenen Ordner je Konto, mit einer eigenen Tabelle neben `sync_files`. Übernehmen legt Track bzw. Route unter **abgeleiteten** Kennungen an; darum ergänzt ein zweites Übernehmen, statt zu verdoppeln, auch von einem anderen eigenen Gerät aus.

**Tech Stack:** Rust (axum, rusqlite, serde, uuid v5), Tauri 2, TypeScript, MapLibre; `ffmpeg`/`ffprobe` wie bisher für Bilder in Base.

**Spec:** `docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` (Abschnitte „Neue Eintragsarten“, „Was der Server mit diesen Arten tut“, „In den Apps“, „Übernehmen“, „Oberfläche“, „Was auf keinen Fall passieren darf“, „Beim Bauen von Meilenstein 1 ergänzt“ Punkt 13). Regeln des Abgleichs: `2026-12-04-konten-touren-abgleich-design.md`. Vorbilder im Code: `apps/server/src/chats.rs`, `crates/core-app/src/sync/{message,route,files}.rs`, `crates/core-app/tests/sync_messages.rs`, `apps/base/ui/src/messages-view.ts`.

## Umfang

Meilenstein 3 der Spec wird geteilt, wie schon 1 und 2: **3a** (dieser Plan) baut Server, Kern und Base; **3b** bringt die Anhänge nach Trail und bekommt danach einen eigenen Plan. 3a ist für sich benutzbar: Zwei Konten in Base können sich alles schicken.

## Global Constraints

- Branch `feature/messages-attachments` (von `main`). Nach dem Meilenstein anhalten und dem Nutzer zeigen; nicht pushen ohne Nachfrage. Ein weiterer Halt liegt in Aufgabe 7 (Mockup).
- Nicht Teil: Oberfläche in Trail, Live-Standort (`live` lehnt der Server als `invalid` ab), Weckruf, Gruppen, Flüge, Packlisten. Sky ändert sich nicht.
- Feste Werte: `KIND_MESSAGE_PART = "message_part"`, `MESSAGE_PART_FORMAT = 1`, `MESSAGE_FORMAT = 2`, `MESSAGE_TEXT_FORMAT = 1`, `SYNC_LEVEL = 6`, Schema `core-storage` 16, Schema des Servers 4, Bild höchstens 2048 px an der langen Kante (JPEG), Text höchstens 4000 Zeichen.
- Eine Nachricht **ohne** Anhang geht weiter im Format 1 hinaus; nur so lesen ältere Apps sie.
- Anhänge gehen nur an einen Server, der in `/api/v1/status` `attachments: true` meldet; sonst bleibt die Nachricht wartend. Text an einen Server mit nur `messages` geht weiter.
- Angenommene Nachrichten und Teile sind unveränderlich. Löschen gilt nur für die eigene Kopie, wird nie verteilt, und nimmt dem Empfänger nichts weg, auch keine Datei, die noch hochzuladen ist.
- Der Server gibt eine Datei nur einem Konto, dem **der Besitzer der Datei** sie in einer angenommenen Nachricht geschickt hat. Einen SHA-Wert zu nennen gibt niemandem Zugriff auf eine fremde Datei.
- Je Konto: Zwei Konten im selben Base halten dieselbe Nachricht. Alles zu Nachrichten schlüsselt nach `(owner, id)`; `sync_files` und `sync_problems` werden dafür nie benutzt.
- Übernehmen und Löschen beim Empfänger ändern nichts am Original des Absenders, und umgekehrt.
- Eine übernommene Tour zählt nicht in Statistik und Rekorden, bis der Nutzer es einschaltet.
- Für alle anderen Arten verhält sich der Server wie heute; bestehende Tests bleiben unverändert grün.
- Lints: kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` grün.
- Code und Kommentare Englisch; UI-Texte Deutsch, nur in `apps/base/ui/src/i18n/de.ts`. Es heißt „Senden an …“ und „Nachrichten“, nie „Teilen“ oder „Chat“. Namen und Texte aus Nachrichten werden nur als Text gesetzt, nie als Markup.
- Der echte Server wird nicht angefasst. Die unversionierte Datei `zerogrid-server` im Wurzelverzeichnis: nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen. Temporäre Worktrees brauchen ein eigenes `CARGO_TARGET_DIR`.
- Commit-Nachrichten Englisch, am Ende die `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Der Absender löscht die Nachricht bei sich, bevor Bild oder Tourfotos oben sind → alles kommt trotzdem beim Empfänger an (Aufgabe 2, 4).
2. „Übernehmen“, solange erst ein Teil der Fotos da ist, später noch einmal → die fehlenden kommen dazu, nichts doppelt, Umbenanntes bleibt, vom Empfänger gelöschte Fotos bleiben weg (Aufgabe 5).
3. Dieselbe Datei auf mehreren Wegen: das Foto liegt schon in der eigenen Tour, wird zweimal geschickt, oder eine von zwei Nachrichten mit ihr wird gelöscht → keine Datei verschwindet, solange etwas sie nennt (Aufgabe 2, 3, 4).
4. Ein Bild im Hochformat vom Telefon (EXIF-Drehung), HEIC, PNG mit Transparenz, eine Textdatei mit Endung `.jpg` → richtig gedreht, lesbar, bzw. klare Fehlermeldung und nichts gesendet (Aufgabe 6).
5. Eine Tour ohne Namen, ohne Fotos, mit über 100 Fotos, oder mit Fotos, deren Datei noch nicht auf diesem Gerät ist → wird gesendet; was nicht mitkonnte, sagt Base (Aufgabe 4, 7).

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-sync/src/{items,content,chat,wire}.rs` | Arten, Anhänge, abgeleitete Kennungen, `Status.attachments` |
| `apps/server/src/` `db.rs`, `chats.rs`, neu `deliveries.rs`, `items.rs`, `files.rs`, `http_sync.rs`, `http.rs` | Schema 4, Prüfen, Teile, geschuldete Dateien |
| `crates/core-storage/src/` `migrations.rs`, `messages.rs`, `message_sync.rs`, neu `message_files.rs`, `storage.rs`, `sync.rs`, `route_sync.rs` | Schema 16, Teile, Dateien, Herkunft |
| `crates/core-app/src/` `messages.rs`, neu `attachments.rs` (Senden, Ansicht), neu `takeover.rs`, `statistics.rs`, `sync/message.rs`, neu `sync/message_files.rs`, `sync/{store,entry,route,mod,remove}.rs` | Fassade und Abgleich |
| `apps/base/src-tauri/src/` `messages.rs`, neu `pictures.rs`, `media.rs`, `main.rs`, `error.rs`, `selftest.rs` | Befehle, Bilder vorbereiten, `media://` |
| `apps/base/ui/src/` `messages-view.ts`, `messages-logic.ts`, neu `message-attachment.ts`, neu `message-preview.ts`, neu `send-to.ts`, `map.ts`, `main.ts`, `tours.ts`, `route.ts`, `search.ts`, `photos.ts`, `settings.ts`, `api.ts`, `i18n/de.ts` | Oberfläche |

---

### Task 1: Datenformen in `core-sync`

**Files:**
- Modify: `crates/core-sync/src/items.rs`, `content.rs`, `chat.rs`, `wire.rs`; Aufrufer von `MESSAGE_FORMAT` in `apps/server/src/chats.rs` und `crates/core-app/src/sync/message.rs` (vorerst `MESSAGE_TEXT_FORMAT`)

**Interfaces – Produces:**
- `items::KIND_MESSAGE_PART`; `content::{MESSAGE_TEXT_FORMAT = 1, MESSAGE_FORMAT = 2, MESSAGE_PART_FORMAT = 1}`.
- `content::Attachment` (serde `tag = "type"`, `snake_case`):
  - `Image { width: u32, height: u32, ext: String }` – Maße nach der Drehung, `ext` klein ohne Punkt
  - `Point { lat: f64, lon: f64, name: String, address: Option<String> }`
  - `Route { name: String, profile: String, distance_m: f64, ascent_m: Option<f64> }`
  - `Tour { name: Option<String>, activity: Activity, started_at_ms: Option<i64>, ended_at_ms: Option<i64>, stats: Option<TrackStats>, sections: Vec<SectionData>, values: Option<TrackValues>, parts: u32 }` (`values` mit `lenient` wie in `TrackData`)
  - `fn kind(&self) -> &'static str`; `fn role(&self) -> Option<&'static str>`: Image → `ROLE_FILE`, Route → `ROLE_PLAN`, Tour → `ROLE_POINTS`, Point → `None`.
  - `fn valid(&self) -> bool`: endliche Zahlen; `|lat| <= 90`, `|lon| <= 180`; Breite und Höhe > 0; `ext` 1 bis 8 aus `a-z0-9`; Namen höchstens 200, Adresse höchstens 300 Zeichen; `activity != Flight`.
- `MessageData.attachment` bleibt `Option<serde_json::Value>` (unbekannte Typen bleiben lesbar); dazu `MessageData::known_attachment(&self) -> Option<Attachment>`.
- `TrackData` bekommt `#[serde(default, skip_serializing_if = "Option::is_none")] taken: Option<TakenData>` mit `TakenData { from: String, counts: bool }`; `RouteData` ebenso `taken_from: Option<String>`.
- `chat::message_text_ok(text: &str, has_attachment: bool) -> bool`: wie `text_ok`, mit Anhang auch leer.
- `chat::taken_id(user: Uuid, message: Uuid, source: Uuid, attempt: u32) -> Uuid` = UUIDv5 über `b"taken"` ‖ user ‖ message ‖ source ‖ attempt (big endian).
- `wire::Status` bekommt `#[serde(default)] pub attachments: bool`.

- [ ] **Step 1: Tests:** `attachments_round_trip` (jeder Typ; `{"type":"point",…}` wörtlich); `an_unknown_attachment_stays_readable` (`type: "live"` → `MessageData` liest, `known_attachment() == None`, der JSON-Wert bleibt gleich); `what_is_not_valid` (lat 91, NaN, Breite 0, `ext` „../x“, Name mit 201 Zeichen, `Flight`); `text_may_be_empty_only_with_an_attachment`; `taken_ids_are_stable` (fester Wert als Konstante; jeder der vier Eingänge ändert ihn); `old_tracks_and_routes_read_without_origin`, und ohne Herkunft fehlt das Feld im JSON; `an_old_status_has_no_attachments`.
- [ ] **Step 2:** `cargo test -p core-sync` → schlägt fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-sync`, `cargo check --workspace --all-targets`, clippy, fmt grün.
- [ ] **Step 5: Commit** „Add the wire forms of attachments“.

### Task 2: Server – Anhänge prüfen, Teile verteilen, Dateien zustellen

**Files:**
- Create: `apps/server/src/deliveries.rs`, `apps/server/tests/attachments.rs`
- Modify: `apps/server/src/db.rs`, `chats.rs`, `items.rs`, `files.rs`, `http_sync.rs`, `http.rs`, `lib.rs`; in `apps/server/tests/messages.rs` nur die Fälle, die Anhang und Datei pauschal verboten

**Interfaces:**
- Consumes: Aufgabe 1; `chats::push_message`, `items::{envelope, store, next_seq, later_wins, update_need}`, `Files::commit`.
- Produces:
  - Migration 4 (beide `STRICT`): `chat_messages (id BLOB PRIMARY KEY, chat_id BLOB NOT NULL REFERENCES chats(id), sender BLOB NOT NULL REFERENCES users(id))` – nur Nachrichten mit Anhang `tour`, damit Teile auch nach der Löschung durch den Absender ihr Gespräch finden; `deliveries (sender BLOB NOT NULL REFERENCES users(id), sha256 TEXT NOT NULL, recipient BLOB NOT NULL REFERENCES users(id), PRIMARY KEY (sender, sha256, recipient))`.
  - `push_message`: Format 1 wie heute (kein Anhang, keine Datei). Format 2 verlangt einen bekannten, `valid()` Anhang, `message_text_ok(text, true)` und genau die Datei der Rolle `role()` (bei `point` keine); sonst `invalid`. `Accepted` nennt die Dateien des Aufrufers mit `present`.
  - `push_message_part(conn, user, item, now_ms)` für `KIND_MESSAGE_PART`: Umschlag; `format == 1`; nicht gelöscht; `data` liest als `MediaData` mit `kind` `photo`, `voice` oder `text`; höchstens eine Datei, Rolle `file`; `parent` steht in `chat_messages` mit `sender == user`, sonst `unknown_parent`. Wiederholung mit gleichem Inhalt → `Accepted` ohne neue Verteilung, anderer Inhalt → `Stale`. Empfänger: nicht gesperrte Mitglieder, deren Kopie der Nachricht nicht gelöscht ist. Haben alle sie gelöscht → `Accepted`, nur beim Absender gespeichert; sind alle gesperrt → `no_recipient`. Kennung beim Empfänger vergeben → `invalid`.
  - Beide schreiben je Datei und Empfänger eine Zeile in `deliveries`, wenn der Empfänger die Datei noch nicht hat.
  - `Files::deliver(&self, sender: Uuid, now_ms: i64) -> Result<BTreeSet<Uuid>, FilesError>` (in `deliveries.rs`): für jede geschuldete Datei, die der Absender vollständig hat: harter Link in den Ordner des Empfängers (Kopie, wenn Linken nicht geht), Zeile in `files`, `update_need`, neue Nummern für die Einträge des Empfängers, die sie nennen, dann die Zeile in `deliveries` löschen. Nennt kein lebender Eintrag des Empfängers sie mehr, nur die Zeile löschen. Zurück kommen die Konten mit neuen Nummern. Wiederholbar nach einem Absturz an jeder Stelle.
  - Gerufen nach `POST /sync/items` und nach `commit` für den Aufrufer (die zurückgegebenen Konten werden mitgeweckt) und in `http.rs` neben dem regelmäßigen `files.cleanup` für alle Absender mit offenen Zeilen.
  - `/api/v1/status` meldet `"attachments": true`, wo es `messages` meldet.

- [ ] **Step 1: Tests** (`tests/attachments.rs`):
  - `each_kind_reaches_the_recipient`: je Typ ein gültiger Eintrag → bei B dasselbe Format, derselbe Anhang, dieselben Dateien; `server_at_ms` gesetzt.
  - `what_is_refused`: Format 1 mit Anhang; Format 2 ohne; `live`; Bild ohne Datei; Punkt mit Datei; Route mit Rolle `points`; zwei Dateien; Breite 0; 4001 Zeichen → je `invalid`, in keiner Tabelle eine Zeile.
  - `a_file_reaches_the_recipient_after_the_commit`: vor dem Abschluss bei B `present == false` und `GET /files/<sha>` → `404`; danach `present == true`, neue Nummer, gleicher Inhalt, und eine offene Anfrage von B mit `wait=20` kehrt in unter 2 s zurück.
  - `a_file_the_sender_has_already_arrives_at_once` (kein Hochladen; beide Pfade haben denselben Inode).
  - `naming_a_file_gives_no_access`: C hat eine Datei, A nennt deren SHA in einer Nachricht an B → weder A noch B bekommen sie.
  - `deleting_before_the_upload_takes_nothing_away`: A sendet Bild, löscht die Nachricht, lädt dann hoch → B bekommt die Datei; bei A ist `unneeded_since` gesetzt.
  - `parts_follow_their_message`: Teil bei B mit `parent`; Teil nach der Löschung durch A → kommt an; nach der Löschung durch B → nicht bei B; Teil zur Nachricht eines anderen oder zu einem Bild → `unknown_parent`; B gesperrt → `no_recipient`.
  - `a_repeated_part_distributes_once`.
  - `cleanup_is_per_account`: B löscht die Nachricht, 31 Tage später `cleanup` → bei B weg, bei A lesbar; nennt eine zweite Nachricht bei B dieselbe Datei, bleibt sie.
  - `an_interrupted_delivery_is_finished_later`: Zeile in `deliveries` von Hand, Datei beim Absender da → `deliver` stellt zu, ein zweiter Lauf tut nichts.
  - `status_reports_attachments`.
- [ ] **Step 2:** `cargo test -p zerogrid-server` → neue Tests schlagen fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p zerogrid-server` dreimal grün; clippy, fmt.
- [ ] **Step 5: Commit** „Deliver attachments and their files“.

### Task 3: Speichern in `core-storage` (Schema 16)

**Files:**
- Create: `crates/core-storage/src/message_files.rs`, `crates/core-storage/tests/message_files.rs`
- Modify: `crates/core-storage/src/migrations.rs`, `messages.rs`, `message_sync.rs`, `sync.rs`, `storage.rs`, `route_sync.rs`, `lib.rs`; erschöpfende `match` über `SyncKind` in `core-app`

**Interfaces – Produces:**
- Migration 16 (Tabellen `STRICT`):
  - `message_parts (owner, id, message, seq INTEGER, data_json TEXT, updated_at, rev DEFAULT 1, server_rev DEFAULT 0, problem, problem_rev, PRIMARY KEY (owner, id))`, Index `(owner, message)`
  - `message_files (owner, item, role, sha256, size, held, at_server, wanted, failed DEFAULT 0, large, PRIMARY KEY (owner, item, role))`, Index `(owner, sha256)`; `item` ist eine Nachricht oder ein Teil
  - `ALTER TABLE tracks ADD COLUMN taken_from TEXT`, `… ADD COLUMN counts INTEGER NOT NULL DEFAULT 1`; `ALTER TABLE routes ADD COLUMN taken_from TEXT`
- `SyncKind::MessagePart`.
- `message_files.rs`: `pub struct MessageFile { pub item: Uuid, pub role: String, pub sha256: [u8; 32], pub size: u64, pub held: bool, pub at_server: bool, pub wanted: u8, pub failed: bool, pub large: bool }`; `message_file(item, role)`, `put_message_file(&MessageFile)`, `message_files_by_sha(&sha)`, `message_uploads()` (held, nicht am Server, Eintrag angenommen), `message_downloads()` (wanted > 0, am Server, nicht held, nicht failed), `message_file_named(&sha) -> bool`.
- `NewMessage` bekommt `attachment_json: Option<String>`; `Storage::add_message_with(&mut self, row: &NewMessage, files: &[MessageFile], parts: &[NewPart]) -> Result<(), StorageError>` in einer Transaktion; `NewPart { id: Uuid, data_json: String, file: Option<MessageFile> }`. `MessageRow` bekommt `attachment_json: Option<String>` und `part_problem: Option<String>` (Grund eines abgelehnten eigenen Teils).
- `message_parts(message) -> Vec<PartRow { id, message, data_json }>` nach `seq`; `sync_message_part(id)`; `put_server_message_part(&SyncMessagePart, seen)` (Regeln wie `put_server_message`; fehlt die Nachricht hier oder ist sie gelöscht → nichts schreiben, `StorageError::NotFound`).
- `sync_changed` nennt Teile erst, wenn ihre Nachricht angenommen ist (`messages.server_rev > 0`), in der Reihenfolge `seq`; auch wenn die Nachricht hier inzwischen gelöscht ist.
- Löschen einer Nachricht (`delete_message`, `clear_chat`, Löschung vom Server) leert `attachment_json` und entfernt Teile und Dateizeilen – **außer** das Konto ist der Absender, die Nachricht war angenommen und es fehlt noch etwas am Server: Dann bleiben die noch nicht gesendeten Teile und die nicht hochgeladenen Dateizeilen, bis `release_sent(&mut self) -> Result<(), StorageError>` sie entfernt. Eine nie angenommene Nachricht verliert alles sofort.
- `retry_message` hebt auch `rev` der eigenen Teile mit Problem an.
- `TrackRecord` und `SyncTrack` bekommen `taken_from: Option<String>`, `counts: bool` (`#[serde(default)]` mit Vorgabe `true`); `RouteRecord` und `SyncRoute` `taken_from`. `put_synced_track`/`put_server_route`: Nennt der Stand des Servers keine Herkunft, bleibt die hiesige (eine ältere App lässt das Feld weg). `Storage::set_track_taken(track, from: &str, counts: bool)`, `set_track_counts(track, counts, now_ms)` (lokale Änderung, `rev + 1`), `import_route_with_id(id, name, profile, distance_m, ascent_m, plan_json, taken_from, now_ms)`, `route_presence(id) -> Presence`.
- Zähler: `sync_backlog` zählt Teile und Dateien mit; `Unsynced.messages` zählt eine Nachricht auch, solange eigene Teile oder Dateien fehlen. `purge_owner` leert beide Tabellen. `clear_failed_files` gilt auch hier.

- [ ] **Step 1: Tests** (zwei Scopes A und B in einer Datenbank):
  - `files_are_kept_per_account`: dieselbe Nachricht und Datei unter A und B → getrennte Zeilen; A löscht → B unverändert.
  - `parts_wait_for_their_message`; `parts_go_up_after_a_deletion_here` (angenommen, gelöscht → Teile weiter in `sync_changed`, Datei weiter in `message_uploads`; nach `set_synced`, `at_server` und `release_sent` ist alles weg).
  - `an_unsent_message_takes_everything_with_it`; `a_received_message_takes_everything_with_it`.
  - `one_file_named_twice_stays` (`message_file_named` nach der Löschung einer von zweien).
  - `retry_covers_refused_parts`; `a_part_without_its_message_is_not_stored`.
  - `the_origin_survives_an_older_app`: `put_synced_track` ohne Herkunft → `taken_from` und `counts` bleiben; mit anderer → übernommen.
  - `counts_is_a_local_change`; `unsynced_counts_missing_files`; `removing_an_account_removes_its_files_only`.
  - `migration_16_keeps_everything`: alte Touren mit `counts == 1`, ohne Herkunft; Nachrichten unverändert.
- [ ] **Step 2:** `cargo test -p core-storage` → schlägt fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-storage`, `cargo check --workspace --all-targets`, clippy, fmt grün.
- [ ] **Step 5: Commit** „Store attachments, parts and the origin of what was taken over“.

### Task 4: Senden und Abgleich in `core-app`, Stufe 6

**Files:**
- Create: `crates/core-app/src/attachments.rs`, `crates/core-app/src/sync/message_files.rs`, `crates/core-app/tests/sync_attachments.rs`
- Modify: `crates/core-app/src/messages.rs`, `error.rs`, `lib.rs`, `sync/{mod,store,entry,message,route,remove}.rs`, `crates/core-ffi/src/messages.rs`

**Interfaces:**
- Consumes: Aufgaben 1–3; `World`/`Account` aus `tests/common/sync.rs`.
- Produces:
  - Ordner `chat/<Konto>/<sha256>` unter `data_dir` (`message_files::path(data_dir, user, &sha)`). Eine Datei dort ändert sich nie und geht, wenn keine Zeile des Kontos sie mehr nennt. `message_files::keep(data_dir, user, source, &sha)`: harter Link, sonst Kopie unter fremdem Namen und Umbenennen. Einmal je Programmlauf und Konto räumt `before_round` unbenannte Dateien weg, die älter als eine Stunde sind. `remove_account_from_device` löscht den Ordner des Kontos.
  - Senden (`attachments.rs`, je mit den Prüfungen von `send_message`; Text darf leer sein; ein Fehler speichert nichts und lässt keine Datei zurück; danach `message_waiting()`):
    - `App::send_picture(&self, peer: Uuid, file: &Path, width: u32, height: u32, text: &str) -> Result<Uuid, AppError>` – `file` ist fertig vorbereitet; über `MAX_FILE_BYTES` → `AppError::AttachmentTooLarge`
    - `App::send_point(&self, peer: Uuid, point: &PlacePoint, text: &str) -> Result<Uuid, AppError>`, `PlacePoint { lat, lon, name: String, address: Option<String> }`
    - `App::send_route(&self, peer: Uuid, route: Uuid, text: &str) -> Result<Uuid, AppError>`
    - `App::send_tour(&self, peer: Uuid, track: Uuid, with_media: bool, text: &str) -> Result<SentTour, AppError>`, `SentTour { id: Uuid, left_out: u32 }`. Nur fertige Touren, keine Flüge; Punkte noch nicht hier → `AppError::AttachmentNotHere`. Je Medium ein Teil mit **neuer** Kennung; `section_id` bleibt die der gesendeten Abschnitte. Hat ein Medium eine Zeile in `sync_files`, nennt der Teil deren SHA, auch wenn die Datei nicht hier liegt (der Server hat sie oder bekommt sie vom anderen eigenen Gerät). Ist die Datei weder hier noch so bekannt oder zu groß, entfällt der Teil und zählt in `left_out`; `parts` nennt die gesendeten.
  - Ansicht: `MessageView.attachment: Option<AttachmentView>`, `ChatSummary.last_attachment: Option<String>` (der Typ, `unknown` bei unbekanntem). `AttachmentView` (serde `tag = "kind"`): `Image { width, height, file: AttachmentFile }`, `Point { lat, lon, name, address }`, `Route { name, profile, distance_m, ascent_m, file, taken: Option<Uuid> }`, `Tour { name, activity, started_at_ms, stats, photos: u32, notes: u32, parts: u32, parts_here: u32, file, taken: Option<Uuid> }`, `Unknown`. `AttachmentFile`: `Here`, `Waiting` (noch nicht am Server), `Loading`, `NotFetched`, `Failed`. `parts_here` zählt Teile, die samt Datei hier sind. `MessageState::Failed` gilt auch, wenn ein eigener Teil abgelehnt wurde.
  - `App::message_file(&self, id: Uuid) -> Option<PathBuf>` (Nachricht mit Bild oder Teil, nur des offenen Kontos, nur wenn hier). `App::fetch_message_files(&self, id: Uuid, force: bool)` (für 3b).
  - Abgleich: `draft_message` nimmt Format 1 ohne, 2 mit Anhang. Ohne `attachments` im Status bleiben solche Nachrichten liegen; gefragt wird je Runde, bis der Server es einmal gemeldet hat. `take_message`/`take_message_part` legen Dateizeilen an und führen `at_server` nach. `wanted`: Base (`fetch_all`) alles 1; Trail Bilder und Teile 1, Punkte und Plan 0. `large` nur bei Teilen, Bilder im Gespräch gehen also auch ohne WLAN. Eine angekommene Datei meldet ihre Unterhaltung über `on_sync_messages`. Nach jedem angenommenen Teil und jeder hochgeladenen Datei ruft das Lager `release_sent` und löscht Dateien, die nichts mehr nennt. Passt eine eigene Datei nicht mehr zum SHA oder fehlt sie, wird die Zeile `failed`, die Runde läuft weiter.
  - `TrackData.taken` und `RouteData.taken_from` gehen mit und kommen an.
  - Übergang für Trail: `core-ffi` gibt für eine Nachricht mit Anhang und leerem Text „Anhang (in Base ansehen)“ als Text, auch in der Vorschau. Sonst ändert sich die Anbindung nicht; 3b ersetzt das.

- [ ] **Step 1: Tests** (`tests/sync_attachments.rs`, zwei Konten, Runden von Hand):
  - `a_picture_arrives`: A sendet, Runde A, Runde B → bei B `Here`, gleiche Bytes; mit `MOBILE` ebenso.
  - `a_point_and_a_route_arrive`.
  - `a_tour_arrives_with_its_parts`: zwei Fotos, eine Sprachnotiz, eine Textnotiz → `parts == parts_here == 4`; mit `with_media == false` → 0; unter `MOBILE` fehlen nur Foto- und Audiodateien, nach einer Runde mit `WIFI` sind sie da.
  - `a_tour_without_name_and_media_arrives`.
  - `a_large_tour_arrives_whole`: 130 Textnotizen → 130 Teile, je genau einmal.
  - `a_synced_photo_is_not_uploaded_again` (Protokoll des Servers: kein `PUT` für sie); `a_photo_only_at_the_server_is_sent` (Trail ohne geladene Fotos sendet, B bekommt sie); `left_out_counts_what_cannot_go`.
  - `deleting_does_not_take_it_from_the_other`: A sendet unter `MOBILE`, löscht, Runde mit `WIFI` → B hat alles; bei A danach keine Datei mehr in `chat/`.
  - `the_second_device_shows_the_same` (Bs Trail zeigt Bild `Here`, Punkte `NotFetched`, nach `fetch_message_files` `Here`).
  - `two_accounts_on_one_device_keep_their_files`: beide im selben Ordner; B löscht → Datei von A bleibt.
  - `one_picture_sent_twice`: eine Nachricht löschen → die andere zeigt es weiter.
  - `an_old_server_gets_text_only`: `attachments == false` → Bild bleibt `Pending`, Text geht; danach `true` → Bild geht.
  - `level_six_fetches_what_was_skipped`: Gerät auf Stufe 5, Zeiger hinter der Nachricht → nach der Runde ist sie da.
  - `a_refused_part_can_be_retried` (B gesperrt zwischen Nachricht und Teilen).
  - `errors_store_nothing`: unbekannter Kontakt, Flug, Route eines anderen Kontos, Text mit 4001 Zeichen → keine Nachricht, `chat/` leer.
- [ ] **Step 2:** `cargo test -p core-app --test sync_attachments` → schlägt fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-sync -p core-app -p core-ffi -p sky-sync` grün (alte Abgleich-Tests unverändert); clippy, fmt.
- [ ] **Step 5: Commit** „Send and receive attachments“.

### Task 5: Ansehen, Übernehmen, Statistik

**Files:**
- Create: `crates/core-app/src/takeover.rs`, `crates/core-app/tests/takeover.rs`
- Modify: `crates/core-app/src/{attachments,statistics,lib,error}.rs`, weitere Leser von `readable_tracks` nur, wo Summen oder Rekorde entstehen

**Interfaces:**
- Consumes: Aufgaben 3 und 4, `chat::taken_id`, `routes::check_plan`, die Berechnung der Werte wie in `tour_import.rs`.
- Produces:
  - `App::message_tour(&self, message: Uuid) -> Result<TourPreview, AppError>`, `TourPreview { name, activity, line: Vec<Vec<[f64; 2]>>, stats, media: Vec<PreviewMedia> }`, `PreviewMedia { id: Uuid, kind, lat, lon, time_ms, text, file: AttachmentFile }`; `App::message_route(&self, message: Uuid) -> Result<RoutePlan, AppError>`. Weder Planung noch Liste ändern sich. Datei nicht hier → `AttachmentNotHere`, unlesbar → `AttachmentDamaged`.
  - `App::take_over(&self, message: Uuid) -> Result<TakenOver, AppError>`, `TakenOver { item: Uuid, kind: TakenKind, added: u32, missing: u32, existed: bool }` (`TakenKind`: `Tour`, `Route`; `added` Medien). Nur empfangene Nachrichten, sonst `AppError::NotATakeover`.
  - Kennung: der erste `taken_id(user, message, message, n)` ab `n = 0`, der hier nicht als gelöscht bekannt ist. Abschnitte und Medien: `taken_id(user, <neue Track-Kennung>, <Quell-Kennung>, 0)`. Lebt der Track schon, bleiben Name, Sport und Punkte, wie sie sind; es kommen nur Medien dazu, deren Kennung hier weder lebt noch gelöscht ist. Medien ohne Datei hier (Foto, Audio) zählen in `missing` und werden nicht angelegt.
  - Name der Herkunft: der Anzeigename des Absenders im Moment des Übernehmens. Neue Touren haben `counts == false`. Mediendateien kommen als eigene Dateien nach `media/` (Link, sonst Kopie). Track, Werte, Medien und Herkunft in einer Transaktion; bei einem Fehler bleibt keine Datei liegen. Danach `changed_locally()`.
  - `App::set_track_counts(&self, track: Uuid, counts: bool) -> Result<(), AppError>`; `counted_tours` lässt Touren mit `counts == false` aus, auch bei `waiting`. Anfang der Statistik und Rekorde folgen daraus.

- [ ] **Step 1: Tests:**
  - `a_route_becomes_my_own`: neue Kennung, gleicher Plan, `taken_from == "Alex"`; B benennt um, A löscht das Original und die Nachricht → Bs Route bleibt, A merkt nichts.
  - `a_tour_becomes_my_own`: Punkte, Abschnitte, Medien in ihren Abschnitten; alle Kennungen neu; Bs zweites Gerät hat nach den Runden dieselbe Tour mit Herkunft.
  - `taking_over_twice_adds_what_was_missing`: erst ein Foto von zweien hier → `missing == 1`; B benennt um und löscht das erste Foto; nach dem Laden noch einmal → `added == 1`, `existed`, Name bleibt, das gelöschte kommt nicht wieder, ein Track.
  - `a_deleted_copy_can_be_taken_again` (neue Kennung); `two_devices_take_over_one_tour` (beide vor der Runde → nach den Runden eine Tour, jedes Medium einmal).
  - `a_taken_tour_counts_only_when_told`: `tour_statistics` und `statistics_extent` ohne sie, nach `set_track_counts(true)` mit ihr, auch auf dem zweiten Gerät.
  - `looking_changes_nothing`: `message_tour`, `message_route` → Listen, `planned_route`, `sync_backlog` gleich.
  - `damaged_files_are_an_error`; `my_own_message_is_no_takeover`.
- [ ] **Step 2:** Tests → schlagen fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-app`, `cargo check --workspace --all-targets`, clippy, fmt grün.
- [ ] **Step 5: Commit** „Look at and take over tours and routes of others“.

### Task 6: Base – Befehle, Bilder, reine Logik

**Files:**
- Create: `apps/base/src-tauri/src/pictures.rs`
- Modify: `crates/core-app/src/attachments.rs` (Schalter), `apps/base/src-tauri/src/{messages,media,main,error}.rs`, `apps/base/ui/src/{api,messages-logic}.ts`, `apps/base/ui/tests/messages-logic.test.mjs`

**Interfaces:**
- Consumes: Aufgaben 4 und 5; `heif::tile_filters`, `run_ffmpeg`.
- Produces:
  - `pictures::prepare(source: &Path, full: bool, work: &Path) -> Result<Prepared, AppError>`, `Prepared { path: PathBuf, width: u32, height: u32 }`. Endungen wie `add_photo_file`. `full == false`: immer neu als JPEG, lange Kante höchstens 2048 px, nie vergrößert, aufrecht gedreht, Transparenz auf Weiß, ohne Metadaten (`-map_metadata -1`). `full == true`: Datei unverändert, Maße nach der Drehung. Kein Bild oder fehlendes `ffmpeg` → Fehler mit Code. Die Arbeitsdatei geht nach dem Senden weg.
  - Schalter: Einstellung `chat.full_pictures` des Geräts, voreingestellt aus; `App::full_pictures()`, `App::set_full_pictures(bool)` in `attachments.rs`.
  - Befehle: `message_send_picture(peer, path, text)`, `message_send_photo(peer, media, text)` (Foto einer Tour, derselbe Weg), `message_send_point(peer, point, text)`, `message_send_route(peer, route, text)`, `message_send_tour(peer, track, with_media, text)`, `message_tour(id)`, `message_route(id)` (mit `for_display` wie die vorhandenen), `message_take_over(id)`, `message_full_pictures()`, `message_set_full_pictures(on)`, `track_set_counts(track, counts)`; Typen in `api.ts`.
  - `media://localhost/message/<id>` und `?thumb` über `App::message_file`, sonst wie bisher; Umgewandeltes liegt mit dem Vorsatz `message-` im selben Zwischenspeicher und wird nie ausgeliefert, wenn `message_file` nichts liefert.
  - `messages-logic.ts`: `preview` zeigt bei leerem Text den Anhang („📷 Bild“, „📍 Kartenpunkt“, „Route“, „Tour“, „Anhang“; Wörter über `Words`); `canSend(text, hasAttachment = false)`; `tourFacts(view): string[]` → z. B. `["12,4 km", "980 hm", "6 Fotos", "1 Notiz"]`, Nullen fehlen, Einzahl stimmt; `imageBox(width, height): { width, height }` → in 320 × 320 eingepasst, nie größer als das Bild, mindestens 48 px breit.

- [ ] **Step 1: Tests:** in `pictures.rs` (übersprungen ohne `ffmpeg`, wie in `media.rs`): `scales_down_and_never_up` (4000 × 3000 → 2048 × 1536; 800 × 600 bleibt), `turns_upright` (EXIF-Drehung 6 → Hochformat, Maße getauscht), `drops_the_place` (EXIF-GPS im Original, keins im Ergebnis), `full_is_byte_identical`, `a_text_file_is_no_picture`, `transparency_becomes_white`. In `media.rs`: `serves_message_pictures`, `not_after_signing_out`. Logik in `messages-logic.test.mjs` nach den Werten oben.
- [ ] **Step 2:** Tests → schlagen fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p zerogrid-base`, `node --test apps/base/ui/tests/*.test.mjs`, `pnpm typecheck`, clippy, fmt grün.
- [ ] **Step 5: Commit** „Add Base's commands for attachments“.

### Task 7: Base – Anhänge im Gespräch und Vorschau auf der Karte

**Files:**
- Create: `design/mockups/messages-attachments.html`, `apps/base/ui/src/message-attachment.ts` (zeichnet einen Anhang), `apps/base/ui/src/message-preview.ts` (Vorschau auf der Karte)
- Modify: `apps/base/ui/src/messages-view.ts`, `map.ts`, `main.ts`, `index.html`, `icons.ts`, `i18n/de.ts`, `design/components.css`

**Interfaces:**
- Consumes: Aufgabe 6; `RoutePanel.routeHere(target)`, der vorhandene Datei-Dialog, `ToursPanel.reveal(id)`.
- Produces:
  - `renderAttachment(message: MessageView, actions: AttachmentActions): HTMLElement | null`; Elemente `[data-attachment="image|point|route|tour|unknown"]`, Knöpfe `[data-action="open-image|show-point|route-here|look|take-over|reveal"]`.
  - `MapView.showPreview(lines: Line, points: LatLon[], fit = true)` und `clearPreview()` mit eigener Quelle: Touren, geplante Route und Suchtreffer bleiben geladen, sind aber ausgeblendet, solange die Vorschau steht. Sie übersteht einen Wechsel des Kartenstils.
  - `MessagePreview.open(message)` / `close()`: Die Karte tritt an die Stelle des Gesprächs, oben eine Leiste `#message-preview-bar` mit „Tour von Anna: Risserkogel“, `#message-preview-take` und `#message-preview-back`; Esc schließt auch. Zurück steht das Gespräch an derselben Stelle.
  - `#messages-plus` öffnet `#messages-plus-menu` mit „Bild …“, „Punkt von der Karte“, „Tour …“, „Route …“. Was im Feld steht, geht als Text mit; scheitert das Senden, steht es wieder da.

**Verhalten:**
- Bild: Vorschaubild im Rahmen von `imageBox` (der Platz steht vor dem Laden fest, nichts springt); Klick zeigt es groß, Esc oder Klick schließt. Noch nicht da: „Bild wird geladen …“, am Server noch nicht da: „Noch nicht angekommen“, gescheitert: „Bild konnte nicht geladen werden“.
- Punkt: Name, Adresse, „Auf Karte“ (Vorschau mit Nadel), „Route hierher“ (wechselt nach „Planen“ und ruft `routeHere`).
- Route und Tour: Name („Tour“ ohne Namen), Sport, `tourFacts`, „Ansehen“, „Übernehmen“. Eigene haben kein „Übernehmen“. Nach dem Übernehmen „Übernommen“ mit „Öffnen“; fehlten Teile: „Übernommen – 2 Fotos oder Notizen fehlen noch“ und „Ergänzen“, sobald mehr da ist.
- „Punkt von der Karte“: Karte mit Leiste „Klicke auf den Punkt, den du senden willst“ und „Abbrechen“; der Klick öffnet „Name des Punkts“ (vorbelegt „Kartenpunkt“) und „Senden“.
- „Tour …“/„Route …“: Auswahl mit Suchfeld über die eigenen Einträge (keine Flüge), bei Touren `#send-with-media` „mit Fotos und Notizen“, voreingestellt an. `left_out > 0` → Hinweis „2 Fotos oder Notizen konnten nicht mitgeschickt werden.“
- Kontowechsel oder Abmelden schließt Vorschau, großes Bild, Menü und Auswahl.

- [ ] **Step 1: Mockup und Halt.** Mit den Bausteinen des vorhandenen Designs, hell und dunkel: Gespräch mit Bild (hoch und quer), Punkt, Route, Tour (neu, teilweise, übernommen), „+“-Menü, Auswahl einer Tour, Vorschau auf der Karte, Dialog „Senden an …“ (Aufgabe 8), Herkunft in der Tour-Ansicht (Aufgabe 8). Screenshots erzeugen. **Anhalten und dem Nutzer zeigen**; erst nach seinem Okay weiter. Änderungswünsche zuerst im Mockup.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3:** `pnpm typecheck`, `pnpm build`, `node --test apps/base/ui/tests/*.test.mjs` grün; Base von Hand gegen einen lokalen Testserver starten, Screenshot von Gespräch und Vorschau in den Bericht.
- [ ] **Step 4: Commit** „Show and send attachments in Base“.

### Task 8: Base – „Senden an …“, Herkunft, Schalter

**Files:**
- Create: `apps/base/ui/src/send-to.ts`
- Modify: `apps/base/ui/src/{tours,route,search,photos,map,main,settings}.ts`, `index.html`, `i18n/de.ts`, `design/components.css`

**Interfaces:**
- Consumes: Aufgaben 6 und 7.
- Produces:
  - `SendTo.open(what: Sendable): void`, `type Sendable = { kind: "tour"; id: string } | { kind: "route"; id: string } | { kind: "photo"; id: string } | { kind: "point"; point: PlacePoint }`. Dialog `#send-to`: alle gelisteten Kontakte (`[data-contact]`, mit nur einem schon gewählt), Textfeld `#send-to-text`, bei Touren `#send-to-media` („mit Fotos und Notizen“, an), `#send-to-go`. Danach Hinweis „An Anna gesendet“, der Bereich bleibt. Abgemeldet oder ohne Kontakte: der passende Text aus „Nachrichten“ statt der Liste.
  - Einstiege: Tour-Ansicht neben „Exportieren“ (nicht bei Flügen), gespeicherte Route, Karte des Suchtreffers, große Fotoansicht, Rechtsklick auf die Karte (Menü mit „Route hierher“ und „Punkt senden an …“; nicht beim Ziehen mit der rechten Taste, nicht während Wegpunkte oder ein Gebiet gewählt werden). Eine Route mit ungespeicherten Änderungen: „Speichere die Route zuerst, dann kannst du sie senden.“
  - Tour-Ansicht einer übernommenen Tour: „Übernommen von Anna“ und `#tour-counts` „Zählt in meiner Statistik“; nach dem Umschalten rechnet die Statistik neu. Übernommene Route: „Übernommen von Anna“.
  - Einstellungen: Schalter „Bilder in voller Auflösung senden“ mit dem Hinweis „Braucht mehr Datenvolumen. Die Datei geht unverändert hinaus, auch mit dem Aufnahmeort, wenn er darin steht.“

- [ ] **Step 1: Umsetzen.**
- [ ] **Step 2:** `pnpm typecheck`, `pnpm build`, `node --test apps/base/ui/tests/*.test.mjs` grün.
- [ ] **Step 3: Commit** „Send tours, routes, places and photos from where they are“.

### Task 9: Selbsttest, Dokumentation, Gesamtprüfung, Übergabe

**Files:**
- Create: `docs/superpowers/plans/2026-12-12-uebergabe-nachrichten-anhaenge.md`
- Modify: `apps/base/ui/src/messages-selftest.ts`, `apps/base/src-tauri/src/selftest.rs`, `README.md`, `PLAN.md`, die Spec (Abschnitt „Beim Bauen von Meilenstein 3a ergänzt“)

**Schritte des Selbsttests** (`OUTDOOR_SELFTEST_MESSAGES=1`, echte Maus- und Tastaturereignisse, nach den vorhandenen Schritten; der Datei-Dialog wird durch einen festen Pfad ersetzt und im Bericht genannt):
1. Bild über „+“ → `sent`, `peer` hat die Datei; `peer` schickt eines → Vorschaubild erscheint, Klick zeigt es groß, Esc schließt.
2. Punkt von der Karte → `peer` hat Name und Ort (auf 0,001° genau); `peer` schickt einen → „Auf Karte“ zeigt die Nadel, „Route hierher“ öffnet „Planen“ mit dem Ziel.
3. `peer` schickt eine Route → „Ansehen“, zurück, „Übernehmen“ → in den gespeicherten Routen mit Herkunft; die geplante Route ist unverändert.
4. `peer` schickt eine Tour mit Foto → „Übernehmen“ → in „Touren“ mit Foto; in der Statistik erst nach `#tour-counts`.
5. Eigene Tour über „Senden an …“ ohne Fotos → bei `peer` `parts == 0`; Rechtsklick auf die Karte → „Punkt senden an …“.
6. Ein Name `<b>x</b>` erscheint als Text.
7. Kontowechsel bei offener Vorschau → geschlossen, nichts vom alten Konto.

- [ ] **Step 1:** Selbsttest schreiben und laufen lassen; Fehler in der Oberfläche beheben, nicht im Test umgehen.
- [ ] **Step 2: README** (Server: `attachments`, Schema 4, vor dem Ausrollen `data` sichern; Regeln der Anhänge in wenigen Sätzen), **PLAN.md**, Spec-Ergänzung.
- [ ] **Step 3: Übergabe schreiben**, Aufbau wie `2026-12-11-uebergabe-nachrichten-server.md`: Ausrollen auf dem Surface (musl-Build, Dienst stoppen, `data` sichern, ersetzen, starten, Status prüfen; zurück geht es nur mit der Sicherung); Sicherung der Datenbank von Base vor dem ersten Start (Schema 16); Prüfliste: Bild quer, hoch, HEIC, in voller Auflösung; Punkt, Route, Tour mit und ohne Fotos hin und zurück; große Tour; Übernehmen, Ergänzen, Statistik-Schalter; Löschen beim Absender gleich nach dem Senden; beide Konten in einem Base. Trail: bis 3b zeigt die App Nachrichten mit Anhang nicht, und eine übernommene Tour zählt dort noch in der Statistik. Keine echten Namen, Adressen oder Schlüssel.
- [ ] **Step 4: Gesamtprüfung**, Ergebnisse wie ausgegeben in den Bericht: `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `node --test apps/base/ui/tests/*.test.mjs`; `pnpm typecheck`, `pnpm build`; Selbsttests `OUTDOOR_SELFTEST_MESSAGES`, `…_SYNC`, `…_ACCOUNTS`, `…_STATS`, `…_SHELL` je mit `=1`.
- [ ] **Step 5: Commit** „Self-test and document attachments in Base“. Danach anhalten und dem Nutzer zeigen.

## Festlegungen von Claude zum Gegenlesen

Über die Spec hinaus beim Planen entschieden:

1. Meilenstein 3 wird geteilt: 3a Server, Kern und Base, 3b Trail mit eigenem Plan.
2. Verkleinerte Bilder gehen ohne Metadaten hinaus, also ohne Aufnahmeort. In voller Auflösung bleibt er in der Datei; der Schalter sagt das.
3. „Langer Druck auf die Karte“ ist in Base ein Rechtsklick mit kleinem Menü.
4. „Mein Standort jetzt“ und Kamera gibt es nur in Trail (3b), nicht in Base.
5. Eine Route lässt sich nur gespeichert senden.
6. Löscht man eine übernommene Tour und übernimmt sie noch einmal, entsteht sie neu. Beim Ergänzen kommen Fotos, die man selbst gelöscht hat, nicht wieder.
7. Fotos, deren Datei nirgends erreichbar ist, gehen nicht mit; Base nennt die Zahl.
8. Bis 3b zeigt Trail Anhänge nicht, und übernommene Touren zählen dort in der Statistik mit. Mit dem ersten Build von 3b holt Trail beides nach. Benennt man vorher in Trail eine übernommene Tour um, fehlt die Herkunft am Server; Base behält sie, aber ein ganz neu angemeldetes Gerät zählt die Tour dann mit.
9. Löscht man eine Nachricht, während offen ist, ob der Server sie angenommen hat (die Antwort ging verloren), kommt ihre Datei trotzdem an: Das Lager merkt sich, welche Nachrichten in einer Anfrage unterwegs waren, und behält ihre Dateien, bis ein vollständiges Holen zeigt, ob der Server sie hat. (Beim Planen stand hier eine bekannte Grenze.) Es bleibt ein sehr enger Fall: eine abgelaufene Anfrage, die der Server erst nach dem Holen der nächsten Runde fertig bearbeitet.
