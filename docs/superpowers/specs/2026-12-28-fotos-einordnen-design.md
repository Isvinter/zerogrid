# Fotos einordnen und finden, Anweisungen beim Neuschreiben

Stand: 2026-12-28 · Entwurf, Weg B vom Nutzer gewählt

## Worum es geht

Der Nutzer benutzt die Fotobücher und möchte dem Modell sagen können, was es anders machen soll
(„lass x weg, beschreib dafür y“). Beim Austauschen eines Fotos möchte er nach etwas suchen können
(Landschaft, Menschen, Gipfelkreuz), ohne dass jedes Mal ein Modell alle Bilder ansieht. Dafür ordnet
Base jedes Foto einmal ein und speichert das Ergebnis in der Datenbank beim Foto. Bei kleinen Touren ist
das bequem, bei Büchern über ganze Urlaube und beim Jahresrückblick wird es nötig.

## Ziele

- Beim Neuschreiben eines Textes ein freiwilliges Feld „Was soll anders werden?“.
- Je Foto in der Datenbank: Art, Zahl der deutlich sichtbaren Menschen, 4 bis 8 Stichwörter, ein kurzer Satz.
- Einordnen auf Knopfdruck in der Tourenansicht (eine Tour) und in den Einstellungen (alle Fotos), dazu
  von selbst nach dem Erstellen eines Buchs für dessen Touren. Im Hintergrund, mit Fortschritt, anhaltbar.
- Suchen und Filtern: in der Tour (Reiter „Fotos“), über alle Touren, beim Austauschen im Buch.
- Die Suche fragt nie ein Modell und antwortet sofort.

## Nicht-Ziele

- Personen mit Namen erkennen (eigenes Vorhaben, siehe „Für später“).
- Suche in ganzen Sätzen oder nach Bedeutung; gesucht wird nach Wörtern.
- Einordnung von Hand ändern.
- Fotos von Flügen einordnen, Einordnung in Trail zeigen oder abgleichen.
- Die Auswahl der Fotos für ein Buch ändern: Sie bewertet weiter selbst.

## Was auf keinen Fall passieren darf

- Ein Foto verlässt den Rechner. Es gelten die Regeln der Fotobücher: nur Ollama auf diesem Rechner.
- Das Einordnen verändert ein Foto, eine Tour oder deren Stand für den Abgleich.
- Ein Konto sieht oder findet Fotos eines anderen.
- Ein laufendes Einordnen hält ein Buch, einen neuen Text oder das Schließen von Base auf.
- Stichwörter, Sätze oder Suchwörter stehen im Log.

## Wege, die zur Wahl standen

- *A – nur die Art des Fotos:* schnell, aber nur fünf Filter, und für mehr müssten später alle Fotos
  noch einmal durchs Modell.
- *B – Art, Stichwörter und ein Satz (gewählt):* eine Anfrage je Foto. Probe vom 28.12.2026 mit
  `gemma4:31b` und 24 Fotos: 24 von 24 Antworten brauchbar, im Mittel 1,5 s je Foto, das erste 10,5 s.
  Gebäude landeten bei „Sonstiges“, deshalb gibt es hier zusätzlich die Art „Bauwerk“.
- *C – Suche nach Bedeutung mit einem weiteren Modell:* findet auch Umschreibungen, braucht aber ein
  Modell mehr und bei jeder Suche dessen Hilfe. Kann später dazukommen.

## Anweisung beim Neuschreiben

Unter dem Text, über „Neu schreiben lassen“, steht das Feld „Was soll anders werden?“ (höchstens 300
Zeichen, darf leer sein). Der Vorschlag wird wie bisher erst mit „Übernehmen“ zum Text.

- Die Anweisung ist ein Wunsch des Nutzers, anders als das Material (Notizen), das keine Anweisung ist.
- Namen und Zahlen aus der Anweisung darf das Modell verwenden, sie gelten als Angabe des Nutzers.
- Länge und sachlicher Ton bleiben. Was weder im Material noch auf dem Foto noch in der Anweisung
  steht, wird weiterhin nicht erfunden.
- Die Anweisung bleibt im Feld, bis eine andere Stelle gewählt wird. Sie wird nicht gespeichert.

## Einordnen

Art: Landschaft, Menschen, Unterkunft, Bauwerk, Detail oder Sonstiges. Benutzt wird das Modell, das für
Bücher Fotos bewertet; kann es nicht schreiben, das Modell für die Texte.

- Eingeordnet wird, was noch keine Einordnung hat und dessen Datei da ist. Eine unbrauchbare Antwort lässt
  das Foto ohne Einordnung; der nächste Lauf versucht es wieder.
- Es läuft höchstens ein Lauf. Wird ein Buch gemacht oder ein Text geschrieben, wartet er zwischen zwei
  Fotos. Nach „Anhalten“, Schließen, Absturz oder Kontowechsel bleibt Erledigtes erhalten.
- Nach dem Erstellen eines Buchs mit Modell beginnt der Lauf für dessen Touren von selbst.

## Oberfläche

```text
Touren › Reiter „Fotos (24)“
┌────────────────────────────────────────────┐
│ [ Suchen: gipfelkreuz          ]  ☐ alle Touren
│ Alle · Landschaft · Menschen · Unterkunft · Bauwerk · Detail
│ 6 von 24 · 3 noch nicht eingeordnet  [Einordnen]
│ ▢ ▢ ▢ ▢ ▢ ▢                                │
└────────────────────────────────────────────┘
```

- Ohne eine einzige Einordnung steht dort nur „Fotos einordnen“, keine leere Suche.
- „Menschen“ zeigt Fotos der Art Menschen und alle, auf denen jemand deutlich zu sehen ist.
- „alle Touren“ zeigt Treffer aller Touren mit Tourname und Datum; ein Klick öffnet Tour und Foto.
- Die große Fotoansicht zeigt Satz und Stichwörter.
- Einstellungen → Kreativ: „Fotos einordnen: 312 von 380“ mit Knopf für alle, Fortschritt, „Anhalten“.
- Im Buch bei „Anderes Foto“ dasselbe Suchfeld und dieselben Arten über den Kacheln. Zur Wahl stehen wie
  bisher die Fotos dieses Tages. Fehlt die Einordnung einiger, sagt es eine Zeile mit „Einordnen“.

Suche: Groß- und Kleinschreibung, Umlaute und einfache Mehrzahl spielen keine Rolle; „berg“ findet auch
„Bergbahn“ und „Eisberg“. Mehrere Wörter müssen alle vorkommen.

## Speichern

Neue Tabelle `photo_labels` in der Datenbank (Schema 18), eine Zeile je Foto, verknüpft mit
`track_media`: Art, Zahl der Menschen, Stichwörter, Satz, Modell, Fassung der Anfrage, Zeit. Sie gehört
nicht zum Abgleich und verschwindet mit dem endgültig gelöschten Foto. Eine eigene Tabelle statt neuer
Spalten, damit das Einordnen den Stand der Fotos für den Abgleich nicht berührt.

Nach dem ersten Start mit Schema 18 kann ein älteres Base die Datenbank nicht mehr öffnen.

## Für später: Personen

Der Nutzer möchte Referenzbilder von Familie und Freunden hinterlegen, die das Modell beim Einordnen als
Beispiele mitbekommt; die Namen sollen beim Foto stehen, daraus eine Teilnehmerliste für Urlaube und
Gruppen entstehen. Dafür kommen dann eigene Tabellen dazu (Personen, ihre Referenzbilder, wer auf welchem
Foto ist). Vorbereitet ist: ein Foto hat eine feste Kennung, die Zahl der Menschen sagt, welche Fotos
überhaupt angesehen werden müssen, und die Fassung der Anfrage, welche neu einzuordnen sind.
