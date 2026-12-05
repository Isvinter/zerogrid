# Benutzerkonten (Meilenstein 1): Umsetzungsplan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Der Server kennt Nutzer und Geräte; Base hat eine Anmeldeseite mit Wechsel per Passwort und zeigt jedem Nutzer nur seine Touren, Flüge und Routen; Trail kann sich anmelden und abmelden.

**Architecture:** Der Server bekommt neben der Kartenbibliothek einen Datenordner mit SQLite (Nutzer, Einladungen, Geräte) und die Konten-Schnittstelle unter `/api/v1`. Eine neue Crate `core-sync` hält die Formen der Anfragen und den Client; Server und Apps benutzen dieselben Formen. `core-storage` bekommt mit Migration 9 einen Besitzer je Eintrag und einen „Blick“ (`Scope`), durch den alle Listen nur einen Besitzer sehen. `core-app` verbindet beides zu Anmelden, Sperren und Übernehmen; Base und Trail zeigen es.

**Tech Stack:** Rust 1.90, Axum 0.8, Tokio, `rusqlite` (bundled), `argon2`, `sha2`, `getrandom`, `unicode-normalization`, `ureq`, `uniffi`, Tauri + TypeScript (Base), SwiftUI (Trail).

**Spec:** `docs/superpowers/specs/2026-12-04-konten-touren-abgleich-design.md` – vor jeder Aufgabe lesen. Dieser Plan setzt nur Meilenstein 1 um. Abgleich, Dateien und Sky gehören nicht dazu.

## Global Constraints

- Code, Kommentare und Commit-Messages englisch; Texte der Oberflächen deutsch, im Stil der vorhandenen (Base in `i18n/de.ts`).
- Workspace-Lints gelten: kein `unwrap()`/`expect()`/`panic!` außerhalb von Tests; eigene Fehlertypen mit `thiserror`.
- Vor jedem Commit: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Exit-Status nicht durch Pipes verdecken.
- Der Server muss sich weiter für `x86_64-unknown-linux-musl` bauen lassen. `core-sync`, `core-storage` und `core-app` müssen für iOS und Android kompilieren (CI).
- Passwort, Gerätezugang, Einladungs- und Gerätecode erscheinen nie in Protokollen, Fehlermeldungen, `Debug`-Ausgaben oder Selbsttest-Berichten. Der Gerätezugang geht nur an die Adresse, unter der er ausgestellt wurde.
- Am Server liegen von Passwort, Zugang und Codes nur Hashes.
- Ohne `data` in `server.toml` verhält sich der Server wie bisher; alle vorhandenen Tests bestehen unverändert. Die Kartenbibliothek bleibt ohne Anmeldung lesbar, Veröffentlichen läuft weiter über `upload_key`.
- Ohne Konto auf dem Gerät arbeiten Base und Trail wie heute (Aufzeichnen, Planen, Karten, Export, Import, direktes Senden an Base, Heimnetz-Freigabe).
- Migrationen von `core-storage` ergänzen nur; freigegebene Einträge werden nie geändert.
- Feste Werte: Passwort mindestens 8 Zeichen; Einladungscode gilt 7 Tage und einmal; Gerätecode gilt 10 Minuten und einmal; Anmeldename `[a-z0-9._-]`, 2 bis 32 Zeichen; Geräte- und Anzeigename 1 bis 64 Zeichen.
- Das Repository ist öffentlich: keine echten Namen, Adressen, Schlüssel oder Touren in Tests, Doku und Bildern. Beispielnamen: `alex`, `kim`.
- Tests und Selbsttests arbeiten nur in Wegwerf-Ordnern, nie in den echten Daten (`/mnt/data_ssd/...`, `data/`).
- Arbeit auf dem Branch `feature/accounts`, PR; an den markierten Stellen anhalten und zeigen; pushen nur nach Rückfrage. Die leere Datei `zerogrid-server` im Wurzelordner gehört dem Nutzer und wird nie eingecheckt.
- Trail (Swift) lässt sich hier nicht bauen: klar benennen, was nur unter Linux geprüft wurde.

## Review Focus

1. **Passwort mit Umlauten oder anderem Unicode:** iPhone, Mac und Linux liefern dasselbe sichtbare Passwort in verschiedener Zerlegung (NFC/NFD). Erwartet: Es passt überall. Passwörter werden vor jedem Hashen nach NFC gebracht, am Server und beim lokalen Prüfwert. → Tests in Aufgabe 2 und 7.
2. **Ungenau eingegebene Anmeldedaten:** Anmeldename mit Großbuchstaben oder Leerzeichen am Rand; Code klein geschrieben, mit oder ohne Bindestriche und Leerzeichen. Erwartet: wird angenommen. Ein abgelaufener oder schon benutzter Code gibt eine eigene Meldung, nicht „falsches Passwort“. → Tests in Aufgabe 2 und 5.
3. **Serveradresse anders geschrieben oder geändert:** mit/ohne `http://`, Schrägstrich am Ende; Adresse in „Karten → Server“ nach der Anmeldung geändert. Erwartet: gleiche Adresse wird als gleich erkannt; nach einer echten Änderung geht der Zugang nicht an die neue Adresse, Base prüft dann nur lokal und sagt, dass das Konto zu einem anderen Server gehört. → Tests in Aufgabe 5 und 7.
4. **Uhr des Servers springt** (leere Pufferbatterie des Surface): Ein Code, dessen Ausstellzeit in der Zukunft liegt, darf nicht länger als seine Frist gelten und nicht sofort verfallen, wenn die Uhr wieder stimmt. → Test in Aufgabe 2.
5. **Anmeldung wird nach der Frage zur Übernahme abgebrochen:** Liegen Daten ohne Besitzer auf dem Gerät und der Nutzer sagt „Nein“, darf am Server kein Gerät entstanden und der Einladungscode nicht verbraucht sein. Erwartet: Die Frage kommt vor der ersten Anfrage an den Server. → Test in Aufgabe 7.

---

## Dateien

| Datei | Aufgabe |
|---|---|
| `Cargo.toml` (Workspace) | `core-sync`, `argon2` als Workspace-Abhängigkeiten |
| `crates/core-sync/src/{lib.rs,wire.rs,text.rs,link.rs}` (neu) | Formen, Regeln für Namen/Codes/Passwort, Code-Zeilen |
| `crates/core-sync/src/{client.rs,error.rs}` (neu) | Client für die Konten-Schnittstelle |
| `apps/server/src/config.rs` | `data`, `public_url` |
| `apps/server/src/accounts.rs` (neu) | Nutzer, Einladungen, Geräte in SQLite (ohne HTTP) |
| `apps/server/src/limiter.rs` (neu) | Bremse für Fehlversuche |
| `apps/server/src/http.rs`, `http_accounts.rs` (neu) | Routen, Anmeldung als Schicht, Wartezeiten |
| `apps/server/src/main.rs`, `lib.rs` | Befehle `user …`, Sperrdatei, Warnung |
| `apps/server/server.example.toml`, `README.md`, `PLAN.md` | Betrieb und Doku |
| `crates/core-storage/src/migrations.rs`, `scope.rs` (neu), `accounts.rs` (neu), `storage.rs`, `flights.rs`, `transfer.rs`, `media.rs` | Migration 9, Blick je Besitzer, Konten auf dem Gerät |
| `crates/core-app/src/accounts.rs` (neu), `app.rs`, `receive/*`, `publish/mod.rs`, `error.rs` | Anmelden, Sperren, Übernehmen, Besitzer beim Empfang |
| `apps/base/src-tauri/src/account.rs` (neu), `main.rs`, `transfer.rs`, `events.rs`, `selftest.rs`, `commands.rs` | Kommandos, Ereignisse, Selbsttest |
| `apps/base/ui/src/account.ts` (neu), `shell.ts`, `main.ts`, `api.ts`, `index.html`, `style.css`, `i18n/de.ts`, `diagnostics.ts` | Anmeldeseite, Menü, Abschnitt „Konto“ |
| `crates/core-ffi/src/account.rs` (neu), `lib.rs` | Aufrufe für Trail |
| `apps/trail/ZeroGridTrail/Account/*` (neu), `Regions/*`, `Transfer/*` | Seite „Konto“, Scanner |
| `docs/superpowers/plans/2026-12-04-uebergabe-konten-mac.md` (neu) | Übergabe für den Mac |

---

# Teil A: Server

### Task 1: `core-sync` – Formen, Regeln, Code-Zeilen

**Files:**
- Modify: `Cargo.toml`
- Create: `crates/core-sync/Cargo.toml`, `crates/core-sync/src/{lib.rs,wire.rs,text.rs,link.rs}`
- Test: Unit-Tests in `text.rs`, `link.rs`, `wire.rs`

**Interfaces:**
- Produces (`core_sync::wire`, alle `Serialize + Deserialize + Clone + PartialEq`, Felder in `snake_case`; `Debug` von Hand, wo ein Geheimnis vorkommt, mit `<redacted>`):

```rust
pub const API: u32 = 1;
pub enum AppKind { Base, Trail, Sky }                       // "base" | "trail" | "sky"
pub struct NewDevice { pub name: String, pub app: AppKind }
pub struct UserInfo { pub id: Uuid, pub login: String, pub display: String }
pub struct DeviceInfo { pub id: Uuid, pub name: String, pub app: AppKind,
                        pub created_at_ms: i64, pub last_seen_ms: i64, pub current: bool }
pub struct Session { pub user: UserInfo, pub device: DeviceInfo, pub token: String }
pub struct Me { pub user: UserInfo, pub device: DeviceInfo }
pub struct RedeemInvite { pub code: String, pub password: String, pub device: NewDevice }
pub struct Login { pub login: String, pub password: String, pub device: NewDevice }
pub struct RedeemDeviceCode { pub code: String, pub device: NewDevice }
pub struct DeviceCode { pub code: String, pub expires_in_s: u64 }
pub struct ChangePassword { pub old: String, pub new: String }
pub struct CheckPassword { pub password: String }
pub struct Status { pub api: u32, pub server: String, pub free_bytes: u64,
                    #[serde(default)] pub accounts: bool }
pub struct ErrorBody { pub error: String, #[serde(default)] pub retry_after_s: Option<u64> }
/// The values of `ErrorBody::error` of the account interface.
pub mod code { pub const UNAUTHORIZED: &str = "unauthorized"; pub const WRONG_CREDENTIALS: &str = "wrong_credentials";
               pub const INVALID_CODE: &str = "invalid_code"; pub const EXPIRED_CODE: &str = "expired_code";
               pub const TOO_MANY_ATTEMPTS: &str = "too_many_attempts"; pub const WEAK_PASSWORD: &str = "weak_password";
               pub const DISABLED: &str = "disabled"; pub const ACCOUNTS_OFF: &str = "accounts_off";
               pub const BAD_REQUEST: &str = "bad_request"; }
```

- Produces (`core_sync::text`):

```rust
pub const MIN_PASSWORD_CHARS: usize = 8;
pub const MAX_PASSWORD_BYTES: usize = 1024;
pub const CODE_LEN: usize = 12;
pub const CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
/// NFC; nothing is trimmed. `None` if shorter than 8 characters or longer than 1024 bytes.
pub fn normalize_password(input: &str) -> Option<String>;
/// Trimmed and lower-cased; `None` unless 2..=32 of `[a-z0-9._-]`.
pub fn normalize_login(input: &str) -> Option<String>;
/// Trimmed; `None` unless 1..=64 characters and free of control characters.
pub fn normalize_name(input: &str) -> Option<String>;
/// Upper-cased, hyphens and whitespace removed; `None` unless 12 characters of the alphabet.
pub fn normalize_code(input: &str) -> Option<String>;
/// `XXXX-XXXX-XXXX`.
pub fn display_code(code: &str) -> String;
/// `http://host:port/`: scheme added if missing, path dropped, one trailing slash. `None` if no host.
pub fn normalize_address(input: &str) -> Option<String>;
```

- Produces (`core_sync::link`):

```rust
pub enum CodeLink { Invite { server: Option<String>, code: String }, Login { server: String, code: String } }
/// `zerogrid://invite?v=1[&server=<percent-encoded>]&code=<code>` and `zerogrid://login?v=1&server=…&code=…`.
pub fn parse_code_link(text: &str) -> Option<CodeLink>;
pub fn invite_link(server: Option<&str>, code: &str) -> String;
pub fn login_link(server: &str, code: &str) -> String;
```

`normalize_address` ersetzt die private `normalise_address` in `crates/core-app/src/publish/mod.rs` nicht in dieser Aufgabe; Aufgabe 7 stellt sicher, dass beide dasselbe Ergebnis geben (Test dort).

- [ ] **Step 1: Tests schreiben** (Namen und Kernaussagen):
  - `password_is_nfc`: `normalize_password("pa\u{0308}ssword1") == normalize_password("p\u{00e4}ssword1")`, beide `Some`.
  - `password_keeps_spaces_and_counts_characters`: `" 1234567"` ist `Some` (8 Zeichen); `"äöüäöüä"` (7 Zeichen) ist `None`; 1025 Bytes ist `None`.
  - `login_is_trimmed_and_lowered`: `normalize_login(" Alex ") == Some("alex")`; `"a"`, `"al ex"`, `"älex"`, 33 Zeichen sind `None`.
  - `code_forgives_case_and_hyphens`: `normalize_code("abcd-efgh 2345") == Some("ABCDEFGH2345")`; `"ABCD-EFGH-234O"` (O statt 0 gibt es nicht im Alphabet), 11 Zeichen sind `None`.
  - `address_forms_are_equal`: `"10.8.0.1:8770"`, `"http://10.8.0.1:8770"`, `" http://10.8.0.1:8770/ "`, `"http://10.8.0.1:8770/catalog.json"` geben alle `Some("http://10.8.0.1:8770/")`; `"https://example.org"` behält `https`; `""` und `"http://"` sind `None`.
  - `links_round_trip`: `parse_code_link(&login_link("http://10.8.0.1:8770/", "ABCDEFGH2345"))` gibt `Login` mit beiden Werten; `invite_link(None, …)` gibt `Invite { server: None, .. }`; `"zerogrid://pair?…"`, `"http://…"`, `v=2`, fehlender Code sind `None`.
  - `status_without_accounts_field_reads_as_false`: JSON des heutigen Servers `{"api":1,"server":"0.1.0","free_bytes":5}` liest sich mit `accounts == false`.
  - `debug_hides_secrets`: `format!("{:?}", Session{..})`, `Login{..}`, `RedeemInvite{..}`, `ChangePassword{..}`, `CheckPassword{..}`, `DeviceCode{..}`, `RedeemDeviceCode{..}` enthalten weder Token noch Passwort noch Code.
- [ ] **Step 2:** `cargo test -p core-sync` – schlägt fehl (Crate fehlt).
- [ ] **Step 3:** Crate anlegen (`crates/*` ist schon Workspace-Mitglied; `core-sync = { path = "crates/core-sync" }` und `argon2 = "0.5"` in `[workspace.dependencies]`, neueste verfügbare 0.5.x/0.6 prüfen). Abhängigkeiten von `core-sync`: `serde`, `serde_json`, `uuid`, `unicode-normalization`, `thiserror`. Prozent-Kodierung der Adresse im Link von Hand (nur unreservierte Zeichen bleiben), keine neue Abhängigkeit.
- [ ] **Step 4:** `cargo test -p core-sync` – besteht. fmt, clippy.
- [ ] **Step 5:** Commit `Add core-sync with the account wire types`.

### Task 2: Konten am Server (ohne HTTP)

**Files:**
- Modify: `apps/server/Cargo.toml` (`core-sync`, `rusqlite`, `argon2`, `uuid`), `apps/server/src/lib.rs`, `apps/server/src/config.rs`
- Create: `apps/server/src/accounts.rs`
- Test: `apps/server/tests/accounts.rs`, Unit-Tests in `config.rs`

**Interfaces:**
- Consumes: `core_sync::{wire::*, text::*}`.
- Produces (`Config`): neue Felder `pub data: Option<PathBuf>`, `pub public_url: Option<String>` (über `normalize_address` geprüft, sonst `ConfigError::Invalid`); beide fehlen dürfen.
- Produces (`zerogrid_server::accounts`, alles synchron; `now_ms` kommt herein, damit Tests die Uhr stellen):

```rust
pub const INVITE_VALID_MS: i64 = 7 * 24 * 3600 * 1000;
pub const DEVICE_CODE_VALID_MS: i64 = 10 * 60 * 1000;
pub struct Accounts { /* Mutex<rusqlite::Connection> on <data>/zerogrid.sqlite, WAL */ }
pub struct Caller { pub user: UserInfo, pub device: Uuid }
pub struct UserRow { pub user: UserInfo, pub disabled: bool, pub devices: u32, pub password_set: bool }
pub enum AccountsError {
    InvalidLogin, InvalidName, LoginTaken, UnknownUser, WeakPassword,
    WrongCredentials, InvalidCode, ExpiredCode, Unauthorized, Disabled,
    UnknownDevice, Random, Io(std::io::Error), Db(rusqlite::Error),
}
impl Accounts {
    /// Creates `<data>` and the database; migrates by `PRAGMA user_version`.
    pub fn open(data: &Path) -> Result<Accounts, AccountsError>;
    /// A new user without password; returns the invite code (not formatted).
    pub fn add_user(&self, login: &str, display: &str, now_ms: i64) -> Result<String, AccountsError>;
    /// A fresh code for an existing user; older codes of that user end.
    pub fn invite(&self, login: &str, now_ms: i64) -> Result<String, AccountsError>;
    pub fn users(&self) -> Result<Vec<UserRow>, AccountsError>;
    pub fn set_disabled(&self, login: &str, disabled: bool) -> Result<(), AccountsError>;
    pub fn redeem_invite(&self, request: &RedeemInvite, now_ms: i64) -> Result<Session, AccountsError>;
    pub fn login(&self, request: &Login, now_ms: i64) -> Result<Session, AccountsError>;
    pub fn authenticate(&self, token: &str, now_ms: i64) -> Result<Caller, AccountsError>;
    pub fn me(&self, caller: &Caller) -> Result<Me, AccountsError>;
    pub fn device_code(&self, caller: &Caller, now_ms: i64) -> Result<DeviceCode, AccountsError>;
    pub fn redeem_device_code(&self, request: &RedeemDeviceCode, now_ms: i64) -> Result<Session, AccountsError>;
    pub fn devices(&self, caller: &Caller) -> Result<Vec<DeviceInfo>, AccountsError>;
    /// `UnknownDevice` for a device of another user, exactly as for one that does not exist.
    pub fn remove_device(&self, caller: &Caller, device: Uuid) -> Result<(), AccountsError>;
    pub fn check_password(&self, caller: &Caller, password: &str) -> Result<(), AccountsError>;
    pub fn change_password(&self, caller: &Caller, request: &ChangePassword) -> Result<(), AccountsError>;
}
```

**Festlegungen:**
- Tabellen `users(id, login UNIQUE, display, password_hash NULL, disabled, created_at)`, `invites(code_hash PK, user_id, created_at, used_at NULL)`, `device_codes(code_hash PK, user_id, created_at, used_at NULL)`, `devices(id, user_id, name, app, token_hash UNIQUE, created_at, last_seen)`. Kennungen UUIDv7 als BLOB, Zeiten in Millisekunden, `STRICT`.
- Passwort: `normalize_password`, dann Argon2id mit m = 19456 KiB, t = 2, p = 1, als PHC-Text. Die drei Zahlen stehen als Konstanten an einer Stelle.
- Zugang: 32 zufällige Bytes als 64 Hex-Zeichen (wie `new_key`); gespeichert wird SHA-256. Codes: 12 Zeichen aus `CODE_ALPHABET`, jede Stelle aus einem zufälligen Byte `& 31`; gespeichert wird SHA-256 des normalisierten Codes.
- Ein Code gilt, wenn `used_at` leer ist und `created_at <= now_ms < created_at + Frist`. Liegt `created_at` in der Zukunft (Uhr sprang), gilt er nicht, bleibt aber stehen. `ExpiredCode` nur für einen bekannten, abgelaufenen oder benutzten Code, sonst `InvalidCode`.
- Einlösen einer Einladung setzt das Passwort neu, lässt vorhandene Geräte angemeldet und verbraucht den Code in derselben Transaktion, in der das Gerät entsteht. Schlägt etwas fehl (z. B. `WeakPassword`, `InvalidName`), ist der Code nicht verbraucht.
- `login` mit unbekanntem Namen rechnet trotzdem einen Argon2-Hash (gleiche Dauer) und gibt `WrongCredentials`. Ein Nutzer ohne Passwort gibt `WrongCredentials`.
- `authenticate`: gesperrter Nutzer gibt `Disabled`; unbekannter Zugang `Unauthorized`. `last_seen` wird höchstens einmal je Minute und Gerät geschrieben.
- `change_password`/`check_password` mit falschem alten Passwort: `WrongCredentials`.

- [ ] **Step 1: Tests schreiben** (`apps/server/tests/accounts.rs`, Wegwerf-Ordner mit `tempfile`):
  - `invite_then_login`: `add_user("alex","Alex",t)` → Code; `redeem_invite` gibt `Session` mit `user.login == "alex"`, Token 64 Zeichen; `authenticate(token)` gibt denselben Nutzer; `login` mit demselben Passwort gibt ein zweites Gerät; `devices` nennt zwei, genau eines `current`.
  - `code_is_single_use_and_survives_a_failed_try`: Einlösen mit Passwort `"kurz"` → `WeakPassword`; danach mit gutem Passwort → Ok; drittes Mal → `ExpiredCode`.
  - `code_expires_after_seven_days`: bei `t + INVITE_VALID_MS - 1` gültig, bei `t + INVITE_VALID_MS` `ExpiredCode`.
  - `code_from_the_future_does_not_count_yet` (Review Focus 4): Code bei `t` ausgestellt; Einlösen bei `t - 3_600_000` → `InvalidCode` oder `ExpiredCode`, und danach bei `t + 1` → Ok.
  - `typed_sloppily` (Review Focus 2): Login `" ALEX "` und Code klein mit Bindestrichen werden angenommen.
  - `unicode_password` (Review Focus 1): mit `"pa\u{0308}ssword1"` eingelöst, mit `"p\u{00e4}ssword1"` angemeldet.
  - `wrong_password_and_unknown_user_look_the_same`: beide `WrongCredentials`.
  - `users_are_apart`: `remove_device(caller_alex, device_of_kim)` → `UnknownDevice`, das Gerät von `kim` bleibt; `devices(alex)` nennt nichts von `kim`.
  - `removed_device_is_out`: nach `remove_device` gibt `authenticate` `Unauthorized`.
  - `disabled_user_is_out_and_back`: `set_disabled(true)` → `authenticate` und `login` geben `Disabled`; nach `false` wieder Ok, Geräte noch da.
  - `new_invite_resets_the_password_and_keeps_devices`; `device_code_lasts_ten_minutes_and_one_device`; `password_change_needs_the_old_one`; `login_taken`; `reopen_keeps_everything` (Ordner schließen, neu öffnen).
  - `database_holds_no_secret`: nach Einlösen und Anmelden kommt weder Passwort noch Token noch Code als Text in der Datei `zerogrid.sqlite` (und `-wal`) vor.
  - `config.rs`: `data` und `public_url` fehlen → `None`; `public_url = "10.8.0.1:8770"` → `Some("http://10.8.0.1:8770/")`; `public_url = ""` → `Invalid`.
- [ ] **Step 2:** `cargo test -p zerogrid-server --test accounts` – schlägt fehl.
- [ ] **Step 3:** `accounts.rs` und die Felder in `Config` schreiben (`Debug` von `Config` um beide Felder ergänzen).
- [ ] **Step 4:** Tests bestehen; `cargo test -p zerogrid-server` (alle alten Tests unverändert grün); fmt, clippy.
- [ ] **Step 5:** Commit `Add users, invites and devices to the server`.

### Task 3: Konten-Schnittstelle und Härtung

**Files:**
- Modify: `apps/server/src/http.rs`, `apps/server/src/lib.rs` (`testing::spawn` reicht `Accounts` durch und gibt `RunningServer::accounts() -> Option<Arc<Accounts>>`)
- Create: `apps/server/src/http_accounts.rs`, `apps/server/src/limiter.rs`
- Test: `apps/server/tests/http_accounts.rs`; Unit-Tests in `limiter.rs`

**Interfaces:**
- Consumes: `Accounts`, `Caller`, `AccountsError`, `core_sync::wire::*`.
- Produces: die Routen unten; `pub(crate) struct Limiter` mit `fn blocked(&self, key: &str, now: Instant) -> Option<u64 /*seconds*/>`, `fn failed(&self, key: &str, now: Instant)`, `fn succeeded(&self, key: &str)`.

| Route | Anmeldung | Erfolg | Fehler |
|---|---|---|---|
| `GET /api/v1/status` | keine | wie bisher plus `"accounts": true/false` | – |
| `POST /api/v1/invites/redeem` (`RedeemInvite`) | keine | `200 Session` | `400 invalid_code`, `400 expired_code`, `400 weak_password`, `400 bad_request`, `429` |
| `POST /api/v1/login` (`Login`) | keine | `200 Session` | `401 wrong_credentials`, `403 disabled`, `429` |
| `POST /api/v1/device-codes/redeem` (`RedeemDeviceCode`) | keine | `200 Session` | wie `invites/redeem` |
| `GET /api/v1/me` | Zugang | `200 Me` | `401 unauthorized`, `403 disabled` |
| `POST /api/v1/device-codes` | Zugang | `200 DeviceCode` | – |
| `GET /api/v1/devices` | Zugang | `200 [DeviceInfo]` | – |
| `DELETE /api/v1/devices/{id}` | Zugang | `204` | `404 not_found` |
| `POST /api/v1/password` (`ChangePassword`) | Zugang | `204` | `401 wrong_credentials`, `400 weak_password`, `429` |
| `POST /api/v1/password/check` (`CheckPassword`) | Zugang | `204` | `401 wrong_credentials`, `429` |

**Festlegungen:**
- **Anmeldung als Schicht auf den Routen:** Der Router besteht aus drei Gruppen, jede mit eigener `route_layer`: offen (Katalog, Pakete, Status, die drei Anmelde-Routen), Upload-Schlüssel (`uploads`, `packages` – Verhalten und Antworten unverändert, `require_key` prüft keinen Pfadanfang mehr), Gerätezugang (Rest). Ein unbekannter Pfad unter `/api/v1` antwortet weiter `401` ohne gültigen Schlüssel, damit sich für vorhandene Clients nichts ändert (vorhandene Tests entscheiden).
- Die Schicht für den Gerätezugang legt den `Caller` als Request-Extension ab. Der Upload-Schlüssel gilt nie als Gerätezugang und umgekehrt.
- Ohne `data`: alle Konten-Routen antworten `404 accounts_off`.
- Körper der Konten-Anfragen höchstens 16 KiB, sonst `413`; kein gültiges JSON → `400 bad_request`.
- **Bremse:** Schlüssel sind `login:<name>` und `ip:<adresse>`; nach 5 Fehlversuchen in Folge ist der Schlüssel 60 s gesperrt, jeder weitere Fehlversuch verdoppelt bis höchstens 900 s; Erfolg löscht den Zähler des Namens; Einträge verfallen 15 Minuten nach dem letzten Fehlversuch. Gesperrt heißt `429` mit `retry_after_s` und Kopfzeile `Retry-After`, **ohne** das Passwort zu prüfen. Gebremst werden `login`, beide `redeem`, `password`, `password/check` (dort Schlüssel `user:<id>`). Nur im Speicher.
- Argon2 und Datenbank laufen in `spawn_blocking` (vorhandene Hilfe `blocking`).
- Das Anfrageprotokoll bleibt eine Zeile je Anfrage, ohne Körper und Kopfzeilen.
- **Wartezeiten** (offen aus dem Server-Vorhaben): Liest ein Client 30 s lang nichts von einer Antwort, schließt der Server die Verbindung; kommt 30 s lang kein Byte eines Anfragekörpers (Manifest, Konten), antwortet er `408`. Beides gilt auch für die vorhandenen Routen.

- [ ] **Step 1: Tests schreiben** (`http_accounts.rs`, echter Server über `testing::spawn`, Anfragen mit `ureq`):
  - `status_tells_whether_accounts_are_on` (mit und ohne `data`); `everything_is_off_without_data` (jede Konten-Route einmal → `404 accounts_off`).
  - `redeem_login_me_devices_logout`: Einladung über `server.accounts()` anlegen, über HTTP einlösen, `me`, `devices`, eigenes Gerät löschen, danach `me` → `401`.
  - `foreign_token_reaches_nothing` (Spec „Was nicht passieren darf“): mit dem Zugang von `kim` jede Route mit `{id}` von `alex` → `404`, Listen nennen nichts von `alex`.
  - `upload_key_is_no_device_token_and_back`: `GET /me` mit Upload-Schlüssel → `401`; `POST /uploads` mit Gerätezugang → `401`.
  - `sixth_wrong_password_waits`: fünfmal falsch → `401`; sechstes Mal, auch mit richtigem Passwort → `429` mit `retry_after_s` zwischen 1 und 60.
  - `expired_and_unknown_code_differ` (Review Focus 2): `expired_code` gegen `invalid_code`.
  - `request_log_has_no_secret`: nach Einlösen, Anmelden und `me` enthält keine Zeile aus `log_lines()` Passwort, Code oder Zugang.
  - `too_large_and_broken_bodies`: 17 KiB → `413`; `{` → `400`.
  - `stalled_body_gets_408`: Kopf mit `Content-Length: 100`, 10 Bytes senden, warten → `408` (Wartezeit im Test über einen Parameter von `spawn` auf 1 s gestellt).
  - `limiter.rs`: `blocks_after_five`, `doubles_up_to_fifteen_minutes`, `success_clears`, `forgets_after_fifteen_minutes`.
- [ ] **Step 2:** Tests laufen lassen – schlagen fehl.
- [ ] **Step 3:** Schreiben. `App` in `http.rs` bekommt `accounts: Option<Arc<Accounts>>` und `limiter: Arc<Limiter>`; `serve` öffnet `Accounts`, wenn `config.data` gesetzt ist.
- [ ] **Step 4:** `cargo test -p zerogrid-server` vollständig grün, **ohne** dass ein vorhandener Test geändert wurde (Ausnahme: Aufrufe von `spawn`, falls sich die Signatur ändert); `cargo test -p core-app` (nutzt den Testserver). fmt, clippy.
- [ ] **Step 5:** Commit `Serve the account interface`.

### Task 4: Befehle, Betrieb, Doku – Ende Teil A

**Files:**
- Modify: `apps/server/src/main.rs`, `apps/server/src/lib.rs`, `apps/server/server.example.toml`, `README.md`, `PLAN.md`
- Test: `apps/server/tests/cli.rs` (startet das gebaute Programm über `env!("CARGO_BIN_EXE_zerogrid-server")`)

**Interfaces:**
- Consumes: `Accounts`, `core_sync::{text::display_code, link::invite_link}`.
- Produces (Kommandozeile):

| Befehl | Ausgabe (stdout), Exit 0 |
|---|---|
| `--config <f> user add <login> [--display <name>]` | Zeile 1: Code als `XXXX-XXXX-XXXX`; Zeile 2: `zerogrid://invite?…` (mit `server`, wenn `public_url` gesetzt); Zeile 3: `valid for 7 days` |
| `--config <f> user invite <login>` | wie `add` |
| `--config <f> user list` | je Nutzer: Login, Anzeigename, Zahl der Geräte, `disabled`/`no password`, tabulatorgetrennt |
| `--config <f> user disable <login>` / `enable <login>` | nichts |

Fehler (unbekannter Nutzer, Name vergeben, ungültiger Name, kein `data`) gehen mit klarem englischem Satz nach stderr, Exit 2. `--display` fehlt → Anzeigename = Login. Der belegte Platz je Nutzer in `user list` kommt mit Meilenstein 2.

**Festlegungen:**
- Die Befehle arbeiten direkt auf der Datenbank und funktionieren, während der Server läuft (WAL, `busy_timeout` 5 s).
- **Sperrdatei:** Beim Start als Server nimmt das Programm eine ausschließliche Sperre (`flock`, über `rustix`) auf `<library>/.lock` und hält sie bis zum Ende. Ist sie vergeben: `another zerogrid-server already serves this library`, Exit 2. Die Befehle `user …` und `new-key` nehmen sie nicht.
- **Warnung:** Ist `listen` weder Loopback noch privat (10/8, 172.16/12, 192.168/16, 100.64/10, 169.254/16, `fc00::/7`, `fe80::/10`), schreibt der Start nach stderr: `warning: <addr> is not a private address; this server does not encrypt and must not be reachable from the internet`. Das gilt auch für `0.0.0.0` und `::`.
- `server.example.toml`: `data` und `public_url` mit Kommentar, auskommentiert.
- `README.md`: Abschnitt „Konten“ (Datenordner, Nutzer anlegen, Einladung, „Passwort vergessen“, sperren, was zu sichern ist: der Ordner `data`), die Warnung „nicht ins Internet“ auch für Konten; im Install-Block ergänzen, woher Programm und `server.toml` kommen (offen aus dem Server-Vorhaben).
- `PLAN.md` 8.2: SQLite statt PostgreSQL, ein Zugang je Gerät, Verweis auf die Spec.

- [ ] **Step 1: Tests schreiben** (`cli.rs`): `add_prints_code_and_link` (Zeile 1 passt auf `^[A-Z2-9]{4}-[A-Z2-9]{4}-[A-Z2-9]{4}$`, Zeile 2 beginnt mit `zerogrid://invite?v=1&`, mit `public_url` enthält sie `server=`); `code_from_cli_works_over_http_while_serving` (Server als Prozess starten, `user add` daneben, Code über HTTP einlösen); `second_server_on_same_library_exits_2`; `user_commands_without_data_exit_2`; `public_listen_warns` / `private_listen_is_quiet` (stderr); `list_shows_devices_and_state`.
- [ ] **Step 2:** Tests schlagen fehl. **Step 3:** Schreiben. **Step 4:** Tests grün, fmt, clippy.
- [ ] **Step 5: musl-Bau und Start von Hand**

```
cargo build --release -p zerogrid-server --target x86_64-unknown-linux-musl
D=$(mktemp -d); K=$(target/x86_64-unknown-linux-musl/release/zerogrid-server new-key)
printf 'library = "%s/lib"\ndata = "%s/data"\nupload_key = "%s"\nlisten = "127.0.0.1:18770"\n' "$D" "$D" "$K" > "$D/server.toml"
target/x86_64-unknown-linux-musl/release/zerogrid-server --config "$D/server.toml" &
target/x86_64-unknown-linux-musl/release/zerogrid-server --config "$D/server.toml" user add alex --display Alex
curl -s 127.0.0.1:18770/api/v1/status
```

Erwartet: `ldd` meldet „not a dynamic executable“ (oder „statically linked“), `status` nennt `"accounts":true`, der Code lässt sich mit `curl -d` über `invites/redeem` einlösen. Server danach beenden.
- [ ] **Step 6:** Commit `Add user commands, lock file and listen warning to the server`.
- [ ] **Step 7: Anhalten.** Dem Nutzer zeigen: Testergebnis, die Ausgabe von `user add` (Code unkenntlich), README-Abschnitt. Auf Freigabe warten.

---

# Teil B: Kern

### Task 5: Client in `core-sync`

**Files:**
- Modify: `crates/core-sync/Cargo.toml` (`ureq`; dev: `zerogrid-server`, `tempfile`), `crates/core-sync/src/lib.rs`
- Create: `crates/core-sync/src/{client.rs,error.rs}`
- Test: `crates/core-sync/tests/accounts.rs`

**Interfaces:**
- Consumes: `wire::*`, `text::normalize_address`, Testserver `zerogrid_server::testing::spawn`.
- Produces:

```rust
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum SyncError {
    BadAddress, Unreachable, NotAServer, AccountsOff,
    WrongCredentials, InvalidCode, ExpiredCode, WeakPassword,
    TooManyAttempts { retry_after_s: u64 },
    /// The server no longer knows this device.
    SignedOut,
    Disabled, NotFound,
    /// The server is older or newer than this app understands.
    Unsupported,
    Server(u16),
}
pub struct AccountClient { /* normalised address, ureq agent */ }
impl AccountClient {
    pub fn new(address: &str) -> Result<AccountClient, SyncError>;
    pub fn address(&self) -> &str;
    pub fn status(&self) -> Result<Status, SyncError>;
    pub fn redeem_invite(&self, request: &RedeemInvite) -> Result<Session, SyncError>;
    pub fn login(&self, request: &Login) -> Result<Session, SyncError>;
    pub fn redeem_device_code(&self, request: &RedeemDeviceCode) -> Result<Session, SyncError>;
    pub fn me(&self, token: &str) -> Result<Me, SyncError>;
    pub fn device_code(&self, token: &str) -> Result<DeviceCode, SyncError>;
    pub fn devices(&self, token: &str) -> Result<Vec<DeviceInfo>, SyncError>;
    pub fn remove_device(&self, token: &str, device: Uuid) -> Result<(), SyncError>;
    pub fn check_password(&self, token: &str, password: &str) -> Result<(), SyncError>;
    pub fn change_password(&self, token: &str, request: &ChangePassword) -> Result<(), SyncError>;
}
```

**Festlegungen:**
- Verbindung höchstens 5 s, ganze Anfrage höchstens 20 s; keine Weiterleitungen folgen; Antworten höchstens 1 MiB.
- Zuordnung: keine Verbindung/Zeitablauf → `Unreachable`; Antwort ohne das erwartete JSON (auch die Heimnetz-Freigabe von Base, eine Router-Seite) → `NotAServer`; `404 accounts_off` → `AccountsOff`; `401 unauthorized` → `SignedOut`; `status.api != 1` → `Unsupported`; übrige Codes nach ihrem `error`.
- Kein Fehler und kein `Debug` enthält Adresse mit Zugang, Passwort oder Code.

- [ ] **Step 1: Tests schreiben** (gegen den echten Testserver): `round_trip` (einlösen, `me`, `devices`, Gerätecode holen und mit zweitem Client einlösen, Passwort prüfen und ändern, Gerät entfernen → `me` gibt `SignedOut`); `each_error_maps` (falsches Passwort, abgelaufener und unbekannter Code, schwaches Passwort, gesperrter Nutzer, sechster Versuch → `TooManyAttempts` mit `retry_after_s > 0`); `server_without_accounts` → `status().accounts == false`, `login` → `AccountsOff`; `closed_port_is_unreachable` (Port 1); `other_web_server_is_not_a_server` (kleiner `TcpListener` im Test, der `200 text/html` antwortet); `address_is_normalised` (`AccountClient::new("127.0.0.1:port")?.address()` endet auf `/` und beginnt mit `http://`) (Review Focus 3); `bad_address`.
- [ ] **Step 2:** schlagen fehl. **Step 3:** Schreiben. **Step 4:** `cargo test -p core-sync` grün; `cargo check -p core-sync --target aarch64-apple-ios` falls das Ziel installiert ist, sonst im Bericht nennen; fmt, clippy.
- [ ] **Step 5:** Commit `Add the account client to core-sync`.

### Task 6: `core-storage` – Besitzer, Blick, Konten auf dem Gerät

**Files:**
- Modify: `crates/core-storage/src/migrations.rs`, `storage.rs`, `flights.rs`, `transfer.rs`, `media.rs`, `transaction.rs`, `lib.rs`, `error.rs`
- Create: `crates/core-storage/src/scope.rs`, `crates/core-storage/src/accounts.rs`
- Test: `crates/core-storage/tests/scope.rs`, `crates/core-storage/tests/accounts.rs`, Migrationstest in `migrations.rs`

**Interfaces:**
- Produces:

```rust
/// Whose entries the storage sees and writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Entries of no account: a device that never signed in.
    Unowned,
    Owner(Uuid),
    /// Signed out: reads find nothing, creating fails with `StorageError::NoOwner`.
    Nobody,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct OwnedCounts { pub tours: u64, pub routes: u64, pub flights: u64 }
pub struct AccountRow {            // Debug by hand: token and verifier redacted
    pub user_id: Uuid, pub login: String, pub display: String,
    pub server: String, pub device_id: Uuid,
    pub token: Option<String>, pub verifier: Option<String>,
    pub cursor: i64, pub added_at: i64, pub last_login_at: Option<i64>,
}
impl Storage {
    pub fn scope(&self) -> Scope;                         // `Unowned` after `open`
    pub fn set_scope(&mut self, scope: Scope);
    /// Runs `f` under another scope and restores the old one, also on error.
    pub fn with_scope<T>(&mut self, scope: Scope, f: impl FnOnce(&mut Storage) -> T) -> T;
    /// Not deleted, finished entries without owner; `flights` are tracks of the activity flight, `tours` the others.
    pub fn unowned_counts(&self) -> Result<OwnedCounts, StorageError>;
    /// Gives every entry without owner (all five tables, deleted ones too) to `owner`, in one transaction.
    pub fn claim_unowned(&mut self, owner: Uuid) -> Result<(), StorageError>;
    pub fn save_account(&mut self, row: &AccountRow) -> Result<(), StorageError>;   // insert or replace by user_id
    pub fn account(&self, user: Uuid) -> Result<Option<AccountRow>, StorageError>;
    pub fn list_accounts(&self) -> Result<Vec<AccountRow>, StorageError>;           // by added_at
}
```

**Migration 9** (nur Ergänzungen):

```sql
ALTER TABLE tracks ADD COLUMN owner BLOB;
ALTER TABLE routes ADD COLUMN owner BLOB;
ALTER TABLE flight_recordings ADD COLUMN owner BLOB;
ALTER TABLE transfer_devices ADD COLUMN owner BLOB;
ALTER TABLE transfer_uploads ADD COLUMN owner BLOB;
CREATE INDEX tracks_owner ON tracks (owner);
CREATE TABLE accounts (
    user_id BLOB PRIMARY KEY NOT NULL, login TEXT NOT NULL, display TEXT NOT NULL,
    server TEXT NOT NULL, device_id BLOB NOT NULL, token TEXT, verifier TEXT,
    cursor INTEGER NOT NULL DEFAULT 0, added_at INTEGER NOT NULL, last_login_at INTEGER
) STRICT;
```

**Regeln des Blicks** (gelten für jede öffentliche Methode von `Storage`):
- Jede Methode, die Tracks, Routen, Aufzeichnungen, gekoppelte Geräte oder Uploads **auflistet oder zählt**, liefert nur Zeilen mit `owner IS <Besitzer des Blicks>` (`Unowned` = `NULL`), bei `Nobody` nichts.
- Jede Methode, die eine dieser Zeilen **über ihre Kennung** liest oder ändert, behandelt eine Zeile eines anderen Besitzers wie eine nicht vorhandene (derselbe Fehler bzw. `None`/`Presence` wie heute bei „gibt es nicht“). Das gilt auch für alles, was an einem Track hängt: Abschnitte, Punkte, Medien, Flugbuch-Zeile (`flights`), `flight_apart`.
- Jede Methode, die eine dieser Zeilen **anlegt**, schreibt den Besitzer des Blicks; bei `Nobody` schlägt sie mit `StorageError::NoOwner` fehl. Trifft ein Anlegen mit fester Kennung (`import_track_with_ids`, `add_media_with_id`, `put_synced_route`, `add_recording`) auf eine Zeile eines anderen Besitzers, schlägt es mit `StorageError::OtherOwner` fehl und ändert nichts.
- **Ausnahmen, ohne Blick:** `transfer_device(id)` und `transfer_upload(id)` (der Empfang muss das Gerät finden, bevor er den Besitzer kennt; beide Zeilen bekommen dafür ein Feld `owner: Option<Uuid>`); `settings`; `accounts`; `transfer_base`, `transfer_sent`, `transfer_declined` (Seite von Trail, ein Konto je Gerät).
- `open_recording` und alles zur laufenden Aufzeichnung folgt dem Blick.

- [ ] **Step 1: Tests schreiben**
  - `migrations.rs` `migration_9_only_adds`: wie `migration_8_only_adds`, Ausgangsstand Schema 8 mit je einer Zeile in `tracks`, `routes`, `flights`, `flight_recordings`, `transfer_devices`, `transfer_uploads`, `track_media`, `settings`. Nach `migrate`: Version 9; jede alte Zeile ist noch da, mit den alten Werten und `owner` leer (der Vergleich hängt je alter Zeile der fünf Tabellen `,Null` an); neu sind nur Tabelle `accounts`, Index `tracks_owner` und die Spalten.
  - `scope.rs`, mit einer kleinen Tabelle der Methoden: für **jede** öffentliche Lese- und Listenmethode der Regeln oben ein Fall – zwei Besitzer `A`, `B` und „ohne“ legen je einen Track mit Abschnitt, Punkten, Foto, eine Route, eine Aufzeichnung, einen Flug, ein gekoppeltes Gerät, einen Upload an. Dann je Blick: Listen nennen genau das Eigene; Lesen, Umbenennen, Löschen, `load_track`, `list_media`, `media`, `flight`, `route_plan` einer fremden Kennung verhalten sich wie bei einer unbekannten Kennung, und die fremde Zeile ist danach unverändert (Vergleich unter dem Blick des Besitzers).
  - `nobody_sees_and_creates_nothing`: alle Listen leer; `create_track`, `save_route`, `add_recording`, `save_transfer_device` → `NoOwner`.
  - `same_id_of_another_owner_is_refused`: `import_track_with_ids` mit der Kennung eines Tracks von `A` unter Blick `B` → `OtherOwner`, Track von `A` unverändert.
  - `with_scope_restores`: auch wenn `f` einen Fehler zurückgibt.
  - `claim_gives_everything_unowned_to_one`: vorher `unowned_counts == {tours: 2, routes: 1, flights: 1}` (ein gelöschter und ein laufender Track zählen nicht mit), nachher `{0,0,0}`; unter `Owner(A)` sind alle da, auch der gelöschte in `deleted_tracks`; Zeilen von `B` unberührt.
  - `device_and_upload_by_id_ignore_the_scope` und tragen `owner`.
  - `accounts.rs`: `save_list_replace`; `debug_hides_token_and_verifier`.
- [ ] **Step 2:** `cargo test -p core-storage` – neue Tests schlagen fehl.
- [ ] **Step 3:** Schreiben. Den Besitzer an **einer** Stelle in SQL umsetzen (eine Hilfsfunktion, die Bedingung und Parameter für den aktuellen Blick liefert), nicht je Abfrage neu formulieren.
- [ ] **Step 4:** `cargo test -p core-storage` grün; `cargo test` für den ganzen Workspace grün (alle vorhandenen Tests laufen unter `Unowned` unverändert). fmt, clippy.
- [ ] **Step 5:** Commit `Give stored entries an owner and scope the storage`.

### Task 7: `core-app` – Anmelden, Sperren, Übernehmen

**Files:**
- Modify: `crates/core-app/Cargo.toml` (`core-sync`, `argon2`), `src/lib.rs`, `src/app.rs`, `src/error.rs`, `src/publish/mod.rs` (Adresse lesen), `src/receive/*` (Besitzer beim Empfang), `src/flights/*` nur falls eine Stelle den Blick umgeht
- Create: `crates/core-app/src/accounts.rs`
- Test: `crates/core-app/tests/accounts.rs`, Ergänzungen in `tests/receive_import.rs`, `tests/receive_flights.rs`

**Interfaces:**
- Consumes: `core_sync::{AccountClient, SyncError, wire::*, text::*, link::*}`, `core_storage::{Scope, AccountRow, OwnedCounts}`.
- Produces:

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)] #[serde(rename_all = "snake_case")]
pub enum SessionState { NoAccounts, SignedOut, SignedIn }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountInfo { pub user_id: Uuid, pub login: String, pub display: String, pub server: String,
                         /// The device still has its access to the server.
                         pub connected: bool }
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountsOverview { pub state: SessionState, pub current: Option<AccountInfo>,
                              pub accounts: Vec<AccountInfo>,
                              /// What a first sign-in would take over; `None` if nothing.
                              pub unowned: Option<OwnedCounts> }
pub enum SignIn { Password { login: String, password: String }, Invite { code: String, password: String },
                  DeviceCode { code: String } }                 // Debug by hand, redacted
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)] #[serde(rename_all = "snake_case")]
pub enum Unlocked { Online, /// Checked with the verifier kept on this device.
                    Offline, /// The account belongs to another server address than the one set.
                    OtherServer }
impl App {
    /// Which app this is; `Base` unless told otherwise. Called once after `open`.
    pub fn set_app_kind(&self, kind: AppKind);
    pub fn accounts(&self) -> Result<AccountsOverview, AppError>;
    /// The address accounts use. Base: the setting `publish.server`; Trail: `maps.server_source`. Empty if none.
    pub fn account_server(&self) -> Result<String, AppError>;
    pub fn set_account_server(&self, address: &str) -> Result<String, AppError>;
    /// Signs this device in at the server and opens the account here.
    /// `claim`: the user agreed that the entries without owner become this account's.
    pub fn sign_in(&self, how: SignIn, device_name: &str, claim: bool) -> Result<AccountInfo, AppError>;
    /// Base: opens an account already on this device after checking the password.
    pub fn unlock(&self, user: Uuid, password: &str) -> Result<Unlocked, AppError>;
    /// Base: back to the sign-in page; nothing is removed.
    pub fn lock(&self) -> Result<(), AppError>;
    /// Trail: opens the one account of this device without a password; no-op without one.
    pub fn resume_account(&self) -> Result<AccountsOverview, AppError>;
    /// Trail: tells the server to forget this device (best effort) and drops the access here. The entries stay.
    pub fn sign_out_device(&self) -> Result<(), AppError>;
    pub fn account_devices(&self) -> Result<Vec<DeviceInfo>, AppError>;
    pub fn remove_account_device(&self, device: Uuid) -> Result<(), AppError>;
    /// `zerogrid://login?…` for "Gerät hinzufügen", and the seconds it is valid.
    pub fn device_login_link(&self) -> Result<(String, u64), AppError>;
    pub fn change_account_password(&self, old: &str, new: &str) -> Result<(), AppError>;
}
```

- Neue Varianten von `AppError` (mit Code für die Oberflächen, wie die vorhandenen): `ClaimNeeded(OwnedCounts)`, `OtherAccountOnDevice`, `NoServerAddress`, `NotSignedIn`, `AccountGone` (Gerät am Server abgemeldet), `AccountDisabled`, `WrongPassword`, `NoLocalPassword` (Server nicht erreichbar und kein Prüfwert), `Sync(SyncError)`.

**Festlegungen:**
- **Zustand beim Öffnen** (`App::open`): keine Zeile in `accounts` → Blick `Unowned`, Zustand `NoAccounts`; sonst Blick `Nobody`, Zustand `SignedOut`. Base bleibt dabei bis `unlock`; Trail ruft gleich `resume_account`, das bei genau einem Konto den Blick `Owner` setzt (auch wenn der Zugang fehlt; dann `connected == false`).
- **`sign_in`, Reihenfolge** (Review Focus 5): (1) Adresse vorhanden, sonst `NoServerAddress`; (2) gibt es Einträge ohne Besitzer und `claim == false` → `ClaimNeeded`, **bevor** irgendetwas an den Server geht; (3) gibt es schon ein anderes Konto auf dem Gerät und die App ist nicht `Base` → `OtherAccountOnDevice` – das lässt sich bei `Password` erst nach der Antwort des Servers sicher sagen: dann wird das eben entstandene Gerät am Server sofort wieder entfernt und der Fehler gemeldet; (4) Anfrage; (5) in **einer** Datenbank-Transaktion: Konto speichern (Zugang, Prüfwert, Adresse), Einträge ohne Besitzer übernehmen, falls welche da sind; (6) Blick `Owner`.
- Schlägt Schritt 5 fehl, wird das Gerät am Server wieder entfernt (best effort) und der Fehler gemeldet.
- **Lokaler Prüfwert:** Argon2id mit denselben Werten wie der Server über `normalize_password`, als PHC-Text in `accounts.verifier`. Er wird bei `sign_in` mit Passwort, bei jedem `unlock` mit `Online` und bei `change_account_password` neu geschrieben. Bei `SignIn::DeviceCode` gibt es keinen; ein solches Konto lässt sich in Base ohne Server nicht öffnen (`NoLocalPassword`). (Base selbst meldet sich nie per Gerätecode an; das ist der Weg der Handys.)
- **`unlock`:** Stimmt die Adresse des Kontos nicht mit der eingestellten überein → nur lokale Prüfung, Ergebnis `OtherServer`, der Zugang wird an niemanden geschickt (Review Focus 3). Sonst `check_password` am Server: Ok → Prüfwert erneuern, `Online`; `WrongCredentials` → `WrongPassword` (der lokale Prüfwert zählt dann **nicht**); `SignedOut` → Zugang löschen, `AccountGone`; `Disabled` → `AccountDisabled`; `TooManyAttempts` weiterreichen; `Unreachable`/`NotAServer`/`AccountsOff` → lokale Prüfung, `Offline` oder `WrongPassword`/`NoLocalPassword`. Fehlt der Zugang (früher `AccountGone`), geht `unlock` nicht; die Oberfläche bietet „neu anmelden“ über `sign_in` an, das ein vorhandenes Konto desselben Nutzers wieder verbindet.
- Lokale Fehlversuche in Base: nach 5 in Folge je Konto 30 s Pause (im Speicher), damit sich das Passwort ohne Server nicht beliebig raten lässt.
- `account_devices`, `remove_account_device`, `device_login_link`, `change_account_password` brauchen `SignedIn` und einen Zugang, sonst `NotSignedIn`; antwortet der Server `SignedOut`, wird der Zugang gelöscht und `AccountGone` gemeldet.
- **Adresse:** `account_server` liest in Base dieselbe Einstellung wie das Veröffentlichen, in Trail die Adresse des Kartenservers; `set_account_server` schreibt dieselbe. Es gibt keine dritte Einstellung. `core_sync::text::normalize_address` und `publish::normalise_address` müssen für alle Eingaben aus dem Test dieselbe Form liefern; wenn nicht, benutzt `publish` künftig die aus `core-sync`.
- **Direktes Senden an Base** (Spec, Festlegung 6): Koppeln legt das Gerät unter dem aktuellen Blick an (bei `Nobody` ist Koppeln nicht möglich). Der Empfang liest das Gerät ohne Blick und führt alles Weitere (Abgleich vorab, Upload-Zeile, Import, Rückfrage, Antwort) über `with_scope(Besitzer des Geräts)` aus, egal wer angemeldet ist. `TransferEvent` bekommt ein Feld `owner: Option<Uuid>`. Die Liste der gekoppelten Geräte und der Rückfragen folgt dem Blick.
- Kein öffentlicher Wert, Fehler oder `Debug` enthält Passwort, Zugang, Code oder Prüfwert.

- [ ] **Step 1: Tests schreiben** (`tests/accounts.rs`, echter Testserver, Datenbank im Wegwerf-Ordner):
  - `first_sign_in_takes_over_after_asking`: zwei Touren und eine Route ohne Besitzer; `sign_in(Invite, claim=false)` → `ClaimNeeded({2,1,0})`; am Server hat der Nutzer danach **kein** Gerät und der Code ist noch gültig (Review Focus 5); mit `claim=true` → Ok, `list_tracks` nennt beide, `accounts().state == SignedIn`.
  - `two_accounts_see_their_own`: `alex` meldet sich an und legt eine Tour an; `lock`; `kim` meldet sich an (`sign_in`), sieht keine Tour, legt eine an; `lock`; `unlock(alex)` → genau die Tour von `alex`.
  - `locked_shows_nothing`: nach `lock` ist `list_tracks` leer, `start_recording` und `import_gpx` schlagen fehl, `accounts().state == SignedOut` mit beiden Konten in `accounts`.
  - `reopen_starts_signed_out` (Base) und `resume_account_opens_the_one_account` (Trail), auch nach `sign_out_device` (`connected == false`, Touren sichtbar).
  - `unlock_online_offline_wrong`: richtiges Passwort bei laufendem Server → `Online`; Server gestoppt → `Offline`; falsches Passwort in beiden Fällen → `WrongPassword`; am Server geändertes Passwort (zweiter Client): altes Passwort bei laufendem Server → `WrongPassword`, neues → `Online`, danach offline gilt das neue.
  - `unicode_password_unlocks_offline` (Review Focus 1): angemeldet mit NFD, offline entsperrt mit NFC.
  - `device_removed_at_the_server`: zweiter Client entfernt das Gerät; `unlock` → `AccountGone`, `accounts()` zeigt `connected == false`; `sign_in(Password)` desselben Nutzers verbindet es wieder, Touren unverändert da.
  - `disabled_account`: → `AccountDisabled`.
  - `other_server_address` (Review Focus 3): nach der Anmeldung `set_account_server` auf einen zweiten Testserver; `unlock` → `OtherServer`; die Protokollzeilen des zweiten Servers enthalten keine Anfrage an `/api/v1/password/check` oder `/me`. Und: dieselbe Adresse in anderer Schreibweise gesetzt → weiter `Online`.
  - `publish_and_accounts_normalise_alike`: Tabelle von Eingaben aus Aufgabe 1 durch beide Funktionen.
  - `second_account_on_a_phone_is_refused`: `set_app_kind(Trail)`, anderes Konto → `OtherAccountOnDevice`, und der Server hat für diesen Nutzer danach kein Gerät.
  - `five_wrong_local_tries_wait`.
  - `devices_link_and_password`: `account_devices` nennt dieses Gerät mit `current`; `device_login_link` lässt sich von einem zweiten `App` (Trail) mit `SignIn::DeviceCode` einlösen; `change_account_password` → offline gilt das neue.
  - `no_secret_in_errors_and_debug`.
  - `tests/receive_import.rs`, neu: `tour_goes_to_who_paired_the_phone` – `kim` koppelt ein Gerät, `lock`, `unlock(alex)`; das Gerät sendet eine Tour; unter `alex` ist sie nicht in `list_tracks`, das Ereignis trägt `owner == kim`; nach `lock`/`unlock(kim)` ist sie da. `receiving_works_while_signed_out`. Entsprechend ein Fall in `tests/receive_flights.rs`. `pairing_needs_someone_signed_in` (bei `SignedOut` schlägt das Erzeugen eines Kopplungscodes fehl; bei `NoAccounts` geht es wie heute).
- [ ] **Step 2:** schlagen fehl. **Step 3:** Schreiben. **Step 4:** `cargo test -p core-app` und `cargo test` grün; fmt, clippy.
- [ ] **Step 5:** Commit `Sign in, lock and take over entries in the app core`.

---

# Teil C: Base

### Task 8: Base – Kommandos und Ereignisse

**Files:**
- Create: `apps/base/src-tauri/src/account.rs`
- Modify: `apps/base/src-tauri/src/main.rs` (Kommandos anmelden), `transfer.rs`, `events.rs`, `error.rs`, `close.rs`
- Test: Unit-Tests in `account.rs`; die Oberfläche prüft Aufgabe 9

**Interfaces:**
- Consumes: alles aus Aufgabe 7.
- Produces (Tauri-Kommandos, Namen fest; Ergebnisse als JSON der Typen aus Aufgabe 7):

| Kommando | Parameter | Ergebnis |
|---|---|---|
| `account_overview` | – | `AccountsOverview` plus `server: String` |
| `account_set_server` | `address` | normalisierte Adresse |
| `account_sign_in` | `login`, `password`, `claim` | `AccountInfo` |
| `account_redeem_invite` | `code`, `password`, `claim` | `AccountInfo` |
| `account_unlock` | `userId`, `password` | `Unlocked` |
| `account_lock` | – | – |
| `account_devices` | – | `[DeviceInfo]` |
| `account_remove_device` | `deviceId` | – |
| `account_device_code` | – | `{ svg: String, code: String, expiresInS: u64 }` (QR als SVG wie beim Koppeln; `code` schon als `XXXX-XXXX-XXXX`) |
| `account_change_password` | `old`, `new` | – |

**Festlegungen:**
- Gerätename von Base: der Rechnername (`hostname`), sonst „Base“. Base lässt `set_app_kind` beim Standard `Base`.
- Fehler gehen als vorhandener `CommandError` mit einem festen `code` je `AppError`-Variante an die Oberfläche (`claim_needed` mit den drei Zahlen, `wrong_password`, `account_gone`, `account_disabled`, `no_server_address`, `too_many_attempts` mit `retryAfterS`, `unreachable`, `not_a_server`, `accounts_off`, `invalid_code`, `expired_code`, `weak_password`, `wrong_credentials`, `no_local_password`).
- Nach `account_lock`, `account_unlock`, `account_sign_in`, `account_redeem_invite` sendet Base das Ereignis `account-changed` mit dem neuen `AccountsOverview`. Die Oberfläche lädt daraufhin alles neu, was dem Blick folgt.
- `account_lock` wartet zuerst, bis das Sichern einer Notiz in Arbeit durch ist (derselbe Weg wie beim Schließen in `close.rs`), und verweigert mit einem eigenen Code `busy`, solange in Base eine Aufzeichnung läuft.
- Ereignisse des Empfangs (`TransferEvent`), deren `owner` nicht der angemeldete Nutzer ist, reicht `transfer.rs` nicht an die Oberfläche weiter. Sie gehen nicht verloren: Rückfragen und Touren stehen in der Datenbank und erscheinen nach dem Wechsel.
- Laufende Arbeiten des alten Nutzers (Transkription, Bildumwandlung), die nach dem Sperren fertig werden, schreiben unter ihrem eigenen Besitzer weiter (`with_scope`) oder werden vor dem Sperren angehalten; sie dürfen weder fehlschlagen noch beim neuen Nutzer landen. Die Aufgabe nennt im Bericht, welche Arbeiten es gibt und welchen der beiden Wege sie gewählt hat.

- [ ] **Step 1:** Unit-Tests: `every_app_error_has_a_code` (jede neue Variante → nicht-leerer, eindeutiger Code); `events_of_others_are_dropped`.
- [ ] **Step 2:** Schreiben; Kommandos in `generate_handler!` eintragen.
- [ ] **Step 3:** `cargo test`, fmt, clippy; Base starten (wie in der README) mit Wegwerf-Ordner: startet ohne Konto wie bisher.
- [ ] **Step 4:** Commit `Add account commands to Base`.

### Task 9: Base – Anmeldeseite, Menü, „Konto“, Selbsttest – Ende Teil C

**Files:**
- Create: `apps/base/ui/src/account.ts`
- Modify: `apps/base/ui/index.html`, `src/api.ts`, `src/shell.ts`, `src/main.ts`, `src/publish.ts` (Verweis „Konto anmelden“), `src/style.css`, `src/i18n/de.ts`, `src/diagnostics.ts`, `apps/base/src-tauri/src/selftest.rs`, `commands.rs`, `README.md`

**Interfaces:**
- Consumes: Kommandos und `account-changed` aus Aufgabe 8.
- Produces: `export class AccountGate { constructor(host); refresh(): Promise<void> }` (Anmeldeseite über allem) und `export class AccountPanel { refresh(): Promise<void> }` (Abschnitt „Konto“).

**Oberfläche** (Aufbau wie in den Bildern der Spec, Stil der vorhandenen Bereiche):
- **Kein Konto** (`no_accounts`): Base wie heute. In „Karten → Server“ unter der Statuszeile zwei Verweise `account-first-login` „Konto anmelden“ und `account-first-invite` „Einladung einlösen“, nur wenn der Server Konten hat (`status.accounts`).
- **Anmeldeseite** (`signed_out`), deckt alle Bereiche ab; Karte, Listen und Tastenkürzel dahinter sind nicht bedienbar: Überschrift „Wer bist du?“; je Konto ein Knopf `account-pick` mit dem Anzeigenamen (das zuletzt angemeldete ist vorgewählt); Feld `account-password` (`type=password`), Knopf `account-unlock` „Anmelden“, Enter löst ihn aus; darunter `account-other` „Anderes Konto anmelden“ (Felder Anmeldename, Passwort) und `account-invite` „Einladung einlösen“ (Felder Code, Passwort, Passwort wiederholen). Ist noch keine Serveradresse gesetzt, steht darüber das Feld `account-server` „Adresse des Servers“.
- Meldungen unter dem Feld (`account-message`): „Passwort falsch“ · „Zu viele Versuche. Bitte in {n} Sekunden noch einmal.“ · „Server nicht erreichbar. Dieses Konto wurde auf diesem Rechner noch nie mit Passwort angemeldet.“ · „Dieses Gerät wurde am Server abgemeldet. Bitte neu anmelden.“ (öffnet „Anderes Konto anmelden“ mit vorbelegtem Namen) · „Dieses Konto ist gesperrt.“ · „Der Code ist abgelaufen oder schon benutzt.“ · „Den Code gibt es nicht.“ · „Das Passwort braucht mindestens 8 Zeichen.“ · „Die Passwörter stimmen nicht überein.“ · „Unter dieser Adresse antwortet kein ZeroGrid-Server“ · „Dieser Server hat keine Konten eingerichtet.“
- Nach `Offline`: Hinweis oben im Abschnitt „Konto“ „Server nicht erreichbar – angemeldet mit dem auf diesem Rechner gespeicherten Passwort“. Nach `OtherServer`: „Dieses Konto gehört zu einem anderen Server ({Adresse}).“
- **Übernahme:** Antwortet die Anmeldung mit `claim_needed`, fragt ein Dialog: „Die {t} Touren, {r} Routen und {f} Flüge auf diesem Rechner gehören künftig zum Konto ‚{Name}‘. Fortfahren?“ mit „Übernehmen“ und „Abbrechen“. Zahlen, die 0 sind, werden ausgelassen. „Übernehmen“ wiederholt die Anmeldung mit `claim: true`.
- **Menü des Nutzers:** oben rechts im Gerüst `account-menu` mit dem Anzeigenamen; Einträge „Konto“ (öffnet den Abschnitt) und `account-lock` „Abmelden“. Bei `no_accounts` gibt es das Menü nicht.
- **Abschnitt „Konto“** (`account-panel`): Zeile „{Anzeigename} ({login}) · Server {Adresse}“; Liste `account-devices` mit Name, App („Base“, „Trail“, „Sky“), „seit {Datum}“, „zuletzt {relativ}“, bei diesem Rechner „(dieser Rechner)“ statt des Knopfs, sonst „Abmelden“ mit Rückfrage „{Name} abmelden? Das Gerät kann danach nicht mehr auf dein Konto zugreifen.“; Knopf `account-add-device` „Gerät hinzufügen“ zeigt QR-Code, den Code als Text und „gilt 10 Minuten“; schließt sich nach Ablauf; Knopf `account-change-password` „Passwort ändern“ (altes, neues, Wiederholung).
  Nicht in diesem Meilenstein: Stand des Abgleichs, „Jetzt abgleichen“, „Dieses Konto von diesem Rechner entfernen“.
- Nach `account-changed`: Tourliste, Flugbuch, Routen, Rückfragen, gekoppelte Geräte, offene Tour und Fotofenster werden neu geladen bzw. geschlossen; nichts vom vorherigen Nutzer bleibt sichtbar (auch nicht in Karte, Seitenleiste, Suche nach Touren). Das Passwortfeld wird nach jedem Versuch geleert.

**Selbsttest** `OUTDOOR_SELFTEST_ACCOUNTS=<Adresse>` mit `OUTDOOR_SELFTEST_ACCOUNTS_CODES=<Code für alex>,<Code für kim>`:
- Läuft nur mit Wegwerf-Ordnern (in `selftest.rs` zu `asks_for_folders` hinzufügen). Legt vor dem Öffnen des Kerns zwei Touren ohne Besitzer an (derselbe Weg wie `OUTDOOR_SELFTEST_TOURS`).
- Ablauf mit echten Maus- und Tastatureingaben: „Karten → Server“ Adresse eintippen, prüfen → „Einladung einlösen“ → Code 1 und Passwort tippen → Dialog zur Übernahme nennt 2 Touren → „Übernehmen“ → Tourliste zeigt 2, Menü zeigt „Alex“; „Konto“ zeigt ein Gerät „(dieser Rechner)“; „Gerät hinzufügen“ zeigt ein SVG und einen Code im Format; „Abmelden“ → Anmeldeseite, Tourliste dahinter nicht erreichbar (Klick auf eine Stelle der Liste öffnet nichts); falsches Passwort → „Passwort falsch“; „Einladung einlösen“ mit Code 2 → kein Übernahme-Dialog, Tourliste leer, Menü „Kim“; „Abmelden“ → `alex` wählen, richtiges Passwort → 2 Touren; zuletzt Adresse auf Port 1 dieses Rechners stellen, abmelden, anmelden → Hinweis „gespeicherten Passwort“. Ergebnis als JSON ohne Adresse, Codes und Passwörter; App beendet sich.

- [ ] **Step 1:** HTML, Texte, `api.ts`, `account.ts`, Einbau in `shell.ts`/`main.ts`/`publish.ts`.
- [ ] **Step 2:** Selbsttest schreiben; README: Zeile in der Tabelle der Selbsttests, Abschnitt „Konten in Base“ (anmelden, wechseln, „das Passwort ist Sichtschutz: die Daten beider Nutzer liegen unverschlüsselt im selben Ordner“).
- [ ] **Step 3: Selbsttest ausführen**

```
D=$(mktemp -d); K=$(target/debug/zerogrid-server new-key)
printf 'library = "%s/lib"\ndata = "%s/data"\nupload_key = "%s"\nlisten = "127.0.0.1:18771"\n' "$D" "$D" "$K" > "$D/server.toml"
target/debug/zerogrid-server --config "$D/server.toml" &
C1=$(target/debug/zerogrid-server --config "$D/server.toml" user add alex --display Alex | head -1)
C2=$(target/debug/zerogrid-server --config "$D/server.toml" user add kim --display Kim | head -1)
T=$(mktemp -d); OUTDOOR_DATA_DIR="$T" OUTDOOR_DATA="$T/data" \
  OUTDOOR_SELFTEST_ACCOUNTS=127.0.0.1:18771 OUTDOOR_SELFTEST_ACCOUNTS_CODES="$C1,$C2" <Base starten wie in der README>
```

Erwartet: JSON mit `"ok": true` und allen Schritten `true`. Dazu Typprüfung und Build der UI wie in der README, `cargo test`, fmt, clippy, und die vorhandenen Selbsttests `OUTDOOR_SELFTEST_TOURS`, `OUTDOOR_SELFTEST_TRANSFER`, `OUTDOOR_SELFTEST_FLIGHTS`, `OUTDOOR_SELFTEST_PUBLISH` laufen unverändert durch (ohne Konto).
- [ ] **Step 4:** Mit `OUTDOOR_SNAPSHOT` je ein Bild der Anmeldeseite und des Abschnitts „Konto“ erzeugen und ansehen.
- [ ] **Step 5:** Commit `Add sign-in page, user menu and account section to Base`.
- [ ] **Step 6: Anhalten.** Dem Nutzer zeigen: Selbsttest-Ergebnis, beide Bilder, und wie er es von Hand ausprobiert (Server lokal starten, zwei Nutzer anlegen, in einer **Kopie** seines Datenordners anmelden). Ausdrücklich sagen: Die erste Anmeldung im echten Datenordner ordnet alle vorhandenen Touren dem Konto zu und lässt sich nicht zurücknehmen; vorher den Datenordner sichern. Auf Freigabe warten.

---

# Teil D: Trail

### Task 10: `core-ffi` – Aufrufe für Trail

**Files:**
- Create: `crates/core-ffi/src/account.rs`
- Modify: `crates/core-ffi/src/lib.rs`, `crates/core-ffi/src/share.rs` (nur falls die Serveradresse dort gesetzt wird)
- Test: Unit-Tests in `account.rs` (wie die vorhandenen in `core-ffi`)

**Interfaces:**
- Consumes: Aufgabe 7. `CoreApp` ruft nach dem Öffnen `set_app_kind(AppKind::Trail)`; die Serveradresse der Konten ist damit die vorhandene Einstellung „Server“ (`maps.server_source`).
- Produces (`uniffi`, Methoden von `CoreApp`):

```rust
#[derive(uniffi::Record)] pub struct AccountStatus {
    /// `no_account`, `signed_in` or `disconnected` (the entries are here, the access is gone).
    pub state: String, pub login: String, pub display: String, pub server: String,
    /// What a first sign-in would take over.
    pub unowned_tours: u64, pub unowned_routes: u64 }
#[derive(uniffi::Enum)] pub enum ScannedCode { Invite { code: String, server: Option<String> },
                                               Login { code: String, server: String }, Other }
fn account_status(&self) -> Result<AccountStatus, CoreError>;
fn account_sign_in(&self, login: String, password: String, device_name: String, claim: bool) -> Result<AccountStatus, CoreError>;
fn account_redeem_invite(&self, code: String, password: String, device_name: String, claim: bool) -> Result<AccountStatus, CoreError>;
fn account_redeem_device_code(&self, code: String, device_name: String, claim: bool) -> Result<AccountStatus, CoreError>;
fn account_sign_out(&self) -> Result<(), CoreError>;
fn account_scan(&self, text: String) -> ScannedCode;
```

- `CoreError` bekommt die Fälle aus Aufgabe 7 mit denselben Codes wie in Base; `claim_needed` trägt die Zahlen.
- `CoreApp` ruft beim Öffnen danach `resume_account` auf.
- Wird in Trail die Serveradresse geändert und es gibt ein Konto für eine andere Adresse, meldet die FFI das Gerät ab (`sign_out_device`, ohne Anfrage an die **neue** Adresse); `state` wird `disconnected`.

- [ ] **Step 1:** Tests: `status_without_account`; `scan_tells_the_kinds` (`zerogrid://pair?…` → `Other`); `changing_the_server_disconnects` (gegen zwei Testserver, der neue bekommt keine Anfrage mit Zugang).
- [ ] **Step 2:** Schreiben; Bindings erzeugen wie in der README von Trail beschrieben (der erzeugte Swift-Code entsteht auf dem Mac).
- [ ] **Step 3:** `cargo test -p core-ffi`, `cargo test`, fmt, clippy.
- [ ] **Step 4:** Commit `Expose accounts to Trail`.

### Task 11: Trail – Seite „Konto“ und Übergabe – Ende Meilenstein 1

**Files:**
- Create: `apps/trail/ZeroGridTrail/Account/AccountView.swift`, `Account/AccountController.swift`, `docs/superpowers/plans/2026-12-04-uebergabe-konten-mac.md`
- Modify: die Ansicht mit dem Feld „Server“ in `apps/trail/ZeroGridTrail/Regions/`, der QR-Scanner in `Transfer/` (und der für Karten), `apps/trail/project.yml` falls Dateien dort gelistet sind

**Interfaces:**
- Consumes: Aufgabe 10.

**Oberfläche** (im Stil der vorhandenen Einstellungen; unter Linux nur geschrieben, nicht gebaut):
- Unter dem Feld „Server“ ein Eintrag „Konto“. Er ist ausgegraut mit dem Hinweis „Zuerst die Adresse des Servers eintragen“, solange keine gesetzt ist.
- `no_account`: „Anmelden“ (Anmeldename, Passwort), „Code scannen“, „Einladungscode eingeben“ (Code, Passwort, Wiederholung).
- „Code scannen“ nimmt nur `zerogrid://invite?` und `zerogrid://login?`. Die Scanner für Karten und fürs Koppeln lehnen diese Codes mit „Das ist ein Code für ein Konto. Bitte unter ‚Konto‘ scannen.“ ab; der Konto-Scanner lehnt die anderen mit „Das ist kein Code für ein Konto.“ ab. Nennt der Code einen Server und ist keine oder eine andere Adresse eingetragen, fragt Trail „Server {Adresse} verwenden?“.
- Bei einer Einladung fragt Trail nach dem Scannen nach dem neuen Passwort; ein `login`-Code meldet sofort an.
- Antwort `claim_needed`: „Die {t} Touren und {r} Routen auf diesem iPhone gehören künftig zum Konto ‚{Name}‘.“ mit „Übernehmen“ und „Abbrechen“.
- `signed_in`: „Angemeldet als {Anzeigename}“, Adresse des Servers, „Abmelden“ mit Rückfrage „Abmelden? Deine Touren bleiben auf diesem iPhone.“.
- `disconnected`: „Nicht mehr mit dem Server verbunden“ und „Neu anmelden“ (Anmeldename vorbelegt).
- Anderes Konto: „Auf diesem iPhone liegen Touren des Kontos ‚{Name}‘. Ein anderes Konto lässt sich erst mit einer späteren Version anmelden.“
- Gerätename: `UIDevice.current.name`.
- Fehlertexte wie in Base (Aufgabe 9), ohne Rechner-Bezug.
- Nicht in diesem Meilenstein: Stand des Abgleichs, Schalter für Mobilfunk.

**Übergabe für den Mac** (`2026-12-04-uebergabe-konten-mac.md`, Aufbau wie `2026-12-03-uebergabe-server-mac.md`): Bauen; Testserver im Heimnetz starten und zwei Nutzer anlegen; dann der Reihe nach prüfen und Ergebnis eintragen:
1. Ohne Konto arbeitet Trail wie bisher (aufzeichnen, an Base senden, Karte laden).
2. Einladungscode eintippen, Passwort setzen → Frage zur Übernahme nennt die richtige Zahl → angemeldet.
3. In Base erscheint das iPhone unter „Konto → Geräte“.
4. „Gerät hinzufügen“ in Base, in Trail (nach „Abmelden“) scannen → angemeldet ohne Passwort.
5. In Base das iPhone abmelden → Trail zeigt beim nächsten Öffnen von „Konto“ „Nicht mehr mit dem Server verbunden“; Touren sind noch da.
6. Die drei Scanner lehnen die jeweils falschen Codes mit dem richtigen Text ab.
7. Passwort mit Umlaut am iPhone gesetzt, in Base damit angemeldet.
8. Tour der Frau: ihr iPhone mit Base koppeln, während sie angemeldet ist; abmelden, der Nutzer meldet sich an; sie sendet eine Tour direkt an Base → erscheint nicht beim Nutzer, nach dem Wechsel bei ihr.

- [ ] **Step 1:** Swift schreiben. **Step 2:** Übergabe schreiben.
- [ ] **Step 3:** `cargo test`, fmt, clippy (Swift bleibt ungeprüft; im Bericht so benennen).
- [ ] **Step 4:** Commit `Add the account page to Trail and the Mac handover`.
- [ ] **Step 5: Anhalten.** Dem Nutzer die Übergabe zeigen. Gemerged wird erst nach seinem Test auf Mac und iPhone, wie beim Server-Vorhaben.

---

## Was dieser Plan bewusst auslässt

- Einträge und Dateien am Server, Abgleich, Zeichen je Tour, Schalter für Mobilfunk (Meilenstein 2).
- „Dieses Konto von diesem Rechner entfernen“ und der Wechsel des Kontos in Trail (Meilenstein 2).
- Routen (3), Sky und Flüge (4).
- Offene Kleinigkeiten aus dem Server-Vorhaben, die nicht in der Spec stehen (Abbruch eines hängenden Downloads, Zeile „wird geladen“ in Sky, Fehlertexte für `400 incomplete_body` und `507`).
