# Abgleich der Touren (Meilenstein 2): Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Touren mit ihren Fotos und Notizen sind auf allen Geräten eines Nutzers gleich: Eine am Handy beendete Tour erscheint in Base, eine Umbenennung oder Notiz aus Base am Handy, und ein leeres Gerät füllt sich nach der Anmeldung von selbst.

**Architecture:** Der Server hebt je Nutzer Einträge (Umschlag plus JSON) mit einer fortlaufenden Nummer auf und daneben Dateien nach ihrer SHA-256. `core-sync` bekommt die Formen, das Format der Punktedatei, den Client und die Runde (holen, hochladen, Dateien hoch, Dateien holen); sie spricht über die Schnittstelle `Store` mit einem Lager und kennt keine Datenbank. `core-storage` bekommt mit Migration 10 den Stand der Dateien und die Zugriffe für den Abgleich, `core-app` bindet beides zusammen und lässt die Runde in einem eigenen Thread laufen. Base und Trail zeigen Stand und Zeichen je Tour.

**Tech Stack:** Rust 1.90, Axum 0.8, Tokio, `rusqlite` (bundled), `sha2`, `flate2` (reines Rust), `ureq`, `uniffi`, Tauri + TypeScript (Base), SwiftUI (Trail).

**Spec:** `docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md` – vor jeder Aufgabe lesen, besonders „Was abgeglichen wird“, „Regeln des Abgleichs“ und „Was nicht passieren darf“. Dieser Plan setzt nur Meilenstein 2 um. Routen (3), Flüge und Sky (4) gehören nicht dazu.

## Global Constraints

- Code, Kommentare und Commit-Messages englisch; Texte der Oberflächen deutsch, im Stil der vorhandenen (Base in `i18n/de.ts`).
- Workspace-Lints gelten: kein `unwrap()`/`expect()`/`panic!` außerhalb von Tests; eigene Fehlertypen mit `thiserror`.
- Vor jedem Commit: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Exit-Status nicht durch Pipes verdecken.
- Der Server muss sich weiter für `x86_64-unknown-linux-musl` bauen lassen. `core-sync`, `core-storage` und `core-app` müssen für iOS und Android kompilieren (CI).
- Gerätezugang und Passwort erscheinen nie in Protokollen, Fehlermeldungen, `Debug`-Ausgaben oder Selbsttest-Berichten. Der Gerätezugang geht nur an die Adresse, unter der er ausgestellt wurde: Stimmt die eingestellte Serveradresse nicht mit der des Kontos überein oder ist sie leer, läuft kein Abgleich.
- Ein Nutzer erreicht am Server nichts eines anderen: Jede neue Route wird einmal mit fremdem Zugang getestet.
- Eine Datei gilt lokal erst als „am Server“, wenn der Server `commit` bestätigt hat. Eine geholte Datei gilt erst als vorhanden, wenn ihre SHA-256 stimmt.
- **Übernehmen ist keine Änderung:** Nichts, was der Abgleich in die Datenbank schreibt, erhöht `rev` über `synced_rev`. Nach einer Runde ohne Änderungen überträgt eine zweite Runde keinen Eintrag und keine Datei.
- Ohne `data` in `server.toml`, ohne Konto und ohne erreichbaren Server arbeitet alles wie heute. Kartenbibliothek und Karten-Downloads sind vom Abgleich unabhängig (eigene Sperren, eigene Threads).
- Ein Server aus Meilenstein 1 (Schema 1) startet mit dem neuen Programm, ohne dass Nutzer, Geräte oder Codes verloren gehen. Ein Client an einem Server ohne Abgleich meldet das, statt zu scheitern.
- Migrationen von `core-storage` und des Servers ergänzen nur; freigegebene Einträge werden nie geändert.
- Feste Werte: Seite von `changes` 200 Einträge (höchstens 500); Stapel von `sync/items` höchstens 100 Einträge und 8 MiB; Inhalt (`data`) eines Eintrags höchstens 256 KiB; Datei höchstens 1 GiB; Upload in Stücken von 4 MiB; Uhr des Geräts höchstens 24 h voraus; Dateien ohne lebenden Eintrag verschwinden am Server nach 30 Tagen, angefangene Uploads nach 7 Tagen; regelmäßige Runde alle 5 Minuten; Wiederholung ohne Server nach 30 s, verdoppelt bis 15 Minuten; Runde 3 s nach einer lokalen Änderung.
- In diesem Meilenstein werden nur Touren abgeglichen, die keine Flüge sind (`activity != flight`), mit ihren Fotos und Notizen. Flüge und Routen bleiben lokal und zeigen kein Zeichen.
- Das Repository ist öffentlich: keine echten Namen, Adressen, Schlüssel oder Touren in Tests, Doku und Bildern. Beispielnamen: `alex`, `kim`.
- Tests und Selbsttests arbeiten nur in Wegwerf-Ordnern, nie in den echten Daten (`/mnt/data_ssd/...`, `data/`, `~/zerogrid-server`).
- Arbeit auf dem Branch `feature/tour-sync`, PR; an den markierten Stellen anhalten und zeigen; pushen nur nach Rückfrage. Die leere Datei `zerogrid-server` im Wurzelordner gehört dem Nutzer und wird nie eingecheckt.
- Trail (Swift) lässt sich hier nicht bauen: klar benennen, was nur unter Linux geprüft wurde.

## Review Focus

1. **Tour auf Gerät A gelöscht, danach (nach der Uhr später) auf Gerät B umbenannt.** Erwartet: Die Tour ist am Ende auf beiden wieder da, **mit** ihren Fotos und Notizen. Die Fotos einer gelöschten Tour gehen deshalb nicht als eigene Löschungen hoch, und ein Gerät, das die Tour wiederbekommt, holt ihre Fotos neu. → Tests in Aufgabe 2 (Server), 7 und 8.
2. **Gleiche Zeit, verschiedener Inhalt** (zwei Geräte ändern in derselben Millisekunde, oder eine Änderung ohne neue Zeit). Erwartet: kein endloses Hin und Her; die Antwort „überholt“ des Servers gilt, das Gerät übernimmt dessen Stand. → Tests in Aufgabe 2 und 6.
3. **Uhren.** (a) Die Uhr eines Geräts geht etwas nach, der Nutzer ändert dort eine eben abgeglichene Tour: Die Änderung darf nicht gegen den älteren Stand verlieren – eine lokale Änderung bekommt immer eine spätere Zeit als der Stand davor. (b) Die Uhr stand beim Aufzeichnen ein Jahr voraus und wurde korrigiert: Die Tour hängt nicht ein Jahr lang fest, sondern bekommt die jetzige Zeit und geht hoch. (c) Die Uhr steht noch falsch: Meldung „Bitte Datum und Uhrzeit des Geräts prüfen“, nichts geht verloren. → Tests in Aufgabe 7 und 8.
4. **Foto, dessen Datei auf diesem Gerät nicht liegt** (Trail hat sie noch nicht geholt; die andere Seite hat sie noch nicht hochgeladen). Erwartet: Eine Änderung am Text dieses Fotos meldet dem Server nicht „hat keine Datei mehr“; die Tour lässt sich öffnen, exportieren und direkt an Base senden, ohne zu scheitern (die fehlende Datei wird ausgelassen wie heute eine fehlende). → Tests in Aufgabe 8.
5. **Datei auf dem Gerät fehlt oder hat sich nach dem Hashen geändert** (von Hand gelöscht, umgewandelt). Erwartet: keine Schleife aus Upload und abgelehnter Prüfung; die Datei wird neu gehasht bzw. der Eintrag zeigt „Datei fehlt“, der Rest der Runde läuft weiter. → Tests in Aufgabe 6 und 8.
6. **Gerät holt alles neu, während Einträge in anderer Reihenfolge als ihrer Entstehung kommen** (eine umbenannte Tour hat eine höhere Nummer als ihre Fotos). Erwartet: kein Foto geht verloren, weil seine Tour „noch nicht da“ ist. → Tests in Aufgabe 6.
7. **Abmelden, Sperren oder App in den Hintergrund mitten in einer Runde.** Erwartet: Die Runde hört beim nächsten Stück auf, schreibt nichts mehr unter dem falschen Besitzer, und die nächste setzt fort. → Tests in Aufgabe 9.

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-sync/src/{items.rs,content.rs,points.rs}` (neu), `wire.rs`, `lib.rs`, `Cargo.toml` | Formen des Abgleichs, Inhalt von `track` und `media`, Punktedatei |
| `crates/core-sync/src/{sync_client.rs,store.rs,round.rs}` (neu), `error.rs` | Client, Schnittstelle zum Lager, Runde |
| `apps/server/src/db.rs` (neu), `accounts.rs` | eine Datenbank, Migration in Schritten, Argon2 außerhalb der Sperre |
| `apps/server/src/{access.rs,items.rs,files.rs}` (neu) | Prüfung „darf dieser Nutzer“, Einträge, Dateien (ohne HTTP) |
| `apps/server/src/http_sync.rs` (neu), `http.rs`, `lib.rs`, `ops.rs`, `main.rs` | Routen, Aufräumen, Platz in `user list` |
| `crates/core-storage/src/migrations.rs`, `sync.rs` (neu), `storage.rs`, `media.rs`, `scope.rs`, `accounts.rs`, `lib.rs` | Migration 10, Zugriffe für den Abgleich, Zeit einer Änderung, Konto entfernen |
| `crates/core-app/src/sync/{mod.rs,store.rs,runner.rs,status.rs}` (neu), `app.rs`, `media.rs`, `accounts.rs`, `error.rs`, `lib.rs` | Lager auf `core-storage`, Läufer, Stand, Auslöser |
| `apps/base/src-tauri/src/sync.rs` (neu), `account.rs`, `events.rs`, `main.rs`, `selftest.rs` | Kommandos, Ereignisse, Selbsttest |
| `apps/base/ui/src/sync.ts` (neu), `account.ts`, `tours.ts`, `photos.ts`, `notes.ts`, `api.ts`, `i18n/de.ts`, `style.css`, `sync-selftest.ts` (neu) | Stand, Zeichen, „Jetzt abgleichen“, Konto entfernen |
| `crates/core-ffi/src/sync.rs` (neu), `account.rs`, `track.rs`, `media.rs`, `lib.rs` | Aufrufe für Trail |
| `apps/trail/ZeroGridTrail/Account/*`, `Recording/*`, `Media/*`, `ZeroGridTrailApp.swift`, `Sync/SyncController.swift` (neu) | Stand, Schalter, Zeichen, Fotos beim Öffnen |
| `README.md`, `PLAN.md`, `docs/superpowers/plans/2026-12-05-uebergabe-abgleich-mac.md` (neu) | Doku, Übergabe |

---

# Teil A: Server

### Task 1: `core-sync` – Formen des Abgleichs und Punktedatei

**Files:**
- Modify: `crates/core-sync/Cargo.toml` (`core-track`, `flate2`, `sha2`; `serde_json` mit `float_roundtrip`), `src/lib.rs`, `src/wire.rs` (`Status`)
- Create: `crates/core-sync/src/{items.rs,content.rs,points.rs}`
- Test: Unit-Tests in den drei Dateien

**Interfaces:**
- Produces (`core_sync::items`, alle `Debug + Clone + PartialEq + Serialize + Deserialize`, Felder `snake_case`):

```rust
pub const KIND_TRACK: &str = "track";
pub const KIND_MEDIA: &str = "media";
pub const ROLE_POINTS: &str = "points";
pub const ROLE_FILE: &str = "file";
pub struct FileRef { pub role: String, /// 64 lower-case hex characters.
                     pub sha256: String, pub size: u64,
                     /// Set by the server: it holds the complete file. Ignored when sent.
                     #[serde(default)] pub present: bool }
pub struct Item { pub kind: String, pub id: Uuid, #[serde(default)] pub parent: Option<Uuid>,
                  pub updated_at_ms: i64, pub deleted: bool, pub format: u32,
                  pub data: serde_json::Value, #[serde(default)] pub files: Vec<FileRef> }
pub struct ServerItem { #[serde(flatten)] pub item: Item, pub seq: i64 }
pub struct Changes { pub items: Vec<ServerItem>, /// Pass as `since` of the next request.
                     pub next: i64, pub more: bool }
pub struct PushItems { pub items: Vec<Item> }
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PushOutcome { Accepted { seq: i64, files: Vec<FileRef> }, Stale { current: ServerItem },
                       Rejected { reason: String } }
pub struct PushResult { pub results: Vec<PushOutcome> }          // same order as the request
pub mod reason { pub const CLOCK_AHEAD: &str = "clock_ahead"; pub const INVALID: &str = "invalid";
                 pub const UNKNOWN_PARENT: &str = "unknown_parent"; }
pub struct BeginFile { pub sha256: String, pub size: u64 }
pub struct FileState { pub received: u64, pub complete: bool }
/// Same content: everything but `seq` and `FileRef::present`; `files` compared as a set.
pub fn same_content(a: &Item, b: &Item) -> bool;
/// Lower-case hex of 32 bytes, and back; `None` unless 64 hex characters.
pub fn sha_hex(sha: &[u8; 32]) -> String;
pub fn sha_from_hex(text: &str) -> Option<[u8; 32]>;
```

- Produces (`core_sync::content`, Inhalt `data` bei `format == 1`):

```rust
pub const TRACK_FORMAT: u32 = 1;
pub const MEDIA_FORMAT: u32 = 1;
pub struct SectionData { pub id: Uuid, pub activity: Option<Activity>, pub reason: SegmentReason }
pub struct TrackData { pub name: Option<String>, pub activity: Activity, pub ended_at_ms: Option<i64>,
                       pub created_at_ms: i64, pub stats: Option<TrackStats>, pub sections: Vec<SectionData> }
pub struct MediaData { /// `photo`, `voice` or `text`.
                       pub kind: String, /// `camera`, `library`, `spoken` or `typed`.
                       pub source: String,
                       pub time_ms: Option<i64>, pub lat: Option<f64>, pub lon: Option<f64>,
                       pub section_id: Option<Uuid>, pub text: Option<String>, pub transcribed: bool,
                       pub original_name: Option<String>, pub created_at_ms: i64,
                       /// Lower-case extension of its file without the dot; `None` without a file.
                       pub ext: Option<String> }
```

- Produces (`core_sync::points`):

```rust
pub const POINTS_VERSION: u8 = 1;
pub const MAX_POINTS_BYTES: usize = 256 << 20;          // unpacked
pub enum PointsError { NotPoints, Version(u8), Damaged, TooLarge }
/// One slice per section, in the order of `TrackData::sections`.
pub fn encode_points(sections: &[&[TrackPoint]]) -> Vec<u8>;
pub fn decode_points(bytes: &[u8]) -> Result<Vec<Vec<TrackPoint>>, PointsError>;
```

- `wire::Status` bekommt `#[serde(default)] pub sync: bool`; `wire::code` bekommt `NOT_FOUND = "not_found"`, `WRONG_OFFSET = "wrong_offset"`, `CHECKSUM = "checksum_mismatch"`, `INCOMPLETE = "incomplete"`, `TOO_LARGE = "too_large"`, `NO_SPACE = "no_space"`.

**Festlegungen:**
- **Punktedatei, Version 1:** 4 Bytes `ZGTP`, 1 Byte Version, danach ein zlib-Strom (`flate2`, Stufe 6, Rust-Backend) über: Zahl der Abschnitte (`u32` LE); je Abschnitt Zahl der Punkte (`u32` LE) und je Punkt `lat` und `lon` (`f64` LE, die Bits unverändert), ein Byte Merker (Bit 0 `ele`, 1 `time_ms`, 2 `h_accuracy_m`, 3 `speed_mps`), dann die vorhandenen Felder in dieser Reihenfolge (`f64`, `i64`, `f32`, `f32`, alle LE). Nichts wird gerundet. `decode_points` lehnt angehängte Bytes, unbekannte Merker-Bits und mehr als `MAX_POINTS_BYTES` ab.
- Die Kennungen der Abschnitte stehen nur im Inhalt des Eintrags, nicht in der Datei: Eine geänderte Aktivität ändert die Datei nicht.
- `kind` und `role` sind Text, keine Aufzählung: Der Server und ältere Apps müssen Arten durchreichen können, die sie nicht kennen (Routen, Flüge).

- [ ] **Step 1: Tests schreiben**
  - `items.rs`: `outcomes_read_by_status` (die drei JSON-Formen `{"status":"accepted","seq":7,"files":[]}`, `{"status":"stale","current":{…,"seq":9}}`, `{"status":"rejected","reason":"clock_ahead"}`); `server_item_is_flat` (`seq` steht neben `kind`); `same_content_ignores_seq_present_and_file_order`, und es unterscheidet `deleted`, `parent`, `updated_at_ms`, `data`, eine andere `sha256`; `floats_survive` (ein `TrackStats` mit `distance_m = 0.1 + 0.2` kommt nach `to_string`/`from_str` als `Value` gleich zurück); `sha_hex_round_trips`, Großbuchstaben und 63 Zeichen sind `None`.
  - `content.rs`: `track_data_round_trips`, `media_data_round_trips`; `unknown_fields_are_ignored` (ein neueres Gerät darf Felder ergänzen).
  - `points.rs`: `round_trip_keeps_every_bit` (Punkte mit und ohne jedes Feld, `-0.0`, `f64::MIN_POSITIVE`, leerer Abschnitt, kein Abschnitt); `same_points_same_bytes` (zweimal kodiert); `golden_bytes` (ein fester Track mit 3 Punkten in 2 Abschnitten ergibt eine im Test fest eingetragene SHA-256 – schützt davor, dass eine neue Version von `flate2` andere Bytes liefert, ohne dass es jemand merkt); `refuses_garbage` (falsche Kennung → `NotPoints`, Version 2 → `Version(2)`, abgeschnitten → `Damaged`, angehängtes Byte → `Damaged`).
  - `wire.rs`: `status_without_sync_reads_as_false`.
- [ ] **Step 2:** `cargo test -p core-sync` – schlägt fehl.
- [ ] **Step 3:** Schreiben. **Step 4:** Tests grün, fmt, clippy.
- [ ] **Step 5:** Commit `Add the sync wire types and the points file to core-sync`.

### Task 2: Server – eine Datenbank in Schritten, Einträge (ohne HTTP)

**Files:**
- Create: `apps/server/src/{db.rs,access.rs,items.rs}`
- Modify: `apps/server/src/accounts.rs`, `lib.rs`
- Test: `apps/server/tests/items.rs`; Tests in `db.rs`; `apps/server/tests/accounts.rs` bleibt unverändert grün

**Interfaces:**
- Consumes: `core_sync::items::*`, `Caller`.
- Produces:

```rust
// db.rs
pub struct Db { /* Mutex<rusqlite::Connection> on <data>/zerogrid.sqlite, WAL, busy_timeout 5 s */ }
impl Db { pub fn open(data: &Path) -> Result<Arc<Db>, DbError>; }
// accounts.rs
impl Accounts { pub fn new(db: Arc<Db>) -> Accounts; pub fn db(&self) -> Arc<Db>; }   // `open(data)` stays
// access.rs
pub enum Access { Read, Write }
/// The one place that decides whether `caller` may touch what `owner` owns. Today: only the owner.
pub fn allowed(caller: &Caller, owner: Uuid, access: Access) -> bool;
// items.rs
pub const PAGE_DEFAULT: usize = 200;  pub const PAGE_MAX: usize = 500;
pub const PUSH_MAX: usize = 100;      pub const DATA_MAX: usize = 256 << 10;
pub const CLOCK_AHEAD_MS: i64 = 24 * 3600 * 1000;
pub enum ItemsError { Forbidden, TooMany, Db(rusqlite::Error) }
pub struct Items { /* Arc<Db> */ }
impl Items {
    pub fn new(db: Arc<Db>) -> Items;
    pub fn changes(&self, caller: &Caller, since: i64, limit: usize) -> Result<Changes, ItemsError>;
    pub fn push(&self, caller: &Caller, items: &[Item], now_ms: i64) -> Result<Vec<PushOutcome>, ItemsError>;
}
```

**Festlegungen:**
- **Migration in Schritten:** `db.rs` hält eine Liste von Schritten wie `core-storage` (`PRAGMA user_version`, je Schritt eine Transaktion). Schritt 1 ist das Schema aus Meilenstein 1, Zeichen für Zeichen unverändert. Schritt 2 legt an: `items` (Schlüssel Nutzer + Kennung; Art, `parent`, Zeit, gelöscht, Format, `data` als Text, `files` als JSON, `seq`), `sync_seq` (letzte Nummer je Nutzer), `item_files` (welcher Eintrag welche SHA braucht), `files` (Nutzer, SHA, Größe, „fertig seit“, „ohne lebenden Eintrag seit“), `incoming` (angefangene Uploads: Nutzer, SHA, Größe, begonnen). Eine Datenbank mit höherer Version als bekannt lehnt `open` ab.
- **Argon2 außerhalb der Sperre** (offen aus Meilenstein 1): `login`, `redeem_invite`, `check_password`, `change_password` lesen unter der Sperre, rechnen den Hash ohne sie und schreiben danach in einer Transaktion, die prüft, dass sich der gelesene Stand (Hash, Code unbenutzt) nicht geändert hat; sonst der Fehler, den der Verlierer auch bisher bekäme. Eine Anfrage `authenticate` wartet nie auf einen Hash.
- **`push`**, je Eintrag in der Reihenfolge der Anfrage, alle in einer Transaktion:
  1. Ungültig → `Rejected{invalid}`: `kind` nicht `[a-z_]{1,32}`; mehr als 8 Dateien; `role` nicht `[a-z_]{1,16}`; `sha256` nicht 64 Hex-Zeichen klein; `data` größer als `DATA_MAX`; die Kennung gibt es beim Nutzer schon mit anderer Art.
  2. `updated_at_ms > now_ms + CLOCK_AHEAD_MS` → `Rejected{clock_ahead}`.
  3. `parent` gesetzt und beim Nutzer nicht vorhanden (auch nicht früher im selben Stapel) → `Rejected{unknown_parent}`.
  4. Unbekannt oder `updated_at_ms` später als gespeichert → speichern mit der nächsten Nummer, `Accepted{seq, files}` (jede Datei mit `present`).
  5. Gleiche Zeit und `same_content` → `Accepted` mit der vorhandenen Nummer, **ohne** neue Nummer.
  6. Sonst → `Stale{current}`.
- Ein gelöschter Eintrag behält Art, `parent` und Zeit; `data` ist `null`, `files` leer. Eine spätere Änderung macht ihn wieder lebendig (Regel 2 der Spec).
- **Welche Datei gebraucht wird:** Eine Datei hat einen lebenden Eintrag, wenn ein Eintrag sie nennt, der nicht gelöscht ist **und** dessen `parent` (falls gesetzt) nicht gelöscht ist. Nach jedem angenommenen Eintrag wird für die betroffenen SHAs (alte und neue, bei einer Tour auch die ihrer Kinder) „ohne lebenden Eintrag seit“ gesetzt (`now_ms`, wenn es leer war) oder geleert. Das Löschen selbst macht Aufgabe 3.
- **`changes`:** Einträge des Nutzers mit `seq > since`, aufsteigend, höchstens `limit` (0 → `PAGE_DEFAULT`, über `PAGE_MAX` → `PAGE_MAX`); `next` ist die Nummer des letzten gelieferten Eintrags, bei leerer Seite `since`; `more`, wenn es weitere gibt. `present` jeder Datei kommt aus `files`.
- Jede Methode beginnt mit `access::allowed(caller, caller.user.id, …)`, sonst `Forbidden`. Es gibt keine Abfrage ohne Nutzer in der Bedingung.

- [ ] **Step 1: Tests schreiben**
  - `db.rs`: `milestone_1_database_survives` (Datenbank mit Schema 1 von Hand anlegen, je eine Zeile in `users`, `invites`, `device_codes`, `devices`; `Db::open` → Version 2, jede Zeile unverändert, die neuen Tabellen leer); `newer_database_is_refused`.
  - `apps/server/tests/accounts.rs`, neu: `authenticate_does_not_wait_for_a_login` (ein Thread ruft 8-mal `login` mit falschem Passwort; währenddessen dauert jede von 50 `authenticate` unter 50 ms); `two_redeems_of_one_code_give_one_session` (zwei Threads, genau einer bekommt `Session`, der andere `ExpiredCode`).
  - `items.rs`: `new_item_gets_the_next_number` (zwei Einträge → `seq` 1 und 2; `changes(since=0)` liefert beide, `changes(since=1)` den zweiten, `next == 2`, `more == false`); `later_change_wins` / `earlier_change_is_stale_with_the_current_state`; `same_time_same_content_is_accepted_without_a_new_number`; `same_time_other_content_is_stale` (Review Focus 2); `delete_wins_over_earlier_and_loses_to_later_edit`; `deleted_item_keeps_no_data`; `clock_ahead_is_rejected` (bei `now + 24 h` angenommen, eine ms später `clock_ahead`); `child_needs_its_parent` (Kind vor Elter im Stapel → `unknown_parent`; Elter zuerst → beide angenommen); `invalid_items` (je Fall aus Regel 1); `paging` (450 Einträge, `limit = 200` → 200/200/50, `more` true/true/false); `users_are_apart` (derselbe `id` bei `alex` und `kim` sind zwei Einträge; `changes(kim)` nennt nichts von `alex`); `unknown_kind_is_kept` (`kind = "route"` wird gespeichert und geliefert); `files_of_a_deleted_tour_lose_their_item` (Tour mit Foto-Eintrag samt Datei; Tour gelöscht → die SHA des Fotos hat „ohne lebenden Eintrag seit“; Tour später wieder lebendig → geleert) (Review Focus 1).
- [ ] **Step 2:** Tests schlagen fehl. **Step 3:** Schreiben. **Step 4:** `cargo test -p zerogrid-server` vollständig grün, fmt, clippy.
- [ ] **Step 5:** Commit `Add stepwise migrations and synced items to the server`.

### Task 3: Server – Dateien der Nutzer (ohne HTTP)

**Files:**
- Create: `apps/server/src/files.rs`
- Modify: `apps/server/src/accounts.rs` (`UserRow`), `lib.rs`
- Test: `apps/server/tests/files.rs`

**Interfaces:**
- Consumes: `Db`, `Caller`, `access::allowed`, `core_sync::items::{FileState, sha_hex}`.
- Produces:

```rust
pub const MAX_FILE_BYTES: u64 = 1 << 30;
pub const KEEP_UNUSED_MS: i64 = 30 * 24 * 3600 * 1000;
pub const KEEP_INCOMING_MS: i64 = 7 * 24 * 3600 * 1000;
pub enum FilesError { Forbidden, NotFound, TooLarge, WrongOffset { received: u64 }, Incomplete { received: u64 },
                      Checksum, NoSpace, Io(std::io::Error), Db(rusqlite::Error) }
pub struct Files { /* Arc<Db>, <data> */ }
impl Files {
    pub fn new(db: Arc<Db>, data: &Path) -> Files;
    /// Begins or continues an upload. `complete` if the user has the file already.
    pub fn begin(&self, caller: &Caller, sha: [u8; 32], size: u64, now_ms: i64) -> Result<FileState, FilesError>;
    /// The `.part` file to append to at `offset`, which must be its length.
    pub fn append_target(&self, caller: &Caller, sha: [u8; 32], offset: u64) -> Result<(PathBuf, u64 /* bytes still allowed */), FilesError>;
    /// Checks size and SHA-256, moves the file in place, bumps the numbers of the items that name it.
    pub fn commit(&self, caller: &Caller, sha: [u8; 32], now_ms: i64) -> Result<(), FilesError>;
    pub fn open(&self, caller: &Caller, sha: [u8; 32]) -> Result<(std::fs::File, u64), FilesError>;
    /// Removes files without a living item for 30 days and uploads begun 7 days ago.
    pub fn cleanup(&self, now_ms: i64) -> Result<(), FilesError>;
}
// accounts.rs
pub struct UserRow { /* … */ pub used_bytes: u64 }       // sum of the user's complete files
```

**Festlegungen:**
- Ablage wie in der Spec: `<data>/files/<nutzer>/<aa>/<sha256>` und `<data>/incoming/<nutzer>/<sha256>.part` (`<nutzer>` ist die Kennung, `<aa>` die ersten zwei Hex-Zeichen). Beim Abschluss: `fsync` der Datei, `rename`, `fsync` des Ordners, erst danach die Zeile in `files`.
- `commit`: Länge kleiner als angemeldet → `Incomplete`; SHA falsch → `.part` und die Zeile in `incoming` löschen, `Checksum` (der Client beginnt diese Datei neu). Ist die Datei schon fertig, antwortet `commit` mit Ok.
- **Nach dem Abschluss bekommen alle Einträge des Nutzers, die diese SHA nennen, eine neue Nummer** (Inhalt unverändert). So erfahren die anderen Geräte über `changes`, dass die Datei jetzt da ist; es gibt dafür keinen zweiten Weg.
- Zwei Geräte desselben Nutzers laden dieselbe Datei gleichzeitig hoch: Es gibt eine `.part`; wer mit falschem `offset` kommt, bekommt `WrongOffset{received}` und setzt dort fort.
- `begin` lehnt mehr als `MAX_FILE_BYTES` mit `TooLarge` ab und meldet `NoSpace`, wenn der freie Platz (wie bei der Bibliothek ermittelt) kleiner ist als die Datei plus 1 GiB Reserve. Eine andere `size` für eine angefangene SHA verwirft die alte `.part`.
- Prüfsumme und Kopieren halten die Sperre der Datenbank nicht.
- `cleanup` löscht zuerst die Zeile, dann die Datei; eine Datei ohne Zeile unter `files/` ist nach einem Absturz harmlos und wird beim nächsten `cleanup` entfernt.

- [ ] **Step 1: Tests schreiben** (`tempfile`, Bytes direkt in die `.part` schreiben): `upload_in_two_parts_then_commit` (`begin` → 0; 10 Bytes; `begin` erneut → `received == 10`; Rest; `commit`; `open` liefert die Bytes; `begin` danach → `complete`); `commit_before_the_end_is_incomplete`; `wrong_bytes_are_refused_and_start_over` (`Checksum`, danach `begin` → `received == 0`) ; `wrong_offset_tells_how_far`; `commit_bumps_the_items_that_name_the_file` (Eintrag mit Datei, `changes` → `present == false`, `next == 1`; nach `commit` liefert `changes(since=1)` den Eintrag erneut mit `present == true`); `same_file_twice_is_stored_once` (zwei Einträge, eine SHA); `users_are_apart` (`open` und `append_target` mit dem `Caller` von `kim` auf eine SHA von `alex` → `NotFound`; dieselbe SHA von beiden hochgeladen liegt zweimal); `too_large`; `cleanup_after_thirty_days` (Eintrag löschen bei `t`; `cleanup(t + 30 d − 1)` lässt die Datei, `cleanup(t + 30 d)` entfernt Datei und Zeile; eine Datei mit lebendem Eintrag bleibt immer); `cleanup_drops_stale_incoming`; `used_bytes_in_user_rows`.
- [ ] **Step 2:** schlagen fehl. **Step 3:** Schreiben. **Step 4:** Tests grün, fmt, clippy.
- [ ] **Step 5:** Commit `Store the files of users on the server`.

### Task 4: Server – Schnittstelle, Betrieb, Doku – Ende Teil A

**Files:**
- Create: `apps/server/src/http_sync.rs`
- Modify: `apps/server/src/http.rs` (`App`, Router, Aufräumen), `lib.rs` (`RunningServer::items()`, `files()`), `ops.rs` (`user list`), `README.md`, `PLAN.md`
- Test: `apps/server/tests/http_sync.rs`, Ergänzung in `tests/cli.rs`

**Interfaces:**
- Consumes: `Items`, `Files`, die Schicht für den Gerätezugang (`require_device`, `Caller` als Extension).
- Produces (alle mit Gerätezugang; ohne `data` `404 accounts_off` wie die Konten-Routen):

| Route | Erfolg | Fehler |
|---|---|---|
| `GET /api/v1/sync/changes?since=<n>[&limit=<n>]` | `200 Changes` | `400 bad_request` |
| `POST /api/v1/sync/items` (`PushItems`) | `200 PushResult` | `400 bad_request` (kein JSON, mehr als 100 Einträge), `413` (über 8 MiB) |
| `POST /api/v1/files` (`BeginFile`) | `200 FileState` | `400 bad_request`, `413 too_large`, `507 no_space` |
| `PUT /api/v1/files/{sha256}?offset=<n>` (Bytes) | `200 {"received": n}` | `404 not_found` (nicht begonnen), `409 wrong_offset` mit `received`, `413 too_large` (mehr als angemeldet) |
| `POST /api/v1/files/{sha256}/commit` | `204` | `404 not_found`, `409 incomplete` mit `received`, `422 checksum_mismatch` |
| `GET /api/v1/files/{sha256}` | `200` oder `206` mit `Range: bytes=<n>-`, `Content-Length` | `404 not_found`, `416` |

`GET /api/v1/status` nennt zusätzlich `"sync": true`, wenn `data` gesetzt ist.

**Festlegungen:**
- `PUT` hängt an wie der Karten-Upload (vorhandene Hilfe `append`, dieselbe Wartezeit `PUT_IDLE`); kommt die Verbindung nicht zu Ende, bleiben die empfangenen Bytes, und `POST /files` nennt sie.
- `GET` streamt wie `package_file`; eine fremde oder unbekannte SHA ist `404`, nie `403`.
- Datenbank und Prüfsumme laufen in `spawn_blocking`.
- Das stündliche Aufräumen der Bibliothek (`CLEANUP_EVERY`) ruft danach `Files::cleanup`; ein Fehler dort wird protokolliert und hält die Bibliothek nicht auf.
- `user list` bekommt eine weitere Spalte: der belegte Platz als `12.3 MB` (Dezimal, eine Nachkommastelle, `0 B` ohne Dateien).
- Das Anfrageprotokoll nennt bei `files/{sha256}` den Pfad wie er ist (eine SHA ist kein Geheimnis), weiter ohne Körper und Kopfzeilen.
- `README.md`, Abschnitt „Konten“: was unter `data/files` liegt, dass der Ordner `data` als Ganzes zu sichern ist, die 30 Tage, die Spalte in `user list`. `PLAN.md` 8.2: Verweis auf Einträge und Dateien.

- [ ] **Step 1: Tests schreiben** (`http_sync.rs`, echter Server über `testing::spawn`, `ureq`): `push_then_changes`; `file_up_and_down_over_http` (begin, zwei `PUT`, commit, `GET` ganz und mit `Range: bytes=5-`); `put_without_begin_is_404`; `broken_upload_resumes` (Verbindung nach der Hälfte des Körpers schließen; `POST /files` nennt `received > 0`; Rest hochladen; commit); `corrupt_upload_is_422_and_starts_over`; `foreign_token_reaches_nothing` (mit dem Zugang von `kim`: `changes` leer, `GET`/`PUT`/`commit` einer SHA von `alex` → `404`, `push` desselben `id` ändert den Eintrag von `alex` nicht); `upload_key_is_no_device_token` (jede neue Route mit dem Upload-Schlüssel → `401`); `everything_is_off_without_data` (jede neue Route → `404 accounts_off`, `status.sync == false`); `too_many_items_and_too_large_body`; `maps_answer_while_a_file_uploads` (während ein `PUT` offen ist, antwortet `GET /catalog.json` in unter 1 s). `cli.rs`: `list_shows_used_space`.
- [ ] **Step 2:** schlagen fehl. **Step 3:** Schreiben. **Step 4:** `cargo test -p zerogrid-server` vollständig grün, kein vorhandener Test geändert; fmt, clippy.
- [ ] **Step 5: musl-Bau und Start von Hand**

```
cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl
D=$(mktemp -d); K=$(target/x86_64-unknown-linux-musl/release/zerogrid-server new-key)
printf 'library = "%s/lib"\ndata = "%s/data"\nupload_key = "%s"\nlisten = "127.0.0.1:18772"\n' "$D" "$D" "$K" > "$D/server.toml"
target/x86_64-unknown-linux-musl/release/zerogrid-server --config "$D/server.toml" &
curl -s 127.0.0.1:18772/api/v1/status
```

Erwartet: `"accounts":true,"sync":true`. Dazu einmal mit einer **Kopie** einer Datenbank aus Meilenstein 1 starten (im Wegwerf-Ordner mit dem Stand von `main` erzeugt: Server von `main` bauen, `user add alex`, beenden, dann das neue Programm auf demselben Ordner): `user list` nennt `alex` weiter. Server danach beenden.
- [ ] **Step 6:** Commit `Serve synced items and files`.

---

# Teil B: Kern

### Task 5: `core-sync` – Client für Abgleich und Dateien

**Files:**
- Create: `crates/core-sync/src/sync_client.rs`
- Modify: `crates/core-sync/src/error.rs`, `lib.rs`, `client.rs` (gemeinsame Hilfen für Anfrage und Fehler `pub(crate)`)
- Test: `crates/core-sync/tests/sync_client.rs`

**Interfaces:**
- Consumes: `items::*`, Testserver.
- Produces:

```rust
// error.rs, new variants of SyncError
    /// The server has accounts but no synchronisation (older server).
    NoSync,
    /// A device clock is more than a day ahead.
    ClockAhead,
    ChecksumMismatch, ServerFull, TooLarge,
    /// Stopped because the caller asked for it.
    Cancelled,
    /// A local file could not be read or written.
    LocalFile,
// sync_client.rs
pub const UPLOAD_CHUNK: usize = 4 << 20;
pub struct SyncClient { /* normalised address, token, ureq agent */ }   // Debug without the token
impl SyncClient {
    pub fn new(address: &str, token: &str) -> Result<SyncClient, SyncError>;
    pub fn status(&self) -> Result<Status, SyncError>;
    pub fn changes(&self, since: i64) -> Result<Changes, SyncError>;
    pub fn push(&self, items: &[Item]) -> Result<Vec<PushOutcome>, SyncError>;
    /// Uploads what the server lacks of `source` and commits. `progress(done, total)` after every chunk.
    pub fn upload(&self, sha: &[u8; 32], size: u64, source: &mut (impl Read + Seek),
                  cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<(), SyncError>;
    /// Continues `part` (its length is where to go on), checks the SHA-256 of the whole file.
    pub fn download(&self, sha: &[u8; 32], size: u64, part: &Path,
                    cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<(), SyncError>;
}
```

**Festlegungen:**
- Zeiten: Verbindung 5 s; `changes`/`push`/`status`/`commit` insgesamt 60 s; bei `PUT` und `GET` einer Datei keine Gesamtzeit, aber Abbruch, wenn 30 s lang kein Byte fließt. Keine Weiterleitungen.
- `upload`: `POST /files` → `complete` beendet sofort; sonst ab `received` Stücke von `UPLOAD_CHUNK`; `409 wrong_offset` → dort fortsetzen (höchstens dreimal je Aufruf); danach `commit`; `422` → `ChecksumMismatch`. `cancel` wird vor jedem Stück geprüft.
- `download`: `Range` ab der Länge von `part`; ist `part` länger als `size`, wird sie verworfen. `cancel` alle 64 KiB. Nach dem letzten Byte SHA über die ganze Datei; falsch → `part` löschen, `ChecksumMismatch`. Die fertige, geprüfte Datei bleibt unter `part` liegen; der Aufrufer bewegt sie.
- Zuordnung der Antworten wie in `AccountClient` (`401 unauthorized` → `SignedOut`, `403 disabled` → `Disabled`, `404 accounts_off` → `AccountsOff`, …), dazu `507` → `ServerFull`, `413` → `TooLarge`, `404` auf einer Abgleich-Route eines Servers mit Konten → `NoSync`. Eine Antwort `rejected` je Eintrag ist kein Fehler des Aufrufs.
- Kein Fehler und kein `Debug` enthält Adresse mit Zugang.

- [ ] **Step 1: Tests schreiben** (echter Testserver): `push_and_changes_round_trip`; `changes_follow_pages` (450 Einträge, drei Aufrufe); `upload_resumes_after_cancel` (10 MiB; `cancel` wird im `progress` nach dem ersten Stück gesetzt → `Cancelled`; zweiter Aufruf lädt nur den Rest – der erste `progress` des zweiten Aufrufs meldet `done >= 4 MiB`; danach `download` liefert dieselben Bytes); `upload_of_a_known_file_sends_nothing`; `download_resumes_from_the_part` (halbe `part` von Hand angelegt; die Protokollzeilen des Servers zeigen `206`); `damaged_download_is_refused` (Datei am Server im Wegwerf-Ordner von Hand verändert → `ChecksumMismatch`, `part` ist weg); `wrong_local_bytes_are_refused` (`upload` mit einer Quelle, deren Bytes nicht zur SHA passen → `ChecksumMismatch`); `signed_out_token`; `server_without_data` → `AccountsOff`; `stopped_server_is_unreachable`; `debug_hides_the_token`.
- [ ] **Step 2:** schlagen fehl. **Step 3:** Schreiben. **Step 4:** `cargo test -p core-sync` grün; fmt, clippy.
- [ ] **Step 5:** Commit `Add the sync client to core-sync`.

### Task 6: `core-sync` – Lager-Schnittstelle und Runde

**Files:**
- Create: `crates/core-sync/src/{store.rs,round.rs}`
- Modify: `crates/core-sync/src/lib.rs`
- Test: `crates/core-sync/tests/round.rs` mit `tests/common/memory_store.rs` (ein Lager im Speicher, Dateien in einem Wegwerf-Ordner)

**Interfaces:**
- Consumes: `SyncClient`, `items::*`.
- Produces:

```rust
// store.rs
pub struct StoreError(pub String);                       // never holds a secret
pub struct LocalState { pub rev: i64, /// `rev` is beyond what the server has.
                        pub changed: bool, pub updated_at_ms: i64 }
pub struct LocalItem { pub item: Item, pub rev: i64 }
pub enum Took { Done, /// The entry changed since `seen`; nothing was written.
                Changed, /// Not for this device (unknown kind or format, parent gone); nothing was written.
                Skipped, /// A deleted entry lives again; what hangs on it must be fetched anew.
                Revived }
pub struct FileJob { pub sha256: [u8; 32], pub size: u64, /// Photos and voice notes; points are small.
                     pub large: bool, /// The user asked for this file; goes over mobile data too.
                     pub force: bool }
pub trait Store {
    fn cursor(&mut self) -> Result<i64, StoreError>;
    fn set_cursor(&mut self, seq: i64) -> Result<(), StoreError>;
    fn state(&mut self, kind: &str, id: Uuid) -> Result<Option<LocalState>, StoreError>;
    /// Takes the server's state as synchronised if the entry's `rev` is still `seen` (`None`: absent).
    fn take(&mut self, item: &ServerItem, seen: Option<i64>) -> Result<Took, StoreError>;
    /// Entries with local changes, parents before children, without those in `skip`.
    fn changed(&mut self, limit: usize, skip: &HashSet<Uuid>) -> Result<Vec<LocalItem>, StoreError>;
    /// The server has `rev` of this entry; `files` tell which of its files it holds.
    fn accepted(&mut self, kind: &str, id: Uuid, rev: i64, files: &[FileRef]) -> Result<(), StoreError>;
    fn rejected(&mut self, kind: &str, id: Uuid, rev: i64, reason: &str) -> Result<(), StoreError>;
    /// Files this device holds and the server lacks, without those in `skip`.
    fn uploads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError>;
    fn open_file(&mut self, sha256: &[u8; 32]) -> Result<Box<dyn ReadSeek>, StoreError>;
    fn uploaded(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError>;
    /// The local bytes do not match (any more) or cannot be read.
    fn upload_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError>;
    /// Files this device wants and the server holds, without those in `skip`.
    fn downloads(&mut self, skip: &HashSet<[u8; 32]>) -> Result<Vec<FileJob>, StoreError>;
    /// Where a download of this file is kept until it is complete; survives a restart.
    fn part_path(&mut self, sha256: &[u8; 32]) -> Result<PathBuf, StoreError>;
    /// The checked file lies at `part_path`; the store puts it where it belongs.
    fn downloaded(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError>;
    fn download_failed(&mut self, sha256: &[u8; 32]) -> Result<(), StoreError>;
}
pub trait ReadSeek: Read + Seek + Send {}
// round.rs
pub struct Policy { /// Photos and voice notes may go now (Wi-Fi, or the switch for mobile data is on).
                    pub large_files: bool }
#[derive(Default)] pub struct Report { pub taken: u32, pub kept: u32, pub pushed: u32, pub stale: u32,
    pub rejected_clock: u32, pub uploaded: u32, pub downloaded: u32, pub held_back: u32,
    pub failed_files: u32, /// Kinds and ids of entries the round took or revived.
    pub touched: Vec<(String, Uuid)> }
pub enum RoundError { Sync(SyncError), Store(StoreError) }
pub enum Progress { Pulling, Pushing, Uploading { done: u64, total: u64 }, Downloading { done: u64, total: u64 } }
pub fn run_round(client: &SyncClient, store: &mut dyn Store, policy: Policy,
                 cancel: &AtomicBool, progress: &mut dyn FnMut(Progress)) -> Result<Report, RoundError>;
/// Rule 4: whether the server's state replaces the local one.
pub fn server_wins(local: Option<&LocalState>, remote: &Item) -> bool;
```

**Ablauf von `run_round`** (Regeln 4 bis 7 der Spec; `cancel` wird zwischen allen Schritten und je Eintragsstapel geprüft → `SyncError::Cancelled`):

1. `status()`: `accounts == false` → `AccountsOff`; `sync == false` → `NoSync`; `api != 1` → `Unsupported`.
2. **Holen:** alle Seiten ab `cursor()` in den Speicher lesen. Dann übernehmen: erst die Einträge ohne `parent`, dann die mit, jeweils nach `seq` (Review Focus 6). Je Eintrag: `state` lesen; `server_wins` (kein lokaler Stand, oder nicht `changed`, oder `remote.updated_at_ms > local.updated_at_ms`) → `take(item, seen)`; bei `Took::Changed` neu lesen und entscheiden, höchstens dreimal. Sonst zählt er als `kept`. Erst nach dem letzten Eintrag `set_cursor(next)`. Gab es ein `Revived`, wird in derselben Runde einmal ab 0 neu geholt.
3. **Eigene Einträge:** `changed(100, skip)` senden; je Antwort: `Accepted` → `accepted(…, rev, files)`; `Stale{current}` → `take(current, Some(rev))` (**die Antwort des Servers gilt**, Review Focus 2; `Took::Changed` heißt, der Nutzer hat inzwischen wieder geändert, der Eintrag bleibt für die nächste Runde); `Rejected` → `rejected(…)`, `clock_ahead` wird gezählt. Jede gesendete Kennung kommt in `skip`; wiederholen, bis `changed` leer ist.
4. **Dateien hoch:** `uploads(skip)`; `large && !policy.large_files && !force` → `held_back`, überspringen; sonst `open_file` und `client.upload`; Ok → `uploaded`; `ChecksumMismatch` oder `LocalFile` → `upload_failed`, weiter mit der nächsten; `ServerFull`, `Unreachable`, `SignedOut`, `Disabled`, `Cancelled` beenden die Runde mit Fehler. Jede SHA kommt in `skip`.
5. **Dateien holen:** `downloads(skip)`, dieselbe Regel für `large`; `client.download` nach `part_path`; Ok → `downloaded`; `ChecksumMismatch` → einmal sofort neu, danach `download_failed`; `NotFound` → `download_failed`.

Die Runde hält nie eine Sperre des Lagers über eine Netzanfrage: Das Lager wird nur über die kurzen Aufrufe oben berührt.

- [ ] **Step 1: Tests schreiben** (`round.rs`: ein echter Testserver, zwei `MemoryStore` A und B mit je eigenem Gerät desselben Nutzers; `sync(x)` ist eine Runde):
  - `new_tour_travels`: A legt Tour + Foto mit Datei an; `sync(A)`, `sync(B)` → B hat beide Einträge und die Bytes der Datei.
  - `later_change_wins_on_both`: beide ändern den Namen, B später; nach `sync(A)`, `sync(B)`, `sync(A)` steht B's Name auf beiden.
  - `delete_against_later_edit_and_back`: A löscht bei `t`, B ändert bei `t+1` → lebt auf beiden; umgekehrt → gelöscht auf beiden.
  - `same_tour_on_both_before_the_first_sync`: gleiche Kennung, verschiedene Zeit → ein Eintrag am Server, der spätere Stand auf beiden; Fotos von beiden Seiten sind auf beiden.
  - `same_time_other_content_settles` (Review Focus 2): nach höchstens drei Runden je Gerät haben beide denselben Inhalt, und eine weitere Runde meldet `pushed == 0 && taken == 0`.
  - `second_round_moves_nothing` (Spec: Schutz gegen Hin und Her): nach `sync(A)`, `sync(B)`, `sync(A)` ist der `Report` von `sync(A)` und `sync(B)` in allen Zählern 0, und die Protokollzeilen des Servers nennen in dieser Runde kein `POST /api/v1/sync/items`, kein `PUT` und kein `GET /api/v1/files/`.
  - `repeated_push_does_no_harm`: `accepted` wird im Lager einmal unterschlagen (Schalter im `MemoryStore`), der Eintrag geht nochmals hoch → angenommen, keine neue Nummer.
  - `entry_before_its_file`: `policy.large_files == false` bei A → B sieht den Eintrag, `downloads` von B ist leer, `Report::held_back == 1` bei A; danach A mit `true` → B holt die Datei in seiner nächsten Runde (die neue Nummer nach `commit` bringt sie).
  - `forced_file_goes_without_wifi`: `force` schlägt `large_files == false`.
  - `interrupted_file_resumes`: `cancel` im `progress` → `Cancelled`; nächste Runde lädt nur den Rest; der Zeiger (`cursor`) und die schon angenommenen Einträge sind nicht zurückgesetzt.
  - `damaged_local_file_does_not_loop` (Review Focus 5): die Bytes im Lager passen nicht zur SHA → `upload_failed` genau einmal aufgerufen, `failed_files == 1`, die anderen Dateien derselben Runde gehen hoch.
  - `children_arrive_before_their_parent` (Review Focus 6): A legt Tour und 3 Fotos an, `sync(A)`, benennt die Tour um, `sync(A)` (die Tour hat jetzt die höchste Nummer); ein leeres B bekommt alle vier.
  - `revived_parent_brings_its_children_back`: `MemoryStore` meldet `Revived` → die Runde holt ab 0 neu, `state` aller Kinder ist danach da.
  - `clock_ahead_is_reported`: Eintrag mit Zeit `jetzt + 48 h` → `rejected_clock == 1`, `rejected` wurde gerufen, die übrigen Einträge gingen hoch.
  - `unknown_kind_is_skipped_and_the_cursor_moves`: ein Eintrag `kind = "route"` am Server → `Skipped`, `cursor` steht danach hinter ihm.
  - `old_server_says_no_sync` (kleiner `TcpListener`, der `status` ohne `sync` und sonst `404` antwortet).
  - `round.rs` Unit: `server_wins` als Tabelle.
- [ ] **Step 2:** schlagen fehl. **Step 3:** Schreiben. **Step 4:** `cargo test -p core-sync` grün; fmt, clippy.
- [ ] **Step 5:** Commit `Add the store interface and the sync round to core-sync`.

### Task 7: `core-storage` – Migration 10 und Zugriffe für den Abgleich

**Files:**
- Create: `crates/core-storage/src/sync.rs`
- Modify: `crates/core-storage/src/migrations.rs`, `storage.rs`, `media.rs`, `scope.rs`, `accounts.rs`, `lib.rs`
- Test: `crates/core-storage/tests/sync.rs`, Migrationstest in `migrations.rs`, Ergänzung in `tests/scope.rs`

**Interfaces:**
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)] #[serde(rename_all = "snake_case")]
pub enum SyncKind { Track, Media }
pub struct SyncMark { pub rev: i64, pub synced_rev: i64, pub updated_at_ms: i64, pub deleted: bool }
/// A track as the synchronisation sees it, deleted ones included.
pub struct SyncTrack { pub id: Uuid, pub name: Option<String>, pub activity: Activity,
    pub ended_at_ms: Option<i64>, pub stats: Option<TrackStats>, pub created_at_ms: i64,
    pub updated_at_ms: i64, pub deleted: bool,
    pub sections: Vec<(Uuid, Option<Activity>, SegmentReason)> }
pub struct SyncMedia { pub record: MediaRecord, pub deleted: bool }      // `record.file` as stored
/// A file of an entry: what the server names for it and where its bytes are.
pub struct SyncFile { pub item: Uuid, pub role: String, pub sha256: [u8; 32], pub size: u64,
    pub held: bool, pub at_server: bool, /// 0 no, 1 when the network allows, 2 also over mobile data.
    pub wanted: u8, pub failed: bool }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)] #[serde(rename_all = "snake_case")]
pub enum SyncState { Synced, Waiting, Incomplete, Error }
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct SyncBacklog { pub entries: u64, pub uploads: u64, pub downloads: u64,
    /// Files neither here nor at the server yet (another device still has to upload them).
    pub elsewhere: u64, pub problems: u64 }
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Unsynced { pub tours: u64, pub media: u64, pub routes: u64, pub flights: u64 }
impl Storage {
    pub fn sync_changed(&self, limit: usize, skip: &HashSet<Uuid>) -> Result<Vec<(SyncKind, Uuid)>, StorageError>;
    pub fn sync_mark(&self, kind: SyncKind, id: Uuid) -> Result<Option<SyncMark>, StorageError>;
    pub fn sync_track(&self, id: Uuid) -> Result<SyncTrack, StorageError>;
    pub fn sync_media(&self, id: Uuid) -> Result<SyncMedia, StorageError>;
    /// Writes the server's state if the row's `rev` is still `seen`; false otherwise. Never a change.
    pub fn put_synced_track(&mut self, track: &SyncTrack, seen: Option<i64>) -> Result<PutSynced, StorageError>;
    pub fn put_synced_media(&mut self, media: &SyncMedia, seen: Option<i64>) -> Result<PutSynced, StorageError>;
    pub fn set_synced(&mut self, kind: SyncKind, id: Uuid, rev: i64) -> Result<(), StorageError>;
    /// The points of all sections, in their order; no change of `rev` or `updated_at`.
    pub fn replace_synced_points(&mut self, track: Uuid, sections: &[Vec<TrackPoint>]) -> Result<(), StorageError>;
    /// Sets the file of a medium without marking it changed.
    pub fn set_synced_media_file(&mut self, id: Uuid, file: Option<&str>) -> Result<(), StorageError>;
    pub fn sync_file(&self, item: Uuid, role: &str) -> Result<Option<SyncFile>, StorageError>;
    pub fn put_sync_file(&mut self, file: &SyncFile) -> Result<(), StorageError>;
    pub fn delete_sync_file(&mut self, item: Uuid, role: &str) -> Result<(), StorageError>;
    pub fn sync_files_by_sha(&self, sha256: &[u8; 32]) -> Result<Vec<SyncFile>, StorageError>;
    pub fn sync_uploads(&self) -> Result<Vec<SyncFile>, StorageError>;      // held, not at the server
    pub fn sync_downloads(&self) -> Result<Vec<SyncFile>, StorageError>;    // wanted, not held, at the server, not failed
    /// Wants the files of a track's media (Trail: the tour was opened), `wanted` at least `level`.
    pub fn want_track_files(&mut self, track: Uuid, level: u8) -> Result<u64, StorageError>;
    pub fn set_sync_problem(&mut self, item: Uuid, rev: i64, reason: &str) -> Result<(), StorageError>;
    /// Marks an entry changed without changing its content (`rev + 1`, time as for any change),
    /// so that it is read and sent anew.
    pub fn touch_synced(&mut self, kind: SyncKind, id: Uuid, now_ms: i64) -> Result<(), StorageError>;
    pub fn clear_failed_files(&mut self) -> Result<(), StorageError>;
    /// Entries whose time is more than a day after `now_ms` get `now_ms` and count as changed.
    pub fn restamp_future(&mut self, now_ms: i64) -> Result<u64, StorageError>;
    /// State of every synchronised track of the scope (no flights), its media included.
    pub fn sync_states(&self) -> Result<HashMap<Uuid, SyncState>, StorageError>;
    pub fn sync_backlog(&self) -> Result<SyncBacklog, StorageError>;
    /// What of the scope's owner is not at the server; all routes and flights count in this milestone.
    pub fn unsynced(&self) -> Result<Unsynced, StorageError>;
    /// Removes everything `owner` owns and the account row; returns the media files (relative paths)
    /// and the ids of the flight recordings whose files may be unused now.
    pub fn purge_owner(&mut self, owner: Uuid) -> Result<(Vec<String>, Vec<Uuid>), StorageError>;
    pub fn set_account_cursor(&mut self, user: Uuid, cursor: i64) -> Result<(), StorageError>;
    pub fn set_account_synced_at(&mut self, user: Uuid, at_ms: i64) -> Result<(), StorageError>;
}
pub enum PutSynced { Done, Changed, Revived }
```

`AccountRow` bekommt `pub last_sync_at: Option<i64>`.

**Migration 10** (nur Ergänzungen):

```sql
-- The file of a synchronised entry: what the server names for it, and whether
-- this device and the server hold its bytes. For `points` "held" means that
-- the points in track_points are those of this file.
CREATE TABLE sync_files (
    item_id BLOB NOT NULL, role TEXT NOT NULL, sha256 BLOB NOT NULL, size INTEGER NOT NULL,
    held INTEGER NOT NULL, at_server INTEGER NOT NULL, wanted INTEGER NOT NULL,
    failed INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (item_id, role)
) STRICT, WITHOUT ROWID;
CREATE INDEX sync_files_sha ON sync_files (sha256);
-- An entry the server refused at this `rev`; counts while the entry still has it.
CREATE TABLE sync_problems (
    item_id BLOB PRIMARY KEY NOT NULL, rev INTEGER NOT NULL, reason TEXT NOT NULL
) STRICT, WITHOUT ROWID;
ALTER TABLE accounts ADD COLUMN last_sync_at INTEGER;
```

**Festlegungen:**
- Alles folgt dem Blick (`Scope`) wie die übrigen Methoden: Zeilen eines anderen Besitzers verhalten sich wie nicht vorhanden; bei `Nobody` und `Unowned` sind die Listen leer. `sync_files` und `sync_problems` gehören dem Besitzer des Tracks ihres Eintrags.
- **Was als geändert gilt** (`sync_changed`): fertige Tracks (`state = finished`) mit `activity != 'flight'` und `rev > synced_rev`, gelöschte eingeschlossen; danach Medien solcher Tracks mit `rev > synced_rev`, **aber keine Medien eines gelöschten Tracks** (sie gelten als mit gelöscht und gehen nicht einzeln hoch, Review Focus 1). Tracks vor Medien, je nach `updated_at`. Ein Eintrag mit einer Zeile in `sync_problems` für sein jetziges `rev` wird ausgelassen, wenn der Grund `invalid` oder `missing_file` ist (er käme nie durch); bei jedem anderen Grund (`clock_ahead`, `unknown_parent`) kommt er wieder.
- **Zeit einer lokalen Änderung** (Review Focus 3a): Jede vorhandene Anweisung, die `rev` von `tracks` oder `track_media` erhöht, setzt `updated_at = MAX(<jetzt>, updated_at + 1)`, auch `delete_track`/`delete_media` (dort bleibt `deleted_at` die übergebene Zeit) und `set_media_original_name` (setzt bisher keine Zeit). An einer Stelle umsetzen (ein SQL-Baustein), nicht je Anweisung neu.
- **`put_synced_track`:** unbekannte Kennung → anlegen (Besitzer des Blicks, `state = finished`, Abschnitte ohne Punkte), `rev = synced_rev = 1`. Vorhanden und `rev == seen` → alle Spalten des Inhalts und `updated_at` überschreiben, `synced_rev = rev` (das `rev` selbst bleibt). Abschnitte: die genannten in der genannten Reihenfolge; ein Abschnitt, den es nicht mehr gibt, verliert seine Punkte, und Medien dort bekommen `segment_id = NULL` **ohne** Änderung von `rev`. `deleted == true` setzt `deleted_at = updated_at_ms` und lässt die Medien-Zeilen, wie sie sind. War die Zeile gelöscht und der neue Stand lebt → `deleted_at = NULL`, und alle Medien, deren `deleted_at` gleich dem alten `deleted_at` des Tracks ist, leben wieder (`deleted_at = NULL`, `synced_rev = rev`); Ergebnis `Revived`. Kennung bei einem anderen Besitzer → `StorageError::OtherOwner`.
- **`put_synced_media`:** der Track muss im Blick vorhanden sein (auch gelöscht), sonst `StorageError::NotFound`; ein unbekannter Abschnitt wird zu `NULL`. Die Spalte `file` wird hier nicht angefasst.
- `set_synced(kind, id, rev)` setzt `synced_rev = MIN(rev, <jetziges rev>)` und löscht die Zeile in `sync_problems`.
- **Zustand je Tour** (`sync_states`), der schlechteste gewinnt in dieser Reihenfolge: `Error` (Problem am jetzigen `rev` oder eine Datei `failed`) > `Waiting` (Track oder ein lebendes Medium `rev > synced_rev`, oder eine Datei `held` und nicht `at_server`) > `Incomplete` (eine Datei nicht `held` und `wanted > 0`, oder weder `held` noch `at_server`) > `Synced`. Dateien mit `wanted == 0`, die am Server liegen, zählen als vollständig (Trail hält sie absichtlich nicht).
- `restamp_future` betrifft nur Zeilen mit `rev > synced_rev` und setzt `updated_at = now_ms`, `rev = rev + 1`, bei gelöschten auch `deleted_at`.
- `purge_owner` läuft in einer Transaktion über alle Tabellen mit Besitzer und was daran hängt (Abschnitte, Punkte, Medien, Flugbuch, `flight_apart`, `sync_files`, `sync_problems`, `transfer_sent`, `transfer_declined` der Touren), zuletzt die Zeile in `accounts`. Zeilen anderer Besitzer und ohne Besitzer bleiben.

- [ ] **Step 1: Tests schreiben**
  - `migrations.rs` `migration_10_only_adds`: wie `migration_9_only_adds`, Ausgangsstand Schema 9 mit je einer Zeile in `tracks`, `track_media`, `accounts`; danach Version 10, alte Zeilen unverändert (bei `accounts` hängt der Vergleich `,Null` an), neu sind nur die zwei Tabellen, der Index und die Spalte.
  - `tests/sync.rs`: `changed_lists_finished_tours_and_their_media` (laufende Aufzeichnung und ihr Foto nicht; Flug nicht; nach `set_synced` leer; nach `rename_track` wieder der Track); `media_of_a_deleted_tour_are_not_listed` (nach `delete_track`: nur der Track); `taking_is_no_change` (nach `put_synced_track`/`put_synced_media`/`replace_synced_points`/`set_synced_media_file` ist `sync_changed` leer und `rev` wie zuvor); `put_refuses_a_row_that_moved` (`seen` veraltet → `Changed`, Zeile unverändert); `put_creates_with_sections_and_no_points`; `put_replaces_sections` (Abschnitt fällt weg → seine Punkte weg, sein Foto am ganzen Track, `sync_changed` leer); `remote_delete_keeps_media_rows_and_revive_brings_them_back` (Review Focus 1: Track mit zwei Fotos, lokal `delete_track` bei `t`; `put_synced_track(lebend, später)` → `Revived`, `list_media` nennt beide, `sync_changed` leer; ein Foto, das **vor** der Tour einzeln gelöscht wurde, bleibt gelöscht); `local_edit_is_always_later` (Review Focus 3a: Stand mit `updated_at = 10_000` übernommen, `rename_track(…, now_ms = 5_000)` → `updated_at == 10_001`); `restamp_future_only_touches_unsynced` (Review Focus 3b); `set_synced_keeps_a_newer_change` (`rev` 3, `set_synced(…, 2)` → weiter geändert); `states` (Tabelle: je Zeile eine Lage von `rev`/`synced_rev`/Dateien/Problem und der erwartete `SyncState`, darunter „Datei `wanted == 0` am Server → `Synced`“ und „weder hier noch am Server → `Incomplete`“); `backlog_counts`; `want_track_files_raises_only`; `unsynced_counts_routes_and_flights_whole`; `purge_owner_removes_one_owner` (zwei Besitzer und „ohne“ mit je Track, Foto, Route, Flug mit Aufzeichnung, gekoppeltem Gerät, `sync_files`; danach ist von `A` nichts mehr in irgendeiner Tabelle – Zählung je Tabelle – und `B` und „ohne“ sind Zeile für Zeile unverändert; die Rückgabe nennt die Mediendatei von `A`).
  - `tests/scope.rs`: je ein Fall für die neuen Lese- und Listenmethoden (fremde Kennung wie unbekannt, fremde Zeile danach unverändert).
- [ ] **Step 2:** `cargo test -p core-storage` – neue Tests schlagen fehl.
- [ ] **Step 3:** Schreiben. **Step 4:** `cargo test -p core-storage` und `cargo test` für den Workspace grün (ein vorhandener Test, der eine genaue `updated_at` nach einer Änderung prüft, darf nur dann angepasst werden, wenn er die neue Regel „mindestens eins später“ verletzt; im Bericht nennen). fmt, clippy.
- [ ] **Step 5:** Commit `Add the sync state of entries and files to the storage`.

### Task 8: `core-app` – das Lager auf `core-storage`

**Files:**
- Create: `crates/core-app/src/sync/{mod.rs,store.rs}`
- Modify: `crates/core-app/src/lib.rs`, `media.rs` (`MediaDetail`), `app.rs` (`delete_track`), `package.rs`/`transfer/*` nur falls eine fehlende Datei dort heute ein Fehler wäre
- Test: `crates/core-app/tests/sync_store.rs` (zwei `App` in Wegwerf-Ordnern, echter Testserver, Runden von Hand über `core_sync::round::run_round`)

**Interfaces:**
- Consumes: `core_sync::{store::*, round::*, items::*, content::*, points::*}`, alles aus Aufgabe 7, `Shared::inner_as`.
- Produces:

```rust
// sync/store.rs
/// The entries of one account as a `core_sync::Store`. Every call takes the lock of the app
/// for itself and sees `Scope::Owner(user)`, whoever is signed in meanwhile.
pub(crate) struct AppStore { /* Arc<Shared>, user: Uuid, fetch_all: bool */ }
impl AppStore { pub(crate) fn new(shared: Arc<Shared>, user: Uuid, fetch_all: bool) -> AppStore; }
impl core_sync::store::Store for AppStore { /* … */ }
// media.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] #[serde(rename_all = "snake_case")]
pub enum FileState { /// No file belongs to it, or it is here.
                     Here, /// Will come by itself.
                     Fetching, /// Lies at the server; this device fetches it when asked.
                     OnDemand, /// No device has uploaded it yet.
                     NotUploaded, /// Should be here and is not.
                     Missing }
pub struct MediaDetail { /* … */ pub file_state: FileState }
// error.rs
AppError::NotFetchedYet        // the points of this tour are not on this device yet
```

**Festlegungen:**
- `fetch_all` ist `true` für Base und `false` für Trail (`AppKind`).
- **Eintrag aus einer Zeile** (`changed`): Track → `TrackData` mit `TRACK_FORMAT`, Datei `points` aus `encode_points` der Abschnitte in ihrer Reihenfolge (SHA und Größe werden bei jedem Aufruf neu gerechnet und in `sync_files` abgelegt: `held = 1`, `at_server` bleibt, wenn die SHA gleich ist, sonst `0`). Medium → `MediaData` mit `MEDIA_FORMAT`, `parent` = Track; Datei `file`: liegt `record.file` vor, wird sie gehasht (Ergebnis in `sync_files`, `held = 1`); liegt keine vor, aber `sync_files` nennt eine nicht gehaltene (`held == 0`), wird **diese** genannt (Review Focus 4); sonst keine. Gelöschte Zeile → `deleted: true`, `data: null`, keine Dateien. Vor dem Auflisten läuft `restamp_future(now_ms())`.
- Lässt sich eine Mediendatei nicht lesen (fehlt auf der Platte), geht der Eintrag ohne Dateiangabe **nicht** hoch: Er bekommt ein Problem `missing_file` und wird übersprungen, bis sich sein `rev` ändert; `FileState::Missing`.
- **`take`:** `kind` weder `track` noch `media`, oder `format` höher als bekannt → `Skipped`. Track mit `activity == flight` → `Skipped`. Medium, dessen Track lokal fehlt → `Skipped`. Sonst `put_synced_*`; danach die Dateien des Eintrags mit `sync_files` abgleichen: gleiche SHA wie gehalten → nur `at_server` übernehmen; andere oder neue SHA → `held = 0`, `at_server = present`, `wanted` = `1` für `points` immer, für `file` `1` bei `fetch_all`, sonst `0` (ein höheres vorhandenes `wanted` bleibt); nennt der Eintrag keine Datei mehr → Zeile und lokale Datei weg, `file = NULL`. Ein gelöschter Track: seine Mediendateien, sein Paket (`delete_package`) und `transfer_sent` werden entfernt wie in `App::delete_track`, `sync_files` der Medien auf `held = 0`. `Revived` wird durchgereicht.
- **`downloaded`:** Rolle `points` → `decode_points`, Zahl der Abschnitte muss zu den gespeicherten passen (sonst `download_failed`), `replace_synced_points`, `held = 1`, Teil-Datei löschen. Rolle `file` → nach `media/<id>.<ext>` bewegen (Regel für belegte Namen wie in `tour_import::place`), `set_synced_media_file`, `held = 1`. Nennen mehrere Einträge dieselbe SHA, bekommt jeder seine Kopie.
- **`upload_failed`:** die Zeile in `sync_files` löschen und den Eintrag mit `touch_synced` als geändert markieren, damit die nächste Runde neu hasht (Review Focus 5). In derselben Runde wird die Datei nicht noch einmal versucht (`skip` der Runde).
- `part_path`: `<Datenordner>/sync/<sha256>.part`. `open_file` für `points` liefert die frisch kodierten Bytes aus dem Speicher.
- Lokales `App::delete_track` löscht die Mediendateien wie heute und setzt deren `sync_files` auf `held = 0`.
- Export, GPX und direktes Senden an Base lassen ein Foto ohne lokale Datei aus, wie heute eines, dessen Datei fehlt; kein Fehler (Review Focus 4). Eine Tour ohne geholte Punkte lässt sich öffnen (leere Linie); Export und Senden lehnen sie mit `AppError::NotFetchedYet` ab.
- `FileState` je Medium: aus `record.file` und `sync_files` nach der Tabelle im Kommentar oben (`Fetching`: `wanted > 0`, nicht `held`, `at_server`; `OnDemand`: `wanted == 0`, `at_server`; `NotUploaded`: weder `held` noch `at_server`).

- [ ] **Step 1: Tests schreiben** (`sync_store.rs`; Hilfsfunktion `round(app)` baut `AppStore` und ruft `run_round`):
  - `tour_with_photo_and_note_arrives_whole`: A (Trail) zeichnet über `handle_fix` eine Tour mit zwei Abschnitten auf, fügt Foto und Textnotiz hinzu, beendet; `round(A)`, `round(B)` (Base) → `track_detail` in B: gleiche Kennung, Name, Aktivität, `stats` gleich (Feld für Feld), gleiche Punkte in beiden Abschnitten (`load_track` Feld für Feld), Foto am selben Abschnitt mit Datei unter `media/<id>.jpg` und gleichen Bytes, Notiz mit Text.
  - `rename_and_note_travel_back`: B benennt um und ändert den Text der Notiz; Runden → A zeigt beides; die Punkte wurden nicht erneut übertragen (Protokoll des Servers: kein `PUT`, kein `GET /api/v1/files/`).
  - `taking_does_not_bounce`: nach drei Runden A/B/A sind `sync_backlog()` beider `{0,0,0,0,0}` und die nächste Runde beider meldet in allen Zählern 0, obwohl B ein Höhenmodell hat und A keines (Regel 5; Region im Wegwerf-Ordner wie in `tests/track_elevation.rs`).
  - `deleted_here_renamed_there_keeps_the_photos` (Review Focus 1): A löscht die Tour, B benennt sie danach um; Runden → auf A und B lebt die Tour mit Foto und Notiz, die Datei des Fotos liegt auf A wieder vor.
  - `deleted_tour_goes_everywhere`: A löscht, Runden → in B aus `list_tracks` weg, die Mediendatei in B gelöscht.
  - `trail_fetches_photos_on_demand`: Foto in B (Base) hinzugefügt; Runden → in A `file_state == OnDemand`, keine Datei; `want_track_files(track, 1)` und Runde → Datei da, `Here`.
  - `editing_a_photo_without_its_file_keeps_the_file` (Review Focus 4): in A (Datei nicht geholt) den Text des Fotos ändern; Runden → am Server nennt der Eintrag die Datei weiter, B hat Text **und** Datei.
  - `photo_file_gone_from_disk`: Datei von Hand gelöscht, bevor sie hochging → Problem `missing_file`, `FileState::Missing`, Tour `SyncState::Error`, die Tour selbst und die übrigen Fotos gehen hoch.
  - `file_changed_after_hashing` (Review Focus 5): Datei nach `changed` überschrieben → eine Runde meldet `failed_files == 1`, die nächste lädt die neue Datei hoch, danach `Synced`.
  - `clock_was_ahead_while_recording` (Review Focus 3b): Tour mit `updated_at` ein Jahr voraus (über die Datenbank im Test gesetzt) → nach einer Runde am Server mit einer Zeit nahe jetzt.
  - `flights_and_running_recordings_stay_home`: ein Flug in B und eine laufende Aufzeichnung in A → der Server hat nach den Runden keinen Eintrag dafür; `sync_states` nennt den Flug nicht.
  - `same_tour_sent_directly_and_synced` (Spec „erscheint doppelt“): A sendet die Tour direkt an B (vorhandener Weg aus `tests/receive_import.rs`), dann Runden beider → eine Tour in B, eine am Server, Fotos einmal.
  - `store_ignores_who_is_signed_in`: `AppStore` für `alex`, während in B `kim` entsperrt ist → `take` legt die Tour bei `alex` an; `kim` sieht sie nicht.
  - `export_and_send_skip_a_photo_that_is_not_here`; `tour_without_points_opens_but_does_not_export`.
- [ ] **Step 2:** schlagen fehl. **Step 3:** Schreiben. **Step 4:** `cargo test -p core-app` und `cargo test` grün; fmt, clippy.
- [ ] **Step 5:** Commit `Bind the sync round to the app's storage`.

### Task 9: `core-app` – Läufer, Stand, Auslöser, Konto entfernen

**Files:**
- Create: `crates/core-app/src/sync/{runner.rs,status.rs}`
- Modify: `crates/core-app/src/sync/mod.rs`, `app.rs` (`AppListener`, `Shared`, Auslöser, `Drop`), `accounts.rs`, `media.rs`, `photos.rs`, `tour_import.rs`, `receive/import.rs`, `error.rs`, `lib.rs`
- Test: `crates/core-app/tests/sync_runner.rs`

**Interfaces:**
- Consumes: Aufgabe 6 bis 8, `App::access`-Logik aus `accounts.rs`.
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)] #[serde(rename_all = "snake_case")]
pub enum SyncPhase { /// No account is open, or it has no access.
                     Off, Idle, Running, /// The last round failed; the next one is scheduled.
                     Retrying }
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)] #[serde(rename_all = "snake_case")]
pub enum SyncProblem { Unreachable, NotAServer, NoSync, NoServerAddress, OtherServer, SignedOut, Disabled,
                       Clock, ServerFull, DeviceFull, Unsupported, Internal }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SyncStatus { pub phase: SyncPhase, pub last_ok_ms: Option<i64>, pub problem: Option<SyncProblem>,
    pub backlog: SyncBacklog, /// Photos and voice notes that wait for Wi-Fi.
    pub held_back: u64 }
pub trait AppListener { /* … */
    /// The state of the synchronisation changed. Called without any lock held.
    fn on_sync(&self, _status: &SyncStatus) {}
    /// A round took these tours from the server (changed, new, deleted or files arrived).
    fn on_sync_tours(&self, _tracks: &[Uuid]) {} }
impl App {
    pub fn sync_status(&self) -> Result<SyncStatus, AppError>;
    pub fn sync_states(&self) -> Result<HashMap<Uuid, SyncState>, AppError>;
    /// A round as soon as possible; also retries files that failed.
    pub fn sync_now(&self);
    /// Trail: the app is in the foreground (again); rounds may run.
    pub fn sync_resume(&self);
    /// Trail: the app leaves the foreground; a running round stops at the next step.
    pub fn sync_pause(&self);
    /// Trail: whether the connection is free of charge (Wi-Fi). Base never calls it (always true).
    pub fn sync_set_unmetered(&self, unmetered: bool);
    pub fn sync_mobile_data(&self) -> Result<bool, AppError>;           // setting `sync.mobile_data`, default false
    pub fn set_sync_mobile_data(&self, on: bool) -> Result<(), AppError>;
    /// Trail: the tour was opened; its photos and voice notes are wanted. `force`: also over mobile data.
    pub fn sync_fetch_track(&self, track: Uuid, force: bool) -> Result<(), AppError>;
    pub fn sync_fetch_media(&self, media: Uuid) -> Result<(), AppError>;  // "Jetzt laden", always forced
    /// What of the open account is not at the server yet.
    pub fn account_unsynced(&self) -> Result<Unsynced, AppError>;
    /// Removes the open account with everything it owns from this device and signs the device out
    /// at the server (best effort). Afterwards nobody is signed in.
    pub fn remove_account_from_device(&self) -> Result<(), AppError>;
}
```

`sign_out_device` bekommt den Parameter `keep_entries: bool`; `false` ruft nach dem Abmelden `remove_account_from_device`-Logik. Einen Fehler „Abgleich läuft“ gibt es nicht: Entfernen und Abmelden brechen eine laufende Runde selbst ab.

**Festlegungen:**
- **Ein Thread je `App`**, beim ersten Anlass gestartet, in `Drop` beendet und abgewartet. Er wartet auf: Anstoß (`sync_now`, lokale Änderung, `sync_resume`, Wechsel des Blicks), die regelmäßige Zeit (5 min seit dem Ende der letzten Runde) oder die Wiederholung nach einem Fehler (30 s, verdoppelt bis 15 min; `sync_now` und ein Wechsel des Kontos setzen sie zurück).
- **Eine Runde läuft nur**, wenn der Blick `Owner(user)` ist, das Konto einen Zugang hat, die eingestellte Adresse (`account_server`) gleich der des Kontos ist (sonst `OtherServer` bzw. `NoServerAddress`, **ohne** Anfrage, Review Focus aus Meilenstein 1) und – in Trail – die App im Vordergrund ist. Für Base gilt `sync_resume` als immer gegeben.
- Zu Beginn jeder Runde: Konto, Zugang und Adresse neu lesen; `Policy.large_files = unmetered || sync_mobile_data`.
- **Abbruch** (Review Focus 7): `lock`, `unlock` eines anderen Kontos, `sign_out_device`, `remove_account_from_device`, `sync_pause` und `Drop` setzen das `cancel` der laufenden Runde und warten höchstens 5 s auf ihr Ende (`sync_pause` wartet nicht). Der `AppStore` einer abgebrochenen Runde schreibt weiter nur unter seinem eigenen Besitzer; nach dem Entfernen eines Kontos lehnt er jeden Aufruf ab (Prüfung „Konto gibt es noch“ in jedem Aufruf, in derselben Sperre wie das Schreiben).
- **Auslöser „lokale Änderung“** (3 s nach der letzten, zusammengefasst): `stop_recording`, `finish_interrupted`, `rename_track`, `delete_track`, `set_track_activity`, `set_section_activity`, `import_gpx`, `import_tour`, alle Medien-Methoden, die schreiben (`add_*`, `set_media_*`, `delete_media*`, `add_photo_file`), und der Abschluss eines direkten Empfangs. Was dabei fehlt, holt die regelmäßige Runde nach.
- **Ergebnis einer Runde:** Ok → `set_account_synced_at`, `problem = None` (oder `Clock`, wenn `rejected_clock > 0`), `on_sync_tours` mit den Touren aus `Report::touched` (Medien auf ihre Tour abgebildet, ohne Doppelte; nur wenn nicht leer). `SignedOut` → Zugang löschen wie `App::refused`, `phase = Off`, `problem = SignedOut`. `Disabled` → `problem`, keine Wiederholung bis zum nächsten Anstoß. `Cancelled` → kein Problem. Voller Datenträger beim Schreiben (`StorageError::is_full` oder `ENOSPC` beim Download) → `DeviceFull`. Alles andere → `Retrying` mit dem passenden `SyncProblem`.
- `on_sync` wird bei jedem Wechsel von `phase` oder `problem` und am Ende jeder Runde gerufen, ohne gehaltene Sperre; während einer Runde höchstens alle 500 ms mit frischem `backlog`.
- `sync_now` ruft vorher `clear_failed_files`.
- **`remove_account_from_device`:** nicht während einer Aufzeichnung (`RecordingActive`); Runde abbrechen; Gerät am Server abmelden (best effort, nur an die Adresse des Kontos); `purge_owner`; Mediendateien, Pakete, unbenutzte Flugdateien (vorhandene Hilfen `remove_media_files`, `delete_package`, `files::remove_unused`) und `sync/*.part` löschen; Blick `Nobody`, oder `Unowned`, wenn kein Konto mehr auf dem Gerät ist. Danach lässt sich in Trail ein anderes Konto anmelden (`OtherAccountOnDevice` entfällt, weil keine Zeile mehr da ist).

- [ ] **Step 1: Tests schreiben** (`sync_runner.rs`; echter Testserver; ein Listener, der `on_sync` und `on_sync_tours` sammelt; warten mit Frist statt `sleep`):
  - `finished_tour_goes_up_by_itself`: Tour beenden → innerhalb von 10 s hat der Server den Eintrag, `sync_status().phase == Idle`, `last_ok_ms` gesetzt, `sync_states()[tour] == Synced`.
  - `change_on_the_other_device_is_announced`: zweites `App` benennt um, `sync_now` auf beiden → `on_sync_tours` des ersten nennt die Tour.
  - `no_round_without_account_or_when_locked`: ohne Konto `phase == Off`, der Server sieht keine Anfrage; nach `lock` ebenso.
  - `other_server_address_gets_no_token`: Adresse auf einen zweiten Testserver gestellt → `problem == OtherServer`, dessen Protokoll enthält keine Anfrage an `/api/v1/sync` oder `/api/v1/files`.
  - `unreachable_server_retries_and_recovers`: Server gestoppt → `Retrying`/`Unreachable`; neuer Server auf demselben Ordner und Port, `sync_now` → `Idle`, Tour oben.
  - `signed_out_at_the_server`: Gerät von einem zweiten Client entfernt → `problem == SignedOut`, `accounts().current.connected == false`, keine weitere Anfrage mit dem alten Zugang.
  - `lock_stops_a_running_round` (Review Focus 7): 20 MiB Datei, `lock()` während des Uploads kehrt in unter 6 s zurück; danach `unlock` → die nächste Runde lädt nur den Rest, nichts liegt unter einem anderen Besitzer.
  - `pause_and_resume` (Trail): nach `sync_pause` keine Anfrage mehr, `sync_resume` stößt eine Runde an.
  - `photos_wait_for_wifi`: Trail, `sync_set_unmetered(false)` → Tour und Notiz am Server, Foto-Eintrag am Server mit `present == false`, `held_back == 1`, Zustand der Tour `Waiting`; `set_sync_mobile_data(true)` → Datei oben.
  - `fetch_track_brings_the_photos` und `fetch_media_forces_over_mobile_data`.
  - `wrong_clock_is_told` (Review Focus 3c): die Uhr der App über einen Test-Schalter zwei Tage vorgestellt, dann eine Tour umbenennen → `problem == Clock`, Tour `Error`, die Tour ist lokal unverändert da; Uhr zurück, `sync_now` → die Tour geht hoch, `problem == None`.
  - `remove_account_names_and_removes`: `account_unsynced()` nennt eine noch nicht hochgeladene Tour, alle Routen und Flüge; `remove_account_from_device` → `accounts().state == NoAccounts`, `list_tracks` leer, Mediendateien weg, das Gerät fehlt in der Geräteliste des Servers; die Tour eines zweiten Kontos auf demselben Gerät (Base) ist unberührt.
  - `trail_can_switch_accounts_after_removal`: `sign_out_device(false)`, dann meldet sich `kim` an und bekommt nur eigene Touren.
  - `sign_out_keeping_entries_still_refuses_another_account` (Verhalten aus Meilenstein 1 bleibt).
  - `maps_download_runs_during_a_round` (Spec „Das Laden von Karten hängt“): ein Regionen-Download aus `tests/regions_server.rs` wird fertig, während ein 20-MiB-Upload läuft.
- [ ] **Step 2:** schlagen fehl. **Step 3:** Schreiben. **Step 4:** `cargo test -p core-app` und `cargo test` grün (auch dreimal hintereinander: keine Abhängigkeit von Zeiten); `cargo check -p core-app --target aarch64-apple-ios`, falls das Ziel hier baut, sonst im Bericht nennen; fmt, clippy.
- [ ] **Step 5:** Commit `Run the synchronisation by itself and remove accounts from a device`.

---

# Teil C: Base

### Task 10: Base – Kommandos und Ereignisse

**Files:**
- Create: `apps/base/src-tauri/src/sync.rs`
- Modify: `apps/base/src-tauri/src/main.rs`, `events.rs`, `account.rs`, `tours.rs`, `media.rs`, `error.rs`
- Test: Unit-Tests in `sync.rs` und `account.rs`

**Interfaces:**
- Consumes: Aufgabe 9.
- Produces:

| Kommando | Parameter | Ergebnis |
|---|---|---|
| `sync_status` | – | `SyncStatus` |
| `sync_now` | – | – |
| `sync_states` | – | `{ [trackId]: "synced" \| "waiting" \| "incomplete" \| "error" }` |
| `account_unsynced` | – | `Unsynced` |
| `account_remove` | `password` | – |

Ereignisse: `sync:status` (`SyncStatus`), `sync:tours` (`{ tracks: string[] }`). Die vorhandene Antwort mit den Medien einer Tour trägt je Medium `file_state`.

**Festlegungen:**
- `account_remove` prüft das Passwort zuerst wie `account_unlock` (dieselben Fehlercodes); erst danach wird entfernt. Danach geht `account-changed` mit dem neuen Überblick hinaus.
- Fehlercodes: `not_fetched_yet` für `AppError::NotFetchedYet`; `every_app_error_has_a_code` deckt ihn ab.
- `sync:tours` für Touren eines anderen als des angemeldeten Kontos gibt es nicht (der Läufer gleicht nur das angemeldete ab); `events.rs` reicht das Ereignis unverändert weiter.
- Base ruft nie `sync_set_unmetered` und `sync_pause`.
- Beim Schließen von Base (`close.rs`) wird die laufende Runde über `Drop` beendet; das Schließen wartet darauf höchstens 5 s.

- [ ] **Step 1:** Unit-Tests: `status_serialises_in_snake_case` (`{"phase":"retrying","problem":"unreachable",…}`); `remove_needs_the_password`; Erweiterung von `every_app_error_has_a_code`.
- [ ] **Step 2:** Schreiben; Kommandos in `generate_handler!`. **Step 3:** `cargo test`, fmt, clippy; Base mit Wegwerf-Ordner starten: startet ohne Konto wie bisher.
- [ ] **Step 4:** Commit `Add sync commands and events to Base`.

### Task 11: Base – Stand, Zeichen, Konto entfernen, Selbsttest – Ende Teil C

**Files:**
- Create: `apps/base/ui/src/sync.ts`, `apps/base/ui/src/sync-selftest.ts`
- Modify: `apps/base/ui/src/account.ts`, `tours.ts`, `photos.ts`, `notes.ts`, `api.ts`, `main.ts`, `style.css`, `icons.ts`, `i18n/de.ts`, `diagnostics.ts`, `apps/base/src-tauri/src/selftest.rs`, `README.md`

**Interfaces:**
- Consumes: Kommandos und Ereignisse aus Aufgabe 10.
- Produces: `export class SyncStatusLine { constructor(host: HTMLElement); refresh(): Promise<void> }`; `export function syncStatusText(s: SyncStatus, now?: number): string`; `export function syncBadge(state: SyncState | undefined): HTMLElement | null`.

**Oberfläche:**
- **Abschnitt „Konto“**, unter der Zeile mit Name und Server: Zeile `sync-status` und Knopf `sync-now` „Jetzt abgleichen“ (während `running` ausgegraut). Texte:
  - `idle` ohne Rückstand: „✓ abgeglichen {relativ}“ (`relativeTime`, „gerade eben“ unter einer Minute); ohne `last_ok_ms`: „Noch nicht abgeglichen“.
  - `running`: „Abgleich läuft …“
  - Rückstand (zweite Zeile `sync-backlog`, Teile mit 0 entfallen, durch „ · “ getrennt): „{n} Änderungen werden hochgeladen“ · „{n} Dateien werden hochgeladen“ · „{n} Dateien werden noch geholt“ · „{n} Dateien fehlen noch (auf einem anderen Gerät noch nicht hochgeladen)“.
  - Probleme: `unreachable` „Server nicht erreichbar – nächster Versuch von selbst“ · `not_a_server` „Unter dieser Adresse antwortet kein ZeroGrid-Server“ · `no_sync`/`unsupported` „Der Server ist zu alt für den Abgleich. Bitte den Server aktualisieren.“ · `no_server_address` „Keine Serveradresse eingestellt“ · `other_server` „Dieses Konto gehört zu einem anderen Server. Kein Abgleich.“ · `signed_out` „Dieses Gerät wurde am Server abgemeldet. Bitte neu anmelden.“ · `disabled` „Dieses Konto ist gesperrt.“ · `clock` „Bitte Datum und Uhrzeit des Geräts prüfen“ · `server_full` „Der Server hat keinen Platz mehr“ · `device_full` „Auf diesem Rechner ist kein Platz mehr“ · `internal` „Abgleich fehlgeschlagen“.
- **Tourliste:** je Tour ein kleines Zeichen `tour-sync` rechts in der Zeile, mit Tooltip: `synced` Haken „Am Server“ · `waiting` Pfeil nach oben „Wird hochgeladen“ · `incomplete` Wolke mit Pfeil „Dateien noch nicht vollständig“ · `error` Ausrufezeichen „Abgleich fehlgeschlagen – siehe Konto“. Ohne Konto und bei Flügen kein Zeichen. Die Zeichen kommen aus einem Aufruf `sync_states` je Aktualisierung der Liste, nicht je Zeile.
- **Nach `sync:tours`:** die Liste lädt neu, ohne die Auswahl, die Scrollposition und den Filter zu verlieren; eine Meldung gibt es nicht. Ist eine genannte Tour offen, lädt ihre Ansicht neu (Name, Statistik, Karte, Fotos) – **außer** dem Feld, in dem der Nutzer gerade schreibt (Notiz in `notes.ts`, Umbenennen in `renames.ts`): Dessen Inhalt bleibt, und sein Speichern gilt als die spätere Änderung. Wurde die offene Tour gelöscht, schließt sich ihre Ansicht mit dem Hinweis „Diese Tour wurde auf einem anderen Gerät gelöscht.“
- **Fotos:** `fetching` zeigt einen Platzhalter „Foto wird geholt …“, `not_uploaded` „Foto noch nicht hochgeladen“, `missing` „Datei fehlt auf diesem Rechner“; Text und Ort des Fotos sind wie sonst bedienbar. Das Fotofenster öffnet für diese nicht.
- **„Dieses Konto von diesem Rechner entfernen“** (`account-remove`, im Abschnitt „Konto“ neben „Passwort ändern“): Dialog mit Passwortfeld. Text: „Alle Touren, Routen und Flüge von ‚{Name}‘ werden von diesem Rechner gelöscht. Was am Server liegt, bleibt dort.“ Ist `account_unsynced` nicht leer, darüber in Warnfarbe: „Noch nicht am Server: {t} Touren, {m} Fotos und Notizen, {r} Routen, {f} Flüge. Sie gehen dabei verloren.“ (Teile mit 0 entfallen; Routen und Flüge mit dem Zusatz „(werden noch nicht abgeglichen)“). Knöpfe „Entfernen“ und „Abbrechen“; „Entfernen“ ist erst mit Passwort aktiv.
- Export und Senden einer Tour ohne geholte Punkte: Meldung „Diese Tour ist noch nicht vollständig geholt.“ (`not_fetched_yet`).

**Selbsttest** `OUTDOOR_SELFTEST_SYNC=<Adresse>` mit `OUTDOOR_SELFTEST_SYNC_CODE=<Einladung für alex>`:
- Nur mit Wegwerf-Ordnern (`asks_for_folders`). `selftest.rs` hält ein **zweites Gerät** bereit: ein zweites `core_app::App` (als `Trail`) in einem eigenen Wegwerf-Ordner, das sich nach Schritt 1 mit dem im Test getippten Passwort am selben Konto anmeldet; die Oberfläche steuert es über zwei nur im Selbsttest vorhandene Kommandos `selftest_peer` (`{ op: "record_tour" | "rename" | "add_photo" | "delete" | "state", … }`).
- Ablauf mit echten Maus- und Tastatureingaben: (1) Adresse eintragen, Einladung einlösen; „Konto“ zeigt „Noch nicht abgeglichen“ oder „✓ abgeglichen …“. (2) Zweites Gerät zeichnet eine Tour mit Foto auf → sie erscheint ohne Neuladen in der Liste mit Zeichen `synced`, das Foto ist nach kurzer Zeit zu sehen. (3) In Base umbenennen und eine Notiz tippen → das zweite Gerät meldet in `state` den neuen Namen und die Notiz. (4) Zweites Gerät benennt um, während in Base das Notizfeld derselben Tour offen ist und Text enthält → der Name in Base ändert sich, der getippte Text steht noch im Feld. (5) Zweites Gerät löscht die Tour → sie verschwindet aus der Liste. (6) „Jetzt abgleichen“ klicken → Status wird „✓ abgeglichen gerade eben“. (7) Eine Tour in Base anlegen (wie `OUTDOOR_SELFTEST_TOURS`), „Dieses Konto von diesem Rechner entfernen“: falsches Passwort → „Passwort falsch“; richtiges → Base ist ohne Konto, die Liste leer; das zweite Gerät hat die Tour aus Schritt 7 (sie war vorher oben). Ergebnis als JSON ohne Adresse, Code und Passwort; App beendet sich.

- [ ] **Step 1:** Texte, `api.ts`, `sync.ts`, Einbau in `account.ts`, `tours.ts`, `photos.ts`, `notes.ts`.
- [ ] **Step 2:** Selbsttest schreiben; README: Zeile in der Tabelle der Selbsttests, Abschnitt „Abgleich“ unter „Konten in Base“ (was abgeglichen wird und was noch nicht: Routen und Flüge; die Zeichen; „Konto entfernen“).
- [ ] **Step 3: Selbsttest ausführen**

```
D=$(mktemp -d); K=$(target/debug/zerogrid-server new-key)
printf 'library = "%s/lib"\ndata = "%s/data"\nupload_key = "%s"\nlisten = "127.0.0.1:18773"\n' "$D" "$D" "$K" > "$D/server.toml"
target/debug/zerogrid-server --config "$D/server.toml" &
C=$(target/debug/zerogrid-server --config "$D/server.toml" user add alex --display Alex | head -1)
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" \
  OUTDOOR_SELFTEST_SYNC=127.0.0.1:18773 OUTDOOR_SELFTEST_SYNC_CODE="$C" <Base starten wie in der README>
```

Erwartet: JSON mit `"ok": true` und allen Schritten `true`. Dazu Typprüfung und Build der UI wie in der README, `cargo test`, fmt, clippy, und die vorhandenen Selbsttests `OUTDOOR_SELFTEST_ACCOUNTS`, `OUTDOOR_SELFTEST_TOURS`, `OUTDOOR_SELFTEST_TRANSFER`, `OUTDOOR_SELFTEST_FLIGHTS`, `OUTDOOR_SELFTEST_PUBLISH` laufen unverändert durch.
- [ ] **Step 4:** Mit `OUTDOOR_SNAPSHOT` je ein Bild des Abschnitts „Konto“ mit Stand und der Tourliste mit Zeichen erzeugen und ansehen.
- [ ] **Step 5:** Commit `Show the sync state in Base and remove accounts from the computer`.
- [ ] **Step 6: Anhalten.** Dem Nutzer zeigen: Selbsttest-Ergebnis, beide Bilder, und wie er es von Hand ausprobiert – mit einer **Kopie** seines Datenordners gegen einen Testserver mit Wegwerf-`data`. Ausdrücklich sagen: Der erste Abgleich im echten Datenordner lädt alle Touren und Fotos auf den Server (Platz dort prüfen), und sein Testserver in `~/zerogrid-server` wird beim ersten Start des neuen Programms auf Schema 2 gehoben; ein älteres Serverprogramm startet danach nicht mehr auf diesem Ordner. Vorher den Ordner `data` sichern. Auf Freigabe warten.

---

# Teil D: Trail

### Task 12: `core-ffi` – Aufrufe für Trail

**Files:**
- Create: `crates/core-ffi/src/sync.rs`
- Modify: `crates/core-ffi/src/lib.rs` (`CoreListener`, `CoreError`), `account.rs`, `track.rs`, `media.rs`
- Test: Unit-Tests in `sync.rs` und `account.rs`

**Interfaces:**
- Consumes: Aufgabe 9.
- Produces (`uniffi`, Methoden von `CoreApp`):

```rust
#[derive(uniffi::Record)] pub struct SyncInfo {
    /// `off`, `idle`, `running` or `retrying`.
    pub phase: String, pub last_ok_ms: Option<i64>,
    /// Empty, or the snake_case name of `SyncProblem`.
    pub problem: String,
    pub entries: u64, pub uploads: u64, pub downloads: u64, pub elsewhere: u64, pub held_back: u64 }
#[derive(uniffi::Record)] pub struct UnsyncedInfo { pub tours: u64, pub media: u64, pub routes: u64 }
fn sync_status(&self) -> Result<SyncInfo, CoreError>;
fn sync_now(&self);
fn sync_resume(&self, unmetered: bool);
fn sync_pause(&self);
fn sync_set_unmetered(&self, unmetered: bool);
fn sync_mobile_data(&self) -> Result<bool, CoreError>;
fn set_sync_mobile_data(&self, on: bool) -> Result<(), CoreError>;
fn sync_fetch_track(&self, id: String) -> Result<(), CoreError>;
fn sync_fetch_media(&self, id: String) -> Result<(), CoreError>;
fn account_unsynced(&self) -> Result<UnsyncedInfo, CoreError>;
fn account_sign_out(&self, keep_entries: bool) -> Result<(), CoreError>;     // new parameter
```

- `TrackSummary` bekommt `pub sync: String` (`""`, `synced`, `waiting`, `incomplete`, `error`); `MediaItem` bekommt `pub file_state: String` (`here`, `fetching`, `on_demand`, `not_uploaded`, `missing`).
- `CoreListener` bekommt `fn on_sync(&self, status: SyncInfo)` und `fn on_tours_changed(&self, tracks: Vec<String>)`.
- `CoreError`: Code `not_fetched_yet`.

**Festlegungen:**
- `CoreApp` ruft nach `resume_account` **nicht** von selbst `sync_resume`: Swift ruft es, sobald die App im Vordergrund ist und der Zustand des Netzes bekannt ist. Bis dahin läuft keine Runde.
- `list_tracks` füllt `sync` aus einem Aufruf von `sync_states`.
- Ändert sich in Trail die Serveradresse (vorhandener Weg aus Meilenstein 1), bleibt es dabei: Das Gerät wird abgemeldet; der Läufer sieht danach kein Konto mit Zugang und ruht.

- [ ] **Step 1:** Tests: `status_without_account_is_off`; `summary_carries_the_sync_state` (gegen einen Testserver: Tour beenden, `sync_resume(true)`, warten → `list_tracks()[0].sync == "synced"`); `no_round_before_resume`; `sign_out_without_keeping_empties_the_phone`.
- [ ] **Step 2:** Schreiben; Bindings erzeugen wie in der README von Trail. **Step 3:** `cargo test -p core-ffi`, `cargo test`, fmt, clippy.
- [ ] **Step 4:** Commit `Expose the synchronisation to Trail`.

### Task 13: Trail – Stand, Schalter, Zeichen, Fotos beim Öffnen, Übergabe – Ende Meilenstein 2

**Files:**
- Create: `apps/trail/ZeroGridTrail/Sync/SyncController.swift`, `docs/superpowers/plans/2026-12-05-uebergabe-abgleich-mac.md`
- Modify: `apps/trail/ZeroGridTrail/Account/AccountView.swift`, `Account/AccountController.swift`, `Recording/TracksList.swift`, `Recording/TrackDetailView.swift`, `Media/MediaList.swift`, `Media/PhotoViewer.swift`, `Core/CoreHost.swift` (neue Listener-Methoden), `ZeroGridTrailApp.swift`, `apps/trail/project.yml` falls Dateien dort gelistet sind

**Interfaces:**
- Consumes: Aufgabe 12.

**Oberfläche** (im Stil der vorhandenen; unter Linux nur geschrieben und so weit wie in Meilenstein 1 geprüft: Bindings erzeugt, Controller mit `swiftc -typecheck` gegen die Bindings, Ansichten mit `swiftc -parse`):
- `SyncController` (`ObservableObject`): hält `SyncInfo`; beobachtet das Netz mit `NWPathMonitor` (`unmetered = path.status == .satisfied && !path.isExpensive`) und meldet jede Änderung mit `sync_set_unmetered`; ruft `sync_resume(unmetered)` bei `scenePhase == .active` und `sync_pause()` bei `.background`; nimmt `on_sync` und `on_tours_changed` auf dem Hauptthread entgegen und lässt bei `on_tours_changed` die Tourliste und eine offene Tour neu lesen.
- **Seite „Konto“**, angemeldet: Zeile mit dem Stand (Texte wie in Base, Aufgabe 11, „iPhone“ statt „Rechner“; dazu bei `held_back > 0`: „{n} Fotos und Sprachnotizen warten auf WLAN“), Knopf „Jetzt abgleichen“, Schalter „Fotos und Sprachnotizen auch über Mobilfunk übertragen“ (aus), „Abmelden“.
- **„Abmelden“** fragt jetzt: „Sollen deine Touren auf diesem iPhone bleiben?“ mit „Behalten“, „Vom iPhone löschen“ und „Abbrechen“. Ist `account_unsynced` nicht leer, steht bei „Vom iPhone löschen“ zuvor: „Noch nicht am Server: {t} Touren, {m} Fotos und Notizen, {r} Routen. Sie gehen dabei verloren.“ und der Knopf verlangt eine zweite Bestätigung. Der Hinweis aus Meilenstein 1 „Ein anderes Konto lässt sich erst mit einer späteren Version anmelden“ wird zu: „Auf diesem iPhone liegen Touren des Kontos ‚{Name}‘. Um ein anderes Konto anzumelden, zuerst dieses abmelden und die Touren vom iPhone löschen.“
- **Tourliste:** je Tour das Zeichen wie in Base (SF Symbols: `checkmark.icloud`, `arrow.up.circle`, `icloud.and.arrow.down`, `exclamationmark.icloud`), neben dem vorhandenen Zeichen „an Base gesendet“. Ohne Konto keines.
- **Tour öffnen:** ruft `sync_fetch_track(id)`. Fotos mit `on_demand`/`fetching` zeigen einen Platzhalter mit Fortschrittskreis, im Mobilfunk ohne Schalter stattdessen den Knopf „Jetzt laden“ (`sync_fetch_media`); `not_uploaded`: „Foto noch nicht hochgeladen“. Sprachnotizen ebenso; ihr Text ist immer lesbar. Eine Tour ohne geholte Punkte zeigt „Track wird geholt …“ statt der Karte; „Exportieren“ und „An Base senden“ sind solange ausgegraut.
- Wird eine offene Tour auf einem anderen Gerät gelöscht, schließt sich ihre Ansicht mit dem Hinweis wie in Base.

**Übergabe für den Mac** (`2026-12-05-uebergabe-abgleich-mac.md`, Aufbau wie `2026-12-04-uebergabe-konten-mac.md`: was neu ist, was unter Linux nicht geprüft werden konnte, wo ein Compilerfehler am wahrscheinlichsten ist – zuerst die zwei neuen Methoden von `CoreListener` in `CoreHost.swift`, dann `NWPathMonitor`). Vorweg: erst mit Wegwerf-Daten und einem Testserver mit Wegwerf-`data` testen. Dann der Reihe nach prüfen und Ergebnis eintragen:
1. Ohne Konto arbeitet Trail wie bisher; keine Zeichen an den Touren.
2. Angemeldet, im WLAN: vorhandene Touren gehen von selbst hoch, die Zeichen werden zu „am Server“; Base zeigt sie mit Fotos.
3. Neue Tour mit Foto, Sprachnotiz und Textnotiz aufzeichnen und beenden → erscheint in Base, ohne dass in Trail etwas gedrückt wird.
4. In Base umbenennen und eine Notiz schreiben → erscheint in Trail nach „Jetzt abgleichen“ und von selbst beim nächsten Öffnen der App.
5. In Base ein Foto zu einer Tour hinzufügen → in Trail erst beim Öffnen der Tour geholt.
6. WLAN aus, Schalter aus: neue Tour mit Foto → Tour und Texte sind in Base, das Foto steht dort als „noch nicht hochgeladen“; Trail zeigt „1 Fotos und Sprachnotizen warten auf WLAN“. Schalter an → das Foto kommt. (Braucht das VPN über Mobilfunk; sonst als „nicht geprüft“ eintragen.)
7. WLAN aus, Schalter aus, Tour mit fremdem Foto öffnen → „Jetzt laden“ holt es.
8. Tour in Trail löschen → verschwindet in Base; Tour in Base löschen → verschwindet in Trail.
9. App während eines großen Uploads in den Hintergrund und zurück → der Upload setzt fort, nichts doppelt.
10. Abmelden mit „Vom iPhone löschen“, dann wieder anmelden → das iPhone füllt sich von selbst (Liste, Tracks, Texte; Fotos beim Öffnen).
11. Direktes Senden an Base geht weiter, und eine so gesendete Tour steht danach nicht doppelt in Base.
12. Aufzeichnen während eines Abgleichs: Die Aufzeichnung verliert keine Punkte (Linie auf der Karte lückenlos).

- [ ] **Step 1:** Swift schreiben. **Step 2:** Ersatzprüfungen wie in Meilenstein 1 ausführen und ihr Ergebnis in die Übergabe schreiben. **Step 3:** Übergabe schreiben; in der Spec den Abschnitt „Beim Planen von Meilenstein 2 ergänzt“ mit den acht Festlegungen unten anlegen.
- [ ] **Step 4:** `cargo test`, fmt, clippy (Swift bleibt ungebaut; im Bericht so benennen).
- [ ] **Step 5:** Commit `Show the synchronisation in Trail and add the Mac handover`.
- [ ] **Step 6: Anhalten.** Dem Nutzer die Übergabe zeigen. Gemerged wird erst nach seinem Test auf Mac und iPhone.

---

## Festlegungen dieses Plans zum Gegenlesen

Die Spec überlässt diese Punkte dem Bauenden oder schweigt dazu; sie werden unter „Beim Planen von Meilenstein 2 ergänzt“ in die Spec eingetragen (Aufgabe 13, Schritt 3).

1. **Fotos einer gelöschten Tour gehen nicht einzeln als Löschung hoch**; lebt die Tour durch eine spätere Änderung wieder auf, leben sie mit auf (Review Focus 1).
2. **Bei gleicher Zeit und verschiedenem Inhalt gilt der Stand des Servers.**
3. **Eine lokale Änderung ist immer später als der Stand davor** (mindestens eine Millisekunde), auch wenn die Uhr des Geräts nachgeht.
4. **Flüge werden in diesem Meilenstein nicht abgeglichen**, auch nicht als Track; sie kommen mit Meilenstein 4.
5. Der Server meldet eine fertig hochgeladene Datei den anderen Geräten, indem er den Einträgen, die sie nennen, eine neue Nummer gibt.
6. Am Server verschwinden nach 30 Tagen auch Dateien, die durch eine neuere ersetzt wurden (geänderter Track), nicht nur die gelöschter Einträge.
7. „Konto von diesem Rechner entfernen“ fragt das Passwort ab und zählt in diesem Meilenstein alle Routen und Flüge als „noch nicht am Server“.
8. Trail fragt beim Abmelden „Behalten / Vom iPhone löschen“; ein anderes Konto geht erst nach dem Löschen.

## Was dieser Plan bewusst auslässt

- Routen (Meilenstein 3), Sky, Aufzeichnungen und Flugbuch (Meilenstein 4). Kennungen von Aufzeichnungen je Besitzer (offen aus Meilenstein 1) gehören zu Meilenstein 4.
- **Wiederfinden nach einem ausgetauschten Ordner `data` am Server** (offen aus Meilenstein 1): Ein neuer Server kennt die Nutzer unter neuen Kennungen, und was lokal dem alten Konto gehört, lässt sich nicht öffnen. Der Umzug auf das Surface vermeidet das, indem `data` mitzieht (README). Ein „Konto neu verbinden“ wäre ein eigener kleiner Schritt mit einer Frage an den Nutzer; er ist hier nicht enthalten.
- Abgleich im Hintergrund auf dem iPhone, Abgleich laufender Aufzeichnungen, verkleinerte Vorschaubilder, Platzgrenzen je Nutzer (Nicht-Ziele der Spec).
- Fortschritt je einzelner Datei in den Oberflächen; es gibt die Zahl der wartenden Dateien.
- „Leeren der Serveradresse in Trail meldet nicht ab“ (offen aus Meilenstein 1): bleibt so; ohne Adresse läuft kein Abgleich und kein Zugang wird gesendet.
