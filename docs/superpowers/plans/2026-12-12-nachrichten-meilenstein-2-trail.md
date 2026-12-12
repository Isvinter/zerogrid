# Nachrichten, Meilenstein 2: Text in Trail – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Trail zeigt die Gespräche des Kontos, schreibt und empfängt Textnachrichten, zählt Ungelesenes am Einstieg und meldet bei offener App, wenn etwas ankommt – mit denselben Regeln und Wörtern wie Base.

**Architecture:** Der Kern kann seit Meilenstein 1 alles (Fassade `crates/core-app/src/messages.rs`, Abgleich, Wächter; der Wächter läuft in Trail schon nur im Vordergrund, über `sync_resume`/`sync_pause`). `core-ffi` reicht die Fassade als flache Records an Swift durch und meldet übernommene Nachrichten über einen neuen Rückruf. In Trail hält ein `MessagesController` den Stand; die Seiten zeigen nur, was der Kern liefert. Reine Swift-Teile sind ohne Apple-Bibliotheken testbar. Gebaut und angesehen wird Trail erst am Mac: der Meilenstein endet mit einer Übergabe.

**Tech Stack:** Rust (UniFFI-Proc-Makros in `crates/core-ffi`), Swift 5.9 / SwiftUI (iOS 16.4), XcodeGen (`apps/trail/project.yml`, Ordner werden ganz übernommen), XCTest.

**Spec:** `docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` (Abschnitte „In den Apps“, „Oberfläche“, „Was auf keinen Fall passieren darf“, „Beim Bauen von Meilenstein 1 ergänzt“). Vorbild für das Verhalten: Base (`apps/base/ui/src/messages-view.ts`, `messages-logic.ts`, Texte `messages.*` in `i18n/de.ts`). Vorbild für den Aufbau in Trail: die Packlisten (`crates/core-ffi/src/pack.rs`, `apps/trail/ZeroGridTrail/Pack/`, Plan `docs/superpowers/plans/2026-12-11-packlisten-meilenstein-4-trail.md`, Übergabe `2026-12-11-uebergabe-packlisten-trail-mac.md`).

## Global Constraints

- Branch `feature/messages-trail` (von `main`). Nach dem Meilenstein anhalten und dem Nutzer zeigen; nicht pushen ohne Nachfrage. Ein weiterer Halt liegt in Aufgabe 4 (Mockup, der Nutzer entscheidet über den Einstieg).
- Nicht Teil: Anhänge, Bilder, „+“ im Gespräch, „Senden an …“, Live-Standort, Weckruf, Benachrichtigung bei geschlossener App, Gruppen. Server, Base und Sky ändern sich nicht; `core-app`, `core-storage`, `core-sync` nur, wenn eine Aufgabe es ausdrücklich nennt.
- Trail enthält keine Fachlogik: Reihenfolge, Zustand einer Nachricht, „ungelesen“ und die Regel für gültigen Text kommen aus dem Kern. Swift hält keine eigene Kopie, die es fortschreibt: nach jedem Schreibschritt wird neu gelesen.
- Texte fest auf Deutsch im Swift-Code, gesammelt in `MessageTexts`; Code und Kommentare Englisch. Dieselben Wörter wie in Base (`messages.*`): „Nachrichten“, „Neue Nachricht“, „An wen möchtest du schreiben?“, „Nachricht …“, „Senden“, „Du: “, „Unbekannt“, „Nicht gesendet“, „Empfänger nicht erreichbar“, „Erneut versuchen“, „Löschen“, „Wartet auf den Server“, „Bei mir löschen“, „Diese Nachricht bei dir löschen? Beim anderen bleibt sie.“, „Unterhaltung leeren“, „Alle Nachrichten dieser Unterhaltung bei dir löschen? Beim anderen bleiben sie.“, „Dieses Konto gibt es am Server nicht mehr.“, „Heute“, „Gestern“, „Noch keine Nachrichten. Wähle „Neue Nachricht“, um jemandem an deinem Server zu schreiben.“, „An deinem Server ist noch kein weiteres Konto.“, „Mit allen Konten an deinem Server hast du schon ein Gespräch.“, „Melde dich an einem Server an, um Nachrichten zu schreiben.“ Nie „Teilen“ oder „Chat“.
- FFI wie sonst: Kennungen als `String`, Fehler als `CoreError::Failed { code, message }` mit den Codes des Kerns (`message_text`, `no_such_contact`, `not_signed_in`). Jede exportierte Funktion sagt im Kommentar, dass sie nicht auf dem Hauptthread gerufen wird.
- Farben, Abstände, Bausteine aus `Design/Tokens.swift` und `Design/Components.swift`; keine neuen Farben. Jedes bedienbare Element hat eine `accessibilityIdentifier` (Schema `messages-…`, `message-…`).
- Je Konto: nach einem Kontowechsel zeigt keine Seite etwas vom alten Konto, Entwürfe sind weg, und eine späte Antwort für das alte Konto wird verworfen.
- Text wird nur als Text gezeigt (`Text(verbatim:)`), nie als Markdown oder Link ausgewertet.
- Lints: kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` grün.
- Unter Linux wird nichts für iOS gebaut. Was geprüft werden kann, wird geprüft und benannt; was nicht, steht in der Übergabe. Nie behaupten, eine Seite sei angesehen oder ein XCTest sei unter Xcode gelaufen.
- Der unversionierte Ordner `zerogrid-server` im Wurzelverzeichnis: nie hinzufügen, ändern oder löschen; Dateien beim `git add` einzeln nennen. Temporäre Worktrees brauchen ein eigenes `CARGO_TARGET_DIR`.
- Commit-Nachrichten Englisch, am Ende die `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Eine Nachricht kommt an, während das Gespräch zwar offen, die App aber im Hintergrund oder eine andere Seite davor ist → sie bleibt ungelesen; erst wenn das Gespräch wieder sichtbar ist, rückt der Lesestand vor (Aufgabe 3).
2. Kontowechsel bei offener Seite oder mit getipptem Entwurf; eine Antwort des Kerns kommt danach → Seiten zu, nichts vom alten Konto, kein Entwurf, kein Hinweis (Aufgabe 3).
3. Schnell zweimal „Senden“; Senden scheitert (`no_such_contact`, `message_text`) → genau eine Nachricht bzw. keine, und der getippte Text steht wieder im Feld (Aufgabe 3).
4. Hinweis „Anna: …“ nur für Fremdes und Neues: nicht beim ersten Lesen nach Start oder Kontowechsel, nicht für die eigene Nachricht vom anderen eigenen Gerät, nicht für das sichtbar offene Gespräch; Antippen eines Hinweises, dessen Gespräch inzwischen geleert wurde, öffnet das leere Gespräch ohne Fehler (Aufgabe 3).
5. Abgemeldet, Konto „getrennt“, kein weiteres Konto, Kontakt nicht mehr am Server → je ein erklärender Text, nichts lässt sich senden, keine leere Seite (Aufgabe 2, 3, 4).
6. 4000 Zeichen, Emoji, viele Zeilen, nur Leerzeichen; die Vorschau schneidet kein Emoji entzwei; `**fett**` und `https://…` erscheinen wörtlich (Aufgabe 1, 2, 4).
7. Neue Nachricht bei hochgescrolltem Gespräch → die Stelle bleibt; am Ende stehend oder bei eigener Nachricht → das Ende bleibt im Bild (Regel in Aufgabe 2, Ansehen in der Übergabe).

## File Structure

- `crates/core-ffi/src/messages.rs` (neu): Records, Exporte, Tests.
- `apps/trail/ZeroGridTrail/Messages/MessageTexts.swift`: Texte und reine Regeln der Anzeige.
- `apps/trail/ZeroGridTrail/Messages/MessagesController.swift`: Stand, Lesen, Schreiben, Lesestand, Hinweis, Konto.
- `apps/trail/ZeroGridTrail/Messages/MessageFakes.swift`: Ersatz des Kerns für UI-Tests (`-messageFakes`).
- `apps/trail/ZeroGridTrail/Messages/MessagesEntry.swift`: Einstieg mit Zähler, Hinweis, `MessagesPresenter`.
- `apps/trail/ZeroGridTrail/Messages/MessagesPages.swift`: Liste der Gespräche, Auswahl eines Kontakts.
- `apps/trail/ZeroGridTrail/Messages/ChatPage.swift`: das Gespräch mit Eingabefeld.
- Tests: `apps/trail/ZeroGridTrailTests/MessageTextsTests.swift`, `MessagesControllerTests.swift`; `apps/trail/ZeroGridTrailUITests/MessagesUITests.swift`.

---

### Task 1: Nachrichten über die FFI-Grenze

**Files:**
- Create: `crates/core-ffi/src/messages.rs`
- Modify: `crates/core-ffi/src/lib.rs` (`mod messages`, `pub use`, `CoreListener`, `impl AppListener for Listener`), `crates/core-ffi/src/sync.rs` (`UnsyncedInfo`), jede Rust-Implementierung von `CoreListener` in `crates/core-ffi` (`src/account.rs`, `src/search.rs`, `tests/*.rs`)

**Interfaces:**
- Consumes: `App::{contacts, chats, chat_messages, send_message, mark_chat_read, delete_message, clear_chat, retry_message, unread_messages}`, `core_sync::chat::text_ok`, `AppListener::on_sync_messages`, `Unsynced.messages`.
- Produces (Swift sieht camelCase):
  - `MessageContact { id: String, name: String, listed: bool }`
  - `ChatInfo { peer: String, name: String, last_text: String, last_at_ms: i64, last_from_me: bool, unread: u32 }`
  - `MessageInfo { id: String, from_me: bool, text: String, sent_at_ms: i64, state: String, reason: String }` – `state` ist `sent`, `pending` oder `failed`; `reason` nur bei `failed` gefüllt (z. B. `no_recipient`).
  - An `CoreApp` (alle `Result<_, CoreError>`): `message_contacts() -> Vec<MessageContact>`, `message_chats() -> Vec<ChatInfo>`, `message_list(peer: String) -> Vec<MessageInfo>`, `message_send(peer: String, text: String) -> String`, `message_mark_read(peer: String)`, `message_delete(id: String)`, `message_clear(peer: String)`, `message_retry(id: String)`, `message_unread() -> u32`. Eine ungültige Kennung endet wie bei den vorhandenen Helfern (`track_id`).
  - Freie Funktion `message_text_ok(text: String) -> bool` = `text_ok(text.trim())` (dieselbe Regel, die `send_message` anwendet).
  - `CoreListener::on_messages_changed()` (ohne Inhalt), gerufen aus `AppListener::on_sync_messages`, also auch bei nur geänderten Kontakten und bei einer abgelehnten Nachricht.
  - `UnsyncedInfo` bekommt `messages: u64`.

- [ ] **Step 1: Tests schreiben** (`#[cfg(test)] mod tests` in `src/messages.rs`, mit den Helfern aus `account::tests`: `Dir`, `server`, `invite`, `open`, `PASSWORD`; zwei Kerne `alex` und `kim` am selben Testserver, Runden wie in den Tests von `src/sync.rs` mit `quick` und `wait_until`):
  - `a_message_crosses_the_boundary`: nach der ersten Runde nennt `message_contacts` beider den anderen (`listed`); `alex` sendet „Hallo“ → `message_list` bei `alex`: ein Eintrag, `from_me`, `state == "pending"`, `reason` leer; nach den Runden bei `kim`: `from_me == false`, `state == "sent"`, `message_unread() == 1`, `message_chats()[0]` mit `name == Anzeigename von alex`, `unread == 1`, `last_from_me == false`; bei `alex` danach `sent`.
  - `reading_clears_the_count`: `kim` ruft `message_mark_read` → `message_unread() == 0`; ein zweiter Aufruf ändert nichts.
  - `deleting_and_clearing_are_mine`: `kim` löscht die Nachricht, `alex` leert → je nur beim Handelnden weg (`message_list` leer, `message_chats` ohne das Gespräch).
  - `a_refused_message_says_why_and_can_be_retried`: Testserver sperrt `kim`; `alex` sendet → `state == "failed"`, `reason == "no_recipient"`; entsperren, `message_retry` → kommt bei `kim` an.
  - `errors_keep_their_codes`: leerer Text und 4001 Zeichen → `message_text`; unbekannter `peer` → `no_such_contact`; ohne Konto `message_send` → `not_signed_in`, die Lese-Funktionen leer; `"x"` als Kennung → der Code des Helfers. Nichts gespeichert.
  - `the_text_rule_is_the_cores`: `message_text_ok` für `""`, `"  \n"`, `"  hi  "`, 4000 × „😀“, 4001 × „ä“ → false, false, true, true, false.
  - `the_listener_hears_of_messages`: ein Zähler-Listener; nach der Runde, die `kim` die Nachricht bringt, ≥ 1; nach einer Runde ohne Neues unverändert.
  - `a_message_arrives_in_the_foreground_without_a_round`: `watch_wait = 2 s`, `SyncTiming.regular` auf 10 min (wie `crates/core-app/tests/sync_watch.rs`), beide `sync_resume(true)`; `alex` sendet → `kim` hat sie in unter 6 s; nach `kim.sync_pause()` und einer weiteren Nachricht kommt bei `kim` innerhalb von 4 s nichts an, nach `sync_resume` schon.
  - `unsynced_counts_messages`: eine wartende Nachricht → `account_unsynced().messages == 1`.
- [ ] **Step 2:** `cargo test -p core-ffi messages` → schlägt fehl (Modul fehlt).
- [ ] **Step 3: Umsetzen.** Kein eigener Zustand, keine Logik außer dem Umsetzen der Typen.
- [ ] **Step 4:** `cargo test -p core-ffi` grün (dreimal, ein Test hängt an Zeiten); clippy, fmt; die Swift-Anbindung unter Linux erzeugen (`uniffi-bindgen` des Crates, Feature `bindgen`, Vorgehen der Packlisten-Übergabe) in einen Ordner außerhalb des Repos und den Pfad im Bericht nennen (Aufgaben 2–4 prüfen dagegen).
- [ ] **Step 5: Commit** „Expose messages to the mobile apps“.

### Task 2: Texte und Regeln der Anzeige in Swift (rein)

**Files:**
- Create: `apps/trail/ZeroGridTrail/Messages/MessageTexts.swift`
- Test: `apps/trail/ZeroGridTrailTests/MessageTextsTests.swift`

**Interfaces:**
- Consumes: `MessageContact`, `ChatInfo`, `MessageInfo` aus Aufgabe 1.
- Produces: `enum MessageTexts` mit den Texten der Global Constraints als `static let` und
  - `dayLabel(_ ms: Int64, now: Date, calendar: Calendar) -> String` → „Heute“, „Gestern“, sonst Datum wie `Plan/Format.swift` bzw. `StatsTexts` es schreibt.
  - `time(_ ms: Int64, calendar: Calendar) -> String` → „14:02“.
  - `struct MessageDay: Equatable { let label: String; let messages: [MessageInfo] }`; `days(_ messages: [MessageInfo], now: Date, calendar: Calendar) -> [MessageDay]` (Reihenfolge der Eingabe bleibt; ein neuer Tag beginnt, wo sich `dayLabel` ändert).
  - `preview(_ chat: ChatInfo) -> String` → erste Zeile von `lastText`, höchstens 60 Zeichen (`Character`, also ganze Emoji) plus „…“, davor „Du: “ bei `lastFromMe`.
  - `listTime(_ ms: Int64, now: Date, calendar: Calendar) -> String` → heute die Uhrzeit, sonst `dayLabel`.
  - `badge(_ unread: UInt32) -> String` → `""`, „1“ … „99“, „99+“.
  - `name(_ name: String) -> String` → „Unbekannt“ bei leerem Namen.
  - `pickable(contacts: [MessageContact], chats: [ChatInfo]) -> [MessageContact]` → gelistete ohne bestehendes Gespräch, in der Reihenfolge des Kerns.
  - `canWrite(peer: String, contacts: [MessageContact]) -> Bool` → der Kontakt ist gelistet.
  - `failed(_ reason: String) -> String` → „Nicht gesendet“, bei `no_recipient` „Nicht gesendet – Empfänger nicht erreichbar“.
  - `follows(atEnd: Bool, lastFromMe: Bool) -> Bool` → `atEnd || lastFromMe` (ob die Ansicht nach neuem Inhalt ans Ende rollt).
  - `hint(_ chat: ChatInfo) -> String` → „Anna: Bin am Parkplatz“ (Name, dann die Vorschau ohne „Du: “).
  - `error(_ error: Error) -> String`: `message_text` → „Die Nachricht ist leer oder länger als 4000 Zeichen.“, `no_such_contact` → der Text von „Dieses Konto gibt es am Server nicht mehr.“, `not_signed_in` → der Text für abgemeldet, sonst `describe(error)`.

- [ ] **Step 1: Tests schreiben:** `dayLabel` über Mitternacht und Jahreswechsel (fester Kalender, Zeitzone Europe/Berlin); `days` mit drei Tagen; `preview` mit mehrzeiligem Text, genau 60 und 61 Zeichen, 61. Zeichen ein Familien-Emoji (kein halbes Zeichen); `badge` 0, 1, 99, 100; `pickable` lässt Nicht-Gelistete und bestehende Gespräche aus; `canWrite` für gelistet, nicht gelistet, unbekannt; `failed` mit und ohne `no_recipient`; `follows` in allen vier Fällen; `hint`; `error` für die drei Codes.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen unter Linux:** Datei und Tests in einer Wegwerf-Umgebung außerhalb des Repos mit `~/.local/share/swiftly/bin/swift` und XCTest gegen die erzeugte Anbindung übersetzen und laufen lassen (Vorgehen der Packlisten-Übergabe). Weicht Linux' Datumsformat von Apples ab, steht das im Bericht, nicht ein angepasster Test.
- [ ] **Step 4: Commit** „Texts and display rules of the messages in Trail“.

### Task 3: MessagesController

**Files:**
- Create: `apps/trail/ZeroGridTrail/Messages/MessagesController.swift`, `apps/trail/ZeroGridTrail/Messages/MessageFakes.swift`
- Test: `apps/trail/ZeroGridTrailTests/MessagesControllerTests.swift`

**Interfaces:**
- Consumes: Aufgabe 1 über Closures (Muster `PackCalls` in `Pack/PackController.swift`), `MessageTexts`.
- Produces:
  - `struct MessageCalls { var signedIn: () -> Bool; var contacts: () throws -> [MessageContact]; var chats: () throws -> [ChatInfo]; var list: (String) throws -> [MessageInfo]; var send: (String, String) throws -> String; var markRead: (String) throws -> Void; var delete: (String) throws -> Void; var clear: (String) throws -> Void; var retry: (String) throws -> Void; var unread: () throws -> UInt32; var textOk: (String) -> Bool }` mit `init(core: CoreApp)` (`signedIn`: `accountStatus().state == "signed_in"`) und `static func fake() -> MessageCalls` in `MessageFakes.swift`: ein Speicher im Arbeitsspeicher mit den Kontakten `kim` und `sam`, einem Gespräch mit `kim` (drei Nachrichten über zwei Tage, die letzte fremd und ungelesen, dazu eine eigene `failed` mit `no_recipient`); `send` legt `pending` an, das nächste Lesen macht daraus `sent`; `retry` macht aus `failed` `pending`.
  - `@MainActor final class MessagesController: ObservableObject`, `init(calls: MessageCalls)`, `convenience init(core: CoreApp)`:
    - `@Published private(set)`: `signedIn: Bool`, `contacts: [MessageContact]`, `chats: [ChatInfo]`, `unread: UInt32`, `openPeer: String?`, `messages: [MessageInfo]`, `hint: MessageHint?` (`struct MessageHint: Equatable { let peer: String; let text: String }`), `message: String?` (Fehler der Seite vorn), `closed: Bool` (das Konto wechselte: die Seiten schließen sich).
    - `func draft(for peer: String) -> String`, `func setDraft(_ text: String, for peer: String)` – je Gespräch, solange die App läuft.
    - `func canSend(_ text: String) -> Bool` (`calls.textOk`), `var openName: String`, `var canWrite: Bool`.
    - Lesen: `refresh()` (Konto, Kontakte, Gespräche, Zähler, offenes Gespräch), `open(peer:)`, `closeChat()`.
    - Sichtbarkeit: `setPagesShown(_:)` (die Seiten liegen vorn), `setAppActive(_:)`. Das offene Gespräch gilt als gelesen, wenn beides gilt: dann ruft der Controller nach jedem Lesen des Gesprächs mit fremden Nachrichten `markRead` und liest den Zähler neu; sonst nie. Wird beides wieder wahr, holt er es nach.
    - Schreiben: `send()` – nimmt den Entwurf des offenen Gesprächs, leert ihn sofort, sendet, liest neu; bei einem Fehler steht der Text wieder im Entwurf (wenn inzwischen nichts Neues getippt wurde) und `message` nennt den Fehler. `delete(_ id: String)`, `clear()` (danach `closeChat()`), `retry(_ id: String)`. Schreibschritte laufen nacheinander auf einer eigenen seriellen Queue, nie auf dem Hauptthread.
    - Von außen: `messagesChanged()` (aus `on_messages_changed`), `settled()` (liest nur den Zustand der eigenen wartenden Nachrichten neu, wenn es welche gibt), `reset()` (Kontowechsel: alles leer, Entwürfe weg, `closed = true`, späte Antworten verworfen, dann neu lesen), `tappedHint() -> String?` (liefert den `peer`, löscht den Hinweis), `dismissHint()`, `clearMessage()`.
    - Hinweis: Nach jedem Lesen der Gespräche, das **nicht** das erste seit Start oder `reset()` ist, bekommt das Gespräch mit dem jüngsten `lastAtMs` einen Hinweis, dessen `unread` gegenüber dem vorigen Lesen gestiegen ist und das nicht das sichtbar offene ist; `text = MessageTexts.hint(chat)`. Er verschwindet nach 8 s (`static var hintSeconds`), beim Öffnen dieses Gesprächs und bei `reset()`.

- [ ] **Step 1: Tests schreiben** (Ersatz-Closures mit einem kleinen Speicher im Test, keine echte Anbindung; Warten auf die Queue wie in `PackControllerTests`):
  - `testReadsContactsChatsAndCount`, `testSignedOutShowsNothing`.
  - `testAnOpenVisibleChatIsMarkedRead`; `testAHiddenChatStaysUnread` (Seiten nicht vorn; App nicht aktiv – je eigener Fall) und `testReadingIsCaughtUpWhenVisibleAgain` (Review Focus 1).
  - `testSendClearsTheDraftAndReadsAgain`; `testADoubleSendSendsOnce` (zweiter Aufruf mit leerem Entwurf tut nichts); `testAFailedSendRestoresTheDraft` für `no_such_contact` und `message_text`; `testAFailedSendKeepsNewerTyping` (Review Focus 3).
  - `testDraftsAreKeptPerChat`.
  - `testDeleteAndRetryReadAgain`; `testClearClosesTheChat`.
  - `testAHintForNewForeignMessages`; `testNoHintOnTheFirstRead`; `testNoHintForTheVisibleChat`; `testNoHintForMyOwnMessageFromElsewhere` (`unread` steigt nicht); `testTheHintGoesAfterItsTime` (`hintSeconds = 0.05`); `testATappedHintOfAClearedChatOpensEmpty` (Review Focus 4).
  - `testResetDropsEverythingAndLateAnswers`: ein laufendes Lesen und ein laufendes Senden vor `reset()` ändern danach nichts; Entwürfe leer, `closed == true`, kein Hinweis (Review Focus 2).
  - `testSettledOnlyReadsWhileSomethingWaits`.
  - `testAContactThatLeftCannotBeWrittenTo` (`canWrite == false`, Gespräch lesbar).
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen unter Linux** wie in Aufgabe 2 (XCTest von Linux, Attrappe für `Combine`); dazu die Probe, dass jeder Test scheitert, wenn seine Regel ausgebaut wird (im Bericht nennen). `MessageFakes.swift` wird mit übersetzt und von einem Test einmal durchlaufen (senden → `pending` → `sent`).
- [ ] **Step 4: Commit** „Hold the messages of Trail in a controller“.

### Task 4: Einstieg, Seiten und Hinweis

**Files:**
- Create: `design/mockups/trail-messages.html`; `apps/trail/ZeroGridTrail/Messages/MessagesEntry.swift`, `MessagesPages.swift`, `ChatPage.swift`; `apps/trail/ZeroGridTrailUITests/MessagesUITests.swift`
- Modify: `apps/trail/ZeroGridTrail/Sheet/SheetModel.swift` (`MapChrome.messages`, `SheetLayout.chrome`), `Map/MapChrome.swift` (`MapSideColumn`), `Map/MapScreen.swift`, `Sheet/TrailSheet.swift`, `ZeroGridTrailApp.swift`, `AppStart.swift` (Option `-messageFakes`), `Core/CoreHost.swift` (`onMessagesChanged`, `messagesChanges`), `Sync/SyncController.swift` (`onMessagesChanged`; `SyncTexts.unsynced` nennt „1 Nachricht“/„n Nachrichten“), `apps/trail/ZeroGridTrailTests/SheetLayoutTests.swift`

**Interfaces:**
- Consumes: `MessagesController`, `MessageTexts`.
- Produces (Kennungen fest, die UI-Tests suchen sie):
  - **Einstieg** (Vorschlag A, siehe Step 1): runder Knopf mit Sprechblase (`bubble.left`) in `MapSideColumn` über Kamera und Standort, 48 pt wie die Kamera, Kennung `messages-open`; Zähler `MessageTexts.badge` als Punkt oben rechts (`messages-badge`). `MapChrome.messages` ist wahr, wo `locationButton` wahr ist (Stufen unten und halb, auch bei offener Suche und während einer Aufzeichnung).
  - **Hinweis** `MessageHintView` (`messages-hint`): eine Zeile im Aussehen von `Notice` mit dem Text des Hinweises; Antippen öffnet das Gespräch. Steht in `MapScreen` in der Spalte der Hinweise und, wenn das Blatt ganz oben ist, oben im `TrailSheet`.
  - **`MessagesPresenter`** (ViewModifier an `TrailSheet`, Muster `PackPresenter`): ein `.sheet(isPresented:)` mit `NavigationStack`; meldet dem Controller `setPagesShown`; schließt bei `closed`. `ZeroGridTrailApp` ruft `messages.setAppActive(scene == .active)`.
  - **Liste** (`MessagesList`, Titel „Nachrichten“, „Fertig“ `messages-done`): je Gespräch Name, Vorschau, Zeit, Zähler (`messages-chat-N`, `messages-chat-badge-N`); „Neue Nachricht“ in der Leiste (`messages-new`) öffnet die Auswahl (`messages-contact-N`, Überschrift „An wen möchtest du schreiben?“; leer: „… noch kein weiteres Konto.“ bzw. „Mit allen Konten …“); die Wahl öffnet das leere Gespräch. Leer: der Text „Noch keine Nachrichten. …“ (`messages-empty`). Abgemeldet: „Melde dich an einem Server an, …“ und „Zum Konto“ (`messages-to-account`, schließt die Seite und ruft `sheet.openSettings(.account)`). Ziehen zum Neuladen ruft `refresh()`.
  - **Gespräch** (`ChatPage`, Titel = Name): Nachrichten nach Tagen (`MessageTexts.days`), eigene rechts in der Akzentfläche, fremde links auf `tileBackground`, darunter klein die Uhrzeit; `pending` mit kleiner Uhr und dem Label „Wartet auf den Server“; `failed` mit `MessageTexts.failed` und den Knöpfen „Erneut versuchen“ (`message-retry-N`) und „Löschen“ (`message-remove-N`, ohne Rückfrage, wie Base bei nie Gesendetem). Jede Blase `message-N` mit `accessibilityValue` = Zustand. Langes Drücken: „Bei mir löschen“ mit Rückfrage. Menü „⋯“ (`messages-menu`) mit „Unterhaltung leeren“ (`messages-clear`, Rückfrage). Eingabe: `TextField(axis: .vertical)` mit 1 bis 5 Zeilen (`messages-input`, Platzhalter „Nachricht …“), die Eingabetaste macht einen Zeilenumbruch; „Senden“ (`messages-send`, mindestens 44 pt) ist gesperrt, solange `canSend` falsch ist. Kontakt nicht mehr gelistet: statt der Eingabe der Text „Dieses Konto gibt es am Server nicht mehr.“ (`messages-gone`). `message` des Controllers als Zeile oben (`messages-notice`). Rollen: beim Öffnen ans Ende; bei neuem Inhalt nach `MessageTexts.follows`; Ziehen an der Liste nimmt die Tastatur weg (`scrollDismissesKeyboard(.interactively)`).
  - Verdrahtung in `ZeroGridTrailApp`: Controller anlegen (`MessageCalls.fake()` bei `-messageFakes`, sonst der Kern), `sync.onMessagesChanged → messages.messagesChanged()`, in `sync.onSettled` `messages.settled()`, in `account.onChanged` `messages.reset()`; nach dem Start einmal `messages.refresh()`.

- [ ] **Step 1: Mockup und Halt.** `design/mockups/trail-messages.html` im Hochformat eines iPhones mit den Tokens aus `design/tokens.json`, hell und dunkel (dunkel reines Schwarz): (a) Karte mit Einstieg und Zähler nach **Vorschlag A** (Knopf rechts über der Karte) und daneben **Vorschlag B** (sechster Reiter „Nachr.“ in der Leiste – zeigt, ob sechs Wörter passen); (b) Hinweis „Anna: …“ über der Karte; (c) Liste der Gespräche; (d) Gespräch mit eigenen und fremden Nachrichten über zwei Tage, einer wartenden, einer nicht gesendeten, Tastatur angedeutet. Bilder erzeugen (headless Chromium wie für `design/mockups/messages.html`). **Anhalten und dem Nutzer zeigen**, mit der Empfehlung A (der Zähler ist bei kleinem und halbem Blatt immer zu sehen, die Leiste bleibt bei fünf Reitern). Wählt der Nutzer B: statt Knopf und `MapChrome.messages` ein `SheetTab.messages` mit `MessagesList` als Inhalt und dem Zähler am Reiter; Gespräch, Hinweis, Controller und Kennungen bleiben wie beschrieben. Änderungswünsche zuerst im Mockup.
- [ ] **Step 2: UI-Tests schreiben** (`MessagesUITests.swift`, Helfer wie `PackUITests`):
  - `testSignedOutLeadsToTheAccount` (ohne Fakes): `messages-open` → Text für abgemeldet → `messages-to-account` → die Kontoseite der Einstellungen.
  - `testAConversation` (`-messageFakes`): Zähler am Einstieg „1“; Liste zeigt `kim` mit Vorschau und Zähler; öffnen → Zähler weg; „Hallo“ tippen, senden → letzte Blase mit dem Text, Feld leer; leeres Feld sperrt „Senden“; die nicht gesendete Nachricht zeigt „Nicht gesendet – Empfänger nicht erreichbar“, „Erneut versuchen“ → Zustand nicht mehr `failed`; „Unterhaltung leeren“ → zurück in der Liste, `messages-empty`.
  - `testANewConversation` (`-messageFakes`): „Neue Nachricht“ zeigt nur `sam`; wählen, senden → die Liste zeigt zwei Gespräche, `sam` zuerst.
- [ ] **Step 3: Umsetzen**, dazu in `SheetLayoutTests` die Fälle für `MapChrome.messages` (unten, halb: wahr; ganz oben: falsch; Suche offen: wahr).
- [ ] **Step 4: Prüfen unter Linux:** `swiftc -parse` über alle Swift-Dateien von Trail; per Suche, dass jede Kennung der UI-Tests in der App vorkommt und jede oben genannte gesetzt ist; die nicht-SwiftUI-Teile (`SheetLayout`, `SyncTexts`, die neue Methode des `Listener` in `CoreHost`) herausgelöst gegen die Anbindung typgeprüft. Im Bericht trennen: typgeprüft, nur geparst.
- [ ] **Step 5: Commit** „Add messages to Trail“.

### Task 5: Doku, Übergabe an den Mac, Gesamtprüfung

**Files:**
- Create: `docs/superpowers/plans/2026-12-12-uebergabe-nachrichten-trail-mac.md`
- Modify: `README.md` (Abschnitt iOS: Nachrichten in Trail; Zeile `-messageFakes`), `PLAN.md` (Stand Nachrichten: Meilenstein 2), `docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` (Abschnitt „Beim Bauen von Meilenstein 2 ergänzt“: Einstieg wie entschieden, Eingabetaste = Zeilenumbruch, Hinweis 8 s, was sonst anders entschieden wurde)

- [ ] **Step 1: Übergabe schreiben**, Aufbau wie `2026-12-11-uebergabe-packlisten-trail-mac.md`:
  - Vorbereitung: erster Trail-Build seit Meilenstein 1 der Nachrichten – die Datenbank des iPhones geht auf **Schema 15** (kein Zurück auf einen älteren Build), Abgleich-Stufe 5 (die erste Runde holt einmal alles neu); `apps/trail/scripts/build-core.sh` zuerst (`onMessagesChanged()`, `UnsyncedInfo.messages`).
  - Was unter Linux geprüft wurde und was nicht, nach Dateien.
  - Schritte am Mac in der Reihenfolge: `build-core.sh`, `xcodegen generate`, `scripts/test.sh -only-testing:ZeroGridTrailTests/MessageTextsTests`, `…/MessagesControllerTests`, `…ZeroGridTrailUITests/MessagesUITests`, dann alles.
  - Worauf der erste Build am ehesten stößt (die nie typgeprüften SwiftUI-Dateien: `ScrollViewReader` mit `onChange`, `TextField(axis:)`, das Blatt über dem Blatt, `contextMenu` mit Rückfrage).
  - Zweites Gerät: Trail im iOS-Simulator mit dem Testkonto gegen den echten Server (über das VPN des Macs), auf dem iPhone das eigene Konto; Base daneben.
  - Prüfliste am Gerät zum Abhaken, Ergebnis in `2026-12-12-ergebnis-nachrichten-trail-mac.md`: Update und Schema; die Gespräche aus Base erscheinen nach der ersten Runde; Text iPhone → Base und Base → iPhone in etwa einer Sekunde bei offener App; Zähler am Einstieg und in der Liste; Lesestand wandert (in Trail gelesen → in Base Zähler weg, und umgekehrt); Hinweis über der Karte und bei ganz hochgezogenem Blatt, Antippen öffnet das Gespräch; kein Hinweis für das offene Gespräch; App im Hintergrund oder gesperrt bei offenem Gespräch → Nachricht bleibt ungelesen, bis man zurückkommt; ohne Netz schreiben (Flugmodus) → „Wartet auf den Server“, danach gesendet und beim anderen unten und ungelesen; Tastatur verdeckt das Feld nicht, lange Nachricht (viele Zeilen, Emoji), hochgescrollt bleibt die Stelle; „Bei mir löschen“ und „Unterhaltung leeren“ nur bei sich; Abmelden nennt wartende Nachrichten; Kontowechsel im Simulator zeigt nichts vom alten Konto; hell und dunkel; kleines iPhone, wenn zur Hand; während einer Aufzeichnung bleibt der Knopf für die Sprachnotiz erreichbar und der Einstieg stört ihn nicht.
  - **Die zwei aus Meilenstein 1 verschobenen Punkte:** (1) Base minimiert, das iPhone (oder der Simulator) schreibt → Systembenachrichtigung von Base mit Name und Vorschau; (2) gesperrtes Konto: am Server das Testkonto sperren (Befehlszeile wie in der Übergabe von Meilenstein 1), vom iPhone schreiben → „Nicht gesendet – Empfänger nicht erreichbar“; entsperren, „Erneut versuchen“ → kommt an; das gesperrte Gerät selbst zeigt in den Einstellungen „Dieses Konto ist gesperrt.“ und sendet nichts.
  - Was bei einem Fehler zurückzumelden ist. Keine echten Namen, Adressen oder Schlüssel; Beispielnamen `alex` und `kim`.
- [ ] **Step 2: README, PLAN.md und Spec** nachziehen.
- [ ] **Step 3: Gesamtprüfung**, Ergebnisse wie ausgegeben in den Bericht: `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `node --test apps/base/ui/tests/*.test.mjs`; Bases Selbsttest `OUTDOOR_SELFTEST_MESSAGES=1`; `swiftc -parse` über alle Swift-Dateien von Trail; die Linux-Läufe von `MessageTextsTests` und `MessagesControllerTests`.
- [ ] **Step 4: Commit** „Document the messages of Trail and hand them over to the Mac“. Danach anhalten und dem Nutzer zeigen.

## Festlegungen von Claude zum Gegenlesen

Über die Spec hinaus beim Planen entschieden:

1. Einstieg: Vorschlag ist ein Knopf mit Zähler rechts über der Karte (A), nicht ein sechster Reiter (B); du entscheidest am Mockup in Aufgabe 4.
2. Die Nachrichten öffnen sich als eigene Seite über dem Blatt (wie Statistik und Packliste), nicht im Blatt.
3. Am Telefon macht die Eingabetaste einen Zeilenumbruch; gesendet wird mit dem Knopf.
4. Der Hinweis „Anna: …“ steht 8 Sekunden, auch oben im ganz hochgezogenen Blatt; es gibt in diesem Meilenstein keinen Ton und keine Systembenachrichtigung in Trail (die kommt mit dem Weckruf).
5. Entwürfe bleiben je Gespräch, solange die App läuft; ein Kontowechsel verwirft sie.
6. „Löschen“ an einer nicht gesendeten Nachricht fragt nicht nach; „Bei mir löschen“ und „Unterhaltung leeren“ fragen nach (wie Base).
7. Für die UI-Tests gibt es den Startschalter `-messageFakes` mit einem Gespräch aus dem Arbeitsspeicher; die echten Wege prüfst du mit Simulator und iPhone von Hand.
8. Wie in Base zeigt ein Gespräch alle seine Nachrichten, ohne Nachladen in Seiten.
