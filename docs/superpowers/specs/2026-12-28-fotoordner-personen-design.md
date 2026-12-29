# Fotoordner und Personen in Base

Stand: 2026-12-29 · Etappe 1 gebaut; Entwurf, Weg B (dauerhafte Fotoordner) und Gesichtsabdrücke vom Nutzer gewählt

## Worum es geht

Der Nutzer hat Zehntausende Familienfotos, weitgehend unsortiert, auf dem Rechner und einer angeschlossenen
SSD, später vielleicht auf dem Server. Er möchte daraus Kalender für die Familie und als Geschenk für die
Großeltern machen, später auch Bildband und Jahresrückblick. Dafür muss Base diese Fotos kennen, sagen
können, was und wer darauf ist, und sie schnell finden. Von Hand sortieren will und kann er sie nicht.

Der lange Durchlauf durch das Sprachmodell soll nur einmal nötig sein. Deshalb gehören Ordner und Personen
zusammen in dieses Vorhaben; der Kalender bekommt danach einen eigenen Entwurf.

## Ziele

- Fotoordner einmal angeben, danach kennt Base ihre Fotos dauerhaft, auch wenn die SSD gerade fehlt.
- Dasselbe Einordnen wie bei Tourenfotos: Art, Zahl der Menschen, Stichwörter, ein Satz.
- Personen: Base findet Gesichter, legt ähnliche zusammen und fragt „Wer ist das?“. Ein Name genügt.
- Personen gelten für Ordner und Touren. „emma schnee“ findet Fotos aus beiden.
- Ein neuer Name braucht keinen neuen Durchlauf, weder durch das Sprachmodell noch durch die Fotos.
- Ein Bereich, in dem man alle diese Fotos sucht und ansieht.

## Nicht-Ziele

- Fotoverwaltung: nichts verschieben, umbenennen, löschen, bearbeiten, keine Alben, keine Sterne.
- Kalender, Bildband, Bücher aus Fotoordnern, Namen in Bildunterschriften, Teilnehmerlisten. Dieses
  Vorhaben legt dafür nur die Grundlage.
- Die frühere PostgreSQL-Datenbank des Nutzers übernehmen: Er will die Fotos neu einordnen lassen.
- Videos und RAW-Dateien. Base zählt sie und sagt, wie viele es ausgelassen hat.
- Abgleich mit anderen Geräten und Anzeige in Trail oder Sky.
- Fotos von Flügen.
- Ordner selbst über das Netz öffnen. Bindet der Rechner einen Server als Ordner ein, geht das wie jeder andere.

## Was auf keinen Fall passieren darf

- Base schreibt, verschiebt oder löscht etwas in einem Fotoordner.
- Ein Foto, ein Gesicht, ein Gesichtsabdruck oder ein Name verlässt den Rechner oder steht im Log.
- Eine abgezogene SSD oder ein leerer Einhängepunkt gilt als „alle Fotos gelöscht“, und stundenlange
  Arbeit ist weg.
- Ein von Hand vergebener oder abgelehnter Name wird von Base wieder geändert.
- Base gibt einen unsicheren Namen als sicher aus.
- Das Einlesen macht Base zäh, oder es lässt sich nicht anhalten.

## Wege, die zur Wahl standen

**Woher die Familienfotos kommen** (Entscheidung des Nutzers: B)
- *A – Ordner je Kalender:* am schnellsten gebaut, aber jedes Mal ein neuer Durchlauf und Vorsortieren von Hand.
- *B – Ordner, die Base dauerhaft kennt:* mehr Arbeit, ein einziger Durchlauf, Grundlage für alles Weitere.
- *C – Import in Base:* alles an einem Ort, aber jedes Foto doppelt, und Base würde zur Fotoverwaltung.

**Wie Personen erkannt werden** (Probe vom 28.12.2026: 379 Tourenfotos, 250 Gesichter ab 40 Pixeln, drei
Personen mit je einem Referenzbild)
- *Sprachmodell mit Referenzbildern:* erkennt auch Gesichter von der Seite, nannte aber einen anderen Mann
  mehrfach beim Namen des Nutzers. Jede neue Person bräuchte einen neuen Durchlauf.
- *Gesichtsabdrücke (gewählt):* YuNet findet Gesichter, AuraFace macht aus jedem 512 Zahlen. Mit sicheren
  Treffern als weiteren Referenzen ab Ähnlichkeit 0,30 insgesamt 81 Treffer, nach Augenmaß kein falscher;
  Fremde lagen höchstens bei 0,27. Übersehen werden einige Gesichter von der Seite.
- *SFace statt AuraFace:* kleiner (39 statt 261 MB), verwechselte aber Kleinkinder miteinander.
- Die Modelle von InsightFace scheiden aus: Ihre Lizenz erlaubt nur Forschung.

## Fotoordner

- **Einstellungen → Fotoordner:** „Ordner hinzufügen“ öffnet den Ordnerdialog. Unterordner gehören dazu,
  versteckte nicht. Liegt ein Ordner in einem schon bekannten, sagt Base das und nimmt ihn nicht doppelt auf.
- Je Ordner: Pfad, Zahl der Fotos, Zeitpunkt des letzten Einlesens, was ausgelassen wurde; „Neu einlesen“,
  „Ort ändern“ (für den Umzug auf Server oder andere Platte), „Entfernen“.
- Gelesen werden JPEG, HEIC, PNG und WebP. Base sieht beim Start und auf Knopfdruck nach neuen Fotos; es
  beobachtet die Ordner nicht dauernd.
- **Ein Foto ist sein Inhalt, nicht sein Pfad.** Umbenannte und verschobene Dateien behalten alles, was Base
  über sie weiß. Liegt dieselbe Datei mehrfach da, auch als Tourenfoto, erscheint sie einmal; das
  Tourenfoto geht vor.
- **Nicht da ist nicht gelöscht.** Ist der Ordner nicht erreichbar oder plötzlich leer, bleibt alles
  stehen, und der Ordner heißt „nicht angeschlossen“. Fehlt nur eine Datei, verschwindet das Foto aus der
  Suche, ihre Daten bleiben, bis der Nutzer „Aufräumen“ wählt.
- „Entfernen“ fragt nach und löscht nur, was Base sich gemerkt hat. Personen bleiben, samt den Abdrücken der
  Gesichter, die der Nutzer bestätigt oder abgelehnt hat; der Dialog sagt das. Kommt der Ordner wieder dazu,
  gelten diese Entscheidungen weiter. Dasselbe gilt für „Aufräumen“. *(Vorschlag)*
- Beschreibung und Entscheidungen zu Gesichtern gehören zum Inhalt: Wird ein beschriebenes Foto aus einem Ordner
  in eine Tour importiert, übernimmt die Tour sie, und umgekehrt, wenn das Tourenfoto gelöscht wird und die
  Datei noch in einem Ordner liegt. Nichts geht deshalb noch einmal durch das Modell. *(Vorschlag)*
- **Datum:** aus den Aufnahmedaten, sonst aus üblichen Dateinamen (`IMG-20240512-WA0003.jpg`,
  `PXL_20240512_…`), dann nur der Tag. Sonst „ohne Datum“. Die Änderungszeit der Datei zählt nicht, sie
  stimmt nach dem Kopieren oft nicht.

## Der Durchlauf

Drei Stufen, jede für sich fortsetzbar. Reihenfolge: neueste Fotos zuerst.

1. **Einlesen:** Datei, Inhalt, Datum, Ort, kleine Vorschau. Beginnt beim Hinzufügen des Ordners von selbst.
2. **Gesichter:** läuft direkt mit dem Einlesen mit, wenn das Gesichtsmodell da ist, sonst später allein.
   Ohne Grafikkarte; in der Probe schaffte der Rechner etwa 10 Fotos je Sekunde.
3. **Beschreiben:** mit dem Modell und den Regeln der Tourenfotos, nur auf Knopfdruck. Base sagt vorher, wie
   lange es ungefähr dauert (etwa 2 s je Foto, 30.000 Fotos also rund 17 Stunden).

- Alles läuft im Hintergrund, mit Fortschritt und „Anhalten“. Nach Schließen, Absturz oder Abziehen der SSD
  geht es dort weiter, wo es war.
- Beschreiben wartet wie bisher, wenn ein Buch oder ein Text entsteht. Es läuft höchstens ein solcher Lauf;
  Tourenfotos gehen vor.
- Dateien, die sich nicht lesen lassen, halten nichts auf. Base zählt sie und zeigt sie auf Wunsch.
- Der beschreibende Satz nennt keine Namen. Name und Satz stehen getrennt und kommen erst bei Suche und
  Anzeige zusammen. Darum ändert ein neuer Name nichts an den Beschreibungen.

## Personen

- Base legt ähnliche Gesichter zu Gruppen zusammen und zeigt sie nach Größe: „Wer ist das?“ mit einigen
  Beispielen. Der Nutzer tippt einen Namen, wählt eine bekannte Person oder „Nicht wichtig“.
- Zu sehen sind bis zu zwölf möglichst verschiedene Beispiele, auf Wunsch alle. Falsche nimmt er vor dem Benennen
  heraus. Bestätigt sind damit nur die Gesichter, die er gesehen hat; den Rest der Gruppe ordnet Base selbst
  zu und darf es später neu berechnen. *(Vorschlag)*
- Sicher (ab 0,30 im Mittel zu den drei ähnlichsten Referenzen) heißt: Der Name steht beim Foto.
  Unsicher (0,22 bis 0,30) heißt: Base fragt „Ist das Emma?“ mit Ja und Nein. Darunter bleibt es ohne Namen.
  Die Grenzen sind Startwerte und werden mit den echten Fotos geprüft.
- Passt ein Gesicht zu zwei Personen fast gleich gut, gilt es als unsicher.
- Als Referenz dienen bestätigte Gesichter und sehr sichere Treffer: ab 0,45 zu einem *bestätigten* Gesicht, nie zu
  einem anderen Treffer, damit sich kein Fehler fortpflanzt. Sicher und unsicher rechnen mit beiden; gibt es
  weniger als drei Referenzen, zählt das Mittel der vorhandenen. Nach jeder Berichtigung rechnet Base alle
  selbst vergebenen Namen dieser Person neu. Bei Kindern verändert sich das Gesicht: Referenzen aus der Zeit um das Foto zählen zuerst.
- Falsches lässt sich am Foto berichtigen: „Das ist nicht Emma“ oder ein anderer Name. Das gilt dauerhaft.
- Zwei Gruppen mit derselben Person werden durch denselben Namen eine. Personen lassen sich umbenennen und
  löschen; mit der Person verschwinden ihr Name und ihre Zuordnungen, nicht die Fotos.
- Gesichter unter 40 Pixeln bleiben außen vor. Gruppen mit weniger als drei Gesichtern fragt Base nicht ab.
- **Wer nur selten auf Fotos ist, kommt auf zwei Wegen dazu** (Entscheidung des Nutzers, 29.12.2026):
  - In der großen Ansicht ein Gesicht anklicken und den Namen eintippen.
  - „Person hinzufügen“ unter „Personen“: Name und ein oder mehrere Fotos wählen. Sind mehrere Gesichter auf
    einem Foto, fragt Base, welches gemeint ist. Die Fotos müssen in keinem Fotoordner liegen. Base behält davon
    nur den Abdruck und einen kleinen Ausschnitt des Gesichts. Feste Ordner oder Dateinamen gibt es nicht.
- „Nicht wichtig“ gilt auch für später gefundene, sehr ähnliche Gesichter und lässt sich zurücknehmen.
- **„Alle Personendaten löschen“** in den Einstellungen entfernt Namen, Zuordnungen und Gesichtsabdrücke
  des offenen Kontos und schaltet die Personenerkennung aus. Erst wenn der Nutzer sie wieder einschaltet, sucht
  Base neu nach Gesichtern. *(Vorschlag)*
- Das Gesichtsmodell lädt der Nutzer mit einem Knopf (261 MB, einmalig, mit geprüfter Prüfsumme). Dabei
  geht nichts über den Nutzer hinaus. YuNet (0,2 MB) liegt Base bei. Ohne das Modell geht alles außer Personen.

## Oberfläche

Neuer Bereich **„Fotos“** in der Leiste, mit zwei Reitern:

```text
Fotos › Alle Fotos                                    Fotos › Personen
┌─────────────────────────────────────────────┐      ┌─────────────────────────────────────┐
│ [ Suchen: emma schnee        ]  Quelle: Alle ▾     │ ◯ Emma 812   ◯ Oma 240   ◯ Opa 198  │
│ Alle · Landschaft · Menschen · Unterkunft · …      │                                     │
│ 143 von 28.410 · 9.200 noch nicht beschrieben      │ Wer ist das?            noch 14     │
│ ── Februar 2026 ──────────────────────────  │      │ ▢ ▢ ▢ ▢ ▢  [Name        ] [Nicht wichtig]
│ ▢ ▢ ▢ ▢ ▢ ▢ ▢                               │      │                                     │
│ ── Januar 2026 ───────────────────────────  │      │ Ist das Emma?           noch 31     │
│ ▢ ▢ ▢ ▢                                     │      │ ▢   [Ja] [Nein] [Jemand anders]     │
└─────────────────────────────────────────────┘      └─────────────────────────────────────┘
```

- Gesucht wird mit den Regeln der Tourensuche, dazu Namen von Personen. Die Quelle ist alle, Touren oder ein
  bestimmter Ordner. Zusätzlich lässt sich ein Zeitraum (Jahr, Monat) wählen; der Monat geht auch über alle
  Jahre, etwa „alle Juli“. Das braucht später der Kalender.
- Die Fotos stehen nach Monaten, neueste oben, „ohne Datum“ am Ende. 50.000 Fotos müssen flüssig rollen,
  eine Suche antwortet in höchstens 0,3 Sekunden.
- Die große Ansicht zeigt Datum, Satz, Stichwörter, Namen und den Dateipfad oder die Tour (mit Sprung
  dorthin). „Im Ordner zeigen“ öffnet den Dateimanager. Ist die SSD weg, bleibt die Vorschau mit Hinweis.
- Ein Klick auf eine Person zeigt ihre Fotos.
- In Touren und beim Austauschen im Buch findet die Suche auch Namen, und die große Fotoansicht zeigt sie.

## Speichern

- Eine eigene Datenbank `photos.sqlite` im Datenordner nimmt Ordner, Fotos, Beschreibungen, Gesichter und
  Personen auf, auch die Gesichter der Tourenfotos. Gründe: Bei 60.000 Gesichtern wächst sie auf weit über
  100 MB, während die Tourendatenbank klein und schnell gesichert bleibt; die Tourendatenbank behält Schema 18,
  und eine ältere Base oder Trail kann sie weiter öffnen.
- Die Beschreibungen der Tourenfotos bleiben, wo sie sind. Wird ein Tourenfoto endgültig gelöscht,
  verschwinden auch seine Gesichter.
- Vorschauen liegen als Dateien im Datenordner und lassen sich jederzeit neu machen (etwa 1 GB bei 30.000 Fotos).
- Alles gehört wie Touren zu einem Konto; ohne Konto gilt es für dieses Gerät. Ein Konto sieht nichts vom anderen.
  Beim Anmelden lässt es sich wie Touren ins Konto übernehmen; werden beim Abmelden die Daten des Kontos vom Gerät
  entfernt, gehören Ordnereinträge, Personen und Abdrücke dazu, und der Dialog nennt sie. Bricht das zwischen
  beiden Datenbanken ab, holt der nächste Start den Rest nach. *(Vorschlag)*
- `photos.sqlite` gehört ins Backup, weil die Namen Handarbeit sind. `docs/BASE.md` sagt es.

## In zwei Etappen

1. **Fotoordner:** Ordner, Einlesen, Bereich „Fotos“ mit Suche, Beschreiben. Danach prüft der Nutzer.
2. **Personen:** Gesichtsmodell, Gruppen, Namen, Suche nach Namen, auch in Touren und Buch. Danach prüft der Nutzer.

Das Beschreiben aller Fotos kann nach Etappe 1 oder 2 laufen; wiederholt werden muss es in keinem Fall.

## Prüfen

- Tests mit erfundenen Ordnern: Umbenennen, Verschieben, doppelte Dateien, fehlende SSD, leerer Einhängepunkt,
  kaputte Dateien, Umlaute und sehr lange Pfade, Verknüpfungen im Kreis, keine Leserechte.
- Ein Test vergleicht den Fotoordner vor und nach allen Vorgängen Byte für Byte und mit Änderungszeiten.
- Gesichter: Zuordnen und Gruppieren mit erfundenen Zahlenreihen. Fotos echter Menschen kommen nicht ins
  öffentliche Repo.
- Leistung mit 50.000 erfundenen Einträgen.
- Selbsttest im Fenster mit echten Maus- und Tastatureingaben.
- Probe auf Kopien echter Fotos des Nutzers, vor allem Kinder über mehrere Jahre, um die Grenzen einzustellen.

## Daten der Probe

- AuraFace v1, Datei `glintr100.onnx` aus `fal/AuraFace-v1` bei Hugging Face, laut Modellkarte Apache-2.0,
  Fassung `af6d057c9b0ec4071d4c49c80e3539258798b609`, SHA-256 `a7933ea5330113b01c9b60351d8f4c33003f145d8470ac5f0e52ee2effe25c60`. Andere Dateien des Pakets (der Gesichtsfinder stammt von InsightFace)
  werden nicht benutzt.
- YuNet `face_detection_yunet_2023mar.onnx` aus `opencv_zoo`, MIT, SHA-256 `8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4`.
- Finden: Foto aufrecht, längere Seite höchstens 1600 Pixel, Schwelle 0,6, Überlappung 0,3.
- Ausrichten: die fünf Punkte von YuNet auf die üblichen ArcFace-Punkte in 112 × 112 Pixeln
  (`FaceRecognizerSF::alignCrop` in OpenCV), geschnitten aus dem Foto mit längerer Seite 2400.
- Abdruck: RGB, `(Wert − 127,5) / 127,5`, Reihenfolge Kanal–Zeile–Spalte, Ergebnis auf Länge 1. Ähnlichkeit ist
  das Skalarprodukt.
- Skripte, Kopien der Fotos und Abdrücke zum Vergleichen liegen bis zum Ende der Etappe 2 nur auf dem Rechner
  des Nutzers (`probe-personen` neben den App-Daten). „Gleiche Abdrücke“ heißt: Ähnlichkeit zu diesen
  mindestens 0,99.

## Was dem Bauenden bleibt

- Womit die Gesichtsmodelle in Rust laufen, ist gemessen (29.12.2026): reines Rust mit `tract-onnx` 0.23.12
  (MIT/Apache-2.0). Auf einem Kern 0,21 s je Abdruck, Ähnlichkeit zu denen der Probe mindestens 0,9999994; YuNet
  0,13 s für 1600 × 1216 Pixel, alle 38 Gesichter des vollsten Fotos gefunden.
- Wie Gruppen berechnet und beim Dazukommen neuer Fotos ergänzt werden.
- Aufteilung der Tabellen und Dateien, Größe der Vorschauen, genaue Form der Abdrücke auf der Platte.
