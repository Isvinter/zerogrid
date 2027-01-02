# Jahresrückblick, Etappe 4: Das Buch ändern – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ein fertiger Rückblick lässt sich ändern wie ein Kalender: Fotos, Ausschnitte, Farben, Seiten und Texte, mit „Rückgängig“ und „Kopieren“. In der Liste lassen sich einzelne Fotos eines Tages herausnehmen.

**Architecture:** Jede Änderung ist eine reine Rechnung in `core_book::review` über `Review`, den Vorschlag und `ReviewTold`; daraus rechnet der Kern Datum, Ort und Werte einer Seite neu, sobald andere Fotos darauf liegen. Schritte, neue Fotos und Kopien speichert `Reviews` mit dem Code, den `Calendars` schon hat; er wird dafür allgemein. Die Seite benutzt den Editor des Kalenders, aufgeteilt in einen gemeinsamen Teil und je einen kleinen für Kalender und Rückblick.

**Tech Stack:** Rust 2024, Tauri 2.12, TypeScript ohne Framework. Keine neue fremde Abhängigkeit.

**Spec:** `docs/superpowers/specs/2026-12-30-jahresrueckblick-design.md`, vor allem „Das Buch ändern“, „Texte“, „Was auf keinen Fall passieren darf“.

## Global Constraints

- Branch `feature/rueckblick-aendern` von main. Nicht pushen ohne Nachfrage. **Ein Halt am Ende: Der Nutzer prüft.**
- Kalender und Fotobuch behalten Format, Dateien, Verhalten und Prüfwerte. `book-cli rueckblick` und ein unverändertes Buch geben dieselben Bytes wie vorher.
- `REVIEW_VERSION` bleibt 1: Neue Felder haben eine Vorgabe. Bücher und Listen aus Etappe 3 lassen sich öffnen und ändern.
- **Eine Zahl im Buch ist nie falsch:** Datum, Ort und Werte einer Seite gehören immer zu den Fotos, die darauf liegen. Werte und Zeiten lassen sich nicht von Hand ändern.
- Kein Foto steht zweimal im Buch, auch nicht unter einer anderen Kennung. Die Fotos selbst werden nur gelesen.
- Was das Modell oder das Einordnen ausschließt, wird nicht angeboten; nur die Suche findet es. Alles hat einen Besitzer; ein Konto sieht und ändert nichts vom anderen.
- Fotos, Namen, Orte, Tage, Titel, Texte und Wünsche stehen nie in Log, Fehlertext oder `Debug`. Wo das Zuhause ist und welche Orte darum liegen, wird nie gespeichert. Dateien in `reviews/` darf nur der Nutzer lesen.
- Tests brauchen kein Ollama, kein Netz, keine echten Daten. **Vor jedem Lauf mit echten Modellen den Nutzer fragen und warten.** Keine Orte, Tage oder Zahlen des Nutzers im Repo, in Berichten oder Commit-Texten. Beispielnamen: Emma, Oma, Opa, Paul.
- Code und Kommentare englisch, Oberfläche und Doku deutsch, in der Oberfläche kein „du“. Alles geht auch mit der Tastatur. Dateien möglichst unter 400 Zeilen.

## Entscheidungen, die die Spec offen lässt

- **Foto aus einem Tag nehmen:** In den aufgeklappten Bildern hat jedes oben rechts einen kleinen Knopf „Nicht ins Buch“, in der großen Ansicht steht er unten; mit der Tastatur `Entf`. Das Bild bleibt blass an seinem Platz, derselbe Knopf nimmt es wieder auf. Die Zeile sagt „11 von 12 Fotos“. Auch der Text erfährt nichts von ihm.
- **Seite entfernen** gibt es nur bei Fotoseiten. Kapitel nimmt man in der Liste heraus. Wer das letzte Foto einer Seite weglässt, behält die leere Seite; sie steht mit einem Hinweis da und kommt nicht ins PDF.
- **„Fotoseite einfügen“** nimmt die zwei besten freien Fotos der Vorauswahl dieses Kapitels; gibt es keine, ein leeres Feld.
- **Ausblenden** lassen sich „Das Jahr in Zahlen“, „Das Jahr auf der Karte“ und die Schlussseite, auf der Seite selbst. Zurück holt man sie neben dem Deckblatt, dort stehen drei Haken.
- **Farbe** gilt für das Deckblatt oder für ein ganzes Kapitel. Wechselt das große Foto, wählt Base sie neu, außer der Nutzer hat sie gewählt.
- **Texte:** Titel und Zeile des Deckblatts, Titel und Text eines Kapitels, Ort einer Fotoseite. Ein leerer Titel holt den Vorschlag zurück; Text und Ort dürfen leer sein, „Wie vorgeschlagen“ holt sie zurück.
- **„Wie vorgeschlagen“** an einer Seite meint Fotos, Ausschnitte, Aufteilung und, am Kapitelanfang und auf dem Deckblatt, die Farbe. Texte haben ihr eigenes „Wie vorgeschlagen“ am Feld.
- **Ein Foto von einem anderen Tag** bringt sein eigenes Datum in die Leiste, aber keine Werte.
- **„Kopieren …“** gibt es am fertigen Buch. Es nimmt Buch, Liste und Vorschlag mit, nicht die Schritte für „Rückgängig“.

## Review Focus

- **Fotos wandern zwischen Seiten, Kapiteln und Tagen:** Datum, Ort und Werte stimmen danach auf allen betroffenen Seiten, und keine Tour zählt auf zwei Seiten (Aufgaben 2, 3).
- **Lange Folgen von Änderungen mit „Rückgängig“,** auch nach Einfügen, Entfernen, Ausblenden, Neustart oder Absturz dazwischen: Jeder Schritt führt genau zum Stand davor (Aufgaben 2, 3).
- **Ein Wunsch beim Neuschreiben,** der einen Ort nahe dem Zuhause nennt, den Regeln widerspricht oder nur eine Anweisung ist: Kein erfundener Satz wird vorgeschlagen, und gespeichert wird erst nach „Übernehmen“ (Aufgabe 4).
- **Ordner abgezogen, Foto oder Tour gelöscht, nachdem das Buch fertig war:** Ansehen, Ändern und Drucken gehen weiter, und die Auswahl sagt, was fehlt (Aufgabe 5).
- **Schnelle Klicks und Tippen, dann Blättern, Kontowechsel oder Schließen:** Jede Änderung trifft die Seite, auf der geklickt wurde, und nichts Getipptes geht verloren (Aufgaben 6, 7).

Aufgaben 1, 2 und 6 hängen nicht voneinander ab und können in eigenen Worktrees zugleich entstehen; 3 und 4 brauchen 2, danach kommen 5, 7 und 8.

---

### Task 1: Einzelne Fotos aus einem Tag nehmen

**Files:** Modify `crates/core-book/src/review/{outline,edit,taken,renewed,input}.rs`, `apps/base/src-tauri/src/reviews/{forms/list,forms/photos,list}.rs`, `apps/base/ui/src/{review-pictures,review-photo,review-day-photos,review-list-row,review-list-logic,api}.ts`, `i18n/de.ts`, `style.css`, jeweils Tests.

**Interfaces – Produces:**
```rust
pub struct Outline { /* … */ /** photos that are not to be in the book, wherever their day is */ #[serde(default)] pub without: BTreeSet<Uuid> }
pub enum OutlineEdit { /* … */ Photo { at: At, photo: Uuid, on: bool } }   // NotHere if the day does not have it
```
`day_photos` antwortet je Foto zusätzlich mit `taken: bool`, `ListForm` je Tag mit `photos` und `photos_without`; `photos_key` bleibt dabei gleich, damit nichts neu lädt.

- `taken` nimmt diese Fotos heraus wie die eines weggelassenen Tages: nicht auf Seiten, nicht in den Fakten, aber ihr Ort zählt weiter für das Zuhause. Der Tag, seine Art und seine Tour bleiben.
- `renewed` behält sie, solange es das Foto gibt oder es nur gerade nicht da ist. „Liste ändern …“ nimmt sie mit.
- Zuerst, als eigener Commit: In `with_recordings_away` zählen die Anfänge von Touren ohne Werte doppelt für das Zuhause, einmal als Tour und einmal in `around`. Sie kommen aus `around` heraus; der Test-Helfer `lose_values` bildet den echten Fall nach.

- [ ] **Step 1: Failing tests:** zweiter Ort mit vielen Anfängen und Touren ohne Werte: dasselbe Zuhause wie mit Werten. Commit `Count the begin of a tour without values once`
- [ ] **Step 2: Failing tests:** herausnehmen und wieder aufnehmen ergibt den Anfang; das Foto fehlt auf allen Seiten, auf Deckblatt und Zahlenseite und in den Fakten; verschieben, verbinden, teilen, weglassen, zurückholen und neu zusammenstellen behalten es; alle Fotos eines Tages heraus: kein Fehler, der Tag bleibt; alte Liste ohne das Feld. Seite: Knopf, `Entf`, große Ansicht, Zahl in der Zeile, kein Bild lädt neu, Fokus bleibt auf dem Bild.
- [ ] **Step 3:** FAIL sehen, umsetzen, PASS. Commit `Take single photos out of a day`

### Task 2: Ein Buch ändern, als Rechnung

**Files:** Create `crates/core-book/src/review/{change,told}.rs`, `review/change/{pages,back,tests}.rs`; Modify `review/{book,leaf,render,colours}.rs`, `review/make/{filled,placed,told}.rs`, `review.rs`, `calendar/edit/sheets.rs` (nur, was beide nutzen).

**Interfaces – Produces:**
```rust
pub struct Review { /* … */ #[serde(default)] pub hidden: BTreeSet<ReviewPage> }          // Numbers, Map, Closing
pub struct CoverPage { /* … */ #[serde(default)] pub picked: bool }
pub struct ReviewChapter { /* … */ #[serde(default)] pub own_title: Option<String>, #[serde(default)] pub own_text: Option<String>, #[serde(default)] pub picked: bool }
pub struct PhotoPage { /* … */ #[serde(default)] pub cut_picked: bool, #[serde(default)] pub own_place: Option<String>, #[serde(default)] pub made_as: MadeAs }
/// Which page of the proposal it is. `Unknown`: in a book of stage 3, which nobody changed yet: the one at its own place.
pub enum MadeAs { #[default] Unknown, Page(usize), Added }

/// What strips and texts are told from, so that they stay right whatever photo comes onto a page.
/// One for each chapter of the review. Never holds where home is.
pub struct ReviewTold { pub version: u32, pub chapters: Vec<ChapterTold> }
pub struct ChapterTold { pub days: Vec<DayTold>, pub recorded: Vec<RecordedTold>, pub facts: String, pub plain: String }
pub struct DayTold { pub date: Date, pub photos: Vec<PhotoTold>, pub places: Vec<Place> }
pub struct PhotoTold { pub id: Uuid, pub strip: Option<String>, pub has_place: bool }
/// A tour or flight with its first and last day and the amounts `day_values` sums up.
pub struct RecordedTold { /* … */ }
pub fn told_of(review: &Review, outline: &Outline, input: &ReviewInput, named: &Named) -> ReviewTold;

pub enum ReviewEdit {
    Title(String), Below(String),
    /// `None`: as made.
    ChapterTitle { chapter: usize, title: Option<String> }, ChapterText { chapter: usize, text: Option<String> },
    Place { chapter: usize, page: usize, place: Option<String> },
    Photo { page: ReviewPage, field: usize, with: Uuid, seen: Option<Uuid> },
    LeaveOut { chapter: usize, page: usize, field: usize, seen: Option<Uuid> },
    Crop { photo: Uuid, crop: Option<Crop> },
    Count { chapter: usize, page: usize, count: usize }, NextCut { chapter: usize, page: usize },
    /// Of the cover, or of the chapter the page is in.
    NextColour { page: ReviewPage },
    RemovePage { chapter: usize, page: usize }, /** `None`: as its first */ InsertPage { chapter: usize, after: Option<usize> },
    Hide { page: ReviewPage, hidden: bool }, AsProposed { page: ReviewPage },
}
pub enum ReviewEditError { NotHere, Changed, NoOther, Crop, NoProposal }
pub fn apply_review(review: &mut Review, proposed: &Review, told: &ReviewTold, edit: ReviewEdit) -> Result<(), ReviewEditError>;
impl Review {
    /// All to look at, also photo pages without a photo; not the hidden ones.
    pub fn pages(&self) -> Vec<ReviewPage>;
    /// Those of a PDF: without empty photo pages.
    pub fn printed(&self) -> Vec<ReviewPage>;
    pub fn place_of(&self, photo: Uuid) -> Option<(ReviewPage, usize)>;
}
pub fn page_actions(review: &Review, proposed: Option<&Review>, page: ReviewPage) -> PageActions;   // other_cut, other_colour, as_proposed
```
Regeln:
- Fotos tauschen, weglassen, Zahl, Zuschnitt, Farbe und „wie vorgeschlagen“ verhalten sich wie `apply_calendar`, mit demselben Code, wo er nicht von Monaten handelt. Die Vorauswahl eines Kapitels sind die Fotos, deren `CalendarPhoto::months` seinen Platz in `Review::chapters` nennt (ab 0, nicht `number`).
- `filled` und `apply_review` rechnen die Leisten mit **einer** Funktion aus `ChapterTold`. Ändern sich die Fotos irgendeiner Seite, rechnet sie das ganze Kapitel neu; jede Aufzeichnung steht weiter auf höchstens einer Seite. `own_place` geht vor und bleibt, bis es zurückgenommen wird.
- Ein Foto auf einer ausgeblendeten Seite gilt als frei. Kommt es woandershin, tauschen die beiden still.
- Deckblatt, Zahlenseite und Kapitelanfang ohne Foto behalten den Satz, den sie heute ohne Foto haben.
- Titel und Zeile höchstens 80 Zeichen, Ort 80, Text 600; der Aufrufer prüft. `blank_pages`, Seitenzahl, `coarse` und Druck rechnen mit `printed`.

- [ ] **Step 1: Failing tests:** für jedes Buch der vorhandenen Tests geben `told_of` und die gemeinsame Funktion genau die Leisten, die es schon hatte, und dieselben Bytes im PDF; jede Änderung und jeder Fehler; Foto vom Nachbartag, aus einem anderen Kapitel, aus der Suche, auf eine ausgeblendete Seite; mehrtägige Tour; Familienbuch ohne Werte; Monat ohne Anfang, auch wenn seine erste Seite geht; 2.000 zufällige Folgen: kein Foto zweimal, keine Aufzeichnung auf zwei Seiten, jede Leiste nennt die Tage ihrer Fotos, „wie vorgeschlagen“ auf allen Seiten ergibt den Vorschlag, soweit keine Seite entfernt oder eingefügt ist; Buch aus Etappe 3.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Change a finished review`

### Task 3: Speichern, Rückgängig, Kopieren

**Files:** Create `crates/core-book/src/steps.rs`, `review/store/changed.rs` mit Tests; Modify `calendar/store/{steps,added,copied}.rs`, `review/store.rs`, `review/store/{copied,kept}.rs`, `review/make.rs`.

**Interfaces – Consumes:** Task 2. **Produces:**
```rust
impl Reviews {
    /// As `Calendars::edit`, `undo`, `can_undo`, `new_photo`. `told`: for a book that has none yet.
    pub fn edit(&self, id: Uuid, edit: ReviewEdit, new: Option<NewPhoto>, told: Option<ReviewTold>) -> Result<Review, StoreError>;
    pub fn undo(&self, id: Uuid) -> Result<Option<Review>, StoreError>;    pub fn can_undo(&self, id: Uuid, now: &Review) -> bool;
    pub fn new_photo(&self, id: Uuid, found: &FoundPhoto) -> Result<NewPhoto, StoreError>;
    /// `None` in a book of stage 3.
    pub fn told(&self, id: Uuid) -> Result<Option<ReviewTold>, StoreError>;
    /// Book, proposal, list, what is told and the reliefs, but no steps.
    pub fn copy(&self, id: Uuid, title: String, has_room: &dyn Fn(u64) -> bool) -> Result<Uuid, StoreError>;
}
```
`produce_review` gibt `ReviewTold` mit zurück, `finish_with` schreibt es als `told.json` vor dem Buch. Schritte heißen wie beim Kalender `step-<n>.json`, höchstens 50. `steps.rs` hält die Regeln für beide: Was nach einem Absturz gilt, welche Fotokopien bleiben. Reliefs bleiben immer.

- [ ] **Step 1:** Kalender auf `steps.rs` umstellen; alle seine Tests unverändert grün. Commit `Share the steps of a calendar`
- [ ] **Step 2: Failing tests** wie `calendar/store/tests`: Absturz an jeder Stelle von `edit`, `undo` und `copy`; 51 Änderungen; dieselbe Aufnahme unter anderer Kennung; Kopie ist unabhängig, wenn das Original gelöscht wird; Platte voll; beschädigter Schritt, Vorschlag oder `told.json`; `draft_of` nach Änderungen nimmt die Liste, nicht das geänderte Buch.
- [ ] **Step 3:** FAIL sehen, umsetzen, PASS. Commit `Store the changes of a review`

### Task 4: Einen Kapiteltext neu schreiben

**Files:** Create `crates/core-book/src/review/again.rs` mit Tests; Modify `review/{story,orders}.rs`, `write/again.rs` (`Wish` teilen), `tools/book-cli` (Unterbefehl `rueckblick-text` für die Probe).

**Interfaces – Consumes:** `ChapterTold`. **Produces:**
```rust
pub struct Rewriting<'a> { pub told: &'a ChapterTold, pub title: &'a str, /** printed now */ pub now: &'a str, pub wish: Option<&'a str>, pub near_home: &'a [String] }
/// Another text, checked like the first. `None`: nothing passes, or there is nothing to tell. Stores nothing.
pub fn rewrite_chapter(of: &Rewriting, writers: &ReviewWriters, stop: &AtomicBool) -> Result<Option<String>, Halt>;
```
Auftrag, feste Regeln und Prüfung wie beim ersten Mal, höchstens drei Durchgänge. Was der Wunsch sagt, gilt als wahr und darf im Text stehen, auch ein Ort; der Wunsch selbst ist kein Text. Ohne Wunsch verlangt der Auftrag einen anderen Anfang als `now`. Ohne Prüfmodell gibt es keinen Vorschlag.

- [ ] **Step 1: Failing tests** mit gespieltem Modell: Wunsch mit neuer Zahl und neuem Namen; erfundener Satz fällt weg; Ort nahe dem Zuhause in Notiz und in Wunsch; Wunsch wiederholt; gleicher Text wie vorher; Modell weg; Abbruch vor jeder Anfrage; `Debug` ohne Text und Wunsch.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Commit `Write the text of a chapter again`
- [ ] **Step 3 (Steuernder):** Nach Rückfrage beim Nutzer Probe mit echten Modellen an einer Wegwerfkopie: zwölf Kapitel, je ohne und mit Wunsch. Jeder Satz wird gegen die Fakten gelesen.

### Task 5: Befehle in Base

**Files:** Create `apps/base/src-tauri/src/reviews/{change,candidates,rewrite}.rs` mit Tests; Modify `reviews/{commands,forms,pages,gathered}.rs`, `calendars/edit.rs` und `books.rs` (nur Gemeinsames), `main.rs`, `error.rs`, `page_pictures.rs`.

**Interfaces – Consumes:** Tasks 2, 3, 4. **Produces:**
```text
review_open(id)               dazu undo und je Seite fields, texts, strip, actions, hints; ausgeblendete Seiten
review_change(id, edit)       review_not_here, review_changed, review_no_other, review_crop, review_no_proposal, review_too_long mit most, review_photo, review_photo_gone
review_undo(id)
review_copy(id, title)        gibt das neue Buch zurück; review_no_space
review_candidates(id, page)   kept (Vorauswahl), chapter (die übrigen Fotos der Tage des Kapitels), away, unread
review_rewrite(id, chapter, wish), review_rewrite_stop
review://<id>/photo/<photo>?thumb
```
- `review_candidates`: Deckblatt und Zahlenseite bieten alle Fotos des Buchs. Aus der Liste genommene, ungeeignete und abgelehnte fehlen; ist das nicht zu erfahren, wird wie beim Kalender nichts angeboten und der Grund genannt.
- Hat ein Buch noch kein `told.json`, sammelt Base bei der ersten Änderung einmal (Sekunden) und legt es an. Seiten ändern ihre Leiste erst, wenn sich ihre Fotos ändern.
- Zum Neuschreiben kommen die Fakten aus `told.json`; nur die Namen nahe dem Zuhause rechnet Base dafür frisch. Es schreibt immer nur einer: Buch und Rückblick teilen sich den Platz, und solange etwas entsteht, geht es nicht.

- [ ] **Step 1: Failing tests** (Vorbild `calendars/tests/edited`): ändern, rückgängig, kopieren, Neustart dazwischen; fremdes Konto bei jedem Befehl und bei `review://`; Kontowechsel während `new_photo`, `candidates` und `rewrite`; Ordner abgezogen; Foto gelöscht; Buch aus Etappe 3, auch wenn eine seiner Touren fehlt; Entwurf und laufendes Buch lehnen Änderungen ab; PDF nach Änderungen; nichts Privates im Log.
- [ ] **Step 2:** FAIL sehen, umsetzen, PASS. Öffnen und jede Änderung höchstens 0,3 s bei 60 Seiten. Commit `Change reviews in Base`

### Task 6: Den Editor des Kalenders teilen

**Files:** Create `apps/base/ui/src/{page-edit,page-edits,page-photos,page-edit-logic}.ts`; Modify `calendar-{edit,edits,edit-logic,photo,spots,buttons,titles}.ts`, Tests.

Verhalten und Aussehen des Kalenders bleiben. Gemeinsam werden: Auswählen auf der Seite, Ausschnitt schieben, Wahl der Fotos mit Listen und Suche, Textfelder, „Rückgängig“ samt `Strg+Z`, die Reihe der Änderungen auf dem Weg. Was eine Stelle heißt, welche Änderung ein Knopf ist und welche Listen es gibt, reicht jede Art hinein.

- [ ] **Step 1:** Umbauen; alle Seitentests des Kalenders laufen mit denselben Erwartungen. Commit `Share the editor of a calendar`
- [ ] **Step 2:** Selbsttests `calendar` und `book` am Release-Build je dreimal grün.

### Task 7: Das Buch in der Oberfläche ändern

**Files:** Create `apps/base/ui/src/{review-edit,review-edit-logic,review-texts,review-parts}.ts`, `tests/review-edit-logic.test.mjs`; Modify `review-{view,pages,logic}.ts`, `calendar-copy.ts` und `book-edit-text.ts` (nur Gemeinsames), `index.html`, `api.ts`, `i18n/de.ts`, `style.css`.

```text
Kapitel 3, Fotoseite 2                     Kapitel 3, Anfang
Fotos  [1] [2] (3) [4]                     Titel  [ Mit dem Rad ans Meer      ]
[ Andere Aufteilung ] [ Andere Farbe ]     Text   [ Vier Tage am Wasser …     ]
Ort    [ Am Hafen                 ]               [ Neu schreiben lassen … ]
[ Fotoseite einfügen ] [ Seite entfernen ] [ Foto tauschen … ] [ Andere Farbe ]
[ Wie vorgeschlagen ]  [ Rückgängig ]      [ Wie vorgeschlagen ]  [ Rückgängig ]
```
Ist ein Foto gewählt, stehen dort wie beim Kalender „Anderes Foto …“, „Ausschnitt verschieben“ und „Weglassen“; die Listen heißen „Vorauswahl“, „Aus diesem Kapitel“ und „Suchen“ mit Zeitraum. „Neu schreiben lassen …“ fragt nach einem Wunsch, zeigt den Vorschlag neben dem Text und speichert erst mit „Übernehmen“; „Abbrechen“ hält das Modell an. Neben dem Deckblatt stehen Titel, Zeile und „Seiten im Buch“ mit drei Haken. „⋯“ bekommt „Kopieren …“. Hinweise zu einer Seite: leeres Feld, leere Seite, Text oder Titel zu lang für die Seite, zu grobe Fotos.

- [ ] **Step 1: Failing tests:** welche Knöpfe auf welcher Seite; Folgen des Entfernens und Einfügens für die Seite im Blick; die Wahl folgt ihrem Foto auch auf eine andere Seite; was „Rückgängig“ gerade zurücknahm und wohin es führt; Tippen in Titel, Text und Ort, dann Blättern, Klick auf ein Foto, PDF, Schließen; später Vorschlag nach Blättern oder Kontowechsel; Ein- und Mehrzahl.
- [ ] **Step 2:** FAIL sehen, umsetzen. Seitentests, Typecheck, Build. Commit `Change a finished review in Base`

### Task 8: Selbsttest, Doku, Prüfung, Halt

**Files:** Create `apps/base/ui/src/review-selftest-change.ts`; Modify `review-selftest.ts`, `docs/{BASE,ENTWICKELN}.md`.

- [ ] **Step 1:** Selbsttest `review` um das Ändern erweitern, mit echten Maus- und Tastatureingaben und gespieltem Modell: Foto aus der Liste nehmen; im Buch tauschen, Ausschnitt schieben, weglassen, Zahl, Aufteilung, Farbe, Seite einfügen und entfernen, ausblenden und zurückholen, Texte, neu schreiben, alles rückgängig, Neustart, kopieren, PDF. Am Ende sind Fotos, Touren und das Original der Kopie unverändert.
- [ ] **Step 2:** Doku: „Das fertige Buch ändern“ und „Kopieren“ im Abschnitt „Jahresrückblick“ von `BASE.md`, „Was noch nicht geht“ kürzen; Datei-Übersicht in `ENTWICKELN.md`.
- [ ] **Step 3 (Steuernder):** Alle Prüfungen: Workspace, fmt, clippy auch mit der neuesten stabilen Rust-Version, Seitentests, tsc, alle 14 Selbsttests am Release-Build. Gesamtprüfung des Branches, eine Runde Nachbesserung.
- [ ] **Step 4 (Steuernder):** Probe an einer Wegwerfkopie im echten Fenster: ein Buch aus Etappe 3 und ein neues, je 30 Änderungen quer durch alle Arten. Danach jede Leiste gegen die Tage ihrer Fotos prüfen, alles zurücknehmen und das PDF mit dem vom Anfang vergleichen.
- [ ] **Step 5: Halt.** Prüfliste für den Nutzer (vorher Backup). Danach fragen wegen GitHub.
