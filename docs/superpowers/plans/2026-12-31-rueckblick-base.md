# Jahresrückblick, Etappe 3: In Base – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In „Kreativ“ macht „Neuer Rückblick“ aus einem Jahr eine Liste, die man ändern kann, und daraus im Hintergrund ein Buch zum Ansehen und als PDF.

**Architecture:** Was der Nutzer an der Liste ändert, sind reine Rechnungen in `core_book::review` über `Outline`. Ein Speicher `Reviews` legt Liste, Zwischenstand und Buch in `reviews/<id>/` ab, nach dem Vorbild von `Calendars`. Base sammelt mit `review_source::gather`, führt den Lauf über den gemeinsamen Platz `Making` und zeigt den Rückblick als dritte Art in `WorkView`.

**Tech Stack:** Rust 2024, Tauri 2.12, TypeScript ohne Framework. Keine neue fremde Abhängigkeit.

**Spec:** `docs/superpowers/specs/2026-12-30-jahresrueckblick-design.md`, vor allem „Der Rückblick entsteht“, „Die Liste“, „Aufbau und Daten“.

## Global Constraints

- Branch `feature/jahresrueckblick-base` von main, nachdem Etappe 2 übernommen ist. Nicht pushen ohne Nachfrage. **Ein Halt am Ende: Der Nutzer prüft.**
- Etappe 4 bleibt draußen: Fotos, Ausschnitte, Texte und Seiten im fertigen Buch ändern, „Kopieren“, „Rückgängig“. Der Vorschlag (`proposal.json`) wird schon jetzt gespeichert, damit Etappe 4 auch mit Büchern aus Etappe 3 geht.
- `book-cli rueckblick` behält Verhalten und Ausgabe: Mit unveränderter Liste entstehen dieselben Bytes wie vorher. Buch und Kalender behalten Format, Dateien, Verhalten und Prüfwerte.
- `outdoor.sqlite` und `photos.sqlite` behalten ihr Schema. An Touren, Fotos, Ordnern und Personen wird nur gelesen; einzige Ausnahme ist „Sportart der Tour ändern …“ nach einer Rückfrage.
- Es entsteht immer nur eines: Buch, Kalender oder Rückblick. Das Zusammenstellen der Liste zählt nicht dazu (gemessen: 2 bis 6 s, kein Modell).
- Alles hat einen Besitzer; ein Konto sieht, zählt und ändert nichts vom anderen. Nach einem Kontowechsel ist nichts Gesammeltes mehr im Speicher.
- Fotos, Namen, Orte, Tage, Titel, Stichworte und Texte stehen nie in Log, Fehlertext oder `Debug`. Zuhause wird nie gespeichert und nie gezeigt. Dateien in `reviews/` darf nur der Nutzer lesen (`Readers::OnlyTheUser`).
- Tests brauchen kein Ollama, kein Netz, keine echten Daten. Keine Orte, Tage oder Zahlen des Nutzers im Repo, in Berichten oder Commit-Texten. Beispielnamen: Emma, Oma, Opa, Paul.
- Code und Kommentare englisch, Oberfläche und Doku deutsch, in der Oberfläche kein „du“. Alles geht auch mit der Tastatur. Dateien möglichst unter 400 Zeilen.

## Entscheidungen, die die Spec offen lässt

- **Ziehen und Menü:** Ein Tag lässt sich mit der Maus in ein anderes Kapitel ziehen; dasselbe steht in seinem Menü „⋯ → In ein anderes Kapitel …“. Verbinden, Teilen und Weglassen stehen nur im Menü.
- **„Dazwischen“** zeigt aufgeklappt seine Runden und die Tage draußen, die in kein Kapitel passten. Beide lassen sich in ein Kapitel nehmen oder zu einem eigenen machen. Sein Haken entscheidet, ob die Balken im Buch stehen.
- **„Ganz weglassen“** landet in einem Abschnitt „Weggelassen“ ganz unten, dort holt „Wieder aufnehmen“ es zurück.
- **Nach einem Abbruch** bleibt die Liste änderbar, bis ein Buch da ist. Bewertete Fotos und passende Texte gelten weiter.
- **„Liste ändern …“** an einem fertigen Rückblick nimmt Fotokopien und Noten mit (harte Links), damit das Modell nicht alles noch einmal ansieht.
- **Vorgaben im Formular:** laufendes Jahr, im Januar und Februar das letzte; Outdoor, normal, alle Quellen, niemand gewählt, Titel ist das Jahr, darunter „Unterwegs“.
- **Überschrift der Schlussseite:** „Das Meiste auf einer Tour“ wird zu „Höhepunkte“, weil dort auch Gipfel ohne Aufzeichnung stehen.

## Review Focus

- **Die Daten ändern sich zwischen Liste und Buch:** Tour gelöscht, Sportart geändert, Ordner abgezogen, neue Fotos. Nichts bricht ab, nichts Gelöschtes steht im Buch, und was der Nutzer geändert hat, bleibt (Aufgaben 2, 3, 4).
- **Viele Änderungen durcheinander:** teilen, verbinden, verschieben, weglassen, zurückholen. Kein Tag, keine Tour und kein Foto steht je doppelt oder geht verloren (Aufgabe 2).
- **Kontowechsel oder Abmelden,** während gesammelt, geändert oder gebaut wird: Nichts vom alten Konto erscheint oder wird beim neuen gespeichert (Aufgaben 4, 5, 6).
- **Schnelle Klicks und Tippen in den Stichworten:** Jede Änderung wird gespeichert, keine Antwort überschreibt, was inzwischen getippt wurde, auch nicht beim Schließen von Base (Aufgabe 6).
- **Ein Zeitraum mit fast nichts:** Das Formular sagt, was fehlt, statt eine leere Liste anzulegen; eine Liste ohne einen Haken ergibt kein Buch (Aufgaben 4, 6).

---

### Task 1: Prüfung auf GitHub in Teilen

**Files:** Modify `.github/workflows/ci.yml`.

Der Job `test` braucht rund 55 Minuten, weil zwei Blöcke hintereinander laufen (38 und 18 Minuten). Er wird zu vier Jobs, die gleichzeitig laufen: `style` (Farbtabelle, Seite bauen, Seitentests, fmt, clippy), `test-books` (`core-book`, `book-cli`, `review-source`, `ollama-model`, `picture-tools`), `test-rest` (`--workspace` ohne diese) und `test-without-routing` (`-p core-routing -p core-app`). Jeder Test läuft weiter genau so oft wie vorher.

- [ ] **Step 1:** Vor der Änderung auf dem eigenen Rechner die Zahl der Tests von `cargo test --workspace --exclude vario-app --exclude tauri-plugin-vario-sensors -- --list` festhalten; nach der Aufteilung ist die Summe der beiden Teile gleich. Achtung bei Features: Beide Teile einzeln bauen und grün sehen.
- [ ] **Step 2:** Commit `Run the tests on GitHub side by side`. Die Dauer zeigt erst der PR; dort die Aufteilung nach gemessener Zeit nachstellen, wenn ein Teil über 25 Minuten braucht.

### Task 2: Die Liste ändern

**Files:** Create `crates/core-book/src/review/{edit,renewed,taken}.rs` mit Tests; Modify `review/{outline,make,covered,numbers,render}.rs`, `review.rs`.

**Interfaces – Produces:**
```rust
pub struct Chapter { /* … */ #[serde(default)] pub own_title: bool }
pub struct Outline { /* … */ #[serde(default = "yes")] pub between_ticked: bool, #[serde(default)] pub left_out: Vec<LeftOut>, /** the user changed something */ #[serde(default)] pub changed: bool }
/// Nowhere in the book. `chapter`: where it goes back to, if that is still there.
pub struct LeftOut { pub day: OutlineDay, pub chapter: Option<Uuid> }
/// Where a day is: in a chapter, a recording in between, or a loose day.
pub enum At { Day { chapter: Uuid, date: Date }, Between(Uuid), Loose(Date) }
pub enum OutlineEdit {
    TickChapter { chapter: Uuid, on: bool }, TickDay { chapter: Uuid, date: Date, on: bool }, TickBetween(bool),
    /// Empty: as proposed again.
    Title { chapter: Uuid, title: String }, Keywords { chapter: Uuid, keywords: String },
    /// Only of a day nobody recorded.
    Kind { chapter: Uuid, date: Date, what: DayKind },
    Move { from: At, /** `None`: a chapter of its own */ to: Option<Uuid> },
    /// `chapter` takes all days of the next one in the list.
    Join { chapter: Uuid }, /** `from` is the first day of the new one */ Split { chapter: Uuid, from: Date },
    LeaveOutChapter { chapter: Uuid }, LeaveOut(At), TakeBack { at: usize },
}
pub enum OutlineEditError { NotHere, Recorded, TooLong { most: usize }, OnlyDay }
pub fn apply_outline(outline: &mut Outline, input: &ReviewInput, edit: OutlineEdit) -> Result<(), OutlineEditError>;
/// `old` with the days there are now: what the user changed stays as far as its days exist.
pub fn renewed(old: &Outline, fresh: Outline, input: &ReviewInput) -> Outline;
/// The input without what was left out. Where home is does not change by it.
pub fn taken(input: &ReviewInput, outline: &Outline) -> ReviewInput;
/// Another one as soon as anything a list or a book is made from is another.
pub fn fingerprint(input: &ReviewInput) -> Uuid;
/// Titles from the map for all chapters without one of the user's own.
pub fn entitled(outline: Outline, named: &Named) -> Outline;
```
Regeln:
- `produce_review` erkennt den eigenen Titel an `own_title`, nicht mehr am Vergleich mit einer frischen Gliederung, und rechnet mit `taken`. `book-cli` setzt nie einen.
- Titel höchstens 80 Zeichen, Stichworte 300.
- Zwei verbundene Kapitel behalten Titel und Kennung des ersten, die Stichworte beider mit Komma. Eine Reise und eine Gruppe werden eine Reise; ein Monat lässt sich nicht verbinden und nicht teilen. Beim Teilen bekommt der zweite Teil eine neue Kennung aus seinen Tagen und einen Titel wie vorgeschlagen.
- Kommt ein Tag in ein Kapitel, das dieses Datum schon hat, wird es ein Tag. Kapitel stehen immer nach ihrem ersten Tag, ein leeres verschwindet (`OnlyDay`, wenn der letzte Tag eines Monats verschoben werden soll).
- `Dazwischen` ohne Haken: keine Balken; Touren zählen weiter in Zahlen, Karte und Bestwerten. Weggelassenes zählt nirgends, auch nicht als Tag ohne Aufzeichnung.
- `renewed`: ohne `changed` ist das Ergebnis `fresh`. Sonst bleibt jeder Tag, wo er war, mit Haken, Art, Titel und Stichworten; seine Fotos kommen aus `fresh`. Neue Tage gehen in das alte Kapitel, in dem die meisten anderen Tage ihres frischen Kapitels stehen, sonst kommt ihr frisches Kapitel dazu. Verschwundene fallen weg; geht dabei ein Kapitel mit eigenem Titel oder Stichworten verloren, sagt es ein Hinweis, ohne den Titel zu nennen.

- [ ] **Step 1: Failing tests:** jede Änderung und jeder Fehler; 2.000 zufällige Folgen von Änderungen: jede Tour, jeder Flug und jedes Foto höchstens einmal, nichts verschwindet aus der Summe von Kapiteln, Dazwischen, losen Tagen und Weggelassenem; Weglassen und Wiederaufnehmen ergibt den Anfang; `renewed(x, dieselben Daten) == x` für jede dieser Listen; Tour gelöscht, Tour dazu, Sportart geändert, Fotos dazu; Weggelassenes fehlt in Zahlen, Karte, Schluss und Texten, und Zuhause bleibt gleich; alte Datei ohne die neuen Felder wird gelesen; Prüfwerte von `book-cli rueckblick` unverändert bis auf „Höhepunkte“.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Change the list of a review`

### Task 3: Speicher

**Files:** Create `crates/core-book/src/review/store.rs`, `review/store/{copied,tests}.rs`; Modify `calendar/store/copied.rs` (nur, was beide nutzen).

**Interfaces – Consumes:** Task 2. **Produces:**
```rust
/// `reviews/<id>/{state,outline,done,review,proposal}.json`, the copies in `photos` and the reliefs.
pub struct Reviews { /* … */ }
pub struct ReviewState { pub version: u32, pub owner: Option<Uuid>, pub asked: ReviewAsked, pub created_ms: i64, pub stage: ReviewStage, pub remarks: Vec<String> }
pub enum ReviewStage { Draft, Book(Progress) }
pub struct ReviewAsked { pub order: ReviewOrder, pub tours: bool, pub flights: bool, /** `None`: all */ pub folders: Option<Vec<Uuid>> }
/// `made_from`: the fingerprint of the input it was made of last.
pub struct StoredOutline { pub outline: Outline, pub made_from: Uuid }
impl Reviews {
    pub fn at(data_dir: &Path) -> Reviews;
    pub fn list(&self, owner: Option<Uuid>) -> Vec<ReviewEntry>;    pub fn entry(&self, id: Uuid, owner: Option<Uuid>) -> Option<ReviewEntry>;
    pub fn create(&self, owner: Option<Uuid>, asked: &ReviewAsked, outline: &StoredOutline) -> Result<Uuid, StoreError>;
    pub fn state(&self, id: Uuid) -> Result<ReviewState, StoreError>;    pub fn outline(&self, id: Uuid) -> Result<StoredOutline, StoreError>;
    /// `StoreError::Finished` once there is a book.
    pub fn change_outline<T>(&self, id: Uuid, change: impl FnOnce(&mut StoredOutline) -> Result<T, StoreError>) -> Result<T, StoreError>;
    pub fn keep(&self, id: Uuid, done: &ReviewDone) -> Result<(), StoreError>;    pub fn begin_again(&self, id: Uuid) -> Result<ReviewAgain, StoreError>;
    pub fn set_stage(&self, id: Uuid, stage: ReviewStage, remarks: Vec<String>) -> Result<(), StoreError>;
    pub fn finish(&self, id: Uuid, review: &Review, remarks: Vec<String>) -> Result<(), StoreError>;    pub fn review(&self, id: Uuid) -> Result<Review, StoreError>;
    /// A new draft with the list, the copies and the marks of a finished one.
    pub fn draft_of(&self, id: Uuid, has_room: &dyn Fn(u64) -> bool) -> Result<Uuid, StoreError>;
    pub fn folder(&self, id: Uuid) -> PathBuf;    pub fn delete(&self, id: Uuid) -> Result<(), StoreError>;
    pub fn claim(&self, user: Uuid) -> Result<usize, StoreError>;    pub fn delete_of(&self, user: Uuid) -> Result<usize, StoreError>;
}
```
Sorgfalt wie bei `Calendars`: Ordnersperre, unteilbares Schreiben, beschädigt und „neuere Version“ getrennt, nach dem Fertigstellen höchstens acht Fotos je Kapitel außerhalb der Seiten behalten.

- [ ] **Step 1: Failing tests** wie `calendar/store/tests`: Absturz an jeder Stelle von `create`, `finish` und `draft_of`; beschädigte und neuere Dateien; fremdes Konto; Entwurf eines fertigen bleibt ganz, wenn das Original gelöscht wird; Verweigerungen des Modells gehen mit; `Debug` nennt weder Titel noch Tage noch Stichworte.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Store the reviews beside the calendars`

### Task 4: Sammeln, Lauf und Befehle in Base

**Files:** Create `apps/base/src-tauri/src/reviews.rs`, `reviews/{accounts,commands,forms,gathered,job,pages,pdf}.rs` mit Tests, `crates/core-app/src/outdoor_folders.rs`; Modify `making.rs`, `main.rs`, `account.rs`, `error.rs`, `page_pictures.rs`, `calendars/{accounts,job}.rs` und `books` (nur Gemeinsames), `Cargo.toml` von `apps/base/src-tauri`.

**Interfaces – Consumes:** Tasks 2, 3, `review_source::{gather, Maps}`. **Produces:**
```rust
impl App { /** folders whose photos all count as outdoors, of the open account */ pub fn outdoor_folders(&self) -> Result<BTreeSet<Uuid>, AppError>; pub fn set_outdoor_folder(&self, folder: Uuid, on: bool) -> Result<(), AppError>; }   // as account_setting.rs
/// The input of the review that is open, so that a click need not wait for it. One at most; gone with the account.
struct Gathered { review: Uuid, input: ReviewInput, named: Named }
```
```text
reviews_overview            Einträge und der laufende; Ereignisse reviews:changed, reviews:progress
review_form                 Jahre mit Daten, Personen, Ordner mit „immer Outdoor“
review_set_outdoor(folder, on)
review_compose(asked)       sammelt, legt den Entwurf an, gibt die Kennung zurück; review_nothing mit Gründen, review_too_long, review_period (über zwölf Monate)
review_open(id)             OpenReview { entry, asked, remarks, list, made }
review_edit(id, edit)       gibt OpenReview zurück; review_not_here, review_recorded, review_too_long, review_finished
review_renew(id)            „Neu zusammenstellen“
review_create(id, plain), review_cancel, review_resume(id, plain)
review_change_list(id)      neuer Entwurf aus einem fertigen; review_no_space
review_pdf(id, print, path), review_delete(id), reviews_of_account
review://<id>/<page>?w=…    Seite als Bild, nur für ihr Konto
```
`ListForm`: Kapitel mit Kennung, Art, Titel, `own_title`, Stichworten, Zeit, Werten, Fotozahl und Tagen (Datum, Art, ob aufgezeichnet, Werte, Fotozahl, Haken, `goes_on` bei Touren über mehrere Tage), Dazwischen mit Summe, Weggelassenes, Hinweise, `pages` aus `expected_pages`, `suspects`, `outdated` (Fingerabdruck passt nicht mehr). Alle Zahlen und Wörter kommen aus `core_book::review` (`day_values`, `chapter_values`, `day_name`, `days_line`), nichts rechnet die Seite.

`review_open` sammelt beim ersten Öffnen einer Liste neu (Sekunden, `Gathered`), danach nur nach einer Änderung an Touren, Fotos oder Personen (`photo_changes`). Eine fertige Liste ohne „Liste ändern …“ sammelt nie. Der Lauf sammelt immer neu, wendet `renewed` an, wenn der Fingerabdruck abweicht, und sagt es in den Hinweisen. Verschwindet eine Karte währenddessen, fehlen Namen oder Relief; der Lauf geht weiter. Welche Modelle schreiben und bewerten, steht in den vorhandenen Einstellungen unter „Kreativ“; für die Texte gilt die Vorgabe `gemma4:31b` nur, solange dort nichts gewählt ist und nur für Rückblicke. Konto: `claim`, `will_forget`, `forget`, `finish_pending` wie bei Kalendern, `account_removed` zählt Rückblicke mit.

- [ ] **Step 1: Failing tests** (Vorbild `calendars/tests`): anlegen, ändern, erstellen, abbrechen, Liste danach ändern, weitermachen, fertig; Neustart in jedem Zustand; Tour gelöscht zwischen Liste und Lauf; Sportart geändert, dann `outdated`; Ordner abgezogen; Kontowechsel während `review_compose`, `review_edit` und des Laufs; zweites Konto sieht nichts, auch nicht über `review://`; Buch und Kalender sind solange gesperrt; leerer Zeitraum legt nichts an; Liste ohne Haken ergibt `review_nothing`; Anmelden übernimmt Rückblicke und Ordnerhaken, Entfernen des Kontos löscht sie, auch nach einem Absturz; nichts Privates im Log.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Make reviews in Base`

### Task 5: Formular, Rückblicke in „Kreativ“, Ansehen

**Files:** Create `apps/base/ui/src/{review-logic,review-new,review-view,review-pages}.ts`, `tests/review-logic.test.mjs`; Modify `creative-{list,row,work}.ts` (dritte Art, Zustand „Entwurf“), `book-pages.ts`/`calendar-pages.ts` (nur Gemeinsames), `calendar-pdf.ts` (PDF-Menü teilen), `shell.ts`, `api.ts`, `index.html`, `i18n`, `style.css`.

Knopf „Neuer Rückblick“ neben Buch und Kalender; Formular wie die Skizze der Spec, „immer Outdoor“ klein hinter jedem Fotoordner; „Zusammenstellen“ zeigt „Base sucht zusammen …“ und öffnet dann die Liste. In „Kreativ“ steht ein Rückblick ohne Buch als „Entwurf“ und öffnet seine Liste. Fertig liegt er an Stelle der Karte und blättert wie ein Kalender; links PDF (zum Ansehen, für die Druckerei mit der Zahl leerer Seiten und zu grober Fotos), Hinweise, „⋯ → Liste ändern …“ und „Löschen“. Dass Ändern im Buch noch fehlt, sagt nur die Doku.

- [ ] **Step 1: Failing tests:** Vorgabe des Jahres im Dezember, Januar und März; Zeitraum über zwölf Monate; Ein- und Mehrzahl; Reihenfolge der gemeinsamen Liste mit drei Arten; Entwurf, laufend, wartend, fertig, unlesbar; späte Antworten und Kontowechsel verworfen; die Texte „ein Buch oder ein Kalender entsteht gerade“ nennen jetzt alle drei.
- [ ] **Step 2:** FAIL sehen, umsetzen. Seitentests, Typecheck, Build. Commit `Show reviews beside books and calendars`

### Task 6: Die Liste in der Oberfläche

**Files:** Create `apps/base/ui/src/{review-list,review-list-row,review-list-logic,review-edits,review-drag}.ts`, `tests/{review-list-logic,review-edits}.test.mjs`; Modify `review-view.ts`, `tour-check.ts` (Rückweg zur Liste), `index.html`, `api.ts`, `i18n`, `style.css`.

Die Liste braucht Platz und steht an Stelle der Karte, der Kopf mit „Buch erstellen“ bleibt beim Rollen sichtbar. Aufbau wie die Skizze der Spec, dazu „Dazwischen“ und „Weggelassen“ zum Aufklappen. Menü eines Kapitels: „Umbenennen“, „Mit dem nächsten verbinden“, „Ganz weglassen“; eines Tages: „In ein anderes Kapitel …“, „Kapitel ab hier teilen“, „Ganz weglassen“ und je nachdem „Art ändern …“ oder „Sportart der Tour ändern …“ (fragt nach, benutzt `tours_set_activity`). Klick auf den Titel benennt um, `Esc` verwirft. „Prüfen …“ führt zu „Touren prüfen“ und von dort zurück. Bei `outdated` steht oben „Touren oder Fotos haben sich geändert“ mit „Neu zusammenstellen“. „Buch erstellen“ ohne Modell sagt vorher, dass die Texte dann schlicht bleiben.

Änderungen gehen einzeln nacheinander hinaus (Vorbild `calendar-edits.ts`). Stichworte speichert die Seite nach 600 ms Ruhe, beim Verlassen des Felds und vor „Buch erstellen“, Kontowechsel und Schließen. Eine Antwort ändert nie das Feld, in dem gerade getippt wird.

- [ ] **Step 1: Failing tests:** welche Menüpunkte wann da sind; Reihenfolge der Änderungen bei schnellen Klicks; Antwort während des Tippens; Fehler mitten in der Kette stellt den gespeicherten Stand her; Fokus und Rollstand nach jeder Änderung, auch wenn ein Kapitel seinen Platz wechselt oder verschwindet; Ziehen über den Rand rollt, `Esc` bricht ab, Loslassen am alten Platz ändert nichts.
- [ ] **Step 2:** FAIL sehen, umsetzen. Seitentests, Typecheck, Build. Commit `Change the list before the book is made`

### Task 7: Selbsttest, Doku, Prüfung, Halt

**Files:** Create `apps/base/src-tauri/src/review_selftest.rs`, `apps/base/ui/src/review-selftest.ts`; Modify `docs/{BASE,SERVER,ENTWICKELN}.md`.

- [ ] **Step 1:** `OUTDOOR_SELFTEST_REVIEW=1` mit erfundenen Touren, gezeichneten Fotos, gespieltem Modell und echten Maus- und Tastatureingaben: Formular, Liste, umbenennen, Stichworte, Tag ziehen, teilen, verbinden, weglassen, zurückholen, Tour löschen und neu zusammenstellen, erstellen, abbrechen, weitermachen, blättern, PDF, „Liste ändern …“, Neustart, löschen. Am Ende sind Touren und Fotoordner unverändert.
- [ ] **Step 2:** Doku: Abschnitt „Jahresrückblick“ in `BASE.md` (auch: was noch nicht geht, Umkreis um Zuhause, private Bilder), `reviews/` im Backup, Konto, Selbsttest. Datei-Übersicht in `ENTWICKELN.md`.
- [ ] **Step 3 (Steuernder):** Alle Prüfungen: Workspace, fmt, clippy auch mit der neuesten stabilen Rust-Version, Seitentests, tsc, alle 14 Selbsttests am Release-Build. Gesamtprüfung des Branches, eine Runde Nachbesserung.
- [ ] **Step 4 (Steuernder):** Probe an einer Wegwerfkopie im echten Fenster: Liste für drei Jahre, jede Art ein Buch. Ohne Änderung an der Liste zeigt jedes dieselben Kapitel wie die drei PDFs aus Etappe 2. Öffnen der Liste höchstens 8 s, jede Änderung höchstens 0,3 s.
- [ ] **Step 5: Halt.** Prüfliste für den Nutzer (vorher Backup). Danach fragen wegen GitHub.
