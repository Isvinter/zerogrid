# Nachrichten, Meilenstein 4: Live-Standort – Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In Trail lässt sich der eigene Standort für 1 h, 4 h oder bis zum Ausschalten an gewählte Kontakte senden; sie sehen ihn in Trail und Base als benannten Punkt mit Alter auf der Karte.

**Architecture:** Der Server hält je Sendendem nur die letzte Position im Arbeitsspeicher (`/api/v1/live`). Im Kern entscheidet ein neues Modul `live` mit einem eigenen Thread alles: wann gemeldet wird, wann Schluss ist, wann nach fremden Positionen gefragt wird. Es bekommt die Positionen aus dem vorhandenen `handle_fix`. Trail hält nur die Ortung am Laufen und zeigt an, Base zeigt nur an. Beginn und Ende gehen als gewöhnliche Nachricht mit dem Anhang `live` ins Gespräch.

**Tech Stack:** Rust (axum, ureq, UniFFI), Tauri + TypeScript + MapLibre GL in Base, Swift 5.9 / SwiftUI (iOS 16.4) + MapLibre in Trail, XCTest.

**Spec:** `docs/superpowers/specs/2026-12-11-nachrichten-teilen-design.md` (Abschnitte „Live-Standort“, „Was auf keinen Fall passieren darf“, „Prüfen“, Festlegung 8). Vorbild für Aufbau und Linux-Prüfung von Swift: Plan und Übergabe von 3b (`2026-12-13-nachrichten-meilenstein-3b-anhaenge-trail.md`, `2026-12-13-uebergabe-nachrichten-anhaenge-trail-mac.md`).

## Global Constraints

- Branch `feature/live-location` (von `main`). Nicht pushen ohne Nachfrage. Zwei Halte: Mockup (Aufgabe 4) und Ende (Aufgabe 7).
- Nicht Teil: Weckruf, Verlauf oder Spur, Senden aus Base oder Sky, Gruppen. Sky ändert sich nicht.
- Feste Werte: Meldung frühestens alle 15 s, wenn man sich mindestens 15 m bewegt hat, sonst alle 60 s; Abfrage bei sichtbarer Karte alle 15 s; Verfall am Server bei Ablauf, beim Beenden, sonst 12 Stunden nach der letzten Meldung. Dauer 1 h, 4 h, „bis ich ausschalte“.
- Der Server schreibt Positionen nie auf die Platte und nie ins Protokoll; keine Fehlermeldung enthält einen Ort.
- Zwischen Gerät und Server reisen nur **Zeitspannen** (`age_ms`, `ends_in_s`), keine Uhrzeiten: eine falsch gehende Uhr verfälscht weder Alter noch Ende.
- Keine Schema-Änderung (App 16, Server 4), `SYNC_LEVEL` bleibt 6, `MESSAGE_FORMAT` bleibt 2. Ein Trail oder Base von 3b zeigt den Anhang als „Anhang“ einer neueren Version.
- Sperren im Kern wie in `sync/watch.rs`: kein Lock über eine Anfrage, keiner beim Ruf des Listeners, Schließen der App wartet nicht auf eine Anfrage.
- Trail und Base enthalten keine Fachlogik; Regeln stehen im Kern. Codes wie sonst als `CoreError::Failed { code, message }`; FFI-Funktionen nicht auf dem Hauptthread rufen.
- Oberfläche Deutsch: „Live-Standort“, „Live-Standort senden“, „Beenden“; nie „teilen“. Namen nur als reiner Text (`Text(verbatim:)`, `textContent`). Code und Kommentare Englisch. Vorhandene Farben und Bausteine; jedes bedienbare Element in Trail hat eine `accessibilityIdentifier`.
- Je Konto: Nach einem Kontowechsel zeigt nichts mehr etwas vom alten Konto, späte Antworten werden verworfen.
- Kein `unwrap`, `expect`, `panic` außerhalb von Tests; `cargo clippy --workspace --all-targets -- -D warnings` und `cargo fmt --check` grün.
- Unter Linux wird nichts für iOS gebaut. Berichte trennen: gelaufen, typgeprüft, nur geparst.
- Die unversionierte Datei `zerogrid-server` im Wurzelverzeichnis nie anfassen; Dateien beim `git add` einzeln nennen. Temporäre Worktrees brauchen ein eigenes `CARGO_TARGET_DIR`.
- Commit-Nachrichten Englisch, am Ende die `Co-Authored-By`-Zeile des Modells, das den Commit schreibt.

## Review Focus

1. Beenden ohne Netz → Ortung und Anzeige enden sofort; der Server erfährt es beim nächsten Netz, auch nach einem Neustart der App (Aufgabe 2, `stopping_offline_is_made_up_for`).
2. Das Ende kommt, während das iPhone gesperrt ist und stillliegt, also kein Fix eintrifft → der Kern beendet von selbst, die Ortung geht aus (Aufgabe 2, `it_ends_without_a_fix`; Aufgabe 5).
3. Eine verspätete Meldung trifft nach dem Beenden ein → der Punkt taucht nicht wieder auf (Aufgabe 1, `a_late_report_does_not_bring_it_back`).
4. Live-Standort und Aufzeichnung zugleich, eines endet → das andere läuft unverändert weiter; eine gedrosselte Rast hält die Meldungen nicht auf (Aufgabe 5).
5. App während des Sendens beendet oder abgestürzt → beim nächsten Öffnen läuft es sichtbar weiter oder ist abgelaufen, nie unsichtbar (Aufgaben 2, 5).
6. Abmelden oder Kontowechsel beim Senden → Ende hier und am Server; das neue Konto sieht nichts davon (Aufgaben 1, 2).

## Dateien

| Datei | Aufgabe |
|---|---|
| neu `apps/server/src/live.rs`, neu `http_live.rs`, `http.rs`, `http_accounts.rs`, `lib.rs`; neu `apps/server/tests/live.rs` | Schnittstelle (1) |
| `crates/core-sync/src/{wire,content,sync_client,client,error}.rs` | Typen, Anhang, Aufrufe (1) |
| neu `crates/core-app/src/live.rs`, `app.rs`, `accounts.rs`, `attachments.rs`, `error.rs`, `lib.rs`; `crates/core-storage/src/` (eine Abfrage); neu `crates/core-app/tests/live.rs` | Senden (2), Sehen (3) |
| neu `design/mockups/live-location.html` | Aussehen (4) |
| neu `crates/core-ffi/src/live.rs`, `attachments.rs`, `lib.rs` | Schnittstelle für Trail (5) |
| neu `Live/LiveController.swift`, neu `Live/LiveTexts.swift`, `Location/LocationService.swift`, `Core/CoreHost.swift` | Stand und Ortung in Trail (5) |
| neu `Live/LiveViews.swift`, neu `Live/LiveOverlay.swift`, `Map/*`, `Sheet/TrailSheet.swift`, `Messages/*`, `AppStart.swift`, `ZeroGridTrailApp.swift` | Oberfläche in Trail (6) |
| neu `apps/base/src-tauri/src/live.rs`, `events.rs`, `main.rs`; neu `apps/base/ui/src/live.ts`, neu `live-logic.ts`, `api.ts`, `map.ts`, `main.ts`, `message-attachment.ts`, `messages-logic.ts`, `i18n/de.ts` | Base (4) |

Swift-Pfade ohne Vorsatz liegen unter `apps/trail/ZeroGridTrail/`, Tests unter `apps/trail/ZeroGridTrailTests/` und `…UITests/`.

---

### Task 1: Server und Draht

**Files:**
- Create: `apps/server/src/live.rs` (Stand, ohne HTTP), `apps/server/src/http_live.rs`, `apps/server/tests/live.rs`
- Modify: `apps/server/src/{lib,http,http_accounts}.rs`, `crates/core-sync/src/{wire,content,sync_client,client,error}.rs`

**Interfaces – Produces:**
- `wire.rs`: `LiveReport { share: Uuid, recipients: Vec<Uuid>, lat: f64, lon: f64, accuracy_m: Option<f32>, course_deg: Option<f32>, age_ms: u64, ends_in_s: Option<u64> }`, `LiveSeen { user: Uuid, lat, lon, accuracy_m, course_deg, age_ms: u64, ends_in_s: Option<u64> }`; `Status` bekommt `#[serde(default)] live: bool`; Codes `LIVE_ENDED = "live_ended"`, `NO_RECIPIENT = "no_recipient"`. `Debug` von `LiveReport` und `LiveSeen` zeigt keinen Ort.
- `PUT /api/v1/live` (204), `DELETE /api/v1/live?share=<uuid>` (204, auch wenn nichts läuft), `GET /api/v1/live` → `Vec<LiveSeen>`. Alle hinter `require_device`.
- Server `live.rs`: `Live::{put(&self, caller: &Caller, report: LiveReport, now: Instant) -> Result<(), LiveError>, end(&self, user: Uuid, share: Uuid), device_gone(&self, device: Uuid), seen_by(&self, user: Uuid, now: Instant) -> Vec<LiveSeen>, prune(&self, now: Instant)}`, in `App` als `Arc<Live>`.
- Regeln von `put`: 1 bis 50 Empfänger, Breite/Länge endlich und im Bereich, sonst 400. Nicht vorhandene, gesperrte und der Sender selbst fallen heraus; bleibt keiner, 409 `no_recipient`. `ends_in_s == Some(0)` → 409 `live_ended`. Eine unbekannte `share` ersetzt die laufende desselben Kontos; die ersetzte und die beendete merkt sich der Server (die letzten 16 je Konto), ihre Meldungen sind 409 `live_ended`. So gewinnt das Gerät, das zuletzt eingeschaltet hat.
- `GET` zeigt nur Einträge mit dem Fragenden unter den Empfängern und einem nicht gesperrten Absender; abgelaufene nie, auch vor dem Aufräumen. Das stündliche Aufräumen ruft `prune`. `remove_device` ruft `device_gone`.
- `content.rs`: `Attachment::Live { share: Uuid, begins: bool, until_ms: Option<i64> }`, `kind() == "live"`, `role() == None`, immer `valid()`. Der vorhandene Test mit dem unbekannten Typ `live` bekommt einen anderen erfundenen Typ.
- `SyncClient::{live_report(&LiveReport), live_end(share: Uuid), live_seen() -> Vec<LiveSeen>}`; `SyncError::{LiveEnded, NoRecipient}`.

- [ ] **Step 1: Tests schreiben.** In `live.rs` (Einheit, mit `now + Duration`): `it_goes_when_its_time_is_over`, `it_goes_twelve_hours_after_the_last_report`, `the_age_grows_at_the_server` (gemeldet mit 2000, 10 s später 12 000), `a_new_share_replaces_the_old_one`. In `tests/live.rs` (drei Konten über HTTP): `only_recipients_see_it` (der Dritte und der Sender selbst bekommen `[]`), `only_the_last_position_is_kept`, `ending_takes_it_away`, `a_late_report_does_not_bring_it_back` (409 `live_ended`, `GET` leer), `a_recipient_left_out_sees_nothing_more` (zweite Meldung ohne ihn), `a_disabled_sender_is_not_shown`, `a_disabled_recipient_alone_is_refused`, `signing_the_device_out_ends_it`, `without_a_token_nothing` (401 für alle drei), `bad_places_are_refused` (Breite 91, 0 und 51 Empfänger), `the_log_names_no_place`, `the_status_says_live`, `a_live_message_is_delivered` (Anhang `live`, Format 2, ohne Text).
- [ ] **Step 2:** `cargo test -p zerogrid-server -p core-sync` → die neuen schlagen fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** Dieselben Tests, clippy, fmt grün.
- [ ] **Step 5: Commit** „Keep the last live position of each user at the server“.

### Task 2: Kern – senden

**Files:**
- Create: `crates/core-app/src/live.rs`, `crates/core-app/tests/live.rs`
- Modify: `crates/core-app/src/{app,accounts,attachments,messages,error,lib}.rs`, `crates/core-app/src/sync/remove.rs`

**Interfaces:**
- Consumes: Aufgabe 1.
- Produces:
  - `App::live_start(&self, recipients: &[Uuid], lasts: Option<Duration>) -> Result<LiveStatus, AppError>`: fragt zuerst den Server (`status.live`), dann Beginn-Nachricht an jeden Empfänger. Fehler, dann ist nichts begonnen: `NotSignedIn`, `NoSuchContact`, `LiveUnsupported`, sonst der Fehler der Verbindung. Läuft schon eines, endet es vorher wie bei `live_stop`.
  - `App::live_stop(&self) -> Result<(), AppError>`, `App::live_status(&self) -> Result<Option<LiveStatus>, AppError>`.
  - `LiveStatus { recipients: Vec<Uuid>, began_at_ms: i64, until_ms: Option<i64>, last_sent_ms: Option<i64>, problem: Option<SyncProblem> }`.
  - `AppListener::on_live(&self, status: Option<&LiveStatus>, ended: Option<LiveEnd>) {}` mit `enum LiveEnd { Stopped, Over, Elsewhere, NoRecipient, SignedOut }`, gerufen bei jeder Änderung.
  - `testing::set_live_timing(&App, LiveTiming)`; `LiveTiming { moving: 15 s, still: 60 s, moved_m: 15.0, look: 15 s, look_idle: 120 s }`.
  - `AttachmentView::Live { begins: bool, until_ms: Option<i64>, running: bool }`. `running`: ein Beginn, dessen Zeit nicht um ist (ohne Zeit: 12 h nach dem Senden), ohne Ende-Nachricht derselben `share` und ohne späteren Beginn desselben Absenders im Gespräch. `kind_of` kennt `live`.
- Regeln:
  - Der Stand liegt als JSON samt Kontokennung unter der Einstellung `live.share`. Beim Öffnen desselben Kontos geht ein gültiger weiter, ein abgelaufener verschwindet still.
  - Ein Thread `live` schläft bis zum nächsten Anlass. `Shared::handle_fix` gibt ihm den Fix ohne Warten weiter; er behält nur den neuesten. Scheitert eine Meldung, zählt der nächste Fix nach 15 s; nichts wird nachgereicht. Gesendet wird ein Fix höchstens einmal, außer als Meldung im Stillstand.
  - Das Ende nach `until_ms` misst der Thread an der laufenden Uhr des Geräts **und** an `Instant`; was zuerst kommt, gilt.
  - Jedes Ende außer `Over` und `NoRecipient` schreibt eine Ende-Nachricht an jeden Empfänger. Das `DELETE` wird mit wachsenden Pausen (5 s bis 5 min) wiederholt, bis es ankommt oder die Zeit am Server ohnehin um ist; auch das liegt unter `live.share`.
  - `sign_out_device`, `remove_account_from_device`, `lock` und jeder Wechsel des Kontos beenden zuerst mit `SignedOut`. `live_ended` vom Server → `Elsewhere`.

- [ ] **Step 1: Tests schreiben** (`tests/live.rs`, zwei Kerne an einem Testserver, kurze `LiveTiming`): `a_contact_sees_where_one_is`; `starting_and_stopping_write_messages` (beim Empfänger zwei Nachrichten, `running` erst wahr, dann falsch); `standing_still_reports_less`, `walking_reports_more` (gezählt an einem Attrappen-Server wie in `watch.rs`); `offline_positions_are_not_made_up_for` (zehn Fixe ohne Netz, dann genau der neueste); `stopping_offline_is_made_up_for` (App geschlossen und neu geöffnet, dann Netz → Server leer); `it_ends_without_a_fix`; `it_goes_on_after_a_restart`, `a_share_that_is_over_does_not_come_back`; `the_second_device_takes_over` (erstes: `Elsewhere`); `signing_out_ends_it`; `another_account_does_not_inherit_it`; `an_old_server_is_refused` (nichts gespeichert, keine Nachricht); `a_recording_is_untouched` (gleiche Punkte mit und ohne Live-Standort); `closing_does_not_wait_for_a_request` (unter 1 s). In `attachments.rs`: `running_follows_the_messages` (alle fünf Fälle der Regel).
- [ ] **Step 2:** `cargo test -p core-app --test live` → schlägt fehl. **Step 3: Umsetzen.**
- [ ] **Step 4:** `cargo test -p core-app` dreimal grün, clippy, fmt.
- [ ] **Step 5: Commit** „Send the own live position from the core“.

### Task 3: Kern – sehen

**Files:**
- Modify: `crates/core-app/src/{live,app}.rs`, `crates/core-storage/src/storage.rs`
- Test: `crates/core-app/tests/live.rs`, `crates/core-storage/tests/messages.rs`

**Interfaces – Produces:**
- `App::live_watch(&self, on: bool)`: die Karte ist sichtbar. `App::live_positions(&self) -> Result<Vec<LivePosition>, AppError>`, nach Namen; `LivePosition { user: Uuid, name: String, lat, lon, accuracy_m: Option<f32>, course_deg: Option<f32>, at_ms: i64, until_ms: Option<i64> }`, beide Zeiten in der Uhr dieses Geräts (jetzt − `age_ms`, jetzt + `ends_in_s`).
- `AppListener::on_live_positions(&self) {}`, nur wenn sich etwas geändert hat.
- `Storage::live_messages(&self, since_ms: i64) -> Result<Vec<MessageRow>, StorageError>`: nicht gelöschte Nachrichten anderer mit Anhang `live` seit `since_ms`.
- Regeln: Gefragt wird sofort bei `live_watch(true)` und nach einer Runde, die eine `live`-Nachricht brachte; danach alle 15 s, solange die letzte Antwort nicht leer war oder ein Beginn noch `running` ist, sonst alle 120 s; bei `false` gar nicht. Ein Fehler lässt den letzten Stand stehen, bis `until_ms` oder 12 h nach `at_ms`. Ein Server ohne die Schnittstelle (404) zählt als leer und wird nur alle 120 s gefragt. Derselbe Thread wie in Aufgabe 2; Reihenfolge: beenden, melden, fragen. Die Positionen liegen nur im Speicher.

- [ ] **Step 1: Tests schreiben:** `positions_have_names_and_ages`, `a_wrong_clock_changes_no_age` (Uhr des Senders 3 h vor), `offline_the_last_position_stays_and_ages`, `it_goes_when_the_sender_stops`, `nobody_asks_while_the_map_is_hidden`, `a_message_wakes_the_watch` (`look_idle` lang, trotzdem da), `an_old_server_is_asked_rarely`, `a_late_answer_for_another_account_is_dropped`; im Lager `live_messages_of_others_only`.
- [ ] **Step 2:** Tests schlagen fehl. **Step 3: Umsetzen.** **Step 4:** `cargo test -p core-app -p core-storage`, clippy, fmt grün.
- [ ] **Step 5: Commit** „Fetch the live positions of others while the map shows“.

### Task 4: Mockup, dann Base

**Files:**
- Create: `design/mockups/live-location.html`; `apps/base/src-tauri/src/live.rs`; `apps/base/ui/src/live.ts`, `live-logic.ts`; `apps/base/ui/tests/live-logic.test.mjs`
- Modify: `apps/base/src-tauri/src/{main,events}.rs`; `apps/base/ui/src/{api,map,main,message-attachment,messages-logic,icons}.ts`, `i18n/de.ts`, `style.css`; `messages-selftest-attachments.ts`, `src-tauri/src/selftest.rs`

**Interfaces:**
- Consumes: Aufgaben 1 bis 3.
- Produces:
  - Befehle `live_positions`, `live_watch(on)`; Ereignis `live:positions`. Base fragt, solange ein Konto angemeldet und das Fenster sichtbar ist (`visibilitychange`).
  - `live-logic.ts`: `ageText(atMs, now): string` („gerade eben“ unter 1 min, „vor 4 min“, „vor 1 h 5 min“), `stale(atMs, now): boolean` (ab 5 min, der Punkt wird blasser). Das Alter läuft alle 10 s weiter, auch ohne neue Antwort.
  - `MapView.setLive(people)`: benannte Punkte (`data-live="<id>"`), über Touren und Route. Klick öffnet ein kleines Menü mit „± 12 m“, „bis 15:30“ und „Route hierher“ (`routeToPoint`).
  - Im Gespräch **keine Karte**, sondern (Entscheidung am Mockup, siehe unten):
    - Ein fester Knopf am Namen, der nicht mitscrollt, solange der andere sendet (eine Position ist da oder sein letzter Beginn ist `running`): „Live-Standort · vor 2 min“ und „bis 15:30“ bzw. „bis zum Ausschalten“; Klick zeigt ihn auf der Karte. Noch ohne Position: gesperrt, „Noch keine Position“. Ab 5 min blasser. Sendet er nicht: kein Knopf.
    - Beginn und Ende als leise, mittige Zeile ohne Knopf: „Kim: Live-Standort gestartet · 14:30, bis 15:30“ (ohne Ende: „… · 14:30, bis zum Ausschalten“), „Kim: Live-Standort beendet · 15:12“; eigene mit „Du:“.
    - Liste: Vorschau „📍 Live-Standort“ (Beginn) und „Live-Standort beendet“; ein kleines Zeichen neben dem Namen, solange jemand sendet.

- [ ] **Step 1: Mockup und Halt.** `design/mockups/live-location.html` mit den Tokens, hell und dunkel: (a) Trail, Einstieg, zwei Vorschläge: im „+“ des Gesprächs, dazu oben in der Liste „Nachrichten“; (b) Trail, Blatt „Live-Standort senden“ mit Empfängern und Dauer; (c) Trail, die dauerhafte Anzeige mit „Beenden“ über der Karte, bei ganz hochgezogenem Blatt, in den Nachrichten und neben einer laufenden Aufzeichnung, dazu „ohne Netz“; (d) Trail, Punkte anderer auf der Karte, frisch und alt, mit Karte „Route hierher“; (e) Karten im Gespräch; (f) Base, Karte und Gespräch. Bilder mit headless Chromium erzeugen. **Anhalten und dem Nutzer zeigen**; erst nach seinem Okay weiter. Änderungswünsche zuerst im Mockup.
- [ ] **Step 2: Tests schreiben:** `live-logic.test.mjs` (Grenzen 59 s, 60 s, 59 min, 60 min, 65 min; Uhr in der Zukunft → „gerade eben“; `stale` bei 4:59 und 5:00), `messages-logic.test.mjs` (Vorschau). Selbsttest `OUTDOOR_SELFTEST_MESSAGES` mit echten Mausereignissen: Ben (zweites Gerät) beginnt → Nachricht und Punkt erscheinen; Knopf am Namen; Klick auf den Punkt bietet „Route hierher“; Ben endet → Punkt und Knopf am Namen weg, Zeile „Live-Standort beendet“; der Knopf bleibt beim Scrollen stehen; Abmelden bei laufendem Punkt → weg.
- [ ] **Step 3: Umsetzen.**
- [ ] **Step 4:** `node --test apps/base/ui/tests/*.test.mjs`, `pnpm typecheck`, `pnpm build`, `cargo test -p zerogrid-base`, der Selbsttest, clippy, fmt grün.
- [ ] **Step 5: Commit** „Show live positions in Base“ (das Mockup als eigener Commit davor).

### Task 5: FFI und Stand in Trail

**Files:**
- Create: `crates/core-ffi/src/live.rs`; `Live/LiveController.swift`, `Live/LiveTexts.swift`; `LiveControllerTests.swift`, `LiveTextsTests.swift`
- Modify: `crates/core-ffi/src/{lib,attachments}.rs`, `Core/CoreHost.swift`, `Location/LocationService.swift`, `Messages/{MessageTexts,AttachmentTexts}.swift`, `LocationServiceTests.swift`

**Interfaces:**
- Consumes: Aufgaben 2 und 3.
- Produces:
  - `CoreApp`: `live_start(recipients: Vec<String>, seconds: Option<u64>) -> LiveInfo`, `live_stop()`, `live_status() -> Option<LiveInfo>`, `live_watch(on: bool)`, `live_positions() -> Vec<LivePositionInfo>`; Records Feld für Feld wie im Kern, Kennungen als Text, `problem: String`. `CoreListener::on_live(status: Option<LiveInfo>, ended: String)` (`""`, `stopped`, `over`, `elsewhere`, `no_recipient`, `signed_out`), `on_live_positions()`. `AttachmentInfo::Live { begins, until_ms, running }`. Code `live_unsupported`.
  - `LocationDemand.live`: läuft im Hintergrund wie `.recording` (auch `blocked`). `LocationProfile.live` = `kCLLocationAccuracyNearestTenMeters`, ohne Abstandsfilter. `currentProfile`: ist `.live` die einzige Anforderung, gilt `.live`; mit Rastdrosselung und `.live` ebenfalls `.live` statt der Drosselung; `.guidance` und `.place` gehen wie bisher vor.
  - `LiveController` (`@MainActor`, `ObservableObject`, über `LiveCalls` aus Closures): `@Published` `status: LiveInfo?`, `people: [LivePositionInfo]`, `starting: Bool`, `message: String?`; `start(to: [String], lasting: LiveDuration)` (`enum LiveDuration { case hour, fourHours, untilOff }`), `stop()`, `setMapVisible(_:)`, `reset()`. Beim Anlegen liest er den Stand: Läuft etwas, fordert er `.live` an. Er gibt `.live` frei, sobald der Kern das Ende meldet oder `stop()` gerufen wird, ohne auf den Server zu warten. Ohne Standortzugriff beginnt nichts; Text wie `LocationService.blockedHint`. Wird der Zugriff später entzogen, endet das Senden.
  - `LiveTexts`: „Du sendest deinen Standort an Anna“, „… an Anna und 2 weitere“, „noch 47 min“, „bis du ausschaltest“, „zuletzt gemeldet vor 2 min“, „Kein Netz – deine letzte Position ist 5 min alt“; Enden: `over` „Dein Live-Standort ist abgelaufen.“, `elsewhere` „Du sendest deinen Standort jetzt von einem anderen Gerät.“, `no_recipient` „Es ist niemand mehr da, der deinen Standort sehen kann.“; `live_unsupported` „Der Server ist zu alt für den Live-Standort. Bitte den Server aktualisieren.“; Alter wie `ageText` in Base, dieselben Grenzen.

- [ ] **Step 1: Tests schreiben.** Rust: `live_crosses_the_boundary`, `the_end_has_a_word`, `errors_keep_their_codes`. Swift: `testAskingForTheGPSOnlyWhileSending`, `testStopReleasesTheGPSAtOnce`, `testTheEndFromTheCoreReleasesTheGPS`, `testGoesOnAfterARestart`, `testWithoutPermissionNothingStarts`, `testLosingPermissionEnds`, `testALateStartAfterResetDoesNothing`, `testResetForgetsPeople`; in `LocationServiceTests`: `testLiveRunsInTheBackground`, `testLiveAloneIsCoarser`, `testLiveKeepsARestFromThrottling`, `testEndingLiveLeavesTheRecording`, `testEndingTheRecordingLeavesLive`. `LiveTextsTests`: jede Zeile oben, Ein- und Mehrzahl, dieselben Grenzen wie `live-logic.test.mjs`.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen:** `cargo test -p core-ffi` dreimal, clippy, fmt; Swift-Anbindung unter Linux erzeugen und die reinen Teile samt Tests dagegen laufen lassen (Vorgehen der Übergabe von 3b); jeder Test scheitert, wenn seine Regel ausgebaut wird.
- [ ] **Step 4: Commit** „Hold the live position and its GPS in Trail“.

### Task 6: Oberfläche in Trail

**Files:**
- Create: `Live/LiveViews.swift`, `Live/LiveOverlay.swift`; `LiveUITests.swift`
- Modify: `AppStart.swift`, `ZeroGridTrailApp.swift`, `Map/{MapScreen,MapView}.swift`, `Sheet/TrailSheet.swift`, `Search/{RouteHereFlow,ResultCard}.swift`, `Messages/{ChatPage,AttachmentViews,MessagesPages,MessagesEntry}.swift`

**Interfaces:**
- Consumes: Aufgabe 5, das freigegebene Mockup aus Aufgabe 4 (es geht bei Ort und Aussehen vor).
- Produces (Kennungen fest):
  - `LiveStartSheet` (`live-start`): Kontakte zum Ankreuzen (`live-contact-N`; aus einem Gespräch ist sein Gegenüber gewählt), Dauer (`live-hour`, `live-four-hours`, `live-until-off`; 1 h voreingestellt), „Senden“ (`live-go`, gesperrt ohne Empfänger und während `starting`). Einstiege wie im Mockup entschieden (`messages-plus-live`).
  - `LiveBar` (`live-bar`, „Beenden“ `live-stop`, ohne Rückfrage): **immer** sichtbar, solange gesendet wird: über der Karte, im ganz hochgezogenen Blatt und in den Nachrichten, außerdem unter der Titelzeile von Statistik, Packliste und Kartenseite eines Anhangs (nicht in der Kamera).
  - `LiveOverlay`: benannte Punkte als Annotationen ohne eigene Gesten; `hit(at:) -> LivePositionInfo?` wird in `plan.onMapTap` nach den Suchtreffern gefragt. Ein Treffer öffnet die vorhandene Karte des Punkts mit „Kim · vor 4 min“ als Titel (`MapPoint` bekommt `title: String?`), also mit „Route hierher“ und „Hierher führen“; er setzt keinen Wegpunkt.
  - Im Gespräch keine Karte, sondern wie in Base: `LivePersonButton` (`live-person`) fest unter der Titelzeile, mindestens 44 pt, mit „Auf Karte“; er schließt die Nachrichten und zeigt den Punkt auf der **Hauptkarte** (`MessagesExit` bekommt `.person(String)`). Beginn und Ende als leise Zeilen (`message-live-N`). Sendet man selbst, steht die eigene Leiste darüber. Zeichen in der Liste: `live-mark-N`.
  - Einstiege: im „+“ (`messages-plus-live`) und als Zeile oben in „Nachrichten“ (`messages-live`; solange man sendet, steht dort die Leiste). Läuft schon ein Senden, öffnet der Eintrag im „+“ dasselbe Blatt mit den bisherigen Empfängern; „Senden“ ersetzt es.
  - `ScenePhase`: `live.setMapVisible(scene == .active)`. Kontowechsel: `live.reset()`.
  - Startschalter `-liveFakes` (schließt `-messageFakes` ein): `kim` sendet, das eigene Senden läuft ohne Server.

- [ ] **Step 1: UI-Tests schreiben:** `testSendsAndEnds` (Blatt → Leiste da, auch bei hochgezogenem Blatt und in den Nachrichten → „Beenden“ → weg), `testNothingIsSentWithoutARecipient`, `testShowsAPersonOnTheMap` (Knopf am Namen → Antippen → „Route hierher“), `testATapOnAPersonSetsNoWaypoint`; `RouteHereFlowTests.testAPersonHasATitle`.
- [ ] **Step 2: Umsetzen.**
- [ ] **Step 3: Prüfen unter Linux:** `swiftc -parse` über alle Swift-Dateien; jede Kennung der UI-Tests und dieses Plans kommt im Code vor; reine Teile herausgelöst typgeprüft.
- [ ] **Step 4: Commit** „Send the live position and see others on the map in Trail“.

### Task 7: Doku, Übergabe, Gesamtprüfung

**Files:**
- Create: `docs/superpowers/plans/2026-12-14-uebergabe-live-standort.md`
- Modify: `README.md`, `PLAN.md`, die Spec (Abschnitt „Beim Bauen von Meilenstein 4 ergänzt“)

- [ ] **Step 1: Übergabe schreiben**, Aufbau wie bei 3a und 3b, vollständige Befehle, je Schritt der Rechner; keine echten Namen, Adressen, Orte, Schlüssel. Reihenfolge: Server auf dem Surface ausrollen (kein neues Schema, Zurück auf das alte Programm geht; `/api/v1/status` muss `"live":true` melden), Base neu bauen, Trail am Mac (zuerst `build-core.sh`). Was unter Linux lief und was nicht. Prüfliste (iPhone `alex`, Simulator `kim` mit „Features → Location → City Run“, Base):
  - beide Richtungen; Punkt in Trail und Base, Alter, „Route hierher“; mehrere Empfänger, ein dritter sieht nichts;
  - **iPhone gesperrt in der Tasche, 30 min zu Fuß**: Meldungen kommen weiter, Akku vorher und nachher notieren; stillliegend gesperrt über das Ende hinaus: Ortungszeichen von iOS geht aus;
  - Flugmodus unterwegs und beim Beenden; Wechsel WLAN/Mobilfunk/VPN; App wegwischen und wieder öffnen; Server neu starten;
  - Aufzeichnung und Führung zugleich, je eines beenden; Rast mit Drosselung; Standortzugriff entziehen; abmelden; zweites Gerät übernimmt;
  - altes Trail (3b) bekommt eine Live-Nachricht;
  - die zwei verschobenen Punkte, falls noch offen: Systembenachrichtigung bei minimiertem Base, gesperrtes Konto.
- [ ] **Step 2: README, PLAN.md, Spec** nachziehen.
- [ ] **Step 3: Gesamtprüfung**, Ergebnisse wie ausgegeben in den Bericht: `cargo fmt --check`; `cargo clippy --workspace --all-targets -- -D warnings`; `cargo test --workspace`; `node --test apps/base/ui/tests/*.test.mjs`; `pnpm typecheck`, `pnpm build`; Selbsttests `OUTDOOR_SELFTEST_MESSAGES`, `…_SYNC`, `…_ACCOUNTS` je mit `=1`; `swiftc -parse` über alle Swift-Dateien; die Linux-Läufe der Swift-Tests.
- [ ] **Step 4: Commit** „Document the live position and hand it over“. Danach anhalten und dem Nutzer zeigen.

## Am Mockup entschieden (Nutzer, 2026-12-14)

- Einstieg: Vorschlag B, also im „+“ und zusätzlich oben in „Nachrichten“.
- Die Leiste beim Senden steht ganz oben, über der Suche, und auch auf ganzen Seiten.
- Keine Karte im Gespräch, sondern ein fester Knopf am Namen, solange der andere sendet; er verschwindet danach. Beginn und Ende bleiben als leise Zeilen.
- Das Mockup zeigt als Zeile noch „Kim sendet den Live-Standort · 14:30“; es gilt der Wortlaut in Aufgabe 4.

## Festlegungen von Claude zum Gegenlesen

Über die Spec hinaus oder anders als sie:

1. **Abweichung:** Läuft die gewählte Zeit ab, kommt keine eigene Nachricht. Die Zeile im Gespräch nennt das Ende von Anfang an, und der Knopf am Namen verschwindet. Nur wer vorher beendet, schickt „Live-Standort beendet“. Grund: Beim Ablauf ist das iPhone meist gesperrt, und der Abgleich ruht dann.
2. Zum Einschalten muss der Server erreichbar sein, sonst beginnt nichts. Danach darf das Netz ausfallen.
3. Wurde die App beim Senden beendet (weggewischt, Absturz), meldet sie nichts mehr. Beim nächsten Öffnen geht es sichtbar weiter, wenn die Zeit noch nicht um ist.
4. Je Konto sendet nur ein Gerät; das zuletzt eingeschaltete gewinnt.
5. „Beenden“ fragt nicht nach. Voreingestellt ist 1 Stunde.
6. Gemeldet wird mit etwa 10 m Genauigkeit. Läuft zugleich eine Aufzeichnung, gilt deren genauere Ortung; während einer Rast wird dann nicht ganz so stark gedrosselt, das kostet etwas Akku.
7. Ab 5 Minuten Alter wird der Punkt blasser.
8. „Auf Karte“ bei einem Live-Standort zeigt die Hauptkarte, nicht die eigene Kartenseite der Anhänge, weil der Punkt sich bewegt und dort ohnehin steht.
9. Der Server zu Hause muss wieder aktualisiert werden, diesmal ohne Änderung an der Datenbank.
