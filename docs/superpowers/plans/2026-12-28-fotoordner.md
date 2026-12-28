# Fotoordner (Etappe 1 von „Fotoordner und Personen“) – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base kennt Fotoordner dauerhaft, ordnet ihre Fotos wie Tourenfotos ein und zeigt alle Fotos aus Ordnern und Touren in einem neuen, durchsuchbaren Bereich „Fotos“.

**Architecture:** Ein neuer Baustein `crates/photo-library` hält `photos.sqlite`, liest Ordner ein und macht Vorschauen; er kennt weder Tauri noch Touren. Base verbindet ihn mit Konten, Tourenfotos und dem vorhandenen Einordnungslauf, der künftig beide Arten von Fotos nimmt. Die Seite bekommt einen Bereich „Fotos“: Suche in der Seitenleiste, Raster nach Monaten in der großen Fläche.

**Tech Stack:** Rust 2024, rusqlite, rayon, picture-tools (ffmpeg), Tauri 2.12, TypeScript ohne Framework.

**Spec:** `docs/superpowers/specs/2026-12-28-fotoordner-personen-design.md`. Dieser Plan baut nur „Etappe 1“; alles zu Gesichtern, Namen und Personen ist Etappe 2.

## Global Constraints

- Branch `feature/fotoordner-personen`. Nicht pushen ohne Nachfrage. Halt nach Aufgabe 9.
- In einem Fotoordner wird nichts geschrieben, umbenannt, verschoben oder gelöscht, auch keine Hilfsdatei. Dateien werden nur lesend geöffnet.
- Keine Pfade, Dateinamen, Stichwörter, Sätze oder Suchwörter in Logs und Fehlertexten; nur Codes und Zahlen.
- Das Repo ist öffentlich: Fixtures sind gezeichnet und erfunden.
- `outdoor.sqlite` bleibt bei Schema 18. Alles Neue liegt in `photos.sqlite` (eigenes `user_version`, beginnt bei 1) und im Ordner `photo-previews`.
- Jede Abfrage geht über den Besitzer (`Option<Uuid>`, wie `owner_of(scope)`). Ein Konto sieht nichts vom anderen.
- Lässt sich `photos.sqlite` nicht öffnen, startet Base trotzdem; nur der Bereich „Fotos“ meldet den Fehler. Die Datei wird dabei nicht verändert.
- Formate: JPEG, HEIC, PNG, WebP (`picture_tools::Format::of`, nicht die Endung).
- Eine Suche über 50.000 Fotos antwortet in höchstens 0,3 s (Release-Build).
- In der Oberfläche heißt es weiter „einordnen“, nicht „beschreiben“.
- Code und Kommentare englisch, Oberfläche und Doku deutsch. Neue Dateien statt weiterer Zeilen in `tours.ts`, `photos.ts`, `main.ts`; Dateien möglichst unter 400 Zeilen.

## Review Focus

- Die SSD wird mitten im Einlesen abgezogen: Kein Foto gilt als fehlend, der Lauf endet mit „nicht angeschlossen“ (Aufgabe 2).
- Der Einhängepunkt ist da, aber leer: wie abgezogen, nicht „alles gelöscht“ (Aufgabe 2).
- Dateiname ohne gültiges UTF-8, mit Umlauten in zerlegter Form oder mit Zeilenumbruch: Foto wird gelesen und lässt sich öffnen (Aufgabe 2).
- Eine Datei ändert sich, während sie gelesen wird, oder ist nur halb kopiert: Sie zählt als unlesbar und wird beim nächsten Einlesen erneut versucht (Aufgabe 2).
- Der gewählte Ordner enthält den Datenordner von Base: Dessen Inhalt wird übersprungen (Aufgabe 2).

---

### Task 1: Speicher für Ordner und Fotos

**Files:** Create `crates/photo-library/{Cargo.toml,src/lib.rs,src/store.rs,src/store/tests.rs}`; Modify `Cargo.toml` (Workspace).

**Interfaces – Produces:**
```rust
pub type Owner = Option<Uuid>;
pub struct Library { /* photos.sqlite */ }
pub struct Folder { pub id: Uuid, pub path: PathBuf, pub read_at_ms: Option<i64>, pub state: FolderState, pub photos: usize, pub left_out: LeftOut }
pub enum FolderState { Ready, Away }                 // Away: "nicht angeschlossen"
pub struct LeftOut { pub videos: usize, pub raw: usize, pub links: usize, pub unreadable: usize }
/// `day_only`: from a file name.
pub struct Taken { pub local_ms: i64, pub day_only: bool }
pub struct LibraryPhoto { pub id: Uuid, pub folder: Uuid, pub print: [u8; 32], pub taken: Option<Taken>, pub place: Option<[f64; 2]>, pub label: Option<Label> }
pub struct Label { pub kind: String, pub people: u32, pub words: Vec<String>, pub sentence: String, pub model: String, pub version: u32, pub made_at_ms: i64 }
impl Library {
    pub fn open(data_dir: &Path) -> Result<Library, LibraryError>;
    pub fn folders(&self, owner: Owner) -> Result<Vec<Folder>, LibraryError>;
    pub fn add_folder(&self, owner: Owner, path: &Path) -> Result<Uuid, LibraryError>;   // Nested, NoFolder
    pub fn move_folder(&self, owner: Owner, folder: Uuid, path: &Path) -> Result<(), LibraryError>;
    pub fn remove_folder(&self, owner: Owner, folder: Uuid) -> Result<(), LibraryError>;
    /// One entry per content; without files that are missing.
    pub fn photos(&self, owner: Owner) -> Result<Vec<LibraryPhoto>, LibraryError>;
    /// A file with this content that is there now.
    pub fn file(&self, owner: Owner, photo: Uuid) -> Result<Option<PathBuf>, LibraryError>;
    /// `false`: the photo is gone; nothing is stored.
    pub fn set_label(&self, owner: Owner, photo: Uuid, label: &Label) -> Result<bool, LibraryError>;
    pub fn tidy(&self, owner: Owner) -> Result<usize, LibraryError>;
    pub fn claim(&self, user: Uuid) -> Result<(), LibraryError>;
    pub fn delete_of(&self, user: Uuid) -> Result<(), LibraryError>;
    pub fn counts(&self, owner: Owner) -> Result<(usize, usize), LibraryError>;          // folders, photos
}
```
Tabellen: `folders` (id, owner, path als BLOB, state, read_at, Zähler), `photos` (id, owner, print, local_ms, day_only, lat, lon; eindeutig je owner+print), `files` (folder, relativer Pfad als BLOB, size, mtime_ns, photo, missing), `labels` (photo, wie `photo_labels`). `Debug` von `Label` und `Folder` zeigt nur Zahlen, wie bei `PhotoLabel`.

- [ ] **Step 1: Failing tests:**
  - `the_same_content_twice_is_one_photo` (zwei Dateien, auch in zwei Ordnern desselben Kontos)
  - `a_photo_stays_while_one_of_its_files_is_there`; `a_folder_that_goes_takes_its_labels_with_it`, außer die Datei liegt noch in einem anderen Ordner
  - `a_folder_inside_a_known_one_is_refused` und umgekehrt (Fehler `Nested`); `/a/fotos` und `/a/fotos2` sind nicht verschachtelt
  - `an_account_sees_nothing_of_another`; `claiming_joins_the_same_content` (gleiche Fotos mit und ohne Konto werden eines, Einordnung bleibt)
  - `tidying_removes_only_what_is_missing`, nie aus einem Ordner mit `Away`
  - `a_moved_folder_keeps_its_photos`
  - `a_newer_schema_is_refused_and_left_as_it_is`
- [ ] **Step 2:** `cargo test -p photo-library` → FAIL
- [ ] **Step 3:** Umsetzen. WAL, `foreign_keys=ON`, eine Verbindung hinter einem Mutex.
- [ ] **Step 4:** Tests grün, `cargo fmt`, clippy, Commit `Keep photo folders in a database of their own`

### Task 2: Ordner einlesen

**Files:** Create `crates/photo-library/src/{read,date,preview}.rs`, Tests unter `src/read/tests.rs`; Modify `store.rs`.

**Interfaces – Produces:**
```rust
pub struct ReadProgress { pub done: usize, pub total: usize }
pub enum ReadEnd { Done, Stopped, Away }
impl Library {
    /// `skip`: folders never entered (Base's own data). Newest files first.
    pub fn read_folder(&self, owner: Owner, folder: Uuid, skip: &[PathBuf], stop: &AtomicBool, tell: &(dyn Fn(ReadProgress) + Sync)) -> Result<ReadEnd, LibraryError>;
    pub fn preview(&self, print: &[u8; 32]) -> PathBuf;   // photo-previews/ab/<hex>.jpg
}
/// Day in names such as IMG-20240512-WA0003.jpg, IMG_20240512_143000.jpg, PXL_…, 2024-05-12 ….jpg, Screenshot_….
pub fn day_of_name(name: &str) -> Option<time::Date>;
pub fn print_of(file: &Path) -> std::io::Result<[u8; 32]>;   // SHA-256
```
Ablauf: erst alle Dateien auflisten, dann nur neue und geänderte (Größe oder `mtime_ns`) mit vier Threads lesen: SHA-256, EXIF-Zeit und Ort (`picture_tools::metadata`), Vorschau (längere Seite 400 Pixel, JPEG, über `picture_tools::upright`). Ergebnis je 50 Dateien in einer Transaktion. Größe und `mtime` werden nach dem Lesen noch einmal verglichen. Verknüpfungen innerhalb des Ordners werden nicht verfolgt und gezählt; der gewählte Ordner selbst darf eine sein. Versteckte Ordner und Dateien bleiben außen vor.

„Fehlend“ wird erst nach einem vollständigen Lauf gesetzt und nie unter einem Unterordner, der sich nicht lesen ließ. `Away`: Der Ordner ist nicht lesbar, oder er enthält kein einziges Foto, obwohl vorher welche da waren.

- [ ] **Step 1: Failing tests** mit gezeichneten Bildern in Temp-Ordnern:
  - `reading_again_reads_only_what_is_new` (Zähler der gelesenen Dateien), `a_renamed_file_keeps_its_photo_and_label`
  - `an_empty_or_missing_folder_is_away_and_loses_nothing`, `a_folder_that_goes_while_it_is_read_loses_nothing` (Test-Haken entfernt den Ordner nach der ersten Datei)
  - `a_subfolder_that_cannot_be_read_loses_nothing`
  - `a_stopped_reading_goes_on_where_it_was`, `a_half_file_is_tried_again`
  - `names_of_any_bytes_can_be_read` (kein UTF-8, zerlegte Umlaute, Zeilenumbruch, 255 Bytes)
  - `links_are_not_followed` (auch im Kreis), `the_data_of_base_is_skipped`
  - `videos_and_raw_files_are_counted`
  - `nothing_in_the_folder_changes`: Inhalt, Namen, `mtime` und Rechte vor und nach Einlesen, Verschieben, Aufräumen, Entfernen gleich
  - `days_in_names`: Tabelle mit 12 Namen, darunter `IMG-20240231-WA1.jpg` → `None`, `DSC01234567.jpg` → `None`, Jahre vor 1990 und nach morgen → `None`
- [ ] **Step 2:** `cargo test -p photo-library read` → FAIL
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Messen: 2.000 gezeichnete JPEG einlesen, danach noch einmal ohne Änderung (Ziel unter 1 s). Zahlen in den Bericht.
- [ ] **Step 5:** Tests grün, Commit `Read photo folders without touching them`

### Task 3: Einlesen in Base, Konten

**Files:** Create `apps/base/src-tauri/src/library.rs`, `library/{commands,job,tests}.rs`; Modify `main.rs`, `account.rs`, `close.rs`, `error.rs`, `crates/core-app` (nur, falls die Zahlen für den Dialog dort gebraucht werden).

**Interfaces – Produces:**
- `Photos` (managed state): `Result<Library, Code>`, laufendes Einlesen, `stop()`, `claim(scope)`, `forget(user)`
- Befehle: `library_folders() -> Vec<FolderView>`, `library_folder_add(path)`, `library_folder_move(folder, path)`, `library_folder_remove(folder)`, `library_read(folder: Option<Uuid>)`, `library_read_stop()`, `library_tidy() -> usize`
- `FolderView { id, path, photos, missing, left_out, read_at_ms, away, reading: Option<{done,total}> }`
- Ereignis `library:reading` `{folder, done, total}` höchstens zweimal je Sekunde, am Ende `{folder, over: true}`
- Codes: `library_broken`, `folder_nested`, `folder_missing`, `folder_unreadable`

- [ ] **Step 1: Failing tests:**
  - `a_new_folder_is_read_by_itself`; beim Start alle Ordner nacheinander, höchstens einer zugleich
  - `another_account_stops_the_reading` und bekommt keine Ereignisse
  - `signing_in_takes_over_the_folders`, `removing_the_account_removes_its_photos` samt Vorschauen, die niemand sonst braucht; die Wiederholung nach einem Abbruch beim nächsten Start
  - `a_broken_database_does_not_keep_base_from_starting`: Datei bleibt Byte für Byte gleich
  - `closing_does_not_wait_for_the_reading`
- [ ] **Step 2:** FAIL sehen, dann umsetzen. Kontowechsel wie in `switch_with_books`: Einlesen vor dem Wechsel anhalten, danach `claim`. Die Dialoge für Übernahme und Abmelden nennen zusätzlich „n Fotoordner“ und sagen, dass die Fotos selbst bleiben.
- [ ] **Step 3:** Tests grün, Commit `Read photo folders in the background and keep them with their account`

### Task 4: Ordnerfotos einordnen

**Files:** Modify `apps/base/src-tauri/src/photo_labels.rs`, `photo_labels/{job,commands,tests}.rs`; Create `photo_labels/handover.rs`.

**Interfaces:**
- Consumes: `Library::{photos,file,set_label}`, `App::{photos_by_label,photo_file,set_photo_label}`
- Produces:
```rust
pub enum Target { Tour(Uuid), Folder(Uuid) }          // what a run has in `open`, `taken`, `failed`
/// Gives a photo the label the same content has elsewhere; both ways. Returns how many.
pub fn hand_over(app: &App, photos: &Photos, owner: Owner) -> CommandResult<usize>;
```
- `photo_labels_start(tours, folders: Option<bool>)`: `folders: true` nimmt alle Ordnerfotos dazu. Bisherige Aufrufe der Seite verhalten sich unverändert.
- `library_label_state() -> { labelled, all, away, running, problem, seconds_each }`; `seconds_each`: Mittel der letzten 20 Fotos, sonst 2,0

Tourenfotos stehen in `open` immer vor Ordnerfotos, Ordnerfotos neueste zuerst. Für die Übergabe merkt sich die Bibliothek den SHA-256 von Tourenfotos (Tabelle `tour_prints`: media, size, mtime_ns, print). Übergeben wird vor jedem Lauf, nach jedem Einlesen und nach jedem Lauf. Dadurch hat ein Ordnerfoto seine Einordnung noch, wenn das gleiche Tourenfoto gelöscht wird.

- [ ] **Step 1: Failing tests:**
  - `photos_of_tours_come_before_those_of_folders`, auch wenn sie während des Laufs dazukommen
  - `the_same_content_is_asked_about_once`; `a_tour_photo_that_goes_leaves_its_label_to_the_folder`; `a_photo_imported_into_a_tour_brings_its_label`
  - `a_folder_that_goes_away_does_not_end_the_run_as_a_failure`: Seine Fotos werden übersprungen, die anderen laufen weiter; drei fehlende Dateien hintereinander sind kein Abbruch
  - die 34 vorhandenen Tests des Laufs bleiben unverändert grün
- [ ] **Step 2:** FAIL sehen, umsetzen, Tests zehnmal unter Last.
- [ ] **Step 3:** Commit `Label the photos of folders in the same run`

### Task 5: Alle Fotos finden

**Files:** Create `apps/base/src-tauri/src/library/find.rs` mit Tests, `library/media.rs`; Modify `library/commands.rs`, `main.rs`.

**Interfaces – Produces:**
```rust
pub struct Query { pub text: String, pub shows: Option<String>, pub source: Source, pub years: Option<(i32, i32)>, pub month: Option<u8> }
pub enum Source { All, Tours, Folder(Uuid) }
/// Newest first; those without a date at the end.
pub struct Found { pub months: Vec<Month>, pub total: usize, pub unlabelled: usize, pub years: Option<(i32, i32)> }
pub struct Month { pub month: Option<String>, pub photos: Vec<Hit> }      // "2026-02"
pub struct Hit { pub id: Uuid, pub tour: bool }
pub struct PhotoInfo { pub day: Option<String>, pub clock: Option<String>, pub tour: Option<(Uuid, Option<String>)>, pub path: Option<String>, pub here: bool, pub label: Option<LabelView> }
```
- Befehle `library_find(query) -> Found`, `library_photo(id, tour: bool) -> PhotoInfo`, `library_show_file(id)`
- Protokoll `library://<id>?thumb` und `library://<id>`: prüft den Besitzer; HEIC wird für die große Ansicht wie in `media.rs` umgewandelt

Ohne Suchwort und Art erscheinen auch Fotos ohne Einordnung. Mit einem von beiden zählen sie in `unlabelled`. Die Einordnungen bleiben im Speicher, bis sich etwas ändert (Zähler in `Photos`); gesucht wird mit `rayon` über `core_book::Search`. Die Zeit eines Tourenfotos gilt in der Zeitzone des Rechners. Bei gleichem Inhalt erscheint nur das Tourenfoto.

- [ ] **Step 1: Failing tests:** Monate und Reihenfolge; „alle Juli“ über mehrere Jahre; `ohne Datum` nur ohne Jahr und Monat; Quelle; gleicher Inhalt einmal; Konto; `Away`-Fotos sind mit `here: false` dabei; das Protokoll gibt fremde Fotos nicht heraus.
- [ ] **Step 2:** FAIL sehen, umsetzen.
- [ ] **Step 3:** Messen (Release): 50.000 erfundene Einträge, zehn Suchen, erste und weitere. Höchstens 0,3 s, sonst nachbessern. Zahlen in den Bericht.
- [ ] **Step 4:** Tests grün, Commit `Find photos of tours and folders at once`

### Task 6: Einstellungen → Fotoordner

**Files:** Create `apps/base/ui/src/{folders-view,folders-logic}.ts`, `apps/base/ui/tests/folders-logic.test.mjs`; Modify `index.html`, `shell.ts`, `settings.ts`, `icons.ts`, `api.ts`, `i18n`.

Unterseite `folders` wie die anderen der Einstellungen. Je Ordner eine Karte: Pfad (gekürzt, ganz im Tooltip), „12.340 Fotos · zuletzt eingelesen heute 14:05“, darunter bei Bedarf „Ausgelassen: 210 Videos, 35 RAW-Dateien, 4 nicht lesbar“ und „17 Fotos fehlen“ mit „Aufräumen“. Knöpfe „Neu einlesen“, „Ort ändern“, „Entfernen“. Beim Einlesen Fortschritt mit „Anhalten“. Nicht angeschlossen: „Nicht angeschlossen – Base hat sich alles gemerkt“. „Entfernen“ und „Aufräumen“ fragen nach und sagen: „Die Fotos selbst bleiben, wo sie sind.“

- [ ] **Step 1:** Failing tests für die Texte in `folders-logic.ts` (Ein- und Mehrzahl, Tausenderpunkt, Fehlercodes mit deutschem Text), FAIL sehen, umsetzen.
- [ ] **Step 2:** Ansicht bauen: Fokus bleibt beim Aktualisieren, Fortschritt spricht nur Beginn und Ende.
- [ ] **Step 3:** Seitentests, Typecheck, Build grün; Commit `Let the user choose photo folders`

### Task 7: Bereich „Fotos“

**Files:** Create `apps/base/ui/src/{library-view,library-grid,library-logic}.ts`, `apps/base/ui/tests/library-logic.test.mjs`; Modify `index.html`, `shell.ts` (`"photos"` in der Leiste nach „Kreativ“), `icons.ts`, `api.ts`, `main.ts` (nur Verdrahtung), `photo-search.ts` (nur, was zum Wiederverwenden nötig ist), `i18n`, `style.css`.

Seitenleiste: `PhotoSearch` (Feld und Arten), Quelle, Zeitraum (Jahr von–bis, Monat), Zeile „143 von 28.410 · 9.200 noch nicht eingeordnet“ mit „Einordnen“ und davor „Dauert etwa 5 Stunden, lässt sich jederzeit anhalten“. Ohne Ordner und Fotos: ein Satz mit Knopf „Ordner hinzufügen“. Große Fläche: Raster mit Monatsüberschriften.

`library-logic.ts` rechnet Zeilen und sichtbaren Bereich aus (`rowsOf(months, columns)`, `visible(rows, top, height)`), damit nur sichtbare Kacheln im Dokument stehen.

- [ ] **Step 1: Failing tests:** `rowsOf` mit leeren, einzelnen und vollen Monaten; `visible` am Anfang, Ende und mit 50.000 Fotos unter 5 ms; Dauer in Worten (unter einer Minute, Minuten, Stunden); späte Antworten einer alten Suche werden verworfen.
- [ ] **Step 2:** FAIL sehen, umsetzen. Pfeiltasten, Bild auf/ab, Pos1 und Ende bewegen den Fokus im Raster; nach einem Größenwechsel des Fensters bleibt das oberste Foto oben.
- [ ] **Step 3:** Seitentests, Typecheck, Build grün; Commit `Show all photos by month and search them`

### Task 8: Große Ansicht

**Files:** Create `apps/base/ui/src/library-photo.ts`; Modify `library-view.ts`, `api.ts`, `i18n`, `style.css`.

Klick oder Enter öffnet das Foto über der großen Fläche: Datum („12. Mai 2024“, mit Uhrzeit nur, wenn bekannt), Satz, Stichwörter, dann Tour mit „Zur Tour“ oder Pfad mit „Im Ordner zeigen“. Pfeile gehen durch die Treffer. Escape schließt, der Fokus kehrt auf die Kachel zurück. Ist die Datei nicht da, bleibt die Vorschau mit „Ordner nicht angeschlossen“. „Im Ordner zeigen“ öffnet den Dateimanager mit markierter Datei über `tauri-plugin-opener` (`reveal_item_in_dir`, nur aus Rust, ohne Rechte für die Seite); der Pfad kommt aus der Datenbank, nie von der Seite.

- [ ] **Step 1:** Failing tests für Datumstext und Nachbarn (`neighbour(found, id, step)`), FAIL sehen, umsetzen.
- [ ] **Step 2:** „Zur Tour“ öffnet Tour und Foto wie ein Treffer von „alle Touren“.
- [ ] **Step 3:** Seitentests, Typecheck, Build grün; Commit `Look at a photo of a folder in full`

### Task 9: Selbsttest, Doku, Probe, Halt

**Files:** Create `apps/base/src-tauri/src/library_selftest.rs`, `apps/base/ui/src/library-selftest.ts`; Modify `docs/{BASE,ENTWICKELN}.md`, `README.md` (höchstens ein Halbsatz).

- [ ] **Step 1:** `OUTDOOR_SELFTEST_LIBRARY=1` mit gezeichneten Fotos in einem Temp-Ordner und dem gespielten Ollama des Foto-Selbsttests, echte Maus- und Tastatureingaben: Ordner hinzufügen (Dialog durch Variable ersetzt), Einlesen, Raster, Suche, Zeitraum, Einordnen, große Ansicht, Ordner wegziehen und wieder hinstellen, umbenannte Datei, Entfernen; am Ende ist der Ordner unverändert. Dazu ein Neustart-Teil.
- [ ] **Step 2:** `docs/BASE.md`: Abschnitt „Fotos“ und „Fotoordner“; Backup nennt `photos.sqlite` (Vorschauen entbehrlich); was ausgelassen wird; was „nicht angeschlossen“ heißt. `docs/ENTWICKELN.md`: der Selbsttest.
- [ ] **Step 3:** Alle Prüfungen: Workspace ohne Sky, fmt, clippy, Seitentests, Selbsttests PHOTOS, BOOKS, TOURS, ACCOUNTS, LIBRARY.
- [ ] **Step 4 (Steuernder):** Gesamtprüfung des Branches, eine Runde Nachbesserung, Probe mit dem Release-Build auf einer abgetrennten Kopie der Daten und einem Ordner aus Kopien von Fotos des Nutzers: Zeiten, Speicher, Suche.
- [ ] **Step 5:** Halt: Prüfliste für den Nutzer, mit dem Hinweis, dass Etappe 1 die Tourendatenbank nicht umstellt.
