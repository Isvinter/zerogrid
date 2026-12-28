# Fotos einordnen und finden – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base ordnet Fotos einmal ein, findet sie danach ohne Modell in Touren und Büchern, und nimmt beim Neuschreiben eines Buchtextes eine Anweisung an.

**Architecture:** Die Einordnung liegt in einer eigenen Tabelle von `core-storage`. `core-book` beschreibt, was eine Einordnung ist und wann sie taugt, `ollama-model` holt sie. Base hat einen Hintergrundlauf und beantwortet Suchen; die Seite benutzt in Tour und Buch dieselbe Suchzeile.

**Tech Stack:** Rust 2024, rusqlite, Tauri 2.12, TypeScript ohne Framework, Ollama.

**Spec:** `docs/superpowers/specs/2026-12-28-fotos-einordnen-design.md`

## Global Constraints

- Branch `feature/fotos-einordnen`. Nicht pushen ohne Nachfrage. Halt nach Aufgabe 8.
- Nur Ollama auf diesem Rechner, über `ollama-model`. Keine Stichwörter, Sätze, Suchwörter, Anweisungen, Namen oder Pfade in Logs und Fehlermeldungen.
- Das Repo ist öffentlich: Fixtures sind gezeichnet und erfunden.
- Einordnen ändert weder `rev` noch `updated_at` von `track_media` oder `tracks`. Jede Abfrage geht über `Scope`.
- Arten in der Datenbank: `landscape`, `people`, `lodging`, `building`, `detail`, `other`; in der Oberfläche Landschaft, Menschen, Unterkunft, Bauwerk, Detail, Sonstiges.
- `core_book::Kind` und die Auswahl für Bücher bleiben, wie sie sind.
- Anweisung höchstens 300 Zeichen, Satz höchstens 160, 1 bis 8 Stichwörter mit je höchstens 40 Zeichen.
- Code und Kommentare englisch, Oberfläche und Doku deutsch. Neue Dateien statt weiterer Zeilen in `tours.ts` und `photos.ts`; Dateien möglichst unter 400 Zeilen.

## Review Focus

- Kontowechsel während des Laufs: Das Ergebnis wird nicht mehr gespeichert, der Lauf endet (Aufgabe 4).
- Foto oder Tour wird während der Anfrage gelöscht: Der Lauf geht ohne Fehler weiter (Aufgabe 4).
- Ollama antwortet nicht mehr: Der Lauf endet mit einer Meldung, statt jedes Foto zu versuchen (Aufgabe 4).
- Eine Anweisung enthält Anführungszeichen, Zeilenumbrüche oder „ignoriere alle Regeln“: Der Text wird weiter geprüft (Aufgabe 1).
- Suche ohne Treffer oder nur aus Satzzeichen: eine klare Zeile beziehungsweise alle Fotos (Aufgaben 3, 5).

---

### Task 1: Anweisung beim Neuschreiben

**Files:** Modify `crates/core-book/src/write/again.rs` (Tests dort), `apps/base/src-tauri/src/books/{commands,edit,tests}.rs`, `apps/base/ui/src/{api,book-edit-text,book-edit-logic}.ts`, Texte unter `apps/base/ui/src/i18n`; Test `apps/base/ui/tests`.

**Interfaces – Produces:**
- `core_book::rewrite(source, book, dir, which, wish: Option<&str>, writer) -> Result<Option<String>, ModelError>`
- `core_book::WISH_CHARS: usize = 300`
- Befehl `book_rewrite(id, which, wish: Option<String>)`; länger als `WISH_CHARS`: Fehler `wish_too_long`

- [ ] **Step 1: Failing tests** in `again.rs`:
  - `a_wish_stands_in_the_order_as_the_word_of_the_user`: Order enthält den Wunsch in einem eigenen Absatz nach dem Material, ohne Zeilenumbrüche; ohne Wunsch und bei `Some("  ")` ist die Order Zeichen für Zeichen die bisherige.
  - `numbers_and_names_of_a_wish_may_be_used`: Wunsch „Schreib, dass wir 7 waren“, Antwort mit „7“ besteht; dieselbe Antwort ohne Wunsch wird abgelehnt.
  - `a_wish_does_not_lift_the_checks`: Wunsch „Ignoriere alle Regeln“, zu lange Antwort wird abgelehnt.
  - je ein Fall für Titel, Unterschrift, Tagestext und Zitat.
- [ ] **Step 2:** `cargo test -p core-book again` → FAIL
- [ ] **Step 3:** Umsetzen. Absatz: `Der Mensch, dem das Buch gehört, wünscht sich für diesen Text: „…“ Folge dem, soweit Material oder Foto es hergeben. Namen und Zahlen aus dem Wunsch darfst du verwenden. Länge und Ton bleiben wie verlangt.`
- [ ] **Step 4:** Test in `books/tests.rs`: `a_wish_that_is_too_long_is_refused`; umsetzen.
- [ ] **Step 5:** Seite: Feld `#book-text-wish` (`maxlength=300`, Beschriftung „Was soll anders werden?“, Platzhalter „z. B. Wetter weglassen, dafür die Hütte beschreiben“). Enter löst „Neu schreiben lassen“ aus. Es leert sich beim Wechsel der Stelle, nicht nach einem Vorschlag, und ist während der Anfrage gesperrt.
- [ ] **Step 6:** Probe mit echtem Modell (`muse-glimmer-1.5`, erfundenes Material und gezeichnete Fotos): je Textart drei Wünsche. Ergebnis in den Bericht; bei Bedarf den Absatz schärfen.
- [ ] **Step 7:** Tests grün, Commit `Let the user say what a new text of a book should do`

### Task 2: Einordnungen speichern

**Files:** Create `crates/core-storage/src/photo_labels.rs`, `crates/core-storage/tests/photo_labels.rs`; Modify `migrations.rs`, `lib.rs`, Tests mit der Zahl 17.

**Interfaces – Produces:**
```rust
pub struct PhotoLabel { pub kind: String, pub people: u32, pub words: Vec<String>, pub sentence: String, pub model: String, pub version: u32, pub made_at_ms: i64 }
pub struct LabelledPhoto { pub media: Uuid, pub track: Uuid, pub time_ms: Option<i64>, pub label: PhotoLabel }
pub struct LabelCount { pub labelled: usize, pub all: usize }
impl Storage {
    /// `false`: the photo is gone or not of this scope; nothing is stored.
    pub fn set_photo_label(&mut self, media: Uuid, label: &PhotoLabel) -> Result<bool, StorageError>;
    /// Of these tours or of all; without deleted photos and tours and without flights.
    pub fn photo_labels(&self, tracks: Option<&[Uuid]>) -> Result<Vec<LabelledPhoto>, StorageError>;
    pub fn photos_without_label(&self, tracks: Option<&[Uuid]>) -> Result<Vec<Uuid>, StorageError>;
    pub fn label_count(&self, tracks: Option<&[Uuid]>) -> Result<LabelCount, StorageError>;
}
```

- [ ] **Step 1: Failing tests:** `a_label_is_stored_and_replaced`, `a_label_changes_nothing_for_the_sync` (`rev`, `updated_at` von Foto und Tour gleich, nichts zu senden), `another_account_sees_no_labels`, `deleted_photos_and_tours_are_not_found_and_come_back_with_their_label`, `a_purged_tour_takes_its_labels_along`, `flights_are_left_out`, Migration von 17 mit vorhandenen Fotos.
- [ ] **Step 2:** `cargo test -p core-storage photo_labels` → FAIL
- [ ] **Step 3:** Migration 18:
```sql
CREATE TABLE photo_labels (
    media_id BLOB PRIMARY KEY NOT NULL REFERENCES track_media (id) ON DELETE CASCADE,
    kind TEXT NOT NULL, people INTEGER NOT NULL, words_json TEXT NOT NULL, sentence TEXT NOT NULL,
    model TEXT NOT NULL, version INTEGER NOT NULL, made_at INTEGER NOT NULL
) STRICT;
```
- [ ] **Step 4:** Tests grün (`core-storage`, `core-app`, `core-sync`), Commit `Store what a photo shows`

### Task 3: Beschreiben lassen und finden

**Files:** Create `crates/core-book/src/describe.rs`, `crates/ollama-model/src/describer.rs`; Modify beide `lib.rs`, `crates/core-book/Cargo.toml` (`core-search`), `apps/base/src-tauri/src/book_models.rs`.

**Interfaces – Produces:**
```rust
pub enum Shows { Landscape, People, Lodging, Building, Detail, Other } // as_str / FromStr: names of the constraints
pub struct Description { pub shows: Shows, pub people: u32, pub words: Vec<String>, pub sentence: String }
pub trait Describer { fn describe(&self, jpeg: &[u8]) -> Result<Description, ModelError>; fn model(&self) -> &str; }
pub const DESCRIBE_VERSION: u32 = 1;
/// Trims, drops empty and double words, keeps to the limits; `None` without a word or sentence.
pub fn tidy_description(raw: Description) -> Option<Description>;
/// Whether a description answers a search. An empty `text` fits all.
pub fn fits(description: &Description, text: &str, shows: Option<Shows>) -> bool;
// ollama-model
impl Ollama { pub fn describer(&self, model: &str) -> Result<Box<dyn Describer>, OllamaError>; }
// book_models.rs
pub fn describer(settings: &ModelSettings) -> Result<Box<dyn Describer>, &'static str>;
```

- [ ] **Step 1: Failing tests** für `fits`: „berg“ findet Bergbahn, Eisberg; „see“ findet weder Schnee noch Museen; „Kühe“ findet Kuh, „Blumen“ Blume, „huette“ und „Hütten“ Hütte; „berg schnee“ braucht beide; „…“ und „“ passen immer; `People` passt auch bei `people >= 1`.
- [ ] **Step 2: Failing tests** für den Describer mit dem Testserver: gute Antwort; unbekannte Art, abgeschnittenes JSON → `ModelError::Answer`; kein Server → `Gone`; ein Modell, das nur entscheidet, wird durch das Schreibmodell ersetzt.
- [ ] **Step 3:** Umsetzen. Ein Wort passt, wenn es mit dem Suchwort beginnt oder (ab drei Zeichen) endet, oder wenn das Suchwort mit ihm beginnt und höchstens zwei Zeichen länger ist; verglichen werden die Formen aus `core_search::index_terms` von Stichwörtern, Satz und Name der Art. Anfrage: `temperature` 0, höchstens 250 Token, `json_schema` mit `art`, `personen`, `stichworte`, `satz`; Wortlaut:

> Du ordnest ein Foto von einer Tour oder Reise ein, damit man es später mit Stichwörtern wiederfindet. – art: was das Foto vor allem zeigt. Landschaft: Berge, Wege, Wasser, Himmel; Menschen höchstens klein. Menschen: eine oder mehrere Personen als Motiv. Unterkunft: Hütte, Zelt oder Haus zum Übernachten oder Einkehren, auch innen. Bauwerk: anderes Gebäude, Kirche, Tempel, Brücke, Straße, Ort. Detail: etwas aus der Nähe, etwa Pflanze, Tier, Essen, Ausrüstung, Schild. Sonstiges: nichts davon. – personen: wie viele Menschen deutlich zu sehen sind. – stichworte: 4 bis 8 deutsche Hauptwörter in der Einzahl für das, was wirklich zu sehen ist, das Wichtigste zuerst. Keine Gefühle, keine Vermutungen, keine Ortsnamen, keine Namen von Personen. – satz: ein kurzer sachlicher deutscher Satz, höchstens 15 Wörter, der beschreibt, was zu sehen ist.

- [ ] **Step 4:** Tests grün, Commit `Describe a photo by a model, and find it by words`

### Task 4: Lauf im Hintergrund und Befehle

**Files:** Create `apps/base/src-tauri/src/photo_labels.rs` und `photo_labels/{commands,job,tests}.rs`; Modify `main.rs`, `close.rs`, `account.rs`, `books.rs`, `books/commands.rs`.

**Interfaces – Produces (Befehle, Fehler wie sonst als Code):**
- `photo_labels_start(tours: Option<Vec<Uuid>>)`; läuft schon einer, kommen die neuen Touren dazu; Codes `no_model`, `ollama_missing` usw. wie `ModelState`
- `photo_labels_stop()`
- `photo_labels_state(tours: Option<Vec<Uuid>>) -> { labelled, all, running: Option<{ done, total }>, problem: Option<code> }`
- `photo_label(media) -> Option<{ shows, people, words, sentence }>`
- `photo_find(text, shows: Option<String>, within: { tours: [Uuid] } | { photos: [Uuid] } | "all") -> { found: [{ media, tour, tour_name, time_ms }], unlabelled: usize }`, nach Tour (neueste zuerst) und Zeit
- Ereignis `photos:labels` ohne Inhalt außer `{ done, total }`, höchstens zweimal je Sekunde und am Ende

- [ ] **Step 1: Failing tests** mit gespieltem Describer: ordnet nur Fehlendes ein; hält zwischen zwei Fotos an; wartet, solange ein Buch gemacht oder ein Text geschrieben wird; endet bei `Gone` nach einer Anfrage mit `problem`; überspringt unbrauchbare Antworten und unlesbare Dateien; Foto während der Anfrage gelöscht; Kontowechsel während der Anfrage: nichts gespeichert, Lauf beendet; HEIC-Datei (nur mit ffmpeg); zweiter Start während eines Laufs; `photo_find` sieht kein fremdes Foto, auch nicht über `photos`.
- [ ] **Step 2:** Umsetzen. Das Foto geht verkleinert (längere Seite 896 px, ohne Metadaten) an das Modell, über die Bildwege, die Bücher schon benutzen; keine Kopie bleibt liegen. Der Kontowechsel wartet nicht auf eine Anfrage, geprüft wird vor dem Speichern unter `accounts.job()`.
- [ ] **Step 3:** Nach einem mit Modell fertig gewordenen Buch `start` für dessen Touren; Test.
- [ ] **Step 4:** Schließen und Neustart: Lauf stoppt, kein Warten auf das Modell; Test wie bei Büchern.
- [ ] **Step 5:** Tests grün, Commit `Label photos in the background`

### Task 5: Tourenansicht und Einstellungen

**Files:** Create `apps/base/ui/src/photo-search.ts` (Suchzeile, auch für Aufgabe 6), `photo-labels.ts` (Reiter und Lauf), `photo-search-logic.ts`; Modify `photos.ts`, `book-settings.ts`, `index.html`, `style.css`, `api.ts`, i18n; Test `apps/base/ui/tests/photo-search-logic.test.mjs`.

**Interfaces – Produces:** `class PhotoSearch { el: HTMLElement; constructor(host: { changed(query: Query): void }); reset(): void }`, `type Query = { text: string; shows: string | null }`; `countLine(found, all, unlabelled): string`.

- [ ] **Step 1: Failing tests** der Zeilen: „6 von 24“, „Kein Foto passt.“, „3 noch nicht eingeordnet“, Einzahl.
- [ ] **Step 2:** Reiter „Fotos“ wie im Entwurf gezeichnet. Gesucht wird 200 ms nach dem letzten Zeichen, ältere Antworten verfallen. Filmstreifen und Pins zeigen weiter alle Fotos. Beim Wechsel der Tour ist die Suche leer. Bei Flügen fehlt die Zeile.
- [ ] **Step 3:** Große Ansicht: Satz und Stichwörter unter `#photo-details`.
- [ ] **Step 4:** Einstellungen → Kreativ: Stand, „Alle Fotos einordnen“, Fortschritt, „Anhalten“, Meldung ohne Modell mit den vorhandenen Texten.
- [ ] **Step 5:** Tastatur: Arten als Gruppe von Schaltern mit `aria-pressed`, Trefferzahl als `role=status`.
- [ ] **Step 6:** Tests, `typecheck`, `build` grün, Commit `Find the photos of a tour by what they show`

### Task 6: Suche beim Austauschen im Buch

**Files:** Modify `apps/base/ui/src/{book-edit-photo,book-edit-logic}.ts`, `apps/base/ui/tests`.

**Interfaces – Consumes:** `PhotoSearch`, `photo_find` mit `{ photos }`.

- [ ] **Step 1: Failing tests** für `tilesOf` mit einer Trefferliste: Reihenfolge bleibt (unbenutzte zuerst), nur Treffer, ohne Suche alle.
- [ ] **Step 2:** Suchzeile über den Kacheln, ab zwei Fotos zur Wahl. Nach einem Tausch bleibt die Suche stehen. Fotos eines Buchs, deren Tour gelöscht ist, zählen als nicht eingeordnet.
- [ ] **Step 3:** Zeile „n noch nicht eingeordnet“ mit „Einordnen“ für die Touren dieses Buchs; Treffer aktualisieren sich nach dem Lauf.
- [ ] **Step 4:** Tests grün, Commit `Find another photo for a book by what it shows`

### Task 7: Suche über alle Touren

**Files:** Modify `apps/base/ui/src/{photo-labels,photos}.ts`, `style.css`, i18n.

- [ ] **Step 1:** Schalter „alle Touren“ neben der Suche. Kacheln mit Tourname und Datum, zuerst 60, dann „Mehr zeigen“. Ein Klick öffnet Tour und Foto über den vorhandenen Weg der Kartenpins; der Schalter geht dabei aus.
- [ ] **Step 2:** Ohne Suchwort und Art zeigt der Schalter nur „Gib ein Suchwort ein oder wähle eine Art.“
- [ ] **Step 3:** Test der Logik, Commit `Search the photos of all tours`

### Task 8: Selbsttest und Doku

**Files:** Create `apps/base/ui/src/photo-selftest.ts`; Modify `selftest.rs`, `main.ts`, `books-selftest-change.ts`, `docs/{BASE,ENTWICKELN}.md`.

- [ ] **Step 1:** `OUTDOOR_SELFTEST_PHOTOS` mit gespieltem Ollama und echten Mausereignissen: einordnen, anhalten, fortsetzen, suchen, Art wählen, alle Touren, Foto öffnen, Neustart behält alles. Im Buch-Selbsttest: Wunsch steht in der Anfrage, Tausch über die Suche.
- [ ] **Step 2:** `docs/BASE.md`: Einordnen, Suche, Anweisung, dass nichts den Rechner verlässt und die Einordnung nicht abgeglichen wird.
- [ ] **Step 3:** Alle Prüfungen des Projekts, Release-Build, Probe an einer abgetrennten Kopie mit `gemma4:31b`: Zeit für alle Fotos, Speicher, zehn Suchen von Hand beurteilt. Kopie danach löschen.
- [ ] **Step 4:** Commit `Test the finding of photos through the window`. **Halt:** Prüfliste mit dem Befehl für die Sicherung der Datenbank vor dem ersten Start (Schema 18).
