# Fotobuch, Schritt 3: Base – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Base entsteht aus angehakten Touren mit wenigen Klicks ein Fotobuch, das sich durchblättern, an festen Stellen ändern und als PDF speichern lässt.

**Architecture:** `core-book` bekommt alles, was ohne Fenster geht: das fortsetzbare Herstellen, die Ablage in `books/<id>/`, einzelne Doppelseiten als Bild und die Änderungen. Base steuert nur bei, was es allein kann: Touren und Transkription, Konten, ein Hintergrundfaden, ein Bildprotokoll und das Kartenbild aus MapLibre. Die Oberfläche ist ein neuer Bereich „Kreativ“, das Buch steht an der Stelle der Karte.

**Tech Stack:** Rust 2024, Tauri 2.12, `core-book` (Typst 0.15), `ollama-model`, TypeScript ohne Framework, MapLibre GL 6.

**Spec:** `docs/superpowers/specs/2026-12-26-fotobuch-design.md`, Abschnitte „Ablauf in Base“, „Aufbau“ (Buch), „Karte“, „Speichern“, „PDF“, „Modell“, „Reihenfolge“ Punkt 3.

## Zwei Meilensteine

- **3a (Aufgaben 1–8): Erstellen, Blättern, PDF.** Danach Halt: Der Nutzer probiert es an echten Touren, dann nach Rückfrage Push, PR und Merge.
- **3b (Aufgaben 13, dann 9–12): Ändern.** Danach wieder Halt. Aufgabe 13 kam am 27.12.2026 nach der Probe von 3a dazu und wird zuerst gebaut. Branch `feature/fotobuch-aendern`.

Das Dateiformat bekommt schon in Aufgabe 1 seine endgültige Form. Bücher aus 3a bleiben in 3b lesbar, ohne Umwandlung (Aufgabe 13 erhöht die Version auf 3 und liest 2 weiter).

## So sieht es aus

```text
┌────┬──────────────────────────┬───────────────────────────────────────────┐
│Tour│ ‹ Kreativ                │                                           │
│Stat│ Titel des Buchs          │      ┌───────────────┬───────────────┐    │
│KREA│ 12.–14. Juli · 24 Seiten │   ‹  │  linke Seite  │ rechte Seite  │  › │
│Ausr│ [Als PDF speichern …]  ⋯ │      └───────────────┴───────────────┘    │
│ …  │ ──────────────────────── │              Seite 4–5 von 24             │
│    │ (3b) Angeklicktes:       │                                           │
│    │ Foto · Text · Doppelseite│                                           │
└────┴──────────────────────────┴───────────────────────────────────────────┘
```

Die Seitenleiste zeigt nacheinander: Bücherliste mit „Neues Buch“ → Auswahl der Touren → Fortschritt → Buch. Das „⋯“ enthält „Neu erstellen …“ und „Buch löschen …“. In 3b liegen alle Knöpfe zum Ändern in der Seitenleiste, nichts schwebt über den Seiten.

## Global Constraints

- Branch `feature/fotobuch-base`. Nicht pushen ohne Nachfrage. Halt nach Aufgabe 8 und nach Aufgabe 12.
- Nicht Teil: Stil Bildband und Ordner als Quelle (Schritt 4; die Auswahl zeigt beides noch nicht), Kalender, Bericht, Personen erkennen, Abgleich von Büchern zwischen Geräten.
- Keine Änderung an der Datenbank und an `core-app`. Alles zu Büchern liegt unter `books/` im Datenordner.
- Originale (Fotos, Notizen, Touren) werden nur gelesen. Einzige Ausnahme: Der Text einer transkribierten Sprachnotiz wird wie bisher an ihr gespeichert.
- Fotos und Notizen gehen nur an Ollama auf diesem Rechner; dafür sorgt `ollama-model`, Base öffnet selbst keine Verbindung dafür. Die Buchkarte benutzt nur installierte Regionen, nie den Online-Stil.
- Meldungen und Protokolle nennen keine Namen, Notiztexte, Titel, Orte und keine Pfade von Fotos.
- Jede Datei in `books/` wird ganz oder gar nicht geschrieben (Zwischendatei, `sync_all`, umbenennen).
- Eine Änderung des Nutzers wird nie von selbst überschrieben. Es entsteht immer nur ein Buch zur gleichen Zeit.
- Vorgaben: `gemma4:31b` bewertet, `muse-glimmer-1.5` schreibt; Temperatur 0,2 für Unterschriften, 0,5 für Texte.
- Fenstertexte Deutsch, nur in `i18n/de.ts`, Farben und Abstände nur aus den Design-Tokens. Code und Kommentare Englisch.
- `unsafe`, `unwrap`, `expect`, `panic` sind außerhalb von Tests verboten. Vor jedem Commit sauber: `cargo fmt --all --check`, `cargo clippy -p <crate> --all-targets -- -D warnings`, bei Oberfläche `pnpm typecheck` und `node --test apps/base/ui/tests/*.test.mjs`.
- `zerogrid-base` bekommt `rust-version = "1.92"` (wegen Typst). Feste Prüfsummen in Tests anderer Bausteine werden nicht angepasst: Ändert sich eine durch die neue Abhängigkeit, ist das ein Fehler.
- Kein Test braucht Ollama, `whisper-cli` oder echte Daten. Den echten Datenordner von Base öffnet niemand mit Werkzeugen; Proben laufen auf einer Kopie über `OUTDOOR_DATA_DIR`.
- `zerogrid-server` (Wurzel) und `spikes/` nie anfassen; Dateien beim `git add` einzeln nennen. Commits enden mit der `Co-Authored-By`-Zeile des schreibenden Modells.

## Review Focus

1. Zwischen Abbruch und „Fortsetzen“ wurde die Tour oder ein Foto gelöscht → das Buch wird aus dem Kopierten fertig und nennt, was fehlt (Aufgabe 2, `resuming_works_without_the_originals`).
2. Das Konto wird gewechselt oder entfernt, während ein Buch entsteht → nichts landet beim anderen Konto, ein gelöschter Ordner kommt nicht wieder (Aufgabe 3, `a_deleted_book_does_not_come_back`; Aufgabe 5, `a_change_of_the_account_stops_the_book`).
3. Ein `book.json` ist beschädigt oder von einer neueren Version → die anderen Bücher erscheinen, und an diesem wird nichts geschrieben (Aufgabe 3, `a_damaged_book_is_listed_and_left_alone`).
4. Das PDF-Ziel gibt es schon, ist nicht beschreibbar oder die Platte ist voll → die alte Datei bleibt ganz (Aufgabe 5, `a_failed_pdf_leaves_the_old_file`).
5. Der Nutzer tippt einen sehr langen Text oder Emojis → die Seite bleibt heil, nichts läuft über den Rand (Aufgabe 9, `the_longest_texts_stay_in_their_place`).

## Dateien

| Datei | Aufgabe |
|---|---|
| `crates/core-book/src/{source,tours,book,write,layout,picture}.rs`, `tools/book-cli/src/german.rs` | Format und Quelle (1) |
| neu `crates/core-book/src/work.rs`; `src/{model,write,picture}.rs`; `tools/book-cli/src/main.rs` | Fortsetzbares Herstellen (2) |
| neu `crates/core-book/src/store.rs` | Ablage (3) |
| `crates/core-book/src/{render,templates}.rs`, `src/typst/tourenbuch.typ` | Einzelne Seiten, Kartenbild (4) |
| neu `crates/ollama-model/src/suggest.rs`; neu `apps/base/src-tauri/src/{books,book_job,book_pages}.rs`; `src/{main,account,whisper,error}.rs`, `Cargo.toml` | Base ohne Oberfläche (5) |
| neu `apps/base/ui/src/{books-view,book-new,book-settings,books-logic}.ts`; `shell.ts`, `settings.ts`, `main.ts`, `tours.ts`, `account.ts`, `api.ts`, `icons.ts`, `i18n/de.ts`, `index.html`, `style.css` | Bereich „Kreativ“ (6) |
| neu `apps/base/ui/src/{book-pages,book-map}.ts`; `map.ts` | Blättern, Karte, PDF (7) |
| neu `apps/base/ui/src/books-selftest.ts`; `diagnostics.ts`, `selftest.rs`; `docs/{BASE,ENTWICKELN}.md` | Selbsttest, Doku, Probe (8) |
| `crates/core-book/src/{render,book,layout,store,texts}.rs`, `src/typst/tourenbuch.typ` | Tabelle der übrigen Touren (13) |
| neu `crates/core-book/src/edit.rs` | Änderungen (9) |
| `crates/core-book/src/write.rs` | Einen Text neu schreiben (10) |
| `books.rs`; neu `apps/base/ui/src/{book-edit,book-edit-logic}.ts` | Ändern in Base (11) |
| wie 8 | Selbsttest, Doku, Probe (12) |

---

# Meilenstein 3a: Erstellen, Blättern, PDF

### Task 1: Format und Quelle

**Files:** Modify: `crates/core-book/src/{source,tours,folder,book,write,layout,render,templates,picture,lib}.rs`, `tools/book-cli/src/{main,german}.rs`

**Interfaces:**
- Produces:

```rust
// source.rs: Source, Tour, Photo and Note become Serialize + Deserialize; Photo::file is #[serde(skip)]
pub struct Source { /* as before, but: */ pub problems: Vec<Problem> }
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Problem { MissingFiles(usize), OtherDays(usize), NoTranscript(usize), NoTrack(String), Other(String) }
impl Problem { /// One German line, without advice for a command line.
    pub fn german(&self) -> String; }

// book.rs, version 2
pub struct Slot { pub photo: Choice<Uuid> }          // a replacement of the user is `edited`
pub struct Laid { pub template: Choice<String>, pub places: Choice<Vec<Uuid>>, pub slots: Vec<Slot> }
pub enum Spread {
    Day { day: usize, laid: Laid, left_out: bool },
    TwoDays { left: Half, right: Half, left_out: bool },
    Route { route: usize, left_out: bool },
}
pub struct Half { pub day: usize, pub laid: Laid }
// BookDay: + quote_note: Option<usize>, second_note: Option<usize>  (place in Day::notes; also in DayTexts)
// Route:   + tour: Uuid, map_tried: bool, credit: Option<String>
```

Regeln: Zeitleiste und Unterschriften zeigen, was in `slots` als `shown()` steht und nicht `left_out` ist. `typeset` lässt weggelassene Doppelseiten aus. `relayout` setzt nur `suggested` neu und verwirft eine gewählte Aufteilung nur, wenn Zahl oder Form der Fotos nicht mehr passt. `notes_left_out` rechnet mit den neuen Notiznummern. Der Rat „mit --other-days …“ steht nur noch in `book-cli`. Ein vorzeitig endendes JPEG gilt als unlesbar und wird genannt; Bytes hinter dem Bildende (Bewegtfotos) stören nicht.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn a_source_is_read_back_as_it_was() { /* all but the files */ assert_eq!(again.tours[0].track, source.tours[0].track); assert_eq!(again.photos[0].file, PathBuf::new()); }
#[test] fn a_book_is_read_back_as_it_was() { assert_eq!(serde_json::from_str::<Book>(&json).unwrap(), book); }
#[test] fn a_replaced_photo_stands_on_the_page_and_in_the_time_line() { /* slots[0].photo.edited = Some(spare) */ assert!(shown.contains(&spare) && !shown.contains(&first)); }
#[test] fn a_spread_left_out_is_not_printed() { assert_eq!(typeset(&book, dir, Purpose::Screen).unwrap().pages(), before - 2); }
#[test] fn a_new_layout_keeps_the_choice_of_the_user_if_it_fits() { assert_eq!(laid.template.edited.as_deref(), Some(chosen)); }
#[test] fn a_quote_knows_its_note() { /* two notes, the second is quoted */ assert_eq!(book.days[0].quote_note, Some(1)); }
#[test] fn a_photo_cut_in_half_is_named() { assert!(copy_for_book(&half, &target).is_err()); assert!(!target.exists()); }
#[test] fn bytes_behind_the_picture_do_no_harm() { assert!(copy_for_book(&with_video, &target).is_ok()); }
#[test] fn problems_give_no_advice_for_the_command_line() { assert_eq!(Problem::OtherDays(12).german(), "12 Fotos sind von anderen Tagen"); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book --features tours` – Expected: die neuen FAIL.
- [ ] **Step 3:** Umsetzen. Seitenbilder und PDFs ohne Änderungen des Nutzers bleiben gleich; die vorhandenen Tests dazu ändern sich nur in der Schreibweise.
- [ ] **Step 4:** Run: `cargo test -p core-book --features tours && cargo test -p book-cli` – Expected: PASS.
- [ ] **Step 5:** Commit `Give a book the shape that Base can keep and change`

---

### Task 2: Fortsetzbares Herstellen

**Files:** Create: `crates/core-book/src/work.rs` · Modify: `src/{model,write,picture,lib}.rs`, `tools/book-cli/src/main.rs`

**Interfaces:**
- Consumes: `Source`, `Book` aus Aufgabe 1.
- Produces:

```rust
/// What is finished of a book. `None` in a map: tried, and there is nothing to be had.
#[derive(Default, Serialize, Deserialize)]
pub struct Done {
    pub measured: BTreeMap<Uuid, Measured>,
    pub unreadable: BTreeMap<Uuid, String>,
    pub marks: BTreeMap<Uuid, Option<Judgement>>,
    pub captions: BTreeMap<Uuid, Option<String>>,
    pub days: BTreeMap<usize, DayTexts>,
    pub titled: bool,
    pub title: Option<String>,
}
pub enum Stage { Photos, Judge, Captions, Texts }          // replaces Step
pub enum OnGone { Plain, Stop }
pub struct Helpers<'a> { pub judge: Option<&'a dyn Judge>, pub writers: Writers<'a> }
pub struct Run<'a> {
    pub progress: &'a (dyn Fn(Stage, usize, usize) + Sync),
    /// Called after each photo, mark and text.
    pub keep: &'a (dyn Fn(&Done) -> Result<(), BookError> + Sync),
    pub stop: &'a AtomicBool,
    pub on_gone: OnGone,
}
pub struct Produced { pub book: Book, pub unreadable: Vec<String>, pub plain: Vec<String>, pub quotes_written: bool }
pub enum Halt { Stopped, Gone, Failed(BookError) }
pub fn produce(source: &Source, amount: Amount, title: Option<String>, copies: &Path,
    helpers: &Helpers, done: &mut Done, run: &Run) -> Result<Produced, Halt>;
```

Regeln: Erledigtes wird nie noch einmal gefragt, auch nicht, was durchgefallen ist. Schon vergebene Unterschriften eines Tages gelten nach dem Fortsetzen weiter als vergeben. `stop` wird vor jedem Foto und jeder Anfrage gelesen. Fehlt ein Original, dessen Kopie da ist, zählt die Kopie; fehlt beides, steht es in `unreadable`. `book-cli` nutzt `produce` mit `OnGone::Plain`; seine Ausgaben und `judgements.json` bleiben, wie sie sind.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn stopped_and_resumed_gives_the_same_book() { /* stop after each unit in turn */ assert_eq!(without_id(resumed), without_id(in_one_go)); }
#[test] fn nothing_is_asked_twice() { assert_eq!(asked_before + asked_after, asked_in_one_go); }
#[test] fn resuming_works_without_the_originals() { /* originals deleted after the copies */ assert!(produced.unreadable.is_empty()); /* one copy missing too */ assert_eq!(produced.unreadable.len(), 1); }
#[test] fn when_the_model_goes_base_can_resume() { assert!(matches!(halt, Halt::Gone)); assert_eq!(done.captions.len(), 3); }
#[test] fn when_the_model_goes_the_command_line_goes_on() { /* OnGone::Plain */ assert!(!produced.plain.is_empty()); }
#[test] fn half_judged_it_can_be_finished_without_a_model() { /* helpers: none */ assert!(!book.spreads.is_empty()); }
#[test] fn if_nothing_can_be_kept_it_stops() { assert!(matches!(halt, Halt::Failed(_))); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book work` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen; `judge_all` und `write` arbeiten mit `Done` weiter, `arrange` in `book-cli` schrumpft auf den Aufruf.
- [ ] **Step 4:** Run: `cargo test -p core-book --features tours && cargo test -p book-cli` – Expected: PASS.
- [ ] **Step 5:** Commit `Let the making of a book be stopped and resumed`

---

### Task 3: Ablage

**Files:** Create: `crates/core-book/src/store.rs` · Modify: `src/lib.rs`

**Interfaces:**
- Consumes: `Book`, `Source`, `Done`.
- Produces:

```rust
/// books/<id>/{state,source,done,book}.json, photos/<photo>.jpg, map-<route>.jpg; books/settings.json
pub struct Store { /* the folder "books" */ }
pub struct Order { pub tours: Vec<Uuid>, pub other_days: bool, pub amount: Amount, pub title: Option<String> }
pub enum Progress { Unfinished(Why), Finished }
pub enum Why { Stopped, ModelGone, Failed }
pub struct State { pub version: u32, pub owner: Option<Uuid>, pub order: Order, pub created_ms: i64, pub stage: Progress, pub remarks: Vec<String> }
pub struct Entry { pub id: Uuid, pub state: Option<State>, /* None: cannot be read */ pub title: String, pub period: String, pub pages: usize }

impl Store {
    pub fn at(data_dir: &Path) -> Store;
    /// Only those of `owner`, the newest first; damaged ones only for the owner their state names.
    pub fn list(&self, owner: Option<Uuid>) -> Vec<Entry>;
    pub fn create(&self, owner: Option<Uuid>, order: Order, source: &Source) -> Result<Uuid, StoreError>;
    pub fn set_source(&self, id: Uuid, source: &Source) -> Result<(), StoreError>;
    /// `file` finds the original of a photo.
    pub fn source(&self, id: Uuid, file: &dyn Fn(Uuid) -> Option<PathBuf>) -> Result<Source, StoreError>;
    pub fn done(&self, id: Uuid) -> Result<Done, StoreError>;
    pub fn keep(&self, id: Uuid, done: &Done) -> Result<(), StoreError>;
    /// Stores the book and removes the copies it does not use.
    pub fn finish(&self, id: Uuid, book: &Book, remarks: Vec<String>) -> Result<(), StoreError>;
    pub fn book(&self, id: Uuid) -> Result<Book, StoreError>;
    /// Reads, changes and stores in one go; changes of one book wait for each other.
    pub fn change<T>(&self, id: Uuid, change: impl FnOnce(&mut Book) -> Result<T, StoreError>) -> Result<T, StoreError>;
    pub fn delete(&self, id: Uuid) -> Result<(), StoreError>;
    /// Those without an owner become `user`'s.
    pub fn claim(&self, user: Uuid) -> Result<usize, StoreError>;
    pub fn delete_of(&self, user: Uuid) -> Result<usize, StoreError>;
}
pub enum StoreError { Gone, Damaged, Newer, Book(BookError), Io(String) }
```

Regeln: `create` legt den Ordner an, alles andere schreibt nur in einen vorhandenen. `delete` benennt den Ordner zuerst in `.weg-<id>` um; `at` räumt solche Reste weg. Fremde Dateien und Ordner in `books/` bleiben liegen. Jede Kennung im Pfad kommt aus einer `Uuid`.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn a_book_belongs_to_its_account() { assert_eq!(store.list(Some(anna)).len(), 1); assert!(store.list(Some(ben)).is_empty() && store.list(None).is_empty()); }
#[test] fn books_without_an_account_move_over_once() { assert_eq!(store.claim(anna).unwrap(), 2); assert_eq!(store.claim(ben).unwrap(), 0); }
#[test] fn removing_an_account_takes_only_its_books() { assert_eq!(store.delete_of(anna).unwrap(), 1); assert_eq!(store.list(Some(ben)).len(), 1); }
#[test] fn a_damaged_book_is_listed_and_left_alone() { /* cut book.json; version 99 */ assert!(matches!(store.change(id, |_| Ok(())), Err(StoreError::Damaged | StoreError::Newer))); assert_eq!(std::fs::read(&file).unwrap(), before); assert_eq!(store.list(None).len(), 2); }
#[test] fn a_deleted_book_does_not_come_back() { store.delete(id).unwrap(); assert!(matches!(store.keep(id, &done), Err(StoreError::Gone))); assert!(!folder.exists()); }
#[test] fn only_used_photos_stay() { assert_eq!(files_in("photos"), used); }
#[test] fn what_was_being_written_never_counts() { /* a leftover .part file */ assert_eq!(store.book(id).unwrap(), book); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book store` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Run: `cargo test -p core-book store` – Expected: PASS.
- [ ] **Step 5:** Commit `Keep books in folders of their own`

---

### Task 4: Einzelne Seiten und Kartenbild

**Files:** Modify: `crates/core-book/src/{render,templates,lib}.rs`, `src/typst/tourenbuch.typ`

**Interfaces:**
- Produces:

```rust
pub enum Part { Cover, Spread(usize), Back }
/// Both pages side by side as JPEG, also of a spread that is left out.
pub fn preview(book: &Book, dir: &Path, part: Part, dpi: f32) -> Result<Vec<u8>, BookError>;
/// Changes whenever the picture of the part would; not across versions of the program.
pub fn part_key(book: &Book, part: Part) -> String;
/// Millimetres from the corner of the part; gains Spot::Title and Spot::Cover(Uuid).
pub fn spots_of_part(book: &Book, part: Part) -> Vec<(Spot, Rect)>;
/// Width and height of the place of the map in millimetres.
pub fn map_place() -> (f32, f32);
```

Regeln: `dir` ist der Ordner des Buchs (Fotos in `photos/`, Karten daneben); `typeset` bekommt denselben. Gibt es `Route::map`, füllt das Bild den Platz, und die eigene Linie entfällt; `credit` steht klein (mindestens 6 pt) in der Ecke unten rechts. Fehlt die Datei, steht dort wieder die Linie.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn a_part_looks_like_its_pages_in_the_book() { /* preview against Typeset::png, both 60 dpi */ assert!(mean_difference(&part, &pages) < 2.0); }
#[test] fn only_the_part_that_changed_has_a_new_key() { /* caption on spread 1 */ assert_ne!(keys_before[1], keys_after[1]); assert_eq!(keys_before[2], keys_after[2]); }
#[test] fn a_map_takes_the_place_of_the_line_and_names_its_source() { assert!(text_of(&pdf).contains("OpenStreetMap")); assert!(is_green(pixel_in_map)); }
#[test] fn without_its_file_a_map_is_the_line_again() { assert!(typeset(&book, dir, Purpose::Print).is_ok()); }
#[test] fn the_title_and_the_photo_of_the_cover_can_be_hit() { assert!(matches!(spots[0].0, Spot::Title)); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book render` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Run: `cargo test -p core-book` – Expected: PASS. Dann in einem Release-Build messen: eine Doppelseite mit 6 Fotos bei 110 dpi. Ziel unter 0,7 s; darüber zuerst nachsehen, ob das Zuschneiden oder der Satz bremst, und das beheben.
- [ ] **Step 5:** Commit `Draw single spreads and put a map picture on the way`

---

### Task 5: Base ohne Oberfläche

**Files:** Create: `crates/ollama-model/src/suggest.rs`, `apps/base/src-tauri/src/{books,book_job,book_pages}.rs` · Modify: `crates/ollama-model/src/lib.rs`, `apps/base/src-tauri/Cargo.toml`, `src/{main,account,whisper,error}.rs`

**Interfaces:**
- Consumes: `Store`, `produce`, `preview`, `Ollama`.
- Produces:

```rust
// ollama-model
pub struct Roles { pub judge: Option<String>, pub writer: Option<String> }
/// The first of its list that is there, else the largest that can do it.
/// Judge: gemma4:31b, mistral-small3.2. Writer (sees and writes): muse-glimmer-1.5, gemma4:31b.
pub fn suggest(models: &[Model]) -> Roles;

// commands, all async and off the UI thread
books_overview() -> { books: Vec<Entry>, running: Option<{ book, stage, done, total }> }
book_check(tours: Vec<Uuid>) -> { photos, other_days, notes, untranscribed, speech_ready: bool, title: String,
                                  models: ModelState }
book_create(order: Order, plain: bool) -> Uuid         // code "book_busy" if one is being made
book_cancel()
book_resume(id: Uuid, plain: bool)
book_open(id: Uuid) -> { entry, order, remarks, parts: Vec<{ key, spots }>, coarse, maps: Vec<{ route, line }> }
book_set_map                                            // raw JPEG body; headers: book, route, credit; an empty body: no map
book_pdf(id: Uuid, print: bool, path: String) -> { pages, coarse: Vec<(String, u32)> }
book_delete(id: Uuid)
books_of_account() -> usize
book_models() -> ModelState                             // address, chosen, used, choices per role, problem code
book_set_models(address: Option<String>, judge: Option<String>, writer: Option<String>)
// events: books:progress { book, stage, done, total }, books:changed
// scheme "book": /<book>/part/<n>?k=<key>&w=<px>  and  /<book>/photo/<photo>
```

Regeln:
- *Reihenfolge im Hintergrundfaden:* fehlende Sprachnotizen umwandeln (`whisper::transcribe`, je Notiz mit `accounts.job()` und nur, wenn noch dasselbe Konto offen ist) → Quelle aus den Touren lesen und speichern → `produce` mit `OnGone::Stop` → `finish`. Stufen: `speech`, `photos`, `judge`, `captions`, `texts`, `pages`. Fehlt die Spracherkennung oder scheitert eine Notiz, geht es weiter, und es steht in `remarks`.
- `create` legt den Ordner sofort an, mit einer vorläufigen Quelle; „Fortsetzen“ vor dem Ende der Quelle liest die Touren neu.
- *Modelle:* gewählt, sonst vorgeschlagen; für jeden Lauf ein neues `Ollama`. `plain` arbeitet ohne Modelle, behält aber Erledigtes. Einstellungen liegen in `books/settings.json`.
- *Konto:* Besitzer ist der `Scope` beim Start (`Unowned` → `None`); bei `Nobody` ist die Liste leer und nichts lässt sich erstellen. Jeder Befehl und jede Adresse des Protokolls prüft den Besitzer. Jeder Wechsel setzt vorher `stop`; das Buch bleibt „angehalten“. Nach dem Anmelden und beim Start gehen Bücher ohne Konto über. Nach erfolgreichem Entfernen des Kontos löscht Base dessen Bücher; ein Fehler dabei kommt als Code `books_left`.
- *Ende:* `ExitRequested` setzt `stop` und wartet nicht. Ein Buch ohne laufenden Faden gilt immer als angehalten.
- *PDF:* neue Datei neben dem Ziel, dann umbenennen. Endet der Pfad nicht auf `.pdf`, wird es angehängt; gibt es *diese* Datei schon, Code `exists`. Ziele im Datenordner von Base werden abgelehnt.
- *Bilder:* Seiten höchstens 2 zugleich, Breite 200 bis 3000 px. Fertige Bilder bleiben im Speicher, höchstens 60.

- [ ] **Step 1: Tests schreiben** (Ollama: der kleine Server aus `ollama-model`, dafür hinter dem Feature `test-server`)

```rust
#[test] fn the_wanted_models_are_suggested_first() { assert_eq!(roles.judge.as_deref(), Some("gemma4:31b")); assert_eq!(roles.writer.as_deref(), Some("muse-glimmer-1.5:latest")); }
#[test] fn else_the_largest_that_can_do_it() { /* one model that only decides, two that see and write */ assert_eq!(roles.writer.as_deref(), Some("big")); }
#[test] fn a_book_of_a_tour_is_made_and_listed() { assert_eq!(books[0].pages % 2, 0); }
#[test] fn only_one_book_at_a_time() { assert_eq!(second.unwrap_err().code, "book_busy"); }
#[test] fn cancelled_it_can_be_resumed() { assert!(matches!(stage, Unfinished(Why::Stopped))); /* resume */ assert!(matches!(stage, Finished)); }
#[test] fn when_ollama_goes_the_book_waits() { assert!(matches!(stage, Unfinished(Why::ModelGone))); }
#[test] fn missing_voice_notes_become_text_first() { /* fake whisper */ assert!(app.track_detail(tour).unwrap().media.iter().any(|m| m.record.text.is_some())); }
#[test] fn without_speech_recognition_it_goes_on() { assert_eq!(state.remarks.len(), 1); }
#[test] fn a_change_of_the_account_stops_the_book() { assert!(books_of(new_account).is_empty()); }
#[test] fn removing_the_account_removes_its_books() { assert!(!folder.exists()); /* wrong password: */ assert!(other.exists()); }
#[test] fn pages_are_only_served_to_their_account() { assert_eq!(answer.status(), 404); }
#[test] fn a_failed_pdf_leaves_the_old_file() { assert_eq!(std::fs::read(&old).unwrap(), before); }
#[test] fn an_added_ending_never_replaces_a_file() { /* "buch", buch.pdf is there */ assert_eq!(error.code, "exists"); }
#[test] fn deleting_the_tour_keeps_the_book() { assert!(store.book(id).is_ok()); }
```

- [ ] **Step 2:** Run: `cargo test -p ollama-model -p zerogrid-base` – Expected: die neuen FAIL.
- [ ] **Step 3:** Umsetzen. Die Arbeit in `book_job.rs` hängt nur an `App`, `Store` und Rückrufen, nicht an `AppHandle`, damit die Tests ohne Fenster laufen.
- [ ] **Step 4:** Run: `cargo test -p ollama-model -p zerogrid-base` – Expected: PASS.
- [ ] **Step 5:** Commit `Make, keep and print books in Base`

---

### Task 6: Bereich „Kreativ“

**Files:** Create: `apps/base/ui/src/{books-view,book-new,book-settings,books-logic}.ts`, `apps/base/ui/tests/books-logic.test.mjs` · Modify: `shell.ts`, `settings.ts`, `main.ts`, `tours.ts`, `account.ts`, `api.ts`, `icons.ts`, `i18n/de.ts`, `style.css`, `index.html`

**Interfaces:**
- Consumes: die Befehle aus Aufgabe 5.
- Produces:

```ts
// shell.ts: ViewName "creative" between "stats" and "gear"; sections "creative-new", "creative-book" (parent creative), "creative-models" (parent settings)
export class BooksView { openNew(tours: string[]): void; open(id: string): Promise<void>; refresh(): Promise<void>; reset(): void }
// books-logic.ts, without imports at run time
export function progressText(stage: string, done: number, total: number): string;
export function defaultPath(title: string): string;            // "/" and other odd signs gone, ends in .pdf
export function startState(check: BookCheck): { can: boolean; hints: string[]; offerPlain: boolean };
```

Regeln:
- *Liste:* Titelbild, Titel, Zeitraum, Seitenzahl. Angehaltene Bücher zeigen den Grund und „Fortsetzen“, bei fehlendem Modell auch „Ohne Modell fertigstellen“. Unlesbare zeigen „Dieses Buch lässt sich nicht lesen“. Leer: ein Satz und „Neues Buch“.
- *Neues Buch:* alle Touren ohne Flüge zum Anhaken mit Suchfeld, neueste zuerst; Umfang kurz/normal/viel (normal); Titelfeld leer, der schlichte Titel steht grau darin, darunter „Leer: Das Modell schreibt einen Titel.“ (ohne Modell: „Leer: dieser Titel“). Bei Fotos anderer Tage „12 Fotos sind von anderen Tagen. Mitnehmen?“, aus. Eine Zeile nennt die Modelle. Antwortet Ollama nicht, steht das dort, und der Knopf heißt „Ohne Texte erstellen“.
- *Warten:* „Wandelt 1 von 2 Sprachnotizen in Text um …“, „Sieht 24 von 77 Fotos an …“, „Bewertet …“, „Schreibt Unterschriften …“, „Schreibt Texte …“, „Setzt die Seiten …“, mit Balken und „Abbrechen“ (danach „Wird angehalten …“). Man darf den Bereich verlassen; ein Punkt an „Kreativ“ zeigt, dass gearbeitet wird. Fertig: Das Buch öffnet sich nur, wenn man noch davor sitzt, sonst kommt ein Hinweis.
- *Touren:* „⋯ → Buch erstellen“ mit der offenen und den angehakten Touren, nicht bei Flügen.
- *Einstellungen → Kreativ:* Adresse, „Fotos beurteilen“, „Texte schreiben“ (je eine Auswahl, zuerst „Automatisch (…)“), „Prüfen“. Zur Auswahl steht nur, was die Aufgabe kann.
- *Konto entfernen:* Die Rückfrage nennt die Zahl: „3 Fotobücher werden gelöscht. Es gibt sie sonst nirgends.“

- [ ] **Step 1: Tests schreiben**

```js
test("progress says what is done", () => assert.equal(progressText("photos", 24, 77), "Sieht 24 von 77 Fotos an …"));
test("a title becomes a file name", () => assert.equal(defaultPath("Hütte: Tag 1/2"), "Hütte Tag 1 2.pdf"));
test("an empty title still gives a name", () => assert.equal(defaultPath(" / "), "Fotobuch.pdf"));
test("nothing to show, nothing to start", () => assert.equal(startState({ ...check, photos: 0, notes: 0 }).can, false));
test("without Ollama the plain book is offered", () => assert.equal(startState({ ...check, models: silent }).offerPlain, true));
```

- [ ] **Step 2:** Run: `node --test apps/base/ui/tests/books-logic.test.mjs` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen. Muster: `stats-view.ts` für den Bereich, `regions.ts` für Fortschritt, `settings.ts` für die Zeile.
- [ ] **Step 4:** Run: `(cd apps/base/ui && pnpm build) && node --test apps/base/ui/tests/*.test.mjs` – Expected: PASS. Dazu `OUTDOOR_SELFTEST_SHELL=1` wie in `docs/ENTWICKELN.md`: `ok: true` auch mit dem neuen Bereich, bei 280 px, 340 px und halber Breite.
- [ ] **Step 5:** Commit `Add the area Kreativ with its books`

---

### Task 7: Blättern, Karte, PDF

**Files:** Create: `apps/base/ui/src/{book-pages,book-map}.ts` · Modify: `main.ts` (`arrangeMain`), `map.ts` (`offlineStyle` ausgeführt), `books-view.ts`, `books-logic.ts`, `i18n/de.ts`, `style.css`, `index.html`

**Interfaces:**
- Produces:

```ts
export class BookPages { show(book: OpenBook, at?: number): void; close(): void; go(step: number): void; onSpot(handler: (spot: Spot | null, part: number) => void): void }
/** Draws the way on the own map; `null` if no installed region holds all of it. */
export function drawBookMap(line: [number, number][][], overview: RegionsOverview): Promise<{ jpeg: Uint8Array; credit: string } | null>;
export function spotAt(spots: Spot[], xMm: number, yMm: number): Spot | null;   // books-logic.ts; the smallest that is hit
export function holds(regions: Bbox[], line: [number, number][][]): boolean;     // books-logic.ts
```

Regeln:
- Das Buch steht an der Stelle der Karte wie die Unterhaltung in „Nachrichten“; die Karte ist danach unverändert. Der Einband steht allein, danach Doppelseiten. Pfeile am Rand, Tasten ← → Pos1 Ende (nicht, wenn man gerade tippt), Mausrad blättert nicht. Die Nachbarseiten lädt Base voraus, die alte Seite bleibt stehen, bis die neue da ist.
- *Karte:* eine eigene MapLibre-Karte außerhalb des Sichtbaren, Stil „Sommer“ immer hell, 1000 CSS-Pixel breit im Verhältnis von `map_place()`, `pixelRatio` 3, darauf der Track mit Start und Ziel, 8 % Rand. Danach `remove()`. Höchstens 30 s, dann bleibt die Linie, und beim nächsten Öffnen versucht Base es wieder; außerhalb der Regionen gilt sie als erledigt. Gezeichnet wird, sobald ein Buch fertig ist, eine Karte nach der anderen. `credit` ist die Quellenangabe der Regionen.
- *PDF:* „Als PDF speichern …“ öffnet ein Menü mit „Zum Ansehen“ und „Zum Drucken“, dann den Dateidialog mit `defaultPath`. Danach eine Zeile „Gespeichert: 24 Seiten“. Bei Druck nennt sie zu grobe Fotos nach Tag.
- *„⋯“:* „Neu erstellen …“ öffnet die Auswahl mit denselben Touren (soweit es sie noch gibt) und demselben Umfang und macht ein zweites Buch. „Buch löschen …“ fragt vorher und sagt, dass die Touren bleiben.
- `remarks` stehen unter dem Titel eingeklappt: „Nicht alles ist im Buch (3)“.

- [ ] **Step 1: Tests schreiben**

```js
test("a click finds the caption under the photo", () => assert.equal(spotAt(spots, 60, 142)?.kind, "caption"));
test("a click beside everything finds nothing", () => assert.equal(spotAt(spots, 1, 1), null));
test("a way over the edge of the region has no map", () => assert.equal(holds([[11, 47, 12, 48]], [[[11.9, 47.5], [12.1, 47.5]]]), false));
```

- [ ] **Step 2:** Run: `node --test apps/base/ui/tests/books-logic.test.mjs` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Run: `(cd apps/base/ui && pnpm build) && node --test apps/base/ui/tests/*.test.mjs` – Expected: PASS.
- [ ] **Step 5:** Commit `Leaf through a book, draw its maps and save it as PDF`

---

### Task 8: Selbsttest, Doku, Probe

**Files:** Create: `apps/base/ui/src/books-selftest.ts` · Modify: `diagnostics.ts`, `apps/base/src-tauri/src/{selftest,commands,main}.rs`, `docs/BASE.md`, `docs/ENTWICKELN.md`

`OUTDOOR_SELFTEST_BOOKS=<tourpaket.zip>` mit `fixtures/tours/zugspitze-mini.zip`, nur mit eigenem `OUTDOOR_DATA_DIR`, gegen ein gespieltes Ollama im selben Prozess.

- [ ] **Step 1: Selbsttest schreiben**, mit echten Mausereignissen. Er meldet als JSON mindestens: `clicks_to_pdf` (höchstens 5, ohne Tippen), `progress_seen`, `cancelled_then_resumed`, `pages_turned_by_key_and_click`, `map_untouched_after`, `pdf_pages`, `plain_offered_without_ollama`, `removed_with_account`. Den Dateidialog ersetzt ein Pfad aus der Umgebung, wie bei den vorhandenen Selbsttests.
- [ ] **Step 2:** Run wie in `docs/ENTWICKELN.md` beschrieben – Expected: `"ok": true`. Dann alle anderen Selbsttests der Oberfläche einmal – Expected: unverändert grün.
- [ ] **Step 3:** `docs/BASE.md`: Abschnitt „Kreativ“ (Buch erstellen, was das Modell tut und dass nichts den Rechner verlässt, PDF), `books/` unter „Daten und Backup“. `docs/ENTWICKELN.md`: Selbsttest, Rust 1.92. README nur, wenn ein Satz falsch würde.
- [ ] **Step 4:** Run, nebeneinander: `cargo fmt --all --check`; `cargo clippy --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors --all-targets -- -D warnings`; `cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors` – Expected: grün.
- [ ] **Step 5:** Commit `Test the books through the window and describe them`
- [ ] **Step 6: Probe (leitende Sitzung).** Release-Build auf einer Kopie des Datenordners, Base des Nutzers vorher geschlossen: ein Buch mit echter Tour und eines mit 77 Fotos, mit den echten Modellen. Alle Seiten ansehen, Zeit messen (80 Fotos unter 5 Minuten), Kartenbild bei voller Größe prüfen.
- [ ] **Step 7: Halt.** Der Nutzer bekommt eine kurze Prüfliste mit vollständigen Befehlen. Danach Push, PR und Merge nur nach seiner Zustimmung.

---

# Meilenstein 3b: Ändern

### Task 13: Tabelle für Touren ohne Fotos und Notizen

**Files:** Modify: `crates/core-book/src/{book,layout,render,store,texts}.rs`, `src/typst/tourenbuch.typ`; `apps/base/src-tauri/src/books.rs` (nur `wanted_maps`), `docs/BASE.md`, `docs/KOMMANDOZEILE.md` (nur falsch gewordene Sätze)

**Interfaces:**
- Produces:

```rust
/// In `Spread`: tours without photos and notes, by their places in `Book::routes`.
Tours { routes: Vec<usize>, left_out: bool }
/// In `Route`, `#[serde(default)]`: the day of the tour for the table, "12.07.2026"; empty if unknown.
pub date: String,
pub(crate) const BOOK_VERSION: u32 = 3;   // 2 is still read
```

Regeln:
- In die Tabelle kommt eine Tour, zu der die Quelle weder ein Foto noch eine Notiz mit Text hat, wenn das Buch mehr als eine Tour hat. Alle anderen behalten „Die Strecke“ an ihrer Stelle.
- Die Tabelle steht am Ende, nach der Zeit geordnet, höchstens 12 Touren je Doppelseite, bei mehr gleichmäßig verteilt.
- Links: Überschrift „Weitere Touren“ („Die Touren“, wenn alle Touren in der Tabelle stehen), Spalten Datum, Tour, Strecke, Aufstieg, Dauer; was unbekannt ist, bleibt leer. Lange Namen werden kleiner oder gekürzt, nie zwei Zeilen übereinander. Rechts: je Tour ihr Weg als Linie mit dem Namen darunter, die Felder so groß, wie es die Anzahl erlaubt. Eine Tour ohne Punkte hat rechts kein Feld.
- Für Touren der Tabelle wird kein Kartenbild bestellt.
- Ein Buch der Version 2 öffnet sich, lässt sich drucken und speichern wie bisher; seine Seiten ändern sich nicht. Eines der Version 4 ist `Newer`.

- [ ] **Step 1:** Eigener Commit vorab, nur verschoben: `render.rs` (2220 Zeilen) in sinnvolle Dateien teilen, die Tests bleiben unverändert grün. Commit `Split the drawing of a book into smaller files`.
- [ ] **Step 2: Tests schreiben**

```rust
#[test] fn tours_without_photos_and_notes_share_a_table() { /* tour with photos, bare, with a note, bare */ assert_eq!(kinds(&book), "DRRO"); /* O: table with routes of both bare tours */ }
#[test] fn a_single_tour_keeps_its_way() { assert_eq!(kinds(&book), "R"); }
#[test] fn a_note_without_text_does_not_count() { assert_eq!(kinds(&book).chars().last(), Some('O')); }
#[test] fn many_tours_are_spread_evenly() { /* 25 bare ones */ assert_eq!(rows_per_spread(&book), [8, 8, 9]); }
#[test] fn a_book_of_version_two_looks_as_before() { /* json of a v2 book, without `date` */ assert_eq!(store.book(id).unwrap().spreads, before); }
#[test] fn the_table_names_every_tour_once() { /* pdf text: heading, dates, names, numbers */ }
#[test] fn long_names_stay_in_their_column() { /* 80 wide signs, twelve rows: no item overlaps another */ }
#[test] fn no_map_is_asked_for_a_tour_of_the_table() { assert!(wanted_maps(&book).iter().all(|m| m.route != bare)); }
```

- [ ] **Step 3:** Run: `cargo test -p core-book` – Expected: FAIL.
- [ ] **Step 4:** Umsetzen. Eine Doppelseite mit 1, 5 und 12 Touren als Bild ansehen.
- [ ] **Step 5:** Run: `cargo test -p core-book -p book-cli` und `cargo test -p zerogrid-base books` – Expected: PASS.
- [ ] **Step 6:** Commit `Put tours without photos and notes in a table`

---

### Task 9: Änderungen

**Files:** Create: `crates/core-book/src/edit.rs` · Modify: `src/{layout,lib}.rs`

**Interfaces:**
- Produces:

```rust
/// `None` always means: back to what was suggested. An empty text means: none.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Edit {
    Title(Option<String>),
    Cover(Option<Uuid>),
    Caption { photo: Uuid, text: Option<String> },
    DayText { day: usize, text: Option<String> },
    Quote { day: usize, second: bool, text: Option<String> },
    Crop { photo: Uuid, crop: Option<Crop> },
    Replace { spread: usize, photo: Uuid, with: Option<Uuid> },
    LeaveOut { spread: usize, photo: Uuid, out: bool },
    /// True: the next layout that fits.
    Layout { spread: usize, next: bool },
    LeaveOutSpread { spread: usize, out: bool },
}
pub enum EditError { NotHere, LastPhoto, LastSpread, NoOther, TooLong(usize) }
pub fn apply(book: &mut Book, edit: Edit) -> Result<(), EditError>;
/// Makes a photo known that was not chosen, before it can replace one.
pub fn add_photo(book: &mut Book, photo: &Photo, measured: &Measured);
/// The layouts that fit the photos and words of a spread, in a fixed order.
pub fn layouts(book: &Book, spread: usize) -> Vec<String>;
```

Regeln: Höchstlängen: Titel 80 Zeichen, Unterschrift 120, Tagestext 900, Zitat 240. `Replace` geht nur innerhalb eines Tages. Steht `with` schon im Buch, tauschen beide den Platz. War es weggelassen, ist danach das andere weggelassen. „Vorschlag zurückholen“ tauscht ebenso zurück. Der Ausschnitt gilt für das Foto überall, auch auf dem Einband. Nach `LeaveOut`, `DayText` und `Quote` läuft `relayout` nur für die betroffene Doppelseite; hängt die zweite eines Tages daran, auch für diese. Bleibt ein Foto als letztes, für das es ohne Fotos keine Aufteilung gibt: `LastPhoto`. Ein Fehler ändert nichts.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn every_edit_can_be_taken_back() { /* each kind of Edit, then its None */ assert_eq!(book, before); }
#[test] fn a_photo_left_out_moves_only_its_spread() { assert_eq!(others_after, others_before); }
#[test] fn a_caption_survives_leaving_out_and_coming_back() { assert_eq!(caption(&book, photo), "Meine Worte"); }
#[test] fn two_photos_of_the_book_change_places() { assert_eq!((place_of(a), place_of(b)), (was_b, was_a)); }
#[test] fn one_left_out_comes_in_for_the_other() { assert!(!book.photos[&with].left_out && book.photos[&photo].left_out); }
#[test] fn a_photo_of_another_day_is_refused() { assert!(matches!(apply(&mut book, edit), Err(EditError::NotHere))); assert_eq!(book, before); }
#[test] fn the_layouts_come_round_again() { for _ in 0..layouts(&book, 1).len() { apply(&mut book, next.clone()).unwrap(); } assert_eq!(template(&book), first); }
#[test] fn a_cleared_quote_gives_its_room_away_and_comes_back() { assert_eq!(quote_after_reset, quote_before); }
#[test] fn the_longest_texts_stay_in_their_place() { /* 80/120/900/240 wide signs, and emojis */ assert!(ink_outside(&png, &spots) == 0); }
#[test] fn the_last_spread_stays() { assert!(matches!(result, Err(EditError::LastSpread))); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book edit` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen. Laufen die Höchstlängen über, wird zuerst die Schrift kleiner (die Stufen gibt es in `tourenbuch.typ`), erst dann die Höchstlänge.
- [ ] **Step 4:** Run: `cargo test -p core-book` – Expected: PASS.
- [ ] **Step 5:** Commit `Let the user change a book without losing what was suggested`

---

### Task 10: Einen Text neu schreiben

**Files:** Modify: `crates/core-book/src/{write,lib}.rs`

**Interfaces:**
- Produces:

```rust
pub enum Which { Title, Caption(Uuid), DayText(usize), Quote { day: usize, second: bool } }
/// Another text for one place, checked like the first. Changes nothing in the book.
/// `None`: the model gave nothing that passes.
pub fn rewrite(source: &Source, book: &Book, dir: &Path, which: Which, writer: &dyn Writer) -> Result<Option<String>, ModelError>;
```

Regeln: Das Modell bekommt den jetzigen Text als „schon dagewesen, schreibe etwas anderes“. Material sind die *jetzigen* Unterschriften und Texte des Buchs, auch die des Nutzers. Ein Zitat kommt wieder aus derselben Notiz (`quote_note`, `second_note`). Es gelten dieselben Prüfungen und höchstens zwei Versuche.

- [ ] **Step 1: Tests schreiben**

```rust
#[test] fn the_text_that_is_there_is_not_given_again() { assert!(order.contains("Hütte am Hang")); assert_ne!(new.as_deref(), Some("Hütte am Hang")); }
#[test] fn the_words_of_the_user_are_material() { assert!(order.contains("Meine Worte")); }
#[test] fn a_quote_comes_from_its_own_note() { assert!(order.contains(second_note) && !order.contains(first_note)); }
#[test] fn an_invented_number_is_refused_here_too() { assert_eq!(rewrite(&source, &book, dir, Which::DayText(0), &liar).unwrap(), None); }
```

- [ ] **Step 2:** Run: `cargo test -p core-book write` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen, mit denselben Anweisungen wie `write`.
- [ ] **Step 4:** Run: `cargo test -p core-book write` – Expected: PASS.
- [ ] **Step 5:** Commit `Write a single text of a book anew`

---

### Task 11: Ändern in Base

**Files:** Create: `apps/base/ui/src/{book-edit,book-edit-logic}.ts`, `apps/base/ui/tests/book-edit-logic.test.mjs` · Modify: `apps/base/src-tauri/src/{books,main,error}.rs`, `book-pages.ts`, `books-view.ts`, `api.ts`, `i18n/de.ts`, `style.css`, `index.html`

**Interfaces:**
- Produces:

```rust
book_edit(id: Uuid, edit: Edit) -> OpenBook            // copies the new photo first if `with` is not in the book
book_candidates(id: Uuid, spread: usize, photo: Uuid) -> { photos: Vec<{ photo, used: bool, taken }>, gone: usize }
book_rewrite(id: Uuid, which: Which) -> Option<String> // code "book_busy" while a book is being made
```
```ts
export function moveCrop(crop: Crop, dx: number, dy: number, photo: Size, place: Size): Crop;   // stays within the photo
export function changes(book: OpenBook, part: number): { text: string; undo: Edit }[];          // what can be brought back
```

Regeln:
- Ein Klick auf eine Stelle umrandet sie und zeigt in der Seitenleiste, was geht. Esc hebt die Wahl auf. Tab geht durch die Stellen der Seite, Enter wählt.
- *Foto:* „Anderes Foto“ (Kacheln, unbenutzte zuerst; „3 Fotos gibt es nicht mehr.“, wenn die Tour fehlt), „Weglassen“, „Ausschnitt schieben“ (ziehen auf der Seite oder Pfeiltasten, gespeichert beim Loslassen; gesperrt, wo nichts abgeschnitten wird). Auf dem Einband kommen alle Fotos des Buchs infrage.
- *Text:* Feld mit Zähler, gespeichert beim Verlassen, wie der Name einer Tour, auch beim Schließen des Fensters. „Leeren“, „Neu schreiben lassen“: Der neue Text steht zuerst nur als Vorschlag da, mit „Übernehmen“ und „Behalten“. Wer währenddessen tippt, verliert nichts.
- *Doppelseite* (nichts gewählt): „Andere Aufteilung“ (gesperrt, wenn es nur eine gibt), „Doppelseite weglassen“, darunter jede Änderung dieser Seite mit „Vorschlag zurückholen“, auch geleerte Texte und weggelassene Fotos. Eine weggelassene Doppelseite bleibt beim Blättern blass stehen, mit „Zurückholen“.
- Nur geänderte Seiten werden neu gezeichnet (`part_key`).

- [ ] **Step 1: Tests schreiben**

```js
test("the crop stops at the edge of the photo", () => assert.deepEqual(moveCrop({ x: 0.5, y: 0.5 }, 0, 9999, photo, place), { x: 0.5, y: lowest }));
test("a photo that fits cannot be moved", () => assert.deepEqual(moveCrop(middle, 20, 20, photo, same), middle));
test("a cleared quote can be brought back", () => assert.deepEqual(changes(book, 2)[0].undo, { Quote: { day: 0, second: false, text: null } }));
```
```rust
#[test] fn a_new_photo_is_copied_before_it_is_shown() { assert!(copy.is_file()); }
#[test] fn when_the_tour_is_gone_the_photos_of_the_book_are_left() { assert!(found.photos.iter().all(|p| p.used)); assert_eq!(found.gone, 3); }
#[test] fn an_edit_that_fails_changes_no_file() { assert_eq!(std::fs::read(&file).unwrap(), before); }
#[test] fn a_rewritten_text_is_not_stored_by_itself() { assert_eq!(store.book(id).unwrap(), before); }
```

- [ ] **Step 2:** Run: `node --test apps/base/ui/tests/book-edit-logic.test.mjs` und `cargo test -p zerogrid-base books` – Expected: FAIL.
- [ ] **Step 3:** Umsetzen.
- [ ] **Step 4:** Dieselben Befehle, dazu `(cd apps/base/ui && pnpm build)` – Expected: PASS.
- [ ] **Step 5:** Commit `Change photos, texts and spreads of a book in Base`

---

### Task 12: Selbsttest, Doku, Probe

**Files:** Modify: `apps/base/ui/src/books-selftest.ts`, `docs/BASE.md`, `docs/ENTWICKELN.md`, `docs/superpowers/specs/2026-12-26-fotobuch-design.md` (nur, was beim Bauen anders entschieden wurde)

- [ ] **Step 1:** Selbsttest erweitern, mit echten Mausereignissen: `photo_replaced`, `photos_swapped`, `photo_left_out_and_back`, `crop_dragged`, `text_changed_survives_restart`, `rewrite_kept_what_was_typed`, `layout_changed`, `spread_left_out_and_back`, `pdf_has_the_changes`.
- [ ] **Step 2:** Run wie in Aufgabe 8 – Expected: `"ok": true`; die anderen Selbsttests bleiben grün.
- [ ] **Step 3:** Doku ergänzen.
- [ ] **Step 4:** Die drei Befehle aus Aufgabe 8, Step 4 – Expected: grün.
- [ ] **Step 5:** Commit `Test the changing of books through the window`
- [ ] **Step 6: Halt.** Probe an der Kopie wie in Aufgabe 8, Prüfliste an den Nutzer: Würde er dieses Buch nach ein paar Änderungen drucken lassen? Push, PR und Merge nach seiner Zustimmung.
