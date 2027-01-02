# Kommandozeile

Werkzeuge von [ZeroGrid](../README.md) ohne Fenster, zum Auswerten, Bauen und Testen.

```sh
cargo run --release -p track-cli -- stats tour.gpx                  # Aktivität aus <type>
cargo run --release -p track-cli -- stats tour.gpx --activity mtb   # bike | longboard | mtb | hike | ski_tour
cargo run --release -p track-cli -- stats tour.gpx --json
cargo run --release -p track-cli -- stats tour.gpx --set ele_threshold_m=5   # Parameter überschreiben
cargo run --release -p track-cli -- record tour.gpx --db test.sqlite         # GPX in eine Datenbank aufzeichnen
```

Eine Sportart in allen Touren eines Kontos einmalig umstellen (etwa „Rad“ auf „Longboard“; nur
Abschnitte dieser Sportart, keine Pausen, keine Flüge; eine Tour, deren Name auf die alte
Sportart endet wie „2026-12-09 13:24 Rad“, heißt danach nach der neuen). Vorher alle Geräte abgleichen, Base
schließen und den Datenordner sichern; alle Geräte brauchen eine Version, die die neue Sportart
kennt, bevor Base wieder abgleicht. Ohne `--apply` listet der Lauf nur auf:

```sh
cargo run -p core-app --example retag_activity -- ~/.local/share/de.zeibig.zerogrid.base/outdoor.sqlite bike longboard --login <name>
cargo run -p core-app --example retag_activity -- ~/.local/share/de.zeibig.zerogrid.base/outdoor.sqlite bike longboard --login <name> --apply
```

**Touren senden ohne iPhone:** Zwei Testprogramme aus `crates/core-share` ersetzen Trail und Base.
Beide arbeiten nur in einem Ordner, den man angibt; nimm dafür immer einen neuen Ordner aus
`mktemp -d`, nie den Datenordner von Base.

- `share-serve --data <ordner> --port <port> --pair` ist eine Base ohne Oberfläche. Es gibt
  `serving <adresse>` und `pair <code>` aus, wartet dann und nimmt Touren an. **Der Code enthält den
  Schlüssel und gilt einmal und 10 Minuten.** Die Adresse im Code ist `127.0.0.1`: Er taugt für
  `tour-send` auf demselben Rechner, nicht für ein echtes iPhone. Der Server lauscht auf allen
  Schnittstellen, also nicht in fremden Netzen laufen lassen.
- `tour-send --data <ordner>` ist ein „iPhone“ mit eigenem Ordner. `--pair <code>` koppelt; besser
  steht der Code in `ZEROGRID_PAIR_CODE`, dann taucht der Schlüssel nicht in der Liste der Prozesse
  auf (jeder Aufruf mit dem Code koppelt neu). `--import <tour.zip>` legt eine Tour im Ordner des
  „iPhone“ an, `--send-all` sendet alle Touren, die für das Sammelsenden zählen, und
  `--stop-after <bytes>` hält an, sobald Base so viele Bytes bestätigt hat. Ein zweiter Aufruf setzt
  das Unterbrochene fort. Ein leerer `--data`-Wert wird bei beiden Programmen abgelehnt, bevor etwas
  angelegt wird.
- `tour-send --data <ordner> --sky` ist stattdessen ein „Sky“ und sendet IGC-Dateien; sein Ordner ist
  `<ordner>/sky`. `--flight <datei.igc>` (mehrmals möglich) sendet die Dateien einzeln, mit
  `--send-all` alle zusammen als Sammelsenden; `--pair`, der Code in `ZEROGRID_PAIR_CODE` und
  `--stop-after` gelten wie oben, `--import` nicht; `--send-all` braucht mindestens ein `--flight`.
  Je Datei steht `<name>: <status>` da, bei einem Fehler mit seinem Code in Klammern. Eine Datei, die
  fehlt oder keine normale Datei ist, wird nicht gesendet und steht als `<name>: not_sent (flight_file)`
  da. Nach einem Halt (`--stop-after`) oder einem Fehler wird keine weitere Datei gesendet. Nimm nur
  erfundene IGC-Dateien.

Beide Terminals starten im Projektordner (der Pfad der ZIP ist relativ). Jedes legt seinen eigenen
Ordner an und löscht ihn am Ende; ohne gesetzte Variable bricht der Befehl ab, bevor ein Programm
startet. Jeder Block unten ist ein Schritt, wird für sich kopiert (ohne den Text drumherum) und lässt sich als
Ganzes einfügen; Erklärungen stehen zwischen den Blöcken, weil Kommentare in einer interaktiven zsh nicht
gelten. Wer von vorn beginnt, führt zuerst die Blöcke „am Ende“ aus; sonst bleibt der alte Ordner, in dem
der Schlüssel liegt, auf der Platte. Läuft ein Block nach dem Einfügen nicht los, einmal Enter drücken
(nicht bei der Frage nach dem Code).

**Terminal 1 (Base).** Dieser Block legt den Ordner an und startet den Server. Er läuft im Vordergrund und
zeigt `serving …` und `pair …`:

```sh
ZEROGRID_TEST_BASE_DIR=$(mktemp -d)
cargo run --release -p core-share --bin share-serve -- --data "${ZEROGRID_TEST_BASE_DIR:?}" --port 18765 --pair
```

Strg-C beendet den Server. Erst danach, am Ende, den Ordner löschen (ein Befehl, der während des Servers
schon eingefügt wäre, ginge mit Strg-C verloren):

```sh
rm -rf "${ZEROGRID_TEST_BASE_DIR:?}"
unset ZEROGRID_TEST_BASE_DIR
```

**Terminal 2 („iPhone“).** Zuerst der Ordner:

```sh
ZEROGRID_TEST_PHONE_DIR=$(mktemp -d)
```

Dann koppeln und senden. Dieser Block prüft zuerst den Ordner und fragt dann nach dem Code. Erst wenn die
Zeile „Code einfügen, dann Enter …“ dasteht, den Code aus der Zeile `pair …` von Terminal 1 kopieren,
einfügen und Enter drücken; er wird nicht angezeigt. `--stop-after 1` hält an, sobald Base ein Byte
bestätigt hat:

```sh
(
  : "${ZEROGRID_TEST_PHONE_DIR:?}"
  printf 'Code einfügen, dann Enter (er wird nicht angezeigt): '
  read -r -s ZEROGRID_PAIR_CODE
  echo
  export ZEROGRID_PAIR_CODE
  cargo run --release -p core-share --bin tour-send -- --data "${ZEROGRID_TEST_PHONE_DIR:?}" \
    --import fixtures/tours/zugspitze-mini.zip --send-all --stop-after 1
)
```

Der Block läuft in einer Subshell `( … )`: Der Code steht nur dort in der Variablen. Er kommt weder in die
Befehlsliste (History) noch in die Argumentliste der Prozesse; solange die Programme laufen, steht er in
deren Umgebung, und derselbe Benutzer kann ihn dort lesen (`ps e`, `/proc/<pid>/environ`). Wenn die
Subshell endet, auch mit Strg-C, ist er weg; ein `unset` braucht es nicht. Jeder Aufruf mit dem Code koppelt
neu, deshalb bekommt der zweite Aufruf ihn nicht.

Ein zweiter Aufruf setzt das Unterbrochene fort:

```sh
cargo run --release -p core-share --bin tour-send -- --data "${ZEROGRID_TEST_PHONE_DIR:?}" --send-all
```

Am Ende den Ordner löschen:

```sh
rm -rf "${ZEROGRID_TEST_PHONE_DIR:?}"
unset ZEROGRID_TEST_PHONE_DIR
```

Statt `share-serve` lässt sich auch Base selbst nehmen
(`OUTDOOR_DATA_DIR=$(mktemp -d)`, „Einstellungen → Verbindungen → Gerät verbinden“, mit
`OUTDOOR_PAIR_CODE_COPY=1` auch „Code kopieren“).

**Anrufe ohne iPhone:** `call-cli` ist ein Gerät, das anruft und angerufen wird, für den echten Server
oder einen Testserver mit [`[calls]`](SERVER.md#anrufe). Es überträgt keinen Ton: Hört man nichts, ist
das richtig. Ein Gespräch geht nur zwischen zwei `call-cli`, nicht mit einer App. Je Konto braucht es
einen eigenen, neuen Ordner; darin liegt danach der Zugang des Geräts.

```sh
cargo run --release -p call-cli -- --data ~/call-cli/alex login 192.0.2.45:8770 alex   # fragt nach dem Passwort
cargo run --release -p call-cli -- --data ~/call-cli/alex call Kim --seconds 10
cargo run --release -p call-cli -- --data ~/call-cli/kim wait --accept
cargo run --release -p call-cli -- --data ~/call-cli/alex logout
```

- `login <Adresse> <Login>` meldet ein Gerät `call-cli` an. Das Passwort wird abgefragt und nicht
  angezeigt; als Argument nimmt das Programm es nicht an, dort stünde es in der Befehlsliste.
  Nach einem Abbruch mit Strg-C an dieser Stelle zeigt `stty sane` Getipptes wieder an.
- `call <Anzeigename>` ruft an und legt `--seconds` Sekunden nach dem Annehmen auf (sonst 10).
- `wait` wartet höchstens `--seconds` Sekunden auf einen Anruf (sonst 120). `--accept` nimmt ihn an und
  bleibt, bis die Gegenseite auflegt; `--decline` lehnt ab; `--ignore` (auch ohne Angabe) lässt es
  klingeln.
- `logout` meldet das Gerät ab und entfernt das Konto aus dem Ordner. Am Server und auf den anderen
  Geräten bleibt alles.

Jede Änderung ist eine Zeile mit Uhrzeit: `calling`, `ringing`, `incoming: <Name>`, `connecting`,
`talking`, `reconnecting`, `over: <Grund>`. Die letzte ist die Zeile in der Unterhaltung, z. B.
`line: answered, 10 s`. Dafür gleicht das Programm das Konto ab; bei einem Konto mit vielen Touren lädt
es dabei auch einen Teil davon in seinen Ordner. Der Exit-Code ist 1, wenn niemand anrief, kein Anruf
zustande kam oder die Zeile ausblieb.

## Fotobuch

`book-cli` macht aus Fotos ein Buch als PDF, im Format A4 quer. Es wählt die Fotos selbst aus und
verteilt sie auf die Seiten. Deine Fotos werden dabei nur gelesen, nie geändert.

Alle Befehle gibst du im Projektordner ein. Der erste Aufruf dauert einige Minuten, weil das Programm
erst gebaut wird. Es braucht `ffmpeg`:

```sh
sudo apt install ffmpeg
```

Ohne ein Modell druckt es von den Notizen je Tag höchstens eine als Zitat: die erste mit höchstens 160
Zeichen, und nur, wenn auf der Seite Platz dafür ist. Wie viele Notizen fehlen, sagt es am Ende.

**Aus einem Ordner mit Fotos.** Fotos nimmt es als JPEG (`.jpg`, `.jpeg`), PNG (`.png`), HEIC (`.heic`,
`.heif`) und WebP (`.webp`). Andere Bilder, etwa `.dng` oder `.tif`, und Videos lässt es weg und nennt am
Ende ihre Zahl. Liegen GPX-Dateien (`.gpx`) oder Textnotizen (`.txt`) im selben Ordner, liest es sie mit.
Beginnt der Name einer Notiz mit einem Datum, etwa `2013-07-13 abend.txt`, gehört sie zu diesem Tag.
Unterordner zählen nicht mit. Hier heißt der Ordner `Sommer`, das PDF liegt
danach auf dem Schreibtisch:

```sh
cargo run --release -p book-cli -- folder ~/Bilder/Sommer -o ~/Schreibtisch/sommer.pdf
```

**Aus Touren in Base.** Das Programm arbeitet nur mit einer **Kopie** des Datenordners. Den Ordner, mit
dem Base selbst arbeitet, lehnt es ab.

1. Base beenden. Sonst kann die Kopie unvollständig sein.
2. Die Datenbank und die Fotos kopieren. Mehr braucht es nicht. Den Block als Ganzes einfügen; der
   Ordner `~/base-kopie` darf vorher nicht da sein, sonst passiert nichts:

   ```sh
   mkdir ~/base-kopie &&
   cp ~/.local/share/de.zeibig.zerogrid.base/outdoor.sqlite* ~/base-kopie/ &&
   cp -r ~/.local/share/de.zeibig.zerogrid.base/media ~/base-kopie/
   ```

   Der Stern nimmt auch `outdoor.sqlite-wal` und `outdoor.sqlite-shm` mit, falls es sie gibt.
3. Base darf jetzt wieder laufen. Die Touren anzeigen lassen, mit ID, Datum, Name und Zahl der Fotos:

   ```sh
   cargo run --release -p book-cli -- tours --data ~/base-kopie --list
   ```

   Gibt es in Base Konten, nennt das Programm sie. Dann gehört das Konto dazu, hier und in Schritt 4:

   ```sh
   cargo run --release -p book-cli -- tours --data ~/base-kopie --login alex --list
   ```
4. Das Buch machen. Statt des Namens geht auch die ID; mehrere Touren nennst du mit mehreren `--tour`:

   ```sh
   cargo run --release -p book-cli -- tours --data ~/base-kopie --tour "Über den Grat" -o ~/Schreibtisch/grat.pdf
   ```
5. Wenn du die Kopie nicht mehr brauchst, löschen. Der Befehl fragt nicht nach:

   ```sh
   rm -r ~/base-kopie
   ```

Das Programm kann die Datenbank **der Kopie** beim Öffnen auf einen neueren Stand bringen. Spiele die
Kopie deshalb nicht in Base zurück; sie ist kein Backup. Es gleicht nichts mit dem Server ab. Flüge
nimmt es nicht. Sprachnotizen kommen nur mit, wenn Base sie schon in Text umgewandelt hat. Aufstieg
und Höhen im Buch sind die aufgezeichneten; die Werte „aus dem Geländemodell“, die Base zusätzlich
zeigt, stehen nicht darin.

Beide Aufrufe kennen diese Angaben:

| Angabe | Wirkung |
|---|---|
| `--amount kurz` | höchstens 4 Fotos je Tag; `normal` (ohne Angabe) sind 8, `viel` sind 15 |
| `--title "Mein Sommer"` | eigener Titel |
| `--print` | zum Drucken: 3 mm Beschnitt, Fotos bis 300 dpi |
| `--force` | ersetzt ein PDF, das es schon gibt |
| `--png ~/seiten` | schreibt jede Seite auch als Bild; der Ordner muss neu oder leer sein |
| `--keep ~/buch` | behält `book.json`, im Unterordner `photos` die verkleinerten Kopien der Fotos und, wenn ein Modell bewertet hat, `judgements.json`; der Ordner muss neu, leer oder von einem abgebrochenen Aufruf sein: Dann macht derselbe Aufruf dort weiter und nimmt nur Fotos neu vor, deren Datei sich geändert hat |
| `--other-days` | nur bei `tours`: nimmt auch Fotos von Tagen mit, an denen die Tour nicht war |

Dazu kommen die Angaben unter „Mit einem Modell“.

Am Ende nennt das Programm die Seitenzahl, was nicht im Buch ist und welche Fotos für einen guten Druck
zu grob sind. Ein Foto, das sich nicht lesen lässt, hält das Buch nicht auf. Geht etwas schief, steht der
Grund hinter „Fehler:“, und es entsteht kein PDF.

**Was draußen bleibt.** Fotos, deren Stichworte in Base von Nacktem, Unterwäsche, Wunden oder Ähnlichem sprechen,
und Fotos von Buchseiten kommen nie ins Buch. Mit einem Modell bleiben auch die draußen, die es für ungeeignet
hält, etwa Bildschirmfotos, und die, zu denen es keine brauchbare Antwort gibt; ebenso alles, was kurz davor oder
danach fast dasselbe zeigt. Wer mit `--keep` oder `--work` ohne Modell weitermacht, bekommt sie auch nicht zurück; erst
ein neuer Ordner beginnt von vorn. Das gilt auch für Kalender und Rückblick, und am Ende steht da, wie viele es
sind. Ohne Modell kann das Programm nur nach den Stichworten gehen. Es sagt dann, wie viele Fotos ohne Stichworte
niemand geprüft hat: **Sieh sie dir an, bevor du etwas weitergibst.**

### Mit einem Modell

Ein Modell in [Ollama](https://ollama.com) kann die Fotos bewerten, damit die besseren ins Buch kommen,
und Unterschriften, Tagestexte, Zitate aus den Notizen und einen Titel schreiben. Ohne die Angaben unten
fragt das Programm kein Modell.

**Alles bleibt auf diesem Rechner.** Fotos und Notizen gehen nur an Ollama auf demselben Rechner. Eine
Adresse im Netz lehnt das Programm ab, ebenso Modelle, die Ollama ins Netz weiterreicht (`…-cloud` und
`…:cloud`).

Zuerst nachsehen, welche Modelle da sind und was jedes kann:

```sh
cargo run --release -p book-cli -- models
```

Die Ausgabe sieht zum Beispiel so aus:

```text
gemma4:31b   19,9 GB  bewerten, Unterschriften, Texte
clef-flash   10,0 GB  bewerten
```

Fehlt ein Modell, holt es Ollama aus dem Netz:

```sh
ollama pull gemma4:31b
```

Ein Buch, bei dem ein Modell alles macht:

```sh
cargo run --release -p book-cli -- folder ~/Bilder/Sommer -o ~/Schreibtisch/sommer.pdf --model gemma4:31b
```

Jede Aufgabe kann auch ein eigenes Modell haben. Hier bewertet `clef-flash`, den Rest macht `gemma4:31b`:

```sh
cargo run --release -p book-cli -- folder ~/Bilder/Sommer -o ~/Schreibtisch/sommer.pdf --judge-model clef-flash --model gemma4:31b
```

Empfohlen, weil sie im Vergleich am besten abschnitten: `gemma4:31b` zum Bewerten und `muse-glimmer-1.5`
zum Schreiben:

```sh
cargo run --release -p book-cli -- folder ~/Bilder/Sommer -o ~/Schreibtisch/sommer.pdf --judge-model gemma4:31b --model muse-glimmer-1.5
```

Wer Fotos bewerten lässt, bekommt mehr mit Menschen: Sie haben Vorrang vor Landschaften.

Bei `tours` gelten dieselben Angaben:

| Angabe | Wirkung |
|---|---|
| `--model gemma4:31b` | ein Modell für alles |
| `--judge-model clef-flash` | bewertet die Fotos; geht vor `--model` |
| `--caption-model gemma4:31b` | schreibt die Unterschriften der Fotos; geht vor `--model` |
| `--text-model gemma4:31b` | schreibt Tagestexte, Zitate und den Titel; geht vor `--model` |
| `--temperature 0.7` | wie frei geschrieben wird, von 0 bis 2; ohne Angabe 0.5, bei Unterschriften 0.2. Mehr klingt lebendiger, geht aber öfter daneben. Fürs Bewerten gilt es nicht |
| `--ollama http://127.0.0.1:11434` | Adresse von Ollama auf diesem Rechner; nur nötig, wenn es woanders lauscht |

Wer nur einen Teil angibt, bekommt nur diesen: Mit `--judge-model` allein wählt das Modell die Fotos mit
aus, schreibt aber nichts. Ein Modell, das immer nachdenkt, kann nicht bewerten, aber schreiben. Ein Titel
wird nur geschrieben, wenn es keinen gibt: weder mit `--title` noch durch den Namen des Ordners oder der
einzigen Tour.

Aus den Notizen werden je Tag bis zu zwei geglättete Zitate, auch aus langen. Das zweite steht nur an
einem Tag im Buch, der eine zweite Doppelseite hat und auf ihr ein Querformat im Verhältnis 4:3 allein auf
einer Seite. Die Notizen selbst ändert das Programm nie.

**Lies die Texte, bevor du das Buch drucken lässt.** Das Programm prüft nur weniges:

- ob eine Zahl in den Angaben oder Notizen vorkommt, aber nicht, ob sie dort dasselbe bedeutet: Aus 12
  Kilometern können 12 Kühe werden,
- eine kleine Zahl von Gefühlen, etwa „müde“ oder „herrlich“, dazu „steil“ und „anstrengend“,
- die Länge,
- ob eine Unterschrift von „Person“, „Mann“, „Wanderer“ und Ähnlichem spricht,
- wie nah ein Zitat an der Notiz bleibt.

Es prüft **nicht**, ob Orte, Namen, Wetter und Gründe stimmen und ob ein Foto wirklich zeigt, was darunter
steht. Das kann ein Modell erfinden, und dann steht es so im Buch.

Was auch beim zweiten Versuch nicht passt, bleibt schlicht. Fällt Ollama aus, während es schreibt, entsteht das
Buch trotzdem. Fällt es aus, während es Fotos bewertet, hört das Programm auf: Niemand wüsste, was von den übrigen
nicht ins Buch gehört. Mit `--keep` bleibt, was fertig ist, und derselbe Aufruf macht damit weiter. Kalender und
Rückblick halten es genauso, mit `--work`.
Am Ende steht, was schlicht geblieben ist und warum. Der Anfang kann etwas dauern, weil Ollama das Modell
erst lädt; so lange steht „0 von …“ da.

**Modelle vergleichen.** Dasselbe Buch zweimal machen, jedes Mal mit einem anderen Modell und einem
eigenen Ordner für `--keep`. Die Ordner dürfen vorher nicht da sein:

```sh
cargo run --release -p book-cli -- folder ~/Bilder/Sommer -o ~/Schreibtisch/sommer-a.pdf --keep ~/vergleich-a --model gemma4:31b
cargo run --release -p book-cli -- folder ~/Bilder/Sommer -o ~/Schreibtisch/sommer-b.pdf --keep ~/vergleich-b --judge-model clef-flash --model qwen4:35b
```

Danach die beiden PDFs nebeneinander ansehen. In jedem der Ordner liegt außerdem `judgements.json`, wenn
ein Modell bewertet hat. Darin steht zu jedem Foto:

| Eintrag | Bedeutung |
|---|---|
| `id` | Kennung; so heißt auch die Kopie im Unterordner `photos` |
| `file` | Name der Datei |
| `mark` | Note von 1 (unbrauchbar) bis 9 (herausragend) |
| `kind` | was es zeigt: `Landscape`, `People`, `Lodging` (Unterkunft), `Detail`, `Other`, `Unsuitable` (ungeeignet) |
| `rank` | Platz im ganzen Buch, von 0 (schlechteste Note) bis 1 (beste) |
| `chosen` | ob es im Buch ist |

Ohne Note steht `null` da: Von fast gleichen Fotos kurz nacheinander wird nur das schärfste bewertet, und
manchmal gibt das Modell keine brauchbare Antwort; dann ist das Foto nicht im Buch. Verschiedene Modelle sind verschieden streng; vergleiche
deshalb eher `rank` als `mark`. Die Unterschriften und Texte stehen in `book.json`.

## Fotokalender

`book-cli calendar` macht aus einem Ordner mit Fotos einen Wandkalender als PDF, A4 quer: Deckblatt und zwölf
Monatsblätter. Die Fotos liest es nur, es ändert nichts im Ordner. Auch dieser Befehl braucht `ffmpeg` (siehe
[Fotobuch](#fotobuch)).

```sh
cargo run --release -p book-cli -- calendar ~/Bilder/Familie --begin 2028-01 --land bayern -o ~/Schreibtisch/kalender.pdf
```

Auf jedes Blatt kommen Fotos dieses Monats, gleich aus welchem Jahr. Es zählt das Aufnahmedatum in der Datei; Fotos
ohne Datum fehlen im Kalender, und das Programm sagt, wie viele es sind. Unterordner zählen nicht mit. Gibt es für
einen Monat kein Foto, nimmt es eines aus den Monaten daneben.

Bilder in anderen Formaten, etwa RAW-Dateien, und Videos kommen nicht in den Kalender; auch das sagt das Programm. In
den Ordner mit den Fotos schreibt es nie: PDF, Blätter und Arbeitsordner müssen woanders liegen.

Ohne weitere Angabe bewertet `gemma4:31b` in Ollama höchstens 150 der Fotos (siehe [Mit einem
Modell](#mit-einem-modell)). Mit `--plain` geht es ohne Modell; dann zählt nur, was sich messen lässt, etwa die
Schärfe.

| Angabe | Wirkung |
|---|---|
| `--begin 2028-07` | der erste Monat; der Kalender hat immer zwölf |
| `--land nordrhein-westfalen` | Bundesland für die Feiertage; ohne Angabe stehen keine im Kalender |
| `--days ~/tage.json` | Geburtstage und eigene Tage, siehe unten |
| `--faces ~/auraface.onnx` | sucht Gesichter, siehe unten |
| `--person 1` | diese Person soll vorkommen; mehrmals möglich, nur mit `--faces` |
| `--sheets ~/blaetter` | schreibt jedes Blatt auch als Bild; der Ordner muss neu oder leer sein |
| `--work ~/kalender-arbeit` | behält, was fertig ist; ein zweiter Aufruf macht damit weiter |
| `--force` | ersetzt ein PDF, das es schon gibt |
| `--model mistral-small3.2` | ein anderes Modell für die Bewertung |
| `--plain` | fragt kein Modell |
| `--ollama http://127.0.0.1:11434` | Adresse von Ollama auf diesem Rechner; nur nötig, wenn es woanders lauscht |

Am Ende stehen da: was fehlt, welche Blätter Fotos unter 150 dpi haben, welche Eintragungen nicht in die Leiste
passen und wie lange jeder Schritt gedauert hat.

**Gesichter.** Mit `--faces` und der Datei des Modells AuraFace sucht das Programm auf allen Fotos nach Gesichtern und
schneidet sie im Kalender möglichst nicht an. Base lädt dieses Modell, wenn man dort die Gesichtserkennung einschaltet;
es liegt danach unter `~/.local/share/de.zeibig.zerogrid.base/models/auraface-v1.onnx`. Das Programm liest die Datei
nur. Gesichter, die zusammengehören, bekommen eine Nummer, die Person mit den meisten Gesichtern die 1:

```text
Personen auf den Fotos, zu wählen mit --person <Nummer>:
  1: 214 Gesichter
  2: 96 Gesichter
```

Wer das ist, weiß das Programm nicht. Eine Person muss auf mindestens drei Fotos sein. Solange sich im Ordner nichts
ändert, bleiben die Nummern gleich. Alles bleibt auf diesem Rechner.

**Weitermachen.** Mit `--work` bleiben die Kopien der Fotos, die gefundenen Gesichter und die Noten jedes Modells im
genannten Ordner. Ein zweiter Aufruf mit demselben Ordner sucht, kopiert und fragt nur, was noch fehlt, auch mit
anderen Personen oder einem anderen Beginn. Fotos, die das Modell nicht bewerten konnte, versucht er noch einmal. Der
Ordner muss neu, leer oder von einem früheren Aufruf sein, und Links darf er nicht enthalten. Er enthält Fotos und
Gesichtsabdrücke: Lösche ihn, wenn der Kalender fertig ist.

Ohne `--work` liegen die Kopien der Fotos in einem vorläufigen Ordner, den das Programm am Ende löscht. Brichst du es
mit Strg+C ab, bleibt dieser Ordner liegen: Er heißt `/tmp/zerogrid-kalender-…`, und du kannst ihn löschen.

**Geburtstage und eigene Tage** stehen in einer JSON-Datei, zum Beispiel `tage.json`:

```json
[
  {"text": "Emma", "month": 8, "day": 21, "kind": {"birthday": {"born": 2025}}},
  {"text": "Opa", "month": 2, "day": 29, "kind": {"birthday": {}}},
  {"text": "Hochzeitstag", "month": 5, "day": 9, "kind": "yearly"},
  {"text": "Umzug", "month": 3, "day": 1, "kind": {"once": 2028}}
]
```

| Eintrag | Bedeutung |
|---|---|
| `text` | der Name bei einem Geburtstag, sonst der Text |
| `month`, `day` | Monat und Tag als Zahlen |
| `kind` | `{"birthday": {"born": 2025}}`: Geburtstag, im Kalender „Emma wird 3“; `{"birthday": {}}`: ohne Geburtsjahr, „Geburtstag Opa“; `"yearly"`: jedes Jahr; `{"once": 2028}`: nur in diesem Jahr |

Ein Tag am 29. Februar steht in anderen Jahren am 28.

## Jahresrückblick

`book-cli rueckblick` macht aus den Touren, Flügen und Fotos eines Jahres ein Buch als PDF, A4 quer: Deckblatt, das Jahr
in Zahlen, eine Karte, Kapitel mit Fotos und ein Schluss. Auch dieser Befehl braucht `ffmpeg` (siehe
[Fotobuch](#fotobuch)) und arbeitet nur mit einer **Kopie** des Datenordners. Den Ordner, mit dem Base selbst arbeitet,
lehnt er ab. Einfacher geht es in Base selbst: Dort steht vor dem Buch eine Liste, in der sich alles ändern lässt (siehe
[Jahresrückblick in BASE.md](BASE.md#jahresrückblick)).

1. Base beenden. Sonst kann die Kopie unvollständig sein.
2. Den Datenordner kopieren, so weit der Rückblick ihn braucht: Datenbank, Fotoordner und Personen, Karten, Fotos der
   Touren. Die Karten können viele Gigabyte haben. Den Block als Ganzes einfügen; der Ordner `~/base-kopie` darf vorher
   nicht da sein, sonst passiert nichts:

   ```sh
   mkdir ~/base-kopie &&
   cp ~/.local/share/de.zeibig.zerogrid.base/outdoor.sqlite* ~/base-kopie/ &&
   cp ~/.local/share/de.zeibig.zerogrid.base/photos.sqlite* ~/base-kopie/ &&
   cp -r ~/.local/share/de.zeibig.zerogrid.base/media ~/base-kopie/ &&
   cp -r ~/.local/share/de.zeibig.zerogrid.base/regions ~/base-kopie/
   ```

   Ohne `photos.sqlite` fehlen die Fotos aus den Fotoordnern, ohne `regions` die Namen von Orten und das Relief; das
   Programm sagt es. Die Fotos aus den Fotoordnern liest es dort, wo sie liegen, und ändert sie nicht.
3. Base darf jetzt wieder laufen. Die Gliederung ansehen; das dauert nicht lange und fragt kein Modell:

   ```sh
   cargo run --release -p book-cli -- rueckblick --data ~/base-kopie --jahr 2025 --art gemischt --liste
   ```
4. Den Rückblick machen:

   ```sh
   cargo run --release -p book-cli -- rueckblick --data ~/base-kopie --jahr 2025 --art gemischt --work ~/rueckblick-arbeit -o ~/Schreibtisch/rueckblick.pdf
   ```
5. Wenn du die Kopie und den Arbeitsordner nicht mehr brauchst, löschen. Der Befehl fragt nicht nach:

   ```sh
   rm -r ~/base-kopie ~/rueckblick-arbeit
   ```

Das Programm kann die Datenbanken **der Kopie** beim Öffnen auf einen neueren Stand bringen. Spiele die Kopie deshalb
nicht in Base zurück; sie ist kein Backup. Sonst schreibt es weder in die Kopie noch in einen Fotoordner: PDF, Seiten
und Arbeitsordner müssen woanders liegen. In der Kopie dürfen nur `media` und
`regions` Links dorthin sein, wohin auch Links im Datenordner von Base führen; dort liest es nur. Alle anderen Links zu
Daten von Base lehnt es ab, denn beim Öffnen räumt es in der Kopie auf. Einen Link, der ins Leere führt, nennt es auch;
du kannst ihn in der Kopie löschen.

Ein Foto, das an einer Tour oder einem Flug hängt, aber mehr als zwölf Stunden davor oder danach aufgenommen wurde, steht
an seinem eigenen Tag, bei der Tour, die zu dieser Zeit lief, oder bei keiner. Von Fotos, die höchstens eine Minute
auseinander liegen, steht nur das beste im Buch.

**Zuhause.** Dörfer und Städte im Umkreis von 15 km um dein Zuhause nennt der Rückblick nicht, außer sie stehen in
deinen Stichworten. Wird ein Kapiteltext später mit einem Wunsch neu geschrieben, nennt er sie nie, auch nicht, wenn sie
im Wunsch, in den Stichworten oder in deinem eigenen Text stehen. Willst du so einen Ort im Text haben, schreib ihn
danach von Hand hinein. Heißt ein Ort wie ein gewöhnliches Wort (Berg, Au, Hof), erkennt ihn der Rückblick nur hinter
„in“, „nach“ und Ähnlichem. Weiler, Stadtteile, Gipfel und Hütten in der Nähe kann ein Kapiteltext aus einer Notiz
übernehmen, ohne installierte Karten auch Dörfer und Städte. Bist du in dem Jahr umgezogen, kann noch der alte Ort als
Zuhause gelten; dann steht der neue im Buch. Wo dein Zuhause ist, schließt er aus den Anfängen der Touren und den Orten
der Fotos, vom Jahr davor bis zum Jahr danach. Ist es nicht eindeutig, steht unter „Zu beachten“: „Das Zuhause ließ sich
nicht sicher erkennen; Orte in seiner Nähe können im Buch stehen.“ Sieh das PDF dann besonders gut an, bevor du es
weitergibst.

| Angabe | Wirkung |
|---|---|
| `--art outdoor` | was hineinkommt: `outdoor`, `familie` (ohne Zahlen) oder `gemischt` |
| `--umfang knapp` | etwa 20 Seiten; `normal` etwa 40, `ausfuehrlich` etwa 60; ohne Angabe `normal` |
| `--titel "Unser Jahr"` | Titel auf dem Deckblatt; ohne Angabe das Jahr |
| `--darunter "Berge und Meer"` | Zeile unter dem Titel; ohne Angabe „Unterwegs“ |
| `--person 1` | Fotos dieser Person gehen vor; mehrmals möglich, die Nummern zeigt `--liste` |
| `--ordner-outdoor 2` | alle Fotos dieses Fotoordners zählen als draußen; mehrmals möglich, die Nummern zeigt `--liste` |
| `--stichworte ~/stichworte.txt` | was in den Kapiteltexten vorkommen soll, siehe unten |
| `--liste` | zeigt nur die Gliederung und die Nummern, schreibt kein PDF |
| `--login alex` | Konto, dessen Touren und Fotos gemeint sind; nur nötig, wenn das Programm danach fragt |
| `--druck` | 3 mm Beschnitt und Fotos bis 300 dpi, am Ende leere Seiten bis zum Vielfachen von vier |
| `--seiten ~/seiten` | schreibt jede Seite auch als Bild; der Ordner muss neu oder leer sein |
| `--work ~/rueckblick-arbeit` | behält, was fertig ist; ein zweiter Aufruf macht damit weiter |
| `--force` | ersetzt ein PDF, das es schon gibt |
| `--foto-modell gemma4:31b` | Modell, das die Fotos bewertet und die Texte prüft |
| `--text-modell gemma4:31b` | Modell, das die Kapiteltexte schreibt |
| `--ohne-modell` | fragt kein Modell; die Texte bleiben schlicht |
| `--ollama http://127.0.0.1:11434` | Adresse von Ollama auf diesem Rechner; nur nötig, wenn es woanders lauscht |

Die Nummer eines Kapitels ist überall dieselbe: in `--liste`, in den Stichworten, in Meldungen und in den Namen der
Dateien von `--seiten`. Kommt ein Kapitel nicht ins Buch, fehlt dort seine Nummer. Die Werte einer Tour über mehrere Tage
stehen in `--liste` an ihrem ersten Tag, mit dem letzten dahinter: „180 km (bis 5. August)“. Sind Fotos für einen guten
Druck zu grob, sagt das Programm am Ende, wie viele und auf welchen Seiten.

Personen und Fotoordner nennt das Programm nie mit Namen oder Pfad. Die Person auf den meisten Fotos des Jahres hat die
Nummer 1.

**Stichworte** stehen in einer Textdatei, je Zeile die Nummer eines Kapitels aus `--liste` und ein Text. Kapitel, die
ein Monat sind, haben keinen Text:

```text
1: Emmas erste Skitage
2: Gegenwind am zweiten Tag, Zelt vergessen
```

**Texte.** Jeden Kapiteltext prüft ein zweiter Durchgang gegen die Tatsachen. Besteht er nicht, oder kann das
Modell aus `--foto-modell` nur bewerten, steht ein schlichter Satz da, und das Programm sagt, bei wie vielen Kapiteln.

**Weitermachen.** Mit `--work` bleiben die Kopien der Fotos, die Noten und die Texte jedes Modells im genannten Ordner.
Ein zweiter Aufruf kopiert und fragt nur, was noch fehlt, auch mit anderen Angaben. Fotos und Texte, an denen das Modell
gescheitert ist, versucht er noch einmal. Texte entstehen neu, wenn sich an ihrem Kapitel etwas geändert hat. Der
Ordner muss neu, leer oder von einem früheren Rückblick sein, und Links darf er nicht enthalten. Ohne `--work` liegen die Kopien in einem vorläufigen Ordner `/tmp/zerogrid-rueckblick-…`,
den das Programm am Ende löscht; nach Strg+C bleibt er liegen, und du kannst ihn löschen.

**Einen Text neu schreiben.** `rueckblick-text` probiert an einem fertigen Rückblick aus, wie ein Kapiteltext mit einem
anderen Anfang oder mit einem Wunsch klingt. Geschrieben und geprüft wird er wie der erste. Am Rückblick ändert sich
nichts: Der Text von jetzt, der Vorschlag und die Tatsachen stehen danach in `neue-texte/kapitel-3.txt` im
Arbeitsordner, mit einem Wunsch in `kapitel-3-wunsch.txt`, nach dem Namen seiner Datei. Darunter steht der Verlauf: jede
Antwort des Modells und was dagegen sprach.

```sh
cargo run --release -p book-cli -- rueckblick-text --work ~/rueckblick-arbeit --kapitel 3 --wunsch ~/wunsch.txt
```

Der Wunsch ist eine Textdatei mit höchstens 300 Zeichen und kann fehlen. Was er von damals erzählt, gilt als wahr und
soll in den Text: „Emma war am zweiten Tag dabei“ oder „Schreib, dass es Kuchen gab“. Alles andere ist eine Anweisung,
etwa „kürzer“, „lustiger“ oder „mehr vom Essen“: Namen, Orte und Zahlen daraus dürfen in den Text, erfinden darf das
Modell nichts dafür. Namen, Orte und Zahlen aus einem Satzteil mit „nicht“, „ohne“ oder „weglassen“ bleiben draußen, im
Zweifel auch einmal zu viel. Als wahr gilt auch ein Kapiteltext, der von Hand geschrieben ist. `--foto-modell`,
`--text-modell` und `--ollama` bedeuten dasselbe wie oben. Ohne die Kopie der Daten weiß dieser Befehl nicht, was nahe
deinem Zuhause liegt: Ein Ort aus einer Notiz kann im Vorschlag stehen. Ein Arbeitsordner aus einer älteren Version
braucht vorher noch einmal den Aufruf von `rueckblick`, mit dem er entstand.
