# Ergebnis des Gerätetests: Trail, Verbesserungen aus der Praxis

Stand: 2026-12-17 · Branch `feature/trail-praxisrunde`, geprüft ab `a7d44f1` · Übergabe
`docs/superpowers/plans/2026-12-16-uebergabe-trail-praxisrunde.md`

Getestet auf dem Mac (Xcode 27.2, Simulator iPhone 17 mit iOS 27.2, iPhone 13 Pro Max).

**Zusammenfassung:** Der unter Linux geschriebene Swift-Code baute beim ersten Versuch, für den
Simulator und mit Signatur für das iPhone, ohne Korrektur am Code der App. Ein neuer UI-Test
brauchte zwei Korrekturen (siehe „Korrekturen“), drei weitere wackelten nur einmal. Am iPhone bestanden die
Schritte 1 bis 14, 14 abgewandelt. Schritt 13 zeigt: Der Fehler aus Schritt 26 des Weckrufs ist
behoben. Offen ist nur 15 (Führung, unterwegs).

## Build und Tests am Mac

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh` | Bestanden. |
| `xcodegen generate` | Bestanden. |
| Build für das iPhone (`xcodebuild … -allowProvisioningUpdates build`) | Bestanden; als Update installiert, die Daten blieben. |
| Unit-Tests (`ZeroGridTrailTests`) | 670 von 670 bestanden, im ersten Lauf. |
| Alle Tests (`scripts/test.sh`) | Unit 670 von 670; UI 156 ausgeführt, 4 gescheitert (etwa 1 h 56). |
| Die vier einzeln wiederholt | `MapUITests.testSlopeOpacityDrag` (Regler landete bei 0,05 statt 0,2), `MediaEditUITests.testDeletePhotoAsks` (Knopf „Rad“ ohne Trefferpunkt) und `MediaEditUITests.testTranscribeVoiceNote` bestanden; sie wackelten nur. `MediaEditUITests.testDeleteSeveralPhotos` scheiterte wieder, nach den Korrekturen zweimal bestanden. |

## Korrekturen

Nur im Test, nicht in der App:

1. `apps/trail/ZeroGridTrailUITests/MediaEditUITests.swift:143` (`testDeleteSeveralPhotos`): Beim
   zweiten Öffnen der Frage „2 Fotos löschen?“ fand iOS 27 den Knopf „Löschen“ zweimal („Multiple
   matching elements“). Jetzt `alert.buttons["Löschen"].firstMatch.tap()`, wie schon bei
   `confirmationDialog`.
2. Dieselbe Datei, Zeile 146: Nach dem Löschen gab es kein Element `note-0-0`, obwohl die
   Sprachnotiz blieb (`note-0-0-text` und `note-0-0-play` waren da, `media_files` war 1). Ob die
   Zeile selbst als Element erscheint, hängt von der Anordnung ab. Geprüft wird jetzt
   `note-0-0-play`.

## Beobachtungen für die Linux-Seite

1. **Schalter „Mitteilungen bei neuen Nachrichten“ fehlt nach einem Start ohne Netz.**
   `WakeController.refresh` lässt `server` bei einem Fehler von `pushServer` auf `nil`, `show()`
   macht daraus `.hidden`. Wer Trail ohne Netz frisch startet, findet den Schalter nicht und kann
   ihn erst mit Netz ausschalten. Das Nachholen (Schritt 14) hilft nur, wenn die Seite den Schalter
   schon zeigte. Möglich: die zuletzt bekannte Antwort des Servers merken und die Zeile damit zeigen.
2. **Text:** „Konto übernehmen?“ bei einer Tour: „Die 1 Tour auf diesem iPhone gehören künftig zum
   Konto ‚kim‘.“ Richtig wäre die Einzahl („Die Tour … gehört …“).

## Nachtrag: Branch `fix/trail-wake-row-offline`

Geprüft auf dem Mac am 2026-12-17 ab `aee7e5c`. Behebt beide Beobachtungen oben.

| Prüfung | Ergebnis |
|---|---|
| `apps/trail/scripts/build-core.sh`, `xcodegen generate` | Bestanden. |
| Unit-Tests (`ZeroGridTrailTests`) | 677 von 677 bestanden, ohne Übersetzungsfehler. UI-Tests bewusst nicht. |
| Build für das iPhone | Bestanden; als Update installiert. |
| Base (`apps/base/ui`) | Nicht geprüft; Base läuft nicht auf dem Mac. |

Simulator mit `kim`, Nachrichten vom iPhone:

1. WLAN des Macs aus (22:17:51), Trail frisch gestartet: Der Schalter „Mitteilungen bei neuen
   Nachrichten“ ist **da**, Wert an (vorher fehlte er hier). Abgleich: „Server nicht erreichbar“.
2. Schalter ohne Netz aus (22:18:25), ohne Fehler. WLAN an (22:18:54).
3. Trail mit Netz geöffnet: „✓ abgeglichen gerade eben“, Schalter weiter aus.
4. „Test F1“: drei Minuten kein Banner. Das Ausschalten wurde also nachgeholt.
5. Schalter mit Netz an (22:23:50), „Test F2“ (22:24:53): Banner „Stephan, Test F2“.

**Bestanden.** Die Einzahl bei „Konto übernehmen?“ ist durch `AccountTextsTests` abgedeckt, am
Gerät nicht eigens angesehen.

## Prüfliste für das iPhone

1.–12. **Bestanden** (2026-12-17): Wegpunkt-Knopf, Wischen über einen Wegpunkt, „Hier starten“,
    ganz hochgezogenes Blatt mit und ohne Führung, halbes Blatt mit den Reglern, Voreinstellungen
    der Wegewahl, Fotos löschen, Namen beim Speichern, Tourdaten, Packen, Mitteilung aus einer
    Packliste, Knöpfe am Kartenrand.
13. **Abmelden ohne Netz** (Simulator mit `kim`)
   - Ergebnis: **bestanden**, damit ist Schritt 26 des Weckrufs behoben. `scripts/test.sh` hatte die
      App im Simulator zurückgesetzt, `kim` wurde deshalb neu eingerichtet (Server, Anmeldung mit
      „Konto übernehmen?“ für eine übrig gebliebene Testtour). Mitteilungen blieben erlaubt.
      Gegenprobe „Test 13a“ (20:41:18): Banner „Stephan, Test 13a“. WLAN des Macs aus (nur `en0`
      aktiv, Server nicht erreichbar), „Abmelden“ → „Behalten“ (20:45:02): kein Fehler, „Nicht mehr
      mit dem Server verbunden“. WLAN an, Trail 10 s offen (20:46:00), geschlossen. „Test 13b“:
      drei Minuten kein Banner, auch nicht „Neue Nachricht“, Mitteilungszentrale leer. Neu
      angemeldet (20:50:30), „Test 13c“ (20:51:52): Banner mit Namen und Text.
   - Nebenbei: Die Frage „Konto übernehmen?“ sagt bei einer Tour „Die 1 Tour auf diesem iPhone
      gehören künftig …“, statt Einzahl.
14. **Schalter ohne Netz aus** (Simulator mit `kim`)
   - Ergebnis: **bestanden, abgewandelt.** Trail mit Netz gestartet, Kontoseite offen, dann WLAN des
      Macs aus (20:56:57), Schalter aus (20:57:35, ohne Fehler; nur „Server nicht erreichbar – nächster
      Versuch von selbst“ beim Abgleich). WLAN an (20:58:05), Trail 10 s offen (20:58:32), geschlossen.
      „Test 14a“: drei Minuten kein Banner. Schalter mit Netz wieder an (21:02:31), „Test 14b“
      (21:04:03): Banner „Stephan, Test 14b“.
   - Abgewandelt, weil nach einem Start ohne Netz der Schalter fehlt: Trail fragt den Server beim
      Start, ob er weckt (`pushServer`); ohne Antwort bleibt `WakeRow` auf `.hidden`. Ohne Netz
      frisch gestartet lässt sich der Schalter also nicht ausschalten (siehe „Beobachtungen“).
15. **Führung mit Abweichung, unterwegs** (offen vom Weckruf, Schritt 28)
   - Ergebnis: **noch nicht geprüft**, unterwegs auf dem iPhone.
